import { readdirSync, readFileSync } from 'node:fs';
import { basename, dirname, join, relative } from 'node:path';
import { root } from './paths';

/**
 * The reference pages take signatures, fields and comments from the Rust code each time the site is
 * built. In a page:
 *
 *     ::api crates/kernel/src/time.rs Duration
 *     - Duration: What it is, if the code has no comment.
 *     - from_millis: The same for a method. Text here comes after a comment of the code.
 *     - app= This replaces the comment of the code.
 *     - from_millis.millis: What a parameter is. If one is explained, all have to be.
 *     - from_millis.returns: What comes back.
 *     - Duration.field: A field or a variant that has no comment. A table shows them once each has one.
 *
 * `Event as ButtonEvent` gives the name under which programs know it. `Level as log::Level` or
 * `App as shell::App` gives it with its module, which tells two of the same name apart. `::api-inside` is for code that
 * programs do not use: other pages do not link to it. `::api-index kernel/reference` lists all names of
 * the pages below that address, and can take several. Anything public without an explanation is an error, and so is a name
 * that the code no longer has. What the `auris` package passes on from elsewhere is found there by its
 * `pub use`, and a decorator is shown as `#[auris::main]`. A macro of a module, which the module passes on
 * from its package, is shown as `shell::app!`.
 */
interface Item {
  name: string;
  /** As a program writes it, such as `println!` or `#[auris::main]`. */
  shown: string;
  code: string;
  docs: string;
  line: number;
}

