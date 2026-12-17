/**
 * Comments on a layout (KitCommon CM-C; the engine's `comment.*`, Y5; comments-by-hand-1216): the
 * frame's comments button and panel come from `commentOptions`; this draws the marks.
 *
 * - A thread on text (`{ ids: [story, cell or footnote], field: "text", range, quote, page }`) tints
 *   exactly its characters, wherever the story's text is set now (every frame of a thread of
 *   frames), from the engine's geometry (`commentRects`), with a flag at its start.
 * - A thread on items sits at a point from the first item's top-left corner (its top-right corner
 *   without one), so it follows the item when it moves; a thread on a page sits at its point there.
 * - A press on a mark shows the thread beside it (`markers: 'kit'`): a pin's beside the pin, a
 *   text's under (or over) its lines, never over the text it is about; a selected thread's mark is
 *   drawn stronger; a resolved thread has no mark unless it is the selected one.
 * - While a new comment is written its place stays marked (the panel's new thread).
 * - With a caret in text, New Comment goes on the word at the caret; with nothing selected it
 *   asks for a place: a press on a page (Escape cancels).
 *
 * Editorial notes (`note.*`) live in the text and are not comments.
 */
import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { CommentMarker, useFrameComments, type CommentAnchor, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import { CommentThread, type CommentThreadProps } from '@kition/tessera/ui'
import { sceneOf, type Bounds, type Row, type Scene } from './leases'

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24

/** The labels of a new thread's place, in the person's language. */
export type AnchorLabels = { item: (name: string) => string; page: (page: number) => string }

/** Whether an anchor is on text (a range of a story's, a cell's or a footnote's characters). */
export const onText = (anchor: CommentAnchor | null | undefined): boolean => anchor?.field === 'text' && anchor.range !== undefined

/**
 * Where a thread's anchor on items or a page is, in document pixels; null for text, and when its
 * place is gone: a thread on items whose items are all deleted has no pin even while their page
 * stays (the panel lists it as having lost its place; undo brings the items and the pin back).
 */
export function pinSpot(anchor: CommentAnchor, rows: readonly Row[]): { x: number; y: number } | null {
  if (onText(anchor)) return null
  const bounds = (id: string): Bounds | undefined => rows.find((row) => row.id === id)?.bounds
  const point = anchor.point
  for (const id of anchor.ids ?? []) {
    const box = bounds(id)
    if (!box) continue
    return point ? { x: box[0] + point.x, y: box[1] + point.y } : { x: box[2], y: box[1] }
  }
  if (anchor.ids?.length) return null
  const page = anchor.page ? bounds(anchor.page) : undefined
  if (page && point) return { x: page[0] + point.x, y: page[1] + point.y }
  return null
}

/** Where a thread on text is set now, in document pixels (`[]` when its text is gone). */
export async function textRects(doc: KitEngine, anchor: CommentAnchor): Promise<Bounds[]> {
  if (!onText(anchor) || !anchor.range || anchor.range.start >= anchor.range.end) return []
  const rects = JSON.parse(await doc.invoke<string>('commentRects', JSON.stringify({ ids: anchor.ids, range: anchor.range }))) as Bounds[] | null
  return rects ?? []
}

/** The box around rectangles. */
export function around(rects: readonly Bounds[]): Bounds | null {
  if (!rects.length) return null
  return [Math.min(...rects.map((r) => r[0])), Math.min(...rects.map((r) => r[1])), Math.max(...rects.map((r) => r[2])), Math.max(...rects.map((r) => r[3]))]
}

/**
 * The anchor of a new thread: the selected text (its exact characters, quoted), else the selected
 * items, else null (nothing selected: the caller asks for a place).
 */
export async function selectionAnchor(doc: KitEngine, scene: () => Promise<Scene>, labels: AnchorLabels): Promise<CommentAnchor | null> {
  // The text first: one quick call, so the field shows its quote at once.
  const text = JSON.parse(await doc.invoke<string>('commentSelection')) as (CommentAnchor & { pageNumber?: number }) | null
  if (text && onText(text)) {
    const { pageNumber, ...anchor } = text
    return { ...anchor, ...(pageNumber ? { label: labels.page(pageNumber) } : {}) }
  }
  const { rows, presence } = await scene()
  const items = rows.filter((row) => row.kind === 'item' && presence.selection.includes(row.id)).slice(0, 100)
  if (items.length) return { ids: items.map((row) => row.id), ...(items[0]?.page ? { page: items[0].page } : {}), label: labels.item(items[0]?.name ?? '') }
  return null
}

/** The anchor at a document point: the page under it and the point on that page; null off the pages. */
export function pageAnchor(scene: Scene, x: number, y: number, labels: AnchorLabels): CommentAnchor | null {
  const page = scene.rows.find((row) => row.kind === 'page' && row.bounds && row.bounds[0] <= x && x <= row.bounds[2] && row.bounds[1] <= y && y <= row.bounds[3])
  if (!page?.bounds) return null
  return { page: page.id, point: { x: Math.round(x - page.bounds[0]), y: Math.round(y - page.bounds[1]) }, label: labels.page((page.index ?? 0) + 1) }
}

/** A request for a place: answered with the anchor of the press on a page, or null (Escape). */
export type PlaceRequest = { answer: (anchor: CommentAnchor | null) => void }

const project = (view: KitCanvasView, [x0, y0, x1, y1]: Bounds) => ({ x: (x0 - view.x) * view.zoom, y: (y0 - view.y) * view.zoom, width: (x1 - x0) * view.zoom, height: (y1 - y0) * view.zoom })

/** The field of the panel's new thread, which takes the keyboard once its place is chosen. */
const focusComposer = () =>
  window.setTimeout(() => document.querySelector<HTMLTextAreaElement>('[data-testid$="-comments-panel-composer-input"]')?.focus({ preventScroll: true }), 0)

export function CommentPins({
  doc,
  view,
  revision,
  place,
  labels,
  hint,
  onClosed,
}: {
  doc: KitEngine
  view: KitCanvasView | null
  revision: number
  place: PlaceRequest | null
  labels: AnchorLabels
  hint: string
  /** The new thread's field closed (sent or cancelled): the keyboard goes back to the document (H10). */
  onClosed: () => void
}) {
  const comments = useFrameComments()
  const [scene, setScene] = useState<Scene | null>(null)
  const [rects, setRects] = useState<ReadonlyMap<string, Bounds[]>>(new Map())
  const pending = (comments?.panelProps.newThread ?? null) as CommentAnchor | null
  const [pendingRects, setPendingRects] = useState<Bounds[]>([])
  const threads = comments?.threads
  const selected = comments?.selected ?? null
  const shown = useMemo(() => (threads ?? []).filter((thread) => !thread.resolved || thread.id === selected), [threads, selected])
  // The scene is read only while a mark or a place shows: without one, a change (a typed key)
  // asks the engine nothing for marks.
  const needed = shown.length > 0 || pending !== null || place !== null
  useEffect(() => {
    if (!needed) return undefined
    let active = true
    void sceneOf(doc)
      .then((next) => {
        if (active) setScene(next)
      })
      .catch(() => undefined)
    return () => {
      active = false
    }
  }, [doc, revision, needed])
  // Where the threads on text are set now, from their anchors as the engine holds them after this
  // change (the panel's list is read again only after typing pauses, the marks follow every key).
  const anyOnText = (threads ?? []).some((thread) => onText(thread.anchor as CommentAnchor))
  const threadKey = (threads ?? []).map((thread) => thread.id).join(' ')
  useEffect(() => {
    if (!anyOnText) {
      setRects(new Map())
      return undefined
    }
    let active = true
    void doc
      .invoke<string>('commentMarks')
      .then((answer) => {
        if (active) setRects(new Map(Object.entries(JSON.parse(answer) as Record<string, Bounds[]>)))
      })
      .catch(() => undefined)
    return () => {
      active = false
    }
  }, [doc, revision, anyOnText, threadKey])
  const pendingKey = pending ? JSON.stringify(pending) : ''
  useEffect(() => {
    let active = true
    const anchor = pendingKey ? (JSON.parse(pendingKey) as CommentAnchor) : null
    if (!anchor || !onText(anchor)) {
      setPendingRects([])
      return undefined
    }
    void textRects(doc, anchor)
      .catch(() => [])
      .then((next) => {
        if (active) setPendingRects(next)
      })
    return () => {
      active = false
    }
  }, [doc, revision, pendingKey])
  // The thread on text shown under its lines (Tessera's popover would open over the text).
  const [beside, setBeside] = useState<string | null>(null)
  const besideBox = useRef<HTMLDivElement>(null)
  const closeBeside = useRef<() => void>(() => undefined)
  closeBeside.current = () => {
    if (comments?.selected === beside) comments?.select(null)
    setBeside(null)
    onClosed()
  }
  useEffect(() => {
    if (!beside) return undefined
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) closeBeside.current()
    }
    const press = (event: PointerEvent) => {
      const target = event.target
      if (target instanceof Node && besideBox.current?.contains(target)) return
      if (target instanceof Element && target.closest('.layout-comment-range .kui-comment-flag')) return
      closeBeside.current()
    }
    window.addEventListener('keydown', key)
    window.addEventListener('pointerdown', press, true)
    return () => {
      window.removeEventListener('keydown', key)
      window.removeEventListener('pointerdown', press, true)
    }
  }, [beside])
  const armed = useRef(place)
  armed.current = place
  const cancelNew = comments?.panelProps.onCancelNew
  // The new thread's field closed: a place still asked for is not any more, and the keyboard goes home.
  const writing = pending !== null
  const wasWriting = useRef(writing)
  const closed = useRef(onClosed)
  closed.current = onClosed
  useEffect(() => {
    if (wasWriting.current && !writing) {
      armed.current?.answer(null)
      closed.current()
    }
    wasWriting.current = writing
  }, [writing])
  // A place asked for after the new thread's field already closed (Escape before the place was
  // asked) is not asked any more.
  useEffect(() => {
    if (place && !writing) place.answer(null)
  }, [place, writing])
  // Escape while a place is asked for cancels it, and the new thread with it.
  useEffect(() => {
    if (!place) return undefined
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      place.answer(null)
      cancelNew?.()
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [place, cancelNew])
  if (!comments || !view) return null
  const taken = new Map<string, number>()
  const pins = scene
    ? shown.flatMap((thread) => {
        const spot = pinSpot(thread.anchor as CommentAnchor, scene.rows)
        if (!spot) return []
        const x = (spot.x - view.x) * view.zoom
        const y = (spot.y - view.y) * view.zoom
        if (x < -PIN || y < 0 || x > view.width || y > view.height + PIN) return []
        const key = `${Math.round(x)},${Math.round(y)}`
        const stack = taken.get(key) ?? 0
        taken.set(key, stack + 1)
        return [{ thread: thread.id, x: x + stack * (PIN + 2), y }]
      })
    : []
  const ranges = shown.flatMap((thread) => {
    const boxes = onText(thread.anchor as CommentAnchor) ? rects.get(thread.id) : undefined
    return boxes?.length ? [{ thread: thread.id, boxes: boxes.map((box) => project(view, box)) }] : []
  })
  // The thread beside its mark closed: it is not the selected one any more, so selecting it in the
  // panel shows its place again (H7).
  const closedBeside = (thread: string) => (open: boolean) => {
    if (!open && comments.selected === thread) comments.select(null)
  }
  // Under the thread's last line, from its first character; over its first line when there is no
  // room below.
  const besideRanges = beside ? ranges.find((range) => range.thread === beside) : undefined
  const besideThread = besideRanges ? comments.threadProps(besideRanges.thread) : null
  const besideAt = (() => {
    const boxes = besideRanges?.boxes
    if (!boxes?.length) return null
    const first = boxes[0]!
    const last = boxes[boxes.length - 1]!
    const x = Math.max(4, Math.min(first.x, view.width - 336))
    const below = last.y + last.height + 8
    return below + 200 <= view.height ? { x, y: below, above: false } : { x, y: first.y - 8, above: true }
  })()
  const pendingSpot = pending && scene && !onText(pending) && !pending.ids?.length ? pinSpot(pending, scene.rows) : null
  const press = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!scene || !armed.current) return
    event.preventDefault()
    event.stopPropagation()
    const box = event.currentTarget.getBoundingClientRect()
    const anchor = pageAnchor(scene, view.x + (event.clientX - box.left) / view.zoom, view.y + (event.clientY - box.top) / view.zoom, labels)
    if (!anchor) return
    armed.current.answer(anchor)
    focusComposer()
  }
  return (
    <>
      <div className="layout-comment-pins" data-testid="layout-comment-pins">
        {ranges.map(({ thread, boxes }) => {
          const own = comments.markerProps(thread)
          const props = comments.markerProps(thread, {
            rects: boxes,
            style: { position: 'absolute', left: 0, top: 0 },
            renderThread: undefined,
            onPress: (event) => {
              own?.onPress?.(event)
              if (beside === thread) closeBeside.current()
              else setBeside(thread)
            },
          })
          return props ? (
            <span key={thread} className="layout-comment-range" data-thread={thread} onPointerDown={(event) => event.stopPropagation()}>
              <CommentMarker {...props} />
            </span>
          ) : null
        })}
        {pins.map(({ thread, x, y }) => {
          const props = comments.markerProps(thread, { onThreadOpenChange: closedBeside(thread) })
          return props ? (
            <span key={thread} className="layout-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
              <CommentMarker {...props} />
            </span>
          ) : null
        })}
        {pendingRects.length ? (
          <span className="layout-comment-pending layout-comment-pending-text" data-testid="layout-comment-pending">
            {pendingRects.map((box, index) => {
              const at = project(view, box)
              return <span key={index} className="layout-comment-pending-rect" style={{ left: at.x, top: at.y, width: at.width, height: at.height }} />
            })}
          </span>
        ) : pendingSpot ? (
          <span className="layout-comment-pending layout-comment-pending-spot" data-testid="layout-comment-pending" style={{ left: (pendingSpot.x - view.x) * view.zoom, top: (pendingSpot.y - view.y) * view.zoom }} />
        ) : null}
      </div>
      {besideThread && besideAt ? (
        <div
          ref={besideBox}
          className="layout-comment-beside"
          data-testid="layout-comment-beside"
          data-thread={beside}
          data-above={besideAt.above || undefined}
          style={{ left: besideAt.x, top: besideAt.y }}
          onPointerDown={(event) => event.stopPropagation()}
        >
          <CommentThread {...(besideThread as unknown as CommentThreadProps)} onClose={() => closeBeside.current()} />
        </div>
      ) : null}
      {place ? (
        <div className="layout-comment-place" data-testid="layout-comment-place" onPointerDown={press}>
          <span className="layout-comment-place-hint">{hint}</span>
        </div>
      ) : null}
    </>
  )
}
