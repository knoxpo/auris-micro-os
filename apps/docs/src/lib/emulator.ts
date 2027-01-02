import data from '@/data/cli-data.json';

/*
 * The `auris` command in the browser. Help texts, completions and the build report come from the
 * real command, through scripts/cli-data.ts. The other texts are those in tools/cli/src. Nothing
 * here compiles or writes anything.
 */

export interface Line {
  text: string;
  /** `box` is a result, `table` keeps its columns, and `asked` is a question with its answer. */
  kind: 'command' | 'out' | 'error' | 'board' | 'box' | 'table' | 'step' | 'dim' | 'asked';
}

export interface Shell {
  /** The project, once `auris new` has made it. */
  project?: string;
  /** Its file in `boards`, without the ending. */
  board?: string;
  /** Whether the shell is inside the project. */
  inside: boolean;
  /** The name of the program that is on the board. */
  flashed?: string;
}

/** A question of the command, with a list to choose from or a line to type. */
export interface Question {
  title: string;
  items?: Array<{ value: string; name: string; about: string }>;
  /** The item that is chosen at first. */
  first?: number;
  placeholder?: string;
  answer: (value: string) => Answer;
}

export interface Answer {
  shell: Shell;
  lines: Line[];
  /** What the board does next. */
  board?: 'restart' | 'restart and show' | 'restart on a full screen';
  question?: Question;
  clear?: boolean;
}

export interface Candidate {
  name: string;
  about: string;
}

export const PORT = '/dev/cu.usbserial-0001';
export const CANCELLED = 'Cancelled. Nothing was changed';
export const { commit } = data;
const TARGET = 'esp32-wroom-32';
const BOARDS = data.values['--board'].map(([name]) => name);
const PROFILES = [
  ['nano', '32-256 KiB'],
  ['lite', '512 KiB-1 MiB'],
  ['micro', '2 MiB'],
  ['micro-plus', '4-16 MiB'],
  ['edge', '32 MiB or more'],
];
const commands = data.commands.map(([name]) => name);
const help: Record<string, string> = data.help;
/** The commands of two words, such as those of `ota`. */
const groups: Record<string, string[][]> = data.groups;
const options: Record<string, Array<{ name: string; about: string; value: string }>> = data.options;
const values: Record<string, string[][]> = data.values;

const REGIONS = `  0x020000 to 0x100000  program and its record, slot A
  0x001000 to 0x012000  bootloader and empty slot choice
Kept
  0x000000 to 0x001000  reserved
  0x012000 to 0x020000  radio calibration and factory data
  0x100000 to end       slot B, settings, crash records and the rest`;

export const program = `use auris::{Duration, ThreadCx, println};

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}`;

function files({ project, board }: Shell): Record<string, string> {
  const wired = BOARDS.includes(board ?? '');
  return {
    'Cargo.toml': `[package]\nname = "${project}"\nversion = "0.1.0"\nedition = "2024"`,
    'auris.toml': `schema = 1\n\n[app]\nprofile = "micro"\nboard = "boards/${board}.toml"`,
    [`boards/${board}.toml`]: `schema = 1\n\n[board]\nname = "${wired ? 'ESP32 DevKit V1' : project}"\ntarget = "${TARGET}"`,
    'src/main.rs': program,
  };
}

/** What a board prints after a restart, before its first thread runs. */
export const bootText = (crash?: string) =>
  `Auris bootloader 0.1.0-preview.2, number 1\nslot A, version 0.1.0, Fallback${crash ? `\nlast crash: ${crash}` : ''}`;

/** Wrong usage, in the words of the real command. */
class Refused extends Error {
  constructor(
    message: string,
    readonly list?: string,
  ) {
    super(message);
  }
}

const line = (text: string, kind: Line['kind'] = 'out'): Line => ({ text, kind });

