import type * as PageTree from 'fumadocs-core/page-tree';
import { buttonVariants } from 'fumadocs-ui/components/ui/button';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useEffect } from 'react';
import { Link } from 'react-router';
import { Illustration } from './blocks';
import { Footer, Logo, ModuleIcon, repository } from './site';

/** The address of the first page in a module. */
function firstPage(nodes: PageTree.Node[]): string | undefined {
  for (const node of nodes) {
    if (node.type === 'page') return node.url;
    const url = node.type === 'folder' ? (node.index?.url ?? firstPage(node.children)) : undefined;
    if (url) return url;
  }
}

export function Home({ tree }: { tree: PageTree.Root }) {
  useEffect(() => {
    document.title = 'Auris Micro OS documentation';
  }, []);
  const modules = tree.children.filter((node) => node.type === 'folder');
  return (
    <HomeLayout nav={{ title: <Logo className="h-9" />, url: '/' }} githubUrl={repository}>
      <div className="mx-auto grid w-full max-w-6xl gap-16 px-4 py-12 md:py-20">
        <div className="grid items-start gap-10 lg:grid-cols-2">
          <div>
            <h1 className="text-4xl font-semibold tracking-tight text-balance md:text-5xl">
              A small <span className="whitespace-nowrap">real-time</span> operating system in Rust
            </h1>
            <p className="mt-5 max-w-prose text-lg text-fd-muted-foreground">
              Auris Micro OS has its own kernel and its own bootloader. The first supported chip is
              the ESP32, revision 3.0 or newer.
            </p>
            <div className="mt-7 flex flex-wrap gap-3">
              <Link to="/docs/quick-start" className={buttonVariants({ color: 'primary' })}>
                Quick start
              </Link>
              <Link to="/docs" className={buttonVariants({ color: 'secondary' })}>
                Read the overview
              </Link>
            </div>
            <p className="mt-7 max-w-prose text-sm text-fd-muted-foreground">
              There is no release yet. These pages describe only what is built and tested.{' '}
              <Link to="/docs/status" className="underline underline-offset-2">
                See where the project stands
              </Link>
              .
            </p>
          </div>
          <div className="*:my-0">
            <Illustration
              block={{
                kind: 'demo',
                name: 'kernel-ready-queue',
                title: 'Which thread runs? Wake threads and let them wait, by the rules of the kernel.',
              }}
            />
          </div>
        </div>
        <div className="grid gap-4 sm:grid-cols-2">
          {modules.map((module) => (
            <Link
              key={String(module.name)}
              to={firstPage(module.children) ?? '/docs'}
              className="rounded-xl border bg-fd-card p-5 transition-colors hover:border-fd-primary"
            >
              <span className="flex items-center gap-3">
                <span className="size-8">
                  <ModuleIcon name={String(module.name)} />
                </span>
                <span className="font-display text-lg font-medium">{module.name}</span>
              </span>
              <span className="mt-2 block text-sm text-fd-muted-foreground">
                {module.description}
              </span>
            </Link>
          ))}
        </div>
        <Footer />
      </div>
    </HomeLayout>
  );
}
