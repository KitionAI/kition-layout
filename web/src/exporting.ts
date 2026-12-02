/**
 * Export, the kit's part of the shared export dialog (KitCommon CM-F): what `file.export` is
 * asked for, and the files its answer holds, named beside the document as Layout names them (a
 * picture per page numbered, an alternate layout's pages with its name). The dialog, the host's
 * write and the notice are the SDK's. Nothing here reaches the engine or the host, so it is tested
 * on its own (`node --test src/exporting.test.mjs`).
 */

/** The formats, as `kit.json` `exports[].extension` declares them. */
export const FORMATS = ['pdf', 'png', 'jpg', 'html', 'idml', 'epub'] as const
export type Format = (typeof FORMATS)[number]

/** Each format's file extension. */
export const EXTENSION: Record<Format, string> = { pdf: 'pdf', png: 'png', jpg: 'jpg', html: 'html', idml: 'idml', epub: 'epub' }

/** The formats each of `file.export`'s format parameters applies to (its schema's `Formats:`). */
const APPLIES: Readonly<Record<string, readonly Format[]>> = {
  pages: ['pdf', 'png', 'jpg'],
  sizes: ['png', 'jpg'],
  dpi: ['png', 'jpg'],
  quality: ['jpg'],
  background: ['png', 'jpg'],
  bleed: ['pdf', 'png', 'jpg'],
  spreads: ['pdf'],
  cropMarks: ['pdf'],
  bleedMarks: ['pdf'],
  pageInfo: ['pdf'],
  standard: ['pdf'],
  compressImages: ['pdf'],
  tagged: ['pdf'],
  title: ['pdf', 'epub', 'html'],
  author: ['pdf', 'epub'],
  language: ['epub', 'html'],
  cover: ['epub'],
  fixedLayout: ['epub'],
  embedImages: ['idml'],
}

/**
 * The call for the dialog's values: `file.export` with the format and only the parameters that
 * apply to it, never a path (the host writes the file). JPEG has no transparency: a transparent
 * background left from PNG is the paper.
 */
export function exportRequest(values: Record<string, unknown>): { command: string; params: Record<string, unknown> } {
  const format = String(values.format) as Format
  const params: Record<string, unknown> = { format }
  for (const [name, value] of Object.entries(values)) {
    if (name === 'format' || name === 'path' || value === undefined || value === null || value === '') continue
    const formats = APPLIES[name]
    if (formats && !formats.includes(format)) continue
    if (name === 'background' && value === 'transparent' && format === 'jpg') continue
    params[name] = value
  }
  return { command: 'file.export', params }
}

/** A successful host write must identify the file it committed. */
export function requireWrittenPath(path: unknown, missing: string): string {
  if (typeof path !== 'string' || !path.trim()) throw new Error(missing)
  return path
}

export function decodeBase64(base64: string): Uint8Array {
  return Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
}

/** The file in an engine answer: `data` or `base64` (base64), or `text`; null without one. */
export function bytesOf(answer: Record<string, unknown> | null | undefined): Uint8Array | null {
  if (!answer) return null
  if (typeof answer.data === 'string') return decodeBase64(answer.data)
  if (typeof answer.base64 === 'string') return decodeBase64(answer.base64)
  if (typeof answer.text === 'string') return new TextEncoder().encode(answer.text)
  return null
}

/** The document's name without its extension. */
export function exportStem(name: string): string {
  return name.replace(/\.[^.]+$/, '').trim() || 'Untitled'
}

/** A layout name as part of a file name. */
const safe = (name: string) => name.replace(/[\\/:*?"<>|]+/g, '-').trim() || 'size'

/** A picture `file.export` answers: its page (from 1), its alternate layout's name, its bytes in base64. */
type Picture = { id: string; page: number; layout: string | null }

/**
 * The files of an answer, named after the document (`stem`): one file as `Stem.ext`; pictures of
 * several pages each with its page (`Stem-2.png`), an alternate layout's with its name
 * (`Stem-Square.png`, and its page when the layout gives several). `layouts` is how many layouts
 * the document has (the original and its alternates).
 */
export async function exportedFiles(answer: Record<string, unknown>, stem: string, format: Format, layouts: number, takeOutput: (id: string) => Promise<Uint8Array>, completed?: (fraction: number) => void): Promise<Array<{ name: string; bytes: Uint8Array }>> {
  const pictures = Array.isArray(answer.outputs) ? (answer.outputs as Picture[]) : []
  if (!pictures.length) {
    const bytes = bytesOf(answer)
    if (!bytes) throw new Error(`the ${format} export answered no file`)
    return [{ name: `${stem}.${EXTENSION[format]}`, bytes }]
  }
  const perLayout = (layout: string | null) => pictures.filter((file) => file.layout === layout).length
  const files = []
  for (const file of pictures) {
    const named = layouts > 1 && file.layout != null
    const numbered = named ? perLayout(file.layout) > 1 : layouts < 2 || perLayout(null) > 1
    const suffix = `${named ? `-${safe(file.layout ?? '')}` : ''}${numbered ? `-${file.page}` : ''}`
    files.push({ name: `${stem}${suffix}.${EXTENSION[format]}`, bytes: await takeOutput(file.id) })
    completed?.(files.length / pictures.length)
  }
  return files
}
