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

## Where things are

| Folder | What it holds |
|---|---|
| `content/docs/` | The pages of the docs, in Markdown |
| `scripts/` | What runs before and after the build: reads the Markdown, and writes the static pages |
| `src/main.tsx` | Loads the data and starts the site |
| `src/router.tsx` | Every address, and the page that it shows |
| `src/pages/` | One file for each page, or a folder when a page has parts of its own |
| `src/components/` | What several pages share. `site/` is the header, the menu and the footer, `processor/` the picture made with three.js |
| `src/data/` | Texts, numbers and lists that the pages show |
| `src/lib/` | Code without a picture: types, search, the emulator, small models |
| `src/demos/` | The demos that `::demo` shows. The name of the file is the name in Markdown |
| `src/styles/` | The styles, by topic. `index.css` puts them in order, and the order matters |

`@/` in an import is `src/`. A test is beside the file it tests. `src/site.test.ts` checks the site as a whole.
A new page needs its file in `src/pages/`, a line in `src/router.tsx`, and its name in `src/data/products.ts`.

## Write a page

Pages are Markdown files in `content/docs`. [meta.json](content/docs/meta.json) lists them: modules,
one per product, with sections, and the pages of each. A page that is not listed is an error.

An entry of a section can also be a folder: `title`, `folder` and `pages`. Boards are sorted that way,
by manufacturer and then by board, so another board gets a folder beside `esp32-devkit-v1`, and another
manufacturer one beside `espressif`. With `closed`, a folder opens by itself only for its own pages. Contributing is a module of its own, and only the footer links to it.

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
  branch, so a page is looked at again when its code moves. It is enough if the file is on the
  branch in your clone or as fetched from `origin`, so an old local branch does no harm. A branch
  that your clone does not have at all is not checked.

Describe only what is finished, and look at the code first. The [roadmap](../../docs/roadmap.md) says
what was tested.

Links are relative, also to files outside this folder. The build checks each one, and in Markdown files
its heading too. It does not check web addresses. A file that is only on a phase branch needs its full
address on GitHub, because links to files always lead to `main`.

## The reference pages

The pages in a `reference` folder get their signatures and most of their text from the comments in the Rust
code, each time the site is built. A line such as `::api crates/kernel/src/time.rs Duration` stands for a type
with all its public methods. The lines below it, such as `- from_millis: So many milliseconds.`, explain what
the code has no comment for. `- next.deadline: When to give up.` explains a parameter and `- next.returns:` the
result, and both become tables. If one parameter is explained, all have to be. A decorator is named as in the code, such as `::api crates/auris/src/lib.rs main`. The top of [api.ts](scripts/api.ts) has the details.

- The build stops if a public name has no explanation, if a page names something that the code no longer has, or
  if no page explains a name that programs can use.
- On every page, a name in code leads to its explanation by itself.
- `::api-index` writes the list of all names.

The examples on these pages are not compiled by the build. Compile them in a project when you change one.

## The driver pages

Each driver has a page in `drivers/catalog`, with the same steps: install, connect, configure, use. A new driver needs one
too. `scripts/driver_pages_test.py` follows each page as a reader would, and builds its program for the ESP32. So a page has
one block for the board file and one whole program.

## The change log

The page `/docs/changelog` is [CHANGELOG.md](../../CHANGELOG.md) of the repository, so write there. The
versions in the footer of the site and in the sidebar of the docs come from it too, each with the first line of its section. As
long as no version is released, both name the one that is prepared, with `Next:`. The site never asks GitHub, so publish it again after a release.
[Releasing](../../docs/releasing.md) has the steps.

## The comparison

`src/data/compare.ts` holds what `/compare` says about other systems, with the sources of each. Read those again
before you change a fact, then change the date in `checked`. `score` says who is ahead in a point, by what a
program can use today: change it with the fact. `/compare?with=zephyr` opens with that system chosen,
and the home page links to each this way.

## The install page

`src/data/install.ts` holds the version, the commands and the files that `/install` shows. The commands are those of
[docs/install.md](../../docs/install.md), and `src/site.test.ts` compares them. While `published` is false, the
page says "Coming soon", and the commands cannot be copied. Once the release is public on GitHub, set it to
true and publish the site again. For another release, change `version`.

## The roadmap page