/** Letters to add, drop, change or swap to get from one word to the other. */
function distance(a: string, b: string) {
  const rows = [Array.from({ length: b.length + 1 }, (_, j) => j)];
  for (let i = 1; i <= a.length; i++) {
    rows.push([i]);
    for (let j = 1; j <= b.length; j++) {
      const change = a[i - 1] === b[j - 1] ? 0 : 1;
      let best = Math.min(rows[i - 1][j] + 1, rows[i][j - 1] + 1, rows[i - 1][j - 1] + change);
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1])
        best = Math.min(best, rows[i - 2][j - 2] + 1);
      rows[i].push(best);
    }
  }
  return rows[a.length][b.length];
}

/** The closest known word, if at most two typing mistakes and half of the word lie between. */
function didYouMean(word: string, known: string[]) {
  const plain = word.replace(/^-+/, '');
  const limit = Math.min(2, Math.floor(plain.length / 2));
  const [best] = known
    .map((name) => ({ name, far: distance(plain, name.replace(/^-+/, '')) }))
    .filter(({ far }) => far <= limit)
    .sort((a, b) => a.far - b.far);
  return best ? ` Did you mean ${best.name}?` : '';
}

function find(name: string) {
  if (commands.includes(name)) return name;
  throw new Refused(
    `there is no command ${name}.${didYouMean(name, data.names)} The commands are ${data.names.join(', ')}. See auris --help`,
  );
}

/** Commands that take one word beside their options. */
const words: Record<string, string> = { new: 'name', completion: 'shell', help: 'command' };

function parse(command: string, args: string[]) {
  const given = new Map<string, string>();
  let word: string | undefined;
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (!arg.startsWith('-') && words[command]) {
      if (word) throw new Refused(`\`${command}\` takes one ${words[command]}, but got ${word} and ${arg}`);
      word = arg;
      continue;
    }
    const [name, attached] = arg.split(/=(.*)/s);
    const option = options[command].find((known) => known.name === name);
    if (!option || (attached !== undefined && !option.value))
      throw new Refused(
        `\`${command}\` does not take ${arg}.${didYouMean(name, options[command].map((known) => known.name))} See auris ${command} --help`,
      );
    let value = '';
    if (option.value) {
      const next = args[i + 1];
      if (attached !== undefined) value = attached;
      else if (next && !next.startsWith('-')) value = args[++i];
      if (!value) throw new Refused(`${name} needs a value`);
    }
    if (given.has(name) && name !== '--locked') throw new Refused(`${name} is there twice`);
    given.set(name, value);
  }
  return { given, word };
}

function checkName(name: string, shell: Shell) {
  if (!/^[a-z][a-z0-9_-]*$/.test(name))
    throw new Refused(
      `"${name}" cannot be a project name. Start with a letter from a to z, and use only a to z, 0 to 9, - and _`,
    );
  if (name === 'auris')
    throw new Refused(
      'auris cannot be a project name, because the system itself has it. Choose another name, such as auris-app',
    );
  if (['test', 'build', 'core', 'std', 'loop', 'fn', 'examples'].includes(name))
    throw new Refused(
      `${name} cannot be a project name, because Rust, Cargo or Windows uses it. Choose another name, such as ${name}-app`,
    );
  if (name === shell.project || name === 'auris-micro-os')
    throw new Refused(`${name} exists already. Choose another name, or remove it first`);
}

function checkProfile(id: string) {
  if (id === 'micro') return;
  const ids = PROFILES.map(([name]) => name);
  if (values['--profile'].some(([name]) => name === id))
    throw new Refused(`the real command makes ${id} projects too, but this emulation has only micro. Use micro`);
  if (ids.includes(id)) throw new Refused(`the profile ${id} is planned and does not work yet. Use nano, lite or micro`);
  throw new Refused(
    `there is no profile ${id}. The profiles are ${ids.join(', ')}. Only nano, lite and micro work so far${didYouMean(id, ids).replace(' ', '. ')}`,
  );
}

