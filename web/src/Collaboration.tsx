import { createPortal } from 'react-dom'
import { useEffect, useState } from 'react'
import {
  CollaborationOverlay,
  usePresence,
  type CollaborationLocate,
  type HostConnection,
  type KitCanvasView,
  type KitEngine,
} from '@kition/sdk/editor'
import { parseScope, sceneOf, type Bounds, type Scene } from './leases'

export function Collaboration({
  doc,
  host,
  revision,
  selection,
  view,
}: {
  doc: KitEngine
  host: HostConnection
  revision: number
  selection: unknown
  view: KitCanvasView | null
}) {
  const [scene, setScene] = useState<Scene | null>(null)
  const [positions, setPositions] = useState<Map<string, Bounds[]>>(new Map())
  const { peers } = usePresence(host, scene?.presence)
  useEffect(() => {
    let active = true
    void sceneOf(doc).then((next) => {
      if (active) setScene(next)
    })
    return () => {
      active = false
    }
  }, [doc, revision, selection])
  useEffect(() => {
    let active = true
    const targets = new Set(
      peers
        .flatMap((peer) => [peer.caret ?? peer.textRange?.focus, peer.textRange])
        .filter(Boolean)
        .map((at) => JSON.stringify(at)),
    )
    void Promise.all(
      [...targets].map(async (key) => {
        const target = JSON.parse(key)
        const row = scene?.rows.find((row) => row.id === (target.focus ?? target).object && (row.cell || row.note !== undefined))
        const request = row ? JSON.stringify({ target, cell: row.cell, note: row.note, story: row.story }) : key
        const rects = JSON.parse(await doc.invoke<string>('collaborationText', request)) as Bounds[] | null
        return [key, rects ?? []] as const
      }),
    ).then((entries) => {
      if (active) setPositions(new Map(entries))
    })
    return () => {
      active = false
    }
  }, [doc, peers, scene])
  const locate: CollaborationLocate = (target) => {
    if (!view || !scene) return null
    const project = ([x, y, right, bottom]: Bounds) => ({
      x: (x - view.x) * view.zoom,
      y: (y - view.y) * view.zoom,
      width: (right - x) * view.zoom,
      height: (bottom - y) * view.zoom,
    })
    if (typeof target !== 'string') return positions.get(JSON.stringify(target))?.map(project) ?? null
    const scope = parseScope(target)
    const id = scope?.type === 'object' ? scope.id : (scope?.page.replace(/^order:/, '') ?? target)
    const instances = scene.rows.filter((r) => r.id === id)
    const geometry = instances.flatMap((r) => (r.bounds ? [project(r.bounds)] : []))
    if (geometry.length) return geometry
    const row = instances[0]
    const visible = scene.rows.filter(
      (r) => r.bounds && (r.layer === id || row?.frames?.includes(r.id) || (id === 'layout' && r.kind === 'spread')),
    )
    return visible.flatMap((r) => (r.bounds ? [project(r.bounds)] : []))
  }
  const locateDefinition: CollaborationLocate = (target) => {
    if (!scene || typeof target !== 'string') return null
    const scope = parseScope(target)
    const row = scene.rows.find((row) => row.id === (scope?.type === 'object' ? scope.id : target))
    if (!row?.name || !['paragraph', 'character', 'object', 'swatch'].includes(row.kind)) return null
    const prefix = row.kind === 'swatch' ? 'layout-swatch' : `layout-${row.kind}-style`
    const element = document.querySelector(`[data-testid="${CSS.escape(prefix + '-' + row.name)}"]`)
    const rect = element?.getBoundingClientRect()
    if (!rect?.width || !rect.height) return null
    return { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
  }
  return (
    <>
      <CollaborationOverlay locate={locate} />
      {createPortal(
        <div style={{ position: 'fixed', inset: 0, pointerEvents: 'none', zIndex: 5 }}>
          <CollaborationOverlay locate={locateDefinition} />
        </div>,
        document.body,
      )}
    </>
  )
}
