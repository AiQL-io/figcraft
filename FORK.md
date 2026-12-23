# AiQL's fork of FigCraft

This is [FigCraft](https://github.com/storytold/figcraft) 0.21.0 with changes made by AiQL for the boards of its
Platform. It is not the original: report problems with it here, not there. The licences are FigCraft's own (MIT or
Apache-2.0, see `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`), for the changes too.

What is different:

- **Themes** (`board.theme`): a board takes a set of colours, fonts and corners as a whole, and goes back.
- **Charts and figures** (`board.chart`): column, bar, line, area, pie, donut and scatter charts, big numbers, progress
  bars and rings, timelines, steps and comparisons, each drawn from a small table that is edited as a spreadsheet.
- **Diagrams** (`board.diagram`): flowcharts, sequences, plans and more, drawn from text in Mermaid's syntax.
- **Maps** (`board.map`): places as pins or bubbles, countries by value, and streets handed in by the page.
- **What the page offers** (`&offers=`, `figcraft:pick`): the page's own charts and street maps in the toolbar's picker.
- **Icon shapes** (`board.shape`): a light bulb, a clock, a target and nine others.
- **Files managed by the page** (`?files=host`, `packaging/web/README.md`): inside a page that keeps the files, the
  editor offers no file, sharing or help-page commands of its own.
- **Links on elements** (`board.elementLink`): any element takes a link to an address, or to another element or page of the
  board, shown as a small dot beside it that pulses.
- Fixes: sections keep a board's own look when the app is dark, and the web version offers Share only where it has a server to
  publish to.

Files hold the new things in fields and variables of their own. The changes are in the pull requests of this repository.
`.github/workflows/platform-release.yml` builds what Platform runs.
