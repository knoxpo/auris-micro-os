import { Popover, PopoverContent, PopoverTrigger } from 'fumadocs-ui/components/ui/popover';
import { ChevronsUpDown, Tag } from 'lucide-react';
import { createContext, useContext, useState } from 'react';
import { Link } from 'react-router';
import { shownVersion, type Version } from './model';
import { repository } from './products';

/** Every version in the change log, newest first. */
export const Versions = createContext<Version[]>([]);

/** Only a version that is out gets its `v`. */
function Name({ version }: { version: Version }) {
  if (version.released) return `v${version.name}`;
  return (
    <>
      <span className="au-next">Next: </span>
      {version.name}
    </>
  );
}

/** The version in the header. It leads to its section of the change log. */
export function VersionBadge() {
  const version = shownVersion(useContext(Versions));
  if (!version) return null;
  return (
    <Link
      to={version.url}
      className="au-version"
      data-next={version.released ? undefined : true}
      title={`${version.name}: ${version.state.toLowerCase()}. See what is in it`}
    >
      <Name version={version} />
    </Link>
  );
}

/** The menu below the choice of modules in the sidebar. Each version opens its section. */
export function VersionMenu() {
  const versions = useContext(Versions);
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  const shown = shownVersion(versions);
  if (!shown) return null;
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger className="au-versions" aria-label={`Versions. ${shown.name}: ${shown.state.toLowerCase()}`}>
        <Tag aria-hidden="true" />
        <span>
          <Name version={shown} />
        </span>
        <ChevronsUpDown aria-hidden="true" className="ms-auto" />
      </PopoverTrigger>
      <PopoverContent className="au-versions-list" align="start">
        {versions.map((version) => (
          <Link key={version.name} to={version.url} onClick={close}>
            <span>
              {version.name}
              {version.released && version === shown && <span className="au-chip">Newest</span>}
            </span>
            <small>{version.state}</small>
          </Link>
        ))}
        <hr />
        <Link to="/docs/changelog#unreleased" onClick={close}>
          Unreleased changes
        </Link>
        <a href={`${repository}/releases`}>Releases on GitHub</a>
      </PopoverContent>
    </Popover>
  );
}
