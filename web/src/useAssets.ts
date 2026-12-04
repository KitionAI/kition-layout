/** The editor's side of placed files in the host's asset store (`assets.ts`): wired to the SDK. */
import { useEffect, useMemo, useRef, type RefObject } from 'react'
import { createKitStrings, getAsset, hostKeepsAssets, putAsset, type HostConnection, type KitCanvasHandle, type KitEngine } from '@kition/sdk/editor'
import { feedEngine, keepHeld, keepPlaced, PlacedFilesUnavailable, type AssetEngine, type AssetStore } from './assets'
import { CATALOGS } from './strings'

/** How long the document rests after a change before the asset hand-over asks the engine. */
const SYNC_REST_MS = 250

export function useLayoutAssets(doc: KitEngine | null, host: HostConnection, revision: number, canvas: RefObject<KitCanvasHandle | null>) {
  const store = useMemo<AssetStore>(
    () => ({
      keeps: () => hostKeepsAssets(host),
      put: (bytes, mime, name) => putAsset(host, bytes, mime, name),
      get: (ref) => getAsset(host, ref),
    }),
    [host],
  )
  const engine = useMemo<AssetEngine | null>(
    () =>
      doc && {
        wanted: async () => JSON.parse(await doc.invoke<string>('wantedAssets')) as string[],
        give: (ref, bytes) => doc.invoke<boolean>('addAsset', ref, bytes),
        held: async () => JSON.parse(await doc.invoke<string>('heldAssets')) as [string, string][],
        bytesOf: (ref) => doc.invoke<Uint8Array>('assetBytesOf', ref),
      },
    [doc],
  )
  const kept = useRef(new Set<string>())
  useEffect(() => {
    kept.current = new Set()
    if (!doc || host.readOnly) return
    const t = createKitStrings(CATALOGS, host.init.locale)
    const execute = doc.execute.bind(doc)
    doc.execute = async (command, params = {}, origin, agent) => {
      try {
        await keepPlaced(store, command, params, t('placedFilesUnavailable'))
      } catch (error) {
        if (error instanceof PlacedFilesUnavailable) host.notify({ level: 'warning', title: error.message })
        throw error
      }
      return execute(command, params, origin, agent)
    }
    return () => {
      doc.execute = execute
    }
  }, [doc, host, store])
  // Whether a pointer button is held in the editor: the hand-over waits for its release.
  const pointerHeld = useRef(false)
  useEffect(() => {
    const down = () => {
      pointerHeld.current = true
    }
    const up = () => {
      pointerHeld.current = false
    }
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('pointerup', up, true)
    window.addEventListener('pointercancel', up, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('pointerup', up, true)
      window.removeEventListener('pointercancel', up, true)
    }
  }, [])
  // After a change (a placed file, a paste, an IDML import, a collaborator's change, an undo):
  // what the engine placed itself goes to the host's store, and what it lacks comes from there.
  // Once the document rests and no button is held: typing and a drag's previews move the revision
  // on every key and frame, and their pictures come first, with nothing else asked of the engine.
  useEffect(() => {
    if (!doc || !engine) return
    let open = true
    let rest: number | undefined
    const sync = async () => {
      if (!host.readOnly) await keepHeld(store, engine, kept.current).catch(() => 0)
      const took = await feedEngine(store, engine, kept.current).catch(() => false)
      if (took && open) {
        await doc.refreshInfo().catch(() => undefined)
        canvas.current?.retryRender()
      }
    }
    const later = () => {
      if (open) rest = window.setTimeout(() => void sync(), SYNC_REST_MS)
    }
    if (pointerHeld.current) window.addEventListener('pointerup', later, { once: true, capture: true })
    else later()
    return () => {
      open = false
      window.clearTimeout(rest)
      window.removeEventListener('pointerup', later, { capture: true })
    }
  }, [doc, engine, store, host, revision, canvas])
}
