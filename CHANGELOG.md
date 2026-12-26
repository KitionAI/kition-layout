# Changelog

## Unreleased

- A file placed into a frame no longer takes the place of what is there. A picture dropped on a frame
  that holds text goes beside it, and an agent's `file.place` of one is refused with the frame's id and
  what to do. Text placed into a text frame goes in after its text, into the frame or box the call names
  before the insertion point and the selection. `file.place` refuses layout files (`.idml`, `.klayout`),
  a group, and text for a frame that holds a picture.
- Save as Kition Layout from an IDML package keeps the pictures: they are in the new file. They were in
  the editor's memory alone, and the layout came up without them the next time. The save stops and names
  a picture whose bytes are not at hand.
- An export waits up to 20 seconds for the pictures the layout uses and names those it leaves out, in
  every format: in a notice, in `warnings`, and in the note an agent reads. The file had an empty place
  and nothing said so.
- A section stays at its page when pages are inserted, deleted or moved. It kept its page number, so the
  pages after a deleted one were numbered wrongly.
- After an edit the document could not hold, a layout stays the same document: its id, its comments and
  what its file held. It became a new document without comments.
- A swatch, style or layer renamed or deleted is followed wherever it is named: effects, paragraph rules
  and borders, tables, notes, objects anchored in text, the contents, running headers, footnote and
  endnote options, export tags, colour groups and inks. `swatch.delete` without `replaceWith` leaves its
  uses with `[None]`, as described; they kept the name of a swatch that was gone.
- Deleting a paragraph style that is not there, or replacing a style by itself or by one that is not
  there, is refused, and so are deleting a layer that is not there and a new parent page with a prefix
  that is taken.
- An IDML package with a percent sign in a picture's name opens (it could stop the engine), and an
  embedded picture keeps its name. IDML and Word files that unpack to too much, nest without end or hold
  a table of more than 500,000 cells are refused with the reason.

## 0.2.2026122601

- The editor reads only the fonts a layout is set in, when it opens it, and offers and uses the fonts installed on the computer where the host lends them. It read 5 font files (5.7 MB) for every layout and held 13 more (4.3 MB) in its engine.
- A host's steps through the tools (`origin: "system"`) take the parameters and ids `layout_commands` lists, on a file that is open too, and answer the same ids. The kit read them as its editor's own calls and refused what the guide shows, such as `frame.add`.
- The summary of a layout says what is in it (`8 pages, 612 × 792 pt, 21 items`, or `empty`). It named the pages and their size alone.

## 0.2.10

- A picture an agent placed is there the next time the layout is opened: the headless kit has no
  host that keeps placed files, so the `.klayout` it saves carries them (`assets/<sha256>`), a layout
  opened from such a file saves as one again, and an agent's draft travels with its pictures.
  Before, the file only named them, and the page came out blank after a restart.
- `layout_create` without a `size` makes a Letter page (612 × 792 pt), as New does in the host. It
  made one of 1920 × 1080 pt (27 × 15 inches).
- `layout_check` reports a placed file whose bytes are neither in the layout's file nor at hand
  (`layout.missing-link`) when an agent checks it with no editor open.
- `comment.add` takes the ids the tools answer in its `anchor` (`shape:7`, `story:8`, `page:3`), as
  `comment.list` gives them back. It refused every one of them, so an agent could not comment on a
  frame. A story named without `field` and `range` is refused saying that it takes them.
- Korean text shows in the editor and in what an agent draws: the package carries Nanum Gothic (2 MB),
  loaded only once a layout has text the other fonts cannot draw. Every syllable was a box. Chinese and
  Japanese text looks as before.
- An agent's edit with `basis` on a layout open in the editor runs, and is held against what others
  changed since, as on one that is not open. It was refused as an internal error or not compared: the
  editor's engine took and named objects by bare numbers, not by the tools' ids (`shape:7`).
- An agent's write on an object that holds many others is checked against all of them; the check read
  200 and took the rest as untouched.
- A layout opened again on a busy machine shows the view you left. It could open fitted to the window
  instead, and that view was then kept.
- `kit.json` claims conformance level `agent-ready`; the headless tests run the shared check.
- A `.klayout` whose `content.json` holds a host's snapshot (the content with its `version`) is
  refused as `damaged`; it was taken for the file's content.
- A layout is read in the current stored form only: colours as `{kind, ...}`, `paraStyle`,
  `paras`/`para`/`rev`, `altRows`/`altCols`, a fingerprint's `mtime`, the form field kinds
  `textField`/`checkBox`, a check box's text value, options as strings and a live caption's
  `template` are no longer read; such a file is refused.
- A gradient stop's place is stored as `position` (it was `offset`) and manual kerning's value as
  `amount` (it was `value`), also in `text.char`'s `kerning`: the forms of the shared types. A file
  with the earlier names is refused.
- A stroke's cap is stored, taken and read as `flat`, `round` or `square`, the shared types' words
  (it was `butt`, `round`, `projecting`); a file with the earlier words is refused.
  `object.stroke` refuses any other cap word instead of ignoring it.
