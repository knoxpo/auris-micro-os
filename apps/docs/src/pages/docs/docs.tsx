import { SidebarTrigger } from 'fumadocs-ui/components/sidebar/base';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import { FullSearchTrigger, SearchTrigger } from 'fumadocs-ui/layouts/shared/slots/search-trigger';
import { X } from 'lucide-react';
import { type ComponentProps, useMemo } from 'react';
import { useLocation } from 'react-router';
import { withIcons } from '@/components/marks';
import { actions, DocsNav, HeaderLogo, SiteMenu, ThemeButton } from '@/components/site/site';
import { VersionMenu } from '@/components/site/versions';
import type { Data } from '@/lib/model';
import { Article, NotFound } from './article';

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

/** Every page below /docs, and the answer to an address that does not exist. */
export default function Docs({ data }: { data: Data }) {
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
      // The modules and the change log are a row of tabs in the header, on every screen.
      tabMode="navbar"
      tabs={{
        transform: (option, node) => ({
          ...option,
          title: (
            <>
              <span className="au-tab-mark">{option.icon}</span>
              {String(node.name).replace(/^Auris /, '')}
            </>
          ),
        }),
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
