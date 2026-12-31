import { existsSync } from 'node:fs';
import { readdir, readFile, stat } from 'node:fs/promises';
import { dirname, join, relative, resolve } from 'node:path';
import { branchNote, type Page, type TocEntry, type Version } from '../src/model';
import { checkCoverage, expandIndex, expandItems, type Known, linkNames } from './api';
import { describeBlocks, embedBlocks, extractBlocks, isFigure } from './blocks';
import { highlightHtml } from './highlight';
import { docsDir, repository, root } from './paths';

const content = join(docsDir, 'content/docs');

/** A page before the Fumadocs loader has given it its address. */
export type PageData = Omit<Page, 'url'> & {
  /** The page as Markdown, with links to the site. */
  markdown: string;
  /** Plain text for the search index. */
  text: string;
};

/** A file for the Fumadocs loader: a page, or the `meta.json` of a folder. */
export type GuideFile =
  | { type: 'page'; path: string; data: PageData }
  | {
      type: 'meta';
      path: string;
      data: { title?: string; description?: string; pages?: string[]; root?: boolean; defaultOpen?: boolean };
    };

/** The top of a page: what it describes, and where that code is. */
interface FrontMatter {
  description: string;
  branch: string;
  code: string[];
}

interface Source {
  path: string;
  /** Loader path, which decides the address. */
  page: string;
  section: string;
}

/** A page, or a folder that opens and closes in the sidebar. A folder holds the pages below its path.
 * One that is `closed` opens by itself only for its own pages. */
type Entry = string | { title: string; folder: string; closed?: boolean; pages: Entry[] };

interface Section {
  title: string;
  pages: Entry[];
}

interface Module {
  title: string;
  description: string;
  sections: Section[];
}

const pagesIn = (entries: Entry[]): string[] =>
  entries.flatMap((entry) => (typeof entry === 'string' ? entry : pagesIn(entry.pages)));

/** The `meta.json` of each folder in the sidebar. Fumadocs names the pages from their folder on. */
const foldersIn = (entries: Entry[], module: string): GuideFile[] =>
  entries.flatMap((entry) => {
    if (typeof entry === 'string') return [];
    const pages = entry.pages.map((inner) => {
      const path = typeof inner === 'string' ? inner : inner.folder;
      if (!path.startsWith(`${entry.folder}/`)) throw new Error(`${path} is not in ${entry.folder}`);
      return path.slice(entry.folder.length + 1);
    });
    const { title, folder, closed } = entry;
    return [
      { type: 'meta', path: `${module}/${folder}/meta.json`, data: { title, pages, defaultOpen: !closed } },
      ...foldersIn(entry.pages, module),
    ];
  });

/** The change log is the page of the repository, and also the text of each release on GitHub. */
const changelog: Source = {
  path: join(root, 'CHANGELOG.md'),
  page: '(changelog)/changelog.md',
  section: 'Releases',
};

