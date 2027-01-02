import { Popover, PopoverContent, PopoverTrigger } from 'fumadocs-ui/components/ui/popover';
import { type LinkItemType, resolveLinkItems } from 'fumadocs-ui/layouts/shared';
import { useTheme } from 'fumadocs-ui/provider/base';
import { flushSync } from 'react-dom';
import { ChevronDown, Mail, Monitor, Moon, Plus, Sun } from 'lucide-react';
import { type ComponentProps, type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Link, NavLink, useLocation } from 'react-router';
import dark from '../../../../../brand/logos/auris-micro-os-dark.svg';
import light from '../../../../../brand/logos/auris-micro-os-light.svg';
import { glide } from './glide';
import { LivingLogo } from '@/components/logo';
import { MicroOsMenu } from './menu';
import { accounts, email } from '@/data/contact';
import { domains, installPage, parts, products, repository } from '@/data/products';
import { ais, questionAboutAuris } from '@/lib/ask';
import { useClipboard } from '@/lib/clipboard';
import { VersionTag } from './versions';

const entry = ({ name, url }: { name: string; url: string }) => ({ text: name.replace(/^Auris /, ''), url });

/** What follows Micro OS in the menu at the top of every page. */
const others = [
  ...domains.slice(1).map((product) => {
    const { text, url } = entry(product);
    if (!('chip' in product)) return { text, url };
    const badge = <span className="au-chip au-nav-chip">{product.chip}</span>;
    return { text: <>{text} {badge}</>, url };
  }),
  { text: 'Docs', url: '/docs' },
].map((link) => ({ ...link, active: 'nested-url' as const }));

/** The same menu where it is a list, behind the arrow outside the docs. `SiteMenu` is its twin in the docs. */
export const list: LinkItemType[] = [
  { ...entry(domains[0]), type: 'menu', on: 'menu', items: parts.map(entry) },
  ...others.map((link) => ({ ...link, on: 'menu' as const })),
];

/** The menu in the header outside the docs. */
export const bar: LinkItemType[] = [
  { type: 'custom', on: 'nav', children: <MicroOsMenu as="li" /> },
  ...others.map((link) => ({ ...link, on: 'nav' as const })),
];

/** At the right end of the header: GitHub, then the way to get Auris. */
export const actions: LinkItemType[] = [
  ...resolveLinkItems({ githubUrl: repository }),
  {
    type: 'icon',
    url: installPage.url,
    label: 'Install',
    text: 'Install',
    icon: <span className="au-install-link">Install</span>,
  },
];

const themes = [
  { id: 'system', Icon: Monitor },
  { id: 'light', Icon: Sun },
  { id: 'dark', Icon: Moon },
];
const never = () => () => {};

/** One button for the theme. Each press goes on: system, light, dark, and system again. */
export function ThemeButton({ className = '' }: ComponentProps<'div'>) {
  const { theme, setTheme, resolvedTheme, systemTheme } = useTheme();
  const mounted = useSyncExternalStore(never, () => true, () => false);
  const at = Math.max(0, themes.findIndex(({ id }) => mounted && id === theme));
  const { id, Icon } = themes[at];
  const next = themes[(at + 1) % themes.length].id;
  const label = `Theme: ${id}. Change to ${next}`;
  return (
    <button
      type="button"
      className={`au-theme ${className}`}
      aria-label={label}
      title={label}
      onClick={({ currentTarget }) => {
        const change = () => flushSync(() => setTheme(next));
        // From system to the same colours, only the icon changes.
        if (!document.startViewTransition || (next === 'system' ? systemTheme : next) === resolvedTheme)
          return change();
        // The light comes out of this button, and sets in it. styles/theme-change.css moves it.
        const { left, top, width, height } = currentTarget.getBoundingClientRect();
        const { style } = document.documentElement;
        style.setProperty('--sun-x', `${left + width / 2}px`);
        style.setProperty('--sun-y', `${top + height / 2}px`);
        document.startViewTransition(change);
      }}
    >
      <Icon aria-hidden="true" />
    </button>
  );
}

