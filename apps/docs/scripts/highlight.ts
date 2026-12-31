import { createHighlighterCore } from '@shikijs/core';
import { createJavaScriptRegexEngine } from '@shikijs/engine-javascript';
import c from '@shikijs/langs/c';
import json from '@shikijs/langs/json';
import rust from '@shikijs/langs/rust';
import toml from '@shikijs/langs/toml';

/** The colours of the brand, as readable text on the code background: one set for each theme. */
function theme(type: 'light' | 'dark', set: Record<string, string>) {
  const rule = (colour: string, ...scope: string[]) => ({
    scope,
    settings: { foreground: set[colour] },
  });
  return {
    name: `auris-${type}`,
    type,
    colors: { 'editor.foreground': set.text, 'editor.background': set.ground },
    settings: [
      { settings: { foreground: set.text, background: set.ground } },
      rule('quiet', 'comment', 'punctuation', 'keyword.operator', 'meta.attribute'),
      rule('keyword', 'keyword', 'storage', 'variable.language', 'entity.name.section'),
      rule('quiet', 'keyword.operator'),
      rule('string', 'string', 'punctuation.definition.string', 'markup.inserted'),
      rule('number', 'constant', 'support.constant', 'constant.other.option'),
      rule('type', 'entity.name.type', 'entity.name.namespace', 'support.type', 'variable.other.key'),
      rule('call', 'entity.name.function', 'support.function', 'entity.name.command'),
    ],
  };
}

const themes = { light: 'auris-light', dark: 'auris-dark' } as const;

/** What a command prints: states, addresses, sizes, paths and the names at the start of a line. */
const output = {
  name: 'output',
  scopeName: 'source.output',
  repository: {},
  patterns: [
    { match: '^ok\\b', name: 'markup.inserted' },
    { match: '\\bplanned\\b', name: 'comment' },
    { match: '"[^"]*"', name: 'string.quoted' },
    { match: '\\b[A-Z]{2,}-\\d+\\b', name: 'keyword' },
    { match: '\\b0x[0-9A-Fa-f]+\\b', name: 'constant.numeric' },
    { match: '(?<![\\w/])/?[\\w.-]+(?:/[\\w.-]+)+', name: 'entity.name.function' },
    { match: '^  [a-z][a-z ]*?(?=  )', name: 'entity.name.type' },
    {
      match: '(?<![\\w.-])\\d+(?:[.-]\\d+)*(?: (?:KiB|MiB|bytes)\\b)?(?![\\w.])',
      name: 'constant.numeric',
    },
  ],
};

/** Commands to type. The shell grammar of Shiki misses a command that starts with a variable. */
const command = {
  name: 'command',
  scopeName: 'source.command',
  repository: {},
  patterns: [
    { match: '(?:^|(?<=\\s))#.*$', name: 'comment' },
    { match: '(?:^\\s*|(?<=(?:&&|\\|) ))[\\w$./-]+(?!\\S)', name: 'entity.name.function' },
    { match: '"[^"]*"|\'[^\']*\'', name: 'string.quoted' },
    { match: '(?<=\\s)--?[A-Za-z][\\w-]*', name: 'constant.other.option' },
    { match: '\\$\\w+|<[\\w ]+>', name: 'entity.name.type' },
    { match: '&&|[|;=\\\\]', name: 'keyword.operator' },
    { match: '[^\\s"\'$<>|&;=\\\\]+', name: 'string.unquoted' },
  ],
};

const colours = {
  light: {
    ground: '#ffffff',
    text: '#20222d',
    quiet: '#666a7b',
    keyword: '#8a3f83',
    string: '#23695d',
    number: '#87541f',
    type: '#4c4fa8',
    call: '#1f629c',
  },
  dark: {
    ground: '#12141d',
    text: '#f8f7f3',
    quiet: '#9a9eb3',
    keyword: '#e2aade',
    string: '#83d1c3',
    number: '#f0be8c',
    type: '#b0b1ff',
    call: '#8fc7f7',
  },
};

const shiki = await createHighlighterCore({
  langs: [c, command, json, toml, rust, output],
  themes: [theme('light', colours.light), theme('dark', colours.dark)],
  engine: createJavaScriptRegexEngine(),
});
const aliases: Record<string, string> = {
  sh: 'command',
  bash: 'command',
  powershell: 'command',
  rs: 'rust',
  text: 'output',
};

function decode(html: string) {
  return html
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&quot;', '"')
    .replaceAll('&#39;', "'")
    .replaceAll('&amp;', '&');
}

/** Colour a piece of code for both themes. An unknown language is an error. */
export function highlight(code: string, language = 'text') {
  const lang = aliases[language] ?? language;
  if (!shiki.getLoadedLanguages().includes(lang))
    throw new Error(`No colours for the language ${language}. Add it to scripts/highlight.ts`);
  return shiki.codeToHtml(code, {
    lang,
    themes,
    defaultColor: false,
    transformers: [
      {
        pre(node) {
          node.properties['data-language'] = lang;
        },
        // The Rust grammar takes the number in `Stack<4096>` for a name.
        span(node) {
          const [text] = node.children;
          if (text?.type === 'text' && /^\d[\d_]*$/.test(text.value))
            node.properties.style = `--shiki-light:${colours.light.number};--shiki-dark:${colours.dark.number}`;
        },
      },
    ],
  });
}

/** Colour the fenced code blocks of rendered Markdown. */
export const highlightHtml = (html: string) =>
  html.replace(
    /<pre><code(?: class="language-([\w-]+)")?>([\s\S]*?)<\/code><\/pre>/g,
    (_, language: string | undefined, body: string) =>
      highlight(decode(body).replace(/\n$/, ''), language),
  );

/** Coloured code without the `<pre>` around it, which the site draws itself. */
export const highlightInner = (code: string, language: string) =>
  highlight(code, language).replace(/^<pre[^>]*>|<\/pre>$/g, '');
