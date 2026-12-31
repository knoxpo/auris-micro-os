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
import { SidebarTrigger } from 'fumadocs-ui/components/sidebar/base';
import type { SharedProps } from 'fumadocs-ui/contexts/search';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import {
  DocsBody,
  DocsDescription,
  DocsPage,
  DocsTitle,
} from 'fumadocs-ui/layouts/notebook/page';
import { FullSearchTrigger, SearchTrigger } from 'fumadocs-ui/layouts/shared/slots/search-trigger';
import { RootProvider } from 'fumadocs-ui/provider/react-router';
import { X } from 'lucide-react';
import { type ComponentProps, type MouseEvent, StrictMode, useEffect, useMemo } from 'react';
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
import { type Block, branchNote, type Page, type SiteData } from './model';
import { AskAi, CopyPage } from './page-tools';
import { restoreSearch } from './search';
import { withIcons } from './marks';
import { moved, repository } from './products';
import { actions, Copyright, DocsNav, HeaderLogo, SiteMenu, ThemeButton } from './site';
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
    <DocsPage toc={page.toc} breadcrumb={{ includeRoot: true, includeSeparator: true }} footer={footer}>
      <header className="au-page-head">
        <DocsTitle>{page.title}</DocsTitle>
        <DocsDescription className="mb-0">{page.description}</DocsDescription>
        <CopyPage page={page} />
      </header>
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
      <AskAi page={page} />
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

/** On a screen without room for the menu of the site, a button beside the search opens it. */
const searchTrigger = {
  sm: (props: ComponentProps<typeof SearchTrigger>) => (
    <>
      <SearchTrigger {...props} />
      <SiteMenu />
    </>
  ),
  full: (props: ComponentProps<typeof FullSearchTrigger>) => (
    <>
      <FullSearchTrigger {...props} />
      <SiteMenu />
    </>
  ),
};

function Documentation({ data }: { data: Data }) {
  const pathname = useLocation().pathname.replace(/\/$/, '');
  const page = data.pages.find((entry) => entry.url === pathname);
  const tree = useMemo(() => withIcons(data.tree), [data.tree]);
  return (
    <DocsLayout
      tree={tree}
      nav={{ title: <HeaderLogo />, url: '/', mode: 'top', children: <DocsNav /> }}
      // Only for the header. The sidebar has nothing but the pages of the docs.
      links={actions.map((link) => ({ ...link, on: 'nav' as const }))}
      slots={{ themeSwitch: ThemeButton, searchTrigger }}
      // The modules are a row of tabs in the header, on every screen.
      tabMode="navbar"
      // The change log is below the version menu, and is not a part of the system to choose.
      tabs={{
        transform: (option, node) =>
          node.name === 'Changelog'
            ? null
            : {
                ...option,
                title: (
                  <>
                    <span className="au-tab-mark">{option.icon}</span>
                    {String(node.name).replace(/^Auris /, '')}
                  </>
                ),
              },
      }}
      sidebar={{
        // In place of what Fumadocs has there: a second choice of modules, which the tabs are for.
        banner: ({ children: _, ...props }) => (
          <div {...props} className="flex items-center gap-2 p-4 pb-2">
            <VersionMenu />
            <SidebarTrigger className="au-theme">
              <X aria-hidden="true" />
            </SidebarTrigger>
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
