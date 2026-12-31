import { expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { isOnBranch } from '../scripts/guides';

test('an old local branch does not hide a file that is on origin', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'guides-'));
  const git = (...args: string[]) => {
    const result = Bun.spawnSync(['git', '-c', 'user.name=t', '-c', 'user.email=t@t.test', '-c', 'commit.gpgsign=false', ...args], { cwd });
    expect(result.exitCode).toBe(0);
  };
  git('init', '-q');
  git('commit', '-q', '--allow-empty', '-m', 'old');
  git('branch', 'phase/9');
  await writeFile(join(cwd, 'new'), '');
  git('add', 'new');
  git('commit', '-q', '-m', 'new');
  git('update-ref', 'refs/remotes/origin/phase/9', 'HEAD');
  expect(isOnBranch('phase/9', 'new', cwd)).toBe(true);
  expect(isOnBranch('phase/9', 'gone', cwd)).toBe(false);
  expect(isOnBranch('phase/8', 'gone', cwd)).toBe(true);
  await rm(cwd, { recursive: true });
});
