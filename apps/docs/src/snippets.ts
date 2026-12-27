import data from './cli-data.json';
import { program } from './emulator';
import { boardFile, lampProgram } from './scene-files';

/** The budgets of a new project, as the real command reported them. */
export const budgets = [
  ...data.report.split('\n\n')[0].matchAll(/^ {2}(\S.*?) +(\d+) +(\d+) +\d+$/gm),
].map(([, name, bytes, limit]) => ({ name, bytes: Number(bytes), limit: Number(limit) }));

/**
 * Code on the product pages. `scripts/generate.ts` colours it with the pages, so that the site
 * does not have to load a highlighter.
 */
export const snippets = {
  program: { language: 'rust', code: program },
  boardFile: { language: 'toml', code: boardFile },
  lampProgram: { language: 'rust', code: lampProgram },
  report: {
    language: 'json',
    code: JSON.stringify(
      {
        report: {
          budgets: [
            { name: 'program', bytes: budgets[0].bytes, limit_bytes: budgets[0].limit, ok: true },
          ],
        },
      },
      null,
      2,
    ),
  },
};

export type SnippetName = keyof typeof snippets;
