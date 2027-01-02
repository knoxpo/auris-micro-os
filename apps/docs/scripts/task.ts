import { docsDir } from './paths';

const bun = process.execPath;
function run(...cmd: string[]) {
  const result = Bun.spawnSync([bun, ...cmd], {
    cwd: docsDir,
    stdio: ['inherit', 'inherit', 'inherit'],
  });
  if (result.exitCode !== 0) process.exit(result.exitCode ?? 1);
}

const task = process.argv[2];
if (!['dev', 'generate', 'check', 'build'].includes(task)) throw new Error('Unknown docs task');
run('scripts/generate.ts');
if (task === 'dev') run('--bun', 'vite', ...process.argv.slice(3));
if (task === 'check') {
  run('x', 'tsc', '-p', 'tsconfig.json');
  run('test', 'src', 'scripts', 'os');
}
if (task === 'check' || task === 'build') {
  run('--bun', 'vite', 'build');
  run('scripts/static-routes.ts');
}
