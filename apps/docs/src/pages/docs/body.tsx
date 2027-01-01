import { useMemo } from 'react';
import { Code } from '@/components/code';
import { base } from '@/lib/base';
import type { Block } from '@/lib/model';
import { Illustration } from './blocks';

/** Links in rendered Markdown start at the root, so they need the base path in front. */
const withBase = (html: string) =>
  base === '/' ? html : html.replace(/(href|src)="\//g, `$1="${base}`);

type Segment =
  | { kind: 'html'; html: string }
  | { kind: 'code'; code: string }
  | { kind: 'block'; block: Block };

/** Split rendered Markdown into prose, code and figures, so that code gets a Fumadocs code block. */
function segmentsOf(html: string): Segment[] {
  const segments: Segment[] = [];
  let last = 0;
  for (const match of html.matchAll(
    /<pre class="shiki[^"]*"[^>]*>([\s\S]*?)<\/pre>|<!--au-block:([^>]*)-->/g,
  )) {
    segments.push({ kind: 'html', html: html.slice(last, match.index) });
    if (match[2] !== undefined)
      segments.push({ kind: 'block', block: JSON.parse(decodeURIComponent(match[2])) });
    else
      segments.push({ kind: 'code', code: match[1] });
    last = match.index + match[0].length;
  }
  segments.push({ kind: 'html', html: html.slice(last) });
  return segments.filter((segment) => segment.kind !== 'html' || segment.html.trim());
}

/** The text of a page, from the HTML that `scripts/generate.ts` made. */
export function Body({ html }: { html: string }) {
  const segments = useMemo(() => segmentsOf(html), [html]);
  // The segments of a page never change their order, so their index is a stable key.
  return segments.map((segment, index) => {
    if (segment.kind === 'block') return <Illustration key={index} block={segment.block} />;
    if (segment.kind === 'code') return <Code key={index} html={segment.code} />;
    return <div key={index} dangerouslySetInnerHTML={{ __html: withBase(segment.html) }} />;
  });
}
