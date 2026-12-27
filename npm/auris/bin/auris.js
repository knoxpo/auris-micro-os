#!/usr/bin/env node
// Starts the `auris` program from the package that npm installed for this system.
'use strict';

const { spawn } = require('node:child_process');
const { constants } = require('node:os');
const { dirname, join } = require('node:path');

// A terminal sends Ctrl-C to both. Only the command may act on it, so that `auris monitor` ends with
// its own exit code. Without a terminal, another program may have sent it to this process alone.
const terminal = [process.stdin, process.stdout, process.stderr].some((stream) => stream.isTTY);
let child;
process.on('SIGINT', () => {
  if (!terminal) child?.kill('SIGINT');
});

const system = `${process.platform}-${process.arch}`;
const name = `${require('../package.json').name}-${system}`;

let folder;
try {
  folder = dirname(require.resolve(`${name}/package.json`));
} catch {
  console.error(
    `auris: the package ${name} is not installed.\n` +
      `Either there is no auris for ${system}, or npm left the package out. ` +
      'It does that with --omit=optional and --no-optional.\n' +
      'The install script does not need npm: https://github.com/knoxpo/auris-micro-os/blob/main/docs/install.md',
  );
  process.exit(1);
}

const program = join(folder, process.platform === 'win32' ? 'auris.exe' : 'auris');
child = spawn(program, process.argv.slice(2), { stdio: 'inherit' });
// These reach only this process if another program sends them.
for (const signal of ['SIGTERM', 'SIGHUP']) process.on(signal, () => child.kill(signal));
child.on('error', (error) => {
  console.error(`auris: could not start ${program}: ${error.message}`);
  process.exit(1);
});
child.on('exit', (code, signal) => {
  process.exit(signal ? 128 + constants.signals[signal] : code);
});
