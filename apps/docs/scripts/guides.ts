import { existsSync } from 'node:fs';
import { readdir, readFile, stat } from 'node:fs/promises';
import { dirname, join, relative, resolve } from 'node:path';
import { branchNote, type Page, type TocEntry } from '../src/model';
import { checkCoverage, expandIndex, expandItems, type Known, linkNames } from './api';
import { describeBlocks, embedBlocks, extractBlocks } from './blocks';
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

/** A page, or a folder that opens and closes in the sidebar. A folder holds the pages below its path. */
type Entry = string | { title: string; folder: string; pages: Entry[] };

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
    const { title, folder } = entry;
    return [
      { type: 'meta', path: `${module}/${folder}/meta.json`, data: { title, pages, defaultOpen: true } },
      ...foldersIn(entry.pages, module),
    ];
  });

const folderOf = (module: Module) => `(${module.title.toLowerCase().replaceAll(' ', '-')})`;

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

function git(...args: string[]) {
  return Bun.spawnSync(['git', ...args], { cwd: root, stdout: 'ignore', stderr: 'ignore' })
    .exitCode === 0;
}

/**
 * Whether the code that a page describes is still there. A branch that this clone does not have
 * cannot be checked.
 */
function checkCode({ branch, code }: FrontMatter, path: string) {
  const ref =
    branch === 'main'
      ? undefined
      : [branch, `origin/${branch}`].find((name) => git('rev-parse', '--verify', '--quiet', name));
  if (branch !== 'main' && !ref) return;
  for (const file of code)
    if (ref ? !git('cat-file', '-e', `${ref}:${file}`) : !existsSync(join(root, file)))
      throw new Error(`${path} describes ${file}, which is not on ${branch}`);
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

/**
 * Check each link to a page, a heading or a file of the repository, and point it at its address.
 * Links are relative, as on GitHub.
 */
async function publishLinks(
  body: string,
  path: string,
  links: ReadonlyMap<string, string>,
  bodies: ReadonlyMap<string, string>,
) {
  for (const [whole, destination] of body.matchAll(/\]\(([^\s)]+)\)/g)) {
    if (/^https?:\/\//.test(destination)) continue;
    const [name, fragment] = destination.split('#');
    const target = name ? resolve(dirname(path), name) : path;
    if (!target.startsWith(`${root}/`) || !(await stat(target).catch(() => null)))
      throw new Error(`Broken link in ${path}: ${destination}`);
    if (fragment && target.endsWith('.md')) {
      const markdown = target === path ? body : (bodies.get(target) ?? (await readFile(target, 'utf8')));
      if (!headingIds(markdown).has(fragment))
        throw new Error(`Broken link in ${path}: ${destination}`);
    }
    if (!name) continue;
    if (target.startsWith(content) && !links.has(target))
      throw new Error(`Link to an unlisted page in ${path}: ${destination}`);
    const address = links.get(target) ?? `${repository}/blob/main/${relative(root, target)}`;
    body = body.replaceAll(whole, `](${address}${fragment ? `#${fragment}` : ''})`);
  }
  return body;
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
  const links = new Map(list.map((source) => [source.path, urlOf(source.page)]));
  const files: GuideFile[] = [
    { type: 'meta', path: 'meta.json', data: { pages: modules.map(folderOf) } },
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
      list.map(async ({ path }) => {
        const source = relative(root, path);
        return [path, { source, ...frontMatter(await readFile(path, 'utf8'), source) }] as const;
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
  for (const { path, page, section } of list) {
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
