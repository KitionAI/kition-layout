# The layout file format

What a Kition Layout file holds. The sections outside the generated part are written by hand; see
kition-sdk's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition Layout edits one kind of file and imports another:

- **`.klayout`**, Kition's own layout file, media type `application/vnd.kition.layout+zip`. It is
  the Kition document file of `KitModel` M25 to M27, read and written by kition-sdk's
  `kition-container` (`crates/formats/format/src/container.rs` holds this format's parameters). A
  ZIP whose entries are, in this order:

  | Entry | Compression | Content |
  | --- | --- | --- |
  | `mimetype` | stored, first, no extra field | `application/vnd.kition.layout+zip` |
  | `meta.json` | DEFLATE | `format` (`kition.layout`), `formatVersion` (1), `kit` (`kit.layout`), `kdm` (1), `schemaVersion` (the document's minimum schema version), `docId` |
  | `content.json` | DEFLATE, level 6 | the layout's content in the KDM content encoding: the objects below, their state and nothing else |

  Every entry carries the ZIP's fixed date, so the same content is the same bytes. The file holds
  no history, no view of the layout (the page shown, the zoom, the view options) and no placed
  file's bytes: a placed image or PDF is an `Asset` object holding its asset reference (`asset`,
  `kition-asset:<sha256>`, with `mime`, `size` and `name`, `KitModel` M30) beside what the layout
  reads of it (`pixels`, `page`, and `link`, the file's place relative to the document when it
  is portable), and the host keeps the bytes. Any other entry with a safe name is kept byte for
  byte and written back after these; an entry under `blobs/` is refused (`damaged`): placed files'
  bytes are the host's. The kit adds no entry of its own. File › Package (`file.package`) copies
  the document with its linked files, fonts and a report into a folder; it is not a container
  entry.

  A reader refuses a file, opening nothing, with one of three codes: `not-a-layout` (no stored
  `mimetype` first entry naming the layout's media type, or a `meta.json` that names another
  format), `too-new` (a newer `formatVersion`, or a minimum schema version newer than the kit's)
  and `damaged` (a missing entry, an unsafe or repeated entry name, encryption, ZIP64, a size or
  count over the limits, a `meta.json` whose `docId` is not the content's, a `content.json` that holds a `version` (a host's
  snapshot), a `blobs/` entry).
- **`.idml`** is imported only: opening one builds a new layout from it (File › Save as Kition
  Layout writes the `.klayout`), and IDML is written only as an export, with no promise of a round
  trip. The other exports (PDF, PNG, JPEG, HTML, EPUB, text, XML) are written from the layout and
  never read back.

## The kit's own value types

The layout's values are the engine's own types, written as the engine's model serializes them;
its colours are the shared `kdm.Color`. Every member a value holds is written; a
member that is not set is left out. Colours and swatches, page geometry, items, text and tables
are described member by member under "Definitions"; this section shows the ones that differ from
the other kits.

**Colour.** A colour is the shared `kdm.Color`, in the forms a layout prints: CMYK (each amount
a fraction from 0 to 1), RGB (`#RRGGBB`, or `rgbFloat` for a value between the 8-bit steps) or a
grey level (0 black, 1 white). It is opaque and has no transforms: an opacity is the object's, a
gradient stop's or an effect's, and a tint is a tint swatch's. A spot colour is a colour swatch
whose `colorType` is `spot`.

```json
{ "cmyk": [0, 1, 1, 0] }
{ "rgb": "#336699" }
{ "rgbFloat": [0.2, 0.4, 0.61] }
{ "gray": 0.7 }
```

Colours are kept in **swatches** (`Swatch` objects, whose `value` is a `SwatchValue`: `none`,
`paper`, `registration`, a `color` that is process or spot, a `tint` of another swatch, or a
`gradient`), and everything that paints names a swatch. Where a value names a swatch of the
document it is written as the swatch's object id with the name it had (`SwatchName`), so it follows
a rename by someone else and reads back as that name if the swatch is gone; a name no swatch has
(`[None]`, a swatch deleted meanwhile) stays a bare string:

```json
"fill": { "swatch": { "ref": "<Swatch object id>", "name": "Brand" }, "tint": 0.8, "overprint": false }
"underlineColor": "[None]"
```

A display colour that never prints (a layer's highlight, a condition's, an XML tag's, a grid's or a
guide's) is `#RRGGBB` text (`DisplayColor`).

**Geometry.** An item's outline (`PathData`) is in its own space, each anchor a point `[x, y]` with
its handles where they leave the point; `xf` maps it to the spread (or to its group) by its
coefficients `{a, b, c, d, e, f}`, (x, y) going to (a·x + c·y + e, b·x + d·y + f):

```json
"xf": { "a": 1, "b": 0, "c": 0, "d": 1, "e": 72, "f": 72 },
"path": { "subpaths": [{ "anchors": [{ "p": [0, 0] }, { "p": [200, 0], "out": [220, 10], "kind": "smooth" }, { "p": [200, 100] }], "closed": true }] }
```

**Text.** A story's text is one `text` field. Each of the 61 character attributes (`CharAttrs`) is
a mark of its own, `cStyle` names the character style; the 77 paragraph attributes are grouped into
13 marks by what belongs together (`pAlign`, `pIndents`, `pSpacing`, `pDropCap`, `pNested`,
`pHyphenation`, `pJustification`, `pKeeps`, `pRules`, `pTabs`, `pList`, `pCjk`, `pDecor`), which
with `pStyle` sit on the paragraph's break:

```json
[{ "insert": "Spring", "attributes": { "cStyle": "<Style object id>", "size": 30, "tracking": -10 } },
 { "insert": "\n", "attributes": { "pStyle": "<Style object id>", "pIndents": { "leftIndent": 12 }, "pSpacing": { "spaceAfter": 6 } } }]
```

A style or a variable is named by its object id; a style no object of its family has is
`{"name": "…"}`. A character that stands for something sits in the text: an inline object (a
footnote, endnote, text anchor, cross-reference, index entry, anchored object or editorial note)
carries the `inline` mark naming its `Inline` object, a paragraph that anchors a table carries the
`table` mark, a text variable's instance the `variable` mark, and the text a hyperlink starts from
or a data merge placeholder fills the `hyperlink` or `placeholder` mark.

**Stories kept as data.** A table cell's story and a footnote's or endnote's story are not objects
of their own: their text is the `Cell`'s or `Inline`'s `text` field, and what they hold beyond it
(their tables, their footnotes, their anchored objects) is a `StoryData` value, in the engine's
form, with items and stories named by the engine's numbers.

**Styles.** All five style families are `Style` objects; a style's attributes are entries of its
`attrs` map, one per character attribute or paragraph group (paragraph and character styles), or
per member (object, table and cell styles), so two people changing different attributes of one
style both keep their change.

## Units

The `KitModel` M29 units: a length, a position, a size, an indent, an inset, a stroke weight and a
type size are in points; a tint, an opacity, a scale (`hScale`, `vScale`), the justification
spacing, the effects' `spread`, `choke` and `depth`, a warichu's size (`warichuSize`) and the
superscript and subscript size and position (`Setup.advancedType`) are fractions with 1 for 100%;
angles are in degrees, clockwise from the right in the page's y-down space (the effects' light
`angle` and `globalLight` as the direction the light comes from, a gradient's and a gradient
feather's angle as the direction it runs, a cell's text `rotation`); a page transition's
`durationMs` is whole milliseconds; `created` is an ISO 8601 UTC date and time
(`2026-12-06T10:00:00Z`); a display colour is `#RRGGBB`. The layout's own other units:

- `tracking`, manual `kerning` and the diacritic offsets are in thousandths of an em, the unit of
  type; `leadingAki`, `trailingAki` and a mojikumi table's spacing are in ems;
- a print colour is a `kdm.Color` (`cmyk`, `rgb`, `rgbFloat` or `gray`, the grey a level from 0
  black to 1 white), the colour a press or a screen is given, not a display colour;
- a skew (`skew`) is the slant of the letters from the vertical, positive leaning them to the right;
- an image's size in `Asset.pixels` is in pixels;
- a data source's `fingerprint.modified` is the linked file's modification time as the file
  system gives it, an ISO 8601 UTC date and time to the second: a fingerprint the kit compares
  with the file, not a date of the layout;
- the engine's numbers (`number` fields, and the ids inside a story kept as data) are the ids the
  kit's tools name objects by (`item:<number>`); they are whole numbers, never measurements.

The kit's commands and panels show some of these in other units: percentages for the fractions
above, angles counter-clockwise, a transition's duration in seconds, display colours as
`[red, green, blue]`. Only the stored value is in the units here.

## Kept members

Members the kit keeps and writes back unchanged, which an editor or an agent never reads:

| Where | What |
| --- | --- |
| `ParaAttrs` `paragraphKashidaWidth`, `mojikumi`, `kinsokuType` | paragraph settings an imported file gave that the composer does not apply yet, kept as they came |

## What can be linked to

A link's `view` (`KitLinks`) into a layout takes the targets the kit's render command
(`file.render`) and diagnostics take: `page`, a page counted from 1 in document order; `spread`, a
spread counted from 0; and `path`, an item by its tool id `item:<number>`, the `number` its `Item`
object stores. `item:<number>` lasts as long as the item; a page and a spread are named by their
place, which changes when pages are added or moved before them.

## Round trip

**`.idml`.** Read into a new layout: what the model above holds (the setup, spreads, pages, parent
spreads, layers, items, stories with their formatting, tables, notes, styles, swatches and the
settings), placed files' bytes going to the host's assets. What the model has no member for is not
kept: the file is a source to import, and an IDML export is written from the layout with no promise
of giving the imported file back.

**`.klayout`.** Everything above, as the content the generated part describes; a `.klayout` saved
unchanged is the same bytes.

<!-- kition-format:begin (generated by kition-sdk tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.layout`, schema version 1). The root type is `Layout`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Layout`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `assets` | list | `Asset` |  |
| `cellStyles` | list | `Style` |  |
| `characterStyles` | list | `Style` |  |
| `conditions` | list | `Condition` |  |
| `hyperlinks` | list | `Hyperlink` |  |
| `items` | tree | `Item` |  |
| `layers` | list | `Layer` |  |
| `objectStyles` | list | `Style` |  |
| `paragraphStyles` | list | `Style` |  |
| `parents` | list | `Spread` |  |
| `placeholders` | list | `Placeholder` |  |
| `sections` | list | `Section` |  |
| `settings` | map | entries `created`, `styleDefaults`, `endnoteOptions`, `endnoteStory`, `footnoteOptions`, `colorGroups`, `xml`, `articles` and 11 more | The document's other settings, one entry each. |
| `setup` | json | [`Setup`](#setup) | optional, The document setup. |
| `spreads` | list | `Spread` |  |
| `stories` | list | `Story` |  |
| `swatches` | list | `Swatch` |  |
| `tableStyles` | list | `Style` |  |
| `textVariables` | list | `TextVariable` |  |
| `title` | string |  |  |
| `xrefFormats` | list | `XrefFormat` |  |

`Layout.settings` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `created` | string |  |  | When the document was made: an ISO 8601 UTC date and time (`2026-12-06T10:00:00Z`). |
| `styleDefaults` | object: `defaultParagraph`, `defaultCharacter`, `defaultTextFrame`, `defaultGraphicFrame` |  |  | The styles new text and frames take, by name. |
| `endnoteOptions` | object: `style`, `startAt`, `prefix`, `suffix`, `heading`, `headingStyle`, `paragraphStyle`, `separator` |  |  |  |
| `endnoteStory` | string |  |  | The story the endnotes are set in, by its object id. |
| `footnoteOptions` | object: `style`, `startAt`, `restart`, `prefix`, `suffix`, `affixIn`, `refPosition`, `refCharStyle` and 8 more |  |  |  |
| `colorGroups` | array of object: `name`, `swatches` |  |  | Swatch groups. |
| `xml` | object: `root`, `tags`, `styleMap`, `dtd` |  |  | XML structure settings. |
| `articles` | array of object: `name`, `items`, `export` |  |  | Articles, each its items in reading order. |
| `strokeStyles` | array of object: `name`, `kind` |  |  | Stroke styles. |
| `inks` | object: `allToProcess`, `toProcess`, `aliases` |  |  | Ink settings. |
| `dataMerge` | object: `sources`, `options` |  |  | Data merge sources and options; the placeholders are objects of their own. |
| `bookmarks` | array of [`Bookmark`](#bookmark) |  |  |  |
| `userWords` | array of string |  |  | Words added to the spelling dictionary. |
| `hyphenationExceptions` | array of string |  |  | Words with their hyphenation points (`hy~phen`). |
| `toc` | object: `story`, `title`, `entries`, `pageNumbers` |  |  | Table of contents. |
| `index` | object: `story`, `title`, `sectionHeadings`, `runIn`, `followingTopic`, `betweenPages`, `pageRange`, `betweenEntries` and 1 more |  |  | The generated index. |
| `compositeFonts` | array of [`CompositeFont`](#compositefont) |  |  |  |
| `mojikumiTables` | array of [`MojikumiTable`](#mojikumitable) |  |  |  |
| `exportTags` | object of object: `tag`, `class` |  |  | Export tags, by paragraph or character style name. |

`Layout.settings.styleDefaults` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `defaultParagraph` | string |  | required |  |
| `defaultCharacter` | string |  | required |  |
| `defaultTextFrame` | string |  | required |  |
| `defaultGraphicFrame` | string |  | required |  |

`Layout.settings.endnoteOptions` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | one of `arabic`, `upperRoman`, `lowerRoman`, `upperLetters`, `lowerLetters`, `arabicLeadingZero`, `arabicThreeDigits`, `arabicFourDigits`, `symbols` |  | required |  |
| `startAt` | integer (≥ 0) |  | required |  |
| `prefix` | string |  | required |  |
| `suffix` | string |  | required |  |
| `heading` | string |  | required |  |
| `headingStyle` | string |  | required |  |
| `paragraphStyle` | string |  | required |  |
| `separator` | string |  | required |  |

`Layout.settings.footnoteOptions` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | one of `arabic`, `upperRoman`, `lowerRoman`, `upperLetters`, `lowerLetters`, `arabicLeadingZero`, `arabicThreeDigits`, `arabicFourDigits`, `symbols` |  | required |  |
| `startAt` | integer (≥ 0) |  | required |  |
| `restart` | one of `never`, `page`, `spread`, `section` |  | required |  |
| `prefix` | string |  | required |  |
| `suffix` | string |  | required |  |
| `affixIn` | one of `none`, `reference`, `text`, `both` |  | required |  |
| `refPosition` | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  | required |  |
| `refCharStyle` | string |  | required |  |
| `paragraphStyle` | string |  | required |  |
| `separator` | string |  | required |  |
| `spaceBefore` | number | points | required |  |
| `spaceBetween` | number | points | required |  |
| `firstBaseline` | one of `ascent`, `capHeight`, `leading`, `xHeight`, `fixed` |  | required |  |
| `firstBaselineMin` | number | points | required |  |
| `spanColumns` | boolean |  | required |  |
| `rule` | [`NoteRule`](#noterule) |  | required |  |

`Layout.settings.colorGroups[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `swatches` | array of string |  | required | By name. |

`Layout.settings.xml` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `root` | string |  | required |  |
| `tags` | array of object: `name`, `color` |  | required |  |
| `styleMap` | array of object: `style`, `tag` |  | required | Paragraph styles mapped to XML tags. |
| `dtd` | string |  |  |  |

`Layout.settings.articles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `items` | array of string |  | required |  |
| `export` | boolean |  | required |  |

`Layout.settings.strokeStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `kind` | [`StrokeType`](#stroketype) |  | required |  |

`Layout.settings.inks` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `allToProcess` | boolean |  | required |  |
| `toProcess` | array of string |  | required | Spot inks printed as process. |
| `aliases` | array of object: `ink`, `alias` |  | required | Spot inks printed on another ink. |

`Layout.settings.dataMerge` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `sources` | array of [`DataSource`](#datasource) |  |  |  |
| `options` | [`MergeOptions`](#mergeoptions) |  |  |  |

`Layout.settings.toc` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `story` | string |  |  | The story the contents are set in, by its object id. |
| `title` | string |  | required |  |
| `entries` | array of object: `style`, `level` |  | required |  |
| `pageNumbers` | boolean |  | required |  |

`Layout.settings.index` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `story` | string |  |  | The story the index is set in, by its object id. |
| `title` | string |  | required |  |
| `sectionHeadings` | boolean |  | required |  |
| `runIn` | boolean |  | required |  |
| `followingTopic` | string |  | required |  |
| `betweenPages` | string |  | required |  |
| `pageRange` | string |  | required |  |
| `betweenEntries` | string |  | required |  |
| `beforeCrossRef` | string |  | required |  |

`Layout.settings.exportTags` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `tag`, `class` |  | required |  |

### `Asset`

tool id `` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `asset` | string |  | optional |
| `link` | string |  | optional |
| `mime` | string |  | optional |
| `name` | string |  | optional |
| `number` | integer |  | optional, read-only |
| `page` | integer |  | optional, ≥ 0 |
| `pixels` | json | members `width`, `height` | optional, A raster image's size in pixels. |
| `size` | integer |  | optional, ≥ 0 |

`Asset.pixels` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | integer (≥ 0) | pixels | required |  |
| `height` | integer (≥ 0) | pixels | required |  |

### `Cell`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `props` | json | [`CellExtras`](#cellextras) | optional |
| `span` | json | [`CellSpan`](#cellspan) | optional |
| `style` | ref | `Style` | optional |
| `text` | text | rich text (marks below) |  |

`Cell.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `allowKashidas` | after | boolean |  |
| `baselineShift` | after | number | points |
| `cStyle` | after | [`StyleRef`](#styleref) |  |
| `capitalization` | after | one of `normal`, `allCaps`, `smallCaps`, `openTypeAllSmallCaps` |  |
| `change` | after | one of `none`, `inserted`, `deleted` |  |
| `characterAlignment` | after | one of `baseline`, `emTop`, `emCenter`, `emBottom`, `icfTop`, `icfBottom` |  |
| `characterDirection` | after | one of `default`, `leftToRight`, `rightToLeft` |  |
| `conditions` | after | array of string |  |
| `diacriticPosition` | after | one of `default`, `openType`, `openTypeFromBaseline`, `loose`, `medium`, `tight` |  |
| `diacriticXOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `diacriticYOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `digits` | after | one of `default`, `arabic`, `hindi`, `farsi`, `native` |  |
| `fill` | after | [`SwatchName`](#swatchname) |  |
| `fillTint` | after | number | fraction |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | points |
| `fontStyle` | after | string |  |
| `glyphForm` | after | string |  |
| `hScale` | after | number | fraction |
| `inline` | none | string |  |
| `jidori` | after | integer (≥ 0) |  |
| `kenten` | after | boolean |  |
| `kentenCharacter` | after | string |  |
| `kerning` | after | [`Kerning`](#kerning) |  |
| `language` | after | string |  |
| `leading` | after | [`Leading`](#leading) |  |
| `leadingAki` | after | number | fraction |
| `leadingModel` | after | one of `roman`, `akiBelow`, `akiAbove`, `center`, `centerDown` |  |
| `ligatures` | after | boolean |  |
| `noBreak` | after | boolean |  |
| `otfFeatures` | after | array of string |  |
| `pAlign` | none | [`ParaAlign`](#paraalign) |  |
| `pCjk` | none | [`ParaCjk`](#paracjk) |  |
| `pDecor` | none | [`ParaDecor`](#paradecor) |  |
| `pDropCap` | none | [`ParaDropCap`](#paradropcap) |  |
| `pHyphenation` | none | [`ParaHyphenation`](#parahyphenation) |  |
| `pIndents` | none | [`ParaIndents`](#paraindents) |  |
| `pJustification` | none | [`ParaJustification`](#parajustification) |  |
| `pKeeps` | none | [`ParaKeeps`](#parakeeps) |  |
| `pList` | none | [`ParaList`](#paralist) |  |
| `pNested` | none | [`ParaNested`](#paranested) |  |
| `pRules` | none | [`ParaRules`](#pararules) |  |
| `pSpacing` | none | [`ParaSpacing`](#paraspacing) |  |
| `pStyle` | none | [`StyleRef`](#styleref) |  |
| `pTabs` | none | [`ParaTabs`](#paratabs) |  |
| `position` | after | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  |
| `positionalForm` | after | string |  |
| `ruby` | after | string |  |
| `skew` | after | number | degrees |
| `strikethrough` | after | boolean |  |
| `strikethroughColor` | after | [`SwatchName`](#swatchname) |  |
| `strikethroughOffset` | after | number | points |
| `strikethroughStrokeWidth` | after | number | points |
| `strikethroughTint` | after | number | fraction |
| `stroke` | after | [`SwatchName`](#swatchname) |  |
| `strokeTint` | after | number | fraction |
| `strokeWidth` | after | number | points |
| `table` | none | integer (≥ 0) |  |
| `tateChuYoko` | after | boolean |  |
| `tateChuYokoXOffset` | after | number | points |
| `tateChuYokoYOffset` | after | number | points |
| `tracking` | after | number (≥ -1000, ≤ 10000) |  |
| `trailingAki` | after | number | fraction |
| `tsume` | after | number | fraction |
| `underline` | after | boolean |  |
| `underlineColor` | after | [`SwatchName`](#swatchname) |  |
| `underlineOffset` | after | number | points |
| `underlineStrokeWidth` | after | number | points |
| `underlineTint` | after | number | fraction |
| `vScale` | after | number | fraction |
| `variable` | none | string |  |
| `warichu` | after | boolean |  |
| `warichuAlignment` | after | one of `auto`, `left`, `center`, `right`, `justify` |  |
| `warichuCharsAfterBreak` | after | integer (≥ 0) |  |
| `warichuCharsBeforeBreak` | after | integer (≥ 0) |  |
| `warichuLineSpacing` | after | number | points |
| `warichuLines` | after | integer (≥ 0) |  |
| `warichuSize` | after | number (≥ 0) | fraction |
| `xmlTag` | after | string |  |

### `Comment`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  |  |
| `mentions` | json | [`kdm.CommentMentions`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentmentions) | optional, The people the comment's text mentions, each where its body says `@` and their name; left out: none. |
| `name` | string |  | optional |

### `CommentThread`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `Condition`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `name` | string |  |  |
| `value` | json | [`ConditionValue`](#conditionvalue) | optional |

### `Guide`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `layer` | ref | `Layer` | optional |
| `line` | json | [`GuideLine`](#guideline) |  |

### `Hyperlink`

tool id `` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `email` | string |  | optional |
| `item` | ref | `Item` | optional |
| `name` | string |  |  |
| `number` | integer |  | optional, read-only |
| `page` | ref | `Page` | optional |
| `url` | string |  | optional |

### `Inline`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `data` | json | [`InlineData`](#inlinedata) | optional |
| `item` | ref | `Item` | optional |
| `kind` | enum | one of `anchoredObject`, `footnote`, `endnote`, `crossReference`, `textAnchor`, `indexEntry`, `editorialNote` |  |
| `number` | integer |  | optional, read-only |
| `text` | text | rich text (marks below) |  |

`Inline.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `allowKashidas` | after | boolean |  |
| `baselineShift` | after | number | points |
| `cStyle` | after | [`StyleRef`](#styleref) |  |
| `capitalization` | after | one of `normal`, `allCaps`, `smallCaps`, `openTypeAllSmallCaps` |  |
| `change` | after | one of `none`, `inserted`, `deleted` |  |
| `characterAlignment` | after | one of `baseline`, `emTop`, `emCenter`, `emBottom`, `icfTop`, `icfBottom` |  |
| `characterDirection` | after | one of `default`, `leftToRight`, `rightToLeft` |  |
| `conditions` | after | array of string |  |
| `diacriticPosition` | after | one of `default`, `openType`, `openTypeFromBaseline`, `loose`, `medium`, `tight` |  |
| `diacriticXOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `diacriticYOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `digits` | after | one of `default`, `arabic`, `hindi`, `farsi`, `native` |  |
| `fill` | after | [`SwatchName`](#swatchname) |  |
| `fillTint` | after | number | fraction |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | points |
| `fontStyle` | after | string |  |
| `glyphForm` | after | string |  |
| `hScale` | after | number | fraction |
| `inline` | none | string |  |
| `jidori` | after | integer (≥ 0) |  |
| `kenten` | after | boolean |  |
| `kentenCharacter` | after | string |  |
| `kerning` | after | [`Kerning`](#kerning) |  |
| `language` | after | string |  |
| `leading` | after | [`Leading`](#leading) |  |
| `leadingAki` | after | number | fraction |
| `leadingModel` | after | one of `roman`, `akiBelow`, `akiAbove`, `center`, `centerDown` |  |
| `ligatures` | after | boolean |  |
| `noBreak` | after | boolean |  |
| `otfFeatures` | after | array of string |  |
| `pAlign` | none | [`ParaAlign`](#paraalign) |  |
| `pCjk` | none | [`ParaCjk`](#paracjk) |  |
| `pDecor` | none | [`ParaDecor`](#paradecor) |  |
| `pDropCap` | none | [`ParaDropCap`](#paradropcap) |  |
| `pHyphenation` | none | [`ParaHyphenation`](#parahyphenation) |  |
| `pIndents` | none | [`ParaIndents`](#paraindents) |  |
| `pJustification` | none | [`ParaJustification`](#parajustification) |  |
| `pKeeps` | none | [`ParaKeeps`](#parakeeps) |  |
| `pList` | none | [`ParaList`](#paralist) |  |
| `pNested` | none | [`ParaNested`](#paranested) |  |
| `pRules` | none | [`ParaRules`](#pararules) |  |
| `pSpacing` | none | [`ParaSpacing`](#paraspacing) |  |
| `pStyle` | none | [`StyleRef`](#styleref) |  |
| `pTabs` | none | [`ParaTabs`](#paratabs) |  |
| `position` | after | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  |
| `positionalForm` | after | string |  |
| `ruby` | after | string |  |
| `skew` | after | number | degrees |
| `strikethrough` | after | boolean |  |
| `strikethroughColor` | after | [`SwatchName`](#swatchname) |  |
| `strikethroughOffset` | after | number | points |
| `strikethroughStrokeWidth` | after | number | points |
| `strikethroughTint` | after | number | fraction |
| `stroke` | after | [`SwatchName`](#swatchname) |  |
| `strokeTint` | after | number | fraction |
| `strokeWidth` | after | number | points |
| `table` | none | integer (≥ 0) |  |
| `tateChuYoko` | after | boolean |  |
| `tateChuYokoXOffset` | after | number | points |
| `tateChuYokoYOffset` | after | number | points |
| `tracking` | after | number (≥ -1000, ≤ 10000) |  |
| `trailingAki` | after | number | fraction |
| `tsume` | after | number | fraction |
| `underline` | after | boolean |  |
| `underlineColor` | after | [`SwatchName`](#swatchname) |  |
| `underlineOffset` | after | number | points |
| `underlineStrokeWidth` | after | number | points |
| `underlineTint` | after | number | fraction |
| `vScale` | after | number | fraction |
| `variable` | none | string |  |
| `warichu` | after | boolean |  |
| `warichuAlignment` | after | one of `auto`, `left`, `center`, `right`, `justify` |  |
| `warichuCharsAfterBreak` | after | integer (≥ 0) |  |
| `warichuCharsBeforeBreak` | after | integer (≥ 0) |  |
| `warichuLineSpacing` | after | number | points |
| `warichuLines` | after | integer (≥ 0) |  |
| `warichuSize` | after | number (≥ 0) | fraction |
| `xmlTag` | after | string |  |

### `Item`

tool id `shape:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `altText` | string |  | optional |
| `blend` | string |  | optional |
| `content` | enum | one of `unassigned`, `text`, `graphic`, `group` |  |
| `corners` | json | [`Corners`](#corners) | optional |
| `effects` | json | [`ObjectEffects`](#objecteffects) | optional |
| `fill` | json | [`SwatchFill`](#swatchfill) | optional |
| `graphic` | json | [`Graphic`](#graphic) | optional, A graphic frame's graphic; its `asset` is an `Asset` object's id. |
| `hidden` | boolean |  | optional |
| `key` | string |  | optional |
| `layer` | ref | `Layer` | optional |
| `locked` | boolean |  | optional |
| `name` | string |  | optional |
| `nonprinting` | boolean |  | optional |
| `number` | integer |  | optional, read-only |
| `objectStyle` | ref | `Style` | optional |
| `opacity` | number | fraction | optional, ≥ 0, ≤ 1 |
| `overrides` | ref | `Item` | optional |
| `path` | json | [`PathData`](#pathdata) | optional |
| `props` | json | [`ItemExtras`](#itemextras) | optional |
| `shape` | enum | one of `rectangle`, `oval`, `polygon`, `graphicLine`, `path`, `group` |  |
| `spread` | ref | `Spread` | optional, position |
| `stroke` | json | [`SwatchStroke`](#swatchstroke) | optional |
| `textOptions` | json | [`TextFrameOptions`](#textframeoptions) | optional, A text frame's options. |
| `wrap` | json | [`TextWrap`](#textwrap) | optional |
| `xf` | json | [`Affine`](#affine) | position, From the item's own space to its parent's (the spread, or the group). |

### `Layer`

tool id `layer:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `color` | json | [`DisplayColor`](#displaycolor) | optional, The layer's highlight colour. |
| `hidden` | boolean |  | optional |
| `locked` | boolean |  | optional |
| `name` | string |  |  |
| `number` | integer |  | optional, read-only |
| `printable` | boolean |  | optional |
| `props` | json | [`LayerExtras`](#layerextras) | optional |

### `Page`

tool id `page:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `columns` | json | [`Columns`](#columns) | optional, The page columns. |
| `margins` | json | [`Margins`](#margins) | optional, The page margins. |
| `number` | integer |  | optional, read-only |
| `overridden` | list | `Item` |  |
| `parent` | ref | `Spread` | optional |
| `props` | json | [`PageExtras`](#pageextras) | optional |
| `showParentItems` | boolean |  | optional |
| `side` | string |  | optional |
| `size` | json | [`Size`](#size) | The page size. |
| `x` | number |  | optional |

### `Placeholder`

tool id `` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `field` | string |  |  |
| `item` | ref | `Item` | optional |
| `number` | integer |  | optional, read-only |
| `role` | enum | one of `text`, `image`, `qr`, `hyperlink` |  |
| `source` | integer |  | ≥ 0 |

### `Section`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `numbering` | json | [`SectionNumbering`](#sectionnumbering) | optional |
| `start` | ref | `Page` |  |

### `Spread`

tool id `spread:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `allowShuffle` | boolean |  | optional |
| `basedOn` | ref | `Spread` | optional |
| `guides` | list | `Guide` |  |
| `name` | string |  | optional |
| `number` | integer |  | optional, read-only |
| `pages` | list | `Page` |  |
| `parentLabel` | string |  | optional, read-only |
| `prefix` | string |  | optional |

### `Story`

tool id `story:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frames` | list | `Item` |  |
| `inlines` | list | `Inline` |  |
| `number` | integer |  | optional, read-only |
| `options` | json | [`StoryOptions`](#storyoptions) | optional |
| `tables` | list | `Table` |  |
| `text` | text | rich text (marks below) |  |

`Story.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `allowKashidas` | after | boolean |  |
| `baselineShift` | after | number | points |
| `cStyle` | after | [`StyleRef`](#styleref) |  |
| `capitalization` | after | one of `normal`, `allCaps`, `smallCaps`, `openTypeAllSmallCaps` |  |
| `change` | after | one of `none`, `inserted`, `deleted` |  |
| `characterAlignment` | after | one of `baseline`, `emTop`, `emCenter`, `emBottom`, `icfTop`, `icfBottom` |  |
| `characterDirection` | after | one of `default`, `leftToRight`, `rightToLeft` |  |
| `conditions` | after | array of string |  |
| `diacriticPosition` | after | one of `default`, `openType`, `openTypeFromBaseline`, `loose`, `medium`, `tight` |  |
| `diacriticXOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `diacriticYOffset` | after | number (≥ -1000, ≤ 1000) |  |
| `digits` | after | one of `default`, `arabic`, `hindi`, `farsi`, `native` |  |
| `fill` | after | [`SwatchName`](#swatchname) |  |
| `fillTint` | after | number | fraction |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | points |
| `fontStyle` | after | string |  |
| `glyphForm` | after | string |  |
| `hScale` | after | number | fraction |
| `hyperlink` | none | string |  |
| `inline` | none | string |  |
| `jidori` | after | integer (≥ 0) |  |
| `kenten` | after | boolean |  |
| `kentenCharacter` | after | string |  |
| `kerning` | after | [`Kerning`](#kerning) |  |
| `language` | after | string |  |
| `leading` | after | [`Leading`](#leading) |  |
| `leadingAki` | after | number | fraction |
| `leadingModel` | after | one of `roman`, `akiBelow`, `akiAbove`, `center`, `centerDown` |  |
| `ligatures` | after | boolean |  |
| `noBreak` | after | boolean |  |
| `otfFeatures` | after | array of string |  |
| `pAlign` | none | [`ParaAlign`](#paraalign) |  |
| `pCjk` | none | [`ParaCjk`](#paracjk) |  |
| `pDecor` | none | [`ParaDecor`](#paradecor) |  |
| `pDropCap` | none | [`ParaDropCap`](#paradropcap) |  |
| `pHyphenation` | none | [`ParaHyphenation`](#parahyphenation) |  |
| `pIndents` | none | [`ParaIndents`](#paraindents) |  |
| `pJustification` | none | [`ParaJustification`](#parajustification) |  |
| `pKeeps` | none | [`ParaKeeps`](#parakeeps) |  |
| `pList` | none | [`ParaList`](#paralist) |  |
| `pNested` | none | [`ParaNested`](#paranested) |  |
| `pRules` | none | [`ParaRules`](#pararules) |  |
| `pSpacing` | none | [`ParaSpacing`](#paraspacing) |  |
| `pStyle` | none | [`StyleRef`](#styleref) |  |
| `pTabs` | none | [`ParaTabs`](#paratabs) |  |
| `placeholder` | none | string |  |
| `position` | after | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  |
| `positionalForm` | after | string |  |
| `ruby` | after | string |  |
| `skew` | after | number | degrees |
| `strikethrough` | after | boolean |  |
| `strikethroughColor` | after | [`SwatchName`](#swatchname) |  |
| `strikethroughOffset` | after | number | points |
| `strikethroughStrokeWidth` | after | number | points |
| `strikethroughTint` | after | number | fraction |
| `stroke` | after | [`SwatchName`](#swatchname) |  |
| `strokeTint` | after | number | fraction |
| `strokeWidth` | after | number | points |
| `table` | none | string |  |
| `tateChuYoko` | after | boolean |  |
| `tateChuYokoXOffset` | after | number | points |
| `tateChuYokoYOffset` | after | number | points |
| `tracking` | after | number (≥ -1000, ≤ 10000) |  |
| `trailingAki` | after | number | fraction |
| `tsume` | after | number | fraction |
| `underline` | after | boolean |  |
| `underlineColor` | after | [`SwatchName`](#swatchname) |  |
| `underlineOffset` | after | number | points |
| `underlineStrokeWidth` | after | number | points |
| `underlineTint` | after | number | fraction |
| `vScale` | after | number | fraction |
| `variable` | none | string |  |
| `warichu` | after | boolean |  |
| `warichuAlignment` | after | one of `auto`, `left`, `center`, `right`, `justify` |  |
| `warichuCharsAfterBreak` | after | integer (≥ 0) |  |
| `warichuCharsBeforeBreak` | after | integer (≥ 0) |  |
| `warichuLineSpacing` | after | number | points |
| `warichuLines` | after | integer (≥ 0) |  |
| `warichuSize` | after | number (≥ 0) | fraction |
| `xmlTag` | after | string |  |

### `Style`

tool id `style:` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `attrs` | map | entries `basedOnName`, `nextStyleName`, `shortcut`, `pAlign`, `pIndents`, `pSpacing`, `pDropCap`, `pNested` and 93 more | The style's attributes, one entry each (which keys a style holds depends on its family). |
| `basedOn` | ref | `Style` | optional |
| `cellName` | string |  | optional, read-only |
| `characterName` | string |  | optional, read-only |
| `group` | string |  | optional |
| `name` | string |  |  |
| `next` | ref | `Style` | optional |
| `objectName` | string |  | optional, read-only |
| `paragraphName` | string |  | optional, read-only |
| `tableName` | string |  | optional, read-only |

`Style.attrs` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `basedOnName` | string |  |  | A parent style no object of the family has, by name. |
| `nextStyleName` | string |  |  | A next style no object of the family has, by name. |
| `shortcut` | string |  |  | A keyboard shortcut. |
| `pAlign` | [`ParaAlign`](#paraalign) |  |  | Paragraph styles. |
| `pIndents` | [`ParaIndents`](#paraindents) |  |  | Paragraph styles. |
| `pSpacing` | [`ParaSpacing`](#paraspacing) |  |  | Paragraph styles. |
| `pDropCap` | [`ParaDropCap`](#paradropcap) |  |  | Paragraph styles. |
| `pNested` | [`ParaNested`](#paranested) |  |  | Paragraph styles. |
| `pHyphenation` | [`ParaHyphenation`](#parahyphenation) |  |  | Paragraph styles. |
| `pJustification` | [`ParaJustification`](#parajustification) |  |  | Paragraph styles. |
| `pKeeps` | [`ParaKeeps`](#parakeeps) |  |  | Paragraph styles. |
| `pRules` | [`ParaRules`](#pararules) |  |  | Paragraph styles. |
| `pTabs` | [`ParaTabs`](#paratabs) |  |  | Paragraph styles. |
| `pList` | [`ParaList`](#paralist) |  |  | Paragraph styles. |
| `pCjk` | [`ParaCjk`](#paracjk) |  |  | Paragraph styles. |
| `pDecor` | [`ParaDecor`](#paradecor) |  |  | Paragraph styles. |
| `fontFamily` | string |  |  |  |
| `fontStyle` | string |  |  |  |
| `fontSize` | number | points |  |  |
| `leading` | [`Leading`](#leading) |  |  |  |
| `kerning` | [`Kerning`](#kerning) |  |  |  |
| `tracking` | number |  |  | In thousandths of an em. |
| `leadingAki` | number | fraction |  | CJK space before, in ems. |
| `trailingAki` | number | fraction |  | CJK space after, in ems. |
| `tsume` | number | fraction |  | Proportional compression, 0 to 1. |
| `jidori` | integer |  |  | The em cells the run is set in; 0 is off. |
| `characterAlignment` | one of `baseline`, `emTop`, `emCenter`, `emBottom`, `icfTop`, `icfBottom` |  |  |  |
| `leadingModel` | one of `roman`, `akiBelow`, `akiAbove`, `center`, `centerDown` |  |  |  |
| `kentenCharacter` | string |  |  | The emphasis character; empty for the sesame dot. |
| `hScale` | number | fraction |  |  |
| `vScale` | number | fraction |  |  |
| `baselineShift` | number | points |  |  |
| `skew` | number | degrees |  | The false italic angle from the vertical; a positive angle leans the letters to the right. |
| `fill` | [`StyleFill`](#stylefill) |  |  |  |
| `fillTint` | number | fraction |  |  |
| `stroke` | [`StyleStroke`](#stylestroke) |  |  |  |
| `strokeTint` | number | fraction |  |  |
| `strokeWidth` | number | points |  |  |
| `capitalization` | one of `normal`, `allCaps`, `smallCaps`, `openTypeAllSmallCaps` |  |  |  |
| `position` | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  |  |  |
| `underline` | boolean |  |  |  |
| `strikethrough` | boolean |  |  |  |
| `underlineStrokeWidth` | number | points |  |  |
| `underlineOffset` | number | points |  |  |
| `underlineColor` | [`SwatchName`](#swatchname) |  |  | Empty for the text's colour. |
| `underlineTint` | number | fraction |  |  |
| `strikethroughStrokeWidth` | number | points |  |  |
| `strikethroughOffset` | number | points |  |  |
| `strikethroughColor` | [`SwatchName`](#swatchname) |  |  | Empty for the text's colour. |
| `strikethroughTint` | number | fraction |  |  |
| `glyphForm` | string |  |  |  |
| `ligatures` | boolean |  |  |  |
| `noBreak` | boolean |  |  |  |
| `tateChuYoko` | boolean |  |  |  |
| `tateChuYokoXOffset` | number | points |  |  |
| `tateChuYokoYOffset` | number | points |  |  |
| `ruby` | string |  |  | The reading set small above the text. |
| `kenten` | boolean |  |  |  |
| `warichu` | boolean |  |  |  |
| `warichuLines` | integer |  |  |  |
| `warichuSize` | number | fraction |  | A fraction of the size. |
| `warichuLineSpacing` | number | points |  | 0 is automatic. |
| `warichuAlignment` | one of `auto`, `left`, `center`, `right`, `justify` |  |  |  |
| `warichuCharsBeforeBreak` | integer |  |  |  |
| `warichuCharsAfterBreak` | integer |  |  |  |
| `digits` | one of `default`, `arabic`, `hindi`, `farsi`, `native` |  |  |  |
| `characterDirection` | one of `default`, `leftToRight`, `rightToLeft` |  |  |  |
| `allowKashidas` | boolean |  |  |  |
| `diacriticPosition` | one of `default`, `openType`, `openTypeFromBaseline`, `loose`, `medium`, `tight` |  |  |  |
| `diacriticXOffset` | number |  |  | In thousandths of an em. |
| `diacriticYOffset` | number |  |  | In thousandths of an em; positive is up. |
| `positionalForm` | string |  |  |  |
| `language` | string |  |  | The language by name (`English: USA`). |
| `otfFeatures` | array of string |  |  | Extra OpenType features (`ss01`). |
| `conditions` | array of string |  |  | The conditions the text is shown under, by name. |
| `change` | one of `none`, `inserted`, `deleted` |  |  |  |
| `xmlTag` | string |  |  |  |
| `paragraphStyle` | string |  |  | Object and cell styles: the paragraph style, by name. |
| `textFrame` | [`TextFrameOptions`](#textframeoptions) |  |  | Object styles. |
| `headerSameAsBody` | boolean |  |  |  |
| `footerSameAsBody` | boolean |  |  |  |
| `leftColumnSameAsBody` | boolean |  |  |  |
| `rightColumnSameAsBody` | boolean |  |  |  |
| `header` | string |  |  | Table styles: the header cells' style, by name. |
| `body` | string |  |  |  |
| `footer` | string |  |  |  |
| `leftColumn` | string |  |  |  |
| `rightColumn` | string |  |  |  |
| `border` | [`CellStroke`](#cellstroke) |  |  | Table styles. |
| `borders` | [`StrokeAttrsSides`](#strokeattrssides) |  |  | Table styles. |
| `alternateRows` | [`AltFills`](#altfills) |  |  |  |
| `rowFills` | [`AltFillsAttrs`](#altfillsattrs) |  |  |  |
| `columnFills` | [`AltFillsAttrs`](#altfillsattrs) |  |  |  |
| `rowStrokes` | [`AltStrokesAttrs`](#altstrokesattrs) |  |  |  |
| `columnStrokes` | [`AltStrokesAttrs`](#altstrokesattrs) |  |  |  |
| `spaceBefore` | number | points |  | Table styles. |
| `spaceAfter` | number | points |  | Table styles. |
| `insets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  | Cell styles. |
| `insetOverrides` | object: `top`, `left`, `bottom`, `right` |  |  | Cell styles: the insets the style sets, by side. |
| `vj` | one of `top`, `center`, `bottom`, `justify` |  |  | Cell styles. |
| `strokes` | [`StrokeAttrsSides`](#strokeattrssides) |  |  | Cell styles. |

`Style.attrs.insetOverrides` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | number | points |  |  |
| `left` | number | points |  |  |
| `bottom` | number | points |  |  |
| `right` | number | points |  |  |

### `Swatch`

tool id `swatch:` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `group` | string |  | optional |
| `hidden` | boolean |  | optional |
| `locked` | boolean |  | optional |
| `name` | string |  |  |
| `named` | boolean |  | optional |
| `value` | json | [`SwatchValue`](#swatchvalue) |  |

### `Table`

tool id `table:` + `number`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `cells` | map | members `*` | owns |
| `columns` | list | `TableColumn` |  |
| `number` | integer |  | optional, read-only |
| `options` | json | [`TableExtras`](#tableextras) | optional |
| `rows` | list | `TableRow` |  |
| `style` | ref | `Style` | optional |

`Table.cells` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | A cell, by its object id; the key is the row's and the column's object ids, `<row>/<column>`. |

### `TableColumn`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `props` | json | [`Column`](#column) | optional |

### `TableRow`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `props` | json | [`Row`](#row) | optional |

### `TextVariable`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `name` | string |  |  |
| `value` | json | [`TextVariableValue`](#textvariablevalue) | optional |

### `XrefFormat`

tool id `` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `name` | string |  |  |
| `value` | json | [`XrefFormatValue`](#xrefformatvalue) | optional |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `Affine`

A 2-D transform `{a, b, c, d, e, f}` mapping (x, y) to (a·x + c·y + e, b·x + d·y + f); a to d are unitless, e and f (the translation) in points.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `a` | number |  | required |  |
| `b` | number |  | required |  |
| `c` | number |  | required |  |
| `d` | number |  | required |  |
| `e` | number | points | required |  |
| `f` | number | points | required |  |

### `AltFills`

Alternating fills: the first pattern for `first` rows (or columns), the next for `next`.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | integer (≥ 0) |  | required |  |
| `firstColor` | [`SwatchName`](#swatchname) |  | required |  |
| `firstTint` | number | fraction | required |  |
| `next` | integer (≥ 0) |  | required |  |
| `nextColor` | [`SwatchName`](#swatchname) |  | required |  |
| `nextTint` | number | fraction | required |  |
| `skipFirst` | integer (≥ 0) |  | required |  |
| `skipLast` | integer (≥ 0) |  | required |  |

### `AltFillsAttrs`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | integer (≥ 0) |  |  |  |
| `firstColor` | [`SwatchName`](#swatchname) |  |  |  |
| `firstTint` | number | fraction |  |  |
| `next` | integer (≥ 0) |  |  |  |
| `nextColor` | [`SwatchName`](#swatchname) |  |  |  |
| `nextTint` | number | fraction |  |  |
| `skipFirst` | integer (≥ 0) |  |  |  |
| `skipLast` | integer (≥ 0) |  |  |  |

### `AltStrokes`

Alternating strokes.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | integer (≥ 0) |  | required |  |
| `next` | integer (≥ 0) |  | required |  |
| `firstStroke` | [`CellStroke`](#cellstroke) |  | required |  |
| `nextStroke` | [`CellStroke`](#cellstroke) |  | required |  |
| `skipFirst` | integer (≥ 0) |  | required |  |
| `skipLast` | integer (≥ 0) |  | required |  |

### `AltStrokesAttrs`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | integer (≥ 0) |  |  |  |
| `next` | integer (≥ 0) |  |  |  |
| `firstStroke` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |
| `nextStroke` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |
| `skipFirst` | integer (≥ 0) |  |  |  |
| `skipLast` | integer (≥ 0) |  |  |  |

### `AnchorPosition`

Where an anchored object sits.

Value: object tagged by `kind`: `inline`, `aboveLine`, `custom`.

Told apart by `kind`:

- `inline`: `yOffset`: number
- `aboveLine`: `align`: one of `left`, `center`, `right`; `spaceBefore`: number; `spaceAfter`: number
- `custom`: `xRelative`: one of `anchor`, `textFrame`, `columnEdge`, `pageMargin`, `pageEdge`; `yRelative`: one of `anchor`, `textFrame`, `columnEdge`, `pageMargin`, `pageEdge`; `xOffset`: number; `yOffset`: number; `objectPoint`: integer (≥ 0); `refPoint`: integer (≥ 0); `keepWithinColumn`: boolean

### `Bevel`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `size` | number | points | required |  |
| `depth` | number | fraction | required | Scales the highlight and shadow offset; 1 is the whole. |
| `angle` | number | degrees | required | Clockwise from the right. |
| `globalLight` | boolean |  |  |  |
| `highlight` | string |  | required | The highlight swatch, by name. |
| `highlightOpacity` | number | fraction | required |  |
| `shadow` | string |  | required | The shadow swatch, by name. |
| `shadowOpacity` | number | fraction | required |  |

### `Bookmark`

A PDF bookmark.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `page` | string |  | required | The page it goes to, by its object id. |
| `children` | array of [`Bookmark`](#bookmark) |  |  |  |

### `ButtonAction`

What a button does.

Value: object tagged by `kind`: `goToPage`, `goToFirstPage`, `goToLastPage`, `goToNextPage`, `goToPreviousPage`, `goToUrl`.

Told apart by `kind`:

- `goToPage`: `page`: integer (≥ 0)
- `goToFirstPage`: no further members
- `goToLastPage`: no further members
- `goToNextPage`: no further members
- `goToPreviousPage`: no further members
- `goToUrl`: `url`: string

### `CellData`

A cell kept as data, in the engine's form.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rowSpan` | integer (≥ 0) |  | required |  |
| `columnSpan` | integer (≥ 0) |  | required |  |
| `text` | [`StoryData`](#storydata) |  | required |  |
| `fill` | [`SwatchName`](#swatchname) |  | required |  |
| `fillTint` | number | fraction | required |  |
| `insets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |
| `vj` | one of `top`, `center`, `bottom`, `justify` |  | required |  |
| `rotation` | number | degrees | required | The text's rotation, clockwise. |
| `strokes` | [`CellStrokeSides`](#cellstrokesides) |  | required |  |
| `borderOverrides` | [`SideFlags`](#sideflags) |  | required | Whether each edge's own stroke wins over the table border. |
| `strokeDefined` | [`SideFlags`](#sideflags) |  |  | Whether each edge has stroke attributes of its own. |
| `strokePriorities` | [`SidePriorities`](#sidepriorities) |  |  |  |
| `graphic` | [`Graphic`](#graphic) |  |  |  |
| `style` | string |  |  | The cell style, by name. |

### `CellExtras`

A cell's formatting.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `fill` | [`SwatchName`](#swatchname) |  | required |  |
| `fillTint` | number | fraction | required |  |
| `insets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |
| `vj` | one of `top`, `center`, `bottom`, `justify` |  | required |  |
| `rotation` | number | degrees | required | The text's rotation, clockwise. |
| `strokes` | [`CellStrokeSides`](#cellstrokesides) |  | required |  |
| `borderOverrides` | [`SideFlags`](#sideflags) |  | required | Whether each edge's own stroke wins over the table border. |
| `strokeDefined` | [`SideFlags`](#sideflags) |  |  | Whether each edge has stroke attributes of its own. |
| `strokePriorities` | [`SidePriorities`](#sidepriorities) |  |  |  |
| `graphic` | [`Graphic`](#graphic) |  |  |  |
| `styleName` | string |  |  | A cell style no object of the document has, by name. |
| `story` | [`StoryData`](#storydata) |  | required | The cell's story beyond its text. |

### `CellSpan`

A merged cell's span; left out for one row and one column.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rowSpan` | integer (≥ 0) |  | required |  |
| `columnSpan` | integer (≥ 0) |  | required |  |

### `CellStroke`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `tint` | number | fraction | required |  |
| `kind` | [`StrokeType`](#stroketype) |  | required |  |

### `CellStrokeAttrs`

A cell edge's stroke attributes that are set.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points |  |  |
| `color` | [`SwatchName`](#swatchname) |  |  |  |
| `tint` | number | fraction |  |  |
| `kind` | [`StrokeType`](#stroketype) |  |  |  |

### `CellStrokeSides`

A stroke for each side that has one.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | [`CellStroke`](#cellstroke) |  |  |  |
| `left` | [`CellStroke`](#cellstroke) |  |  |  |
| `bottom` | [`CellStroke`](#cellstroke) |  |  |  |
| `right` | [`CellStroke`](#cellstroke) |  |  |  |

### `CharAttrs`

Character attributes set on the text or in a style; an attribute not set is left out.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `fontFamily` | string |  |  |  |
| `fontStyle` | string |  |  |  |
| `fontSize` | number | points |  |  |
| `leading` | [`Leading`](#leading) |  |  |  |
| `kerning` | [`Kerning`](#kerning) |  |  |  |
| `tracking` | number |  |  | In thousandths of an em. |
| `leadingAki` | number | fraction |  | CJK space before, in ems. |
| `trailingAki` | number | fraction |  | CJK space after, in ems. |
| `tsume` | number | fraction |  | Proportional compression, 0 to 1. |
| `jidori` | integer (≥ 0) |  |  | The em cells the run is set in; 0 is off. |
| `characterAlignment` | one of `baseline`, `emTop`, `emCenter`, `emBottom`, `icfTop`, `icfBottom` |  |  |  |
| `leadingModel` | one of `roman`, `akiBelow`, `akiAbove`, `center`, `centerDown` |  |  |  |
| `kentenCharacter` | string |  |  | The emphasis character; empty for the sesame dot. |
| `hScale` | number | fraction |  |  |
| `vScale` | number | fraction |  |  |
| `baselineShift` | number | points |  |  |
| `skew` | number | degrees |  | The false italic angle from the vertical; a positive angle leans the letters to the right. |
| `fill` | [`SwatchName`](#swatchname) |  |  | The swatch the characters are filled with. |
| `fillTint` | number | fraction |  |  |
| `stroke` | [`SwatchName`](#swatchname) |  |  | The swatch the characters are outlined with. |
| `strokeTint` | number | fraction |  |  |
| `strokeWidth` | number | points |  |  |
| `capitalization` | one of `normal`, `allCaps`, `smallCaps`, `openTypeAllSmallCaps` |  |  |  |
| `position` | one of `normal`, `superscript`, `subscript`, `otSuperscript`, `otSubscript`, `otNumerator`, `otDenominator` |  |  |  |
| `underline` | boolean |  |  |  |
| `strikethrough` | boolean |  |  |  |
| `underlineStrokeWidth` | number | points |  |  |
| `underlineOffset` | number | points |  |  |
| `underlineColor` | [`SwatchName`](#swatchname) |  |  | Empty for the text's colour. |
| `underlineTint` | number | fraction |  |  |
| `strikethroughStrokeWidth` | number | points |  |  |
| `strikethroughOffset` | number | points |  |  |
| `strikethroughColor` | [`SwatchName`](#swatchname) |  |  | Empty for the text's colour. |
| `strikethroughTint` | number | fraction |  |  |
| `glyphForm` | string |  |  |  |
| `ligatures` | boolean |  |  |  |
| `noBreak` | boolean |  |  |  |
| `tateChuYoko` | boolean |  |  |  |
| `tateChuYokoXOffset` | number | points |  |  |
| `tateChuYokoYOffset` | number | points |  |  |
| `ruby` | string |  |  | The reading set small above the text. |
| `kenten` | boolean |  |  |  |
| `warichu` | boolean |  |  |  |
| `warichuLines` | integer (≥ 0) |  |  |  |
| `warichuSize` | number | fraction |  | A fraction of the size. |
| `warichuLineSpacing` | number | points |  | 0 is automatic. |
| `warichuAlignment` | one of `auto`, `left`, `center`, `right`, `justify` |  |  |  |
| `warichuCharsBeforeBreak` | integer (≥ 0) |  |  |  |
| `warichuCharsAfterBreak` | integer (≥ 0) |  |  |  |
| `digits` | one of `default`, `arabic`, `hindi`, `farsi`, `native` |  |  |  |
| `characterDirection` | one of `default`, `leftToRight`, `rightToLeft` |  |  |  |
| `allowKashidas` | boolean |  |  |  |
| `diacriticPosition` | one of `default`, `openType`, `openTypeFromBaseline`, `loose`, `medium`, `tight` |  |  |  |
| `diacriticXOffset` | number |  |  | In thousandths of an em. |
| `diacriticYOffset` | number |  |  | In thousandths of an em; positive is up. |
| `positionalForm` | string |  |  |  |
| `language` | string |  |  | The language by name (`English: USA`). |
| `otfFeatures` | array of string |  |  | Extra OpenType features (`ss01`). |
| `conditions` | array of string |  |  | The conditions the text is shown under, by name. |
| `change` | one of `none`, `inserted`, `deleted` |  |  |  |
| `xmlTag` | string |  |  |  |

### `Column`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points | required |  |

### `Columns`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `count` | integer (≥ 0) |  | required |  |
| `gutter` | number | points | required |  |
| `positions` | array of number |  |  | Uneven column edges, from the left margin. |

### `CompositeFont`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `entries` | array of object: `name`, `characters`, `fontFamily`, `fontStyle`, `relativeSize`, `horizontalScale`, `verticalScale`, `baselineShift` and 1 more |  | required |  |

`CompositeFont.entries[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `characters` | string |  | required |  |
| `fontFamily` | string |  | required |  |
| `fontStyle` | string |  | required |  |
| `relativeSize` | number | fraction | required |  |
| `horizontalScale` | number | fraction | required |  |
| `verticalScale` | number | fraction | required |  |
| `baselineShift` | number | fraction | required |  |
| `scaleOption` | boolean |  | required |  |

### `ConditionValue`

A condition for conditional text.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `color` | [`DisplayColor`](#displaycolor) |  | required | Its highlight colour. |
| `hidden` | boolean |  |  |  |

### `Content`

What a frame holds.

Value: object tagged by `kind`: `unassigned`, `text`, `graphic`, `group`.

Told apart by `kind`:

- `unassigned`: no further members
- `text`: `story`: integer (≥ 0); `options`: [`TextFrameOptions`](#textframeoptions)
- `graphic`: `asset`: [`EngineId`](#engineid); `size`: [`Size`](#size); `xf`: [`Affine`](#affine); `autoFit`: one of `none`, `fillProportionally`, `fitProportionally`, `fitContentToFrame`, `centerContent`; `fitAlign`: integer (≥ 0); `crop`: [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides)
- `group`: `items`: array of [`EngineItem`](#engineitem)

### `Corner`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `shape` | one of `none`, `rounded`, `inverseRounded`, `inset`, `bevel`, `fancy` |  | required |  |
| `size` | number | points | required |  |

### `Corners`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `corners` | object: `topLeft`, `topRight`, `bottomRight`, `bottomLeft` |  | required | Each corner by its place on a rectangle; another path takes them in its anchors' order, from its first anchor. |

`Corners.corners` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `topLeft` | [`Corner`](#corner) |  | required |  |
| `topRight` | [`Corner`](#corner) |  | required |  |
| `bottomRight` | [`Corner`](#corner) |  | required |  |
| `bottomLeft` | [`Corner`](#corner) |  | required |  |

### `DataSource`

A data merge source with its records.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required |  |
| `path` | string |  |  | Where the source was read from. |
| `relativePath` | string |  |  |  |
| `name` | string |  | required |  |
| `delimiter` | one of `comma`, `tab`, `semicolon` |  | required |  |
| `sheet` | string |  |  |  |
| `fields` | array of object: `name`, `kind` |  | required |  |
| `rows` | array of array of string |  | required | The records, each its values in field order. |
| `fingerprint` | object: `size`, `modified` |  |  |  |
| `status` | one of `ok`, `missing`, `modified` |  | required |  |
| `warnings` | array of string |  |  |  |

`DataSource.fields[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `kind` | one of `text`, `image`, `qr` |  | required |  |

`DataSource.fingerprint` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `size` | integer (≥ 0) |  | required | Bytes. |
| `modified` | string |  | required | When the source was last changed: an ISO 8601 UTC date and time (`2026-12-06T10:00:00Z`). |

### `DirectionalFeather`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `widths` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |

### `DisplayColor`

A colour shown on screen and never printed, as `#RRGGBB`.

Value: `#RRGGBB`.

### `DropShadow`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `opacity` | number | fraction | required |  |
| `angle` | number | degrees | required | Clockwise from the right. |
| `globalLight` | boolean |  |  | Uses the document's light angle instead of `angle`. |
| `distance` | number | points | required |  |
| `size` | number | points | required |  |
| `spread` | number | fraction | required | A fraction of `size`. |

### `EngineId`

An object named in a value: its object id where the value is a field of its own, or the engine's number for it inside a story kept as data (a footnote's or a cell's).

Value: string, or integer (≥ 0).

### `EngineItem`

An item kept as data (an object anchored in a footnote or a cell), in the engine's form.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The item's engine number. |
| `name` | string |  |  |  |
| `layer` | integer (≥ 0) |  | required | The layer, by its engine number. |
| `shape` | one of `rectangle`, `oval`, `polygon`, `graphicLine`, `path`, `group` |  | required |  |
| `path` | [`PathData`](#pathdata) |  | required |  |
| `xf` | [`Affine`](#affine) |  | required |  |
| `fill` | [`SwatchFill`](#swatchfill) |  | required |  |
| `stroke` | [`SwatchStroke`](#swatchstroke) |  | required |  |
| `corners` | [`Corners`](#corners) |  | required |  |
| `opacity` | number | fraction | required |  |
| `blend` | one of `normal`, `darken`, `multiply`, `colorBurn`, `lighten`, `screen`, `colorDodge`, `overlay`, `softLight`, `hardLight`, `difference`, `exclusion` and 4 more |  | required |  |
| `effects` | [`ObjectEffects`](#objecteffects) |  | required |  |
| `wrap` | [`TextWrap`](#textwrap) |  | required |  |
| `locked` | boolean |  | required |  |
| `hidden` | boolean |  | required |  |
| `nonprinting` | boolean |  | required |  |
| `objectStyle` | string |  | required | The object style, by name. |
| `content` | [`Content`](#content) |  | required |  |
| `overrides` | integer (≥ 0) |  |  | The parent item it overrides, by its engine number. |
| `altText` | string |  |  |  |
| `label` | string |  |  | A label scripts and the editor read (`kition.background`). |
| `liquid` | [`ObjectLiquid`](#objectliquid) |  |  |  |
| `exportOptions` | [`ExportOptions`](#exportoptions) |  |  |  |
| `formField` | [`FormField`](#formfield) |  |  |  |
| `liveCaption` | [`LiveCaption`](#livecaption) |  |  |  |
| `pdfHiddenLayers` | array of string |  |  | Layers of a placed PDF that are hidden, by name. |
| `media` | [`MediaOptions`](#mediaoptions) |  |  |  |
| `button` | [`ButtonAction`](#buttonaction) |  |  |  |
| `states` | array of string |  |  | A multi-state object's state names. |
| `activeState` | integer (≥ 0) |  |  |  |
| `xmlTag` | string |  |  |  |
| `isolate` | boolean |  |  |  |
| `knockout` | boolean |  |  |  |

### `ExportOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `artifact` | boolean |  | required |  |
| `rasterize` | boolean |  | required |  |
| `align` | string |  | required | How an export aligns the item (`left`, `center`, `right`, empty for none). |
| `pageBreakBefore` | boolean |  | required |  |

### `Footnote`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required |  |
| `text` | [`StoryData`](#storydata) |  | required |  |

### `FormField`

A PDF form field.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `text`, `checkbox`, `comboBox`, `listBox`, `signature` |  | required |  |
| `name` | string |  | required |  |
| `value` | string, or boolean |  |  | The default value, by the kind's value kind: the text of a `text` field, `true` or `false` for a `checkbox`, the chosen option of a `comboBox` or `listBox`; a `signature` has none. |
| `options` | array of object: `value`, `label` |  |  | The choices of a `comboBox` or `listBox`. |
| `multiline` | boolean |  |  |  |
| `required` | boolean |  |  |  |
| `fontSize` | number | points | required | 0 is automatic. |

`FormField.options[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `value` | string |  | required | The value choosing the option gives the field. |
| `label` | string |  | required | The text the field shows for the option. |

### `GradientFeather`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `radial` | boolean |  | required |  |
| `angle` | number | degrees | required | Clockwise from the right. |
| `start` | number | fraction | required |  |
| `end` | number | fraction | required |  |
| `vector` | object: `from`, `to` |  |  | The start and end point (a radial one's centre and radius point) in the item's space. |

`GradientFeather.vector` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `from` | [`Point`](#point) |  | required |  |
| `to` | [`Point`](#point) |  | required |  |

### `GradientStop`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `position` | number | fraction | required | Where along the gradient. |
| `color` | [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `opacity` | number | fraction | required |  |
| `midpoint` | number | fraction | required | Where the blend to the next stop is half way. |

### `Graphic`

A placed graphic in a frame or cell.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `asset` | [`EngineId`](#engineid) |  | required | The placed file: an `Asset` object. |
| `size` | [`Size`](#size) |  | required | The graphic's own size. |
| `xf` | [`Affine`](#affine) |  | required | From the graphic's space to the frame's inner space. |
| `autoFit` | one of `none`, `fillProportionally`, `fitProportionally`, `fitContentToFrame`, `centerContent` |  | required |  |
| `fitAlign` | integer (≥ 0) |  | required | The reference point fitting aligns to, 0 to 8 row by row (4 the centre). |
| `crop` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required | A negative side adds space. |

### `GuideLine`

A ruler guide.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `orientation` | one of `horizontal`, `vertical` |  | required |  |
| `position` | number | points | required |  |
| `spread` | boolean |  | required | Spans the spread. |
| `locked` | boolean |  | required |  |
| `liquid` | boolean |  |  |  |
| `page` | string |  | required | The page, by its object id. |

### `IndexRange`

Value: object tagged by `kind`: `currentPage`, `toEndOfStory`, `suppressPageRange`, `nextParagraphs`, `see`, `seeAlso`.

Told apart by `kind`:

- `currentPage`: no further members
- `toEndOfStory`: no further members
- `suppressPageRange`: no further members
- `nextParagraphs`: `value`: integer (≥ 0)
- `see`: `value`: string
- `seeAlso`: `value`: string

### `IndexRef`

An index entry.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `topics` | array of string |  | required | The topic and its subtopics, outermost first. |
| `sort` | array of string |  |  | How each level sorts. |
| `range` | [`IndexRange`](#indexrange) |  | required |  |

### `InkGradient`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `linear`, `radial`, `freeform` |  | required |  |
| `stops` | array of [`GradientStop`](#gradientstop) |  | required |  |

### `InlineData`

What an inline object holds beside its text, told apart by the member its kind has.

Value: object that is one of `position`, `story`, `format`, `name`, `topics`, `author`.

Told apart by the one member it holds:

- `position`: `position`: [`AnchorPosition`](#anchorposition)
- `story`: `story`: [`StoryData`](#storydata)
- `format`: `format`: string; `target`: string (optional)
- `name`: `name`: string
- `topics`: `topics`: array of string; `sort`: array of string (optional); `range`: [`IndexRange`](#indexrange)
- `author`: `author`: string

### `InnerGlow`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `opacity` | number | fraction | required |  |
| `size` | number | points | required |  |
| `choke` | number | fraction | required | A fraction of `size`. |
| `center` | boolean |  | required |  |

### `InnerShadow`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `opacity` | number | fraction | required |  |
| `angle` | number | degrees | required | Clockwise from the right. |
| `globalLight` | boolean |  |  |  |
| `distance` | number | points | required |  |
| `size` | number | points | required |  |
| `choke` | number | fraction | required | A fraction of `size`. |

### `ItemExtras`

The members of an item that are not registers of their own.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `label` | string |  |  | A label scripts and the editor read (`kition.background`). |
| `liquid` | [`ObjectLiquid`](#objectliquid) |  |  |  |
| `exportOptions` | [`ExportOptions`](#exportoptions) |  |  |  |
| `formField` | [`FormField`](#formfield) |  |  |  |
| `liveCaption` | [`LiveCaption`](#livecaption) |  |  |  |
| `pdfHiddenLayers` | array of string |  |  | Layers of a placed PDF that are hidden, by name. |
| `media` | [`MediaOptions`](#mediaoptions) |  |  |  |
| `button` | [`ButtonAction`](#buttonaction) |  |  |  |
| `states` | array of string |  |  | A multi-state object's state names. |
| `activeState` | integer (≥ 0) |  |  |  |
| `xmlTag` | string |  |  |  |
| `isolate` | boolean |  |  |  |
| `knockout` | boolean |  |  |  |
| `objectStyle` | string |  |  | An object style no object of the document has, by name. |

### `Kerning`

Value: object tagged by `kind`: `metrics`, `optical`, `none`, `manual`.

Told apart by `kind`:

- `metrics`: no further members
- `optical`: no further members
- `none`: no further members
- `manual`: `amount`: number

### `Kinsoku`

A kinsoku set: the characters each rule names.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `noStart` | string |  | required |  |
| `noEnd` | string |  | required |  |
| `inseparable` | string |  | required |  |
| `hanging` | string |  | required |  |

### `LayerExtras`

The layer's other members.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `showGuides` | boolean |  | required |  |
| `suppressWrapWhenHidden` | boolean |  | required |  |

### `Leading`

Line spacing: automatic, or in points.

Value: object tagged by `kind`: `auto`, `points`.

Told apart by `kind`:

- `auto`: no further members
- `points`: `value`: number

### `LiveCaption`

A caption that follows another item's metadata.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `source` | [`EngineId`](#engineid) |  | required | The item the caption describes. |
| `text` | string |  | required | The caption's text with variables (`{name}`, `{altText}`, ...) filled from the source. |

### `Margins`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | number | points | required |  |
| `bottom` | number | points | required |  |
| `inside` | number | points | required |  |
| `outside` | number | points | required |  |

### `MediaOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `playOnPageLoad` | boolean |  | required |  |
| `loop` | boolean |  | required |  |
| `controls` | boolean |  | required |  |
| `poster` | [`EngineId`](#engineid) |  |  | The poster image: an `Asset` object. |

### `MergeOptions`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `records` | one of `all`, `one`, `range` |  | required |  |
| `one` | integer (≥ 0) |  | required | The record, from 1, when `records` is `one`. |
| `range` | string |  | required |  |
| `perPage` | one of `single`, `multiple` |  | required |  |
| `arrange` | one of `rows`, `columns` |  | required |  |
| `insets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |
| `columnSpacing` | number | points | required |  |
| `rowSpacing` | number | points | required |  |
| `fitting` | one of `none`, `fillProportionally`, `fitProportionally`, `fitContentToFrame` |  | required |  |
| `center` | boolean |  | required |  |
| `linkImages` | boolean |  | required |  |
| `limit` | integer (≥ 0) |  |  |  |

### `MojikumiTable`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `basedOn` | string |  | required |  |
| `overrides` | array of object: `targetClass`, `sideClass`, `after`, `minimum`, `desired`, `maximum`, `priority`, `doesNotFloat` |  | required |  |

`MojikumiTable.overrides[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `targetClass` | integer |  | required | The character class. |
| `sideClass` | integer |  | required | The class beside it. |
| `after` | boolean |  | required |  |
| `minimum` | number | fraction | required | In ems. |
| `desired` | number | fraction | required | In ems. |
| `maximum` | number | fraction | required | In ems. |
| `priority` | integer |  | required |  |
| `doesNotFloat` | boolean |  | required |  |

### `NestedStyle`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The character style, by name. |
| `through` | boolean |  | required |  |
| `count` | integer (≥ 0) |  | required |  |
| `until` | [`NestedUntil`](#nesteduntil) |  | required |  |

### `NestedUntil`

Value: object tagged by `kind`: `sentences`, `words`, `characters`, `letters`, `digits`, `tab`, `forcedLineBreak`, `emSpace`, `enSpace`, `chars`.

Told apart by `kind`:

- `sentences`: no further members
- `words`: no further members
- `characters`: no further members
- `letters`: no further members
- `digits`: no further members
- `tab`: no further members
- `forcedLineBreak`: no further members
- `emSpace`: no further members
- `enSpace`: no further members
- `chars`: `chars`: string

### `NoteRule`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `strokeWidth` | number | points | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `tint` | number | fraction | required |  |
| `width` | number | points | required |  |
| `offset` | number | points | required |  |
| `leftIndent` | number | points | required |  |

### `ObjectEffects`

An item's transparency effects; an effect left at its default is left out.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `dropShadow` | [`DropShadow`](#dropshadow) |  | required |  |
| `feather` | number | points | required | The basic feather width; 0 is off. |
| `innerShadow` | [`InnerShadow`](#innershadow) |  |  |  |
| `outerGlow` | [`OuterGlow`](#outerglow) |  |  |  |
| `gradientFeather` | [`GradientFeather`](#gradientfeather) |  |  |  |
| `innerGlow` | [`InnerGlow`](#innerglow) |  |  |  |
| `bevel` | [`Bevel`](#bevel) |  |  |  |
| `satin` | [`Satin`](#satin) |  |  |  |
| `directionalFeather` | [`DirectionalFeather`](#directionalfeather) |  |  |  |

### `ObjectLiquid`

How a liquid page rule moves and resizes the item.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `resizeWidth` | boolean |  | required |  |
| `resizeHeight` | boolean |  | required |  |
| `pinTop` | boolean |  | required |  |
| `pinBottom` | boolean |  | required |  |
| `pinLeft` | boolean |  | required |  |
| `pinRight` | boolean |  | required |  |

### `OuterGlow`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `opacity` | number | fraction | required |  |
| `size` | number | points | required |  |
| `spread` | number | fraction | required | A fraction of `size`. |

### `PageExtras`

The page's other members.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `liquid` | one of `scale`, `reCenter`, `guideBased`, `objectBased` |  |  | The liquid page rule; left out when off. |
| `transition` | object: `kind`, `duration`, `horizontal` |  |  | A page transition for interactive export. |

`PageExtras.transition` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `blinds`, `box`, `comb`, `cover`, `dissolve`, `fade`, `push`, `split`, `uncover`, `wipe`, `zoomIn`, `zoomOut` |  | required |  |
| `duration` | integer (≥ 0) | milliseconds | required |  |
| `horizontal` | boolean |  | required |  |

### `ParaAlign`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `align` | one of `left`, `center`, `right`, `leftJustified`, `centerJustified`, `rightJustified`, `fullyJustified`, `towardsSpine`, `awayFromSpine` |  |  |  |
| `direction` | one of `leftToRight`, `rightToLeft` |  |  |  |
| `singleWordJustify` | one of `left`, `center`, `right`, `leftJustified`, `centerJustified`, `rightJustified`, `fullyJustified`, `towardsSpine`, `awayFromSpine` |  |  |  |

### `ParaAttrs`

Paragraph attributes set on the paragraph or in a style; an attribute not set is left out.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `align` | one of `left`, `center`, `right`, `leftJustified`, `centerJustified`, `rightJustified`, `fullyJustified`, `towardsSpine`, `awayFromSpine` |  |  |  |
| `direction` | one of `leftToRight`, `rightToLeft` |  |  |  |
| `leftIndent` | number | points |  |  |
| `rightIndent` | number | points |  |  |
| `firstLineIndent` | number | points |  |  |
| `lastLineIndent` | number | points |  |  |
| `spaceBefore` | number | points |  |  |
| `spaceAfter` | number | points |  |  |
| `dropCapLines` | integer (≥ 0) |  |  |  |
| `dropCapChars` | integer (≥ 0) |  |  |  |
| `nestedStyles` | array of [`NestedStyle`](#nestedstyle) |  |  |  |
| `grepStyles` | array of object: `style`, `pattern` |  |  |  |
| `nestedLineStyles` | array of object: `style`, `lines` |  |  |  |
| `gridAlign` | one of `none`, `allLines`, `firstLineOnly` |  |  |  |
| `composer` | one of `paragraph`, `singleLine` |  |  |  |
| `hyphenate` | boolean |  |  |  |
| `hyphMinWord` | integer (≥ 0) |  |  |  |
| `hyphAfterFirst` | integer (≥ 0) |  |  |  |
| `hyphBeforeLast` | integer (≥ 0) |  |  |  |
| `hyphLimit` | integer (≥ 0) |  |  | 0 is unlimited. |
| `hyphZone` | number | points |  |  |
| `hyphCapitalized` | boolean |  |  |  |
| `hyphLastWord` | boolean |  |  |  |
| `hyphAcrossColumn` | boolean |  |  |  |
| `hyphWeight` | number | fraction |  | Better spacing (0) to fewer hyphens (1). |
| `wordSpaceMin` | number | fraction |  |  |
| `wordSpaceDesired` | number | fraction |  |  |
| `wordSpaceMax` | number | fraction |  |  |
| `letterSpaceMin` | number | fraction |  |  |
| `letterSpaceDesired` | number | fraction |  |  |
| `letterSpaceMax` | number | fraction |  |  |
| `glyphScaleMin` | number | fraction |  |  |
| `glyphScaleDesired` | number | fraction |  |  |
| `glyphScaleMax` | number | fraction |  |  |
| `autoLeading` | number | fraction |  | Automatic leading as a fraction of the size. |
| `singleWordJustify` | one of `left`, `center`, `right`, `leftJustified`, `centerJustified`, `rightJustified`, `fullyJustified`, `towardsSpine`, `awayFromSpine` |  |  |  |
| `kashidas` | boolean |  |  |  |
| `arabicJustification` | string |  |  |  |
| `paragraphKashidaWidth` | number |  |  | A kept kashida width setting. |
| `koreanCharBreaks` | boolean |  |  |  |
| `keepWithNext` | integer (≥ 0) |  |  | Lines. |
| `keepLinesTogether` | boolean |  |  |  |
| `keepAllLines` | boolean |  |  |  |
| `keepFirst` | integer (≥ 0) |  |  |  |
| `keepLast` | integer (≥ 0) |  |  |  |
| `startParagraph` | one of `anywhere`, `nextColumn`, `nextFrame`, `nextPage`, `nextOddPage`, `nextEvenPage` |  |  |  |
| `spanColumns` | object tagged by `kind`: `single`, `span`, `split` |  |  |  |
| `splitInsideGutter` | number | points |  |  |
| `splitOutsideGutter` | number | points |  |  |
| `ruleAbove` | [`Rule`](#rule) |  |  |  |
| `ruleBelow` | [`Rule`](#rule) |  |  |  |
| `tabs` | array of [`TabStop`](#tabstop) |  |  |  |
| `listType` | one of `none`, `bullets`, `numbers` |  |  |  |
| `listName` | string |  |  | A named list; empty for the story's own. |
| `startAt` | integer (≥ 0) |  |  |  |
| `bulletChar` | string |  |  |  |
| `numberStyle` | one of `arabic`, `upperRoman`, `lowerRoman`, `upperLetters`, `lowerLetters`, `arabicLeadingZero`, `arabicThreeDigits`, `arabicFourDigits`, `symbols` |  |  |  |
| `numberExpression` | string |  |  | The label: `^#` is the number. |
| `listSeparator` | string |  |  |  |
| `balanceRagged` | boolean |  |  |  |
| `opticalMargin` | boolean |  |  |  |
| `kinsoku` | [`Kinsoku`](#kinsoku) |  |  |  |
| `mojikumi` | string |  |  | A mojikumi table, by name. |
| `kinsokuType` | string |  |  |  |
| `kinsokuHang` | one of `none`, `regular`, `force` |  |  |  |
| `bunriKinshi` | boolean |  |  |  |
| `rensuuji` | boolean |  |  |  |
| `treatIdeographicSpaceAsSpace` | boolean |  |  |  |
| `shadingOn` | boolean |  |  |  |
| `shadingColor` | [`SwatchName`](#swatchname) |  |  |  |
| `shadingTint` | number | fraction |  |  |
| `shadingOffsets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |
| `borderOn` | boolean |  |  |  |
| `borderWeights` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |
| `borderColor` | [`SwatchName`](#swatchname) |  |  |  |
| `borderTint` | number | fraction |  |  |
| `borderOffsets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |

`ParaAttrs.grepStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The character style, by name. |
| `pattern` | string |  | required | A regular expression. |

`ParaAttrs.nestedLineStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The character style, by name. |
| `lines` | integer (≥ 0) |  | required |  |

`ParaAttrs.spanColumns` variants:

Told apart by `kind`:
- `single`: no further members
- `span`: `columns`: integer (≥ 0)
- `split`: `columns`: integer (≥ 0)

### `ParaCjk`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kinsoku` | [`Kinsoku`](#kinsoku) |  |  |  |
| `mojikumi` | string |  |  | A mojikumi table, by name. |
| `kinsokuType` | string |  |  |  |
| `kinsokuHang` | one of `none`, `regular`, `force` |  |  |  |
| `bunriKinshi` | boolean |  |  |  |
| `rensuuji` | boolean |  |  |  |
| `treatIdeographicSpaceAsSpace` | boolean |  |  |  |
| `koreanCharBreaks` | boolean |  |  |  |

### `ParaDecor`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `shadingOn` | boolean |  |  |  |
| `shadingColor` | [`SwatchName`](#swatchname) |  |  |  |
| `shadingTint` | number | fraction |  |  |
| `shadingOffsets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |
| `borderOn` | boolean |  |  |  |
| `borderWeights` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |
| `borderColor` | [`SwatchName`](#swatchname) |  |  |  |
| `borderTint` | number | fraction |  |  |
| `borderOffsets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  |  |  |
| `balanceRagged` | boolean |  |  |  |
| `opticalMargin` | boolean |  |  |  |

### `ParaDropCap`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `dropCapLines` | integer (≥ 0) |  |  |  |
| `dropCapChars` | integer (≥ 0) |  |  |  |

### `ParaHyphenation`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `hyphenate` | boolean |  |  |  |
| `hyphMinWord` | integer (≥ 0) |  |  |  |
| `hyphAfterFirst` | integer (≥ 0) |  |  |  |
| `hyphBeforeLast` | integer (≥ 0) |  |  |  |
| `hyphLimit` | integer (≥ 0) |  |  | 0 is unlimited. |
| `hyphZone` | number | points |  |  |
| `hyphCapitalized` | boolean |  |  |  |
| `hyphLastWord` | boolean |  |  |  |
| `hyphAcrossColumn` | boolean |  |  |  |
| `hyphWeight` | number | fraction |  | Better spacing (0) to fewer hyphens (1). |

### `ParaIndents`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `leftIndent` | number | points |  |  |
| `rightIndent` | number | points |  |  |
| `firstLineIndent` | number | points |  |  |
| `lastLineIndent` | number | points |  |  |

### `ParaJustification`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `wordSpaceMin` | number | fraction |  |  |
| `wordSpaceDesired` | number | fraction |  |  |
| `wordSpaceMax` | number | fraction |  |  |
| `letterSpaceMin` | number | fraction |  |  |
| `letterSpaceDesired` | number | fraction |  |  |
| `letterSpaceMax` | number | fraction |  |  |
| `glyphScaleMin` | number | fraction |  |  |
| `glyphScaleDesired` | number | fraction |  |  |
| `glyphScaleMax` | number | fraction |  |  |
| `composer` | one of `paragraph`, `singleLine` |  |  |  |
| `kashidas` | boolean |  |  |  |
| `arabicJustification` | string |  |  |  |
| `paragraphKashidaWidth` | number |  |  | A kept kashida width setting. |

### `ParaKeeps`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `keepWithNext` | integer (≥ 0) |  |  | Lines. |
| `keepLinesTogether` | boolean |  |  |  |
| `keepAllLines` | boolean |  |  |  |
| `keepFirst` | integer (≥ 0) |  |  |  |
| `keepLast` | integer (≥ 0) |  |  |  |
| `startParagraph` | one of `anywhere`, `nextColumn`, `nextFrame`, `nextPage`, `nextOddPage`, `nextEvenPage` |  |  |  |
| `spanColumns` | object tagged by `kind`: `single`, `span`, `split` |  |  |  |
| `splitInsideGutter` | number | points |  |  |
| `splitOutsideGutter` | number | points |  |  |

`ParaKeeps.spanColumns` variants:

Told apart by `kind`:
- `single`: no further members
- `span`: `columns`: integer (≥ 0)
- `split`: `columns`: integer (≥ 0)

### `ParaList`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `listType` | one of `none`, `bullets`, `numbers` |  |  |  |
| `listName` | string |  |  | A named list; empty for the story's own. |
| `startAt` | integer (≥ 0) |  |  |  |
| `bulletChar` | string |  |  |  |
| `numberStyle` | one of `arabic`, `upperRoman`, `lowerRoman`, `upperLetters`, `lowerLetters`, `arabicLeadingZero`, `arabicThreeDigits`, `arabicFourDigits`, `symbols` |  |  |  |
| `numberExpression` | string |  |  | The label: `^#` is the number. |
| `listSeparator` | string |  |  |  |

### `ParaNested`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `nestedStyles` | array of [`NestedStyle`](#nestedstyle) |  |  |  |
| `grepStyles` | array of object: `style`, `pattern` |  |  |  |
| `nestedLineStyles` | array of object: `style`, `lines` |  |  |  |

`ParaNested.grepStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The character style, by name. |
| `pattern` | string |  | required | A regular expression. |

`ParaNested.nestedLineStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The character style, by name. |
| `lines` | integer (≥ 0) |  | required |  |

### `ParaRules`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `ruleAbove` | [`Rule`](#rule) |  |  |  |
| `ruleBelow` | [`Rule`](#rule) |  |  |  |

### `ParaSpacing`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `spaceBefore` | number | points |  |  |
| `spaceAfter` | number | points |  |  |
| `autoLeading` | number | fraction |  | Automatic leading as a fraction of the size. |
| `gridAlign` | one of `none`, `allLines`, `firstLineOnly` |  |  |  |

### `ParaTabs`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `tabs` | array of [`TabStop`](#tabstop) |  |  |  |

### `PathAnchor`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `p` | [`Point`](#point) |  | required | The anchor point. |
| `in` | [`Point`](#point) |  |  | The incoming handle; left out where it sits on the anchor. |
| `out` | [`Point`](#point) |  |  | The outgoing handle; left out where it sits on the anchor. |
| `kind` | one of `corner`, `smooth` |  |  | A smooth anchor; left out for a corner. |

### `PathData`

An outline in the item's own space, in points.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `subpaths` | array of object: `anchors`, `closed` |  | required | The subpaths, each its anchors in order and whether it is closed. |

`PathData.subpaths[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `anchors` | array of [`PathAnchor`](#pathanchor) |  | required |  |
| `closed` | boolean |  | required |  |

### `Point`

A point, `[x, y]`, in points.

Value: [number, number].

### `Row`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `height` | number | points | required |  |
| `mode` | one of `atLeast`, `exactly` |  | required |  |
| `kind` | one of `header`, `body`, `footer` |  | required |  |

### `Rule`

A paragraph rule.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `width` | number | points | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `tint` | number | fraction | required |  |
| `columnWidth` | boolean |  | required |  |
| `offset` | number | points | required |  |
| `leftIndent` | number | points | required |  |
| `rightIndent` | number | points | required |  |

### `Satin`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `on` | boolean |  | required |  |
| `color` | [`SwatchName`](#swatchname) |  | required |  |
| `opacity` | number | fraction | required |  |
| `angle` | number | degrees | required | Clockwise from the right. |
| `distance` | number | points | required |  |
| `size` | number | points | required |  |
| `invert` | boolean |  | required |  |

### `SectionNumbering`

How the section numbers its pages.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `startNumber` | integer (≥ 0) |  |  |  |
| `style` | one of `arabic`, `upperRoman`, `lowerRoman`, `upperLetters`, `lowerLetters`, `arabicLeadingZero`, `arabicThreeDigits`, `arabicFourDigits`, `symbols` |  | required |  |
| `prefix` | string |  |  |  |
| `marker` | string |  |  |  |
| `includePrefix` | boolean |  | required |  |

### `Setup`

The document setup.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `intent` | one of `print`, `web`, `mobile` |  | required |  |
| `pageWidth` | number | points | required |  |
| `pageHeight` | number | points | required |  |
| `facingPages` | boolean |  | required |  |
| `rightToLeftBinding` | boolean |  |  |  |
| `primaryTextFrame` | boolean |  | required |  |
| `bleed` | [`Margins`](#margins) |  | required |  |
| `slug` | [`Margins`](#margins) |  | required |  |
| `horizontalUnits` | one of `points`, `picas`, `inches`, `inchesDecimal`, `millimeters`, `centimeters`, `ciceros`, `agates`, `pixels`, `q`, `ha` |  | required | The unit the editor shows. |
| `verticalUnits` | one of `points`, `picas`, `inches`, `inchesDecimal`, `millimeters`, `centimeters`, `ciceros`, `agates`, `pixels`, `q`, `ha` |  | required |  |
| `baselineGrid` | object: `start`, `increment`, `relativeTo`, `color`, `viewThreshold` |  | required |  |
| `grid` | object: `horizontal`, `vertical`, `subdivisions`, `color`, `inBack` |  | required |  |
| `pasteboard` | object: `horizontal`, `vertical` |  | required | The pasteboard around the spreads. |
| `marginColor` | [`DisplayColor`](#displaycolor) |  | required |  |
| `columnColor` | [`DisplayColor`](#displaycolor) |  | required |  |
| `bleedColor` | [`DisplayColor`](#displaycolor) |  | required |  |
| `slugColor` | [`DisplayColor`](#displaycolor) |  | required |  |
| `keyboardIncrement` | number | points | required |  |
| `lists` | array of object: `name`, `continueAcrossStories` |  |  | Named lists. |
| `primaryStory` | string |  |  | The story of the primary text frames, by its object id. |
| `chapterNumber` | integer (≥ 0) |  | required |  |
| `globalLight` | number | degrees | required | The document's light angle for effects, clockwise from the right. |
| `advancedType` | object: `superscriptSize`, `superscriptPosition`, `subscriptSize`, `subscriptPosition` |  | required |  |
| `blendSpace` | one of `cmyk`, `rgb` |  | required |  |
| `overprintBlack` | boolean |  | required |  |
| `trackChanges` | boolean |  | required |  |
| `glyphFallback` | boolean |  | required |  |

`Setup.baselineGrid` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | points | required |  |
| `increment` | number | points | required |  |
| `relativeTo` | one of `topOfPage`, `topMargin` |  | required |  |
| `color` | [`DisplayColor`](#displaycolor) |  | required |  |
| `viewThreshold` | number | fraction | required | The zoom below which the grid is hidden. |

`Setup.grid` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `horizontal` | number | points | required |  |
| `vertical` | number | points | required |  |
| `subdivisions` | integer (≥ 0) |  | required |  |
| `color` | [`DisplayColor`](#displaycolor) |  | required |  |
| `inBack` | boolean |  | required |  |

`Setup.pasteboard` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `horizontal` | number | points | required |  |
| `vertical` | number | points | required |  |

`Setup.lists[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `continueAcrossStories` | boolean |  | required |  |

`Setup.advancedType` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `superscriptSize` | number | fraction | required | A fraction of the font size. |
| `superscriptPosition` | number | fraction | required | A fraction of the font size. |
| `subscriptSize` | number | fraction | required | A fraction of the font size. |
| `subscriptPosition` | number | fraction | required | A fraction of the font size. |

### `SideFlags`

A flag for each side; a side left out is false.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | boolean |  |  |  |
| `left` | boolean |  |  |  |
| `bottom` | boolean |  |  |  |
| `right` | boolean |  |  |  |

### `SidePriorities`

Each edge's priority where strokes meet; a side left out is 0.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | integer |  |  |  |
| `left` | integer |  |  |  |
| `bottom` | integer |  |  |  |
| `right` | integer |  |  |  |

### `Size`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points | required |  |
| `height` | number | points | required |  |

### `StoryData`

A story kept as data inside a value (a cell's, a footnote's), in the engine's form.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The story's engine number. |
| `text` | string |  |  | The text; left out where the `text` field holds it. |
| `paragraphs` | array of object: `style`, `paragraph`, `chars`, `table` |  |  | One format per paragraph; left out where the `text` field holds them. |
| `chars` | array of object: `len`, `style`, `over` |  |  | Character runs; left out where the `text` field holds them. |
| `revision` | integer (≥ 0) |  |  | The engine's revision counter. |
| `frames` | array of integer (≥ 0) |  | required | The frames the story flows through, by engine number. |
| `direction` | one of `leftToRight`, `rightToLeft` |  | required |  |
| `vertical` | boolean |  |  |  |
| `tables` | object of [`TableData`](#tabledata) |  |  | The story's tables, by number. |
| `notes` | array of [`Footnote`](#footnote) |  |  |  |
| `endnotes` | array of [`Footnote`](#footnote) |  |  |  |
| `anchors` | array of object: `id`, `name` |  |  | Text anchors. |
| `xrefs` | array of object: `target`, `format` |  |  | Cross-references. |
| `indexRefs` | array of [`IndexRef`](#indexref) |  |  |  |
| `objects` | array of object: `item`, `position` |  |  | Anchored objects. |
| `editorial` | array of object: `id`, `author`, `text` |  |  | Editorial notes. |
| `link` | object: `story`, `revision` |  |  |  |

`StoryData.paragraphs[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The paragraph style, by name. |
| `paragraph` | [`ParaAttrs`](#paraattrs) |  |  |  |
| `chars` | [`CharAttrs`](#charattrs) |  |  |  |
| `table` | integer (≥ 0) |  |  | The table anchored at the paragraph, by its number. |

`StoryData.chars[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `len` | integer (≥ 0) |  | required | In bytes of UTF-8. |
| `style` | string |  | required | The character style, by name. |
| `over` | [`CharAttrs`](#charattrs) |  |  |  |

`StoryData.tables` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | [`TableData`](#tabledata) |  | required |  |

`StoryData.anchors[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required |  |
| `name` | string |  | required |  |

`StoryData.xrefs[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `target` | integer (≥ 0) |  | required | The text anchor, by number. |
| `format` | string |  | required | The cross-reference format, by name. |

`StoryData.objects[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `item` | [`EngineItem`](#engineitem) |  | required |  |
| `position` | [`AnchorPosition`](#anchorposition) |  | required |  |

`StoryData.editorial[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required |  |
| `author` | string |  | required |  |
| `text` | string |  | required |  |

`StoryData.link` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `story` | integer (≥ 0) |  | required |  |
| `revision` | integer (≥ 0) |  | required |  |

### `StoryOptions`

A story's options.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `direction` | one of `leftToRight`, `rightToLeft` |  | required |  |
| `vertical` | boolean |  |  |  |
| `link` | object: `story`, `revision` |  |  | A linked story. |

`StoryOptions.link` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `story` | string |  | required |  |
| `revision` | integer (≥ 0) |  | required |  |

### `StrokeAttrsSides`

The stroke attributes a style sets on each side.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `top` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |
| `left` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |
| `bottom` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |
| `right` | [`CellStrokeAttrs`](#cellstrokeattrs) |  |  |  |

### `StrokeType`

The kind of line a stroke draws.

Value: object tagged by `kind`: `solid`, `dotted`, `thickThin`, `thinThick`, `thinThin`, `thickThick`, `thinThickThin`, `thickThinThick`, `wavy`, `hashed`, `dashed`, `stripes` and 1 more.

Told apart by `kind`:

- `solid`: no further members
- `dotted`: no further members
- `thickThin`: no further members
- `thinThick`: no further members
- `thinThin`: no further members
- `thickThick`: no further members
- `thinThickThin`: no further members
- `thickThinThick`: no further members
- `wavy`: no further members
- `hashed`: no further members
- `dashed`: `pattern`: array of number
- `stripes`: `bands`: array of object: `start`, `width`
- `style`: `name`: string

`StrokeType.bands[]` members (variant `stripes`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | fraction | required |  |
| `width` | number | fraction | required |  |

### `StyleFill`

Paragraph, character and cell styles: a swatch; object styles: a fill.

Value: string, or object: `ref`, `name`, `swatch`, `tint`, `gradientAngle`, `gradientVector`, `overprint`.

### `StyleRef`

A style: its object id, or the name it had where no style of the family has it.

Value: string, or object: `name`.

### `StyleStroke`

Paragraph and character styles: a swatch; object styles: a stroke; cell styles: the stroke of all four edges.

Value: string, or object: `ref`, `name`, `swatch`, `tint`, `width`, `type`, `align`, `cap` and 10 more.

### `SwatchFill`

An item's fill.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `swatch` | [`SwatchName`](#swatchname) |  | required |  |
| `tint` | number | fraction | required |  |
| `gradientAngle` | number | degrees |  | The angle of a gradient swatch, clockwise from the right; left out to fit the item. |
| `gradientVector` | object: `from`, `to` |  |  | A gradient's start and end point (a radial one's centre and radius point) in the item's space. |
| `overprint` | boolean |  | required |  |

`SwatchFill.gradientVector` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `from` | [`Point`](#point) |  | required |  |
| `to` | [`Point`](#point) |  | required |  |

### `SwatchName`

A colour named by its swatch: the swatch's object id with the name it had when written, or a bare name where no swatch of the document has it (`[None]`, a swatch that is gone).

Value: string, or object: `ref`, `name`.

### `SwatchStroke`

An item's stroke.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `swatch` | [`SwatchName`](#swatchname) |  | required |  |
| `tint` | number | fraction | required |  |
| `width` | number | points | required |  |
| `type` | [`StrokeType`](#stroketype) |  | required |  |
| `align` | one of `center`, `inside`, `outside` |  | required |  |
| `cap` | one of `flat`, `round`, `square` |  | required |  |
| `join` | one of `miter`, `round`, `bevel` |  | required |  |
| `miterLimit` | number |  | required | The miter limit, a multiple of the weight. |
| `start` | one of `none`, `simpleWide`, `simple`, `triangle`, `triangleWide`, `barbed`, `curved`, `circle`, `circleSolid`, `square`, `squareSolid`, `bar` |  | required |  |
| `end` | one of `none`, `simpleWide`, `simple`, `triangle`, `triangleWide`, `barbed`, `curved`, `circle`, `circleSolid`, `square`, `squareSolid`, `bar` |  | required |  |
| `gapSwatch` | string |  | required | The swatch painting the gaps of a dashed or striped stroke, by name. |
| `gapTint` | number | fraction | required |  |
| `overprint` | boolean |  | required |  |
| `gapOverprint` | boolean |  |  |  |

### `SwatchValue`

What a swatch paints.

Value: object tagged by `kind`: `none`, `paper`, `registration`, `color`, `tint`, `gradient`.

Told apart by `kind`:

- `none`: no further members
- `paper`: `color`: [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)
- `registration`: no further members
- `color`: `color`: [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor); `colorType`: one of `process`, `spot`
- `tint`: `base`: [`SwatchName`](#swatchname); `tint`: number
- `gradient`: `gradient`: [`InkGradient`](#inkgradient)

### `TabStop`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `position` | number | points | required |  |
| `align` | one of `left`, `center`, `right`, `char` |  | required |  |
| `leader` | string |  |  |  |
| `alignOn` | string |  |  |  |

### `TableData`

A table kept as data, in the engine's form.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The table's number in its story. |
| `rows` | array of [`Row`](#row) |  | required |  |
| `columns` | array of [`Column`](#column) |  | required |  |
| `cells` | array of [`CellData`](#celldata) |  | required | Row by row. |
| `options` | [`TableOptions`](#tableoptions) |  | required |  |
| `style` | string |  |  | The table style, by name. |

### `TableExtras`

A table's options.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `direction` | one of `leftToRight`, `rightToLeft` |  | required |  |
| `border` | [`CellStroke`](#cellstroke) |  | required |  |
| `borders` | [`CellStrokeSides`](#cellstrokesides) |  |  | Borders of their own; a side left out takes `border`. |
| `spaceBefore` | number | points | required |  |
| `spaceAfter` | number | points | required |  |
| `repeatHeader` | boolean |  | required |  |
| `repeatFooter` | boolean |  | required |  |
| `alternateRows` | [`AltFills`](#altfills) |  |  |  |
| `alternateColumns` | [`AltFills`](#altfills) |  |  |  |
| `rowStrokes` | [`AltStrokes`](#altstrokes) |  |  |  |
| `columnStrokes` | [`AltStrokes`](#altstrokes) |  |  |  |
| `styleName` | string |  |  | A table style no object of the document has, by name. |

### `TableOptions`

A table's options.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `direction` | one of `leftToRight`, `rightToLeft` |  | required |  |
| `border` | [`CellStroke`](#cellstroke) |  | required |  |
| `borders` | [`CellStrokeSides`](#cellstrokesides) |  |  | Borders of their own; a side left out takes `border`. |
| `spaceBefore` | number | points | required |  |
| `spaceAfter` | number | points | required |  |
| `repeatHeader` | boolean |  | required |  |
| `repeatFooter` | boolean |  | required |  |
| `alternateRows` | [`AltFills`](#altfills) |  |  |  |
| `alternateColumns` | [`AltFills`](#altfills) |  |  |  |
| `rowStrokes` | [`AltStrokes`](#altstrokes) |  |  |  |
| `columnStrokes` | [`AltStrokes`](#altstrokes) |  |  |  |

### `TextFrameOptions`

A text frame's options.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `columns` | integer (≥ 0) |  | required |  |
| `columnsKind` | one of `fixedNumber`, `fixedWidth`, `flexibleWidth` |  | required |  |
| `gutter` | number | points | required |  |
| `columnWidth` | number | points | required |  |
| `balanceColumns` | boolean |  | required |  |
| `inset` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |
| `verticalJustification` | one of `top`, `center`, `bottom`, `justify` |  | required |  |
| `vjParagraphSpacingLimit` | number | points | required |  |
| `firstBaseline` | one of `ascent`, `capHeight`, `leading`, `xHeight`, `fixed` |  | required |  |
| `firstBaselineMin` | number | points | required |  |
| `ignoreWrap` | boolean |  | required |  |
| `autoSize` | one of `off`, `heightOnly`, `widthOnly`, `heightAndWidth`, `heightAndWidthProportionally` |  | required |  |
| `autoSizeRef` | integer (≥ 0) |  | required | The reference point that stays put, 0 to 8 row by row (4 the centre). |
| `columnRule` | boolean |  | required |  |
| `columnRuleStrokeWidth` | number | points | required |  |
| `columnRuleColor` | [`SwatchName`](#swatchname) |  | required |  |
| `columnRuleTint` | number | fraction | required |  |
| `columnRuleOffset` | number | points | required |  |
| `columnRuleTopInset` | number | points | required |  |
| `columnRuleBottomInset` | number | points | required |  |
| `baselineGrid` | object: `start`, `increment` |  |  | The frame's own baseline grid. |
| `path` | object: `start`, `flip`, `align` |  |  | Type on a path. |

`TextFrameOptions.baselineGrid` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | points | required |  |
| `increment` | number | points | required |  |

`TextFrameOptions.path` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | number | points | required | Where the text starts along the path. |
| `flip` | boolean |  | required |  |
| `align` | one of `baseline`, `ascender`, `descender`, `center` |  | required |  |

### `TextVariableValue`

What a text variable shows.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `before` | string |  |  | Text before. |
| `after` | string |  |  | Text after. |

Told apart by `kind`:

- `custom`: `text`: string
- `lastPageNumber`: `section`: boolean
- `chapterNumber`: no further members
- `fileName`: `extension`: boolean
- `creationDate`: `format`: string
- `modificationDate`: `format`: string
- `outputDate`: `format`: string
- `runningHeader`: `style`: string; `use`: one of `firstOnPage`, `lastOnPage`; `character`: boolean

### `TextWrap`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | one of `none`, `boundingBox`, `contour`, `jumpObject`, `jumpToNextColumn` |  | required |  |
| `offsets` | [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides) |  | required |  |
| `invert` | boolean |  | required |  |
| `side` | one of `bothSides`, `rightSide`, `leftSide`, `towardsSpine`, `awayFromSpine`, `largestArea` |  | required |  |

### `XrefFormatValue`

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `definition` | string |  | required | The format, with its building blocks (`<pageNum />`). |

## Shared types

The shared types this format stores, defined in kition-sdk:

- [`kdm.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`kdm.CommentMentions`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentmentions)
- [`office.Sides`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officesides)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

A `content.json` with one page holding one rectangle. A real file also holds the document's
swatches, styles, text variables, cross-reference formats, settings and a section;
a layout read without them takes none (no swatch: the fill below names `[Black]` by name).

```json
{
  "kdm": 1,
  "kit": "kit.layout",
  "docId": "01a248c2-885f-7321-bb3f-0c308af09c7c",
  "schemaVersion": 1,
  "objects": {
    "layout": {
      "$type": "Layout",
      "title": "Flyer",
      "setup": {
        "intent": "print", "pageWidth": 612, "pageHeight": 792, "facingPages": false,
        "primaryTextFrame": false, "bleed": {"top": 0, "bottom": 0, "inside": 0, "outside": 0},
        "slug": {"top": 0, "bottom": 0, "inside": 0, "outside": 0}, "horizontalUnits": "picas",
        "verticalUnits": "picas",
        "baselineGrid": {"color": "#8CCDE6", "increment": 12, "relativeTo": "topOfPage", "start": 36, "viewThreshold": 0.75},
        "grid": {"color": "#C8C8C8", "horizontal": 72, "inBack": true, "subdivisions": 8, "vertical": 72},
        "pasteboard": {"horizontal": 72, "vertical": 72}, "marginColor": "#FF38FF", "columnColor": "#A628FF",
        "bleedColor": "#FF4867", "slugColor": "#64BCDD", "keyboardIncrement": 1,
        "chapterNumber": 1, "globalLight": -120,
        "advancedType": {"subscriptPosition": 0.333, "subscriptSize": 0.583, "superscriptPosition": 0.333, "superscriptSize": 0.583},
        "blendSpace": "cmyk", "overprintBlack": true, "trackChanges": false, "glyphFallback": true
      },
      "layers": ["01a248c2-8861-71b8-a242-cd4d20adeb9a"],
      "spreads": ["01a248c2-8862-7709-b187-6a131b3bc55b"],
      "items": [[0, "01a248c2-8878-73c4-972a-c5c9c3dbc54e"]]
    },
    "01a248c2-8861-71b8-a242-cd4d20adeb9a": { "$type": "Layer", "number": 1, "name": "Layer 1", "color": "#2B9BFF" },
    "01a248c2-8862-7709-b187-6a131b3bc55b": { "$type": "Spread", "number": 2, "pages": ["01a248c2-8862-7709-b187-6a148ad53858"] },
    "01a248c2-8862-7709-b187-6a148ad53858": {
      "$type": "Page",
      "number": 3,
      "size": { "width": 612, "height": 792 },
      "margins": { "top": 36, "bottom": 36, "inside": 36, "outside": 36 },
      "columns": { "count": 1, "gutter": 12 }
    },
    "01a248c2-8878-73c4-972a-c5c9c3dbc54e": {
      "$type": "Item",
      "number": 4,
      "shape": "rectangle",
      "content": "unassigned",
      "spread": "01a248c2-8862-7709-b187-6a131b3bc55b",
      "layer": "01a248c2-8861-71b8-a242-cd4d20adeb9a",
      "xf": { "a": 1, "b": 0, "c": 0, "d": 1, "e": 72, "f": 72 },
      "path": { "subpaths": [{ "anchors": [{ "p": [0, 0] }, { "p": [200, 0] }, { "p": [200, 100] }, { "p": [0, 100] }], "closed": true }] },
      "fill": { "swatch": "[Black]", "tint": 0.2, "overprint": false }
    }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the KDM version, the kit, the document's id (the one
  `meta.json` names) and its minimum schema version.
- `objects`: every object by its id; `layout` is the root. Its `layers`, `spreads` (and `parents`,
  the parent spreads) list their objects in order; `items` is the tree of every item, each pair its
  depth and the item, top-level items first in their stacking order.
- `setup`: the document setup, every member written: the intent, the default page size, the
  bleed and slug (`top`, `bottom`, `inside`, `outside`), the units the editor shows, the baseline and
  document grids, the guide colours (`[red, green, blue]`), the light angle for effects, and the
  superscript and subscript size and position (percentages).
- The layer: its name and highlight colour (`[red, green, blue]`, 0 to 255); `number` is the id the
  kit's tools give it.
- The spread lists its pages; the page has its size, margins and columns in points.
- The item: what it is (`shape`, `content`: a frame that holds nothing), the spread and layer it is
  on, `xf` placing its own space 72 points from the spread's top-left corner, its outline in its
  own space, and its fill: 20% of the swatch `[Black]`, named by name because the file has no
  swatch objects. Its tool id is `item:4`.
