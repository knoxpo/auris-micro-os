import { type CSSProperties, useState } from 'react';
import type { BlockGroup } from '@/lib/model';

/* Sizes in the units of the drawing. The boxes are HTML over it, so their text never shrinks. */
const cell = { width: 220, height: 124 };
const box = { width: 156, height: 56 };

interface Point {
  x: number;
  y: number;
}

interface Edge {
  from: BlockGroup;
  to: BlockGroup;
  number: number;
  text: string;
  path: string;
  label: Point;
  /** The end of the arrow, and the point that it comes from. */
  end: Point;
  control: Point;
}

const centre = ({ at = [0, 0] }: BlockGroup) => ({
  x: (at[0] + 0.5) * cell.width,
  y: (at[1] + 0.5) * cell.height,
});

/** Where a line from the middle of a box towards a point leaves the box. */
function border(from: Point, to: Point, gap: number) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const scale = Math.min(
    (box.width / 2 + gap) / Math.abs(dx || 1e-6),
    (box.height / 2 + gap) / Math.abs(dy || 1e-6),
  );
  return { x: from.x + dx * scale, y: from.y + dy * scale };
}

function edgesOf(groups: BlockGroup[]): Edge[] {
  const places = new Set(groups.map((group) => String(group.at)));
  let number = 0;
  return groups.flatMap((from) =>
    from.parts.flatMap((part) => {
      const to = groups.find((group) => group.name === part.name);
      if (!to?.at || !from.at) return [];
      const [start, end] = [centre(from), centre(to)];
      const [columns, rows] = [to.at[0] - from.at[0], to.at[1] - from.at[1]];
      const length = Math.hypot(end.x - start.x, end.y - start.y);
      // Two arrows between the same boxes bend apart, and one bends around a box in its way.
      const steps = Math.max(Math.abs(columns), Math.abs(rows));
      const blocked =
        steps > 1 &&
        (!columns || !rows || Math.abs(columns) === Math.abs(rows)) &&
        Array.from({ length: steps - 1 }, (_, i) => [
          (from.at?.[0] ?? 0) + (columns / steps) * (i + 1),
          (from.at?.[1] ?? 0) + (rows / steps) * (i + 1),
        ]).some((place) => places.has(String(place)));
      const both = to.parts.some((back) => back.name === from.name);
      const bend = blocked ? 92 : both ? 26 : 0;
      const side = { x: -(end.y - start.y) / length, y: (end.x - start.x) / length };
      const middle = {
        x: (start.x + end.x) / 2 + side.x * bend * 1.6,
        y: (start.y + end.y) / 2 + side.y * bend * 1.6,
      };
      const a = border(start, middle, 2);
      const b = border(end, middle, 9);
      number += 1;
      return [
        {
          from,
          to,
          number,
          text: part.text,
          path: `M ${a.x} ${a.y} Q ${middle.x} ${middle.y} ${b.x} ${b.y}`,
          end: b,
          control: middle,
          label: { x: (a.x + 2 * middle.x + b.x) / 4, y: (a.y + 2 * middle.y + b.y) / 4 },
        },
      ];
    }),
  );
}

/**
 * A state machine, or a map of what uses what. Choosing a box lists its arrows, and choosing an
 * arrow goes to where it leads. On a phone, the boxes are a plain list of buttons.
 */
export function Graph({ kind, groups }: { kind: 'states' | 'map'; groups: BlockGroup[] }) {
  const [name, setName] = useState((groups.find((group) => group.primary) ?? groups[0]).name);
  const chosen = groups.find((group) => group.name === name) ?? groups[0];
  const edges = edgesOf(groups);
  const out = edges.filter((edge) => edge.from === chosen);
  const into = kind === 'map' ? edges.filter((edge) => edge.to === chosen) : [];
  const columns = Math.max(...groups.map((group) => group.at?.[0] ?? 0)) + 1;
  const rows = Math.max(...groups.map((group) => group.at?.[1] ?? 0)) + 1;
  const width = columns * cell.width;
  // An arrow around a box in the last row needs room below it.
  const height = Math.max(rows * cell.height, ...edges.map((edge) => edge.label.y + 16));
  const lit = (edge: Edge) => out.includes(edge) || into.includes(edge);
  return (
    <div className="grid gap-3">
      <div
        className="au-graph"
        style={{ maxWidth: width, '--au-ratio': `${width} / ${height}` } as CSSProperties}
      >
        <svg viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
          {[...edges].sort((a, b) => Number(lit(a)) - Number(lit(b))).map((edge) => (
            <g key={edge.number} className="au-edge" data-lit={lit(edge) || undefined}>
              <path d={edge.path} />
              <path d={edge.path} className="au-flow" />
              <Head edge={edge} />
              {lit(edge) && (
                <>
                  <circle cx={edge.label.x} cy={edge.label.y} r="11" />
                  <text x={edge.label.x} y={edge.label.y + 4}>
                    {edge.number}
                  </text>
                </>
              )}
            </g>
          ))}
        </svg>
        {groups.map((group) => (
          <button
            key={group.name}
            type="button"
            className="au-node"
            aria-pressed={group === chosen}
            onClick={() => setName(group.name)}
            style={{
              left: `${(centre(group).x / width) * 100}%`,
              top: `${(centre(group).y / height) * 100}%`,
              width: `${(box.width / width) * 100}%`,
              height: `${(box.height / height) * 100}%`,
            }}
          >
            {group.name}
          </button>
        ))}
      </div>
      <div className="au-panel" data-tone="accent" role="status">
        <p className="text-sm">
          <strong className="font-semibold">{chosen.name}</strong>
          {chosen.note && `: ${chosen.note}`}
        </p>
        <EdgeList
          title={kind === 'states' ? 'What can happen' : 'Uses'}
          edges={out}
          target={(edge) => edge.to.name}
          choose={setName}
        />
        <EdgeList
          title="Used by"
          edges={into}
          target={(edge) => edge.from.name}
          choose={setName}
        />
        {out.length + into.length === 0 && (
          <p className="text-sm text-fd-muted-foreground">Nothing follows from here.</p>
        )}
      </div>
    </div>
  );
}

/** An arrow head in the direction in which the curve ends. */
function Head({ edge }: { edge: Edge }) {
  const { end, control } = edge;
  const angle = (Math.atan2(end.y - control.y, end.x - control.x) * 180) / Math.PI;
  return (
    <polygon points="-9,-4.5 1,0 -9,4.5" transform={`translate(${end.x} ${end.y}) rotate(${angle})`} />
  );
}

function EdgeList({
  title,
  edges,
  target,
  choose,
}: {
  title: string;
  edges: Edge[];
  target: (edge: Edge) => string;
  choose: (name: string) => void;
}) {
  if (edges.length === 0) return null;
  return (
    <div>
      <p className="au-eyebrow">{title}</p>
      <ul className="mt-1 grid gap-1">
        {edges.map((edge) => (
          <li key={edge.number}>
            <button type="button" className="au-action-row" onClick={() => choose(target(edge))}>
              <span className="au-number">{edge.number}</span>
              <span>
                {edge.text} <strong className="whitespace-nowrap">→ {target(edge)}</strong>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
