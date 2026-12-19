/**
 * Placed files (images, PDF, PSD, TIFF, EPS) in the host's asset store (Kit UI protocol 7k,
 * `asset.put` and `asset.get`; the kit asset standard). The layout refers to a placed file by an
 * asset reference (`asset`: `kition-asset:<sha256>`, with its type, name and size) beside its pixel
 * size, page and link; the file, a change and a KDM state never hold the bytes. On the person's machine the host keeps them in the
 * workspace's `.kition/objects/`, on Kition One in its object store.
 *
 * - Placing (Place…, a paste, a drop, the Links panel's relink: `file.place`, `place.load`,
 *   `table.placeGraphic` with bytes) keeps the bytes in the host's store first, then runs the
 *   command. A host without the asset store takes no placed file: the command is refused with a
 *   notice ([`PlacedFilesUnavailable`]); the bytes never go into the layout instead.
 * - Whatever the engine placed itself (a file placed by path, an IDML package's images, a paste
 *   from another layout) is kept in the host's store after the change ([`keepHeld`]).
 * - The engine draws, exports and checks placed files from their bytes: the bytes of every
 *   reference it lacks (a file opened, a collaborator's change, an undo) are read from the host and
 *   handed to it ([`feedEngine`]), not an edit, never saved.
 *
 * The host's services come in as an [`AssetStore`], so this module runs without a browser in
 * `assets.test.mjs`.
 */
export type AssetStore = {
  keeps(): boolean
  put(bytes: Uint8Array, mime: string, name?: string): Promise<string | null>
  get(ref: string): Promise<{ bytes: ArrayBuffer; mime: string } | null>
}

/** What of the engine the asset flow uses (its own document methods). */
export type AssetEngine = {
  /** References whose bytes the engine lacks. */
  wanted(): Promise<string[]>
  /** Hands the engine bytes for a reference; whether they were new to it. */
  give(ref: string, bytes: Uint8Array): Promise<boolean>
  /** `[reference, mime]` of what the engine holds bytes for. */
  held(): Promise<[string, string][]>
  /** The bytes the engine holds for a reference. */
  bytesOf(ref: string): Promise<Uint8Array>
}

/** Commands that bring a placed file's bytes into the layout. */
export const PLACING = new Set(['file.place', 'place.load', 'table.placeGraphic', 'place.drop'])

/** A placed file refused because the host keeps no assets; its message is the person's notice. */
export class PlacedFilesUnavailable extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'PlacedFilesUnavailable'
  }
}

export const MEDIA_TYPES: Record<string, string> = {
  mp4: 'video/mp4', m4v: 'video/mp4', mov: 'video/quicktime', webm: 'video/webm', ogv: 'video/ogg',
  mp3: 'audio/mpeg', m4a: 'audio/mp4', wav: 'audio/wav', ogg: 'audio/ogg', oga: 'audio/ogg', aac: 'audio/aac',
}

const TYPES: Record<string, string> = {
  ...MEDIA_TYPES,
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  bmp: 'image/bmp',
  tif: 'image/tiff',
  tiff: 'image/tiff',
  svg: 'image/svg+xml',
  pdf: 'application/pdf',
  ai: 'application/pdf',
  psd: 'image/vnd.adobe.photoshop',
  eps: 'application/postscript',
}

/** A placed file's type from its name. */
export function mimeOf(name: string | undefined) {
  const extension = name?.split('.').pop()?.toLowerCase() ?? ''
  return TYPES[extension] ?? 'application/octet-stream'
}

function bytesOfBase64(base64: string) {
  const text = atob(base64)
  const out = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) out[i] = text.charCodeAt(i)
  return out
}

/**
 * Before a placing command runs: its bytes (`base64`) go to the host's store. Refuses with
 * `unavailable` (the notice) when the host keeps no assets. A command without bytes (a path the
 * engine reads, a graphic already in the layout) needs only the store.
 */
export async function keepPlaced(store: AssetStore | null, command: string, params: Record<string, unknown>, unavailable: string) {
  if (!PLACING.has(command)) return
  if (!store || !store.keeps()) throw new PlacedFilesUnavailable(unavailable)
  if (typeof params.base64 !== 'string') return
  const name = typeof params.name === 'string' ? params.name : undefined
  const ref = await store.put(bytesOfBase64(params.base64), mimeOf(name), name)
  if (!ref) throw new PlacedFilesUnavailable(unavailable)
}

/** Keeps in the host's store every placed file whose bytes the engine has and the host may not. */
export async function keepHeld(store: AssetStore | null, engine: AssetEngine, kept: Set<string>) {
  if (!store || !store.keeps()) return 0
  let count = 0
  for (const [ref, mime] of await engine.held()) {
    if (kept.has(ref)) continue
    const bytes = await engine.bytesOf(ref)
    if (!bytes.byteLength) continue
    if (await store.put(bytes, mime || 'application/octet-stream')) {
      kept.add(ref)
      count++
    }
  }
  return count
}

/** Hands the engine the bytes of every placed file it lacks and the host has; whether it took any. */
export async function feedEngine(store: AssetStore | null, engine: AssetEngine, kept: Set<string>) {
  if (!store || !store.keeps()) return false
  let took = false
  for (const ref of await engine.wanted()) {
    const asset = await store.get(ref).catch(() => null)
    if (!asset) continue
    kept.add(ref)
    if (await engine.give(ref, new Uint8Array(asset.bytes)).catch(() => false)) took = true
  }
  return took
}
