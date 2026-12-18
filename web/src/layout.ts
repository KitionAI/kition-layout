import type { KitEngineInfo, RasterRect } from '@kition/sdk/editor'
import type { StyleDefs } from './panels/styleRules'
import type { SectionInfo } from './dialogs/pages'
import type { KdmColor } from './panels/colors'

/** A page in spread coordinates (points), as the engine reports it. */
export type Page = {
  index: number
  name: string
  bounds: [number, number, number, number]
  parent: string | null
  margins: { top: number; bottom: number; inside: number; outside: number } | null
  columns: number
  /** The swatch of the page's background (a locked rectangle on its parent), if any. */
  background: string | null
}
/** An object on a spread; groups hold their children. `name` only when a person named it. */
export type Item = {
  id: number
  name?: string
  /** `group`, `textPath`, `textFrame`, `image`, `rectangle`, `ellipse`, `polygon`, `line` or `path`. */
  kind: string
  layer: number
  bounds: [number, number, number, number]
  fill: string
  stroke: { swatch: string; width: number }
  locked: boolean
  hidden: boolean
  /** A text frame's columns. */
  columns?: number
  story?: number
  asset?: number
  children?: Item[]
  /** Its object style, and whether it differs from it in a part the style includes (the "+"). */
  objectStyle?: string
  styleOverride?: boolean
}
export type Spread = {
  index: number
  /** Where the spread sits on the canvas, in document pixels. */
  area: RasterRect
  pages: Page[]
  items: Item[]
  /** Spread x of the area's left edge (its leftmost page). */
  left: number
  /** Its ruler guides a person can take (shown, unlocked), as the engine reports them. */
  guides: unknown[]
}
export type Layer = { id: number; name: string; hidden?: boolean; locked: boolean; color: number[]; printable?: boolean }
/** A story; `words` and `oversetChars` (the characters that do not fit) for the status bar. */
export type Story = { id: number; frames: number[]; overset: boolean; preview: string; length: number; words?: number; oversetChars?: number }
/** A swatch's colour (`inspect().colors`, unnamed ones too): as the screen shows it (`hex`), and as stored (`color`, a `kdm.Color`). */
export type ColorValue = {
  hex?: string
  color?: KdmColor
  /** A colour swatch printed as a spot ink (Swatch Options). */
  spot?: boolean
  /** A tint swatch's base swatch and tint (0 to 1). */
  base?: string
  tint?: number
  /** How many objects and runs of text use it. */
  uses?: number
  /** A gradient swatch's kind and stops: each stop's colour, location and midpoint to the next, as ratios (1 for 100%). */
  gradient?: { kind: string; stops: Array<{ hex?: string; color?: KdmColor; location: number; midpoint: number }> }
}
export type SwatchInfo = { name: string; kind: string; color: string | null; locked: boolean }
/** A parent spread: its label (`A-Parent`), prefix and name, the parent it is based on (a label), its page and object counts. */
export type ParentInfo = { id: number; label: string | null; prefix?: string | null; name?: string | null; basedOn?: string | null; pages?: number; items: number }
/** The original layout (`name` null) and each alternate layout: a size of the document. */
export type LayoutInfo = { name: string | null; firstPage: number; pages: number; width: number; height: number }

