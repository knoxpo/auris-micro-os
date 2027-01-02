import { expect, test } from 'bun:test';
import { accept, type Answer, candidates, run, type Shell } from './emulator';

const home: Shell = { inside: false };
const inside: Shell = { project: 'device', board: 'esp32-devkit-v1', inside: true };
const said = (answer: Answer) => answer.lines.map((line) => line.text).join('\n');
const text = (input: string, shell = home) => said(run(input, shell));
const names = (input: string, shell = home) => candidates(input, shell).map(({ name }) => name).join(' ');

// The expected texts were printed by the real command, at the commit in cli-data.json.
test('says what the real command says', () => {
  expect(text('auris biuld')).toBe(
    'error: there is no command biuld. Did you mean build? The commands are new, build, flash, monitor, test, bench, shell, board check, board init, driver new, driver test, inspect pins, inspect memory, inspect crashes, inspect tasks, inspect power, ota key, ota sign, ota install, ota recover, start-key, provision, time set, time zone, explain, add, publish, marketplace add, marketplace list, marketplace remove, setup, doctor, tools list, tools use, tools remove, completion, help. See auris --help',
  );
  expect(text('auris flash --mointor', inside)).toBe(
    'error: `flash` does not take --mointor. Did you mean --monitor? See auris flash --help',
  );
  expect(text('auris new x --profile micor')).toBe(
    'error: there is no profile micor. The profiles are nano, lite, micro, micro-plus, edge. Only nano, lite and micro work so far. Did you mean micro?',
  );
  expect(text('auris build', inside)).toContain(
    'Built device 0.1.0\n  profile     micro\n  target      esp32-wroom-32\n  program     41 of 704 KiB\n  bootloader  31 of 48 KiB',
  );
  expect(text('auris ota')).toBe(
    'error: `ota` needs one more word. Use `auris ota key` or `auris ota sign` or `auris ota install` or `auris ota recover`',
  );
  expect(text('auris ota sig')).toContain('there is no command ota sig. Did you mean ota sign?');
  // Only explained here, and it says so.
  expect(text('auris ota install x.ota')).toContain('The emulation only shows the help of `auris ota install`');
  expect(text('auris add sensor')).toContain('The emulation only shows the help of `auris add`');
  expect(text('auris inspect crashes --help')).toContain('crash');
  expect(text('auris new x --profile lite')).toContain('this emulation has only micro');
  expect(text('auris setup --dry-run')).toContain('  ESP32 compiler 1.100.0.0   already there');
  expect(text('auris doctor')).toContain('ok       Rust              1.100.1\n');
  expect(text('auris erase')).not.toContain('Did you mean');
});

test('asks for what is missing in auris new', () => {
  const name = run('auris new', home).question;
  expect(name?.title).toBe('What is the project called?');
  const flash = name?.answer('device').question;
  expect(flash?.title).toBe('How much flash may it take?');
  expect(flash?.items?.[flash.first ?? 0].name).toBe('micro');
  // A planned profile says so, and asks again.
  const again = flash?.answer('edge');
  expect(again && said(again)).toContain('is planned and does not work yet');
  expect(again?.question?.title).toBe(flash?.title);
  const board = flash?.answer('micro').question;
  expect(board?.items?.map((item) => item.name)).toEqual(['esp32-devkit-v1', 'esp32-wroom-32']);
  const done = board?.answer('esp32-devkit-v1');
  expect(done && said(done)).toContain('board    boards/esp32-devkit-v1.toml');
  expect(done?.shell.project).toBe('device');
  expect(() => name?.answer('Device')).toThrow('cannot be a project name');
});

test('opens a list when auris is alone', () => {
  expect(run('auris', home).question?.items).toHaveLength(5);
  const menu = run('auris', inside).question;
  expect(menu?.items).toHaveLength(8);
  expect(menu?.answer('flash --monitor').board).toBe('restart and show');
  expect(menu?.answer('monitor --screen').board).toBe('restart on a full screen');
});

// The same cases as in tools/cli/src/completion.rs.
test('completes as the real command does', () => {
  expect(names('auris f')).toBe('flash');
  expect(names('auris --')).toBe('--version --help');
  expect(names('auris new device --profile ')).toBe('nano lite micro');
  expect(names('auris new --profile=m')).toBe('--profile=micro');
  expect(names('auris new --board ')).toBe('esp32-devkit-v1');
  expect(names('auris new --board=esp32-devkit-v1 --b')).toBe('');
  expect(names('auris new --target e')).toBe('esp32-wroom-32');
  expect(names('auris ota s')).toBe('sign');
  expect(names('auris help mo')).toBe('monitor');
  expect(names('auris help monitor mo')).toBe('');
  expect(names('auris completion ')).toBe('bash zsh fish powershell --json --no-input --help');
  expect(names('auris flash --n')).toBe('--no-build --no-input');
  expect(names('auris flash --seconds ')).toBe('');
  expect(names('auris nonsense ')).toBe('');
});

test('completes the shell around it too', () => {
  expect(names('a')).toBe('auris');
  expect(names('cd d', { ...inside, inside: false })).toBe('device');
  expect(names('cat src', inside)).toBe('src/main.rs');
  expect(accept('auris fl', { name: 'flash', about: '' })).toBe('auris flash ');
});
