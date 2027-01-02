import { computed, signal } from '@joinbud/delta';
import { useDeltaValue } from '@joinbud/delta-react';
import { inject, service } from '@joinbud/di';
import { useInject } from '@joinbud/react';
import { ArrowDown, ArrowUp, ArrowUpDown, Check, ChevronLeft, ChevronRight, Download, FolderOpen, House, Image, Info as InfoIcon, Layers, LayoutGrid, List, Monitor, NotebookText, PanelRight } from 'lucide-react';
import { Fragment, type KeyboardEvent, type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { AppMenu } from '../catalog.tsx';
import { arrange, type Grouping, kind, type Sort, weight } from '../../core/files.ts';
import { FileView } from '../../platform/file-view.ts';
import { type FixtureNode, home } from '../../platform/fixtures.ts';
import { useBubble } from '../../prism/bubble.tsx';
import { copyItem, useContextMenu } from '../../prism/context-menu.tsx';
import { Button, Dialog, Glass, IconButton, MenuButton, type MenuItem, onScrolled, Segmented } from '../../prism/components.tsx';
import { FileArt } from '../../prism/icons.tsx';
import { useTravel } from '../../prism/motion.ts';
import { useWindowWidth } from '../../prism/window-width.ts';

/** For now: browses the fixture tree read-only. Swap in the filesystem service once there is one. */
export const FilesState = service(
  () => {
    const path = signal<readonly string[]>(['Documents']);
    const { view, info, arrangement } = inject(FileView);
    /** Whether the window has room for the info pane. */
    const roomy = signal(false);
    const selected = signal<string | null>(null);
    const groups = computed(() => {
      let at: FixtureNode = home;
      for (const part of path()) at = at.children!.find((n) => n.name === part)!;
      return arrange(at.children!, arrangement.value(), new Date());
    });
    /** In the order they are seen. */
    const entries = computed(() => groups().flatMap((g) => g.items));
    const sortBy = (sort: Sort) => arrangement.update((a) => ({ ...a, sort, reverse: a.sort === sort && !a.reverse }));
    const go = (next: readonly string[]) => { path.set(next); selected.set(null); };
    return { path: path.asReadonly(), view, info, arrangement, roomy, selected, groups, entries, sortBy, go };
  },
  { name: 'FilesState' },
);

const places = [
  ['Home', [], House], ['Desktop', ['Desktop'], Monitor], ['Documents', ['Documents'], NotebookText],
  ['Downloads', ['Downloads'], Download], ['Pictures', ['Pictures'], Image], ['Projects', ['Projects'], Layers],
] as const;
/** The places a small screen keeps within reach of a thumb. The rest are one press further, under Places. */
const tabs: readonly string[] = ['Documents', 'Downloads', 'Pictures'];

const sorts: readonly (readonly [Sort, string])[] = [['name', 'Name'], ['date', 'Date changed'], ['size', 'Size'], ['kind', 'Kind']];
const groupings: readonly (readonly [Grouping, string])[] = [['none', 'No groups'], ['kind', 'Group by kind'], ['date', 'Group by date']];
type State = ReturnType<typeof FilesState.factory>;
/** Choosing the same order again turns it round. */
const arranging = ({ arrangement, sortBy }: State): MenuItem[] => {
  const { sort, reverse, group } = arrangement.value.peek();
  const Way = reverse ? ArrowUp : ArrowDown;
  return [
    ...sorts.map(([id, label]): MenuItem => ({ label: `Sort by ${label.toLowerCase()}`, icon: id === sort ? <Way size={15} /> : null, checked: id === sort, run: () => sortBy(id) })),
    { label: 'Reverse order', icon: reverse ? <Check size={15} /> : null, checked: reverse, run: () => arrangement.update((a) => ({ ...a, reverse: !a.reverse })) }, 'separator',
    ...groupings.map(([id, label]): MenuItem => ({ label, icon: id === group ? <Check size={15} /> : null, checked: id === group, run: () => arrangement.update((a) => ({ ...a, group: id })) })),
  ];
};

const viewing = (state: State): MenuItem[] => {
  const { view, info, roomy } = state;
  const tick = (on: boolean) => (on ? <Check size={15} /> : null);
  return [
    ...([['grid', 'As icons'], ['list', 'As list']] as const).map(([id, label]) => ({ label, icon: tick(view.value.peek() === id), checked: view.value.peek() === id, run: () => view.set(id) })),
    'separator', ...arranging(state), 'separator',
    { label: 'Info pane', icon: tick(info.value.peek()), checked: info.value.peek(), disabled: !roomy.peek(), run: () => info.set(!info.value.peek()) },
  ];
};

export const filesMenus: AppMenu[] = [
  {
    label: 'View',
    items: (app) => viewing(app.get(FilesState)),
  },
  {
    label: 'Go',
    items: (app) => {
      const { path, go } = app.get(FilesState);
      return [
        { label: 'Up one folder', disabled: !path.peek().length, run: () => go(path.peek().slice(0, -1)) }, 'separator',
        ...places.map(([label, to, Icon]) => ({ label, icon: <Icon size={15} />, run: () => go(to) })),
      ];
    },
  },
];

const size = (node: FixtureNode) => (node.children ? `${node.children.length} ${node.children.length === 1 ? 'item' : 'items'}` : `${weight(node)} bytes`);
const date = (node: FixtureNode) => new Date(node.modified).toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });

/** About the chosen file or folder, or about the folder that is open. */
function Info({ node, title, count, where }: { node: FixtureNode | undefined; title: string; count: number; where: string }) {
  return (
    <>
      <FileArt folder={!node || !!node.children} type={node?.name.split('.').at(-1)} size={84} />
      <h2>{node?.name ?? title}</h2>
      {node?.text !== undefined && <pre>{node.text}</pre>}
      {node
        ? <dl><dt>Kind</dt><dd>{kind(node)}</dd><dt>{node.children ? 'Contents' : 'Size'}</dt><dd>{size(node)}</dd><dt>Changed</dt><dd>{date(node)}</dd><dt>Location</dt><dd className="mono">{where}</dd></dl>
        : <p className="secondary">{count} {count === 1 ? 'item' : 'items'}</p>}
    </>
  );
}

/** Any place without a tab of its own counts as Places. */
function Tabs({ path, go }: { path: readonly string[]; go: (to: readonly string[]) => void }) {
  const bar = useRef<HTMLElement>(null);
  const own = places.filter(([name]) => tabs.includes(name));
  const at = own.findIndex(([name]) => name === path[0]);
  const { bubble, onPointerDown } = useBubble(bar, at < 0 ? own.length : at);
  return (
    <Glass as="nav" box={bar} className="tab-bar" aria-label="Places" onPointerDown={onPointerDown}>
      {own.map(([name, to, Icon]) => <button key={name} type="button" aria-current={name === path[0] || undefined} onClick={() => go(to)}><Icon size={20} />{name}</button>)}
      <MenuButton label="All places" className={at < 0 ? 'here' : ''} items={places.map(([name, to, Icon]) => ({ label: name, icon: <Icon size={16} />, run: () => go(to) }))}><FolderOpen size={20} />Places</MenuButton>
      {bubble}
    </Glass>
  );
}