/** What the editor reads from the engine's `inspect()`. */
export type DocumentInfo = {
  /** The canvas in document pixels: the spreads and the engine's margin of pasteboard around them. Scrolling stops at it. */
  canvas: RasterRect
  spreads: Spread[]
  pageCount: number
  selected: number
  selection: number[]
  textRange?: { story?: number; anchor?: number; focus?: number; cell?: unknown } | null
  selectedText: string
  editingText: boolean
  /** Table cells are selected (Esc out of a cell's text): not typing, the letter keys choose tools. */
  cellsSelected: boolean
  /** The story the text cursor or text selection is in (null when not editing text). */
  textStory: number | null
  layers: Layer[]
  activeLayer: number | null
  swatches: string[]
  swatchColors: SwatchInfo[]
  /** Every swatch's colour by name, the unnamed (hidden) ones too. */
  colors: Record<string, ColorValue>
  paragraphStyles: string[]
  characterStyles: string[]
  stories: Story[]
  parents: ParentInfo[]
  layouts: LayoutInfo[]
  settings: { pageWidth: number; pageHeight: number; facingPages: boolean; intent: string }
  tool: string
  /** The selected frame's placed graphic is selected, not the frame. */
  selectionContent: boolean
  /** Direct Selection's selected anchor points, `[item, subpath, anchor]`. */
  selectedAnchors: Array<[number, number, number]>
  /** The key object Align aligns to (one of the selected objects), if any. */
  keyObject: number | null
  /** The graphics in the place cursor, the one a click places first. */
  placeQueue: PlaceQueued[]
  /** Each paragraph and character style's settings (the style options). */
  styleDefs: StyleDefs
  /** The canvas shows the parent spreads, and `spreads` lists them (editing a parent). */
  editingParents: boolean
  /** The numbering sections, each from its first page. */
  sections: SectionInfo[]
}

/** A graphic waiting in the place cursor. */
export type PlaceQueued = { asset: number; name: string; width: number; height: number }

type Inspected = {
  pageCount?: number
  spreads?: Array<{ index?: number; pages?: Array<Partial<Omit<Page, 'bounds'>> & { area?: Area }>; items?: InspectedItem[] }>
  canvas?: { spreads?: Array<{ x: number; y: number; width: number; height: number; guides?: unknown[] }> }
  selection?: { selectedText?: string; items?: number[]; text?: { story?: number; anchor?: number; focus?: number; cell?: unknown } | null; cells?: unknown; anchors?: Array<[number, number, number]> }
  layers?: Layer[]
  activeLayer?: number
  swatches?: string[]
  swatchColors?: SwatchInfo[]
  colors?: Record<string, ColorValue>
  paragraphStyles?: string[]
  characterStyles?: string[]
  stories?: Story[]
  parents?: ParentInfo[]
  layouts?: LayoutInfo[]
  settings?: Partial<DocumentInfo['settings']>
  tool?: string
  selectionContent?: boolean
  keyObject?: number | null
  placeQueue?: PlaceQueued[]
  styleDefs?: StyleDefs
  editingParents?: boolean
  sections?: SectionInfo[]
}

/** The label an object without a name shows, by its kind (the words `inspect()` reads), for `p()`. */
const KIND_LABELS: Record<string, string> = {
  group: '<group>',
  textPath: '<text path>',
  textFrame: '<text frame>',
  image: '<image>',
  rectangle: '<rectangle>',
  ellipse: '<ellipse>',
  polygon: '<polygon>',
  line: '<line>',
  path: '<path>',
}
export const kindLabel = (kind: string) => KIND_LABELS[kind] ?? kind

const NO_BOUNDS: [number, number, number, number] = [0, 0, 0, 0]

/** What the engine reads a page or an object covers: `{x, y, width, height}` in spread points. */
type Area = { x: number; y: number; width: number; height: number }
/** An object as `inspect()` lists it. */
type InspectedItem = Omit<Item, 'bounds' | 'children'> & { area?: Area; children?: InspectedItem[] }

/** An area as the editor's box `[x0, y0, x1, y1]`. */
const box = (area: Area | undefined): [number, number, number, number] => (area ? [area.x, area.y, area.x + area.width, area.y + area.height] : NO_BOUNDS)

const listedItem = ({ area, children, ...rest }: InspectedItem): Item => ({ ...rest, bounds: box(area), ...(children ? { children: children.map(listedItem) } : {}) })

