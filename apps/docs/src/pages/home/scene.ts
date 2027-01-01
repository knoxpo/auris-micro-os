import { type Answer, bootText, built, type Line, run, type Shell } from '@/lib/emulator';
import { boardFile, lampBuild, lampDrivers, lampProgram, newBoardFile } from '@/data/scene-files';

/*
 * The scene on the home page: from no project to a device that answers a button. It is a fixed list
 * of moments, so it can stop and go on anywhere. The answers are those of the emulated command.
 */

export const steps = [
  { name: 'Create', title: 'Create a project', text: 'auris new asks how much flash it may take, and which board you have.' },
  { name: 'Drivers', title: 'Add two drivers', text: 'A button and a lamp, in the board file. Each gets a name and a pin.' },
  { name: 'Code', title: 'Write the program', text: 'It uses board.start and board.lamp, and never names a pin.' },
  { name: 'Build', title: 'Build and check', text: 'The build measures every part, and names the drivers that went in.' },
  { name: 'Flash', title: 'Write it to the board', text: 'It says what it writes, and what it leaves alone.' },
  { name: 'Monitor', title: 'Watch it run', text: 'Each press of the button arrives as an event, and lights the lamp.' },
];

export interface Moment {
  step: number;
  /** How long it stays, in milliseconds. */
  wait: number;
  lines: Line[];
  /** The command line, up to where it is typed. */
  prompt?: { place: string; typed: string };
  ask?: { title: string; items: Array<{ name: string; about: string }>; chosen: number };
  /** An open file: its finished lines, and how many letters of the next one are there. */
  file?: { name: string; snippet: 'boardFile' | 'lampProgram'; lines: number; typed: number };
  board: 'empty' | 'resets' | 'runs';
  wired: boolean;
  pressed: boolean;
}

function play(): Moment[] {
  const moments: Moment[] = [];
  let shell: Shell = { inside: false };
  let now: Moment = { step: 0, wait: 0, lines: [], board: 'empty', wired: false, pressed: false };
  const show = (wait: number, change: Partial<Moment> = {}) => {
    now = { ...now, ...change, wait };
    moments.push(now);
  };
  const place = () => (shell.inside ? `${shell.project}` : '~');
  const print = (line: Line, wait: number) => show(wait, { lines: [...now.lines, line] });
  const type = (text: string) => {
    show(500, { prompt: { place: place(), typed: '' } });
    for (let i = 1; i <= text.length; i++) show(45, { prompt: { place: place(), typed: text.slice(0, i) } });
    show(350);
    now = { ...now, prompt: undefined };
    print({ text: `${place()} $ ${text}`, kind: 'command' }, 200);
  };
  const say = (lines: Line[], wait = 260) => {
    for (const line of lines) print(line, line.kind === 'dim' ? 800 : wait);
  };
  /** Chooses the item of a question, one step down at a time. */
  const choose = ({ question }: Answer, name: string): Answer => {
    const items = question?.items ?? [];
    const end = items.findIndex((item) => item.name === name);
    if (!question || end < 0) throw new Error(`There is no ${name} to choose`);
    const first = question.first ?? 0;
    const path = Array.from({ length: Math.abs(end - first) + 1 }, (_, i) => first + Math.sign(end - first) * i);
    for (const chosen of path) show(chosen === end ? 1500 : 700, { ask: { title: question.title, items, chosen } });
    now = { ...now, ask: undefined };
    print({ text: `◇  ${question.title}\n│  ${name}`, kind: 'asked' }, 300);
    return question.answer(items[end].value);
  };
  const edit = (name: string, snippet: 'boardFile' | 'lampProgram', text: string, from: number, pace: number) => {
    const lines = text.split('\n');
    show(1100, { file: { name, snippet, lines: from, typed: 0 } });
    for (let i = from; i < lines.length; i++) {
      for (let typed = 3; typed < lines[i].length; typed += 3) show(pace, { file: { name, snippet, lines: i, typed } });
      show(pace * 2, { file: { name, snippet, lines: i + 1, typed: 0 } });
    }
  };

  type('auris new device');
  const created = choose(choose(run('auris new device', shell), 'micro'), 'esp32-devkit-v1');
  shell = created.shell;
  say(created.lines.filter(({ kind }) => kind === 'box'));
  type('cd device');
  shell = run('cd device', shell).shell;

  show(0, { step: 1 });
  edit(`boards/${shell.board}.toml`, 'boardFile', boardFile, newBoardFile.split('\n').length, 48);
  show(1800, { wired: true });

  show(0, { step: 2 });
  edit('src/main.rs', 'lampProgram', lampProgram, 0, 20);
  show(1800);

  show(0, { step: 3, file: undefined, lines: [] });
  type('auris build');
  say(built(`${shell.project}`, lampBuild));
  print({ text: '…', kind: 'dim' }, 200);
  print({ text: lampDrivers, kind: 'table' }, 2600);

  show(0, { step: 4, lines: [] });
  type('auris flash --no-build');
  const flashed = run('auris flash --no-build', shell);
  shell = flashed.shell;
  for (const line of flashed.lines) print(line, line.kind === 'box' ? 600 : 900);
  show(700, { board: 'resets' });
  show(1500, { board: 'runs' });

  show(0, { step: 5, lines: [] });
  type('auris monitor');
  show(700, { board: 'resets' });
  const fromBoard = (text: string, wait: number, pressed = now.pressed) => {
    now = { ...now, pressed };
    print({ text, kind: 'board' }, wait);
  };
  now = { ...now, board: 'runs' };
  fromBoard(bootText(), 400);
  fromBoard('ready', 1300);
  for (let i = 0; i < 2; i++) {
    fromBoard('start: Pressed', 450, true);
    fromBoard('start: Released', 900, false);
  }
  fromBoard('start: Pressed', 1000, true);
  fromBoard('start: LongPressed', 900);
  fromBoard('start: Released', 3200, false);
  return moments.filter(({ wait }) => wait > 0);
}

export const moments = play();
