import { expect, test } from 'bun:test';
import { complete, CREATE, run, type Shell } from './emulator';

const text = (input: string, shell: Shell = { inside: false }) =>
  run(input, shell)
    .lines.map((line) => line.text)
    .join('\n');
const inside: Shell = { project: 'device', inside: true };

// The expected texts were printed by the real command.
test('says what the real command says', () => {
  expect(text(CREATE)).toBe(
    'Created device\n  profile  micro\n  target   esp32-wroom-32\n  board    boards/device.toml\nNext: cd device && auris build',
  );
  expect(text('auris build', inside)).toBe(
    'Built device 0.1.0\n  profile     micro\n  target      esp32-wroom-32\n  program     81 of 704 KiB\n  bootloader  23 KiB\n  for flash   target/auris/flash.bin',
  );
  expect(text('auris test')).toBe(
    'error: there is no command test. The commands are new, build, flash, monitor and doctor. See auris --help',
  );
  expect(text('auris new x --profile nano --target esp32-wroom-32')).toBe(
    'error: the profile nano is planned and does not work yet. Use micro',
  );
  expect(text('auris doctor', inside)).toContain(
    'ok       project settings  profile micro, target esp32-wroom-32',
  );
});

test('refuses what the real command refuses', () => {
  expect(text('auris flash')).toStartWith('error: there is no auris.toml');
  expect(text('auris new Device --profile micro')).toContain('cannot be a project name');
  expect(text('auris new d --profile micro --target esp32-wroom-32')).toContain('Add --os-path');
  expect(text('auris flash --dry-run --monitor', inside)).toContain('nothing to show');
  expect(text('auris build --fast', inside)).toContain('`build` does not take --fast');
  expect(run('auris flash --dry-run', inside).board).toBeUndefined();
  expect(run('auris flash --monitor', inside).board).toBe('restart and show');
});

test('completes a word that is clear', () => {
  expect(complete('auris fl', inside)).toBe('auris flash ');
  expect(complete('cd de', inside)).toBe('cd device ');
  expect(complete('auris --mo', inside)).toBe('auris --monitor ');
  expect(complete('auris m', inside)).toBe('auris m');
});
