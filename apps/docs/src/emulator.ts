/*
 * The `auris` command in the browser. Its texts are those of the real command, in tools/cli/src,
 * and of the real board. Nothing here compiles or writes anything.
 */

export interface Line {
  text: string;
  kind: 'command' | 'out' | 'error' | 'board';
}

export interface Shell {
  /** The project, once `auris new` has made it. */
  project?: string;
  /** Whether the shell is inside the project. */
  inside: boolean;
  /** The name of the program that is on the board. */
  flashed?: string;
}

export interface Answer {
  shell: Shell;
  lines: Line[];
  /** What the board does next. */
  board?: 'restart' | 'restart and show';
  clear?: boolean;
}

export const PORT = '/dev/cu.usbserial-0001';
const TARGET = 'esp32-wroom-32';
export const CREATE = `auris new device --profile micro --target ${TARGET} --os-path auris-micro-os`;

const PROFILES = `Profiles, with their planned budget for the whole flash:
  1  nano        32-256 KiB      planned
  2  lite        512 KiB-1 MiB   planned
  3  micro       2 MiB
  4  micro-plus  4-16 MiB        planned
  5  edge        32 MiB or more  planned`;

const HELP = `The command line of Auris Micro OS.

usage: auris new <name> --profile <ID> --target <ID> [options]
       auris build [--locked]
       auris flash [options]
       auris monitor [options]
       auris doctor [--port <PORT>]`;

const REGIONS = `  0x020000 to 0x100000  program and its record, slot A
  0x001000 to 0x012000  bootloader and empty slot choice
Kept
  0x000000 to 0x001000  reserved
  0x012000 to 0x020000  radio calibration and factory data
  0x100000 to end       slot B, settings, crash records and the rest`;

const program = `use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}`;

const files = (name: string): Record<string, string> => ({
  'Cargo.toml': `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2024"`,
  'auris.toml': `schema = 1\n\n[app]\nprofile = "micro"\nboard = "boards/${name}.toml"`,
  [`boards/${name}.toml`]: `# No wiring yet.\n[board]\nname = "${name}"\ntarget = "${TARGET}"`,
  'src/main.rs': program,
});

/** What a board prints after a restart, before its first thread runs. */
export const bootText = (crash?: string) =>
  `Auris bootloader 0.0.0\nslot A, version 0.1.0, Fallback${crash ? `\nlast crash: ${crash}` : ''}`;

class Refused extends Error {}

/** The options of a command, or an error in the words of the real one. */
function parse(command: string, args: string[], values: string[], flags: string[]) {
  const options = new Map<string, string>();
  const names: string[] = [];
  for (let i = 0; i < args.length; i++) {
    const [name, attached] = args[i].split(/=(.*)/s);
    if (values.includes(name)) {
      const value = attached ?? (args[i + 1]?.startsWith('-') ? undefined : args[++i]);
      if (!value) throw new Refused(`${name} needs a value`);
      options.set(name, value);
    } else if (flags.includes(args[i])) options.set(args[i], '');
    else if (args[i].startsWith('-') || command !== 'new' || names.length)
      throw new Refused(`\`${command}\` does not take ${args[i]}. See auris --help`);
    else names.push(args[i]);
  }
  return { options, name: names[0] };
}

const built = (name: string) =>
  `Built ${name} 0.1.0\n  profile     micro\n  target      ${TARGET}\n  program     81 of 704 KiB\n  bootloader  23 KiB\n  for flash   target/auris/flash.bin`;

const check = (name: string, message = '') => `ok       ${name.padEnd(17)} ${message}`.trimEnd();