- The schema names a comment thread's `anchor` (`kdm.CommentAnchor`) and an item's `opacity` unit.
- Help › Sample Document always asks before the sample takes the document's place. A moment after an
  edit, when the editor had saved it, the sample replaced the layout and its undo history unasked.
- The line the tools say about an open layout is its pages and their size ("2 pages, 792 × 612 pt");
  it was the size of the canvas with the pasteboard.
- What a refused command names instead is a thing to use, or "nothing" with the reason, and only
  commands an agent is offered: `edit.replace` names `story.replaceRange`.
- `story.replaceRange` no longer describes its required `range` as one that can be left out, and the
  comment commands and `font.replace` list the members they require as required.
- `layout_check` and `layout_inspect` list a stored value the schema does not allow as the warning
  `layout.invalid-value`, with its object, what is stored and what is expected; the file still opens
  and saves the same bytes. A tool call with an argument the tool does not have is refused.

## 0.2.9

## 0.2.8

- Comments follow the one permission rule by the person's role (KitCommon CM-C12): the editor sets
  the role (`setCommentRole`); one who may edit deletes and moves any comment or thread, one who may
  only comment only their own comments and a thread whose every comment is theirs, one who may only
  view changes nothing. `comment.move` and `comment.delete` take `author` like `comment.edit`.
- A comment keeps the people its text mentions (`mentions`, `kdm.CommentMentions`, KitCommon
  CM-C13): `comment.add`, `comment.reply` and `comment.edit` take and check them, `comment.list`
  gives them back, and the `Comment` type declares the field.
- The engine reconciles the comments part the host stored (`reconcileComments`, Kit UI protocol
  UI-R8): a `.klayout` holds its comments, so the part is a mirror and only gives back the authors'
  and mentioned people's user ids, by comment id, as one `system` change labelled `comments`.

## 0.2.7

- Changes since 0.2.6.

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- Comment navigation resolves the current anchor and cycles through open threads with a surviving location.
- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- A placed file is stored as the shared asset reference (`asset`, `kition-asset:<sha256>`, with
  `mime`, `name` and `size`) beside its pixel size, page and link, in the `.klayout` file, changes
  and the engine's own snapshot; the `.klayout` file is read and written by kition-sdk's shared
  document container, which writes the same bytes as before.
- An IDML package opens as an import: File › Save as Kition Layout writes a `.klayout` beside it,
  which opens in the same tab. Fonts a layout uses that this computer lacks are named when it opens.
- The page and the camera the person left are kept by the host (view state) and come back when
  the layout opens again; never in the file.
- Comments: threads on items or on a point of a page (`comment.list`, `comment.add`,
  `comment.reply`, `comment.edit`, `comment.resolve`, `comment.move`, `comment.delete`), with the
  frame's comments button and panel and pins on the canvas; each write is one undo step and is
  saved with the layout. Editorial notes (`note.*`) stay in the text and are not comments.
- Placed files (images, PDF, PSD, TIFF, EPS) are references to the host's assets
  (`kition-asset:<sha256>` with type, size, name, pixel size, page and link): a `.klayout` file
  holds no `blobs/` entries any more (a file with one is refused as damaged), and changes, replicas
  and blob bundles carry no bytes. The editor keeps placed files in the host's store and hands the
  engine the bytes it lacks (`wantedAssets`, `addAsset`); a host without the store takes no placed
  file.
- Live editing: the leases an edit takes are planned by running it on a copy of the document
  (`collaborationScopes`), so table structure, story options, conditions, text variables,
  cross-reference formats, hyperlinks and the document's settings are coordinated too. Every
  frame, shape, line and pencil tool takes the order of the spread it draws on. A drag's release, a
  dialog's OK and a kept preview first reconfirm their leases; a lease lost meanwhile drops the
  edit and tells the person. An edit whose leases cannot be planned is refused, and a host that
  cannot be reached is named as such.
- The frame follows the redesign: an edit saves itself (the top bar says Saved); every tool on the
  rail and in its flyouts has its own icon (Selection and Direct Selection, Pen and Pencil, the
  frame tools and the shape tools no longer look alike); every menu row has an icon, and a menu's
  submenus differ; File's own New… is New Layout…. On the canvas the page casts a soft shadow on
  every side, and margin and column guides in the default colours are a quiet grey.
- Layout opens in Menus. Home keeps the drawing tools on the rail, and Classic keeps its full ribbon.
- Layout follows KitCommon 1.0, the actions every kit shares. File › Export… and the top bar's export
  button open the shared export dialog; one command, `file.export`, writes every format (its
  parameters say which formats they apply to). `file.saveACopy` is `file.saveCopy`. Find… and
  Replace… are the frame's find bar (`edit.find` and `edit.replace` take `text`, `replacement`,
  `matchCase`, `all`, `backward` and answer `{count, current}`) with GREP and the scope; Replace
  keeps the changed text selected for review (`edit.replace` takes `stay`), and the next Find or Replace
  goes on after it. File › Properties… shows the layout's facts and its title. The status bar's
  zoom is the shared zoom control.

## 0.1.0

- First public version.
