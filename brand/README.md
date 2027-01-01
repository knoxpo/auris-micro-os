# Auris Micro OS — brand kit v1.0 (proposal)

The selected rounded-square core glyph and rounded lowercase wordmark form one visual family.
The SVGs are manually reconstructed vectors based on the selected concept, not an exact trace or final approved master. Verify at intended print/display sizes before public release.

## Contents
- logos/: transparent vector lockups (light, dark, monochrome) and PNG previews.
- icons/: glyph-only SVGs, raster previews (width 32/128/512 px), 16 px pixel favicon.
- tokens/: CSS custom properties and JSON design tokens.
- examples/: standalone local HTML brand preview (uses system fallbacks if recommended fonts are not installed).

## Usage
- Master platform name: Auris Micro OS. Typography in the custom mark is lowercase auris.
- Names: Auris Nano, Auris Lite, Auris Micro, Auris Micro Plus, Auris Edge.
- Stable profile IDs: nano, lite, micro, micro-plus, edge.
- Do not replace the shared glyph, rotate it, outline it, or recolor the wordmark for editions.
- One exception, for motion: in the header of the website, the logo may move, tilt and stretch while a pointer or the keyboard is on it. It always comes back to the exact mark, and stays still for readers who ask for less motion.
- A second exception, for the opening of the website: the glyph may draw itself, its top right corner may break off and become the core, and the glyph may then turn into the processor. In between, it stands as the exact mark. It is always flat, and does not play for readers who ask for less motion.
- A third exception, for the page `/roadmap` of the website: the glyph may start as a thin wire, fill layer by layer, and then get gear around it, such as arms, a shield and antennas. From the phase M3 on, the glyph in the middle is the exact mark. Gear of a phase that is only planned is a dashed drawing. There it may also march, hop, tilt, stretch and look around in a loop, and follow the pointer with its core, and stays still for readers who ask for less motion. The mark used anywhere else never has gear.
- Use an edition's accent on its glyph; use the supplied accessible text accent for text/links.
- Use mono-dark on light surfaces and mono-light on dark surfaces.
- Clear space: at least 0.25× glyph width on every side. Full lockup at least 160 CSS px wide; icon at least 24 px; use the dedicated 16 px favicon.
- UI font families: Space Grotesk for display, Inter for body, Noto Sans Mono for technical text. Fonts are not bundled; obtain them from their official sources and review licenses.
- Profile flash tiers are design targets for total flash, not measured firmware sizes or proof of platform support. Micro is the initial planned target; all others are roadmap tiers.
- Naming, palette, tagline, and traced master require final approval. No trademark clearance or hardware performance claims have been made.
