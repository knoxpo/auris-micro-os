import type * as PageTree from 'fumadocs-core/page-tree';
import {
  Activity, AlarmClock, Binary, Blocks, Bluetooth, BookOpen, Boxes, Cable, CircuitBoard, Clock, Cpu,
  Download, Dices, FileCode, FileWarning, Fingerprint, FolderPlus, Gauge, GitBranch, Hammer, Hand,
  Layers, ListChecks, type LucideIcon, MemoryStick, Microchip, MonitorDot, Package, PackageCheck, Plug,
  Power, RefreshCw, Rocket, Ruler, ScrollText, ShieldCheck, Split, Stethoscope, Target, TriangleAlert,
  Users, Workflow, Zap,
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

const pages: Record<string, LucideIcon> = {
  '/docs': BookOpen,
  '/docs/installation': Download,
  '/docs/quick-start': Rocket,
  '/docs/how-it-works': Workflow,
  '/docs/status': ListChecks,
  '/docs/kernel/threads': Layers,
  '/docs/kernel/time': Clock,
  '/docs/kernel/primitives': Blocks,
  '/docs/kernel/interrupts': Zap,
  '/docs/kernel/flash-windows': Hand,
  '/docs/kernel/crash-records': FileWarning,
  '/docs/kernel/trace': Activity,
  '/docs/kernel/performance': Gauge,
  '/docs/sdk/package': Package,
  '/docs/sdk/hello': FileCode,
  '/docs/sdk/failures': TriangleAlert,
  '/docs/sdk/board-module': Plug,
  '/docs/boards': Target,
  '/docs/boards/profiles': Boxes,
  '/docs/boards/board-files': CircuitBoard,
  '/docs/boards/checks': ShieldCheck,
  '/docs/boards/esp32-devkit-v1': Microchip,
  '/docs/esp32/start-up': Power,
  '/docs/esp32/clock-and-timers': AlarmClock,
  '/docs/esp32/interrupts': Split,
  '/docs/esp32/serial-and-pins': Cable,
  '/docs/esp32/watchdog': ShieldCheck,
  '/docs/esp32/memory': MemoryStick,
  '/docs/contributing/branches': GitBranch,
  '/docs/contributing/test-board': Users,
  '/docs/contributing/scripts': ScrollText,
  '/docs/cli': BookOpen,
  '/docs/cli/first-project': FileCode,
  '/docs/cli/new': FolderPlus,
  '/docs/cli/build': Hammer,
  '/docs/cli/flash': Zap,
  '/docs/cli/monitor': MonitorDot,
  '/docs/cli/doctor': Stethoscope,
  '/docs/cli/build-report': Ruler,
  '/docs/cli/optional-code': PackageCheck,
  '/docs/connect': BookOpen,
  '/docs/connect/factory-data': Fingerprint,
  '/docs/connect/random-numbers': Dices,
  '/docs/connect/radio-copy': Bluetooth,
  '/docs/connect/size-test': Ruler,
  '/docs/ota': BookOpen,
  '/docs/ota/slots': Layers,
  '/docs/ota/trial': RefreshCw,
  '/docs/ota/image-format': Binary,
};

/** Give modules their marks and pages their icons. The tree comes from JSON, which has neither. */
export function withIcons(tree: PageTree.Root): PageTree.Root {
  const page = <T extends PageTree.Node>(node: T): T => {
    if (node.type === 'folder') return { ...node, children: node.children.map(page) };
    if (node.type !== 'page') return node;
    const Icon = pages[node.url] ?? Cpu;
    return { ...node, icon: <Icon /> };
  };
  return {
    ...tree,
    children: tree.children.map((node) =>
      node.type === 'folder' && typeof node.name === 'string'
        ? { ...page(node), icon: <ModuleMark name={node.name} /> }
        : page(node),
    ),
  };
}
