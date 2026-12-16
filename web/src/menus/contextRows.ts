/**
 * The right-click menus: what each place offers, as catalog commands
 * (engine ids and variant rows such as `transform.rotate|cw90`, run through the dialog host so a
 * row that asks opens its dialog) and the editor's own `kit:` actions (fit the page, show the
 * rulers). Pure, so it is tested in Node; `ContextMenus.tsx` draws them.
 */

/** The units a ruler's menu offers: points, picas, inches, millimetres, centimetres, pixels. */
export const RULER_UNITS = ['pt', 'pc', 'in', 'mm', 'cm', 'px'] as const

/** Where the person right-clicked. */
export type Spot =
  | { kind: 'object'; textFrame: boolean; image: boolean; group: boolean; count: number }
  | { kind: 'text' }
  | { kind: 'canvas'; at?: { x: number; y: number } }
  | { kind: 'ruler'; spread: number }
  | { kind: 'page'; page: number; parent?: string | null; pages?: number[] }
  | { kind: 'parent'; parent: string }
  | { kind: 'layer'; layer: number }

/** One row: a command (with values of its own), or a separator. */
export type ContextRow = { id: string; params?: Record<string, unknown> } | '-'

const row = (id: string, params?: Record<string, unknown>): ContextRow => (params ? { id, params } : { id })
export const CLIPBOARD_COMMANDS = ['edit.cut', 'edit.copy', 'edit.paste', 'edit.delete'] as const
const rows = (...ids: string[]): ContextRow[] => ids.map((id) => (id === '-' ? '-' : row(id)))

/** The editor's own rows that open its dialogs: the row, its label, the dialog. */
export const OWN_DIALOG_ROWS: Readonly<Record<string, { label: string; dialog: 'effects' | 'layerOptions' }>> = {
  'kit:object.effects': { label: 'Effects…', dialog: 'effects' },
  'kit:layer.options': { label: 'Layer Options…', dialog: 'layerOptions' },
}

/** A parent's rows: its options, a copy of it, and deleting it (each asks first but the copy). */
function parentRows(parent: string): ContextRow[] {
  return [row('layout.parents.set', { parent }), row('layout.parents.duplicate', { parent }), row('layout.parents.delete', { parent })]
}

/** The comment commands a person who may only view has: the threads are read and shown. */
const COMMENT_READS = ['comment.list', 'comment.goto', 'comment.next', 'comment.previous']
/** And a person who may only comment (H9): they also write threads. */
const COMMENT_WRITES = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete']

/**
 * Common to the viewer menus, the palette and keyboard routing: what a read-only document offers.
 * `commenting`: the person may comment on it (a read-only document with comments allowed), and
 * selects text to comment on (`text.select`).
 */
export function viewerCommand(id: string, commenting = false) {
  if (COMMENT_READS.includes(id)) return true
  if (commenting && (COMMENT_WRITES.includes(id) || id === 'text.select')) return true
  if (id.startsWith('kit:view.')) return !['lockGuides', 'snapToGuides', 'snapToDocumentGrid', 'smartGuides'].includes(id.slice('kit:view.'.length))
  // Save as Kition Layout: an IDML package opens read-only, as an import, and is saved as a layout (Y8).
  return ['edit.copy', 'edit.selectAll', 'edit.deselectAll', 'edit.find', 'view.showTextThreads', 'kit:layout.goToPage', 'kit:help.shortcuts', 'kit:help.commands', 'layer.selectItems', 'kit:file.saveAsLayout'].includes(id)
}

/** Where a menu offers New Comment (H3): on text, on an object and on the page. */
const COMMENTED: ReadonlyArray<Spot['kind']> = ['object', 'text', 'canvas']

/**
 * The rows of the menu at `spot`; separators never lead, trail or come twice. `viewer`: the
 * document is read-only; `commenting`: the person may comment on it all the same.
 */
