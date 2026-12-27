/** A documentation page, rendered at build time. */
export interface Page {
  url: string;
  title: string;
  description: string;
  /** The section of the sidebar that lists the page. */
  section: string;
  /** Repository path of the Markdown file, for "Edit on GitHub". */
  source: string;
  /** The branch that holds the described code. Anything but `main` is shown as a note. */
  branch: string;
  /** Repository paths of the code that the page describes. */
  code: string[];
  toc: TocEntry[];
  /** Markdown rendered with raw HTML disabled. */
  html: string;
}

/** One heading in a page's table of contents. */
export interface TocEntry {
  title: string;
  url: string;
  depth: number;
}

/** What `scripts/generate.ts` writes and the site loads. */
export interface SiteData<Tree> {
  pages: Page[];
  search: Record<string, string>;
  tree: Tree;
  /** The coloured code of `snippets.ts`. */
  snippets: Record<string, string>;
}

/** One box of a `layers`, `states` or `map` block, or one step of a `steps` block. */
export interface BlockGroup {
  name: string;
  /** Short text beside the heading. */
  note?: string;
  /** Drawn as the subject of the figure. */
  primary: boolean;
  /** Column and row of a box in a `states` or `map` block. */
  at?: [column: number, row: number];
  parts: Array<{ name: string; href?: string; text: string }>;
}

/** A figure in a page. `scripts/blocks.ts` documents how to write one. */
export type Block =
  | { kind: 'layers' | 'steps' | 'states' | 'map'; title: string; groups: BlockGroup[] }
  | { kind: 'demo'; name: string; title: string };

/** Path of a page's Markdown version, written beside its route. */
export const markdownPath = (url: string) => (url === '/docs' ? '/docs/index.md' : `${url}.md`);

/** The note on a page whose code is not in `main` yet. */
export const branchNote = (branch: string) =>
  `The code on this page is finished on the branch ${branch}, and is not in main yet.`;
