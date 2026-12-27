import { type FormEvent, type KeyboardEvent, useEffect, useRef, useState } from 'react';
import { bootText, complete, type Line, run, type Shell, suggestions } from '../emulator';

/** A program with the `auris` package confirms itself after this time, and the watchdog stops. */
const TRIAL = 5;
/** The start package gives a program this long. */
const WATCHDOG = 10;

interface Board {
  state: 'empty' | 'runs' | 'hangs' | 'resets';
  /** Seconds since the last start. */
  uptime: number;
  /** When it stopped answering. */
  stopped?: number;
  /** What the next start has to report. */
  crash?: string;
  /** The newest crash record in flash. It stays through restarts and new programs. */
  record?: string;
  starts: number;
}

const greeting: Line = {
  text: 'The auris command, emulated in your browser. Type a command, or choose one below.',
  kind: 'out',
};

export default function CliEmulator() {
  const [shell, setShell] = useState<Shell>({ inside: false });
  const [lines, setLines] = useState<Line[]>([greeting]);
  const [queue, setQueue] = useState<Line[]>([]);
  const [input, setInput] = useState('');
  const [history, setHistory] = useState<string[]>([]);
  const [back, setBack] = useState(0);
  const [showing, setShowing] = useState(false);
  const [pending, setPending] = useState<'restart' | 'restart and show'>();
  const [board, setBoard] = useState<Board>({ state: 'empty', uptime: 0, starts: 0 });
  const screen = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const busy = queue.length > 0 || pending !== undefined;

  const print = (...more: Line[]) => setLines((old) => [...old, ...more].slice(-160));
  const fromBoard = (text: string) => {
    if (showing) print({ text, kind: 'board' });
  };

  // The answer of a command comes line by line, and then the board does its part.
  useEffect(() => {
    if (queue.length) {
      const timer = setTimeout(() => {
        print(queue[0]);
        setQueue(queue.slice(1));
      }, 170);
      return () => clearTimeout(timer);
    }
    if (!pending) return;
    const show = pending === 'restart and show';
    setPending(undefined);
    if (!shell.flashed) {
      print({ text: 'This emulated board has no program yet. Try: auris flash --monitor', kind: 'out' });
      return;
    }
    setShowing(show);
    setBoard((old) => ({ state: 'runs', uptime: -1, starts: old.starts + 1, record: old.record }));
    if (show) print({ text: bootText(), kind: 'board' });
  }, [queue, pending, shell]);

  // One step of the board each second.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new timer for each step.
  useEffect(() => {
    if (board.state === 'empty') return;
    const timer = setTimeout(
      () => {
        if (board.state === 'resets') {
          fromBoard(bootText(board.crash));
          setBoard({
            ...board,
            state: 'runs',
            uptime: -1,
            starts: board.starts + 1,
            record: board.crash ?? board.record,
            crash: undefined,
          });
          return;
        }
        const uptime = board.uptime + 1;
        if (board.state === 'runs') fromBoard(`hello, running for ${uptime} s`);
        const watched = board.stopped !== undefined && board.stopped < TRIAL;
        if (board.state === 'hangs' && watched && uptime >= WATCHDOG)
          setBoard({ ...board, state: 'resets', stopped: undefined, crash: 'Watchdog in thread "hello": no sign of life' });
        else setBoard({ ...board, uptime });
      },
      board.state === 'resets' ? 700 : board.uptime < 0 ? 450 : 1000,
    );
    return () => clearTimeout(timer);
  }, [board, showing]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: follows every new line.
  useEffect(() => {
    if (screen.current) screen.current.scrollTop = screen.current.scrollHeight;
  }, [lines, showing]);

  const enter = (text: string) => {
    if (busy) return;
    setShowing(false);
    const answer = run(text, shell);
    const prompt = `${shell.inside ? shell.project : '~'} $ ${text}`;
    if (answer.clear) setLines([]);
    else print({ text: prompt, kind: 'command' });
    setShell(answer.shell);
    setQueue(answer.lines);
    setPending(answer.board);
    if (text.trim()) setHistory([...history, text]);
    setBack(0);
    setInput('');
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    enter(input);
  };
  const stop = () => {
    setShowing(false);
    print({ text: '^C', kind: 'out' });
    field.current?.focus();
  };
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'c' && event.ctrlKey && showing) return stop();
    if (event.key === 'Tab' && input && !event.shiftKey) {
      const longer = complete(input, shell);
      if (longer === input) return;
      event.preventDefault();
      setInput(longer);
    }
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
    event.preventDefault();
    const next = Math.min(history.length, Math.max(0, back + (event.key === 'ArrowUp' ? 1 : -1)));
    setBack(next);
    setInput(next ? history[history.length - next] : '');
  };

  const fail = () => {
    const crash = 'Panic in thread "hello": main.rs:14 the tank is empty';
    fromBoard('\npanic in thread "hello": main.rs:14 the tank is empty');
    setBoard({ ...board, state: 'resets', crash });
  };
  const status = {
    empty: ['No program', 'Write one with auris flash.'],
    runs: ['Running', `For ${Math.max(0, board.uptime)} s, since start ${board.starts}`],
    resets: ['Restarting', 'The bootloader checks the program again.'],
    hangs:
      (board.stopped ?? 0) < TRIAL
        ? ['Hanging', `The watchdog resets it ${WATCHDOG} s after its start.`]
        : ['Hanging', 'After the first 5 s, no watchdog runs yet. Press reset.'],
  }[board.state];

  return (
    <div className="au-emulator">
      <div className="au-terminal">
        <div className="au-terminal-bar">
          <span>auris</span>
          <span>Emulation</span>
        </div>
        {/* biome-ignore lint/a11y: a click anywhere in the terminal leads to its input. */}
        <div ref={screen} className="au-screen" role="log" onClick={() => getSelection()?.isCollapsed && field.current?.focus({ preventScroll: true })}>
          {lines.map((line, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: lines are only added at the end.
            <pre key={i} data-kind={line.kind}>
              {line.text}
            </pre>
          ))}
          <form onSubmit={submit} hidden={showing || busy}>
            <label htmlFor="au-command-line">{shell.inside ? shell.project : '~'} $</label>
            <input
              ref={field}
              id="au-command-line"
              value={input}
              onChange={(event) => setInput(event.target.value)}
              onKeyDown={onKey}
              autoCapitalize="off"
              autoComplete="off"
              autoCorrect="off"
              spellCheck={false}
              aria-label="Command"
            />
          </form>
        </div>
        <div className="au-suggestions">
          {showing ? (
            <button type="button" onClick={stop}>
              Ctrl-C, stop watching
            </button>
          ) : (
            suggestions(shell).map((text) => (
              <button key={text} type="button" disabled={busy} onClick={() => enter(text)}>
                {text}
              </button>
            ))
          )}
        </div>
      </div>
      <div className="au-virtual">
        <div className="au-virtual-chip" data-state={board.state} aria-hidden="true">
          <span />
        </div>
        <div role="status">
          <p className="au-virtual-state">{status[0]}</p>
          <p>{status[1]}</p>
        </div>
        {board.record && (
          <div>
            <p className="au-virtual-title">Last crash record</p>
            <p>
              <code>{board.record}</code>
            </p>
          </div>
        )}
        <div className="au-virtual-actions">
          <p className="au-virtual-title">Do something to the board</p>
          <button type="button" className="au-action" disabled={board.state !== 'runs'} onClick={fail}>
            Make it panic
          </button>
          <button
            type="button"
            className="au-action"
            disabled={board.state !== 'runs'}
            onClick={() => setBoard({ ...board, state: 'hangs', stopped: Math.max(0, board.uptime) })}
          >
            Make it hang
          </button>
          <button
            type="button"
            className="au-action"
            disabled={board.state === 'empty'}
            onClick={() => {
              setBoard({ ...board, state: 'resets', stopped: undefined, crash: undefined });
            }}
          >
            Reset
          </button>
        </div>
      </div>
    </div>
  );
}
