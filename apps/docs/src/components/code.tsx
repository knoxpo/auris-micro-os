import { CodeBlock, Pre } from 'fumadocs-ui/components/codeblock';
import { createContext, type ReactNode, useContext } from 'react';
import type { SnippetName } from '@/data/snippets';

/** Code that `scripts/highlight.ts` has coloured, with a number at each line. */
export function Code({ html, title, dark }: { html: string; title?: ReactNode; dark?: boolean }) {
  return (
    <CodeBlock title={title} data-line-numbers className={dark ? 'au-code-dark' : undefined}>
      <Pre className="shiki" dangerouslySetInnerHTML={{ __html: html }} />
    </CodeBlock>
  );
}

export const Snippets = createContext<Record<string, string>>({});

/** One of the samples in `snippets.ts`, on the dark ground of the product pages. */
export function Snippet({ name, title }: { name: SnippetName; title: string }) {
  return <Code html={useContext(Snippets)[name]} title={title} dark />;
}
