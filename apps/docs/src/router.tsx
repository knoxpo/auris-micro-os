import type { SharedProps } from 'fumadocs-ui/contexts/search';
import { RootProvider } from 'fumadocs-ui/provider/react-router';
import { useMemo } from 'react';
import { createBrowserRouter, Navigate, Outlet, ScrollRestoration, useLocation } from 'react-router';
import { moved } from '@/data/products';
import { base } from '@/lib/base';
import type { Data } from '@/lib/model';
import About from '@/pages/about';
import Compare from '@/pages/compare';
import Docs from '@/pages/docs/docs';
import { Search } from '@/pages/docs/search';
import { Home } from '@/pages/home/home';
import Install from '@/pages/install';
import Cli from '@/pages/products/cli';
import Connect from '@/pages/products/connect';
import Drivers from '@/pages/products/drivers';
import Kernel from '@/pages/products/kernel';
import Marketplace from '@/pages/products/marketplace';
import MicroOs from '@/pages/products/micro-os';
import Os from '@/pages/products/os/os';
import Ota from '@/pages/products/ota';
import Packages from '@/pages/products/packages';
import Roadmap from '@/pages/roadmap/roadmap';

/** An address from before. A section and a question in it go along. */
function Moved({ to }: { to: string }) {
  const { search, hash } = useLocation();
  return <Navigate to={to + search + hash} replace />;
}

/** What is around every page: the theme, the search, and where a page opens. */
function Root({ data }: { data: Data }) {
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
      <Outlet />
    </RootProvider>
  );
}

/** Every address of the site. A page outside the docs also needs its name in `data/products.ts`. */
export const createRouter = (data: Data) =>
  createBrowserRouter(
    [
      {
        element: <Root data={data} />,
        children: [
          { path: '/', element: <Home /> },
          { path: '/micro-os', element: <MicroOs /> },
          { path: '/micro-os/kernel', element: <Kernel /> },
          { path: '/micro-os/drivers', element: <Drivers /> },
          { path: '/micro-os/cli', element: <Cli /> },
          { path: '/micro-os/connect', element: <Connect /> },
          { path: '/micro-os/ota', element: <Ota /> },
          { path: '/os', element: <Os /> },
          { path: '/packages', element: <Packages /> },
          { path: '/marketplace', element: <Marketplace /> },
          { path: '/about', element: <About phases={data.roadmap} /> },
          { path: '/compare', element: <Compare /> },
          { path: '/install', element: <Install /> },
          { path: '/roadmap', element: <Roadmap phases={data.roadmap} /> },
          ...moved.map(({ from, url }) => ({ path: from, element: <Moved to={url} /> })),
          { path: '*', element: <Docs data={data} /> },
        ],
      },
    ],
    { basename: base.replace(/\/$/, '') },
  );
