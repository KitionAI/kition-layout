/** File › Save as Kition Layout (Y8): an IDML package opens read-only as an import; the layout is written as a `.klayout` beside it. */
/** Whether the file open is not a Kition layout (an IDML package opened as an import). */
export function otherFormat(path: string) {
  return !!path && !path.toLowerCase().endsWith('.klayout')
}

/** Where Save as Kition Layout writes: beside the file, its name with `.klayout`. */
export function layoutPathFor(path: string, name: string) {
  const folder = path.includes('/') ? path.slice(0, path.lastIndexOf('/') + 1) : ''
  const base = (name || path.slice(path.lastIndexOf('/') + 1)).replace(/\.[^./]+$/, '') || 'Layout'
  return `${folder}${base}.klayout`
}
