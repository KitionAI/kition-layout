import { ListIcon, ListOrderedIcon, BringToFrontIcon as BringToFront, DownloadIcon as Download, FilePlusCornerIcon as FilePlus2, FrameIcon as Frame, GroupIcon as Group, ImagePlusIcon as ImagePlus, LayoutTemplateIcon as LayoutTemplate, PilcrowIcon as Pilcrow, SendToBackIcon as SendToBack, Settings2Icon as Settings2, TypeIcon as Type, UngroupIcon as Ungroup } from '@kition/tessera/icons/react'
import { CommandButton, MenuItem, RibbonButton, RibbonGroup, RibbonMenu, RibbonStack, ToolButton, base64, toolIcon, useFrameMode, useHostPick, useKitEditor, useKitTools } from '@kition/sdk/editor'
import type { DocumentInfo } from './layout'
import type { ListKind } from './lists'
import { shownName } from './strings'
import { PLACE_TYPES } from './panels/Links'
import { LOADABLE, loadRequests, rememberThumbnail } from './images'

/** A Classic Home tool, also available on the rail. */
function HomeTool({ id, size = 'large' }: { id: string; size?: 'large' | 'small' }) {
  const mode = useFrameMode()
  const tools = useKitTools()
  const { phrase: p } = useKitEditor()
  const tool = tools?.tools.find((item) => item.id === id)
  if (mode === 'menus' || !tool) return null
  return <ToolButton tool={id} icon={toolIcon(tool.icon, id)} label={p(tool.label)} size={size} testId={`layout-home-tool-${id}`} />
}

/**
 * Layout's Home tab: the layout tasks done most, in every display mode (a drop-down panel in
 * Menus): frames and shapes, placing an image, pages, styles, arranging, and export.
 */
/**
 * Place: a file the host picks. With one frame selected it goes into that frame; an image
 * otherwise loads the place cursor (the engine's `placeGun`: a click places it at its own size,
 * a drag draws a frame of its proportions, a click on an empty frame fills it; Escape puts it
 * down); other files are placed at once (text into a new frame). `can` is false where the host
 * picks no files.
 */
export function usePlaceImage() {
  const { run, t, session } = useKitEditor()
  const tools = useKitTools()
  const { can, pick } = useHostPick()
  const place = async () => {
    const info = session.state as DocumentInfo | null
    const file = await pick(t('placePurpose'), PLACE_TYPES)
    if (!file) return
    // With graphics in the place cursor already, another joins them: each click places the next.
    const adding = tools?.active === 'placeGun' && Boolean(info?.placeQueue.length)
    const frame = info?.selection.length === 1 && !info.editingText && !adding ? info.selection[0] : undefined
    const source = { base64: base64(file.bytes), name: file.name }
    if (frame == null && LOADABLE.test(file.name) && tools) {
      const [request] = loadRequests([source], adding)
      const answer = JSON.parse((await run('place.load', request ?? source)) ?? 'null') as { asset?: number } | null
      if (answer?.asset != null) rememberThumbnail(answer.asset, file.bytes, file.name)
      tools.select('placeGun')
      return
    }
    await run('file.place', { ...source, ...(frame != null ? { frame } : {}) })
  }
  return { can, place }
}

export function HomeTab({ onDialog, onCommand, onList }: { onDialog: (dialog: 'documentSetup' | 'export' | 'templates') => void; onCommand: (command: string) => void; onList: (kind: ListKind) => void }) {
  const { run, enabled, phrase: p, t, session } = useKitEditor()
  const info = session.state as DocumentInfo | null
  const { can, place } = usePlaceImage()
  return (
    <>
      <RibbonGroup label={t('home.frames')} icon={Frame}>
        <HomeTool id="type" />
        <HomeTool id="rectangleFrame" />
        <HomeTool id="rectangle" />
        <HomeTool id="line" />
        <RibbonStack>
          <HomeTool id="ellipseFrame" size="small" />
          <HomeTool id="ellipse" size="small" />
          <HomeTool id="pen" size="small" />
        </RibbonStack>
        <RibbonButton icon={ImagePlus} label={t('home.place')} size="large" disabled={!can || !enabled('file.place')} onClick={() => void place()} data-testid="layout-home-place" />
      </RibbonGroup>

      <RibbonGroup label={p('Pages')} icon={FilePlus2}>
        <CommandButton command="layout.pages.insert" params={{ count: 1 }} icon={FilePlus2} size="large" />
        <RibbonStack>
          <CommandButton command="layout.parents.new" icon={LayoutTemplate} onRun={onCommand} />
          <RibbonButton icon={Settings2} label={t('documentSetupMenu')} onClick={() => onDialog('documentSetup')} data-testid="layout-home-document-setup" />
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('home.styles')} icon={Pilcrow}>
        <RibbonMenu icon={Pilcrow} label={p('Paragraph Styles')} size="large" disabled={!enabled('style.paragraph.apply')} testId="layout-home-paragraph-style">
          {(info?.paragraphStyles ?? []).map((name) => (
            <MenuItem key={name} label={shownName(name, p)} onSelect={() => void run('style.paragraph.apply', { name })} testId={`layout-home-paragraph-style-${name}`} />
          ))}
        </RibbonMenu>
        <RibbonMenu icon={Type} label={p('Character Styles')} disabled={!enabled('style.character.apply')} testId="layout-home-character-style">
          {(info?.characterStyles ?? []).map((name) => (
            <MenuItem key={name} label={shownName(name, p)} onSelect={() => void run('style.character.apply', { name })} testId={`layout-home-character-style-${name}`} />
          ))}
        </RibbonMenu>
        {/* Bullets and numbering switch on the selected paragraphs, off when they already have that list. */}
        <RibbonStack>
          <RibbonButton icon={ListIcon} label={t('home.bullets')} disabled={!enabled('text.para')} onClick={() => onList('bullets')} data-testid="layout-home-bullets" />
          <RibbonButton icon={ListOrderedIcon} label={t('home.numbers')} disabled={!enabled('text.para')} onClick={() => onList('numbers')} data-testid="layout-home-numbers" />
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={p('Arrange')} icon={Group}>
        <CommandButton command="arrange.group" icon={Group} size="large" />
        <RibbonStack>
          <CommandButton command="arrange.ungroup" icon={Ungroup} />
          <CommandButton command="arrange.bringForward" icon={BringToFront} />
          <CommandButton command="arrange.sendBackward" icon={SendToBack} />
        </RibbonStack>
      </RibbonGroup>

      <RibbonGroup label={t('home.output')} icon={Download}>
        <RibbonButton icon={Download} label={t('exportMenu')} size="large" onClick={() => onDialog('export')} data-testid="layout-home-export" />
        <RibbonButton icon={LayoutTemplate} label={t('templatesMenu')} onClick={() => onDialog('templates')} data-testid="layout-home-templates" />
      </RibbonGroup>
    </>
  )
}