/** The menu behind the arrow in the header of the docs, which looks as the one outside them. */
export function SiteMenu() {
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  const [github] = actions;
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger className="au-theme au-site-button" aria-label="Menu of the site">
        <ChevronDown aria-hidden="true" />
      </PopoverTrigger>
      {/* From the button to the lower edge of the header. */}
      <PopoverContent className="au-site-menu" align="end" sideOffset={9} collisionPadding={0}>
        <nav aria-label="Main">
          <NavLink to={domains[0].url} end onClick={close}>
            {entry(domains[0]).text}
          </NavLink>
          <div>
            {parts.map((part) => (
              <NavLink key={part.url} to={part.url} onClick={close}>
                {entry(part).text}
              </NavLink>
            ))}
          </div>
          {others.map(({ text, url }) => (
            <NavLink key={url} to={url} onClick={close}>
              {text}
            </NavLink>
          ))}
        </nav>
        <footer>
          <a href={repository} className="au-theme" aria-label="GitHub">
            {'icon' in github && github.icon}
          </a>
          <Link to={installPage.url} onClick={close}>
            <span className="au-install-link">Install</span>
          </Link>
          <ThemeButton />
        </footer>
      </PopoverContent>
    </Popover>
  );
}

/** What follows the logo in the docs: the menu, or on a narrow screen a badge in its place. */
export function DocsNav() {
  const nav = useRef<HTMLElement>(null);
  useEffect(() => {
    // Fumadocs draws the tabs of the modules, in the second row of the same header.
    const tabs = nav.current?.closest('#nd-subnav')?.querySelector<HTMLElement>('[data-header-tabs]');
    return tabs ? glide(tabs, ':scope > a', '.border-fd-primary') : undefined;
  }, []);
  const { pathname } = useLocation();
  useEffect(() => {
    // On a narrow screen the tabs scroll sideways, and the open one comes to the middle.
    const tabs = nav.current?.closest('#nd-subnav')?.querySelector<HTMLElement>('[data-header-tabs]');
    const tab = tabs?.querySelector<HTMLElement>('.border-fd-primary');
    if (tabs && tab) tabs.scrollTo({ left: tab.offsetLeft + (tab.offsetWidth - tabs.clientWidth) / 2 });
  }, [pathname]);
  return (
    <>
      <Link to="/docs" className="au-docs-badge" aria-label="Start of the docs">
        Docs
      </Link>
      <nav ref={nav} className="au-docs-nav" aria-label="Main">
        <MicroOsMenu />
        {others.map(({ text, url }) => (
          <NavLink key={url} to={url}>
            {text}
          </NavLink>
        ))}
      </nav>
    </>
  );
}

/** The logo of the header: only the name, because every product of the family is below it. */
export function HeaderLogo() {
  return (
    <span className="au-header-logo">
      <LivingLogo />
    </span>
  );
}

/** The full lockup, in the footer. */
function Logo() {
  return (
    <span className="au-logo">
      <img src={light} alt="Auris Micro OS" className="w-44 dark:hidden" />
      <img src={dark} alt="Auris Micro OS" className="w-44 not-dark:hidden" />
    </span>
  );
}

const columns: Array<[title: string, links: Array<[label: string, url: string]>]> = [
  ['Products', products.map(({ name, url }) => [name === 'CLI' ? 'Auris CLI' : name, url])],
  [
    'Start',
    [
      ['Overview', '/docs'],
      ['Install', '/install'],
      ['Quick start', '/docs/quick-start'],
      ['How it works', '/docs/how-it-works'],
      ['Compare', '/compare'],
      ['Project status', '/docs/status'],
    ],
  ],
  [
    'System',
    [
      ['Kernel', '/docs/kernel'],
      ['Drivers', '/docs/drivers'],
      ['SDK', '/docs/sdk/package'],
      ['Boards', '/docs/boards'],
      ['Profiles', '/docs/boards/profiles'],
      ['First port', '/docs/boards/espressif/esp32-devkit-v1/start-up'],
    ],
  ],
  [
    'Project',
    [
      ['About', '/about'],
      ['GitHub', repository],
      ['Changelog', '/docs/changelog'],
      ['Roadmap', '/roadmap'],
      ['Contributing', '/docs/contributing'],
      ['llms.txt', `${import.meta.env.BASE_URL}llms.txt`],
      ['Knoxpo', 'https://knoxpo.com'],
    ],
  ],
];

