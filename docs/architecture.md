# Kition Layout architecture

How Kition Layout is built today: this file describes what the code on `main` does.

## Workspace

A Cargo workspace: the engine crates in `crates/`, the WebAssembly binding in `bindings/wasm`,
the headless kit app in `bindings/headless`, and `xtask`. The editor in `web/` is a separate
pnpm project. Pure Rust, no C dependencies by default, `unsafe_code = "forbid"` workspace-wide.

| Layer | Crate | What it does |
|---|---|---|
| L0 | `geom` | kurbo re-export, units and measurement parsing (`1p6`, `12mm`, `3in+2p`), corner shapes, polygons, transforms, hit testing |
| L0 | `color` | CMYK/RGB/Gray (Lab in CMS), swatches, tints, gradients, blend modes, ASE, ICC colour management (`cms/`), colour harmony |
| L1 | `doc` | the document model: spreads, pages, parents, layers, items, stories (text + run lists), tables, notes, styles of five kinds, swatches, sections, variables, CJK and Arabic attributes |
| L1 | `fonts` | font database (the kit's OFL fonts, read when a text needs them, document fonts, fonts the host lends, system fonts in tests), metrics, outlines (skrifa), shaping (harfrust), variable instances, font classification for menus |
| L2 | `compose` | the text engine: style resolution, shaping, Knuth–Plass and single-line breaking, Liang hyphenation, justification, tabs, keeps, columns, span/split, baseline grid, vertical justification, wrap, threading, overset, anchored objects, footnotes, tables, bidi, CJK (ruby, warichu, kinsoku), caret and hit testing |
| L2 | `images` | decoding placed graphics (PNG, JPEG, GIF, WebP, TIFF incl. CMYK, BMP, PSD composite, EPS preview) |
| L3 | `render` | document to pixels with vello_cpu (SIMD, multithreaded): items, composed text, images with mips, gradients, effects, damage regions, placed PDF via hayro |
| L3 | `pdf` | PDF export with krilla: real text with subset fonts, CMYK and spot, bleed and marks, tagged PDF, links, forms, transitions, PDF/X-4 and PDF/A-2b |
| L3 | `idml` | IDML import and export (designmap, spreads, parents, stories, styles, graphics, preferences; CJK and Arabic attributes) |
| L3 | `epub` | EPUB 3 reflowable and fixed-layout export |
| L3 | `textimport` | Word (.docx), RTF, Excel (.xlsx), Tagged Text import; text export |
| L3 | `format` | the `.klayout` file, kition-sdk's Kition document file (`kition-container`, KitModel M25 to M27) for the layout's format (a ZIP holding the document's content, not its history: `content.json`, the KDM state's content (kition-sdk data model 7.4), placed files as asset references (`kition-asset:<sha256>`, M30), with a copy of their bytes as `assets/<sha256>` only in a package the headless kit wrote; `meta.json` with format, formatVersion, kit, kdm, schemaVersion and docId only; a `blobs/` entry refused) and the engine's own document snapshot (`document.json`) for the clipboard, libraries and recovery |
| L4 | `tools` | tool state machines: pointer events and modifiers to commands and overlays; snapping and smart guides |
| L4 | `kdm` | `kition-layout-kdm`: the `kit.layout` KDM schema, the bridge between the engine's `Document` and a KDM state, the KDM state session (undo, change exchange, repair) and the `.klayout` file as the document's content: opened alone or taken into the host's stored KDM state, which keeps the history |
| L5 | `engine` | `Session`: documents and their KDM states (undo is the KDM state's, `kdm_state.rs`), selection, the command registry (`cmd/`), compose cache, preflight, find/change, scripts, recovery, links |
| L6 | `kition-layout-kit` | Kition's in-page Layout engine: the engine and its tools behind the Kition SDK's `KitDocument` contract, compiled to WebAssembly for the in-page editor and linked into `bindings/headless` for the headless agent executable |

`cargo xtask layers` enforces the layering: a crate depends only on lower layers (with the
intra-layer orders geom → color and doc → fonts); L0–L6 compile for `wasm32-unknown-unknown`
(`cargo xtask wasm`), and must keep doing so.

## Editor

The kit draws its own editor: `web/` is a React app on `@kition/sdk/editor` (kition-sdk's shared
kit UI library) with the menu bar, the tool rail with flyouts, the spread canvas, and the Pages,
Layers, Swatches and Styles panels. A host (Kition, or `web/dev.html` for development) shows it in
an iframe and talks to it over the Kit UI protocol (`kition-kit-ui/1`, kition-sdk's
`docs/platform/reference/ui-protocol.md`). It is styled only with the host's theme tokens and the
kit editor's components; menu labels and command titles are English, translated by `PHRASES` in
`web/src/strings.ts` (the editor's own `en-US` and `zh-CN` strings). Files go only through the
host.

`bindings/wasm` compiles the engine to WebAssembly, and the editor runs it in a Web Worker. Tools
run in the engine (`KitTools`); what is drawn over the pages (guides, frame edges, the selection,
the caret) is returned as engine overlays (`bindings/wasm/src/chrome.rs`). Editor chrome is never
drawn into the rendered pixels.

The contract and the Kition platform rules are kition-sdk's (`docs/platform/kits/engine.md`,
`docs/platform/reference/ui-protocol.md`), and the agent protocol is KHP's
([kitharness](https://github.com/kitharness/kitharness)); they change there, not here.
`kition-layout-kit` keeps passing `kition_kit::testing::check_contract`, and `kit.json` passes
kition-sdk's `tools/check-manifest.mjs`.

## Data model

Coordinates are points (1/72 in), y down; each spread has its own coordinate system with its
origin at the top left of its first page. A `Document` holds settings, spreads and parent
spreads (items under `Arc`, so edits are copy-on-write and undo is cheap), layers, stories,
styles (paragraph, character, object, table, cell; based-on chains and groups), swatches,
sections and text variables. A story is one `String` plus paragraph and character run lists of
`{len, style, overrides}`; effective attributes are default ← based-on chain ← style ← overrides.
Special characters (page number, footnote reference, anchored object, table) are placeholder
code points in the text. Threading is the story's ordered frame list.

### Ordered co-editing

The editor negotiates `live-editing` when it opens a KDM state under a host offering ordered editing. The host starts each writer at the checkpoint sequence. It receives a nonempty export against the agreed head, acknowledges the exact bytes to the author and sends the accepted batch to each peer in sequence; a batch carries no placed file's bytes (its blob bundle is empty). A late joiner starts from the saved file and KDM state snapshot at the same sequence. An empty export has zero bytes. Layout runs its model repair inside a rebased local transaction, including the engine numbers of independently created objects.

The manifest declares the `page` and `object` lease classes. The scope is a JSON string. In the table, **object(C, I)** means `{"type":"object","page":"C","id":"I"}`, **container(C)** means `{"type":"page","page":"C"}`, and **order(C)** means `{"type":"page","page":"order:C"}`. IDs come from the KDM state. Page indexes, style names and local engine numbers resolve to those IDs before the request.

What an edit takes is planned by running it on a copy of the session (`Session::planning_copy`) and comparing what the KDM state would record with the scene before it (`collaborationScopes`, `bindings/wasm/src/live.rs`); commands, scripts and dialog previews are planned this way. Presses of the canvas tools and the arrow and Delete keys take what the press hits or what is selected (`web/src/leases.ts`).

| Operation | Lease and lifetime |
| --- | --- |
| Move, resize, edit the appearance of, or delete a frame or group | Object scope for each affected ID, with membership in its spread, page, layer and ancestor groups. A group also takes its container scope. The editor acquires before the command, drag or property edit and releases on completion or cancellation. Deletion, restacking and moving to another group, spread or layer also take the orders it leaves and joins. |
| Type in a frame, format text | No lease. All linked frames share the same `Story.text`. Rich text in a table cell or footnote has its own text subject. Frame geometry is separately leasable. |
| Add a frame, shape, line or path | Order of the spread or group it joins, for every frame, shape, line and pencil tool and every command that makes items. A change to an existing frame also takes its object scope. Threading takes the story's frames (`object(layout, <story>#frames)`). |
| Insert, delete or reorder document pages or spreads | Order of `layout` through completion. Moving or deleting an existing page or spread also takes its ID and container scope. |
| Edit parent spreads and layers | Existing targets take their object and container scopes. Structural changes take the root page order or `order(layout.layers)`, respectively. A locked container conflicts with its descendants. |
| Edit a style, swatch or existing ruler guide | Object scope of the definition or guide through the edit. New definitions and guides have no existing target to reserve. |
| Table structure and options, cell span, style and props | The table (in its story, and `order(<table>)` for new rows and columns); a cell in its table. |
| Story options, inline data, conditions, text variables, cross-reference formats, hyperlinks, sections, assets | `object(layout, <id>)`; a field of a text holder as `<id>#<field>`. |
| Document setup and the document's other settings | `object(layout, layout#<field>)`. |

A dialog, a style's rename field and a guide drag also hold their subject while open. Before an edit taken earlier writes (a drag's release, a dialog's OK, a preview kept, a lease another edit of the page still holds), the editor reconfirms every lease it holds; a lease that expired and is now someone else's, or a host that cannot be reached, drops the edit and tells the person. When the plan cannot be made, the edit is refused, never run unleased.

The editor collects all grants before it runs a multi-object command and releases partial grants on refusal. The holder's name and colour come from the host. A surviving text edit keeps its selection and composition across unrelated remote changes. Removal of the edited frame ends the edit, clears marked text and raises a notice. Undo and redo submit personal edits on the same ordered stream.

Presence publishes durable object IDs and Unicode scalar positions. The SDK overlays draw selections, caret labels, leases and read-only history authors using the editor's frame geometry, composed line fragments and viewport. Print, thumbnails and exports use the engine. For history, request `kdm_state/touchedObjects` against the checkpoint immediately before the first batch and pass the resulting IDs to `history/showAuthors` on the read-only version.

## Commands, the only way to change a document

Every user-visible action is a `CommandSpec` (`id`, `label`, menu path, shortcut, parameter
doc, `enabled`, `run`, journaled, undoable) in `crates/engine/engine/src/cmd/*`. The kit's editor and the
headless kit app both call `Session::execute(id, params)`.
Tool gestures emit Begin/Preview/Commit commands so a drag is one undo step. Every journaled
command is replayable as a script. Escaped panics during a command or an import/export become an
error (`engine/src/guard.rs`), never a lost document. Outside a hosted session,
`file.recovery.save` writes unsaved documents to a recovery folder and `file.recovery.open`
reopens them; a hosted session (the editor, the headless kit serving Kition) refuses both.

## Composition and rendering

The compose cache is keyed by story revision, frame geometry, style revision and font database
revision; stories compose one after another. Composition produces per-frame
lines with positioned glyph runs, decorations, anchors and overset. Rendering is `render`'s
vello_cpu rasterizer (SIMD, multithreaded) into a pixel buffer. `render`'s `damage` module
reports which regions of the spreads changed between two versions of a document, so a view can
repaint just those; `bindings/wasm` uses it to repaint only the changed area. The in-page editor draws that buffer to a `<canvas>`; the headless kit app renders the
same way, with no window or GPU presentation step.

## Comments

Comment threads are the shared `CommentThread` and `Comment` objects (KitModel M23) in the
KDM state, beside the content: the engine's `Document` does not hold them, and nothing in the content
points at a thread. `comment.list`, `comment.add`, `comment.reply`, `comment.edit`,
`comment.resolve`, `comment.move` and `comment.delete` (`crates/kdm/kdm-model/src/comments.rs`,
`crates/engine/engine/src/cmd/comments.rs`) write them as one transaction each: one undo step of
whoever wrote it, written as the caller (only its author changes a comment's text). Deleting and
moving follow the one permission rule by the person's role (KitCommon CM-C12; the editor sets it,
`setCommentRole`): one who may edit deletes and moves any comment or thread, one who may only
comment only their own comments and a thread whose every comment is theirs, one who may only view
changes nothing (`read-only`). `comment.add`, `comment.reply` and `comment.edit` keep the people the
text mentions (`mentions`, `kdm.CommentMentions`, CM-C13), checked against the body; `comment.list`
gives them back. An anchor is
on items (`ids`, the page they were shown on, a `point` in points from the first item's top-left
corner, so the pin follows the item), on text (`ids` naming one story, table cell or footnote,
`field: "text"`, `range` in characters of that text, `quote`, the `page` its first character was
on), or on a point of a page (`page`, `point`). It names them by object id, or by the ids the tools
answer (`shape:7`, `story:8`, `page:3`), which the thread keeps as object ids
(`bindings/wasm/src/addresses.rs`). A thread on text follows its text: every write of
the content (`LayoutSession::record`, a reread) maps the range through what changed in that text in
the same transaction, so one undo takes both back; typing before it moves it, typing inside widens
it, deleting in it narrows it, and once all of it is gone the range is empty and the thread is
listed `orphaned`, kept with its quote. A thread on items whose items are all gone is listed `orphaned`
too, even while their page stays, and has no pin (undo of the deletion brings the pin back), as
is a thread on a point of a page whose page is gone. A thread is leased as `object(layout, <thread>)` with the comment permission; a new thread
takes no lease.

The editor gives the frame's comments button and panel (`commentOptions`, `web/src/App.tsx`) and
draws the marks (`web/src/CommentPins.tsx`): a tint over a thread's text wherever the story is set
now, in every frame of a thread of frames (`commentMarks`, `commentRects`), with a flag at its
start; a pin for items and page points. A press on a mark shows the thread beside it; selecting a
thread in the panel shows its place and draws its mark stronger. New Comment goes on the selected
text (`commentSelection`; with a caret, the word at it), else the selected items, else asks for a
press on a page (Escape cancels); its place stays marked while the comment is written. Its entries are the panel's New, the
right-click menus on text, objects and the page, and Cmd/Ctrl+Alt+M, the same key in every kit (Drop Shadow is Cmd/Ctrl+Alt+Shift+M).
A person who may only comment selects text by dragging over it (`textAt`, `text.select`) and has
every entry; a person who may only view sees the marks and the threads. The layout's editorial notes
(`note.*`, notes inside the text) are not comments and never reach the comments panel.

## View state

The person's view (Kit UI protocol 7n, `view-state`) is `{v: 1, page, camera}`: the page in the
middle of the view by its object id and the canvas's camera (`x`, `y`, `zoom`), kept by the host
per person and device and never in the file (`web/src/viewState.ts`). It is read once as the layout
opens (a page that is gone leaves the view as it opens) and written a second after the view rests
and when the page goes away. The view options (rulers, guides, margins, bleed, grids, hidden
characters, snapping, units) are personal preferences kept in the browser (`web/src/viewOptions.ts`).

## File I/O

Native document zip (JSON + assets); IDML opened read-only as an import (File › Save as Kition
Layout writes a `.klayout` beside it and the host opens it in the tab) and written only as an
export, with no promise of a round trip; PDF, EPUB, HTML, PNG/JPEG, text, XML export;
placed graphics through `images` (PDF/AI pages through hayro); Word/RTF/Excel/Tagged Text through
`textimport`. INDD is not readable. Details: [file-format-parity.md](parity/file-format-parity.md).

A `.klayout` file holds the document's content, not its history (kition-sdk's data model, 7.3 and
7.4): `content.json` is the KDM state's content (`KdmState::content_snapshot`: the state, with no
version, actor or origin). `LayoutSession::snapshot()` (the state with its version) is never
written into a file: it is for the host's history store and new KDM states. Anything that needs
earlier versions (premises, a fork at a version) reads them from the live KDM state's change log,
never from a file.

Fonts are not in the file: a layout names its font families, and text in a family this computer
lacks is drawn in a fallback font (its lines and pages may differ). The editor names the missing
families when the layout opens (`font.list`); carrying fonts with a layout is not part of this
version.

The engine has one font compiled in, Source Sans 3 Regular, which everything falls back to: in a page
and in the `kition-layout` executable alike. The others are files the kit brings (`kit.json`
`resources`), which `resources.lock.json` lists with their SHA-256, license and package. No package of
the kit holds one; the host lends each when a text needs it (kition-sdk's engine contract, E9c). Of each
the engine knows the names, the styles and the characters (`crates/support/fonts/src/to_come.rs`):
it picks the face of a text as if every file were here, and asks for the file of a face text is
shaped, measured or drawn with (`packageResources()`). So a layout reads only the fonts it is set in and
looks the same whichever came first, and a list of families reads none. The fonts of a layout's text
(`crates/engine/compose/src/fonts_needed.rs`) and of its SVG pictures are found before the text is
laid out, so that is done once.

A process with no host to lend them (a test, a tool) has the font compiled in and the installed ones.
The crates' tests turn on the feature `testing` of `kition-layout-fonts`, in `[dev-dependencies]` only:
with it the database reads the kit's files out of this repository and its kition-resources checkout. They
are read, not compiled in, so no build of the executable holds them.

The fonts installed where the host runs are the host's to lend (E9b): the kit names the families the
text and the SVG pictures use (`fontFamilies()`), and those a command sets text in before it runs
(`commandFonts()`). A lent face comes before one of the same name the kit has, and draws only text
that names its family, so a layout never looks different for what was open before it. `font.families`
offers what the host can lend beside the kit's own.

Placed files (images, PDF, PSD, TIFF, EPS) follow the kit asset standard: an `Asset` is an asset
reference (kition-sdk KitModel M30: `asset`, `kition-asset:<sha256>`, with `mime`, `size` and
`name`) with the members that describe the bytes for the layout beside it (`pixels`, `page`,
`link`), for example `{"asset":"kition-asset:<sha256>","mime":"image/png","name":"photo.png",
"size":48213,"pixels":{"width":400,"height":400},"page":0,"link":"Links/photo.png"}`; the engine's own snapshot
writes a reference it holds without the bytes the same way. The host keeps the bytes
(`asset.put`, `asset.get`). No `.klayout` file, change, KDM state or blob bundle the editor writes
holds them, and a file with a `blobs/` entry is refused as damaged. The engine draws, exports and
checks placed files from their bytes: the editor keeps what the engine places in the host's store and hands the engine the bytes of each reference
it lacks (`wantedAssets`, `addAsset`; `web/src/assets.ts`), which is not an edit. A host without the
asset store takes no placed file. A linked file's `link` is a property of the reference and only a
path inside the workspace is written: relative to the layout's folder, with no `..`, drive, scheme,
backslash or leading `/` (an absolute disk path or a URL stays in the session and never reaches the
file). Updating a link reads that file through the host, and the new bytes become a new reference
the editor keeps in the host's store.

No host keeps attachments for the headless kit, so what it writes carries them
(`kition_layout_kdm::file::package_every_file`; kit-assets standard K3, K4): a `.klayout` it saves is
a package, with one `assets/<sha256>` entry beside `content.json` for each placed file the content
names, and its blob bundles hold the same bytes, so an agent's draft keeps its pictures. A copy counts
only while its bytes hash to its name. A file opened from a package saves as one again, in the
editor too, which also keeps the bytes in the host's store. The layout the editor makes of an IDML
package (Save as Kition Layout) is a package too: its pictures were read into the engine alone
(`kition_layout_kdm::save_package`, which names a picture it has no bytes of instead of writing a
layout without it). The headless kit does not read the
host's store: `layout_check` there reports each placed file of a plain `.klayout` as
`layout.missing-link`, and every edit keeps the reference.

The engine's own snapshot (clipboard, snippets, object libraries, recovery, packages) still carries bytes; in a
host's session it is never written to the workspace (writes there are refused, and the editor
hides the library and snippet commands).

## Agent control

Kition's agent drives the engine through `bindings/headless`, the headless kit executable that
serves `kition-layout-kit`'s `KitDocument` over the Kit Protocol (`kition-headless`); the in-page
editor drives the same engine, compiled to WebAssembly, over the Kit UI protocol. Neither opens a
network port.

## Quality gates

`cargo xtask ci`: rustfmt, clippy `-D warnings`, tests, `assets` (every asset attributed in
[attribution.md](attribution.md)), `layers`, `wasm`.

## Never crash

A crash loses someone's layout, so not crashing comes before feature work: no feature ships
through a panic path, and a crash is fixed before anything is built on top of it.

- No panics in shipped code: no `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!` or
  `unimplemented!`. Every library crate root, `kition-layout-kit` included, carries
  `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented,
  clippy::todo, clippy::unreachable)]`, and a new crate starts with it; the headless kit
  (`bindings/headless`) and `xtask` do not. Tests may unwrap (`.clippy.toml`). The one exception
  is a provably infallible literal (a constant regex, `write!` to a `String`):
  `#[allow(clippy::expect_used)]` and `.expect("why it cannot fail")`. No `unsafe`: the workspace
  sets `unsafe_code = "forbid"`.
- Errors are `Result<T, E>` through the crate's error type and `?` (`ok_or(..)?`, `let … else`,
  `if let`, `map_err` for context). An unfinished feature returns an "unsupported" error. No
  `unwrap_or_default()` where a silent default would corrupt a document; that is an error.
- Numbers from input are hostile (files, commands, settings): `get()` instead of `[i]` or
  `[a..b]`, strings sliced at char boundaries, checked or saturating arithmetic for lengths and
  offsets, no division by zero or NaN casts, input-sized allocations capped.
- Recursion is bounded (seen-sets or depth limits for nested or cyclic documents). Locks use
  `lock().unwrap_or_else(PoisonError::into_inner)` or return an error; thread joins are `Result`s.
- The last-resort guard: a panic that escapes a command or a file import or export becomes an
  error (`crates/engine/engine/src/guard.rs`), never a lost document. It is a safety net, not a
  licence.
- Every crash fix lands with a small synthetic regression test that panicked before the fix.
