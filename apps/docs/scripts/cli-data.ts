import { join, resolve } from 'node:path';
import { docsDir, root } from './paths';

/**
 * Takes the help texts, completions and build report of the emulated command line from the real
 * `auris` command, and writes them to src/data/cli-data.json. Run it again when the command changes:
 *
 *     bun scripts/cli-data.ts <path to auris> <output of `auris build` in a new project> <commit>
 *
 * It contacts no board: help and completion open no port.
 */
const [auris, report, commit] = process.argv.slice(2);
if (!auris || !report || !commit) throw new Error('usage: cli-data.ts <auris> <build output> <commit>');
const program = resolve(auris);
const ask = (...args: string[]) => {
  const result = Bun.spawnSync([program, ...args], { cwd: root, stdin: 'ignore' });
  if (result.exitCode !== 0) throw new Error(`auris ${args.join(' ')}: ${result.stderr}`);
  return result.stdout.toString().trimEnd();
};
const complete = (...args: string[]) =>
  ask('__complete', ...args)
    .split('\n')
    .filter(Boolean)
    .map((line) => line.split('\t') as [name: string, about?: string]);

const start = complete('');
const commands = start.filter(([name]) => !name.startsWith('--'));
/** Such as `key`, `sign`, `install` and `recover` of `ota`. */
const groups = Object.fromEntries(
  ['board', 'driver', 'inspect', 'marketplace', 'ota', 'time', 'tools'].map((name) => [name, complete(name, '').filter(([sub]) => !sub.startsWith('--'))]),
);
const help = Object.fromEntries([
  ...commands.map(([name]) => [name, ask(name, '--help')]),
  ...Object.entries(groups).flatMap(([name, subs]) =>
    subs.map(([sub]) => [`${name} ${sub}`, ask(name, sub, '--help')]),
  ),
]);
const options = Object.fromEntries(
  commands.map(([name]) => [
    name,
    complete(name, '--').map(([option, about = '']) => ({
      name: option,
      about,
      // Such as `<PORT>`, which only the help text shows.
      value: new RegExp(`^  ${option} (<[A-Z]+>)`, 'm').exec(help[name])?.[1] ?? '',
    })),
  ]),
);
const text = await Bun.file(report).text();
const data = {
  commit,
  version: ask('--version'),
  overview: ask('--help'),
  start,
  commands,
  groups,
  /** Every command as the overview lists it. */
  names: [...ask('--help').split('\n\n')[2].matchAll(/^  ([a-z-]+(?: [a-z-]+)?) {2,}/gm)].map(([, name]) => name),
  help,
  options,
  values: Object.fromEntries(
    ['--profile', '--board', '--target'].map((option) => [option, complete('new', option, '')]),
  ),
  shells: complete('completion', '').filter(([name]) => !name.startsWith('--')),
  report: text.slice(text.indexOf('Budgets ')).trimEnd(),
};
await Bun.write(join(docsDir, 'src/data/cli-data.json'), `${JSON.stringify(data, null, 2)}\n`);
console.log(`${commands.length} commands from ${data.version}, commit ${commit}.`);