export function FilesView() {
  const state = useInject(FilesState);
  const width = useWindowWidth();
  const [path, view, selected, entries, groups] = [useDeltaValue(state.path), useDeltaValue(state.view.value), useDeltaValue(state.selected), useDeltaValue(state.entries), useDeltaValue(state.groups)];
  const [info, { sort, reverse, group }] = [useDeltaValue(state.info.value), useDeltaValue(state.arrangement.value)];
  useEffect(() => state.roomy.set(width === 'wide'), [width]);
  const list = useRef<HTMLDivElement>(null);
  const title = path.at(-1) ?? 'Home';
  const current = entries.find((e) => e.name === selected);
  const scroller = useRef<HTMLDivElement>(null);
  useTravel(list, path.join('/'), path.length);
  useLayoutEffect(() => { scroller.current!.scrollTop = 0; }, [path]);
  const where = ['/home/demo', ...path].join('/');
  const [asked, setAsked] = useState(false);
  const menu = useContextMenu();
  const about = (node: FixtureNode) => menu(node.name, () => {
    state.selected.set(node.name);
    return [
      ...(node.children ? [{ label: 'Open', icon: <FolderOpen size={15} />, run: () => { open(node); } }] : []),
      { label: 'Show info', icon: <InfoIcon size={15} />, run: () => { if (width === 'wide') state.info.set(true); else setAsked(true); } }, 'separator',
      copyItem('Copy name', node.name), copyItem('Copy path', `${where}/${node.name}`),
    ];
  });
  const place = (to: readonly string[]) => menu(to[0] ?? 'Home', () => [{ label: 'Open', icon: <FolderOpen size={15} />, run: () => state.go(to) }, copyItem('Copy path', ['/home/demo', ...to].join('/'))]);
  /** The menu key acts on the chosen file, and a click beside the files on the folder. */
  const onFolder = (e: MouseEvent) => {
    if ((e.nativeEvent as PointerEvent).pointerType === '' && current) { about(current)(e); return; }
    menu(title, () => [...(path.length ? [{ label: 'Up one folder', icon: <ChevronLeft size={15} />, run: () => state.go(path.slice(0, -1)) }, 'separator' as const] : []), ...viewing(state), 'separator', copyItem('Copy path', where)])(e);
  };
  const open = (node: FixtureNode) => node.children && state.go([...path, node.name]);

  const onKeyDown = (e: KeyboardEvent) => {
    const now = entries.findIndex((n) => n.name === selected);
    const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: view === 'grid' ? 1 : 0, ArrowLeft: view === 'grid' ? -1 : 0 }[e.key];
    /** The nearest file in the next row. Groups end their rows early, so this looks at where things are. */
    const beyond = (way: number) => {
      const places = entries.map((n, i) => { const { offsetTop: top, offsetLeft: left } = document.getElementById(`file-${n.name}`)!; return { i, top, left }; });
      const from = places[now]!;
      const ahead = places.filter((p) => (p.top - from.top) * way > 0).sort((a, b) => (a.top - b.top) * way || Math.abs(a.left - from.left) - Math.abs(b.left - from.left));
      return ahead[0]?.i ?? now;
    };
    let to: number | undefined;
    if (step) to = now < 0 ? 0 : view === 'grid' && (e.key === 'ArrowDown' || e.key === 'ArrowUp') ? beyond(step) : now + step;
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = entries.length - 1;
    else if (e.key === 'Enter' && current) open(current);
    else if (e.key === 'Backspace' && path.length) state.go(path.slice(0, -1));
    else return;
    e.preventDefault();
    const target = to === undefined ? undefined : entries[to];
    if (target) {
      state.selected.set(target.name);
      document.getElementById(`file-${target.name}`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  return (
    <div className="files">
      {width !== 'narrow' && (
        <nav className="sidebar" aria-label="Places">
          {places.map(([name, to, Icon]) => (
            <button key={name} type="button" aria-current={to.join('/') === path.join('/') || undefined} onContextMenu={place(to)} onClick={() => state.go(to)}><Icon size={16} />{name}</button>
          ))}
        </nav>
      )}
      <div className="files-main">
        <div className="toolbar">
          <Glass><IconButton label="Up one folder" data-back disabled={!path.length} onClick={() => state.go(path.slice(0, -1))}><ChevronLeft size={20} /></IconButton></Glass>
          {width === 'narrow' && <Glass className="bar-title" aria-hidden="true">{title}</Glass>}
          <Glass as="nav" className="breadcrumbs" aria-label="Path">
            {['Home', ...path].map((name, i, all) => (
              <span key={all.slice(0, i + 1).join('/')}>
                {i > 0 && <ChevronRight size={13} aria-hidden="true" />}
                <button type="button" aria-current={i === all.length - 1 ? 'page' : undefined} onClick={() => state.go(path.slice(0, i))}>{name}</button>
              </span>
            ))}
          </Glass>
          <Glass className="tools">
          <MenuButton label="Sort and group" className="icon-button" items={() => arranging(state)}><ArrowUpDown size={16} /></MenuButton>
          <Segmented label="View" value={view} onChange={(v) => state.view.set(v)} options={[['grid', <LayoutGrid key="g" size={15} aria-label="Grid" />], ['list', <List key="l" size={15} aria-label="List" />]]} />
          {width === 'wide' && <IconButton label="Info pane" title="Info pane" aria-pressed={info} onClick={() => state.info.set(!info)}><PanelRight size={17} /></IconButton>}
          </Glass>
        </div>
        <div className="scroller" ref={scroller} onContextMenu={onFolder} onScroll={onScrolled}>
        {width === 'narrow' && <h2 className="large-title">{title}</h2>}
        {view === 'list' && width !== 'narrow' && entries.length > 0 && (
          <div className="columns" role="group" aria-label="Sort by">
            {(['name', 'date', 'size'] as const).map((id) => {
              const Way = reverse ? ArrowUp : ArrowDown;
              return <button key={id} type="button" aria-pressed={id === sort} title={id === sort ? 'Reverse the order' : undefined} onClick={() => state.sortBy(id)}>{sorts.find(([s]) => s === id)![1]}{id === sort && <Way size={13} aria-label={reverse ? 'reversed' : undefined} />}</button>;
            })}
          </div>
        )}
        {/* One element for full and empty folders, so keyboard focus survives opening an empty one. */}
        <div
          ref={list} className={entries.length ? `entries ${view}` : 'entries'} role={entries.length ? 'listbox' : 'group'} tabIndex={0}
          aria-label={`${title}${entries.length ? '' : ', empty folder'}`}
          aria-activedescendant={current ? `file-${current.name}` : undefined} onKeyDown={onKeyDown}
        >
          {entries.length === 0 && <div className="empty"><FolderOpen size={28} strokeWidth={1.5} /><h2>This folder is empty</h2><p>There are no samples in it.</p></div>}
          {groups.map(({ label, items }) => {
            const rows = items.map((node) => (
            <div
              key={node.name} id={`file-${node.name}`} role="option" aria-selected={node.name === selected} className="entry" onContextMenu={about(node)}
              // A finger has no reliable double click, so one tap opens a folder.
              onClick={(e) => (node.children && (width === 'narrow' || (e.nativeEvent as PointerEvent).pointerType === 'touch') ? open(node) : state.selected.set(node.name))} onDoubleClick={() => open(node)}
            >
              <span className="glyph"><FileArt folder={!!node.children} type={node.name.split('.').at(-1)} size={view === 'grid' ? 72 : 24} /></span>
              <span className="name">{node.name}</span>
              <span className="meta">{date(node)}</span>
              <span className="meta size">{size(node)}</span>
            </div>
            ));
            if (group === 'none') return <Fragment key="all">{rows}</Fragment>;
            return <div key={label} className="file-group" role="group" aria-label={label}><h3 aria-hidden="true">{label}</h3>{rows}</div>;
          })}
        </div>
        </div>
        {width === 'narrow' && <Tabs path={path} go={state.go} />}
      </div>
      {/* Shown or hidden by its button alone, so choosing a file never moves the files. */}
      {width === 'wide' && info && <aside key={current?.name} className="details" aria-label="Details"><Info node={current} title={title} count={entries.length} where={where} /></aside>}
      {/* Without room for the pane, the same facts come in a dialog. */}
      {asked && current && <Dialog title={current.name} onDismiss={() => setAsked(false)} actions={<Button variant="primary" onClick={() => setAsked(false)}>Done</Button>}><div className="details in-dialog"><Info node={current} title={title} count={0} where={where} /></div></Dialog>}
    </div>
  );
}
