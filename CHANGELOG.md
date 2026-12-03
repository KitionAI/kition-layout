# Changelog

## Unreleased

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
