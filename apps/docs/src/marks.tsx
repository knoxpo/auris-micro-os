import type * as PageTree from 'fumadocs-core/page-tree';
import {
  Antenna,
  BookText,
  CircuitBoard,
  Cpu,
  GitBranch,
  Lightbulb,
  type LucideIcon,
  Package,
  Rocket,
  Search,
  SquareTerminal,
  Timer,
  Workflow,
} from 'lucide-react';
import type { ReactNode } from 'react';

/*
 * One mark for each module, drawn as a family: a solid tile, thick rounded strokes, and one small
 * square "core" that stands for the thing at work. They are icons, not logos, and none of them
 * stands in for the Auris glyph.
 */
const drawings: Record<string, ReactNode> = {
  // A chip with its contacts.
  'Auris Micro OS': (
    <>
      <path d="M18 7v6M30 7v6M18 35v6M30 35v6M7 18h6M7 30h6M35 18h6M35 30h6" />
      <rect x="13" y="13" width="22" height="22" rx="5" />
      <rect className="core" x="20" y="20" width="8" height="8" rx="2.5" />
    </>
  ),
  // The base, and the thread that runs on it.
  'Auris Kernel': (
    <>
      <path d="M8 38h32M8 28h32M12 11h8M12 18h8" />
      <rect className="core" x="27" y="9" width="11" height="11" rx="3" />
    </>
  ),
  // A prompt and its cursor.
  CLI: (
    <>
      <path d="m10 14 10 10-10 10" />
      <rect className="core" x="25" y="29" width="14" height="7" rx="2.5" />
    </>
  ),
  // A device that sends.
  'Auris Connect': (
    <>
      <path d="M11 23a14 14 0 0 1 14 14M11 11a26 26 0 0 1 26 26" />
      <rect className="core" x="9" y="30" width="9" height="9" rx="3" />
    </>
  ),
  // Two slots, and the way from one to the other.
  'Auris OTA': (
    <>
      <rect x="8" y="27" width="19" height="13" rx="4" />
      <rect className="core" x="21" y="8" width="19" height="13" rx="4" />
      <path d="M11 20v-1.500a5 5 0 0 1 3-4.500M37 28v1.500a5 5 0 0 1-3 4.500" />
    </>
  ),
};

/** The mark of a module. It fills its parent. */
export function ModuleMark({ name }: { name: string }) {
  return (
    <span className="au-mark" aria-hidden="true">
      <svg viewBox="0 0 48 48">{drawings[name]}</svg>
    </span>
  );
}

/** The icons of the groups in the sidebar. The pages in a group have none. */
const groups: Record<string, LucideIcon> = {
  'Getting started': Rocket,
  'Threads and time': Timer,
  'Working together': Workflow,
  'Looking inside': Search,
  'The chip below': Cpu,
  SDK: Package,
  Boards: CircuitBoard,
  Contributing: GitBranch,
  Commands: SquareTerminal,
  Reference: BookText,
  Radio: Antenna,
  Concepts: Lightbulb,
};

/** Turns each heading and the pages after it into a group that is open and can be closed. */
function grouped(nodes: PageTree.Node[], module: string): PageTree.Node[] {
  const result: PageTree.Node[] = [];
  let group: PageTree.Folder | undefined;
  for (const node of nodes) {
    if (node.type === 'separator') {
      const name = String(node.name);
      const Icon = groups[name] ?? Lightbulb;
      group = {
        type: 'folder',
        $id: `${module}/${name}`,
        name,
        icon: <Icon />,
        defaultOpen: true,
        children: [],
      };
      result.push(group);
    } else if (group) group.children.push(node);
    else result.push(node);
  }
  return result;
}

/** Pages that are not in the sidebar, shown there as a last group while the reader is on one. */
export interface Aside {
  /** The module that lists them, by its place. */
  module: number;
  title: string;
  pages: Array<{ title: string; url: string }>;
}

/** Give modules their marks and groups their icons. The tree comes from JSON, which has neither. */
export function withIcons(tree: PageTree.Root, aside?: Aside): PageTree.Root {
  const extra = (module: number): PageTree.Node[] =>
    aside?.module === module
      ? [
          { type: 'separator', name: aside.title },
          ...aside.pages.map(({ title, url }): PageTree.Item => ({ type: 'page', name: title, url })),
        ]
      : [];
  return {
    ...tree,
    children: tree.children.map((node, i) =>
      node.type === 'folder' && typeof node.name === 'string'
        ? {
            ...node,
            icon: <ModuleMark name={node.name} />,
            children: grouped([...node.children, ...extra(i)], node.name),
          }
        : node,
    ),
  };
}
