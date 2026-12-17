import { useEffect, useState, type MouseEvent, type ReactNode } from 'react'
import { ArrowDownIcon as ArrowDown, ArrowLeftIcon as ArrowLeft, ArrowUpIcon as ArrowUp, CopyIcon as Copy, EllipsisIcon as Ellipsis, PlusIcon as Plus, Settings2Icon as Settings2, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { Button, Choice, IconButton, PanelFooter, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import type { DocumentInfo, Spread } from '../layout'
import { useMenuOpener } from '../menus/ContextMenus'
import { useEditorView } from '../viewContext'
import { dropSide, moveTarget } from './reorder'
import { useRowDrag, type DragOver } from './rowDrag'
import { useDialogs } from './dialogsContext'
import { choosePages, pageHasObjects, pagesText } from './panelLogic'
import { movePlan, movedTo, sectionStarts } from '../dialogs/pages'

/** What a drag in the Pages panel carries: a page (to move it) or a parent (to apply it). */
type Dragged = { kind: 'page'; index: number } | { kind: 'parent'; label: string | null }

/** A spread's thumbnail fits a square this big at most, and this small at least. */
const THUMB_MAX = 180
const THUMB_MIN = 40
/** Room under a thumbnail for its page numbers, and around it (the cell's padding and gaps). */
const NAMES = 22
const AROUND = 14

/**
 * The square a spread's thumbnail fits in: as wide as the panel, and small enough that
 * two spreads show whole with their page numbers in the room the spreads have (a page is dragged
 * onto another in view), so the first spread shows whole however the panel is sized.
 */
export function thumbBox(width: number, height: number) {
  const fit = Math.min(width - 2 * AROUND, (height - 2 * (NAMES + AROUND)) / 2 - 4)
  return Math.round(Math.max(THUMB_MIN, Math.min(THUMB_MAX, fit)))
}

/** The size of an element's content box, followed as it changes. */
function useSize(element: HTMLElement | null) {
  const [size, setSize] = useState<{ width: number; height: number } | null>(null)
  useEffect(() => {
    if (!element) return undefined
    const measure = () => setSize((now) => (now && now.width === element.clientWidth && now.height === element.clientHeight ? now : { width: element.clientWidth, height: element.clientHeight }))
    measure()
    if (typeof ResizeObserver === 'undefined') return undefined
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [element])
  return size
}

/**
 * How long the document stays still before the thumbnails are drawn again. Typing in a long story
 * changes it with every key: the thumbnails wait for a pause, so the engine
 * spends its time on the text.
 */
export const THUMB_IDLE_MS = 600

/**
 * The thumbnails are drawn one at a time, each after the document has been still for
 * `THUMB_IDLE_MS`: a change while one waits drops it (the next pause draws it again), so a burst
 * of changes costs no thumbnail at all, and only the thumbnails in view are queued. A key going
 * down counts as a change at once: its change reaches the panel only after the engine has drawn
 * it, and a thumbnail whose pause ended in between would be drawn in the middle of typing.
 */
const thumbQueue = (() => {
  let tail: Promise<void> = Promise.resolve()
  let changedAt = 0
  return {
    changed() {
      changedAt = performance.now()
    },
    /** Queues `draw` (it runs unless `stale()` by its turn, after a still moment). */
    add(draw: () => Promise<void>, stale: () => boolean) {
      tail = tail.then(async () => {
        for (;;) {
          if (stale()) return
          const wait = changedAt + THUMB_IDLE_MS - performance.now()
          if (wait <= 0) break
          await new Promise((done) => window.setTimeout(done, wait))
        }
        await draw().catch(() => undefined)
      })
    },
  }
})()

/** Whether an element is in view (in its scrolling panel and on the screen). */
function useInView(element: Element | null) {
  const [shown, setShown] = useState(false)
  useEffect(() => {
    if (!element || typeof IntersectionObserver === 'undefined') {
      setShown(Boolean(element))
      return undefined
    }
    const observer = new IntersectionObserver((entries) => setShown(entries.some((entry) => entry.isIntersecting)), { rootMargin: '64px' })
    observer.observe(element)
    return () => observer.disconnect()
  }, [element])
  return shown
}

/**
 * A spread's thumbnail, drawn by the engine once the document is still after a change, and only
 * while it is in view; one scrolled into view after a change is drawn then.
 */
function SpreadThumb({ spread, box }: { spread: Spread; box: number }) {
  const { session } = useKitEditor()
  const { doc, change } = session
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null)
  const shown = useInView(canvas)
  /** The revision this thumbnail shows. */
  const [drawn, setDrawn] = useState<string | null>(null)
  const width = spread.area.x1 - spread.area.x0
  const height = spread.area.y1 - spread.area.y0
  const scale = Math.min(box / Math.max(1, width), box / Math.max(1, height))
  const w = Math.max(1, Math.round(width * scale))
  const h = Math.max(1, Math.round(height * scale))
  // Drawn at a scale whose whole pixels stay on the spread: a rounded-up edge would reach past
  // the page into its shadow on the canvas color, and the thumbnail would follow the theme.
  const fit = Math.max(w / Math.max(1, width), h / Math.max(1, height)) * (1 + 1e-9)
  const wanted = `${change.revision}:${spread.area.x0}:${spread.area.y0}:${w}:${h}`
  useEffect(() => thumbQueue.changed(), [change.revision])
  useEffect(() => {
    if (!doc || !canvas || !shown || drawn === wanted) return undefined
    let stale = false
    thumbQueue.add(async () => {
      const rgba = await doc.render(spread.area.x0, spread.area.y0, fit, w, h).catch(() => null)
      if (stale || !rgba) return
      canvas.width = w
      canvas.height = h
      canvas.getContext('2d')?.putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer as ArrayBuffer, rgba.byteOffset, rgba.byteLength), w, h), 0, 0)
      setDrawn(wanted)
    }, () => stale)
    return () => {
      stale = true
    }
  }, [canvas, doc, drawn, fit, h, shown, spread.area.x0, spread.area.y0, w, wanted])
  return <canvas ref={setCanvas} width={w} height={h} className="layout-thumb" data-drawn={drawn ?? undefined} />
}

