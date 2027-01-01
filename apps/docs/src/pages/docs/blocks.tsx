import {
  type ComponentType,
  lazy,
  Component as ReactComponent,
  type ReactNode,
  Suspense,
  useId,
  useState,
} from 'react';
import { Link } from 'react-router';
import { Graph } from './graph';
import { Arrow } from '@/components/kit';
import type { Block, BlockGroup } from '@/lib/model';

/** Every demo is its own chunk, fetched only by the pages that show it. */
const demos = Object.fromEntries(
  Object.entries(import.meta.glob<{ default: ComponentType }>('/src/demos/*.tsx')).map(
    ([path, load]) => [path.slice('/src/demos/'.length, -'.tsx'.length), lazy(load)],
  ),
);

/** An illustration of a guide: layers, steps or a live demo. */
export function Illustration({ block }: { block: Block }) {
  const id = useId();
  const Demo = block.kind === 'demo' ? demos[block.name] : undefined;
  return (
    <figure
      className="au-figure not-prose"
      aria-labelledby={id}
      data-demo={block.kind === 'demo' ? block.name : undefined}
    >
      <figcaption id={id} className="au-figure-title">
        {block.title}
        {block.kind === 'layers' &&
          block.groups.some((group) => group.parts.some((part) => part.text)) &&
          '. Choose a part to read about it.'}
      </figcaption>
      <div className="au-figure-body @container">
        {block.kind === 'layers' && <Layers groups={block.groups} />}
        {block.kind === 'steps' && <Steps groups={block.groups} />}
        {(block.kind === 'states' || block.kind === 'map') && (
          <Graph kind={block.kind} groups={block.groups} />
        )}
        {Demo && (
          <Boundary>
            <Suspense fallback={<p className="min-h-64 text-sm">Loading the demo…</p>}>
              <Demo />
            </Suspense>
          </Boundary>
        )}
      </div>
    </figure>
  );
}

/** A demo that cannot load, for example offline, must not take the guide with it. */
class Boundary extends ReactComponent<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override render() {
    return this.state.failed ? (
      <p role="alert" className="text-sm">
        This demo could not be loaded. Reload the page to try again.
      </p>
    ) : (
      this.props.children
    );
  }
}

type Part = BlockGroup['parts'][number];

function PartLink({ part }: { part: Part }) {
  if (!part.href) return null;
  const className = 'whitespace-nowrap font-medium text-fd-primary underline underline-offset-2';
  return part.href.startsWith('/docs') ? (
    <Link to={part.href} className={className}>
      Read the guide
    </Link>
  ) : (
    <a href={part.href} className={className}>
      Read more
    </a>
  );
}

/** Stacked boxes of parts. Choosing a part explains it in its box and leaves the other boxes
 * alone, so the chosen button never moves. */
function Layers({ groups }: { groups: BlockGroup[] }) {
  const [open, setOpen] = useState<Record<string, Part | undefined>>({});
  return (
    <ol>
      {groups.map((group, index) => {
        const chosen = open[group.name];
        return (
          <li key={group.name}>
            {index > 0 && <Arrow />}
            <div className="au-panel" data-tone={group.primary ? 'accent' : 'idle'}>
              <p className="text-balance text-center text-base font-semibold">{group.name}</p>
              {group.note && (
                <p className="text-balance text-center text-xs text-fd-muted-foreground">
                  {group.note}
                </p>
              )}
              {group.parts.length > 0 && (
                <div className="au-parts">
                  {group.parts.map((part) =>
                    part.text || part.href ? (
                      <button
                        key={part.name}
                        type="button"
                        className="au-part"
                        aria-expanded={chosen === part}
                        onClick={() =>
                          setOpen({ ...open, [group.name]: chosen === part ? undefined : part })
                        }
                      >
                        {part.name}
                      </button>
                    ) : (
                      <span key={part.name} className="au-part">
                        {part.name}
                      </span>
                    ),
                  )}
                </div>
              )}
              {chosen && (
                <p role="status" className="rounded-lg border bg-fd-background p-3 text-sm">
                  <strong className="font-semibold">{chosen.name}</strong>
                  {chosen.text && `: ${chosen.text}`} <PartLink part={chosen} />
                </p>
              )}
            </div>
          </li>
        );
      })}
    </ol>
  );
}

/** Numbered stages, one below the other. */
function Steps({ groups }: { groups: BlockGroup[] }) {
  return (
    <ol className="au-stages">
      {groups.map((group) => (
        <li key={group.name} className="au-stage" data-primary={group.primary || undefined}>
          <p className="text-sm font-semibold">{group.name}</p>
          {group.note && <p className="text-sm text-fd-muted-foreground">{group.note}</p>}
          {group.parts.length > 0 && (
            <ul className="mt-1 list-disc ps-4 text-sm text-fd-muted-foreground">
              {group.parts.map((part) => (
                <li key={part.name}>
                  <span className="text-fd-foreground">{part.name}</span>
                  {part.text && `: ${part.text}`} <PartLink part={part} />
                </li>
              ))}
            </ul>
          )}
        </li>
      ))}
    </ol>
  );
}
