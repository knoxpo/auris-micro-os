import { type LinkItemType, resolveLinkItems } from 'fumadocs-ui/layouts/shared';
import { useTheme } from 'fumadocs-ui/provider/base';
import { Monitor, Moon, Sun } from 'lucide-react';
import { type ComponentProps, type ReactNode, useSyncExternalStore } from 'react';
import { Link, NavLink } from 'react-router';
import nameDark from '../../../brand/logos/auris-dark.svg';
import nameLight from '../../../brand/logos/auris-light.svg';
import dark from '../../../brand/logos/auris-micro-os-dark.svg';
import light from '../../../brand/logos/auris-micro-os-light.svg';
import { MicroOsMenu } from './menu';
import { domains, installPage, parts, repository } from './products';
import { VersionTag } from './versions';

const entry = ({ name, url }: { name: string; url: string }) => ({ text: name.replace(/^Auris /, ''), url });

/** What follows Micro OS in the menu at the top of every page. */
const others = domains.slice(1).map(entry);

/** The same menu where it is a list: behind the arrow, and in the sidebar of the docs. */
export const list: LinkItemType[] = [
  { ...entry(domains[0]), type: 'menu', on: 'menu', items: parts.map(entry) },
  ...others.map((link) => ({ ...link, on: 'menu' as const })),
];

/** The menu in the header outside the docs. */
export const bar: LinkItemType[] = [
  { type: 'custom', on: 'nav', children: <MicroOsMenu as="li" /> },
  ...others.map((link) => ({ ...link, on: 'nav' as const })),
];

/** Only in the menu of a small screen. Elsewhere the footer and the version menu of the docs lead there. */
export const changelog: LinkItemType = { text: 'Changelog', url: '/docs/changelog', on: 'menu' };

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
  const { theme, setTheme } = useTheme();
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
      onClick={() => setTheme(next)}
    >
      <Icon aria-hidden="true" />
    </button>
  );
}

/** What follows the logo in the docs: a badge that says where the reader is, and the menu. */
export function DocsNav() {
  return (
    <>
      <Link to="/docs" className="au-docs-badge" aria-label="Start of the docs">
        Docs
      </Link>
      <nav className="au-docs-nav" aria-label="Main">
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
    <span className="au-header-logo" role="img" aria-label="Auris">
      <img src={nameLight} alt="" className="dark:hidden" />
      <img src={nameDark} alt="" className="not-dark:hidden" />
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
  ['Products', domains.map(({ name, url }) => [name, url])],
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
      ['GitHub', repository],
      ['Changelog', '/docs/changelog'],
      ['Roadmap', `${repository}/blob/main/docs/roadmap.md`],
      ['Contributing', '/docs/contributing'],
      ['llms.txt', `${import.meta.env.BASE_URL}llms.txt`],
      ['Knoxpo', 'https://knoxpo.com'],
    ],
  ],
];

function FooterLink({ url, children }: { url: string; children: ReactNode }) {
  return url.startsWith('/') && !url.endsWith('.txt') ? <Link to={url}>{children}</Link> : <a href={url}>{children}</a>;
}

/** The foot of the home page and the product pages: where everything is. */
export function Footer() {
  return (
    <footer className="au-footer">
      <div className="au-wide">
        <div className="au-footer-top">
          <div>
            <Logo />
            <p>The small operating system below your product.</p>
          </div>
          {columns.map(([title, links]) => (
            <nav key={title} aria-label={title}>
              <h2>{title}</h2>
              <ul>
                {links.map(([label, url]) => (
                  <li key={label}>
                    <FooterLink url={url}>{label}</FooterLink>
                    {url === '/micro-os' && (
                      <ul>
                        {parts.map((part) => (
                          <li key={part.url}>
                            <Link to={part.url}>{entry(part).text}</Link>
                          </li>
                        ))}
                      </ul>
                    )}
                  </li>
                ))}
              </ul>
            </nav>
          ))}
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
