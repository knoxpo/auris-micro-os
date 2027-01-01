import {
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import {
  type Answer,
  accept,
  bootText,
  CANCELLED,
  candidates,
  type Line,
  PORT,
  type Question,
  run,
  type Shell,
  suggestions,
} from '@/lib/emulator';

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
  text: 'The auris command, emulated in your browser. Start typing, and the list shows what fits.',
  kind: 'out',
};
const at = (list: number, index: number) => (list ? ((index % list) + list) % list : 0);

export default function CliEmulator() {
  const [shell, setShell] = useState<Shell>({ inside: false });
  const [lines, setLines] = useState<Line[]>([greeting]);
  const [queue, setQueue] = useState<Line[]>([]);
  const [question, setQuestion] = useState<Question>();
  const [showing, setShowing] = useState<'lines' | 'screen'>();
  const [pending, setPending] = useState<Answer['board']>();
  const [output, setOutput] = useState<string[]>([]);
  const [board, setBoard] = useState<Board>({ state: 'empty', uptime: 0, starts: 0 });
  const screen = useRef<HTMLDivElement>(null);
  /** Whether the reader works in the terminal, so that a new field may take the focus. */
  const active = useRef(false);
  const busy = queue.length > 0 || pending !== undefined;

  const print = (...more: Line[]) => setLines((old) => [...old, ...more].slice(-200));
  const fromBoard = (text: string) => {
    if (showing === 'lines') print({ text, kind: 'board' });
    if (showing === 'screen') setOutput((old) => [...old, ...text.split('\n')].slice(-400));
  };
  const restart = () => setBoard((old) => ({ ...old, state: 'resets', stopped: undefined, crash: undefined }));

  // The answer of a command comes line by line, and then the board does its part.
  useEffect(() => {
    if (queue.length) {
      const slow = queue[0].kind === 'dim' || queue[0].text.startsWith('Writing');
      const timer = setTimeout(
        () => {
          print(queue[0]);
          setQueue(queue.slice(1));
        },
        slow ? 420 : 110,
      );
      return () => clearTimeout(timer);
    }
    if (!pending) return;
    setPending(undefined);
    if (!shell.flashed) {
      print({ text: 'This emulated board has no program yet. Try: auris flash --monitor', kind: 'out' });
      return;
    }
    setBoard((old) => ({ state: 'runs', uptime: -1, starts: old.starts + 1, record: old.record }));
    if (pending === 'restart and show') {
      setShowing('lines');
      print({ text: bootText(), kind: 'board' });
    } else if (pending === 'restart on a full screen') {
      setShowing('screen');
      setOutput(bootText().split('\n'));
    }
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
            state: 'runs',
            uptime: -1,
            starts: board.starts + 1,
            record: board.crash ?? board.record,
          });
          return;
        }
        const uptime = board.uptime + 1;
        if (board.state === 'runs') fromBoard(`hello, running for ${uptime} s`);
        const watched = board.stopped !== undefined && board.stopped < TRIAL;
        if (board.state === 'hangs' && watched && uptime >= WATCHDOG)
          setBoard({ ...board, state: 'resets', stopped: undefined, crash: 'Watchdog in thread "main": no sign of life' });
        else setBoard({ ...board, uptime });
      },
      board.state === 'resets' ? 700 : board.uptime < 0 ? 450 : 1000,
    );
    return () => clearTimeout(timer);
  }, [board, showing]);

  const toBottom = () => {
    if (screen.current) screen.current.scrollTop = screen.current.scrollHeight;
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows every new line.
  useEffect(toBottom, [lines, showing, question, busy]);

  const take = (answer: Answer) => {
    setShell(answer.shell);
    setQueue(answer.lines);
    setPending(answer.board);
    setQuestion(answer.question);
  };
  const enter = (text: string) => {
    if (busy) return;
    setShowing(undefined);
    const answer = run(text, shell);
    if (answer.clear) setLines([]);
    else print({ text: `${shell.inside ? shell.project : '~'} $ ${text}`, kind: 'command' });
    take(answer);
  };
  const stop = () => {
    print({ text: showing === 'lines' ? '^C' : 'Closed the full screen', kind: 'dim' });
    setShowing(undefined);
  };
  const cancel = () => {
    print({ text: `■  ${question?.title}\n└  ${CANCELLED}`, kind: 'error' });
    setQuestion(undefined);
  };

  const fail = () => {
    fromBoard('\npanic in thread "main": main.rs:14 the tank is empty');
    setBoard({ ...board, state: 'resets', crash: 'Panic in thread "main": main.rs:14 the tank is empty' });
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

  let chips: ReactNode = suggestions(shell).map((text) => (
    <button key={text} type="button" disabled={busy} onClick={() => enter(text)}>
      {text}
    </button>
  ));
  if (showing === 'lines')
    chips = (
      <button type="button" onClick={stop}>
        Ctrl-C, stop watching
      </button>
    );
  if (question && !busy)
    chips = (
      <button type="button" onClick={cancel}>
        Esc, cancel
      </button>
    );

  return (
    <div className="au-emulator">
      <div
        className="au-terminal"
        onFocus={() => {
          active.current = true;
        }}
        onBlur={(event) => {
          // A field that goes away between two questions does not count as leaving.
          if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) active.current = false;
        }}
      >
        {showing === 'screen' ? (
          <FullScreen output={output} quit={stop} restart={restart} focus={active.current} />
        ) : (
          <>
            <div className="au-terminal-bar">
              <span>auris</span>
              <span>Emulation</span>
            </div>
            <div ref={screen} className="au-screen">
              <div role="log">
                {lines.map((line, i) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: lines are only added at the end.
                  <pre key={i} data-kind={line.kind}>
                    {line.text}
                  </pre>
                ))}
              </div>
              {question && !busy && (
                <Ask
                  key={`${question.title}${lines.length}`}
                  question={question}
                  focus={active.current}
                  cancel={cancel}
                  done={(answer, shown) => {
                    print({ text: `◇  ${question.title}\n│  ${shown}`, kind: 'asked' });
                    take(answer);
                  }}
                />
              )}
              {!question && !busy && !showing && (
                <Prompt shell={shell} enter={enter} changed={toBottom} focus={active.current} />
              )}
              {showing === 'lines' && <Watching stop={stop} focus={active.current} />}
            </div>
            <div className="au-suggestions">{chips}</div>
          </>
        )}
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
          <button type="button" className="au-action" disabled={board.state === 'empty'} onClick={restart}>
            Reset
          </button>
        </div>
      </div>
    </div>
  );
}

