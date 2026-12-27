import { createHighlighterCore } from '@shikijs/core';
import { createJavaScriptRegexEngine } from '@shikijs/engine-javascript';
import json from '@shikijs/langs/json';
import rust from '@shikijs/langs/rust';
import shellscript from '@shikijs/langs/shellscript';
import toml from '@shikijs/langs/toml';
import githubDark from '@shikijs/themes/github-dark';
import githubLight from '@shikijs/themes/github-light';

const shiki = await createHighlighterCore({
  langs: [shellscript, json, toml, rust],
  themes: [githubLight, githubDark],
  engine: createJavaScriptRegexEngine(),
});
const themes = { light: 'github-light', dark: 'github-dark' } as const;
const aliases: Record<string, string> = {
  sh: 'shellscript',
  bash: 'shellscript',
  rs: 'rust',
};

function decode(html: string) {
  return html
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&quot;', '"')
    .replaceAll('&#39;', "'")
    .replaceAll('&amp;', '&');
}

/** Replace the plain fenced code blocks of rendered Markdown with dual-theme Shiki markup. */
export function highlightHtml(html: string) {
  return html.replace(
    /<pre><code(?: class="language-([\w-]+)")?>([\s\S]*?)<\/code><\/pre>/g,
    (_, language: string | undefined, body: string) => {
      const lang = aliases[language ?? ''] ?? language ?? 'text';
      const known = shiki.getLoadedLanguages().includes(lang);
      return shiki.codeToHtml(decode(body).replace(/\n$/, ''), {
        lang: known ? lang : 'text',
        themes,
        defaultColor: false,
      });
    },
  );
}

export function disposeHighlighter() {
  shiki.dispose();
}