`/roadmap` takes the items and their states from [docs/roadmap.md](../../docs/roadmap.md) each time the site is built, so
tick an item there and the page follows. `src/data/roadmap.ts` adds a name and a few plain words for each phase.
Auris tells this story itself, so the page says "I", and "I will" for what is only planned. The build stops
if the two do not have the same phases. Read the words again when a phase moves on.

`src/pages/roadmap/growing-mark.tsx` draws Auris, which gets a piece of gear with each phase. A piece is solid once its phase has
started, and a dashed drawing before that.

The opening fills the window and ends in the switch for the order, where the circuit starts. Auris stands there as it is
today, at the last phase that was started, and plays a round of five acts (the keyframes `au-body` and after in
`src/styles/roadmap.css`). While the mouse moves there, the round waits and all three figures watch the mouse
(`src/pages/roadmap/watch-mouse.ts`).

A card is dim until Auris reaches its branch. Then the current runs from the traces to the card, and the card gets bright.

## The about page

`/about` has the vision, the name, the plan, and the ways to take part. The vision and the words of the name are in
`src/components/name.tsx`, and the home page shows them too. `src/data/about.ts` says which phases of the roadmap
build each promise. Their states come from the roadmap, but read the words again when a phase moves on.

Donations go to the page of Knoxpo on [GitHub Sponsors](https://github.com/sponsors/knoxpo). The tiers are only there, so
nothing here has to follow them. `.github/FUNDING.yml` puts the Sponsor button on GitHub.

## Figures and demos

A fence named `layers` or `steps` makes a figure. `# * Name` highlights a group:

````markdown
```steps What the figure shows
# First step | A short note
- [Part](kernel/time.md): What it is
# * The important step
```
````

`states` and `map` draw a graph that the reader can walk through: a state machine, or which part uses
which. `@ column,row` places a box, and each `- ` line is an arrow to another box:

````markdown
```states The states of a thread
# * Ready @ 0,1 | It can run
- Running: It is the first thread of the highest list
# Running @ 1,1 | It has the processor
```
````

`::demo <name> <caption>` shows the React component `src/demos/<name>.tsx`. The parts in
`src/components/kit.tsx` are for demos. The caption has to make sense alone, because the Markdown version of a
page holds only that.

| Demo | Follows |
|---|---|
| `kernel-ready-queue` | `crates/kernel/src/sched.rs` |
| `priority-inheritance` | `crates/kernel/src/sched.rs`, with its rules in `src/lib/inheritance.ts` |
| `boot-slots` | `crates/boot/src/lib.rs` |
| `hello-parts` | The program of `src/lib/emulator.ts`, with the lines that use each name. `src/site.test.ts` checks them |
| `cli-emulator` | `tools/cli/src`. `scripts/cli-data.ts` takes help and completions from the real command, and `src/lib/emulator.test.ts` checks the rest |
| `system-layers` | `docs/roadmap.md` for what works, and the code for the bridges |
| `profiles` | `brand/tokens/auris.tokens.json` |
| `esp32-memory` | `tools/pack/src/lib.rs`, `ports/esp32/runtime/auris-memory.x` |

Ideas for later: the build report, a checker for board files, and a decoder for
crash records. Joinbud itself can be used once its packages are published.

## Product pages

`/micro-os` and its parts, such as `/micro-os/kernel`, present one product each and lead to its documentation. So
does `/packages`. `/marketplace` is one window that says "Coming soon", made with `src/pages/products/soon.tsx`.
`/os` also says "Coming soon", and shows the vision for the desktop as a simulation on the screen of a laptop,
a tablet or a phone. It starts on the one that the visitor has. Nothing on it may
read as if Auris OS could be used already. The simulation is a web app of its own in `os/simulator/`, which this project
builds as a second page and shows in a frame. `bun run dev` serves it too, at `/os/simulator/`. `src/data/simulator.ts` has the
names of its tours, which `os/simulator/src/shell/tour.ts` plays. Opened by itself it can be installed as an app, with
`os.webmanifest` from `scripts/generate.ts` and the icons `os-*` from `scripts/icons.ts`. `vite.config.ts` links them.
The parts of Micro OS were at the root before, such as `/kernel`, and those addresses still lead to them.
They are in `src/pages/products/`, their names and addresses in `src/data/products.ts`, and the parts that they
share in `src/components/product.tsx`. Each ends with what works today and what does not, so update that list
when an item is finished. `src/site.test.ts` checks their links.

Two of them also show plans, always marked as such: `src/data/flows.ts` holds the steps of each kind of
connection, and `src/data/variants.ts` what each variant is meant to hold. `/micro-os/drivers` and `/packages` show the way to
packages as steps, each with its state. The roadmap decides. When it changes, change these too.

`src/data/status.ts` says how far a thing is: Planned, Tested on the board, or Works. Something
works when it is in `main`, passed on the board, and a program or a person can use it. Set `settings`
there to `Works` once the `auris` package offers the settings to programs, and the marks follow. Then
read the sentences that say "tested" or "next" again.

These pages speak of "your board" and "the first board", because Auris is meant for many. They name
the ESP32 only where a reader needs to know what runs today. The documentation is exact about it.
`src/components/boards.tsx` holds what each way to a board needs: add a new port there.

Code on these pages is in `src/data/snippets.ts`. `scripts/highlight.ts` colours it, together with the code
of the documentation, in the colours of the brand.

## Brand and home page

The header shows the lockup with only the name, because all products share it. The full lockup of Auris
Micro OS is in the footer. The menu has Micro OS, OS, Packages and Marketplace. Micro OS opens a window with its parts
(`src/components/site/menu.tsx`), which are the products with `part` in `src/data/products.ts`. Below 1024 px, all of them are in the menu behind the arrow. Outside the docs, the header has no ground until the reader
scrolls. Its height is `--au-header` in `src/styles/site.css`.

Logos, icons, colours and profile names come straight from [brand/](../../brand/README.md), so a change
there changes the site. The guidelines do not allow the glyph to be turned, outlined or given a
gradient. It moves in three places only, which the guide allows: in the header while a pointer is on it
(`src/components/logo.tsx`), in the opening of the home page (`src/components/processor/intro-mark.ts`), and on `/roadmap` (`src/pages/roadmap/growing-mark.tsx`).

The marks of the modules and the icons of the groups in the sidebar are in `src/components/marks.tsx`. A new
group needs an icon there.

The processor on the home page and on `/marketplace` is `src/components/processor/processor.ts`, made with three.js. `src/components/processor/circuit.ts` draws its
board, package and silicon, with a map of every path. Light can only run along those paths. `layouts` there says which contacts
lead out of the board to the lanes of the page. It is
not the logo, and not the real layout of the chip. With reduced motion it stands still, and without
WebGL the page works without it.

The home page opens with the glyph: light draws it, its top right corner breaks off and becomes the core, and it turns into
the rim and the silicon of that processor (`src/components/processor/intro-mark.ts`). The processor builds itself in the middle of the window, seen from above, from the rim of
its package to the paths of the board. Then it tilts and moves to its place, and the lanes, the text and the header arrive. `src/components/processor/intro.ts` has the times, and the rules
`[data-intro]` in `src/styles/home.css` bring the page. It plays once for each load of the site. A click or a key
makes it hurry. After a reload the page is at its top, and it does not scroll until the processor is in its
place. It does not play with reduced motion, for a link to a section, or for a reader who goes back. If the picture is not there after 2.5 seconds, the page comes without it.

`src/pages/home/home.tsx` shows numbers from
[Measured speed and memory](content/docs/kernel/performance.md) and steps from
[How it works](content/docs/how-it-works.md). Change them together.

## What the build makes

`dist/` is a static site. It also has a Markdown version of every page beside its address, and
two files for AI agents: `llms.txt`, a list of the pages, and `llms-full.txt`, all of them in one
file. `scripts/llms.ts` writes both from the pages at every build, so they need no care of their own.

## App and icons

The built site can be installed as an app, and works without a network after the first visit.
`scripts/generate.ts` writes `manifest.webmanifest`, and `scripts/static-routes.ts` writes `sw.js`
from `scripts/worker.ts`. Pages come from the network first, so nobody online reads an old one. The
development server has no service worker.

`icons/` holds the app icons: the glyph of the brand kit on the dark colour of the brand. If the
glyph changes, run `bun scripts/icons.ts` on a Mac and commit the result.

## Publish

```bash
bun run publish-site   # checks, builds, and pushes the site to the branch gh-pages
```

GitHub Pages shows that branch at <https://auris.knoxpo.com/>. The workflow
[Publish site](../../.github/workflows/publish-site.yml) runs the command after each change on
`main`. If a check fails, the site stays as it was. By hand, the command needs all changes to be
committed, and publishes the commit that is checked out.
