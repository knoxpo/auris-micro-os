import type { ReactNode } from 'react';
import { Link, NavLink } from 'react-router';
import dark from '../../../brand/logos/auris-micro-os-dark.svg';
import light from '../../../brand/logos/auris-micro-os-light.svg';
import { products } from './products';
import { VersionBadge } from './versions';

export const repository = 'https://github.com/knoxpo/auris-micro-os';

/** The menu at the top of every page: the products, each with its part of the docs, and what is new. */
export const menu = [
  ...products.map(({ name, url }) => ({ text: name.replace(/^Auris /, ''), url: url as string })),
  { text: 'Changelog', url: '/docs/changelog' },
];

/** What follows the logo in the docs: a badge that says where the reader is, the version, and the menu. */
export function DocsNav() {
  return (
    <>
      <Link to="/docs" className="au-docs-badge" aria-label="Start of the docs">
        Docs
      </Link>
      <VersionBadge />
      <nav className="au-docs-nav" aria-label="Main">
        {menu.map(({ text, url }) => (
          <NavLink key={url} to={url}>
            {text}
          </NavLink>
        ))}
      </nav>
    </>
  );
}

/**
 * The full lockup. In the header it is 88 px wide by choice of the project owner, below the 160 px
 * that the brand guide asks for. Everywhere else it keeps to the guide.
 */
export function Logo({ className = 'w-22' }: { className?: string }) {
  return (
    <span className="au-logo">
      <img src={light} alt="Auris Micro OS" className={`${className} dark:hidden`} />
      <img src={dark} alt="Auris Micro OS" className={`${className} not-dark:hidden`} />
    </span>
  );
}

const columns: Array<[title: string, links: Array<[label: string, url: string]>]> = [
  ['Products', products.map(({ name, url }) => [name === 'CLI' ? 'Auris CLI' : name, url])],
  [
    'Start',
    [
      ['Overview', '/docs'],
      ['Installation', '/docs/installation'],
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
      ['Contributing', '/docs/contributing/branches'],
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
            <Logo className="w-44" />
            <p>A small real-time operating system in Rust, for constrained microcontrollers.</p>
          </div>
          {columns.map(([title, links]) => (
            <nav key={title} aria-label={title}>
              <h2>{title}</h2>
              <ul>
                {links.map(([label, url]) => (
                  <li key={label}>
                    <FooterLink url={url}>{label}</FooterLink>
                  </li>
                ))}
              </ul>
            </nav>
          ))}
        </div>
        <Copyright />
      </div>
    </footer>
  );
}

/** The last line of every page. */
export function Copyright() {
  return (
    <div className="au-copyright">
      <p>
        Baked with{' '}
        <span className="au-heart" role="img" aria-label="love">
          ♥
        </span>{' '}
        in India · © 2026 <a href="https://knoxpo.com/">Knoxpo Solutions</a> · MIT or Apache-2.0
      </p>
    </div>
  );
}
