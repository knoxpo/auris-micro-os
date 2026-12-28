import type * as PageTree from 'fumadocs-core/page-tree';
import { experimental_useSearch as useSearch } from 'fumadocs-core/search/client';
import {
  SearchDialog,
  SearchDialogClose,
  SearchDialogContent,
  SearchDialogHeader,
  SearchDialogIcon,
  SearchDialogInput,
  SearchDialogList,
  SearchDialogOverlay,
} from 'fumadocs-ui/components/dialog/search';
import { buttonVariants } from 'fumadocs-ui/components/ui/button';
import type { SharedProps } from 'fumadocs-ui/contexts/search';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import {
  DocsBody,
  DocsDescription,
  DocsPage,
  DocsTitle,
  EditOnGitHub,
} from 'fumadocs-ui/layouts/notebook/page';
import { RootProvider } from 'fumadocs-ui/provider/react-router';
import { type MouseEvent, StrictMode, useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import {
  createBrowserRouter,
  Navigate,
  Route,
  RouterProvider,
  Routes,
  ScrollRestoration,
  useLocation,
  useNavigate,
} from 'react-router';
import { Illustration } from './blocks';
import { Code, Snippets } from './code';
import Compare from './compare-page';
import Install from './install-page';
import { Home } from './home';
import Cli from './products/cli';
import Connect from './products/connect';
import Drivers from './products/drivers';
import Kernel from './products/kernel';
import Marketplace from './products/marketplace';
import MicroOs from './products/micro-os';
import Os from './products/os';
import Ota from './products/ota';
import Packages from './products/packages';
import { type Block, branchNote, markdownPath, type Page, type SiteData } from './model';
import { restoreSearch } from './search';
import { withIcons } from './marks';
import { moved, repository } from './products';
import { actions, changelog, Copyright, DocsNav, HeaderLogo, list, ThemeButton } from './site';
import { VersionMenu, Versions } from './versions';
import './style.css';

type Data = SiteData<PageTree.Root>;

/** The path that the site is served below, such as `/` or `/docs-site/`. */
const base = import.meta.env.BASE_URL;

/** Links in rendered Markdown start at the root, so they need the base path in front. */
const withBase = (html: string) =>
  base === '/' ? html : html.replace(/(href|src)="\//g, `$1="${base}`);

type Segment =
  | { kind: 'html'; html: string }
  | { kind: 'code'; code: string }
  | { kind: 'block'; block: Block };

/** Split rendered Markdown into prose, code and figures, so that code gets a Fumadocs code block. */
function segmentsOf(html: string): Segment[] {
  const segments: Segment[] = [];
  let last = 0;
  for (const match of html.matchAll(
    /<pre class="shiki[^"]*"[^>]*>([\s\S]*?)<\/pre>|<!--au-block:([^>]*)-->/g,
  )) {
    segments.push({ kind: 'html', html: html.slice(last, match.index) });
    if (match[2] !== undefined)
      segments.push({ kind: 'block', block: JSON.parse(decodeURIComponent(match[2])) });
    else
      segments.push({ kind: 'code', code: match[1] });
    last = match.index + match[0].length;
  }
  segments.push({ kind: 'html', html: html.slice(last) });
  return segments.filter((segment) => segment.kind !== 'html' || segment.html.trim());
}

function Body({ html }: { html: string }) {
  const segments = useMemo(() => segmentsOf(html), [html]);
  // The segments of a page never change their order, so their index is a stable key.
  return segments.map((segment, index) => {
    if (segment.kind === 'block') return <Illustration key={index} block={segment.block} />;
    if (segment.kind === 'code') return <Code key={index} html={segment.code} />;
    return <div key={index} dangerouslySetInnerHTML={{ __html: withBase(segment.html) }} />;
  });
}

/** Open links inside rendered Markdown without loading the site again. */
function useInternalLinks() {
  const navigate = useNavigate();
  return (event: MouseEvent<HTMLElement>) => {
    const href = (event.target as HTMLElement).closest('a')?.getAttribute('href');
    if (!href?.startsWith(`${base}docs`)) return;
    if (event.defaultPrevented || event.button !== 0) return;
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    navigate(href.slice(base.length - 1));
  };
}

function MarkdownLinks({ page }: { page: Page }) {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const address = `${base}${markdownPath(page.url).slice(1)}`;
  const button = buttonVariants({ color: 'secondary', size: 'sm' });
  const copy = async () => {
    try {
      const response = await fetch(address);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      await navigator.clipboard.writeText(await response.text());
      setState('copied');
    } catch {
      setState('failed');
    }
    setTimeout(() => setState('idle'), 2000);
  };
  return (
    <div className="not-prose flex flex-wrap gap-2">
      <button type="button" className={button} onClick={copy}>
        {{ idle: 'Copy as Markdown', copied: 'Copied', failed: 'Could not copy' }[state]}
      </button>
      <a href={address} target="_blank" rel="noreferrer" className={button}>
        View as Markdown
      </a>
    </div>
  );
}

const footer = {
  children: (
    <div className="mt-auto w-full pt-8">
      <Copyright />
    </div>
  ),
};

function Article({ page }: { page: Page }) {
  const onClick = useInternalLinks();
  useEffect(() => {
    document.title = `${page.title} | Auris Micro OS`;
  }, [page]);
  return (
    <DocsPage toc={page.toc} breadcrumb={{ includeSeparator: true }} footer={footer}>
      <DocsTitle>{page.title}</DocsTitle>
      <DocsDescription className="mb-0">{page.description}</DocsDescription>
      <MarkdownLinks page={page} />
      <DocsBody onClick={onClick}>
        {page.branch !== 'main' && <p className="au-note">{branchNote(page.branch)}</p>}
        <Body html={page.html} />
      </DocsBody>
      {page.code.length > 0 && (
        <details className="text-sm text-fd-muted-foreground">
          <summary className="cursor-pointer">Code that this page describes</summary>
          <ul className="mt-2 grid gap-1 font-mono text-xs">
            {page.code.map((path) => (
              <li key={path}>
                <a
                  href={`${repository}/blob/${page.branch}/${path}`}
                  className="underline underline-offset-2 hover:text-fd-foreground"
                >
                  {path}
                </a>
              </li>
            ))}
          </ul>
        </details>
      )}
      <EditOnGitHub href={`${repository}/blob/main/${page.source}`} />
    </DocsPage>
  );
}

function NotFound() {
  return (
    <DocsPage footer={footer}>
      <DocsTitle>Page not found</DocsTitle>
      <DocsDescription>
        This page does not exist. Use search or the sidebar to find what you need.
      </DocsDescription>
    </DocsPage>
  );
}

function Search({ data, ...props }: SharedProps & { data: Data }) {
  const index = useMemo(() => restoreSearch(data.search), [data]);
  const search = useSearch((query) =>
    index.search(query.trim(), { limit: 20 }).map((id) => {
      const page = data.pages[Number(id)];
      return {
        id: page.url,
        url: page.url,
        type: 'page' as const,
        content: page.title,
        breadcrumbs: [page.section],
      };
    }),
  );
  return (
    <SearchDialog {...search} {...props}>
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput aria-label="Search the documentation" />
          <SearchDialogClose />
        </SearchDialogHeader>
        <SearchDialogList Empty={() => <p className="p-4 text-sm">No matching pages.</p>} />
      </SearchDialogContent>
    </SearchDialog>
  );
}

function Documentation({ data }: { data: Data }) {
  const pathname = useLocation().pathname.replace(/\/$/, '');
  const page = data.pages.find((entry) => entry.url === pathname);
  const tree = useMemo(() => withIcons(data.tree), [data.tree]);
  return (
    <DocsLayout
      tree={tree}
      nav={{ title: <HeaderLogo />, url: '/', mode: 'top', children: <DocsNav /> }}
      // On a narrow screen the same links are at the top of the sidebar.
      links={[...list, changelog, ...actions]}
      slots={{ themeSwitch: ThemeButton }}
      // The change log is below the version menu, and is not a part of the system to choose.
      tabs={{ transform: (option, node) => (node.name === 'Changelog' ? null : option) }}
      sidebar={{
        banner: ({ children, ...props }) => (
          <div {...props} className="flex flex-col gap-2 p-4 pb-2">
            {children}
            <VersionMenu />
          </div>
        ),
      }}
    >
      {page ? <Article key={page.url} page={page} /> : <NotFound />}
    </DocsLayout>
  );
}

/** An address from before. A section and a question in it go along. */
function Moved({ to }: { to: string }) {
  const { search, hash } = useLocation();
  return <Navigate to={to + search + hash} replace />;
}

function App({ data }: { data: Data }) {
  const SearchDialogWithData = useMemo(
    () => (props: SharedProps) => <Search {...props} data={data} />,
    [data],
  );
  return (
    <RootProvider search={{ SearchDialog: SearchDialogWithData }}>
      {/* A new page starts at the top, and Back returns to where the reader was. */}
      {/* Every first page of a visit has the key `default`, so those go by their address. The
          section is a part of it, or a link to one would open where the reader was before. */}
      <ScrollRestoration
        getKey={({ key, pathname, hash }) => (key === 'default' ? pathname + hash : key)}
      />
      <Routes>
        <Route path="/" element={<Home />} />
        <Route path="/micro-os" element={<MicroOs />} />
        <Route path="/micro-os/kernel" element={<Kernel />} />
        <Route path="/micro-os/drivers" element={<Drivers />} />
        <Route path="/micro-os/cli" element={<Cli />} />
        <Route path="/micro-os/connect" element={<Connect />} />
        <Route path="/micro-os/ota" element={<Ota />} />
        {moved.map(({ from, url }) => (
          <Route key={from} path={from} element={<Moved to={url} />} />
        ))}
        <Route path="/os" element={<Os />} />
        <Route path="/packages" element={<Packages />} />
        <Route path="/marketplace" element={<Marketplace />} />
        <Route path="/compare" element={<Compare />} />
        <Route path="/install" element={<Install />} />
        <Route path="*" element={<Documentation data={data} />} />
      </Routes>
    </RootProvider>
  );
}

const container = document.getElementById('root');
if (!container) throw new Error('Missing root element');
const root = createRoot(container);
// The home page opens with the processor, so that loads together with the text.
if (location.pathname === base) import('./processor').catch(() => {});
try {
  const response = await fetch(`${base}reference.json`);
  if (!response.ok) throw new Error(`Could not load the documentation (HTTP ${response.status})`);
  const data: Data = await response.json();
  // Fumadocs' React Router provider needs a data router.
  const router = createBrowserRouter([{ path: '*', element: <App data={data} /> }], {
    basename: base.replace(/\/$/, ''),
  });
  root.render(
    <StrictMode>
      <Snippets value={data.snippets}>
        <Versions value={data.versions}>
          <RouterProvider router={router} />
        </Versions>
      </Snippets>
    </StrictMode>,
  );
} catch (error) {
  root.render(<main role="alert">{String(error)}</main>);
}

// Keeps the site for the times without a network, and makes it an app that can be installed.
if (import.meta.env.PROD && 'serviceWorker' in navigator)
  navigator.serviceWorker.register(`${base}sw.js`).catch(() => {});
