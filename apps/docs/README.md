# Documentation site

The documentation of Auris Micro OS, made with [Fumadocs](https://fumadocs.dev), React, Vite and
[Bun](https://bun.sh). It follows the documentation of [Joinbud](https://github.com/knoxpo/joinbud),
and parts of `scripts/` and `src/` come from there (MIT or Apache-2.0).

```bash
cd apps/docs
bun install
bun run dev      # shows the site, and renders it again when a page changes
bun run check    # checks links, pages and types, and builds the site to dist/
```

`DOCS_BASE` sets the path of a site that is not at the root of its host, such as `/docs-site/`.

## Write a page

Pages are Markdown files in `content/docs`. [meta.json](content/docs/meta.json) lists them: modules,
one per product, with sections, and the pages of each. A page that is not listed is an error.

Each page starts like this:

```markdown
---
description: One sentence, for the top of the page and for search.
branch: main
code: [crates/kernel/src/time.rs]
---

# Title
```

- `branch` is where the described code is finished. Anything but `main` puts a note at the top of the
  page. Change it when that branch has merged.
- `code` lists the files that the page describes. The build fails if one of them is gone from that
  branch, so a page is looked at again when its code moves. A branch that is not in your clone is
  not checked.

Describe only what is finished, and look at the code first. The [roadmap](../../docs/roadmap.md) says
what was tested.

Links are relative, also to files outside this folder. The build checks each one, with its heading.

## Figures and demos

A fence named `layers` or `steps` makes a figure. `# * Name` highlights a group:

````markdown
```steps What the figure shows
# First step | A short note
- [Part](kernel/time.md): What it is
# * The important step
```
````

`::demo <name> <caption>` shows the React component `src/demos/<name>.tsx`. The parts in
`src/kit.tsx` are for demos. The caption has to make sense alone, because the Markdown version of a
page holds only that.

| Demo | Follows |
|---|---|
| `kernel-ready-queue` | `crates/kernel/src/sched.rs` |
| `boot-slots` | `crates/boot/src/lib.rs` |
| `esp32-memory` | `tools/pack/src/lib.rs`, `ports/esp32/runtime/auris-memory.x` |

Ideas for later: priority inheritance, the build report, a checker for board files, and a decoder for
crash records. Joinbud itself can be used once its packages are published.

## What the build makes

`dist/` is a static site. It also has a Markdown version of every page beside its address, and
`llms.txt`, a list of them for AI agents. Nothing publishes it yet.
