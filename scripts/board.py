"""Shares the test board: runs a command while no other agent uses the board.

Everyone who wants the board has a numbered ticket, a file that stays locked for as long as
its owner runs. The lowest locked ticket has the board. The others each wait for the lock of
the ticket ahead, so the system wakes the next in line at once, also after a crash.
"""
import fcntl, json, os, signal, subprocess, sys, time

CHECK_SECONDS = float(os.environ.get("AURIS_BOARD_CHECK", 60))
folder, command = sys.argv[1], sys.argv[2:]


class CheckNow(Exception):
    pass


def check_now(*_):
    raise CheckNow


def say(text):
    print(f"board: {text}", file=sys.stderr, flush=True)


def lock_list():
    """Held for a moment by whoever reads or changes the list of tickets."""
    fd = os.open(os.path.join(folder, "list"), os.O_RDWR | os.O_CREAT, 0o644)
    fcntl.flock(fd, fcntl.LOCK_EX)
    return fd


def live_tickets():
    """The locked tickets in order, as (number, open file). Removes those left behind.
    Only call this with the list locked."""
    live = []
    for number in sorted(int(n) for n in os.listdir(folder) if n.isdigit()):
        path = os.path.join(folder, str(number))
        fd = os.open(path, os.O_RDWR)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            live.append((number, fd))
            continue
        os.unlink(path)
        os.close(fd)
    return live


def close(tickets):
    for _, fd in tickets:
        os.close(fd)


def describe(fd):
    try:
        t = json.loads(os.pread(fd, 65536, 0))
    except ValueError:
        return "someone who has just arrived"
    minutes, seconds = divmod(int(time.time() - t["since"]), 60)
    return (f"{t['agent']}, branch {t['branch']}, in {t['folder']}, process {t['process']}, "
            f"for {minutes} min {seconds} s: {t['command']}")


def write(fd, ticket):
    text = json.dumps(ticket).encode()
    os.pwrite(fd, text, 0)
    os.ftruncate(fd, len(text))


def who():
    env = os.environ
    session = env.get("CLAUDE_CODE_HOST_SESSION_ID") or env.get("CLAUDE_CODE_SESSION_ID")
    return env.get("AURIS_AGENT") or (f"Claude session {session}" if session else env.get("USER", "?"))


def take_ticket():
    # The worktree that this script belongs to, whatever folder it was called from.
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    branch = subprocess.run(["git", "-C", root, "branch", "--show-current"],
                            capture_output=True, text=True)
    ticket = {"agent": who(), "branch": branch.stdout.strip() or "none", "folder": root,
              "process": os.getpid(), "command": " ".join(command), "since": time.time()}
    listed = lock_list()
    tickets = live_tickets()
    number = tickets[-1][0] + 1 if tickets else 1
    fd = os.open(os.path.join(folder, str(number)), os.O_RDWR | os.O_CREAT | os.O_EXCL, 0o644)
    fcntl.flock(fd, fcntl.LOCK_EX)
    write(fd, ticket)
    close(tickets)
    os.close(listed)
    return number, fd, ticket


def wait_for_turn(number):
    """Returns once no ticket is ahead."""
    waited = False
    while True:
        listed = lock_list()
        tickets = live_tickets()
        os.close(listed)
        ahead = [t for t in tickets if t[0] < number]
        if not ahead:
            close(tickets)
            return waited
        waited = True
        say(f"in use by {describe(ahead[0][1])}")
        say(f"{len(ahead)} ahead. Waiting, next check in {CHECK_SECONDS:g} s at the latest")
        signal.signal(signal.SIGALRM, check_now)
        try:
            signal.setitimer(signal.ITIMER_REAL, CHECK_SECONDS)
            fcntl.flock(ahead[-1][1], fcntl.LOCK_EX)
            signal.setitimer(signal.ITIMER_REAL, 0)
        except CheckNow:
            pass
        close(tickets)


def show():
    listed = lock_list()
    tickets = live_tickets()
    os.close(listed)
    if not tickets:
        print("board: free")
    for i, (_, fd) in enumerate(tickets):
        print(f"board: {'waiting' if i else 'in use'}: {describe(fd)}")


os.makedirs(folder, exist_ok=True)
if not command:
    show()
    sys.exit()
number, fd, ticket = take_ticket()
if wait_for_turn(number):
    say("free, your turn")
ticket["since"] = time.time()
write(fd, ticket)
# The command keeps the ticket open too. If this process is killed, the board stays taken
# until the last program that uses it has ended.
signal.signal(signal.SIGINT, lambda *_: None)
child = subprocess.Popen(command, pass_fds=[fd], env={**os.environ, "AURIS_BOARD_TAKEN": "1"})
for name in (signal.SIGTERM, signal.SIGHUP):
    signal.signal(name, lambda s, _: child.send_signal(s))
status = child.wait()
sys.exit(status if status >= 0 else 128 - status)
