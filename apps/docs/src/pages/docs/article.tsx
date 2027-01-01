import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/notebook/page';
import { type MouseEvent, useEffect } from 'react';
import { useNavigate } from 'react-router';
import { Copyright } from '@/components/site/site';
import { repository } from '@/data/products';
import { base } from '@/lib/base';
import { branchNote, type Page } from '@/lib/model';
import { Body } from './body';
import { AskAi, CopyPage } from './page-tools';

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

export function Article({ page }: { page: Page }) {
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

export function NotFound() {
  return (
    <DocsPage footer={footer}>
      <DocsTitle>Page not found</DocsTitle>
      <DocsDescription>
        This page does not exist. Use search or the sidebar to find what you need.
      </DocsDescription>
    </DocsPage>
  );
}
