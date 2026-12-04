/**
 * The person's view of the layout (Kit UI protocol section 7n, capability `view-state`; Y9): the
 * page in the middle of the view (by its object id) and the camera (`x`, `y`: the view's top-left
 * corner in document pixels; `zoom`), kept by the host per person and device, never in the file.
 * Read once when the layout opens (a remembered page that is gone leaves the view as it opens; the
 * camera belongs to its page); written a second after the view stops changing and when the page
 * goes away. The view options (rulers, guides, units…) are personal preferences kept in the
 * browser (`viewOptions.ts`), not here.
 */
import { useCallback, useEffect, useRef, type RefObject } from 'react'
import { readViewState, writeViewState, type HostConnection, type KitCanvasHandle, type KitCanvasView, type KitEngine } from '@kition/sdk/editor'
import { sceneOf, type Row } from './leases'

export type Camera = { x: number; y: number; zoom: number }
export type LayoutViewState = { v: 1; page?: string; camera?: Camera }

/** How long the view rests before it is written, ms. */
export const VIEW_STATE_PAUSE_MS = 1000

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)

/** A kept view state, or null for anything else (another version, a malformed one). */
export function parseViewState(state: unknown): LayoutViewState | null {
  const value = state as { v?: unknown; page?: unknown; camera?: { x?: unknown; y?: unknown; zoom?: unknown } } | null
  if (!value || typeof value !== 'object' || value.v !== 1) return null
  const out: LayoutViewState = { v: 1 }
  if (typeof value.page === 'string' && value.page) out.page = value.page
  const camera = value.camera
  if (camera && finite(camera.x) && finite(camera.y) && finite(camera.zoom) && camera.zoom > 0) out.camera = { x: camera.x, y: camera.y, zoom: camera.zoom }
  return out
}

/** The page under the middle of `view` (else the nearest one), by its object id. */
export function pageAt(rows: readonly Row[], view: KitCanvasView): string | null {
  const x = view.x + view.width / view.zoom / 2
  const y = view.y + view.height / view.zoom / 2
  let best: { id: string; distance: number } | null = null
  for (const row of rows) {
    if (row.kind !== 'page' || !row.bounds) continue
    const [x0, y0, x1, y1] = row.bounds
    const dx = Math.max(x0 - x, 0, x - x1)
    const dy = Math.max(y0 - y, 0, y - y1)
    const distance = Math.hypot(dx, dy)
    if (!best || distance < best.distance) best = { id: row.id, distance }
  }
  return best?.id ?? null
}

/** Reads the kept view as the layout opens and keeps the person's view as it changes. */
export function useLayoutViewState(host: HostConnection, doc: KitEngine | null, canvas: RefObject<KitCanvasHandle | null>, laidOut: boolean) {
  const path = host.init.document.path
  const keeps = host.files.viewState !== undefined
  const restored = useRef<unknown>(null)
  const ready = useRef(false)
  // Read once per opened document, after the canvas has its first view.
  useEffect(() => {
    if (!keeps || !doc || !laidOut || restored.current === doc) return
    restored.current = doc
    ready.current = false
    let current = true
    void (async () => {
      const kept = parseViewState((await readViewState(host.files, path).catch(() => null))?.state ?? null)
      if (!current) return
      if (kept?.camera && kept.page) {
        const scene = await sceneOf(doc).catch(() => null)
        if (scene?.rows.some((row) => row.kind === 'page' && row.id === kept.page)) {
          canvas.current?.zoomTo(kept.camera.zoom)
          canvas.current?.panTo(kept.camera.x, kept.camera.y)
        }
      }
      ready.current = true
    })()
    return () => {
      current = false
    }
  }, [canvas, doc, host, keeps, laidOut, path])

  const written = useRef<string | null>(null)
  const write = useCallback(async () => {
    if (!keeps || !doc || !ready.current) return
    const view = canvas.current?.view()
    if (!view) return
    const scene = await sceneOf(doc).catch(() => null)
    const page = scene ? pageAt(scene.rows, view) : null
    const state: LayoutViewState = { v: 1, ...(page ? { page } : {}), camera: { x: view.x, y: view.y, zoom: view.zoom } }
    const text = JSON.stringify(state)
    if (text === written.current) return
    written.current = text
    await writeViewState(host.files, path, { state }).catch(() => undefined)
  }, [canvas, doc, host, keeps, path])

  const timer = useRef<number | null>(null)
  const moved = useCallback(() => {
    if (!keeps || !ready.current) return
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      timer.current = null
      void write()
    }, VIEW_STATE_PAUSE_MS)
  }, [keeps, write])

  // The page going away (closed, reloaded, hidden): written at once.
  useEffect(() => {
    const away = () => {
      if (timer.current !== null) window.clearTimeout(timer.current)
      timer.current = null
      void write()
    }
    const hidden = () => {
      if (document.visibilityState === 'hidden') away()
    }
    window.addEventListener('pagehide', away)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', away)
      document.removeEventListener('visibilitychange', hidden)
      away()
    }
  }, [write])
  return { moved }
}
