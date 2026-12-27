import type * as PageTree from 'fumadocs-core/page-tree';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { type ReactNode, useEffect } from 'react';
import { Link } from 'react-router';
import { Illustration } from './blocks';
import { Hero } from './hero';
import { ProfileCards } from './profiles';
import { Footer, Logo, ModuleIcon, repository } from './site';

/** The address of the first page in a module. */
function firstPage(nodes: PageTree.Node[]): string | undefined {
  for (const node of nodes) {
    if (node.type === 'page') return node.url;
    const url = node.type === 'folder' ? (node.index?.url ?? firstPage(node.children)) : undefined;
    if (url) return url;
  }
}

const numbers = [
  { value: '4.0 µs', text: 'to switch from one thread to the next' },
  { value: '5.2 µs', text: 'from an interrupt to the waiting thread' },
  { value: '3.3 KiB', text: 'of memory for the kernel, without stacks' },
  { value: '240 MHz', text: 'set by our own code, and checked against another clock' },
];

const program = `use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static HELLO: Thread =
    Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    loop {
        println!("hello");
        cx.sleep(Duration::from_millis(1000));
    }
}`;
const build = `$ auris build
Built device 0.1.0
  profile     micro
  target      esp32-wroom-32
  program     81 of 704 KiB
  bootloader  23 KiB
  for flash   target/auris/flash.bin`;

function Section({
  id,
  eyebrow,
  title,
  text,
  children,
}: {
  id?: string;
  eyebrow: string;
  title: string;
  text: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} className="grid gap-8">
      <div className="grid gap-x-12 gap-y-3 lg:grid-cols-2 lg:items-end">
        <div>
          <p className="au-eyebrow">{eyebrow}</p>
          <h2 className="mt-2 text-3xl font-bold tracking-tight text-balance md:text-4xl">
            {title}
          </h2>
        </div>
        <p className="max-w-prose text-fd-muted-foreground">{text}</p>
      </div>
      {children}
    </section>
  );
}

const inline = 'underline underline-offset-2 hover:text-fd-foreground';

export function Home({ tree }: { tree: PageTree.Root }) {
  useEffect(() => {
    document.title = 'Auris Micro OS: build closer to hardware';
  }, []);
  const modules = tree.children.filter((node) => node.type === 'folder');
  return (
    <HomeLayout
      nav={{ title: <Logo className="h-9" />, url: '/' }}
      links={[
        { text: 'Docs', url: '/docs' },
        { text: 'Profiles', url: '/docs/boards/profiles' },
        { text: 'Status', url: '/docs/status' },
      ]}
      githubUrl={repository}
    >
      <Hero />
      <div className="mx-auto grid w-full max-w-[86rem] gap-24 px-5 py-20 lg:px-10">
        <Section
          eyebrow="Measured"
          title="Small numbers, from a real board"
          text={
            <>
              Measured on an ESP32 with one core. The two times hold for 99 of 100 samples, the second one
              on an idle system.{' '}
              <Link to="/docs/kernel/performance" className={inline}>
                All results and settings
              </Link>
            </>
          }
        >
          <dl className="au-numbers">
            {numbers.map(({ value, text }) => (
              <div key={value}>
                <dt>{value}</dt>
                <dd>{text}</dd>
              </div>
            ))}
          </dl>
        </Section>

        <Section
          eyebrow="Your code"
          title="One package between you and the chip"
          text={
            <>
              Declare your threads and name them in app!. Auris brings the start-up code, the clock,
              the kernel and the bootloader.{' '}
              <Link to="/docs/quick-start" className={inline}>
                Run it in three steps
              </Link>
            </>
          }
        >
          <div className="grid gap-4 lg:grid-cols-5">
            <div className="au-terminal lg:col-span-3">
              <p>src/main.rs</p>
              <pre>{program}</pre>
            </div>
            <div className="au-terminal lg:col-span-2">
              <p>Terminal</p>
              <pre>{build}</pre>
            </div>
          </div>
        </Section>

        <Section
          eyebrow="The kernel"
          title="You decide what is urgent"
          text="The kernel always runs the most urgent thread that is ready. Threads of the same priority take turns of 10 ms. Try it."
        >
          <div className="*:my-0">
            <Illustration
              block={{
                kind: 'demo',
                name: 'kernel-ready-queue',
                title: 'Wake threads and let them wait, by the rules of the kernel.',
              }}
            />
          </div>
        </Section>

        <Section
          id="profiles"
          eyebrow="Profiles"
          title="One brand. Many hardware footprints."
          text={
            <>
              A profile is a planned budget for the whole flash. Micro is the first target, and the
              others are on the roadmap.{' '}
              <Link to="/docs/boards/profiles" className={inline}>
                About profiles
              </Link>
            </>
          }
        >
          <ProfileCards />
        </Section>

        <Section
          eyebrow="Documentation"
          title="Four parts, one system"
          text="There is no release yet. These pages describe what is built, and say what was tested and what was not."
        >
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
        </Section>
        <Footer />
      </div>
    </HomeLayout>
  );
}