/**
 * The Pages panel: the parents, then every spread as a thumbnail (click to show it, its
 * page names under it). A page chosen in the panel can be moved, duplicated (its spread), deleted,
 * or given another parent; Document Setup sets the size of every page. A page's
 * name dragged before or after another page moves it there; a parent dragged onto a page (or a
 * spread's thumbnail) applies it; a double-click on a page shows it; a double-click on a parent
 * edits it (the canvas shows the parents until Back to Pages); the panel menu (…) has the page
 * rows of the right-click menu.
 */
export function PagesSection({ info, onShow, onSetup, sizes }: { info: DocumentInfo; onShow: (spread: Spread) => void; onSetup: () => void; sizes?: ReactNode }) {
  const { run, phrase: p, t, session } = useKitEditor()
  const { settle } = useEditorView()
  useEffect(() => {
    const key = () => thumbQueue.changed()
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [])
  const readOnly = useReadOnly()
  const [chosen, setChosenPage] = useState(0)
  // The pages chosen together (Shift and Cmd/Ctrl clicks), from 0, with the anchor of a Shift run.
  const [together, setTogether] = useState<{ pages: number[]; anchor: number }>({ pages: [0], anchor: 0 })
  const setChosen = (index: number) => {
    setChosenPage(index)
    setTogether({ pages: [index], anchor: index })
  }
  const openMenu = useMenuOpener()
  const [area, setArea] = useState<HTMLDivElement | null>(null)
  const room = useSize(area)
  const box = room ? thumbBox(room.width, room.height) : 92
  const editing = info.editingParents
  const drop = (source: Dragged, over: DragOver) => {
    const target = over.target
    if (readOnly || editing || !target) return
    const [kind, raw] = (target.getAttribute('data-drop') ?? '').split(':')
    const at = Number(raw)
    if (!Number.isFinite(at)) return
    // A spread's thumbnail stands for its pages; a page's name for that page.
    const pages = kind === 'spread' ? (info.spreads.find((spread) => spread.index === at)?.pages.map((page) => page.index) ?? []) : kind === 'page' ? [at] : []
    if (!pages.length) return
    if (source.kind === 'parent') {
      // Onto one of the pages chosen together: all of them take it.
      const onto = kind === 'page' && many.length > 1 && many.includes(at) ? many : pages
      void run('layout.pages.applyParent', { pages: onto.map((page) => page + 1), parent: source.label })
      return
    }
    const side = dropSide(target.getBoundingClientRect(), over.x, over.y, true)
    if (many.length > 1 && many.includes(source.index)) {
      // The pages chosen together move as one, in their order, one undo step.
      const plan = { pages: many.map((page) => page + 1), where: side === 'before' ? ('before' as const) : ('after' as const), page: (side === 'before' ? pages[0] : pages[pages.length - 1]) + 1, count: info.pageCount }
      const steps = movePlan(plan)
      if (steps?.length) void moveTogether(steps, movedTo(plan))
      return
    }
    const before = side === 'before' ? pages[0] : pages[pages.length - 1] + 1
    const to = moveTarget(source.index, before)
    if (to != null) void run('layout.pages.move', { from: source.index, to }).then(() => setChosen(to))
  }
  /** Several page moves as one undo step; the moved pages stay chosen. */
  const moveTogether = async (steps: Array<{ from: number; to: number }>, moved: number[]) => {
    const open = session.doc
    if (!open) return
    await open.invoke('runSteps', t('pages.moveTogether'), JSON.stringify(steps.map((step) => ['layout.pages.move', step])))
    await settle()
    setChosenPage(moved[0] ?? 0)
    setTogether({ pages: moved, anchor: moved[0] ?? 0 })
  }
  const drag = useRowDrag<Dragged>(drop)
  const dialogs = useDialogs()
  /**
   * The trash: the chosen pages go; when one has objects on it, the Delete Pages dialog asks first
   * (as from the menu). A document keeps one page.
   */
  const deletePages = (indexes: readonly number[]) => {
    const spread = info.spreads.find((item) => item.pages.some((one) => one.index === indexes[0]))
    const full = indexes.some((index) => {
      const holder = info.spreads.find((item) => item.pages.some((one) => one.index === index))
      return holder ? pageHasObjects(holder, index) : false
    })
    if (full && dialogs?.current) dialogs.current.invoke('layout.pages.delete', { place: { page: indexes[0] ?? 0, spread: spread?.index ?? 0 }, params: { pagesText: pagesText(indexes) } })
    else void run('layout.pages.delete', { pages: [...indexes] }).then(() => setChosen(Math.max(0, Math.min(...indexes) - 1)))
  }
  /** Edit a parent: the canvas shows the parent spreads (and the panel lists them) until Back to Pages. */
  const editParents = async (on: boolean, label?: string | null) => {
    await run('layout.parents.edit', { on })
    await settle()
    // The parents now stand where the spreads were: the one chosen is shown once the panel lists them.
    if (on && label) setShowParent(info.parents.findIndex((parent) => parent.label === label))
  }
  const [showParent, setShowParent] = useState<number | null>(null)
  useEffect(() => {
    if (showParent == null || !editing) return
    const spread = info.spreads[showParent]
    setShowParent(null)
    if (spread) onShow(spread)
  }, [editing, info.spreads, onShow, showParent])
  /** A right-click on a page (or a spread's first page) chooses it and opens the page menu. */
  const pageMenu = (index: number) => (event: MouseEvent<HTMLElement>) => {
    if (!openMenu) return
    event.preventDefault()
    // On one of the pages chosen together, the menu acts on all of them.
    const keep = many.length > 1 && many.includes(index)
    if (keep) setChosenPage(index)
    else setChosen(index)
    openMenu({ kind: 'page', page: index, pages: keep ? many : undefined }, event.clientX, event.clientY)
  }
  /** A click on a page's name: alone, a Shift run, or Cmd/Ctrl added or taken away. */
  const choose = (index: number, event: MouseEvent<HTMLElement>) => {
    const next = choosePages(many, together.anchor, index, { range: event.shiftKey, toggle: event.metaKey || event.ctrlKey })
    setChosenPage(index)
    setTogether(next)
  }
  /** The parent chosen in the panel (a click on it): the panel menu has its rows. */
  const [chosenParent, setChosenParent] = useState<string | null>(null)
  /** A right-click on a parent chooses it and opens the parent menu (options, duplicate, delete). */
  const parentMenu = (label: string | null) => (event: MouseEvent<HTMLElement>) => {
    if (!openMenu || !label) return
    event.preventDefault()
    setChosenParent(label)
    if (!readOnly) openMenu({ kind: 'parent', parent: label }, event.clientX, event.clientY)
  }
  const page = Math.min(chosen, Math.max(0, info.pageCount - 1))
  // The pages chosen together that the document still has (the chosen page when none is left).
  const kept = together.pages.filter((index) => index < info.pageCount)
  const many = kept.length ? kept : [page]
  const sections = sectionStarts(info.sections)
  const spreadOf = info.spreads.find((spread) => spread.pages.some((item) => item.index === page))
  const parentOf = spreadOf?.pages.find((item) => item.index === page)?.parent ?? null
  const parents = info.parents.filter((parent) => parent.label).map((parent) => [parent.label ?? '', parent.label ?? ''] as const)
  // The panel menu's parent: the one chosen, else the chosen page's, else the first.
  const menuParent = (chosenParent && info.parents.some((parent) => parent.label === chosenParent) ? chosenParent : null) ?? parentOf ?? info.parents.find((parent) => parent.label)?.label ?? null
  return (
    <div className="layout-panel layout-pages" data-testid="layout-pages-panel">
      {/* The parents and the page buttons share one row: the tab already names the panel. */}
      {!readOnly && <div className="layout-panel-heading layout-pages-heading">
        <div className="layout-parents" data-testid="layout-parents">
          {info.parents.map((parent) => (
            <span
              key={parent.id}
              className="layout-parent"
              data-active={parent.label != null && parent.label === chosenParent ? 'true' : undefined}
              title={parent.basedOn ? `${t('parentHint', { count: parent.items })} ${t('parent.basedOnHint', { name: parent.basedOn })}` : t('parentHint', { count: parent.items })}
              data-dragging={drag.dragging?.kind === 'parent' && drag.dragging.label === parent.label ? 'true' : undefined}
              onPointerDown={(event) => !readOnly && !editing && drag.start({ kind: 'parent', label: parent.label }, event)}
              onClick={() => setChosenParent(parent.label)}
              onDoubleClick={() => parent.label && !readOnly && void editParents(true, parent.label)}
              onContextMenu={parentMenu(parent.label)}
              data-testid={`layout-parent-${parent.label ?? 'none'}`}
            >
              {parent.label ?? t('noParent')}
            </span>
          ))}
          <IconButton icon={Plus} label={t('newParent')} disabled={readOnly} onClick={() => void run('layout.parents.new', {})} data-testid="layout-new-parent" />
        </div>
        <span className="layout-buttons">
          <IconButton icon={Plus} label={t('addPage')} disabled={readOnly || editing} onClick={() => void run('layout.pages.insert', { count: 1, after: page })} data-testid="layout-add-page" />
          <IconButton
            icon={Ellipsis}
            label={t('pages.menu')}
            disabled={readOnly || editing || !openMenu}
            onClick={(event) => {
              const box = event.currentTarget.getBoundingClientRect()
              openMenu?.({ kind: 'page', page, pages: many.length > 1 ? many : undefined, parent: menuParent }, box.left, box.bottom)
            }}
            data-testid="layout-pages-menu"
          />
        </span>
      </div>}
      {editing && !readOnly ? (
        <div className="layout-bar layout-editing-parents" data-testid="layout-editing-parents">
          <span className="kui-muted">{t('pages.editingParents')}</span>
          <Button onClick={() => void editParents(false)} data-testid="layout-parents-done">
            <ArrowLeft size={13} aria-hidden="true" /> {t('pages.backToPages')}
          </Button>
        </div>
      ) : null}
      <div ref={setArea} className="layout-spreads-area" data-testid="layout-spreads-area" data-thumb={box}>
        {/*
          The spreads stay Layout's own grid, not a Tessera Gallery (stage.18): a Gallery's pointer
          drag carries its cells (spreads), but here a page's name inside a spread and a parent above
          the grid are dragged; a drop lands on a page's name (before or after it, or a parent onto
          it) or on a spread. `resolveDrop`'s `inside` and `cellDrop` take a whole cell only (and
          `cellDrop` only the platform's drag and drop), so neither a page's name inside a spread
          nor a pointer drag from outside the gallery can be a source or a target.
        */}
        <div className="layout-spreads">
          {info.spreads.map((spread) => (
            <div key={spread.index} className="layout-spread-cell">
              <button
                type="button"
                className="layout-spread"
                onClick={() => onShow(spread)}
                onContextMenu={pageMenu(spread.pages[0]?.index ?? 0)}
                data-drop={`spread:${spread.index}`}
                data-testid={`layout-spread-${spread.index}`}
              >
                <SpreadThumb spread={spread} box={box} />
              </button>
              <span className="layout-page-names">
                {spread.pages.map((item) => (
                  <button
                    key={item.index}
                    type="button"
                    className="layout-page-name"
                    data-active={many.includes(item.index)}
                    data-section={sections.has(item.index) && !editing ? 'true' : undefined}
                    title={sections.has(item.index) && !editing ? t('pages.sectionStart', { marker: sections.get(item.index) || item.name }) : undefined}
                    data-drop={`page:${item.index}`}
                    data-dragging={drag.dragging?.kind === 'page' && drag.dragging.index === item.index ? 'true' : undefined}
                    onPointerDown={(event) => !readOnly && !editing && drag.start({ kind: 'page', index: item.index }, event)}
                    onClick={(event) => choose(item.index, event)}
                    onDoubleClick={() => {
                      setChosen(item.index)
                      onShow(spread)
                    }}
                    onContextMenu={pageMenu(item.index)}
                    data-testid={`layout-page-${item.index}`}
                  >
                    {item.name}
                  </button>
                ))}
              </span>
            </div>
          ))}
        </div>
        {sizes}
      </div>
      {!readOnly && <PanelFooter
        start={
          <>
            <IconButton icon={ArrowUp} label={t('movePageUp')} disabled={readOnly || editing || page === 0 || many.length > 1} onClick={() => void run('layout.pages.move', { from: page, to: page - 1 }).then(() => setChosen(page - 1))} data-testid="layout-page-up" />
            <IconButton icon={ArrowDown} label={t('movePageDown')} disabled={readOnly || editing || page + 1 >= info.pageCount || many.length > 1} onClick={() => void run('layout.pages.move', { from: page, to: page + 1 }).then(() => setChosen(page + 1))} data-testid="layout-page-down" />
            {/* The chosen pages' parent, in the footer's row (the spreads keep the room). */}
            <fieldset className="layout-fieldset layout-pages-parent" disabled={readOnly || editing}>
              <Choice
                label={t('pageParent')}
                value={parentOf ?? ''}
                choices={[['', t('noParent')] as const, ...parents]}
                onChange={(parent) => void run('layout.pages.applyParent', { pages: many.map((index) => index + 1), parent: parent || null })}
                testId="layout-page-parent"
              />
            </fieldset>
          </>
        }
        end={
          <>
            <IconButton icon={Settings2} label={p('Document Setup')} disabled={readOnly} onClick={onSetup} data-testid="layout-document-setup" />
            <IconButton icon={Copy} label={t('duplicateSpread')} disabled={readOnly || editing || !spreadOf} onClick={() => spreadOf && void run('layout.pages.duplicateSpread', { spread: spreadOf.index })} data-testid="layout-duplicate-spread" />
            <IconButton icon={Trash} label={t('deletePage')} disabled={readOnly || editing || info.pageCount < 2 || many.length >= info.pageCount} onClick={() => deletePages(many)} data-testid="layout-delete-page" />
          </>
        }
      />}
    </div>
  )
}