function auris(args: string[], shell: Shell): Answer {
  const out = (...texts: string[]): Line[] => texts.map((text) => ({ text, kind: 'out' }));
  const [command, ...rest] = args;
  if (args.includes('--help') || args.includes('-h')) return { shell, lines: out(HELP) };
  if (!command) throw new Refused('a command is missing, such as `auris new`. See auris --help');
  const project = () => {
    if (shell.inside && shell.project) return shell.project;
    throw new Refused(
      'there is no auris.toml in this folder or above it. Go to the folder of a project that `auris new` made',
    );
  };
  switch (command) {
    case 'new': {
      const { options, name } = parse(command, rest, ['--profile', '--target', '--board', '--os-path'], []);
      if (!name) throw new Refused('the name is missing, such as in `auris new device`');
      if (!/^[a-z][a-z0-9_-]*$/.test(name))
        throw new Refused(
          `"${name}" cannot be a project name. Start with a letter from a to z, and use only a to z, 0 to 9, - and _`,
        );
      const profile = options.get('--profile');
      if (!profile) throw new Refused(`${PROFILES}\nerror: --profile is missing. Use --profile micro`);
      if (['nano', 'lite', 'micro-plus', 'edge'].includes(profile))
        throw new Refused(`the profile ${profile} is planned and does not work yet. Use micro`);
      if (profile !== 'micro')
        throw new Refused(
          `there is no profile ${profile}. The profiles are nano, lite, micro, micro-plus, edge. Only micro works so far`,
        );
      const board = options.get('--board');
      if (board && board !== 'esp32-devkit-v1')
        throw new Refused(`there is no board ${board}. The boards are: esp32-devkit-v1`);
      const target = options.get('--target') ?? (board && TARGET);
      if (!target) throw new Refused(`--target is missing. The targets are: ${TARGET}`);
      if (target !== TARGET) throw new Refused(`there is no target ${target}. The targets are: ${TARGET}`);
      if (!options.has('--os-path'))
        throw new Refused(
          'Auris has no release yet, so a project needs a local copy of it. Add --os-path with the folder of the Auris repository that this command was built from',
        );
      if (shell.project === name)
        throw new Refused(`${name} exists already. Choose another name, or remove it first`);
      return {
        shell: { ...shell, project: name, inside: false },
        lines: out(
          `Created ${name}\n  profile  micro\n  target   ${TARGET}\n  board    boards/${board ?? name}.toml\nNext: cd ${name} && auris build`,
        ),
      };
    }
    case 'build':
      parse(command, rest, [], ['--locked']);
      return { shell, lines: out(built(project())) };
    case 'flash': {
      const { options } = parse(command, rest, ['--port', '--seconds', '--until'], ['--no-build', '--dry-run', '--monitor', '--locked']);
      const dry = options.has('--dry-run');
      if (dry && options.has('--monitor'))
        throw new Refused('--dry-run writes nothing, so there is nothing to show with --monitor');
      const name = project();
      const first = options.has('--no-build') ? [] : out(built(name));
      if (dry)
        return {
          shell,
          lines: [...first, ...out(`Dry run. This would write ${name} 0.1.0 to ${PORT}, in this order\n${REGIONS}`)],
        };
      return {
        shell: { ...shell, flashed: name },
        lines: [
          ...first,
          ...out(
            'Writing 1 of 2: program and its record, slot A',
            'Writing 2 of 2: bootloader and empty slot choice',
            `Wrote ${name} 0.1.0 to ${PORT} and restarted the board\n${REGIONS}`,
          ),
        ],
        board: options.has('--monitor') ? 'restart and show' : 'restart',
      };
    }
    case 'monitor':
      parse(command, rest, ['--port', '--seconds', '--until'], ['--no-reset']);
      return { shell, lines: [], board: 'restart and show' };
    case 'doctor': {
      const { options } = parse(command, rest, ['--port'], []);
      const lines = [
        check('rustup'),
        check('Rust', '1.100.1'),
        check('ESP32 compiler', '1.100.0.0'),
        check('ESP32 linker'),
        check('espflash', '4.7.0'),
      ];
      if (shell.inside)
        lines.push(
          check('project settings', `profile micro, target ${TARGET}`),
          check('Auris source'),
          check('Auris release', 'local copy in /Users/you/auris-micro-os'),
        );
      if (options.has('--port'))
        lines.push(
          check('board', `ESP32 on ${options.get('--port')}`),
          check('chip revision', `3.1, and ${TARGET} needs 3.0 or newer`),
          check('flash size', `4MB, and ${TARGET} needs 4MB`),
        );
      const hint = options.has('--port')
        ? ''
        : '. No board was contacted. To check one, which restarts it, add --port';
      return { shell, lines: out(...lines, `USB adapters: ${PORT}${hint}`, 'No problems found') };
    }
    default:
      throw new Refused(
        `there is no command ${command}. The commands are new, build, flash, monitor and doctor. See auris --help`,
      );
  }
}

/** Runs one line that the reader has typed. */
export function run(input: string, shell: Shell): Answer {
  const [command, ...args] = input.trim().split(/\s+/);
  const say = (text: string, kind: Line['kind'] = 'out'): Answer => ({ shell, lines: [{ text, kind }] });
  const here = shell.inside && shell.project ? files(shell.project) : undefined;
  switch (command) {
    case '':
      return { shell, lines: [] };
    case 'auris':
      try {
        return auris(args, shell);
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        const text = error.message;
        return say(text.includes('\nerror: ') ? text : `error: ${text}`, 'error');
      }
    case 'cd':
      if (args[0] === shell.project && shell.project && !shell.inside)
        return { shell: { ...shell, inside: true }, lines: [] };
      if (!args[0] || args[0] === '..' || args[0] === '~')
        return { shell: { ...shell, inside: false }, lines: [] };
      return say(`cd: no such folder: ${args[0]}`, 'error');
    case 'ls':
      return say(here ? 'Cargo.toml  auris.toml  boards  src' : ['auris-micro-os', shell.project].filter(Boolean).join('  '));
    case 'cat':
      return here?.[args[0]] !== undefined
        ? say(here[args[0]])
        : say(here ? `cat: no such file. Try: ${Object.keys(here).join(', ')}` : 'cat: go to a project first', 'error');
    case 'clear':
      return { shell, lines: [], clear: true };
    case 'help':
      return say('Here you can use auris, cd, ls, cat, clear and help. Try: auris --help');
    default:
      return say(`command not found: ${command}. Try: help`, 'error');
  }
}

/** The line that makes sense next, for a reader who does not know the command yet. */
export function suggestions(shell: Shell): string[] {
  if (!shell.project) return [CREATE, 'auris doctor', 'auris --help'];
  if (!shell.inside) return [`cd ${shell.project}`, 'ls'];
  if (!shell.flashed) return ['auris flash --monitor', 'cat src/main.rs', 'auris flash --dry-run'];
  return ['auris monitor', `auris doctor --port ${PORT}`, 'cat auris.toml'];
}

const words = ['auris', 'new', 'build', 'flash', 'monitor', 'doctor', '--monitor', '--dry-run', '--no-build', '--profile', '--target', '--board', '--os-path', '--port', '--help', 'micro', TARGET, 'esp32-devkit-v1', 'auris-micro-os', 'src/main.rs', 'auris.toml', 'Cargo.toml', 'clear', 'help'];

/** Completes the last word, as the Tab key does. */
export function complete(input: string, shell: Shell): string {
  const [, before, last] = /^(.*?)(\S*)$/.exec(input) ?? ['', '', ''];
  const found = [...words, ...(shell.project ? [shell.project] : [])].filter((word) => last && word.startsWith(last));
  return found.length === 1 ? `${before}${found[0]} ` : input;
}