const history: string[] = [];

/** The command line. What fits is listed while the reader types, and Tab takes it. */
function Prompt({
  shell,
  enter,
  changed,
  focus,
}: {
  shell: Shell;
  enter: (text: string) => void;
  changed: () => void;
  focus: boolean;
}) {
  const [input, setInput] = useState('');
  const [chosen, setChosen] = useState(0);
  const [closed, setClosed] = useState(false);
  const [back, setBack] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const found = useMemo(() => (closed ? [] : candidates(input, shell)), [input, shell, closed]);
  const [next] = suggestions(shell);
  const word = /\S*$/.exec(input)?.[0] ?? '';
  // Nothing typed yet: the command that makes sense next. Otherwise, the rest of the chosen word.
  const ghost = input ? (found[chosen]?.name.slice(word.length) ?? '') : next;

  // biome-ignore lint/correctness/useExhaustiveDependencies: the list changes the height.
  useEffect(changed, [found.length]);
  useEffect(() => {
    if (focus) field.current?.focus({ preventScroll: true });
  }, [focus]);
  useEffect(() => {
    const row = list.current?.children[chosen] as HTMLElement | undefined;
    if (row && list.current) {
      const { offsetTop, offsetHeight } = row;
      const { scrollTop, clientHeight } = list.current;
      if (offsetTop < scrollTop) list.current.scrollTop = offsetTop;
      if (offsetTop + offsetHeight > scrollTop + clientHeight) list.current.scrollTop = offsetTop + offsetHeight - clientHeight;
    }
  }, [chosen]);

  const type = (text: string) => {
    setInput(text);
    setChosen(0);
    setClosed(false);
    field.current?.focus({ preventScroll: true });
  };
  const fill = (index = chosen) => {
    if (!input) type(next);
    else if (found[index]) type(accept(input, found[index]));
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (input.trim()) history.push(input.trim());
    enter(input);
    // A command without output keeps this field.
    setInput('');
    setChosen(0);
    setBack(0);
  };
  const recall = (step: number) => {
    const to = Math.min(history.length, Math.max(0, back + step));
    setBack(to);
    setInput(to ? history[history.length - to] : '');
    setChosen(0);
    setClosed(true);
  };
  const onKey = (event: KeyboardEvent<HTMLInputElement>) => {
    const end = event.currentTarget.selectionStart === input.length;
    const listed = found.length > 0;
    if (event.key === 'Tab' && !event.shiftKey && (listed || !input)) fill();
    else if (event.key === 'ArrowRight' && end && ghost) fill();
    else if (event.key === 'ArrowDown') listed ? setChosen(at(found.length, chosen + 1)) : recall(-1);
    else if (event.key === 'ArrowUp') listed ? setChosen(at(found.length, chosen - 1)) : recall(1);
    else if (event.key === 'Escape' && listed) setClosed(true);
    else return;
    event.preventDefault();
  };
  return (
    <form className="au-prompt" onSubmit={submit}>
      <div className="au-prompt-line">
        <label htmlFor="au-command-line">{shell.inside ? shell.project : '~'} $</label>
        <span className="au-typed">
          <span aria-hidden="true">
            <span className="invisible">{input}</span>
            <span className="au-ghost">{ghost}</span>
          </span>
          <input
            ref={field}
            id="au-command-line"
            value={input}
            onChange={(event) => type(event.target.value)}
            onKeyDown={onKey}
            autoCapitalize="off"
            autoComplete="off"
            autoCorrect="off"
            spellCheck={false}
            enterKeyHint="go"
            role="combobox"
            aria-label="Command"
            aria-expanded={found.length > 0}
            aria-controls="au-candidates"
            aria-autocomplete="both"
            aria-activedescendant={found.length ? `au-candidate-${chosen}` : undefined}
          />
        </span>
        {ghost && (
          <button type="button" className="au-key" tabIndex={-1} onClick={() => fill()}>
            Tab
          </button>
        )}
      </div>
      {found.length > 0 && (
        <ul ref={list} id="au-candidates" role="listbox" aria-label="What fits" className="au-candidates">
          {found.map((candidate, i) => (
            // biome-ignore lint/a11y: the field handles the keys of the list.
            <li
              key={candidate.name}
              id={`au-candidate-${i}`}
              role="option"
              aria-selected={i === chosen}
              // Before the field loses the focus.
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => fill(i)}
            >
              <span>
                <b>{candidate.name.slice(0, word.length)}</b>
                {candidate.name.slice(word.length)}
              </span>
              <span>{candidate.about}</span>
            </li>
          ))}
        </ul>
      )}
    </form>
  );
}

