/**
 * Layout's tool rail: the engine's tools, each with an icon of its own. The shared rules give one
 * icon to every tool whose icon name starts alike (the pen and the pencil, the three frame tools,
 * the type tools), so tools that do different things looked the same on the rail and in their
 * flyouts. The tooltips stay the tools' names with their keys.
 */
import { ToolRail, toolIcon, useKitEditor, useKitTools } from '@kition/sdk/editor'
import {
  BlendIcon,
  CircleIcon,
  CircleXIcon,
  EraserIcon,
  FileIcon,
  GapHorizontalIcon,
  GradientIcon,
  HandIcon,
  HexagonIcon,
  MinusIcon,
  MousePointer2Icon,
  PackageIcon,
  ParallelogramIcon,
  PaletteIcon,
  PencilIcon,
  PenToolIcon,
  PentagonIcon,
  PipetteIcon,
  RotateCwIcon,
  RulerIcon,
  ScalingIcon,
  ScissorsIcon,
  SplineIcon,
  SplinePointerIcon,
  SquareIcon,
  SquareMinusIcon,
  SquarePlusIcon,
  SquareXIcon,
  StampIcon,
  StickyNoteIcon,
  TextOnPathIcon,
  TypeIcon,
  TypeOutlineIcon,
  VectorSquareIcon,
  WavesHorizontalIcon,
  ZoomInIcon,
} from '@kition/tessera/icons/react'

type Icon = ReturnType<typeof toolIcon>

/**
 * Each tool's icon, by tool id. Tools in one flyout differ: Selection is the solid arrow, Direct
 * Selection the arrow on a path; the anchor tools show a point with a plus or a minus; frames are
 * crossed shapes (an empty frame's X) and shapes plain ones.
 */
export const LAYOUT_TOOL_ICONS: Readonly<Record<string, Icon>> = {
  selection: MousePointer2Icon,
  directSelection: SplinePointerIcon,
  page: FileIcon,
  gap: GapHorizontalIcon,
  contentCollector: PackageIcon,
  contentPlacer: StampIcon,
  type: TypeIcon,
  typeOnPath: TextOnPathIcon,
  verticalType: TypeOutlineIcon,
  verticalTypeOnPath: TextOnPathIcon,
  line: MinusIcon,
  pen: PenToolIcon,
  addAnchor: SquarePlusIcon,
  deleteAnchor: SquareMinusIcon,
  convertDirection: SplineIcon,
  pencil: PencilIcon,
  smooth: WavesHorizontalIcon,
  erase: EraserIcon,
  rectangleFrame: SquareXIcon,
  ellipseFrame: CircleXIcon,
  polygonFrame: PentagonIcon,
  rectangle: SquareIcon,
  ellipse: CircleIcon,
  polygon: HexagonIcon,
  scissors: ScissorsIcon,
  freeTransform: VectorSquareIcon,
  rotate: RotateCwIcon,
  scale: ScalingIcon,
  shear: ParallelogramIcon,
  gradientSwatch: GradientIcon,
  gradientFeather: BlendIcon,
  note: StickyNoteIcon,
  colorTheme: PaletteIcon,
  eyedropper: PipetteIcon,
  measure: RulerIcon,
  hand: HandIcon,
  zoom: ZoomInIcon,
}

/** A tool's icon: Layout's own, else the shared rule's for its icon name. */
export function layoutToolIcon(id: string, icon: string): Icon {
  return LAYOUT_TOOL_ICONS[id] ?? toolIcon(icon, id)
}

/** The rail of the engine's tools less `hidden`, as `EngineToolRail` draws it, with Layout's icons. */
export function LayoutToolRail({ hidden = [] }: { hidden?: readonly string[] }) {
  const tools = useKitTools()
  const { phrase, host } = useKitEditor()
  // A read-only document runs no engine tool: there is nothing to choose.
  if (!tools || host.readOnly) return null
  const items = tools.tools.filter((tool) => !hidden.includes(tool.id)).map((tool) => ({ id: tool.id, label: phrase(tool.label), icon: layoutToolIcon(tool.id, tool.icon), shortcut: tool.shortcut, group: tool.group }))
  return <ToolRail tools={items} active={tools.active} onSelect={tools.select} />
}