function FooterLink({ url, children }: { url: string; children: ReactNode }) {
  return url.startsWith('/') && !url.endsWith('.txt') ? <Link to={url}>{children}</Link> : <a href={url}>{children}</a>;
}

function RoundLink({ label, logo, ...link }: { label: string; logo: string } & ComponentProps<'a'>) {
  return (
    <a {...link} aria-label={label} title={label} target="_blank" rel="noreferrer">
      <svg viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd" aria-hidden="true">
        <path d={logo} />
      </svg>
    </a>
  );
}

/** Below the logo in the footer: the source, how to write to Knoxpo, where to follow it, and which AI to ask. */
function Contact() {
  const [said, copy] = useClipboard();
  const [github] = actions;
  return (
    <div className="au-contact">
      <div>
        <a href={repository}>
          {'icon' in github && github.icon}
          {new URL(repository).pathname.slice(1)}
        </a>
        <a href={`mailto:${email}`}>
          <Mail aria-hidden="true" />
          {email}
        </a>
      </div>
      <section aria-label="Follow">
        <h2>Follow</h2>
        <div>
          {accounts.map(({ name, url, logo }) => (
            <RoundLink key={name} href={url} label={`Knoxpo on ${name}`} logo={logo} />
          ))}
        </div>
      </section>
      <section aria-label="Ask AI about Auris">
        <h2>Ask AI about Auris</h2>
        <div>
          {ais.map(({ name, url, paste, logo }) => (
            <RoundLink
              key={name}
              href={url(encodeURIComponent(questionAboutAuris))}
              label={paste ? `Ask ${name}. Copies a question for you to paste` : `Ask ${name}`}
              logo={logo}
              onClick={() => {
                if (paste) copy(questionAboutAuris, 'Question copied');
              }}
            />
          ))}
        </div>
        <span role="status">{said}</span>
      </section>
    </div>
  );
}

/** The same width as in styles/home.css, where the footer gets its four columns. */
const narrow = '(max-width: 39.99rem)';
const watchNarrow = (changed: () => void) => {
  const query = matchMedia(narrow);
  query.addEventListener('change', changed);
  return () => query.removeEventListener('change', changed);
};

/** The foot of the home page and the product pages: where everything is. On a phone each column opens by itself. */
export function Footer() {
  const phone = useSyncExternalStore(watchNarrow, () => matchMedia(narrow).matches, () => false);
  return (
    <footer className="au-footer">
      <div className="au-wide">
        <div className="au-footer-top">
          <div>
            <Logo />
            <p>
              A real-time operating system in Rust, for small embedded devices. A research project by{' '}
              <a href="https://knoxpo.com/">Knoxpo</a>.
            </p>
            <Contact />
          </div>
          {columns.map(([title, links]) => {
            const list = (
              <ul>
                {links.map(([label, url]) => (
                  <li key={label}>
                    <FooterLink url={url}>{label}</FooterLink>
                  </li>
                ))}
              </ul>
            );
            return (
              <nav key={title} aria-label={title}>
                {phone ? (
                  <details>
                    <summary>
                      <h2>{title}</h2>
                      <Plus aria-hidden="true" />
                    </summary>
                    {list}
                  </details>
                ) : (
                  <>
                    <h2>{title}</h2>
                    {list}
                  </>
                )}
              </nav>
            );
          })}
        </div>
        <Copyright>
          <VersionTag />
        </Copyright>
      </div>
    </footer>
  );
}

/** The last line of every page. The docs have the version in the sidebar, so only the footer adds it here. */
export function Copyright({ children }: { children?: ReactNode }) {
  return (
    <div className="au-copyright">
      <p>
        Baked with{' '}
        <span className="au-heart" role="img" aria-label="love">
          ♥
        </span>{' '}
        in India · © 2026 <a href="https://knoxpo.com/">Knoxpo Solutions</a> ·{' '}
        <a href={`${repository}/blob/main/LICENSING.md`}>MPL-2.0</a>
      </p>
      {children}
    </div>
  );
}