function checkModule(target?: string, board?: string) {
  if (board && !BOARDS.includes(board))
    throw new Refused(
      board === TARGET
        ? `${board} is a target, not a board. Use --target ${board} instead of --board`
        : `there is no board ${board}.${didYouMean(board, BOARDS)} The boards are: ${BOARDS.join(', ')}`,
    );
  if (target && target !== TARGET)
    throw new Refused(
      BOARDS.includes(target)
        ? `${target} is a board, not a target. Use --board ${target} instead of --target`
        : `there is no target ${target}.${didYouMean(target, [TARGET])} The targets are: ${TARGET}`,
    );
}

/** `auris new`: asks for whatever is missing, one question after the other. */
function create(args: string[], shell: Shell): Answer {
  const { given, word } = parse('new', args);
  if (word) checkName(word, shell);
  const profile = given.get('--profile');
  if (profile) checkProfile(profile);
  checkModule(given.get('--target'), given.get('--board'));
  const complete =
    word && profile && (given.has('--target') || given.has('--board'));

  const finish = (name: string, module: string): Answer => {
    const board = BOARDS.includes(module) ? module : name;
    const again = `auris new ${name} --profile micro ${BOARDS.includes(module) ? '--board' : '--target'} ${module}`;
    return {
      shell: { ...shell, project: name, board, inside: false },
      lines: [
        line(`Created ${name}\n  profile  micro\n  target   ${TARGET}\n  board    boards/${board}.toml`, 'box'),
        ...(complete ? [] : [line(`The same without questions:\n  ${again}`)]),
        line(`Next:\n  cd ${name}\n  auris flash --monitor`),
      ],
    };
  };
  const askModule = (name: string): Answer => {
    const known = given.get('--board') ?? given.get('--target');
    if (known) return finish(name, known);
    const items = [...values['--board'], ...values['--target']].map(([value, about = '']) => ({ value, name: value, about }));
    return { shell, lines: [], question: { title: 'Which board do you have?', items, answer: (id) => finish(name, id) } };
  };
  const askProfile = (name: string): Answer => {
    if (profile) return askModule(name);
    const items = PROFILES.map(([id, flash]) => ({
      value: id,
      name: id,
      about: `${flash} of flash${id === 'micro' ? '' : values['--profile'].some(([name]) => name === id) ? ', not in this emulation' : ', planned'}`,
    }));
    const question: Question = {
      title: 'How much flash may it take?',
      items,
      first: 2,
      answer: (id) => {
        try {
          checkProfile(id);
        } catch (error) {
          return { shell, lines: [line((error as Error).message)], question };
        }
        return askModule(name);
      },
    };
    return { shell, lines: [], question };
  };
  if (word) return askProfile(word);
  const question: Question = {
    title: 'What is the project called?',
    placeholder: 'device',
    answer: (name) => {
      checkName(name, shell);
      return askProfile(name);
    },
  };
  return { shell, lines: [], question };
}

const check = (name: string, message = '') => `ok       ${name.padEnd(17)} ${message}`.trimEnd();

/** What one real build reported: the size of the program in KiB, and two times in seconds. */
const hello = { program: 41, seconds: ['13.90', '11.19'] };

/** The steps and the box of a build. */
export const built = (name: string, { program, seconds } = hello): Line[] => [
  line('Step 1 of 3  the program', 'step'),
  line(`   Compiling ${name} v0.1.0 (~/${name})\n    Finished \`release\` profile [optimized + debuginfo] target(s) in ${seconds[0]}s`, 'dim'),
  line('Step 2 of 3  the bootloader', 'step'),
  line(`   Compiling auris-bootloader-esp32 v0.1.0-preview.2\n    Finished \`release\` profile [optimized + debuginfo] target(s) in ${seconds[1]}s`, 'dim'),
  line('Step 3 of 3  checks and flash.bin', 'step'),
  line(
    `Built ${name} 0.1.0\n  profile     micro\n  target      ${TARGET}\n  program     ${program} of 704 KiB\n  bootloader  31 of 48 KiB\n  build ID    42aa695a3a9265e8\n  for flash   target/auris/flash.bin`,
    'box',
  ),
];

