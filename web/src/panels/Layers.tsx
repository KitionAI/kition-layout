import { useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from 'react'
import { ArrowDownIcon as ArrowDown, ArrowUpIcon as ArrowUp, CopyIcon as Copy, EyeIcon as Eye, EyeOffIcon as EyeOff, GroupIcon as Group, LockIcon as Lock, LockOpenIcon as LockOpen, PlusIcon as Plus, Settings2Icon as Settings2, TrashIcon as Trash, UngroupIcon as Ungroup } from '@kition/tessera/icons/react'
import { IconButton, PanelFooter, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { TreeView, type ListDropTarget, type ListRow } from '@kition/tessera/ui'
import { PanelHeading } from './fields'
import { flatten, kindLabel, type DocumentInfo, type Item, type Layer, type Spread } from '../layout'
import { useMenuOpener } from '../menus/ContextMenus'
import { useDialogs } from './dialogsContext'
import { moveTarget, reorderIndex } from './reorder'
import { AUTO_SCROLL_DWELL_MS } from './rowDrag'

/** Every row is this tall, so the list draws only the rows in view (thousands of objects). */
const ROW = 26
const VIEW_ROWS = 14

type Row = { kind: 'layer'; layer: Layer; count: number } | { kind: 'item'; item: Item; depth: number }

/** A row's key in the tree: its kind and the layer's or object's id. */
const keyOf = (row: Row) => (row.kind === 'layer' ? `layer:${row.layer.id}` : `item:${row.item.id}`)
/** The kind and id a row's key names. */
const parseKey = (key: string) => {
  const [kind, raw] = key.split(':')
  return { kind: kind === 'layer' ? ('layer' as const) : ('item' as const), id: Number(raw) }
}

/**
 * The Layers panel, a Tessera TreeView: the layers, front first, each opening to the objects
 * of the spread in view on it (groups indented under them). Rows are virtualised. A row's eye and
 * lock hide and lock; a click on an object's row selects it (Shift or Cmd adds), a double-click on
 * a name renames. A click on a layer's row makes it the active layer (new objects go on it); a
 * double-click on its colour opens Layer Options. Dragging a layer's row moves the layer; dragging
 * an object's row (the selected objects, when it is one of them) moves them in front of the row
 * they are dropped on, onto that row's layer, or to the front of a layer dropped on its row
 * (`arrange.reorder`). The keys stay the editor's: a click on a row leaves the
 * keyboard with the editor (`keepFocus`), so an arrow nudges the selection after it, Delete deletes
 * and Cmd+A selects all. Under the list: new layer, move the active layer, Layer Options,
 * group, ungroup, duplicate and delete the selection. Read-only (a viewer), only selecting and
 * opening layers is left.
 */
export function LayersSection({ info, spread }: { info: DocumentInfo; spread: Spread | null }) {
  const { run, phrase: p, t } = useKitEditor()
  const readOnly = useReadOnly()
  const [closed, setClosed] = useState<ReadonlySet<number>>(new Set())
  const [renaming, setRenaming] = useState<string | null>(null)
  /** What the drag under way carries (its rows' keys), so a drop place can depend on it. */
  const dragged = useRef<readonly string[] | null>(null)
  const rows = useMemo(() => {
    const objects = flatten(spread?.items ?? [])
    const out: Row[] = []
    for (const layer of info.layers) {
      const top = objects.filter(({ item, depth }) => depth === 0 && item.layer === layer.id).length
      out.push({ kind: 'layer', layer, count: top })
      if (closed.has(layer.id)) continue
      // A group's children follow it, whatever their own layer says.
      let on = false
      for (const entry of objects) {
        if (entry.depth === 0) on = entry.item.layer === layer.id
        if (on) out.push({ kind: 'item', item: entry.item, depth: entry.depth })
      }
    }
    return out
  }, [closed, info.layers, spread])
  const byKey = useMemo(() => new Map(rows.map((row) => [keyOf(row), row])), [rows])
  const selected = new Set(info.selection)
  const activeIndex = info.layers.findIndex((layer) => layer.id === info.activeLayer)
  const openMenu = useMenuOpener()
  const dialogs = useDialogs()
  const layerOptions = (id: number) => dialogs?.current?.show('layerOptions', { id })
  /** The top-level objects of `layer` on the spread in view, front first (as the rows list them). */
  const frontOf = (layer: number) => [...(spread?.items ?? [])].reverse().filter((item) => item.layer === layer).map((item) => item.id)
  const layerOfRow = (key: string) => {
    const row = byKey.get(key)
    return row?.kind === 'layer' ? row.layer.id : row?.item.layer
  }
  /**
   * Where a drag over a row lands: an object's rows into a layer's row (in front of its objects),
   * or before or after another top-level object's row; a layer before or after another layer (over
   * an object's row, before that object's layer). Objects inside groups take no drops.
   */
  const resolveDrop = ({ key, fraction }: { key: string | null; fraction: number }): ListDropTarget | null => {
    const row = key == null ? undefined : byKey.get(key)
    if (!row || readOnly) return null
    const side = fraction < 0.5 ? 'before' : 'after'
    const layers = dragged.current?.[0]?.startsWith('layer:') ?? false
    if (layers) return row.kind === 'layer' ? { key: keyOf(row), position: side } : { key: `layer:${row.item.layer}`, position: 'before' }
    if (row.kind === 'layer') return { key: keyOf(row), position: 'inside' }
    return row.depth === 0 ? { key: keyOf(row), position: side } : null
  }
  const drop = (target: ListDropTarget, keys: readonly string[]) => {
    if (readOnly || target.key == null) return
    const { kind, id } = parseKey(target.key)
    const layerOf = layerOfRow(target.key)
    if (!Number.isFinite(id) || layerOf == null) return
    const moving = keys.map(parseKey)
    const source = moving[0]
    if (!source) return
    if (source.kind === 'layer') {
      const from = info.layers.findIndex((layer) => layer.id === source.id)
      const at = info.layers.findIndex((layer) => layer.id === layerOf)
      if (from < 0 || at < 0) return
      const to = moveTarget(from, kind === 'layer' && target.position === 'after' ? at + 1 : at)
      if (to != null) void run('layer.move', { id: source.id, to })
      return
    }
    // Objects: onto a layer's row, in front of its objects; onto an object's row, before or after it.
    const ids = moving.filter((entry) => entry.kind === 'item').map((entry) => entry.id)
    if (kind === 'item' && ids.includes(id)) return
    let index = 0
    if (kind === 'item') {
      const others = frontOf(layerOf).filter((other) => !ids.includes(other))
      const at = others.indexOf(id)
      index = at < 0 ? reorderIndex(frontOf(layerOf), ids, null) : target.position === 'after' ? at + 1 : at
    }
    void run('arrange.reorder', { ids, layer: layerOf, index })
  }
  /** What a drag from a row carries: a layer; or the selected top-level objects when the row's object is one of them, else that object. */
  const carried = (key: string) => {
    const { kind, id } = parseKey(key)
    if (kind === 'layer') return [key]
    const top = new Set((spread?.items ?? []).map((entry) => entry.id))
    const ids = selected.has(id) ? info.selection.filter((one) => top.has(one)) : [id]
    return (ids.length ? ids : [id]).map((one) => `item:${one}`)
  }
  /** The copy under the pointer while rows are dragged: the layer's or the object's name, or how many objects. */
  const dragPreview = (keys: readonly string[]) => {
    const row = keys.length === 1 ? byKey.get(keys[0] ?? '') : undefined
    if (row?.kind === 'layer') return row.layer.name
    if (row?.kind === 'item') return row.item.name || p(kindLabel(row.item.kind))
    return t('dragObjects', { count: keys.length })
  }
  /** A right-click on a row: the layer menu, or the object menu (the row is selected first, unless it is selected). */
  const menu = (key: string, event: ReactMouseEvent | ReactKeyboardEvent) => {
    const row = byKey.get(key)
    if (!openMenu || !row) return
    const box = event.currentTarget instanceof Element ? event.currentTarget.getBoundingClientRect() : null
    const x = 'clientX' in event ? event.clientX : (box?.left ?? 0)
    const y = 'clientY' in event ? event.clientY : (box?.bottom ?? 0)
    if (row.kind === 'layer') {
      openMenu({ kind: 'layer', layer: row.layer.id }, x, y)
      return
    }
    const { item } = row
    const chosen = selected.has(item.id)
    openMenu({ kind: 'object', textFrame: item.story != null, image: item.asset != null, group: item.kind === 'group', count: chosen ? info.selection.length : 1 }, x, y)
  }
  const choose = (key: string | null, how: string) => {
    if (key == null) return
    const { kind, id } = parseKey(key)
    if (kind === 'layer') void run(readOnly ? 'layer.selectItems' : 'layer.activate', { id })
    else if (how === 'toggle') void run('select.toggle', { id })
    else void run('select.set', { ids: [id] })
  }
  const finishRename = (key: string, text: string | null) => {
    setRenaming(null)
    if (text == null) return
    const { kind, id } = parseKey(key)
    if (kind === 'layer') void run('layer.set', { id, name: text })
    else void run('object.rename', { id, name: text })
  }
  const eyeAndLock = (row: Row) =>
    readOnly ? null : row.kind === 'layer' ? (
      <>
        <IconButton icon={row.layer.hidden ? EyeOff : Eye} label={row.layer.hidden ? t('showLayer') : t('hideLayer')} pressed={Boolean(row.layer.hidden)} disabled={readOnly} onClick={() => void run('layer.set', { id: row.layer.id, hidden: !row.layer.hidden })} data-testid={`layout-layer-visibility-${row.layer.id}`} />
        <IconButton icon={row.layer.locked ? Lock : LockOpen} label={row.layer.locked ? t('unlockLayer') : t('lockLayer')} pressed={row.layer.locked} disabled={readOnly} onClick={() => void run('layer.set', { id: row.layer.id, locked: !row.layer.locked })} data-testid={`layout-layer-lock-${row.layer.id}`} />
      </>
    ) : (
      <>
        <IconButton icon={row.item.hidden ? EyeOff : Eye} label={row.item.hidden ? t('showObject') : t('hideObject')} pressed={row.item.hidden} disabled={readOnly} onClick={() => void run('object.setFlags', { ids: [row.item.id], hidden: !row.item.hidden })} data-testid={`layout-object-visibility-${row.item.id}`} />
        <IconButton icon={row.item.locked ? Lock : LockOpen} label={row.item.locked ? t('unlockObject') : t('lockObject')} pressed={row.item.locked} disabled={readOnly} onClick={() => void run('object.setFlags', { ids: [row.item.id], locked: !row.item.locked })} data-testid={`layout-object-lock-${row.item.id}`} />
      </>
    )
  const treeRows: ListRow[] = rows.map((row) => {
    const key = keyOf(row)
    if (row.kind === 'layer') {
      const { layer } = row
      return {
        key,
        kind: 'layer',
        text: layer.name,
        label: (
          <span className="layout-row-name" onDoubleClick={() => !readOnly && setRenaming(key)} data-testid={`layout-layer-name-${layer.id}`}>
            {layer.name}
          </span>
        ),
        start: eyeAndLock(row),
        lead: <span className="layout-layer-color" style={{ background: `rgb(${layer.color.join(',')})` }} title={readOnly ? undefined : t('layer.options')} onDoubleClick={() => !readOnly && layerOptions(layer.id)} data-testid={`layout-layer-color-${layer.id}`} />,
        trailing: <span className="layout-count">{row.count}</span>,
        expanded: !closed.has(layer.id),
        current: layer.id === info.activeLayer,
        draggable: !readOnly,
        className: 'layout-layer-row',
        testId: `layout-layer-${layer.id}`,
        data: { active: String(layer.id === info.activeLayer) },
      }
    }
    const { item, depth } = row
    const name = item.name || p(kindLabel(item.kind))
    return {
      key,
      kind: 'object',
      text: name,
      label: (
        <span className="layout-row-name" onDoubleClick={() => !readOnly && setRenaming(key)} data-testid={`layout-object-name-${item.id}`}>
          {name}
        </span>
      ),
      start: eyeAndLock(row),
      depth: depth + 1,
      draggable: !readOnly && depth === 0,
      className: 'layout-item-row',
      testId: `layout-object-${item.id}`,
      data: { layer: item.layer },
    }
  })

  /**
   * A press on a row while a panel's field has the keyboard ends that field's edit first (it sets
   * what was typed, for the objects selected before), as a click on a row did when the row took
   * the focus; the keyboard then comes home to the editor. Text being typed keeps its caret.
   */
  const leaveField = (event: ReactMouseEvent<HTMLDivElement>) => {
    const target = event.target instanceof Element ? event.target : null
    const active = document.activeElement
    if (!target?.closest('.kui-list-row') || !(active instanceof HTMLElement) || active.closest('.layout-layer-list') || active.classList.contains('kui-text-sink')) return
    if (active.matches('input, textarea, select, [contenteditable="true"]')) active.blur()
  }
  /** The row with the keyboard went (deleted, folded away): the keyboard goes back to the editor. */
  const focusLost = () => document.querySelector<HTMLElement>('.kui-app')?.focus({ preventScroll: true })
  return (
    <div className="layout-panel" data-testid="layout-layers" onMouseDownCapture={leaveField}>
      {!readOnly && <PanelHeading actions={<IconButton icon={Plus} label={t('newLayer')} disabled={readOnly} onClick={() => void run('layer.new', {})} data-testid="layout-new-layer" />} />}
      <TreeView
        label={p('Layers')}
        className="layout-layer-list"
        style={{ height: Math.min(rows.length, VIEW_ROWS) * ROW }}
        rows={treeRows}
        rowHeight={ROW}
        virtual
        indent={12}
        keys={false}
        keepFocus
        onFocusLost={focusLost}
        selection="multiple"
        shiftSelect="toggle"
        selected={info.selection.map((id) => `item:${id}`)}
        onSelect={(_keys, { key, how }) => choose(key, how)}
        onToggle={(key, open) => {
          const { id } = parseKey(key)
          setClosed((now) => {
            const next = new Set(now)
            if (open) next.delete(id)
            else next.add(id)
            return next
          })
        }}
        onContextMenu={menu}
        renaming={renaming}
        onRename={finishRename}
        renameLabel={renaming?.startsWith('layer:') ? t('renameLayer') : t('renameObject')}
        renameTestId="layout-rename"
        resolveDrop={resolveDrop}
        pointerDrag={readOnly ? undefined : {
          keys: carried,
          // Held at the list's edge a moment before it scrolls: a quick drop on the edge row lands there.
          scrollDelay: AUTO_SCROLL_DWELL_MS,
          preview: (drag) => dragPreview(drag.keys),
          onStart: (drag) => {
            dragged.current = drag.keys
          },
          onEnd: () => {
            dragged.current = null
          },
          canDrop: () => !readOnly,
          onDrop: (target, drag) => drop(target, drag.keys),
        }}
        draggable={!readOnly}
        testId="layout-layer-list"
        data={{ rows: rows.length }}
      />
      {!readOnly && <PanelFooter
        start={
          <>
            <IconButton icon={ArrowUp} label={t('layerUp')} disabled={readOnly || activeIndex <= 0} onClick={() => info.activeLayer != null && void run('layer.move', { id: info.activeLayer, to: activeIndex - 1 })} data-testid="layout-layer-up" />
            <IconButton icon={ArrowDown} label={t('layerDown')} disabled={readOnly || activeIndex < 0 || activeIndex + 1 >= info.layers.length} onClick={() => info.activeLayer != null && void run('layer.move', { id: info.activeLayer, to: activeIndex + 1 })} data-testid="layout-layer-down" />
            <IconButton icon={Settings2} label={t('layer.options')} disabled={readOnly || info.activeLayer == null} onClick={() => info.activeLayer != null && layerOptions(info.activeLayer)} data-testid="layout-layer-options" />
          </>
        }
        end={
          <>
            <IconButton icon={Group} label={p('Group')} disabled={readOnly || info.selection.length < 2} onClick={() => void run('arrange.group', { ids: info.selection })} data-testid="layout-group" />
            <IconButton icon={Ungroup} label={p('Ungroup')} disabled={readOnly || !info.selection.length} onClick={() => void run('arrange.ungroup', { ids: info.selection })} data-testid="layout-ungroup" />
            <IconButton icon={Copy} label={p('Duplicate')} disabled={readOnly || !info.selection.length} onClick={() => void run('edit.duplicate', {})} data-testid="layout-duplicate" />
            <IconButton icon={Trash} label={p('Clear')} disabled={readOnly || !info.selection.length} onClick={() => void run('edit.delete', {})} data-testid="layout-delete" />
          </>
        }
      />}
    </div>
  )
}
