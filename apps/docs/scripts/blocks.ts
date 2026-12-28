import { existsSync } from 'node:fs';
import { join } from 'node:path';
import type { Block, BlockGroup } from '../src/model';
import { docsDir } from './paths';

/**
 * Illustrations of a guide, written in its Markdown:
 *
 * - A `layers` or `steps` code fence with a title. `# Name | note` starts a group, `# * Name`
 *   highlights it, and `- [Part](guide.md): text` or `- Part: text` adds a part to it.
 * - A `states` or `map` fence is a graph. `# Name @ column,row | note` places a state or a module, and
 *   `- Name: text` is an arrow to another one: what leads there, or what it is used for.
 * - `::demo name Caption.` shows `src/demos/<name>.tsx`. The caption says what the reader can
 *   learn from it, because readers of the Markdown twin get only the caption.
 */
const pattern = /^\x60{3}(layers|steps|states|map) (.+)\n([\s\S]+?)\n\x60{3}$|^::demo ([\w-]+) (.+)$/gm;

/** Whether a fence is a figure, and not code. */
export const isFigure = (fence: string) => fence.replace(pattern, '') === '';

function groups(source: string, title: string, path: string): BlockGroup[] {
  const out: BlockGroup[] = [];
  for (const line of source.split('\n').filter((text) => text.trim())) {
    const group = /^# (\* )?([^|@]+?)(?: @ (\d+),(\d+))?(?: \| (.+))?$/.exec(line);
    const part = /^- (?:\[([^\]]+)\]\(([^)\s]+)\)|([^:]+))(?:: (.+))?$/.exec(line);
    if (group) out.push({
        name: group[2],
        note: group[5],
        primary: !!group[1],
        at: group[3] ? [Number(group[3]), Number(group[4])] : undefined,
        parts: [],
      });
    else if (part && out.length)
      out.at(-1)?.parts.push({ name: part[1] ?? part[3], href: part[2], text: part[4] ?? '' });
    else throw new Error(`Malformed line "${line}" in block "${title}" of ${path}`);
  }
  return out;
}

/** Every arrow of a graph has to lead to one of its own boxes, and each box needs a place. */
function checkGraph(kind: string, list: BlockGroup[], title: string, path: string) {
  if (kind !== 'states' && kind !== 'map') return list;
  const places = new Set(list.map((group) => String(group.at)));
  if (places.size !== list.length || list.some((group) => !group.at))
    throw new Error(`Two boxes share a place, or one has none, in "${title}" of ${path}`);
  for (const part of list.flatMap((group) => group.parts))
    if (!list.some((group) => group.name === part.name))
      throw new Error(`Unknown box "${part.name}" in "${title}" of ${path}`);
  return list;
}

/** Take the illustrations out of a guide, leaving `::au-block <index>` where each one stood. */
export function extractBlocks(body: string, path: string) {
  const blocks: Block[] = [];
  const text = body.replace(pattern, (_, kind, title, source, demo, caption) => {
    if (demo && !existsSync(join(docsDir, 'src/demos', `${demo}.tsx`)))
      throw new Error(`Unknown demo ${demo} in ${path}`);
    blocks.push(
      demo
        ? { kind: 'demo', name: demo, title: caption }
        : { kind, title, groups: checkGraph(kind, groups(source, title, path), title, path) },
    );
    return `::au-block ${blocks.length - 1}`;
  });
  const malformed = /^(?:::demo|\x60{3}(?:layers|steps|states|map)\b).*$/m.exec(text);
  if (malformed) throw new Error(`Malformed illustration "${malformed[0]}" in ${path}`);
  return { text, blocks };
}

/** One illustration as Markdown, for agents, search and readers without the site. */
export function describeBlock(block: Block) {
  if (block.kind === 'demo') return `Interactive on the website: ${block.title}`;
  const lines = block.groups.flatMap((group, index) => [
    `${block.kind === 'steps' ? `${index + 1}.` : '-'} **${group.name}**${group.note ? `: ${group.note}` : ''}`,
    ...group.parts.map(
      (part) =>
        `   - ${block.kind === 'states' ? 'to ' : block.kind === 'map' ? 'uses ' : ''}${part.href ? `[${part.name}](${part.href})` : part.name}${part.text ? `: ${part.text}` : ''}`,
    ),
  ]);
  const order = block.kind === 'layers' ? ', from top to bottom' : '';
  return `${block.title}${order}:\n\n${lines.join('\n')}`;
}

/** Put descriptions where {@link extractBlocks} left its markers. */
export const describeBlocks = (body: string, blocks: Block[]) =>
  body.replace(/^::au-block (\d+)$/gm, (_, index) => describeBlock(blocks[index]));

/** Turn the rendered markers into comments that the page splits on, as `codeTabs` does. */
export const embedBlocks = (html: string, blocks: Block[]) =>
  html.replace(
    /<p>::au-block (\d+)<\/p>/g,
    // Encoding leaves no `>`, so the data cannot end the comment.
    (_, index) => `<!--au-block:${encodeURIComponent(JSON.stringify(blocks[index]))}-->`,
  );
