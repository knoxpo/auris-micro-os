import meta from '../content/docs/meta.json';
import { release } from '../src/install';
import { markdownPath } from '../src/model';
import { comparePage, installPage, products, repository } from '../src/products';

/** A page as the files for AI agents need it. */
export interface AgentPage {
  url: string;
  title: string;
  description: string;
  /** The title of its module, or nothing for the change log. */
  module?: string;
  markdown: string;
}

const site = 'https://auris.knoxpo.com';

/** The modules that an agent can pass over when it only wants to use Auris. */
const optional = ['Contributing'];

const intro = `# Auris Micro OS

> A small real-time operating system in Rust for microcontrollers: a kernel with threads and priorities, drivers, a command line tool, and updates with a way back.

- It runs on one chip today, the ESP32. The documentation is exact about it.
- ${release.published ? `The newest release is ${release.version}.` : 'There is no release yet. The `auris` command is built from the repository.'}
- "Planned" and "tested" do not mean that a program can use something. [Where the project stands](${site}${markdownPath('/docs/status')}) says what is finished.
- The code is at ${repository}, under the Mozilla Public License 2.0. The examples are under MIT or Apache-2.0.`;

/** Links that also work outside the site. */
const absolute = (markdown: string) => markdown.replaceAll('](/docs', `](${site}/docs`);

/** `llms.txt`: what Auris is, and every page with its address, in the order of the sidebar. */
export function llmsList(pages: AgentPage[]) {
  const line = ({ title, url, description }: AgentPage) =>
    `- [${title}](${site}${markdownPath(url)}): ${description}`;
  const groups = meta.modules
    .filter(({ title }) => !optional.includes(title))
    .map(
      ({ title, description }) =>
        `## ${title}\n\n${description}.\n\n${pages.filter((page) => page.module === title).map(line).join('\n')}`,
    );
  const own = [...products, comparePage, installPage]
    .map(({ url, title, description }) => `- [${title}](${site}${url}): ${description}`)
    .join('\n');
  const rest = pages.filter(({ module }) => !module || optional.includes(module)).map(line).join('\n');
  return `${intro}
- All pages below in one file: ${site}/llms-full.txt

${groups.join('\n\n')}

## Product pages

They need a browser with JavaScript.

${own}

## Optional

${rest}
`;
}

/** `llms-full.txt`: the text of every page, one after the other. */
export const llmsFull = (pages: AgentPage[]) =>
  `${intro}
- This file holds every page of the documentation. The list of them is ${site}/llms.txt

${pages
  .map(({ url, markdown }) => `---\n\nSource: ${site}${url}\n\n${absolute(markdown).trim()}`)
  .join('\n\n')}
`;