const files = new Map<string, string[]>();
function linesOf(file: string): string[] {
  const known = files.get(file);
  if (known) return known;
  const all = readFileSync(join(root, file), 'utf8').split('\n');
  const tests = all.findIndex((line, i) => line === '#[cfg(test)]' && /^mod \w+ \{$/.test(all[i + 1]));
  const lines = tests < 0 ? all : all.slice(0, tests);
  files.set(file, lines);
  return lines;
}

const indentOf = (line: string) => /^ */.exec(line)?.[0] ?? '';

/** Comments of rustdoc as plain Markdown: no links into the code, and no hidden lines. */
function clean(comment: string[]) {
  let inside = false;
  const lines = comment.flatMap((line) => {
    if (line.startsWith('```')) {
      inside = !inside;
      return inside ? '```rust' : '```';
    }
    return inside && /^#( |$)/.test(line) ? [] : line;
  });
  return lines
    .join('\n')
    .replace(/\[(`[^`]+`)\](?:\([^)]*\))?/g, '$1')
    .replace(/`(?:crate|Self)::/g, '`')
    .replace(/^# (.+)\n+/gm, '**$1.** ')
    .trim();
}

/** The comment above a line, or nothing if the code hides it from readers. */
function commentAbove(lines: string[], at: number) {
  const comment: string[] = [];
  for (let i = at - 1; i >= 0; i--) {
    const line = lines[i].trim();
    if (line === '#[doc(hidden)]') return undefined;
    // An attribute over several lines.
    if (line === ')]') while (!lines[i].trim().startsWith('#[')) i--;
    else if (line.startsWith('///')) comment.unshift(line.slice(3).replace(/^ /, ''));
    else if (!line.startsWith('#[')) break;
  }
  return clean(comment);
}

/** The declaration without its body, and without fields that programs cannot reach. */
function declaration(lines: string[], at: number, kind: string) {
  const indent = indentOf(lines[at]);
  const cut = (line: string) => line.slice(indent.length);
  const first = cut(lines[at]);
  if (kind === 'struct' || kind === 'enum') {
    if (first.endsWith(';')) return first.replace(/\((?!.*\bpub ).*\);$/, '(/* private */);');
    if (first.endsWith('}')) return first;
    const end = lines.indexOf(`${indent}}`, at);
    const body = lines.slice(at + 1, end).map(cut);
    if (kind === 'enum') return [first, ...body, '}'].join('\n');
    const open: string[] = [];
    let comment: string[] = [];
    for (const line of body) {
      if (/^ *(\/\/\/|#\[)/.test(line)) comment.push(line);
      else {
        if (/^ *pub /.test(line)) open.push(...comment, line);
        comment = [];
      }
    }
    return open.length ? [first, ...open, '}'].join('\n') : `${first} /* private */ }`;
  }
  if (kind === 'trait') {
    // All methods with their comments, without what a method does by default.
    const end = lines.indexOf(`${indent}}`, at);
    let inBody = false;
    const body = lines.slice(at + 1, end).flatMap((line) => {
      const text = cut(line);
      if (inBody) {
        inBody = text !== '    }';
        return [];
      }
      inBody = text.endsWith(' {');
      return [text.replace(/ \{$/, ';')];
    });
    return [first, ...body, '}'].join('\n');
  }
  const end = lines.findIndex((line, i) => i >= at && /[{;]$/.test(line));
  return lines
    .slice(at, end + 1)
    .map(cut)
    .join('\n')
    .replace(/ \{$/, '');
}

const publicItem = /^ *pub (?:(?:const|unsafe) )*(struct|enum|fn|const|type|trait) (\w+)/;

/** Where our own code has what one package passes on for another, such as `auris_async::run`. */
function origin(path: string, name: string) {
  const file = path.replace(/^auris_(\w+)::(\w+)$/, (_, part: string) => `crates/${part.replaceAll('_', '-')}/src/lib.rs`);
  if (file === path) return '';
  const own = path.split('::')[1];
  const lines = linesOf(file);
  const at = lines.findIndex((line) => publicItem.exec(line)?.[2] === own);
  if (at < 0) throw new Error(`${file} has no public ${own}, which auris passes on`);
  return declaration(lines, at, publicItem.exec(lines[at])?.[1] ?? '').replace(new RegExp(`\\b${own}\\b`), name);
}

const isDecorator = (name: string) =>
  linesOf('crates/macros/src/lib.rs').some((line, i, all) => line.startsWith(`pub fn ${name}(`) && all[i - 1] === '#[proc_macro_attribute]');

function find(file: string, name: string): { item: Item; members: Item[] } {
  const lines = linesOf(file);
  const passedOn = new RegExp(`^pub use (\\w+::(?:\\w+ as )?${name});$`);
  const at = lines.findIndex(
    (line) => publicItem.exec(line)?.[2] === name || line === `macro_rules! ${name} {` || passedOn.test(line),
  );
  if (at < 0) throw new Error(`${file} has no public ${name}. Correct its reference page`);
  const kind = publicItem.exec(lines[at])?.[1];
  const docs = commentAbove(lines, at);
  if (docs === undefined) throw new Error(`${name} in ${file} is hidden`);
  const from = passedOn.exec(lines[at])?.[1].replace(/ as .*/, '');
  const inModule = from?.startsWith('crate::') ?? false;
  const macro = from ? inModule || from.startsWith('auris_macros::') : !kind;
  const item = {
    name,
    shown: !macro
      ? name
      : inModule
        ? `${basename(file, '.rs')}::${name}!`
        : from && isDecorator(name)
          ? `#[auris::${name}]`
          : `${name}!`,
    docs,
    line: at + 1,
    code: kind ? declaration(lines, at, kind) : from && !macro ? origin(from, name) : '',
  };
  const members: Item[] = [];
  const start = new RegExp(`^ *impl(?:<[^{]*>)? ${name}(?:<[^{]*>)? \\{$`);
  // A type can get its methods in another file of the same folder.
  const folder = dirname(join(root, file));
  const others = readdirSync(folder).filter((other) => other.endsWith('.rs') && other !== basename(file));
  for (const lines of [file, ...others.map((other) => join(dirname(file), other))].map(linesOf))
    for (const [i, line] of lines.entries()) {
      if (!start.test(line)) continue;
      const indent = indentOf(line);
      for (let j = i + 1; lines[j] !== `${indent}}`; j++) {
        const member = publicItem.exec(lines[j]);
        if (!member || indentOf(lines[j]).length !== indent.length + 4) continue;
        const about = commentAbove(lines, j);
        if (about === undefined) continue;
        members.push({ name: member[2], shown: member[2], docs: about, line: j + 1, code: declaration(lines, j, member[1]) });
      }
    }
  // What a program must not call without care comes last.
  return { item, members: members.sort((a, b) => Number(/^pub unsafe/.test(a.code)) - Number(/^pub unsafe/.test(b.code))) };
}

/** Where a name is explained. */
export interface Known {
  name: string;
  page: string;
  heading: string;
  summary: string;
}

/** Without its links, because they start at the page that has them. */
const firstSentence = (text: string) =>
  (/^[\s\S]+?[.!?](?=\s|$)/.exec(text)?.[0] ?? text).replace(/\s+/g, ' ').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1');

/** Splits at the commas that are in no bracket. */
function splitList(text: string) {
  const parts = [''];
  let depth = 0;
  for (const [i, char] of [...text].entries()) {
    if ('([{<'.includes(char)) depth++;
    else if (')]}'.includes(char) || (char === '>' && text[i - 1] !== '-')) depth--;
    if (char === ',' && !depth) parts.push('');
    else parts[parts.length - 1] += char;
  }
  return parts.map((part) => part.replace(/\s+/g, ' ').trim()).filter(Boolean);
}

/** The parameters of a function without `self`, and the type that it returns. */
export function parametersOf(code: string) {
  const start = code.indexOf('(', code.search(/\bfn /));
  let end = start;
  for (let depth = 0; end < code.length; end++) {
    if (code[end] === '(') depth++;
    if (code[end] === ')' && !--depth) break;
  }
  const parameters = splitList(code.slice(start + 1, end)).flatMap((part) => {
    const match = /^(?:mut )?_?(\w+): (.+)$/.exec(part);
    return match ? [{ name: match[1], type: match[2] }] : [];
  });
  return { parameters, returns: /^\) -> ([\s\S]+)$/.exec(code.slice(end))?.[1].replace(/\s+/g, ' ') };
}

const cell = (text: string) => text.replace(/\s+/g, ' ').replaceAll('|', '\\|');

/** The public fields of a struct or the variants of an enum, each with its comment, and the code without these. */
export function partsOf(code: string) {
  const kind = /^pub (struct|enum) .*\{$/m.exec(code)?.[1];
  if (!kind) return undefined;
  const parts: { name: string; type?: string; docs: string }[] = [];
  let comment: string[] = [];
  const kept = code.split('\n').filter((line) => {
    const text = /^ {4}\/\/\/ ?(.*)$/.exec(line);
    if (text) comment.push(text[1]);
    const [, name, type] = /^ {4}(?:pub )?(\w+)(?:: (.+),$)?/.exec(line) ?? [];
    if (name) {
      parts.push({ name, type, docs: clean(comment) });
      comment = [];
    }
    return !text;
  });
  return { title: kind === 'enum' ? 'Variants' : 'Fields', parts, code: kept.join('\n') };
}

/** The methods of a trait, each with its comment, and the code of the trait without these comments. */
export function methodsOf(code: string) {
  if (!/^pub (?:unsafe )?trait /m.test(code)) return undefined;
  const methods: { name: string; docs: string; code: string }[] = [];
  const kept: string[] = [];
  let comment: string[] = [];
  let open = false;
  for (const line of code.split('\n')) {
    if (/^ {4}\/\/\//.test(line)) {
      comment.push(line);
      continue;
    }
    const name = /^ {4}(?:async |const |unsafe )*fn (\w+)/.exec(line)?.[1];
    if (name) methods.push({ name, docs: clean(comment.map((text) => text.replace(/^ *\/\/\/ ?/, ''))), code: '' });
    // Of a constant or a type, the comment stays where it is.
    else if (!open) kept.push(...comment);
    if (name || !open) comment = [];
    open ||= !!name;
    if (open) methods[methods.length - 1].code += `${line.slice(4)}\n`;
    if (open && /[;}]$/.test(line)) open = false;
    kept.push(line);
  }
  for (const method of methods) method.code = method.code.trimEnd();
  return { methods, code: kept.join('\n') };
}

const directive = /^::api(-inside)? (\S+) (\w+)(?: as ([\w:]+))?((?:\n- [^\n]+)*)$/gm;

/** Write the items of a page out as Markdown, and note where each one is. */
export function expandItems(body: string, path: string, known: Known[]) {
  const expanded = body.replace(directive, (_, inside, file, name, alias, notes: string) => {
    const own = new Map(
      Array.from(notes.matchAll(/^- (\w+(?:\.\w+)?)(?::|(=)) (.+)$/gm), (match) => [match[1], { text: match[3], alone: !!match[2] }] as const),
    );
    const { item, members } = find(file, name);
    const shown = alias ?? item.shown;
    const explain = ({ name: part, docs }: Item) => {
      const more = own.get(part);
      const text = [more?.alone ? '' : docs, more?.text].filter(Boolean).join('\n\n');
      own.delete(part);
      if (!text) throw new Error(`${path} has to explain ${part} of ${name}. The code has no comment`);
      return text;
    };
    const code = (text: string) => (text ? `\`\`\`rust\n${text}\n\`\`\`\n\n` : '');
    const take = (key: string) => {
      const text = own.get(key)?.text;
      own.delete(key);
      return text;
    };
    /** What goes in and what comes out, if the page explains it. */
    const signature = ({ name: part, code: text }: Item) => {
      if (![...own.keys()].some((key) => key.startsWith(`${part}.`)) || !/\bfn /.test(text)) return '';
      const { parameters, returns } = parametersOf(text);
      const rows = parameters.map(({ name: parameter, type }) => {
        const about = take(`${part}.${parameter}`);
        if (!about) throw new Error(`${path} has to explain the parameter ${parameter} of ${name}::${part} too`);
        return `| \`${parameter}\` | \`${cell(type)}\` | ${cell(about)} |`;
      });
      const result = take(`${part}.returns`);
      if (result && !returns) throw new Error(`${path} explains what ${name}::${part} returns, which is nothing`);
      return [
        rows.length ? `\n\n**Parameters**\n\n| Name | Type | What it is |\n|---|---|---|\n${rows.join('\n')}` : '',
        result ? `\n\n**Returns** \`${returns}\`\n\n${result}` : '',
      ].join('');
    };
    const text = explain({ ...item, name });
    // The methods of a trait get headings of their own by the same rule.
    const trait = methodsOf(item.code);
    if (trait?.methods.every(({ name: method, docs }) => docs || own.has(method))) {
      item.code = trait.code;
      members.push(...trait.methods.map((method) => ({ ...method, shown: method.name, line: item.line })));
    }
    // A table, once every part is explained. Until then, the comments stay in the code.
    const inner = partsOf(item.code);
    const rows = inner?.parts.map(({ name: part, type, docs }) => ({
      docs: cell([docs, take(`${name}.${part}`)].filter(Boolean).join(' ')),
      start: `| \`${part}\` |${type ? ` \`${cell(type)}\` |` : ''}`,
    }));
    const whole = rows?.every(({ docs }) => docs);
    if (inner && whole) item.code = inner.code;
    const table = whole
      ? `\n\n**${inner?.title}**\n\n${inner?.title === 'Fields' ? '| Name | Type | What it is |\n|---|---|---|' : '| Name | What it is |\n|---|---|'}\n${rows?.map(({ start, docs }) => `${start} ${docs} |`).join('\n')}`
      : '';
    const parts = [
      `## \`${shown}\`\n\n${code(alias ? item.code.replace(name, alias.replace(/.*::/, '')) : item.code)}${text}${table}${signature(item)}\n\n[In the code](${relative(dirname(join(root, path)), join(root, file))}#L${item.line})`,
      ...members.map((member) => `### \`${shown}::${member.name}\`\n\n${code(member.code)}${explain(member)}${signature(member)}`),
    ];
    if (own.size) throw new Error(`${path} explains ${[...own.keys()]}, which ${name} does not have`);
    if (!inside) {
      known.push({ name: shown, page: path, heading: `\`${shown}\``, summary: firstSentence(text) });
      for (const member of members)
        known.push({ name: `${shown}::${member.name}`, page: path, heading: `\`${shown}::${member.name}\``, summary: '' });
    }
    return parts.join('\n\n');
  });
  const malformed = /^::api(?!-index).*$/m.exec(expanded);
  if (malformed) throw new Error(`Malformed line "${malformed[0]}" in ${path}`);
  return expanded;
}

/** Replace `::api-index <folders>` by a table of all names on the pages in them. */
export const expandIndex = (body: string, path: string, known: Known[], idOf: (page: string, heading: string) => string) =>
  body.replace(/^::api-index (.+)$/gm, (_, folders: string) => {
    const rows = known
      .filter(({ page, summary }) => summary && folders.split(' ').some((folder) => page.includes(`/docs/${folder}`)))
      .sort((a, b) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' }))
      .map(({ name, page, heading, summary }) =>
        `| [\`${name}\`](${relative(dirname(path), page)}#${idOf(page, heading)}) | ${summary.replaceAll('|', '\\|')} |`);
    if (!rows.length) throw new Error(`No names in ${folders}, for the list in ${path}`);
    return `| Name | What it is |\n|---|---|\n${rows.join('\n')}`;
  });

/** Everything that the `auris` package and the kernel hand out has to be on a reference page. */
export function checkCoverage(known: Known[], texts: string) {
  const wiring = ['one_wire', 'pulse', 'pwm', 'spi', 'uart'].map((name) => `crates/auris/src/wiring/${name}.rs`);
  // The kinds of devices are explained with their module, such as `light::v1::Light`.
  const classes = {
    'lib.rs': 'device',
    'light/v1.rs': 'light::v1',
    'light_sensor/v1.rs': 'light_sensor::v1',
    'temperature/v1.rs': 'temperature::v1',
    'humidity/v1.rs': 'humidity::v1',
    'climate/v1.rs': 'climate::v1',
    'distance/v1.rs': 'distance::v1',
    'simulated.rs': 'simulated',
    'check.rs': 'check',
  };
  for (const [file, module] of Object.entries(classes))
    for (const line of linesOf(`crates/device/src/${file}`)) {
      const name = /^pub/.test(line) && publicItem.exec(line)?.[2];
      if (name && !known.some((entry) => entry.name === `${module}::${name}`))
        throw new Error(`No reference page explains ${module}::${name} of crates/device/src/${file}`);
    }
  const parts = ['sleep/mod', 'sleep/device', 'clock/mod', 'clock/device'].map((name) => `crates/auris/src/${name}.rs`);
  for (const file of ['crates/auris/src/lib.rs', 'crates/auris/src/shell.rs', 'crates/auris/src/wiring.rs', ...wiring, ...parts, 'crates/kernel/src/lib.rs']) {
    // Names that others have too stand there with their module.
    const module = /src\/(shell|clock)\b/.exec(file)?.[1];
    const code = linesOf(file).join('\n').replace(/#\[doc\(hidden\)\]\npub use[^;]+;/g, '');
    const names = [
      ...Array.from(code.matchAll(/^pub use \w+::(?:\w+::)*\{([^}]+)\};/gm), ([, list]) => list.split(',')).flat(),
      ...Array.from(code.matchAll(/^pub use [\w:]+::(\w+(?: as \w+)?);/gm), ([, name]) => name),
      ...Array.from(code.matchAll(/^pub (?:struct|enum|type|const) (?!fn )(\w+)/gm), ([, name]) => name),
      ...Array.from(code.matchAll(/^macro_rules! (\w+)/gm), ([, name]) => name),
    ].map((name) => name.trim().replace(/.* as /, '')).filter((name) => name && !name.startsWith('__'));
    for (const name of new Set(names))
      if (!known.some((entry) => [name, `${module}::${name}`].includes(entry.name.replace(/^#\[auris::|[!\]]$/g, ''))) && !texts.includes(`## \`${name}\``))
        throw new Error(`No reference page explains ${name} of ${file}`);
    // Whole packages and modules, such as `auris::embassy_time`.
    if (file !== 'crates/auris/src/lib.rs') continue;
    const wholes = Array.from(code.matchAll(/^pub (?:use|mod) (?:\{([^}]+)\}|(\w+));/gm), ([, list, one]) => (list ?? one).split(',')).flat();
    for (const name of wholes.map((name) => name.trim()).filter(Boolean))
      if (!texts.includes(`\`auris::${name}\``)) throw new Error(`No reference page explains auris::${name}`);
  }
}

/** Turn each name in code into a link to its explanation, on every page but its own. */
export function linkNames(html: string, addresses: ReadonlyMap<string, string>, own: string) {
  const link = (name: string, text = name) => {
    const url = addresses.get(name);
    return url && !url.startsWith(`${own}#`) ? `<a class="au-api" href="${url}">${text}</a>` : text;
  };
  return html.replace(
    /<h[1-6][\s\S]*?<\/h[1-6]>|<a [\s\S]*?<\/a>|<pre[\s\S]*?<\/pre>|<code>([^<]+)<\/code>/g,
    (whole, inline: string | undefined) => {
      if (inline) {
        const name = inline.replace(/^(#\[auris::\w+)\(.*\)\]$/, '$1]').replace(/\(.*\)$/, '').replace(/^cx\./, 'ThreadCx::');
        const short = name.replace(/^auris(?:_kernel)?::(?:wiring::)?/, '');
        // A plain word such as `start` has other meanings too, and so has a variant such as `Priority(n)`.
        return `<code>${name === short && (/^[a-z]+$/.test(name) || /^[A-Z]\w*\(/.test(inline)) ? inline : link(short, inline)}</code>`;
      }
      if (!whole.includes('data-language="rust"')) return whole;
      whole = whole.replace(/(?<=#\[)auris::\w+/g, (path) => link(`#[${path}]`, path));
      // The time of Embassy has the same names, and a build script prints for Cargo.
      if (/embassy_|cargo:/.test(whole)) return whole;
      return whole
        .replace(
          /(shell(?:<[^>]*>)*::(?:<[^>]*>)*)?\b(app|apps|board|commands|println)(?=!|<\/span><span[^>]*>!)/g,
          (_, module: string | undefined, name: string) => (module ?? '') + link(`${module ? 'shell::' : ''}${name}!`, name),
        )
        .replace(/>([^<>"]+)<(?!\/a>)/g, (_, text: string) =>
          `>${text.replace(/\b[A-Z]\w+\b/g, (name) => link(name))}<`,
        );
    },
  );
}
