# Layout kit

The Layout kit makes, edits and checks page layouts for print and screen (`.klayout`; IDML files
open as imports). Pages sit in spreads, items (frames, paths, groups) sit on the spreads, text flows
through threaded text frames as stories, and a live preflight reports what would go wrong in print.

<!-- agent-start -->
## Start here

One rule: every object has one id and every value one way to write it. An item is `shape:<n>`, a
story `story:<n>`, a page `page:<n>`, a spread (a master page too) `spread:<n>`, a layer `layer:<n>`,
a table `table:<n>`, a swatch `swatch:…`, a style `style:…`; a command names what it acts on in its
own `ids` or `id`, never by a name, a count or what the person selected. What `layout_inspect` reads is what the
commands take: a box is `frame` `{x, y, width, height, rotation?, flipV?}` in points in the spread's
space (y down), a fill names a swatch `{swatch, tint?}`, a colour is `{cmyk: [c, m, y, k]}` (0 to 1),
`{rgb: "#RRGGBB"}`, `{gray}` or `{spot, fallback}`, text is a story's `range` `{start, end}` in
characters. A text frame's id names its story in text commands.

1. `layout_create {"path"}` makes a layout: one 612 × 792 pt page, `page:4` on `spread:5`, layer
   `layer:1`. `layout_inspect {"path"}` reads any layout: `spreads`, `masterPages`, `layers`,
   `stories`, `styles`, `swatches`.
2. `layout_commands {"path", "query"}` for a command's parameters; then `layout_run` with steps.
   A step's `as` names what it makes; a later step of the run writes `"$name"`. A run that succeeds
   is saved; one that fails changes nothing.
3. `layout_check {"path"}`; `layout_inspect {"path", "preview": true}` to look;
   `layout_export {"path", "to": "x.pdf"}`.

```json
layout_create {"path": "Notice.klayout"}
layout_run {"path": "Notice.klayout", "steps": [
  {"command": "swatch.add", "as": "teal", "params": {"name": "Teal", "color": {"cmyk": [0.8, 0, 0.3, 0.1]}}},
  {"command": "style.paragraph.add", "as": "head", "params": {"name": "Head", "chars": {"fontSize": 28}}},
  {"command": "frame.add", "as": "band", "params": {"spread": "spread:5", "frame": {"x": 0, "y": 0, "width": 612, "height": 140}, "content": "graphic", "fill": {"swatch": "$teal"}}},
  {"command": "frame.add", "as": "title", "params": {"spread": "spread:5", "frame": {"x": 54, "y": 170, "width": 504, "height": 120}, "text": "Harbour cleanup\nSaturday at nine"}},
  {"command": "style.paragraph.apply", "params": {"id": "$title", "range": {"start": 0, "end": 15}, "style": "$head"}},
  {"command": "text.char", "params": {"id": "$title", "range": {"start": 16, "end": 32}, "attrs": {"fill": "$teal"}}}
]}
layout_check {"path": "Notice.klayout"}
→ {"diagnostics": []}
```

To change an item, read it and write what changes: `object.set {"ids", "fill", "stroke", "opacity",
"name", …}`; to move or size it `object.transform {"ids", "dx", "dy"}` or `{"ids": [one id], "frame"}`.
Text: `story.replaceRange {"id", "range", "text"}`.

### When something is wrong

| You see | Do |
|---|---|
| `unknown-command`, or a refusal naming another command | use the command the message names |
| `` `ids` is … it takes … `shape:…` `` | write the typed id as `layout_inspect` reads it, in a list |
| `has no parameter` / `is not a member` | write only the members the message lists |
| `one change per call` | one `object.transform` step per change |
| `range` refused | count characters from 0 in the story's `text`; `end` is excluded |
| `conflict` | others changed the layout: `layout_inspect` again and write from what you read |
<!-- /agent-start -->

## Tools

| Tool | Does |
|---|---|
| `layout_inspect` | The layout as JSON, each object by its typed id; `preview: true` for a picture, `target: {"path": "shape:…" \| "page:…" \| "spread:…"}` for one item, page or spread |
| `layout_query` | Reads objects of the document's object model by id (stored names) |
| `layout_commands` | Finds commands by keywords, each with its parameters |
| `layout_run` | Runs a list of command steps |
| `layout_check` | The live preflight: what is wrong with the document, as diagnostics |
| `layout_create` | Makes a new `.klayout` document |
| `layout_export` | Writes the document to a new PDF, PNG, JPEG, HTML, IDML or EPUB file |
| `layout_draft_ready`, `layout_draft_reopen` | Asks the person to review your draft, or takes it back to edit |

Every tool takes `path`, the document's path in the workspace. With `draft: true` your edits go to
your draft of the document; only the person merges or discards a draft.

## What layout_inspect reads

- `spreads[]`: `{id, pages, items}`; a page `{id, number, side, x, width, height, margins
  {top, bottom, inside, outside}, columns {count, gutter}, masterPage}`. `masterPages[]`: a master
  spread `{id, prefix, name, basedOn, pages, items}`.