/** Its title and text, with what a reader of the site needs to know at once. */
export function readChangelog(text: string) {
  const match = /^# (.+)\n([\s\S]*)$/.exec(text);
  if (!match) throw new Error('Expected a title in CHANGELOG.md');
  return {
    data: { description: 'Every version, with what it brought and what it cannot do yet.', branch: 'main', code: [] },
    title: match[1],
    body: match[2].replace(/^## Unreleased\n+(?=## |$(?![\s\S]))/m, '## Unreleased\n\nNothing yet.\n\n'),
  };
}

/** Every version in the change log, newest first. Each starts with a line about its release. */
export function versionsOf(page: { html: string; toc: TocEntry[] }): Version[] {
  return page.toc
    .filter(({ title, depth }) => depth === 2 && title !== 'Unreleased')
    .map(({ title, url }) => {
      const start = page.html.slice(page.html.indexOf(`id="${url.slice(1)}"`));
      const line = /^[^>]*>[^<]*<\/h2>\s*<p[^>]*>(Released [^.<]+|Not released yet|Never released)/.exec(start);
      if (!line) throw new Error(`CHANGELOG.md does not say whether ${title} is released`);
      return { name: title, url: `/docs/changelog${url}`, state: line[1], released: line[1].startsWith('Released') };
    });
}

export const folderOf = (module: Pick<Module, 'title'>) => `(${module.title.toLowerCase().replaceAll(' ', '-')})`;

/** The pages that `content/docs/meta.json` lists. A page that it does not list is an error. */
async function sources() {
  const { modules }: { modules: Module[] } = JSON.parse(
    await readFile(join(content, 'meta.json'), 'utf8'),
  );
  const list = modules.flatMap((module) =>
    module.sections.flatMap(({ title, pages }) =>
      pagesIn(pages).map(
        (slug): Source => ({
          path: join(content, `${slug}.md`),
          page: `${folderOf(module)}/${slug}.md`,
          section: title,
        }),
      ),
    ),
  );
  const listed = new Set(list.map((source) => source.path));
  const unlisted = (await readdir(content, { recursive: true })).filter(
    (name) => name.endsWith('.md') && !listed.has(join(content, name)),
  );
  if (unlisted.length) throw new Error(`Add ${unlisted.join(', ')} to content/docs/meta.json`);
  return { list, modules };
}

const urlOf = (page: string) =>
  `/docs/${page
    .replace(/\([^/]+\)\//g, '')
    .replace(/\.md$/, '')
    .replace(/(^|\/)index$/, '')}`.replace(/\/$/, '');

function git(cwd: string, ...args: string[]) {
  return Bun.spawnSync(['git', ...args], { cwd, stdout: 'ignore', stderr: 'ignore' })
    .exitCode === 0;
}

/**
 * Whether a file is on a branch, as this clone has it or as fetched from `origin`. Either of the two
 * may be old. A branch that this clone does not have cannot be checked, so the answer is yes.
 */
export function isOnBranch(branch: string, file: string, cwd = root) {
  if (branch === 'main') return existsSync(join(cwd, file));
  const refs = [`origin/${branch}`, branch].filter((ref) => git(cwd, 'rev-parse', '--verify', '--quiet', ref));
  return !refs.length || refs.some((ref) => git(cwd, 'cat-file', '-e', `${ref}:${file}`));
}

/** Whether the code that a page describes is still there. */
function checkCode({ branch, code }: FrontMatter, path: string) {
  for (const file of code)
    if (!isOnBranch(branch, file)) throw new Error(`${path} describes ${file}, which is not on ${branch}`);
}

function frontMatter(text: string, path: string) {
  const match = /^---\n([\s\S]+?)\n---\n+# (.+)\n([\s\S]*)$/.exec(text);
  if (!match) throw new Error(`Expected front matter and a title in ${path}`);
  const data = Bun.YAML.parse(match[1]) as Partial<FrontMatter>;
  if (!data.description || !data.branch || !data.code?.length)
    throw new Error(`Expected description, branch and code in the front matter of ${path}`);
  checkCode(data as FrontMatter, path);
  return { data: data as FrontMatter, title: match[2], body: match[3] };
}

const headingIds = (markdown: string) =>
  new Set(
    [
      ...Bun.markdown.html(markdown, { headings: { ids: true } }).matchAll(/<h[1-6] id="([^"]+)"/g),
    ].map((match) => match[1]),
  );

/** A link, perhaps with a title. Code stands first, so that it is passed over. */
const linkOrCode =
  /^```[\s\S]*?^```|(?<!`)(`+)(?!`)[^\n]+?(?<!`)\1(?!`)|\]\(([^\s)]+)( +"[^"\n]*")?\)/gm;

/**
 * Check each link to a page, a heading or a file of the repository, and point it at its address.
 * Links are relative, as on GitHub.
 */
export async function publishLinks(
  body: string,
  path: string,
  links: ReadonlyMap<string, string>,
  /** The pages whose text is not only what their file has. */
  bodies: ReadonlyMap<string, string> = new Map(),
): Promise<string> {
  let published = '';
  let end = 0;
  for (const match of body.matchAll(linkOrCode)) {
    const [whole, , destination, caption = ''] = match;
    if (isFigure(whole)) {
      // The links in a figure are links. Without its first mark it is not a fence, so they are found.
      published += `${body.slice(end, match.index)}\`${await publishLinks(whole.slice(1), path, links, bodies)}`;
      end = match.index + whole.length;
    }
    if (!destination || /^https?:\/\//.test(destination)) continue;
    const [name, fragment] = destination.split('#');
    const target = name ? resolve(dirname(path), name) : path;
    if (!target.startsWith(`${root}/`) || !(await stat(target).catch(() => null)))
      throw new Error(`Broken link in ${path}: ${destination}`);
    if (fragment && target.endsWith('.md')) {
      const markdown = bodies.get(target) ?? (await readFile(target, 'utf8'));
      if (!headingIds(markdown).has(fragment))
        throw new Error(`Broken link in ${path}: ${destination}`);
    }
    if (!name) continue;
    if (target.startsWith(`${content}/`) && !links.has(target))
      throw new Error(`Link to an unlisted page in ${path}: ${destination}`);
    const address = links.get(target) ?? `${repository}/blob/main/${relative(root, target)}`;
    published += `${body.slice(end, match.index)}](${address}${fragment ? `#${fragment}` : ''}${caption})`;
    end = match.index + whole.length;
  }
  return published + body.slice(end);
}

