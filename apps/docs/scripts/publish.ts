import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { docsDir } from './paths';

/*
 * Checks and builds the site, and puts it on the branch that GitHub Pages serves, as one commit.
 * The workflow `publish-site.yml` starts this after each change on main, and a person can too. It
 * touches no other branch, and no file outside dist/.
 */
const branch = 'gh-pages';
const domain = 'auris.knoxpo.com';
const dist = join(docsDir, 'dist');
const index = join(await mkdtemp(join(tmpdir(), 'auris-pages-')), 'index');

function run(cmd: string[], env: Record<string, string> = {}, show = false) {
  const result = Bun.spawnSync(cmd, {
    cwd: docsDir,
    env: { ...process.env, ...env },
    stdout: show ? 'inherit' : 'pipe',
    stderr: 'inherit',
  });
  if (result.exitCode !== 0) throw new Error(`${cmd.slice(0, 3).join(' ')} failed`);
  return result.stdout?.toString().trim() ?? '';
}

if (run(['git', 'status', '--porcelain', '.'])) throw new Error('Commit the changes first');
run([process.execPath, 'scripts/task.ts', 'check'], { DOCS_BASE: '/' }, true);
// Without this file, GitHub Pages leaves out names that begin with an underscore.
await writeFile(join(dist, '.nojekyll'), '');
// Each publish replaces the whole branch. Without this file, GitHub Pages forgets the domain.
await writeFile(join(dist, 'CNAME'), `${domain}\n`);

const source = run(['git', 'rev-parse', '--short', 'HEAD']);
const from = run(['git', 'ls-remote', 'origin', `refs/heads/${branch}`]).split('\t')[0];
if (from) run(['git', 'fetch', '--quiet', 'origin', `refs/heads/${branch}`]);
const files = { GIT_INDEX_FILE: index };
run(['git', `--work-tree=${dist}`, 'add', '--all', '--force', dist], files);
const tree = run(['git', 'write-tree'], files);
const commit = run([
  'git', 'commit-tree', tree, ...(from ? ['-p', from] : []), '-m', `Publish the documentation site from ${source}`,
]);
run(['git', 'push', 'origin', `${commit}:refs/heads/${branch}`], {}, true);
console.log(`Published ${source}. GitHub Pages shows it in a minute or two.`);
