/**
 * Comments on a layout (KitCommon CM-C; the engine's `comment.*`, Y5): the frame's comments button
 * and panel come from `commentOptions`; this draws the pins. A thread on items sits at a point
 * from the first item's top-left corner (its top-right corner without one), so it follows the item
 * when it moves; a thread on a page sits at its point on that page. Editorial notes (`note.*`)
 * live in the text and are not comments.
 */
import { useEffect, useState } from 'react'
import { CommentMarker, useFrameComments, type CommentAnchor, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import { sceneOf, type Bounds, type Row, type Scene } from './leases'

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24

/** Where a thread's anchor is, in document pixels; null when its items and page are gone. */
export function pinSpot(anchor: CommentAnchor, rows: readonly Row[]): { x: number; y: number } | null {
  const bounds = (id: string): Bounds | undefined => rows.find((row) => row.id === id)?.bounds
  const point = anchor.point
  for (const id of anchor.ids ?? []) {
    const box = bounds(id)
    if (!box) continue
    return point ? { x: box[0] + point.x, y: box[1] + point.y } : { x: box[2], y: box[1] }
  }
  const page = anchor.page ? bounds(anchor.page) : undefined
  if (page && point) return { x: page[0] + point.x, y: page[1] + point.y }
  return null
}

/** The anchor of a new thread: the selected items, else the middle of the view on its page. */
export function selectionAnchor(scene: Scene, view: KitCanvasView | null, label: { item: (name: string) => string; page: (page: number) => string }): CommentAnchor | null {
  const items = scene.rows.filter((row) => row.kind === 'item' && scene.presence.selection.includes(row.id)).slice(0, 100)
  if (items.length) return { ids: items.map((row) => row.id), ...(items[0]?.page ? { page: items[0].page } : {}), label: label.item(items[0]?.name ?? '') }
  if (!view) return null
  const x = view.x + view.width / view.zoom / 2
  const y = view.y + view.height / view.zoom / 2
  const page =
    scene.rows.find((row) => row.kind === 'page' && row.bounds && row.bounds[0] <= x && x <= row.bounds[2] && row.bounds[1] <= y && y <= row.bounds[3]) ??
    scene.rows.find((row) => row.kind === 'page' && row.bounds)
  if (!page?.bounds) return null
  const inside = { x: Math.round(Math.min(Math.max(x, page.bounds[0]), page.bounds[2]) - page.bounds[0]), y: Math.round(Math.min(Math.max(y, page.bounds[1]), page.bounds[3]) - page.bounds[1]) }
  return { page: page.id, point: inside, label: label.page((page.index ?? 0) + 1) }
}

export function CommentPins({ doc, view, revision }: { doc: KitEngine; view: KitCanvasView | null; revision: number }) {
  const comments = useFrameComments()
  const [scene, setScene] = useState<Scene | null>(null)
  // The scene is read only while a thread shows: without one, a change (a typed key) asks the
  // engine nothing for pins.
  const pinned = Boolean(comments?.threads.some((thread) => !thread.resolved))
  useEffect(() => {
    if (!pinned) return undefined
    let active = true
    void sceneOf(doc)
      .then((next) => {
        if (active) setScene(next)
      })
      .catch(() => undefined)
    return () => {
      active = false
    }
  }, [doc, revision, pinned])
  if (!comments || !view || !scene || !comments.threads.length) return null
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    if (thread.resolved) return []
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
  if (!pins.length) return null
  return (
    <div className="layout-comment-pins" data-testid="layout-comment-pins">
      {pins.map(({ thread, x, y }) => {
        const props = comments.markerProps(thread)
        return props ? (
          <span key={thread} className="layout-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
            <CommentMarker {...props} />
          </span>
        ) : null
      })}
    </div>
  )
}
