# UI and interaction parity

Tools, handles, snapping, nudging, modifiers, panels, menus and feel, against InDesign.
Overall numbers:
[target-app-parity.md](target-app-parity.md).

## The editor

The kit's own editor is `web/`, a React app on kition-sdk's `@kition/sdk/editor` that a host shows
in an iframe. It has:

- menu tabs (File, Edit, Layout, Type, Object, Table, View, Window, Help) built from the engine's
  commands and their menu paths, plus a Home tab;
- a tool rail with the engine's tools, which run in the engine (`crates/engine/tools`); the Hand
  and Zoom tools are the host's;
- rulers along the canvas (drag from a ruler to add a guide);
- a side panel with Pages, Layers, Swatches, Styles, Properties, Links and Sizes sections;
- Document Setup, Export and Starter Layouts dialogs;
- typed text through kit-editor's hidden text field, in which input methods compose.

The canvas suppresses the browser's context menu; there are no canvas context menus. The rows
below are the engine's tool behaviour, which the editor and the headless kit share.

## Checklist

**✓** like InDesign · **~** present, differs or unreliable · **✗** missing.

| Area | InDesign | Kition Layout | Status | Evidence |
|---|---|---|---|---|
| Selection tool: click, marquee, move, Alt-duplicate, resize handles, rotate from corners | ✓ | ✓ | ✓ | |
| Direct Selection, Pen family, Pencil, Scissors | ✓ | ✓ | ~ | moving reference point "0" fails |
| Smart guides, snapping to guides/grid/baseline | ✓ | ✓ (2,049-line `snap.rs`) | ~ | no vertical smart spacing between two rectangles |
| Nudging with arrows, Shift ×10 | ✓ | ✓ | ✓ | |
| Gridify while drawing, Gap tool, Live Distribute | ✓ | ✓ | ✓ | |
| Type tool: caret, selection, double/triple click, drag-and-drop text | ✓ | ✓ | ~ | formatting set at a caret is discarded |
| Threading: click out port, load text cursor, click frame | ✓ | ✓ out/in port click, loaded cursor (click a frame, drag one, click empty space; Alt keeps it loaded; Escape), double-click a port to unthread, `frame.thread` / `frame.unthread` | ~ | Shift-click autoflow and View › Extras › Show Text Threads; unthreading by clicking the previous or next frame with the loaded cursor is missing |
| Undo granularity (a drag = one step) | ✓ | ✓ (Begin/Preview/Commit) | ✓ | |

Not in the engine's tools: live corners and the content grabber.
