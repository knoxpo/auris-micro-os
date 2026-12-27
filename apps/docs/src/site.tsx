import type * as PageTree from 'fumadocs-core/page-tree';
import { Cpu, type LucideIcon, Radio, RefreshCw, Terminal } from 'lucide-react';
import type { CSSProperties } from 'react';
import dark from '../../../brand/logos/auris-micro-os-dark.svg';
import light from '../../../brand/logos/auris-micro-os-light.svg';

export const repository = 'https://github.com/knoxpo/auris-micro-os';

/** The full lockup. The brand guide asks for at least 160 px in width. */
export function Logo({ className = '' }: { className?: string }) {
  return (
    <span className="inline-flex">
      <img src={light} alt="Auris Micro OS" className={`${className} min-w-40 dark:hidden`} />
      <img src={dark} alt="Auris Micro OS" className={`${className} min-w-40 not-dark:hidden`} />
    </span>
  );
}

export function Footer() {
  return (
    <footer className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t pt-6 text-xs text-fd-muted-foreground">
      <p>
        © 2026{' '}
        <a href="https://knoxpo.com" className="hover:text-fd-foreground">
          Knoxpo Solutions
        </a>
      </p>
      <p>The logo and colours are a v1.0 proposal, not yet approved.</p>
    </footer>
  );
}

const icons: Record<string, LucideIcon> = {
  'Auris Micro OS': Cpu,
  CLI: Terminal,
  'Auris Connect': Radio,
  'Auris OTA': RefreshCw,
};

export function ModuleIcon({ name }: { name: string }) {
  const Icon = icons[name] ?? Cpu;
  return (
    <span className="au-tile" style={{ '--au-tone': 'var(--color-fd-primary)' } as CSSProperties}>
      <Icon />
    </span>
  );
}

/** Give the modules their icons. The tree comes from JSON, which cannot hold them. */
export const withIcons = (tree: PageTree.Root): PageTree.Root => ({
  ...tree,
  children: tree.children.map((node) =>
    node.type === 'folder' && typeof node.name === 'string'
      ? { ...node, icon: <ModuleIcon name={node.name} /> }
      : node,
  ),
});
