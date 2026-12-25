<div align="center">

# Kition Layout

**Kition Layout: a page layout editor for flyers, posters and books, for people and AI agents**

Threaded text frames · Paragraph styles · Swatches and gradients · Pages and guides · Tables · Tools for agents

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/layout) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

A brochure or a menu usually lives in one desktop program and one file that only it can read. You
send a PDF round for review and type every correction back in by hand. An AI assistant can tell
you what to change, but it cannot open the file and change it.

Layout puts the page layout editor in a browser tab. Pages hold frames, text flows from frame to
frame, and styles and swatches carry the typography and the colour. The same engine runs headless
for an AI agent: it reads your pages, edits the text with the editor's own commands and runs the
same preflight check. An agent's write names the revision it read, so a change that rests on
something you have since edited is refused instead of written over yours.

<img src="assets/readme/hero.png" alt="The Layout editor on a tri-fold brochure for a community garden: the inside flap, the opening hours and a map, and a green cover with a flower." width="100%" />

## What it does

### Why Layout

- **Text goes where you send it.** Thread a story through as many text frames as it needs, and
  give a frame several columns. Shift-click a frame's out port and Layout adds pages until the
  story fits.
- **Styles carry the typography.** Set type once as a paragraph or character style, with tabs,
  leaders and numbered lists. Edit the style and every paragraph that uses it follows.
- **Colour has names.** Fill and stroke from swatches, with opacity, gradients and drop
  shadows. Make a swatch from a hex value and apply it in one click.
- **Pages, guides and layers stay in order.** Insert pages, drag guides from the rulers, lay a
  guide grid over a page and give it a background. Group, stack and hide objects on layers.
- **Your agent works on the same layout.** An AI agent reads the pages, writes and formats text,
  runs the preflight and fixes what it reports. It can work in a draft that you review before
  anything changes.
- **It runs in your web page.** The editor embeds in any page and reads and writes through your
  storage. The engine is Rust, compiled to WebAssembly, and runs in a Web Worker.

### See it

<table>
<tr>
<td width="50%"><img src="assets/readme/see-1.png" alt="The caret in the brochure's opening hours, with the Paragraph Styles panel open and the Leader Row style highlighted." /><br /><b>Paragraph styles</b>: the caret sits in the opening hours, set in the Leader Row style with a right tab and dot leaders.</td>
<td width="50%"><img src="assets/readme/see-2.png" alt="The flower on the brochure's cover selected with its handles, beside the Swatches panel listing Meadow, Poppy, Butter, Cream and Soil." /><br /><b>Swatches</b>: the brochure's own colours, by name, ready to fill or stroke the selection.</td>
</tr>
<tr>
<td width="50%"><img src="assets/readme/see-3.png" alt="One of three flower groups selected on the page, and the Layers panel with that group open to show its two ellipses and a polygon." /><br /><b>Layers and groups</b>: every object on the page in order, groups opened to their parts.</td>
<td width="50%"><img src="assets/readme/see-4.png" alt="The inside of the brochure, chosen in the Pages panel: a story, a membership price list and a season calendar in three columns." /><br /><b>Pages</b>: move between pages from their thumbnails, and insert more where you need them.</td>
</tr>
</table>

### Made with Layout

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/layout/tideline-magazine-feature"><img src="assets/readme/made-1.png" alt="A magazine spread for the feature The Slow Harvest, its story running in columns around a pull quote." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/layout/riverside-night-market-poster"><img src="assets/readme/made-2.png" alt="A poster for the Riverside Night Market, with a string of lights over a purple evening sky." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/layout/lantern-keeper-novel"><img src="assets/readme/made-3.png" alt="The opening spread of a novel: a lighthouse at dusk and the first page of the chapter The Long Night." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/layout/swiss-grid-lecture-poster"><img src="assets/readme/made-4.png" alt="A lecture poster on a strict grid, Modular Week, with a large red circle and a two-column programme." /></a></td>
</tr>
</table>

Every sample is built with Layout's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/layout).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.klayout`; `.idml` for viewing | `.klayout` | `.pdf`, `.png`, `.jpg`, `.html`, `.idml`, `.epub` |

## Quick start

### Use it in Kition