export function describe(info: KitEngineInfo): DocumentInfo {
  const inspected = info.inspected as Inspected
  const placed = inspected.canvas?.spreads ?? []
  return {
    canvas: { x0: 0, y0: 0, x1: info.width, y1: info.height },
    spreads: (inspected.spreads ?? []).map((spread, index) => {
      const at = placed[index] ?? { x: 0, y: 0, width: info.width, height: info.height }
      const pages: Page[] = (spread.pages ?? []).map((page, pageIndex) => ({
        index: page.index ?? pageIndex,
        name: page.name ?? '',
        bounds: box(page.area),
        parent: page.parent ?? null,
        margins: page.margins ?? null,
        columns: page.columns ?? 1,
        background: page.background ?? null,
      }))
      return {
        index: spread.index ?? index,
        area: { x0: at.x, y0: at.y, x1: at.x + at.width, y1: at.y + at.height },
        pages,
        items: (spread.items ?? []).map(listedItem),
        left: pages.length ? Math.min(...pages.map((page) => page.bounds[0])) : 0,
        guides: placed[index]?.guides ?? [],
      }
    }),
    pageCount: inspected.pageCount ?? 0,
    selected: inspected.selection?.items?.length ?? 0,
    selection: inspected.selection?.items ?? [],
    textRange: inspected.selection?.text ?? null,
    selectedText: inspected.selection?.selectedText ?? '',
    editingText: inspected.selection?.text != null,
    cellsSelected: inspected.selection?.cells != null,
    textStory: inspected.selection?.text?.story ?? null,
    layers: inspected.layers ?? [],
    activeLayer: inspected.activeLayer ?? null,
    swatches: inspected.swatches ?? [],
    swatchColors: inspected.swatchColors ?? (inspected.swatches ?? []).map((name) => ({ name, kind: 'color', color: null, locked: false })),
    colors: inspected.colors ?? {},
    paragraphStyles: inspected.paragraphStyles ?? [],
    characterStyles: inspected.characterStyles ?? [],
    stories: inspected.stories ?? [],
    parents: inspected.parents ?? [],
    layouts: inspected.layouts ?? [],
    settings: { pageWidth: 612, pageHeight: 792, facingPages: false, intent: 'print', ...inspected.settings },
    tool: inspected.tool ?? 'selection',
    selectionContent: inspected.selectionContent ?? false,
    selectedAnchors: inspected.selection?.anchors ?? [],
    keyObject: inspected.keyObject ?? null,
    placeQueue: inspected.placeQueue ?? [],
    styleDefs: inspected.styleDefs ?? { paragraph: [], character: [] },
    editingParents: inspected.editingParents ?? false,
    sections: inspected.sections ?? [],
  }
}

/** Spread point (points) to document pixels. */
export function toDocument(spread: Spread, x: number, y: number) {
  return { x: spread.area.x0 + x - spread.left, y: spread.area.y0 + y }
}

/** The spread whose canvas area holds document pixel (`x`, `y`), else the nearest one. */
export function spreadAt(info: DocumentInfo, x: number, y: number): Spread | null {
  let best: Spread | null = null
  let distance = Number.POSITIVE_INFINITY
  for (const spread of info.spreads) {
    const { x0, y0, x1, y1 } = spread.area
    const dx = x < x0 ? x0 - x : x > x1 ? x - x1 : 0
    const dy = y < y0 ? y0 - y : y > y1 ? y - y1 : 0
    const d = Math.hypot(dx, dy)
    if (d < distance) {
      distance = d
      best = spread
    }
  }
  return best
}

/** Every item of a spread, front first, with its depth in groups (for the Layers panel). */
export function flatten(items: readonly Item[], depth = 0, out: Array<{ item: Item; depth: number }> = []) {
  for (let i = items.length - 1; i >= 0; i -= 1) {
    const item = items[i]
    out.push({ item, depth })
    if (item.children?.length) flatten(item.children, depth + 1, out)
  }
  return out
}

/** The item with `id` in the document, searching groups. */
export function findItem(info: DocumentInfo, id: number): { item: Item; spread: Spread } | null {
  const search = (items: readonly Item[]): Item | null => {
    for (const item of items) {
      if (item.id === id) return item
      const inner = item.children ? search(item.children) : null
      if (inner) return inner
    }
    return null
  }
  for (const spread of info.spreads) {
    const item = search(spread.items)
    if (item) return { item, spread }
  }
  return null
}

/**
 * Tools the rail leaves out: those that need panels this editor does not have yet, and the empty
 * ones (Free Transform, Measure and Vertical Type on a Path do nothing in the engine yet).
 */
export const HIDDEN_TOOLS = ['note', 'colorTheme', 'contentCollector', 'contentPlacer', 'freeTransform', 'measure', 'verticalTypeOnPath']