export function contextRows(spot: Spot, viewer = false, commenting = !viewer): ContextRow[] {
  const comment: ContextRow[] = commenting && COMMENTED.includes(spot.kind) ? [row('comment.add'), '-'] : []
  if (viewer) {
    if (spot.kind === 'object' || spot.kind === 'text') return [...comment, ...rows('edit.copy', 'edit.selectAll')]
    const viewing = contextRows(spot, false, false).filter((entry) => entry !== '-' && viewerCommand(entry.id))
    return spot.kind === 'canvas' ? [...comment, ...rows('edit.selectAll', '-'), ...viewing] : viewing
  }
  const out: ContextRow[] = (() => {
    switch (spot.kind) {
      case 'object':
        return [
          ...rows(...CLIPBOARD_COMMANDS, '-', 'edit.pasteInto', 'edit.pasteInPlace', '-'),
          ...rows('transform.move', 'transform.scale', 'transform.rotate', 'transform.rotate|cw90', 'transform.rotate|ccw90', 'transform.flip|horizontal', 'transform.flip|vertical', '-'),
          ...rows('arrange.bringToFront', 'arrange.bringForward', 'arrange.sendBackward', 'arrange.sendToBack', '-'),
          ...(spot.image ? rows('object.fit|fillProportionally', 'object.fit|fitProportionally', 'object.fit|fitFrameToContent', 'object.fit|centerContent', '-') : []),
          ...(spot.textFrame ? rows('object.textFrameOptions') : []),
          ...rows('kit:object.effects', 'object.cornerOptions', '-'),
          ...rows('object.lock', spot.group ? 'arrange.ungroup' : spot.count > 1 ? 'arrange.group' : '-'),
        ]
      case 'text':
        return rows(
          ...CLIPBOARD_COMMANDS,
          '-',
          'edit.pasteWithoutFormatting',
          '-',
          'edit.selectAll',
          '-',
          'text.insert|bullet',
          'text.insert|emDash',
          'text.insert|nonbreakingSpace',
          'text.insertSpecial|currentPageNumber',
          'text.insertSpecial|forcedLineBreak',
          '-',
          'object.textFrameOptions',
        )
      case 'canvas':
        return rows(
          'edit.paste',
          'edit.pasteInPlace',
          '-',
          'kit:view.fitPage',
          'kit:view.fitSpread',
          'kit:view.actualSize',
          'kit:view.entirePasteboard',
          '-',
          'kit:view.togglePreview',
          'kit:view.rulers',
          'kit:view.guides',
          'kit:view.frameEdges',
          'view.showTextThreads',
          '-',
          'kit:view.snapToGuides',
          'kit:view.smartGuides',
          'guide.deleteAll',
        )
      case 'ruler':
        // The ruler unit, the rulers and the spread's guides.
        return [...RULER_UNITS.map((unit) => row(`kit:view.unit.${unit}`)), '-', row('kit:view.rulers'), row('guide.deleteAll', { spread: spot.spread })]
      case 'page':
        // The Pages panel's menu also has the rows of the parent chosen in the panel.
        return [
          ...rows('layout.pages.insert', 'layout.pages.move', 'layout.pages.duplicateSpread', 'layout.pages.delete', '-', 'layout.pages.applyParent', 'layout.marginsAndColumns', 'layout.section', '-', 'kit:view.fitPage', 'kit:view.fitSpread'),
          ...(spot.parent ? ['-' as const, ...parentRows(spot.parent)] : []),
        ]
      case 'parent':
        return [...parentRows(spot.parent), '-', row('layout.pages.applyParent', { parent: spot.parent }), row('layout.parents.new')]
      case 'layer':
        return [
          row('kit:layer.options', { id: spot.layer }),
          '-',
          row('layer.new'),
          row('layer.duplicate', { id: spot.layer }),
          row('layer.selectItems', { id: spot.layer }),
          '-',
          row('layer.delete', { id: spot.layer }),
          row('layer.deleteUnused'),
        ]
    }
  })()
  // New Comment comes first, after the clipboard group where the menu has one.
  const clipboard = CLIPBOARD_COMMANDS.every((id, index) => out[index] !== '-' && (out[index] as { id: string } | undefined)?.id === id) ? CLIPBOARD_COMMANDS.length + 1 : 0
  const all = comment.length ? [...out.slice(0, clipboard), ...comment, ...out.slice(clipboard)] : out
  return all.filter((entry, index) => entry !== '-' || (index > 0 && index < all.length - 1 && all[index - 1] !== '-'))
}