function menu(shell: Shell): Answer {
  const inside: Array<[name: string, about: string, args: string]> = [
    ['flash and monitor', 'Build, write it to the board, and show its output', 'flash --monitor'],
    ['build', 'Compile and check the program, without a board', 'build'],
    ['monitor', 'Restart the board and show its output', 'monitor'],
    ['monitor --screen', 'The same on a full screen, to scroll, search and pause', 'monitor --screen'],
    ['doctor', 'Check this computer and this project', 'doctor'],
    ['setup', 'Install the compiler and tools for the ESP32', 'setup'],
    ['new', 'Create another project', 'new'],
    ['help', 'Show every command', 'help'],
  ];
  const outside: typeof inside = [
    ['new', 'Create a project', 'new'],
    ['driver new', 'Start a driver of your own', 'driver new'],
    ['setup', 'Install the compiler and tools for the ESP32', 'setup'],
    ['doctor', 'Check this computer', 'doctor'],
    ['help', 'Show every command', 'help'],
  ];
  const lines = [line(`Auris Micro OS ${data.version.replace('auris ', '')}`)];
  if (shell.inside) lines.push(line(`Project ${shell.project}, profile micro, boards/${shell.board}.toml`));
  return {
    shell,
    lines,
    question: {
      title: 'What do you want to do?',
      items: (shell.inside ? inside : outside).map(([name, about, value]) => ({ value, name, about })),
      answer: (args) => {
        const next = auris(args.split(' '), shell);
        return { ...next, lines: [line(`$ auris ${args}`, 'dim'), ...next.lines] };
      },
    },
  };
}