/** A question of the command: a list with the arrow keys, or a line to type. */
function Ask({
  question,
  focus,
  cancel,
  done,
}: {
  question: Question;
  focus: boolean;
  cancel: () => void;
  done: (answer: Answer, shown: string) => void;
}) {
  const { items } = question;
  const [chosen, setChosen] = useState(question.first ?? 0);
  const [text, setText] = useState('');
  const [problem, setProblem] = useState('');
  const box = useRef<HTMLDivElement & HTMLInputElement>(null);
  useEffect(() => {
    if (focus) box.current?.focus({ preventScroll: true });
  }, [focus]);
  const width = Math.max(0, ...(items ?? []).map((item) => item.name.length));
  const give = (value: string, shown: string) => {
    try {
      done(question.answer(value), shown);
    } catch (error) {
      setProblem((error as Error).message);
    }
  };
  const pick = (index: number) => {
    const item = items?.[index];
    if (item) give(item.value, `${item.name.padEnd(width)}  ${item.about}`);
  };
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'Escape' || (event.key === 'c' && event.ctrlKey)) cancel();
    else if (event.key === 'Enter') items ? pick(chosen) : give(text || 'device', text || 'device');
    else if (items && (event.key === 'ArrowDown' || event.key === 'j')) setChosen(at(items.length, chosen + 1));
    else if (items && (event.key === 'ArrowUp' || event.key === 'k')) setChosen(at(items.length, chosen - 1));
    else return;
    event.preventDefault();
  };
  return (
    <div className="au-ask" data-problem={problem ? true : undefined}>
      <p id="au-question">{question.title}</p>
      {items ? (
        <div
          ref={box}
          role="listbox"
          tabIndex={0}
          aria-labelledby="au-question"
          aria-activedescendant={`au-item-${chosen}`}
          onKeyDown={onKey}
        >
          {items.map((item, i) => (
            // biome-ignore lint/a11y: the list handles the keys.
            <div
              key={item.name}
              id={`au-item-${i}`}
              role="option"
              aria-selected={i === chosen}
              onPointerEnter={() => setChosen(i)}
              onClick={() => pick(i)}
            >
              <span aria-hidden="true">{i === chosen ? '●' : '○'}</span>
              <span style={{ minWidth: `${width}ch` }}>{item.name}</span>
              <span>{item.about}</span>
            </div>
          ))}
        </div>
      ) : (
        <input
          ref={box}
          value={text}
          placeholder={question.placeholder}
          onChange={(event) => {
            setText(event.target.value);
            setProblem('');
          }}
          onKeyDown={onKey}
          autoCapitalize="off"
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          enterKeyHint="next"
          aria-labelledby="au-question"
        />
      )}
      <p role="alert">{problem}</p>
    </div>
  );
}