- An item: `{id, kind, layer, frame, area, fill, stroke, corners {topLeft, topRight, bottomRight,
  bottomLeft}, opacity, blend, hidden, locked, nonprinting, name?, altText?, wrap?}` (`area`, read
  only, is the box it covers on the spread, turned or not); a text frame
  adds `story` and `textOptions {columns, gutter, inset {left, top, right, bottom},
  verticalJustification}`; a path its SVG `d`; a group its `children`; a slanted item its `shear`.
  `object.set` writes each of these members as it reads them.
- `stories[]`: `{id, preview, length, text, frames, overset, paragraphs [{range, style}], characterStyles [{range,
  style}], tables? [{id, rows, columns, cells}]}`; `preview` (the first 80 characters) and `length`
  (in characters) are read only.
- `styles[]` `{id, kind, name}`, `swatches[]` `{id, name, color | tintOf + tint | gradient | kind}`,
  `layers[]` (front first).

## Video and sound

Use `file.place` with a workspace `path` and either the graphic frame's `id` or a
`spread` and a `frame` box. MP4, MOV and WebM movies keep the original file and get a
first-picture poster when readable. WAV, MP3 and M4A files use sound frames.
Preview short clips in the Links panel (up to 64 MiB and two minutes, mono or stereo).
A printed page shows the poster. The layout file you save carries what you placed.
A file never takes the place of what a frame holds: text goes in after the text of the frame `id`, and
a frame that holds text takes no picture (place it in a frame of its own).

## More examples

Two pages that face each other, a master page with a folio, and text threaded across them:

```json
layout_create {"path": "Zine.klayout"}
layout_run {"path": "Zine.klayout", "steps": [
  {"command": "file.setup", "params": {"facingPages": true}},
  {"command": "page.add", "as": "more", "params": {"count": 2}},
  {"command": "masterPage.add", "as": "folio", "params": {"name": "Folio"}},
  {"command": "frame.add", "params": {"spread": "$folio", "frame": {"x": 36, "y": 750, "width": 100, "height": 20}, "text": "Harbour zine"}},
  {"command": "page.set", "params": {"ids": ["page:4"], "masterPage": "$folio"}},
  {"command": "frame.add", "as": "left", "params": {"spread": "spread:5", "frame": {"x": 54, "y": 54, "width": 500, "height": 300}, "text": "The tide comes in twice a day."}},
  {"command": "frame.add", "as": "right", "params": {"spread": "spread:5", "frame": {"x": 54, "y": 400, "width": 500, "height": 300}, "content": "text"}},
  {"command": "frame.thread", "params": {"from": "$left", "to": "$right"}},
  {"command": "table.insert", "as": "tide", "params": {"id": "$left", "at": 0, "rows": 2, "columns": 2}},
  {"command": "table.setCell", "params": {"id": "$tide", "cells": {"from": {"row": 0, "column": 0}, "to": {"row": 0, "column": 1}}, "text": "High"}}
]}
layout_check {"path": "Zine.klayout"}
→ {"diagnostics": []}
```

A comment is on objects, `comment.add` with `{"body": "…", "anchor": {"ids": ["shape:9"]}}`, on a
point of a page, `{"page": "page:3", "point": {"x": 72, "y": 90}}`, or on exact words of a story,
`{"ids": ["story:10"], "field": "text", "range": {"start": 4, "end": 11}}` (characters of the story's
text; the quote is read from the text). The thread follows those words as the text is edited, and
`comment.list` gives the anchor back, `orphaned` once all of the words are deleted. A thread on
items is `orphaned` once its items are deleted, even while their page stays.

## Checks

`layout_check` lists what is wrong with the document. Each diagnostic has a stable `code`, a
`severity` (`error`, `warning` or `info`), a `message`, a `target` and, for some, a `fix`: a
command step to run as it is. Act on the code, not on the message. A `fix` is a suggestion: run it
only when it is what the person asked for. Every code the kit reports is on the
[checks page](/kits/layout/checks/).

| Code | Severity | What to do |
|---|---|---|
| `layout.overset` | error | Text does not fit: enlarge the frame, thread a new frame, cut text, or `fix` [`frame.fitText`](/kits/layout/commands/frame.fitText/) `{ids}` (shrinks the type to fit: check the answered `fontSize`) |
| `layout.missing-font` | error | `fix` replaces it with the bundled family ([`font.replace`](/kits/layout/commands/font.replace/) `{fontFamily, toFontFamily}`) |
| `layout.missing-glyphs` | error | The font lacks those characters: use a font that has them |
| `layout.missing-link` | error | A placed graphic's file is gone or outside the workspace (never read from there), or only the person's editor keeps its bytes: put it in the workspace and place it again ([`file.place`](/kits/layout/commands/file.place/) `{path, id}`), or remove the frame |
| `layout.unsupported-typography` | warning | A setting the kit keeps but does not compose (kinsoku, mojikumi, Arabic justification); tell the person |
| `layout.low-resolution` | warning | The image is too small for print at its size: place a larger image or scale the frame down |
| `layout.empty-frame` | warning | `fix` removes the empty text frame ([`edit.delete`](/kits/layout/commands/edit.delete/) `{ids}`) |
| `layout.rgb-in-print` | warning | Use a CMYK swatch ([`swatch.add`](/kits/layout/commands/swatch.add/) `{name, color: {cmyk: [c, m, y, k]}}`, each 0 to 1) in a print document |
