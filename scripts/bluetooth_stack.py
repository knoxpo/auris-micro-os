"""Checks from the finished program that a Bluetooth device has enough stack to pair.

    bluetooth_stack.py <program>...

Adds up the frames of the functions on the deepest way below each async task, and those of `main` and
`auris::run_tasks` above it. Functions that are called through a pointer are not in it, nor anything in the
ROM, nor what only runs on the way to a panic. Without the two above the task, four measurements were 556
to 592 bytes more than the sum, two in the emulator and two on the ESP32.

A task is one large future, and a small change of the code can make the compiler copy it on the stack
again. So the limit leaves room for one such copy: the stack of main without the size of the future."""
import glob, os, re, subprocess, sys

# What is not counted: 256 bytes for the registers of an interrupted thread, and the rest for calls that are
# not seen.
REST = 368
# These end the program, or only print why.
ENDS = re.compile(r"panic|core::fmt|unwrap_failed|expect_failed|slice_index")


def tool(name, *arguments):
    folder = "~/.rustup/toolchains/*esp*/xtensa-esp-elf/*/xtensa-esp-elf/bin/xtensa-esp32-elf-"
    found = glob.glob(os.path.expanduser(folder) + name)[0]
    return subprocess.run([found, *arguments], check=True, capture_output=True, text=True).stdout


def read(program):
    """Gives for each address of a function its name, its frame and the addresses that it calls."""
    functions, known, first = {}, {}, None
    for line in tool("objdump", "-d", "-C", "--no-show-raw-insn", program).splitlines():
        if start := re.match(r"([0-9a-f]{8}) <(.*)>:$", line):
            known = {}
            function = [start[2], 0, set()]
            first = int(start[1], 16)
            functions[first] = function
        elif line_parts := re.match(r"\s*([0-9a-f]+):\s+(\S+)\s*(.*)", line):
            at, what, rest = line_parts.groups()
            to = rest.split(",")[0].strip()
            if what == "entry":
                # Data between functions can look like another one.
                if int(at, 16) == first:
                    function[1] = int(rest.split(",")[1], 0)
            elif what == "l32r":
                # Loads a constant, which can be the address for the next call.
                constant = re.search(r"\(([0-9a-f]+)(?: <.*>)?\)$", rest)
                known[to] = constant and int(constant[1], 16)
            elif what.startswith("callx"):
                function[2].add(known.get(to))
            elif re.match(r"call\d", what):
                function[2].add(int(to.split()[0], 16))
            elif not what.startswith("s"):
                known.pop(to, None)
    return functions


def deepest(functions, at, done):
    """The bytes on the deepest way from this function on, and the way."""
    if at not in functions or ENDS.search(functions[at][0]):
        return 0, []
    if at not in done:
        # For a function that calls itself. The second call does not count.
        done[at] = 0, []
        name, frame, calls = functions[at]
        size, way = max((deepest(functions, to, done) for to in calls), key=lambda d: d[0], default=(0, []))
        done[at] = size + frame, [(frame, name), *way]
    return done[at]


def above(functions, at, done):
    """The way from this function to `auris::run_tasks`, which polls the tasks. Empty if it does not lead there."""
    if at not in functions:
        return []
    if at not in done:
        done[at] = []
        name, frame, calls = functions[at]
        way = max((above(functions, to, done) for to in calls), key=total, default=[])
        if way or name.startswith("auris_async::run::<"):
            done[at] = [(frame, name), *way]
    return done[at]


def total(way):
    return sum(frame for frame, _ in way)


def check(program):
    def size(end):
        found = re.findall(rf"^\S+ (\S+) \S (\S+{end})$", tool("nm", "-S", program), re.M)
        return max((int(size, 16) for size, _ in found), default=0)

    future, stack = size("4POOL"), size("4main6THREAD5STACK")
    functions, done = read(program), {}
    tasks = [at for at, (name, _, _) in functions.items()
             if re.search(r"TaskStorage<.*>>::poll$|UninitCell<.*>>::write_in_place", name)]
    ways = [deepest(functions, at, done) for at in tasks]
    if not future or not stack or not any("pairing::Pairing" in name for _, way in ways for _, name in way):
        sys.exit(f"{program}: found no task that can pair, so this check cannot read the program")
    # An async `main` is a task, and its thread starts in a function `run`.
    starts = [above(functions, at, {}) for at, (name, _, _) in functions.items() if re.search(r"::main(>::run)?$", name)]
    start = max(starts, key=total, default=[])
    if not start:
        sys.exit(f"{program}: found no way from main to run_tasks, so this check cannot read the program")
    need, way = max(ways, key=lambda d: d[0])
    need, way = total(start) + need + REST, start + way
    print(f"{program}: needs about {need} bytes of the stack of main, which has {stack}. "
          f"The limit is {stack - future}")
    if need > stack - future:
        print(*(f"{frame:7} {name[:150]}" for frame, name in way), sep="\n")
        sys.exit("the limit leaves no room for one more copy of the future of the task on the stack")


sys.setrecursionlimit(10_000)
for program in sys.argv[1:]:
    check(program)