Open or create a `.klayout` file in Kition and it opens in this editor. Kition's agent works on the
same file, with the same commands. [Download Kition](https://github.com/KitionAI/kition/releases/latest).

### Embed it in your app

Layout's editor is a static package you host yourself, mounted into your page with
[`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). Download the kit's editor package
from npm, `@kition/layout` (`npm pack @kition/layout`), and serve the `layout-ui/` folder inside it
as static files on its own origin, with the headers in the
[embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
Then:

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('layout')!, {
  kit: { id: 'kit.layout', url: 'https://kits.example.com/layout-ui/' }, // the package you host
  file: { id: 'brochure-2026', name: 'Brochure.klayout' },
  storage: {
    read: async (id) => api.read(id),                                     // { bytes, version }
    write: async (id, bytes, { expectedVersion }) => api.write(id, bytes, expectedVersion), // refuse a stale version
    create: async (name, bytes) => api.create(name, bytes),              // exports (PDF, PNG, ...) become new files
  },
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. The
[embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md) adds people and
permissions, co-editing, and an agent working in the open editor.

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`layout_inspect`, `layout_run`, `layout_check`, ...) on a folder of layouts, for any MCP client.
Nothing is compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your
agent in the folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens a `.klayout` file, through the `kit_inspect`
tool the server offers until Layout is installed, `kition` downloads Layout's headless executable
into `~/.kition/kits` and the layout tools appear. `kition kit install layout` downloads it ahead of
time, and `kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor, Codex and the
other commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a
build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#run-the-headless-kit-for-an-agent).

A real session on a copy of the brochure above, trimmed:

```text
> layout_inspect {"path":"brochure.klayout"}
Opened `brochure.klayout`: 2 pages, 792 × 612 pt
{…,"details":{"document":{"facingPages":false,"height":612.0,"pages":2,"width":792.0},…,
  "stories":[…,{…,"frames":["shape:34"],"id":"story:35","length":196,"overset":false,"paragraphs":[…,{"range":{"end":59,"start":39},…},…],…,
    "text":"Visit\nOpen hours\nSaturday\t9:00 – 13:00\nSunday\t10:00 – 16:00\nWednesday evening\t17:00 – 20:00\nFind us\n…"},…],
  "styles":[…,{"id":"style:41eb0c2e-…","kind":"paragraph","name":"Panel Head"},…],…},…,"revision":"zvj0",…}

> layout_run {"path":"brochure.klayout","basis":"zvj0","steps":[
    {"command":"story.replaceRange","params":{"id":"story:35","range":{"start":46,"end":59},"text":"10:00 – 17:00"}}]}
Ran 1 commands on `brochure.klayout` (saved): 2 pages, 792 × 612 pt Changes: objects 1 changed.
{"changes":{"changed":[{"edits":[{"after":{"excerpt":"…:00\nSunday\t10:00 – 17:00\nWednesday evening\t17:00 – 20:00\nFind us\nAlder Street,…",…},
  "before":{"excerpt":"…:00\nSunday\t10:00 – 16:00\nWednesday evening\t17:00 – 20:00\nFind us\nAlder Street,…",…},…}],…,"id":"story:35","type":"Story"}],…},
  "completed":[{"command":"story.replaceRange","result":{}}],"diagnostics":{"new":[],"resolved":[]},…,"revision":"zvj1","saved":true}

> layout_check {"path":"brochure.klayout"}
Checked `brochure.klayout`: 1 error, no warnings, no notes.
{"diagnostics":[{"code":"layout.missing-font","fix":{"command":"font.replace","params":{"fontFamily":"Lora","toFontFamily":"Source Serif 4"}},
  "message":"Missing font: Lora.","severity":"error","target":{}}]}
```

The agent read the brochure, changed Sunday's closing time in the one story it named, and saved.
The check is the kit's live preflight: here it reports that the program it ran with had no Lora,
the face of the brochure's headings, and names the command that would replace it. The agent
can run that fix, or leave the choice to you. The agent's guide is [agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122601 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Text threaded through frames, with columns | Export to PDF, EPUB, HTML, images and IDML | Opening `.indd` files |
| Paragraph and character styles, numbered lists | Opening IDML files | Printing, packaging and relinking to a folder in the embedded editor |
| Fills, strokes, swatches, gradients and drop shadows | Chinese and Japanese typography, composite fonts, hyphenation | Crash recovery and colour profiles in the embedded editor |
| Layers, groups, stacking order and transforms | Parent pages, sections and alternate layouts | Interface languages other than English and Simplified Chinese |
| Pages, ruler guides, guide grids and page backgrounds; tables | Footnotes, tables of contents, indexes and cross-references | Plug-ins |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-sdk from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol between a kit and its host | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Vector](https://github.com/KitionAI/kition-vector) · **Layout** · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

Portions of this kit are derived from a project dual-licensed under MIT or Apache-2.0, used here
under the MIT License and credited in [NOTICE](NOTICE).