/** Takes Ctrl-C while the output of the board is shown. */
function Watching({ stop, focus }: { stop: () => void; focus: boolean }) {
  const place = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (focus) place.current?.focus({ preventScroll: true });
  }, [focus]);
  return (
    <button
      ref={place}
      type="button"
      className="sr-only"
      onClick={stop}
      onKeyDown={(event) => {
        if (event.key !== 'c' || !event.ctrlKey) return;
        event.preventDefault();
        stop();
      }}
    >
      Stop watching
    </button>
  );
}

const keys = [
  ['Up Down', 'one line back or on'],
  ['End  f', 'follow the newest line'],
  ['Space  p', 'pause, but collect'],
  ['/', 'search'],
  ['n  N', 'next, previous match'],
  ['Esc', 'end the search'],
  ['r', 'restart the board'],
  ['s', 'save all to a new file'],
  ['?  h', 'these keys'],
  ['q  Ctrl-C', 'quit'],
];

/** `auris monitor --screen`: the output fills the window, and keys act on it. */
function FullScreen({
  output,
  quit,
  restart,
  focus,
}: {
  output: string[];
  quit: () => void;
  restart: () => void;
  focus: boolean;
}) {
  const [paused, setPaused] = useState<number>();
  const [back, setBack] = useState(false);
  const [help, setHelp] = useState(false);
  const [search, setSearch] = useState('');
  const [typing, setTyping] = useState<string>();
  const [match, setMatch] = useState(0);
  const [message, setMessage] = useState('');
  const [seconds, setSeconds] = useState(0);
  const area = useRef<HTMLDivElement>(null);
  const rows = useRef<HTMLDivElement>(null);
  const shown = paused === undefined ? output : output.slice(0, paused);
  const found = search ? shown.flatMap((text, i) => (text.toLowerCase().includes(search.toLowerCase()) ? [i] : [])) : [];

  useEffect(() => {
    if (focus) area.current?.focus({ preventScroll: true });
  }, [focus]);
  useEffect(() => {
    const timer = setInterval(() => setSeconds((old) => old + 1), 1000);
    return () => clearInterval(timer);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows every new line.
  useEffect(() => {
    if (!back && rows.current) rows.current.scrollTop = rows.current.scrollHeight;
  }, [output, back, paused]);

  const jump = (index: number) => {
    setMatch(index);
    setBack(true);
    const row = rows.current?.children[found[index]] as HTMLElement | undefined;
    if (row && rows.current) rows.current.scrollTop = row.offsetTop - rows.current.clientHeight / 2;
  };
  const scroll = (by: number) => {
    if (!rows.current) return;
    rows.current.scrollTop += by;
    const { scrollTop, clientHeight, scrollHeight } = rows.current;
    setBack(scrollTop + clientHeight < scrollHeight - 4);
  };
  const act = (key: string) => {
    setMessage('');
    if (help && key !== 'q') return setHelp(false);
    switch (key) {
      case 'q':
        return quit();
      case ' ':
      case 'p':
        return setPaused(paused === undefined ? output.length : undefined);
      case 'r':
        restart();
        return setMessage('Restarted the board');
      case 's':
        return setMessage('The emulation cannot save. The real command writes a new file');
      case '?':
      case 'h':
        return setHelp(true);
      case '/':
        return setTyping('');
      case 'n':
      case 'N':
        if (!found.length) return setMessage('Press / to search first');
        return jump(at(found.length, match + (key === 'n' ? 1 : -1)));
      case 'ArrowUp':
      case 'k':
        return scroll(-22);
      case 'ArrowDown':
      case 'j':
        return scroll(22);
      case 'End':
      case 'f':
      case 'G':
        setPaused(undefined);
        return setBack(false);
      case 'Escape':
        return setSearch('');
    }
  };
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'c' && event.ctrlKey) {
      event.preventDefault();
      return quit();
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (typing !== undefined) {
      if (event.key === 'Escape') setTyping(undefined);
      if (event.key === 'Enter') {
        setSearch(typing);
        setTyping(undefined);
        setMatch(0);
        area.current?.focus({ preventScroll: true });
        event.preventDefault();
      }
      return;
    }
    if (event.target !== area.current) return;
    if ([' ', '/', 'ArrowUp', 'ArrowDown', 'End', '?'].includes(event.key)) event.preventDefault();
    act(event.key);
  };
  let mode = 'following';
  if (back) mode = 'scrolled back';
  if (paused !== undefined) mode = `paused, ${output.length - paused} new`;
  const time = `0:${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
  return (
    // biome-ignore lint/a11y: works with keys, and every key has a button below.
    <div ref={area} className="au-full" tabIndex={0} role="group" aria-label="Full screen monitor. Press question mark for its keys." onKeyDown={onKey}>
      <div ref={rows} className="au-full-rows" onWheel={(event) => scroll(event.deltaY)}>
        {shown.map((text, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: lines are only added at the end.
          <pre key={i} data-current={(found[match] === i && search) || undefined}>
            <Marked text={text} search={search} />
          </pre>
        ))}
      </div>
      {help && (
        <dl className="au-full-help">
          {keys.map(([key, about]) => (
            <div key={key}>
              <dt>{key}</dt>
              <dd>{about}</dd>
            </div>
          ))}
        </dl>
      )}
      <p className="au-full-status">
        <b>connected</b>
        <span>{mode}</span>
        <span>{time}</span>
        <span>{output.length} lines</span>
        <span>{PORT}</span>
      </p>
      {typing !== undefined ? (
        <label className="au-full-keys">
          /
          {/* biome-ignore lint/a11y/noAutofocus: the reader has just pressed the search key. */}
          <input autoFocus value={typing} onChange={(event) => setTyping(event.target.value)} aria-label="Search the output" />
        </label>
      ) : (
        <div className="au-full-keys">
          {message && <span role="status">{message}</span>}
          {!message && search && (
            <span>
              {found.length ? match + 1 : 0} of {found.length} lines with "{search}"
            </span>
          )}
          {(search
            ? [['n', 'next'], ['N', 'previous'], ['Escape', 'end']]
            : [['q', 'quit'], ['?', 'keys'], [' ', 'pause'], ['/', 'search'], ['r', 'restart'], ['s', 'save']]
          ).map(([key, about]) => (
            <button key={key} type="button" tabIndex={-1} onClick={() => act(key)}>
              <b>{key === ' ' ? 'Space' : key === 'Escape' ? 'Esc' : key}</b> {about}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Marked({ text, search }: { text: string; search: string }) {
  if (!search) return text || ' ';
  const from = text.toLowerCase().indexOf(search.toLowerCase());
  if (from < 0) return text || ' ';
  return (
    <>
      {text.slice(0, from)}
      <mark>{text.slice(from, from + search.length)}</mark>
      {text.slice(from + search.length)}
    </>
  );
}