/** The address of each heading in code. `flash_window` and `FlashWindow` differ only by a number. */
const codeIds = (markdown: string): Map<string, string> =>
  new Map(
    Array.from(
      Bun.markdown
        .html(markdown, { headings: { ids: true } })
        .matchAll(/<h[1-6] id="([^"]+)"><code>([^<]+)<\/code></g),
      ([, id, name]) => [`\`${name}\``, id] as const,
    ),
  );

/** Wide tables scroll inside the page on a phone, as Fumadocs does for MDX tables. */
const scrollableTables = (html: string) =>
  html
    .replaceAll('<table>', '<div class="au-table-scroll"><table>')
    .replaceAll('</table>', '</table></div>');

const tableOfContents = (html: string): TocEntry[] =>
  Array.from(html.matchAll(/<h([23]) id="([^"]+)">([\s\S]*?)<\/h\1>/g), (match) => ({
    depth: Number(match[1]),
    url: `#${match[2]}`,
    title: match[3]
      .replace(/<[^>]+>/g, '')
      .replaceAll('&lt;', '<')
      .replaceAll('&gt;', '>')
      .replaceAll('&quot;', '"')
      .replaceAll('&amp;', '&'),
  }));

/** Every page and folder of the site, for the Fumadocs loader. */
export async function guideFiles(): Promise<GuideFile[]> {
  const { list, modules } = await sources();
  const links = new Map([...list, changelog].map((source) => [source.path, urlOf(source.page)]));
  const files: GuideFile[] = [
    { type: 'meta', path: 'meta.json', data: { pages: [...modules.map(folderOf), '(changelog)'] } },
    {
      type: 'meta',
      path: '(changelog)/meta.json',
      data: { title: 'Changelog', description: 'Every version', root: true, pages: ['changelog'] },
    },
    // Each module is a root folder, picked from the menu at the top of the sidebar.
    ...modules.map(
      (module): GuideFile => ({
        type: 'meta',
        path: `${folderOf(module)}/meta.json`,
        data: {
          title: module.title,
          description: module.description,
          root: true,
          pages: module.sections.flatMap(({ title, pages }) => [
            `---${title}---`,
            ...pages.map((entry) => (typeof entry === 'string' ? entry : entry.folder)),
          ]),
        },
      }),
    ),
    ...modules.flatMap((module) =>
      module.sections.flatMap(({ pages }) => foldersIn(pages, folderOf(module))),
    ),
  ];
  const known: Known[] = [];
  const pages = new Map(
    await Promise.all(
      [...list, changelog].map(async ({ path }) => {
        const source = relative(root, path);
        const file = await readFile(path, 'utf8');
        const parts = path === changelog.path ? readChangelog(file) : frontMatter(file, source);
        return [path, { source, ...parts }] as const;
      }),
    ),
  );
  const bodies = new Map([...pages].map(([path, { body, source }]) => [path, expandItems(body, source, known)]));
  const ids = new Map([...new Set(known.map(({ page }) => page))].map((page) => [page, codeIds(bodies.get(join(root, page)) ?? '')]));
  const idOf = (page: string, heading: string) => {
    const id = ids.get(page)?.get(heading);
    if (!id) throw new Error(`No heading ${heading} on ${page}`);
    return id;
  };
  for (const [path, body] of bodies) bodies.set(path, expandIndex(body, pages.get(path)?.source ?? '', known, idOf));
  checkCoverage(known, [...bodies.values()].join('\n'));
  const addresses = new Map<string, string>();
  for (const { name, page, heading } of known) {
    if (addresses.has(name)) throw new Error(`Two reference pages explain ${name}`);
    addresses.set(name, `${links.get(join(root, page))}#${idOf(page, heading)}`);
  }
  for (const { path, page, section } of [...list, changelog]) {
    const { data, title, source } = pages.get(path) as NonNullable<ReturnType<typeof pages.get>>;
    const body = bodies.get(path) ?? '';
    const { text, blocks } = extractBlocks(await publishLinks(body, path, links, bodies), source);
    const rendered = linkNames(scrollableTables(
      highlightHtml(
        Bun.markdown.html(text, {
          headings: { ids: true },
          noHtmlBlocks: true,
          noHtmlSpans: true,
          tagFilter: true,
        }),
      ),
    ), addresses, urlOf(page));
    const described = describeBlocks(text, blocks);
    const note = data.branch === 'main' ? '' : `> ${branchNote(data.branch)}\n\n`;
    files.push({
      type: 'page',
      path: page,
      data: {
        ...data,
        title,
        section,
        source,
        toc: tableOfContents(rendered),
        html: embedBlocks(rendered, blocks),
        markdown: `# ${title}\n\n${note}${described.trim()}\n`,
        text: Bun.markdown.render(described, {
          paragraph: (children) => `${children}\n`,
          heading: (children) => `${children}\n`,
        }),
      },
    });
  }
  return files;
}
