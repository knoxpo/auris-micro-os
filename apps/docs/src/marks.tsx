import type * as PageTree from 'fumadocs-core/page-tree';
import {
  Antenna,
  ArrowRightLeft,
  BookText,
  CircuitBoard,
  CodeXml,
  Cpu,
  Hammer,
  LayoutGrid,
  Lightbulb,
  ListChecks,
  type LucideIcon,
  Package,
  Plug,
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
  // A window, and what runs in it.
  'Auris OS': (
    <>
      <rect x="7" y="9" width="34" height="30" rx="6" />
      <path d="M7 18h34" />
      <rect className="core" x="14" y="24" width="12" height="9" rx="2.5" />
    </>
  ),
  // The base, and the thread that runs on it.
  'Auris Kernel': (
    <>
      <path d="M8 38h32M8 28h32M12 11h8M12 18h8" />
      <rect className="core" x="27" y="9" width="11" height="11" rx="3" />
    </>
  ),
  // A plug that goes into the part.
  'Auris Drivers': (
    <>
      <path d="M17 8v8M31 8v8M12 16h24v6a12 12 0 0 1-24 0ZM24 34v7" />
      <rect className="core" x="20" y="19" width="8" height="8" rx="2.5" />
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
  // Boxes to build with.
  'Auris Packages': (
    <>
      <rect x="8" y="25" width="15" height="15" rx="4" />
      <rect x="25" y="25" width="15" height="15" rx="4" />
      <rect className="core" x="16.5" y="8" width="15" height="15" rx="4" />
    </>
  ),
  // A shop with its awning.
  'Auris Marketplace': (
    <>
      <path d="M11 9h26l4 10a5 5 0 0 1-8.500 2.500a5 5 0 0 1-8.500 0a5 5 0 0 1-8.500 0A5 5 0 0 1 7 19ZM11 26v13h26V26" />
      <rect className="core" x="20" y="29" width="8" height="10" rx="2.5" />
    </>
  ),
  // A branch that goes back to the trunk.
  Contributing: (
    <>
      <path d="M14 14v20M14 30c0-7 20-4 20-12" />
      <circle cx="14" cy="10" r="4" />
      <circle cx="14" cy="38" r="4" />
      <rect className="core" x="29" y="8" width="10" height="10" rx="3" />
    </>
  ),
  // The versions in a row, with the newest on top.
  Changelog: (
    <>
      <path d="M26 13h14M26 26h14M26 38h10M13 21v13" />
      <circle cx="13" cy="38" r="4" />
      <rect className="core" x="8" y="8" width="10" height="10" rx="3" />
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
  Checks: ListChecks,
  'In a program': CodeXml,
  Inside: Search,
  'All drivers': LayoutGrid,
  'Use a driver': Plug,
  'Make a driver': Hammer,
  'Port a driver': ArrowRightLeft,
  Testing: ListChecks,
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

/** Give modules their marks and groups their icons. The tree comes from JSON, which has neither. */
export function withIcons(tree: PageTree.Root): PageTree.Root {
  return {
    ...tree,
    children: tree.children.map((node) =>
      node.type === 'folder' && typeof node.name === 'string'
        ? {
            ...node,
            icon: <ModuleMark name={node.name} />,
            children: grouped(node.children, node.name),
          }
        : node,
    ),
  };
}