function auris(args: string[], shell: Shell): Answer {
  const [name, ...rest] = args;
  if (!name) return menu(shell);
  if (name === '--version' || name === '-V') return { shell, lines: [line(data.version)] };
  if (args.includes('--help') || args.includes('-h'))
    return { shell, lines: [line(help[`${name} ${rest[0]}`] ?? help[name] ?? data.overview, 'table')] };
  const command = find(name);
  const group = groups[command]?.map(([sub]) => `${command} ${sub}`);
  if (group || ['test', 'bench', 'shell', 'start-key', 'provision', 'explain', 'add', 'publish'].includes(command)) {
    if (group && !rest[0])
      throw new Refused(`\`${command}\` needs one more word. Use ${group.map((full) => `\`auris ${full}\``).join(' or ')}`);
    const full = group ? `${command} ${rest[0]}` : command;
    if (group && !group.includes(full)) find(full);
    return {
      shell,
      lines: [line(help[full], 'table'), line(`The emulation only shows the help of \`auris ${full}\`. The real command does it.`, 'dim')],
    };
  }
  const project = () => {
    if (shell.inside && shell.project) return shell.project;
    throw new Refused(
      'there is no auris.toml in this folder or above it. Go to the folder of a project that `auris new` made',
    );
  };
  if (rest.includes('--json') || rest.includes('--no-input'))
    return { shell, lines: [line('The emulation leaves out --json and --no-input. The real command has both.', 'dim')] };
  if (command === 'new') return create(rest, shell);

  const { given, word } = parse(command, rest);
  if (given.has('--port') && given.get('--port') !== PORT)
    throw new Refused(`there is no port ${given.get('--port')}. Connect the board. USB adapters found: ${PORT}`);
  const show = given.has('--screen') ? 'restart on a full screen' : 'restart and show';
  switch (command) {
    case 'build':
      return { shell, lines: [...built(project()), line(data.report.replace(/\bdevice\b/g, project()), 'table')] };
    case 'flash': {
      const dry = given.has('--dry-run');
      const needs = ['--seconds', '--until', '--screen', '--save'];
      if (!given.has('--monitor') && needs.some((option) => given.has(option)))
        throw new Refused('--seconds, --until, --screen and --save need --monitor');
      if (dry && given.has('--monitor'))
        throw new Refused('--dry-run writes nothing, so there is nothing to show with --monitor');
      const lines = given.has('--no-build') ? [] : built(project());
      if (dry)
        return { shell, lines: [...lines, line(`Dry run. This would write ${project()} 0.1.0 to ${PORT}, in this order\n${REGIONS}`, 'box')] };
      return {
        shell: { ...shell, flashed: project() },
        lines: [
          ...lines,
          line('Writing 1 of 2: program and its record, slot A'),
          line('Writing 2 of 2: bootloader and empty slot choice'),
          line(`Wrote ${project()} 0.1.0 to ${PORT} and restarted the board\n${REGIONS}`, 'box'),
        ],
        board: given.has('--monitor') ? show : 'restart',
      };
    }
    case 'monitor':
      return { shell, lines: [], board: show };
    case 'setup':
      return {
        shell,
        lines: [
          line(
            `Auris needs these on this computer:\n\n${['rustup', 'Rust 1.100.1', 'ESP32 compiler 1.100.0.0', 'espflash 4.7.0'].map((part) => `  ${part.padEnd(26)} already there`).join('\n')}`,
            'table',
          ),
          line(
            given.has('--dry-run')
              ? 'This was only the plan. Nothing was installed'
              : 'Everything is there already. Nothing to install',
          ),
        ],
      };
    case 'doctor': {
      const port = given.has('--port');
      const lines = [
        check('rustup'),
        check('Rust', '1.100.1'),
        check('ESP32 compiler', '1.100.0.0, from the Auris release'),
        check('ESP32 linker', 'GCC 16.1.0_20260609'),
        check('espflash', '4.7.0, from the Auris release'),
        check('C linker'),
      ];
      if (shell.inside)
        lines.push(
          check('project settings', `profile micro, target ${TARGET}`),
          check('plain Cargo', 'uses the same compiler'),
          check('Auris source'),
          check('Auris release', 'local copy in ~/auris-micro-os'),
        );
      if (port)
        lines.push(
          check('board', `ESP32 on ${PORT}`),
          check('chip revision', `3.1, and ${TARGET} needs 3.0 or newer`),
          check('flash size', `4MB, and ${TARGET} needs 4MB`),
        );
      const hint = port ? '' : '. No board was contacted. To check one, which restarts it, add --port';
      return { shell, lines: [line(lines.join('\n'), 'table'), line(`USB adapters: ${PORT}${hint}\nNo problems found`)] };
    }
    case 'completion': {
      const shells = data.shells.map(([name]) => name);
      if (!word) throw new Refused(`the shell is missing. Use one of ${shells.join(', ')}`);
      if (!shells.includes(word))
        throw new Refused(`there is no completion for ${word}.${didYouMean(word, shells)} Use one of ${shells.join(', ')}`);
      return { shell, lines: [line(`This prints a script for ${word}. Here, completion is on already: just type.`, 'dim')] };
    }
    default:
      return { shell, lines: [line(word ? help[find(word)] : data.overview, 'table')] };
  }
}

/** Runs `next`, and turns wrong usage into the message of the real command. */
export function guarded(shell: Shell, next: () => Answer): Answer {
  try {
    return next();
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    return { shell, lines: [line(`error: ${error.message}`, 'error')] };
  }
}

/** Runs one line that the reader has typed. */
export function run(input: string, shell: Shell): Answer {
  const [command, ...args] = input.trim().split(/\s+/);
  const say = (text: string, kind?: Line['kind']): Answer => ({ shell, lines: [line(text, kind)] });
  const here = shell.inside ? files(shell) : undefined;
  switch (command) {
    case '':
      return { shell, lines: [] };
    case 'auris':
      return guarded(shell, () => auris(args, shell));
    case 'cd': {
      const folder = args[0]?.replace(/\/$/, '');
      if (folder && folder === shell.project && !shell.inside)
        return { shell: { ...shell, inside: true }, lines: [] };
      if (!folder || folder === '..' || folder === '~') return { shell: { ...shell, inside: false }, lines: [] };
      return say(`cd: no such folder: ${folder}`, 'error');
    }
    case 'ls':
      return say(here ? 'Cargo.toml  auris.toml  boards  src' : ['auris-micro-os', shell.project].filter(Boolean).join('  '));
    case 'cat':
      if (!here) return say('cat: go to a project first', 'error');
      return here[args[0]] !== undefined
        ? say(here[args[0]], 'table')
        : say(`cat: no such file. Try: ${Object.keys(here).join(', ')}`, 'error');
    case 'clear':
      return { shell, lines: [], clear: true };
    case 'help':
      return say('Here you can use auris, cd, ls, cat, clear and help. Type auris alone to choose from a list.');
    default:
      return say(`command not found: ${command}.${didYouMean(command, ['auris', 'cd', 'ls', 'cat', 'clear', 'help'])} Try: help`, 'error');
  }
}

/** The line that makes sense next, for a reader who does not know the command yet. */
export function suggestions(shell: Shell): string[] {
  if (!shell.project) return ['auris new', 'auris', 'auris doctor', 'auris --help'];
  if (!shell.inside) return [`cd ${shell.project}`, 'ls'];
  if (!shell.flashed) return ['auris flash --monitor', 'auris', 'auris build', 'cat src/main.rs'];
  return ['auris monitor --screen', 'auris monitor', 'auris', 'cat auris.toml'];
}

/** What could come at the end of the line, as the real command completes it. */
export function candidates(input: string, shell: Shell): Candidate[] {
  const all = input.split(/\s+/);
  const word = all[all.length - 1];
  const before = all.slice(0, -1);
  const fits = (list: string[][]) =>
    list.filter(([name]) => name.startsWith(word) && name !== word).map(([name, about = '']) => ({ name, about }));
  const project = shell.project ?? '';
  if (before.length === 0)
    return word
      ? fits([
          ['auris', 'The command line of Auris Micro OS'],
          ['cd', 'Go to a folder'],
          ['ls', 'List the files here'],
          ['cat', 'Show a file'],
          ['clear', 'Empty this screen'],
          ['help', 'What works here'],
        ])
      : [];
  if (before[0] === 'cd' && before.length === 1)
    return fits(shell.inside ? [['..', 'Out of the project']] : project ? [[project, 'Your project']] : []);
  if (before[0] === 'cat' && before.length === 1 && shell.inside) return fits(Object.keys(files(shell)).map((name) => [name]));
  if (before[0] !== 'auris') return [];
  if (before.length === 1) return fits(data.start);
  const [, command, ...used] = before;
  if (groups[command]) return used.length === 0 ? fits(groups[command]) : [];
  const known = options[command];
  if (!known) return [];
  const valuesOf = (option: string) => (option === '--port' ? [[PORT, 'The emulated board']] : (values[option] ?? []));
  const [name, attached] = word.split(/=(.*)/s);
  if (attached !== undefined) return fits(valuesOf(name).map(([value, about = '']) => [`${name}=${value}`, about]));
  const last = known.find((option) => option.name === used[used.length - 1]);
  if (last?.value) return fits(valuesOf(last.name));
  const first = used.some((other) => !other.startsWith('-'));
  const own = first ? [] : command === 'help' ? data.commands : command === 'completion' ? data.shells : [];
  const unused = known.filter((option) => !used.some((other) => other.split('=')[0] === option.name));
  return fits([...own, ...unused.map((option) => [option.name, option.about])]);
}

/** Puts a candidate in place of the word at the end of the line. */
export function accept(input: string, { name }: Candidate): string {
  return `${input.replace(/\S*$/, '')}${name} `;
}
