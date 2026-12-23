import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from 'react'
import {
  EditorFrame,
  HAND_TOOL,
  KitDocumentCanvas,
  KitEditorProvider,
  createKitStrings,
  fileTab,
  shortcutMatches,
  useEngineTools,
  useKitEditorState,
  useKitSession,
  type CommentAnchor,
  type CommentsOptions,
  type ExportOptions,
  type FileMenuRow,
  type FindOptionsOfKit,
  type FrameTab,
  type HostConnection,
  type KitCanvasHandle,
  type KitCanvasView,
  type KitTool,
  type Phrases,
  type RasterView,
  toast,
} from '@kition/sdk/editor'
import { LayoutTemplateIcon } from '@kition/tessera/icons/react'
import kitManifest from '../../kit.json'
import { engineManifest } from './engine'
import { Collaboration } from './Collaboration'
import { useLayoutLeases } from './leases'
import { useLayoutAssets } from './useAssets'
import { CommentPins, around, pageAnchor, pinSpot, selectionAnchor, textRects, type PlaceRequest } from './CommentPins'
import { useLayoutViewState } from './viewState'
import { layoutPathFor, otherFormat } from './saveAs'
import { sceneOf } from './leases'
import { useEngineBackdrop } from './backdrop'
import { CATALOGS } from './strings'
import { HIDDEN_TOOLS, describe } from './layout'
import { HomeTab } from './HomeTab'
import { LayoutToolRail } from './toolRail'
import { LayoutDock } from './panels/dock'
import { DialogsProvider } from './panels/dialogsContext'
import { defaultFillStroke, layerToActivate, swapFillStroke } from './panels/panelLogic'
import { StatusInfo } from './StatusInfo'
import { CanvasScrollbars, createViewStore } from './CanvasScrollbars'
import { RULER, Ruler, rulerOrigin } from './Rulers'
import { LayoutDialogs, type Dialogs, type OwnDialog } from './dialogs/DialogHost'
import { SearchOptions, type LayoutSearch, type SearchScope } from './dialogs/TextDialogs'
import { viewerCommand } from './menus/contextRows'
import { MenuHints, catchUpKey, layoutMenuTabs, menuEnabled, menuKey } from './menus/layoutMenus'
import { LayoutContextMenu, MenuOpenerProvider, useCanvasContextMenu, type MenuOpener, type OpenMenu } from './menus/ContextMenus'
import { LAYOUT_ZOOM_TOOL, useBlinkingCaret, useCanvasWheel, useEngineModifiers, useFocusOnOpen, useKeyboardHome, usePanelEnterReturnsFocus, useToolFlyoutDrag, useViewToolDoubleClicks } from './canvasInput'
import { useFileDrop, useSystemClipboard } from './clipboard'
import { VIEW_ACTIONS, VIEW_KEY_ALIASES, itemAt, viewMove, type ViewAction } from './view'
import { exportStem, exportedFiles, layoutExportFields, type Format } from './exporting'
import { PlaceCursorBadge } from './PlaceCursorBadge'
import { escapeAction } from './images'
import { useCalmValue } from './calm'
import { errorText } from './errors'
import { errorWords } from './errorWords'
import { drawnCursor } from './cursors'
import { useInputMethod } from './ime'
import { LIST_ROWS, nextListType, type ListKind } from './lists'
import { findItem, spreadAt, type DocumentInfo, type Item, type Spread } from './layout'
import { GuideOverlay, guidesOf, useGuideGestures } from './GuideLayer'
import { EditorViewProvider, type EditorView } from './viewContext'
import { browserStorage, engineView, loadView, saveView, viewChange, viewChecked, type GuideRef, type ViewState } from './viewOptions'

/** The view tools are the host's (the Zoom tool's drag zooms into its area); the engine's other tools run in the engine. */
const HOST_TOOLS = { hand: HAND_TOOL, zoom: LAYOUT_ZOOM_TOOL }
const ARROWS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'])
/** The view actions' keys, with their aliases. */
const VIEW_KEYS: ReadonlyArray<readonly [string, ViewAction]> = [...VIEW_ACTIONS.map(([action, , shortcut]) => [shortcut, action] as const), ...VIEW_KEY_ALIASES]
const HIDDEN = new Set(HIDDEN_TOOLS)
/** File's own rows (KitCommon CM-S1, its fourth group). */
const FILE_NEW = 'kit:file.new'
const FILE_STARTERS = 'kit:file.starters'
const FILE_SETUP = 'kit:file.documentSetup'
/** File › Save as Kition Layout, with a file of another format open (an IDML package, which opens read-only as an import; Y8). */
const FILE_SAVE_AS_LAYOUT = 'kit:file.saveAsLayout'
/** Layout's facts that the shared strings do not label (`file.properties`). */
const FACTS = ['spreads', 'pageSize', 'stories']
/** The menu rows of shared actions, labelled with the shared strings (KitCommon CM-T1). */
const SHARED_ROWS = (t: (key: string) => string): Readonly<Record<string, string>> => ({ 'kit:help.shortcuts': t('keyboardShortcuts'), 'kit:help.commands': t('commandPalette'), 'edit.find': t('commonFind'), 'edit.replace': t('commonReplace'), 'edit.cut': t('commonCut'), 'edit.copy': t('commonCopy'), 'edit.paste': t('commonPaste'), 'edit.delete': t('commonDelete') })
/** The tools a double click on their button sets up (the number of sides). */
const POLYGON_TOOLS = ['tool:polygon', 'tool:polygonFrame']

export function App({ host, phrase }: { host: HostConnection; phrase: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const viewer = host.readOnly === true
  // A person who may only comment (a read-only document they may comment on, H9).
  const commenting = viewer && host.init.document.comments?.canComment === true
  const manifest = useMemo(engineManifest, [])
  const session = useKitSession(host, manifest, describe)
  // Every failure the frame reports is worded in the person's language, never the engine's
  // English; the commands' titles are read when one fails.
  const titles = useRef<(command: string) => string | undefined>(() => undefined)
  const report = useCallback(
    (title: string, error: unknown) => {
      console.warn(title, error)
      toast('error', title, errorText(error, errorWords(t, phrase, titles.current)))
    },
    [t, phrase],
  )
  const own = useKitEditorState(session, host, t, 'layout', phrase, undefined, { report })
  titles.current = (command) => own.byId.get(command)?.title
  const { doc, change, state } = session
  // A row greys out where the selection is not one it works on (Group with one object), and a
  // variant row (Align Left) as its engine command does.
  const commands = useMemo(() => viewer ? own.commands.filter((command) => viewerCommand(command.id, commenting)) : own.commands, [own.commands, viewer, commenting])
  const byId = useMemo(() => viewer ? new Map(commands.map((command) => [command.id, command])) : own.byId, [commands, own.byId, viewer])
  const editor = useMemo(() => ({ ...own, commands, byId, enabled: menuEnabled(own.enabled, state) }), [own, commands, byId, state])
  // Every person's run goes through the dialog host.
  const dialogs = useRef<Dialogs | null>(null)
  // The text caret blinks (an engine overlay the editor hides every other moment).
  const drawOverlay = useBlinkingCaret(change.revision)
  // The viewer reads selection overlays without activating an editing tool on open.
  const readToolState = useCallback<typeof session.tool>((name, ...args) => name === 'toolState' ? session.tool(name, ...args) : Promise.resolve(null), [session.tool])
  const tools = useEngineTools(viewer ? readToolState : session.tool, doc != null, change, { initial: 'selection', hostTools: HOST_TOOLS, hidden: HIDDEN, onDialog: viewer ? undefined : (name, params) => dialogs.current?.engine(name, params), drawOverlay })
  const canvas = useRef<KitCanvasHandle>(null)
  // The engine's tools with their drawn cursors (rotate, the hollow arrow, the eyedropper, the loaded cursors).
  const { canvasTool } = tools
  // Space and Ctrl reach the engine's tools, a modifier pressed mid-drag acts at once, a pause ends typing's undo step.
  const claimPress = useEngineModifiers(viewer ? null : session.doc)
  useLayoutLeases(doc, host)
  useLayoutAssets(doc, host, change.revision, canvas)
  const engineTool = useMemo<KitTool>(() => {
    if (viewer) return {
      ...HAND_TOOL,
      begin(start, context) {
        const pan = HAND_TOOL.begin(start, context)
        let dragged = false
        // A person who may only comment selects text by dragging over it, as with the Type tool
        // (H9): the engine names the text under the press (`textAt`) and the drag selects to the
        // text under the pointer (`text.select`, the person's selection, not an edit). Off text
        // the drag pans, as for a viewer.
        const zoom = canvas.current?.view()?.zoom ?? 1
        let from: { story: number; offset: number } | null | undefined = commenting && doc ? undefined : null
        let latest: { x: number; y: number } | null = null
        let last: { x: number; y: number } | null = null
        let selecting = false
        const selectTo = async (x: number, y: number) => {
          if (!doc || !from) return
          latest = { x, y }
          if (selecting) return
          selecting = true
          while (latest) {
            const at = latest
            latest = null
            const hit = await doc.invoke<string | undefined>('textAt', at.x, at.y, zoom).catch(() => undefined)
            const to = hit ? (JSON.parse(hit) as { story: number; offset: number }) : null
            if (to && to.story === from.story) await editor.run('text.select', { story: from.story, anchor: from.offset, focus: to.offset })
          }
          selecting = false
        }
        if (from === undefined && doc) {
          void doc
            .invoke<string | undefined>('textAt', start.x, start.y, zoom)
            .catch(() => undefined)
            .then((hit) => {
              from = hit ? (JSON.parse(hit) as { story: number; offset: number }) : null
              // The pointer moved on (or was let go) while the engine answered.
              if (from && last) void selectTo(last.x, last.y)
            })
        }
        return {
          move(pointer, ctx) {
            if (Math.hypot(pointer.clientX - start.clientX, pointer.clientY - start.clientY) > 3) dragged = true
            if (dragged) last = { x: pointer.x, y: pointer.y }
            if (!dragged || from === undefined) return
            if (from) void selectTo(pointer.x, pointer.y)
            else pan?.move?.(pointer, ctx)
          },
          end() {
            if (dragged && from !== null) return
            if (dragged || !state) return
            const spread = spreadAt(state, start.x, start.y)
            const item = spread && itemAt(state, spread, start.x - spread.area.x0 + spread.left, start.y - spread.area.y0)
            if (item && start.shift) void editor.run('select.toggle', { id: item.id })
            else void editor.run('select.set', { ids: item ? [item.id] : [] })
          },
        }
      },
    }
    const cursor = drawnCursor(tools.active, canvasTool.cursor)
    const drawn = cursor === canvasTool.cursor ? canvasTool : { ...canvasTool, cursor }
    // A press the canvas gives the engine's tool takes its count of presses in a row;
    // the view tools' presses never reach the engine.
    if (tools.active in HOST_TOOLS) return drawn
    return { ...drawn, begin: (...args: Parameters<typeof canvasTool.begin>) => (claimPress(), canvasTool.begin(...args)) }
  }, [viewer, commenting, doc, state, editor.run, canvasTool, tools.active, claimPress])
  const typing = useRef<() => boolean>(() => false)
  const runQuietRef = useRef<(command: string, params: Record<string, unknown>) => Promise<string | null>>(async () => null)
  // New objects go on the layer of what the person selected, and not on an empty layer a
  // document opened on.
  useActiveLayer(state, viewer ? null : session.doc, runQuietRef)
  typing.current = () => !viewer && tools.wantsText
  useCanvasWheel(canvas, () => typing.current())
  useFocusOnOpen(doc)
  usePanelEnterReturnsFocus(() => typing.current())
  // After a dialog, a menu or text editing ends, the keys come back to the editor.
  useKeyboardHome(() => typing.current(), tools.wantsText)
  // A tool's flyout chooses by press, drag and release.
  useToolFlyoutDrag()
  // The view options: the editor's, kept for the person, told to the engine.
  const [viewOptions, setViewOptions] = useState<ViewState>(() => viewer ? { ...loadView(browserStorage()), screenMode: 'preview' } : loadView(browserStorage()))
  const viewShown = useRef(viewOptions)
  viewShown.current = viewOptions
  useEffect(() => { if (!viewer) saveView(browserStorage(), viewOptions) }, [viewer, viewOptions])
  const [selectedGuide, setSelectedGuide] = useState<GuideRef | null>(null)
  const [movingGuide, setMovingGuide] = useState<GuideRef | null>(null)
  const rulers = viewOptions.rulers
  const workspace = useRef<HTMLDivElement>(null)
  const [menu, setMenu] = useState<OpenMenu | null>(null)
  const openMenu = useMemo<MenuOpener>(() => (spot, x, y) => setMenu({ spot, x, y }), [])
  useEngineBackdrop(doc, canvas)
  // Draws the page and the engine's overlays again after the engine changed what it draws (a view
  // option, a dialog's preview) without a change the canvas follows.
  const refreshTools = tools.refresh
  const repaint = useCallback(() => {
    void canvas.current?.retryRender()
    refreshTools()
  }, [refreshTools])
  /**
   * After an editor method that changed the document or the session (`runSteps`, the place
   * cursor's `placeCycle`): the session's info and everything drawn from it follow, as after a
   * tool's gesture (a settled tool call brings the info up to date and tells the editor).
   */
  const settle = useCallback(async () => {
    await session.tool('toolState', [0, 0, '{}', canvas.current?.view()?.zoom ?? 1], true)
    repaint()
  }, [session, repaint])
  const shownMode = useRef<ViewState['screenMode'] | null>(null)
  useEffect(() => {
    if (!doc) return
    let live = true
    const options = engineView(viewOptions, { selected: selectedGuide, moving: movingGuide })
    const json = JSON.stringify(viewer ? { ...options, viewer: true } : options)
    void doc
      .invoke('setView', json)
      .then(() => {
        if (!live) return
        // The page itself changes only with the screen mode; the overlays with every option.
        if ((viewer || shownMode.current !== null) && shownMode.current !== viewOptions.screenMode) void canvas.current?.retryRender()
        shownMode.current = viewOptions.screenMode
        refreshTools()
      })
      .catch(() => undefined)
    return () => {
      live = false
    }
  }, [doc, viewer, viewOptions, selectedGuide, movingGuide, refreshTools])
  // Input methods: marked text in place at the caret, the candidate window next to it.
  useInputMethod({ doc: viewer ? null : doc, canvas, typing: () => typing.current(), repaint, revision: change.revision })
  const editorView = useMemo<EditorView>(() => ({ view: viewOptions, setView: (change) => setViewOptions(change), repaint, settle }), [viewOptions, repaint, settle])
  const runQuiet = useCallback((command: string, params: Record<string, unknown>) => editor.session.run(command, params), [editor.session])
  runQuietRef.current = runQuiet
  const guides = useMemo(() => guidesOf(state), [state])
  const guideGestures = useGuideGestures({ doc, run: runQuiet, info: state, guides, view: viewOptions, canvas, tool: tools.active, readOnly: Boolean(host.readOnly), selected: selectedGuide, onSelect: setSelectedGuide, onMoving: setMovingGuide })
  const viewMemory = useRef<RasterView | null>(null)
  const [view, setView] = useState<KitCanvasView | null>(null)
  const views = useMemo(createViewStore, [])
  const zoom = view?.zoom ?? 1
  // Scrolling stops at the pasteboard's edge: past it the engine has nothing to draw.
  const width = state?.canvas.x1 ?? 0
  const height = state?.canvas.y1 ?? 0
  const panBounds = useMemo(() => (width > 0 && height > 0 ? { x0: 0, y0: 0, x1: width, y1: height } : null), [width, height])
  // The spread and page in the middle of the view: the rulers count from it, Layers lists its objects.
  const origin = state && view ? rulerOrigin(state, view) : null
  const spread = origin?.spread ?? state?.spreads[0] ?? null
  const pageInView = origin ? (origin.spread.pages.find((page) => origin.spread.area.x0 + page.bounds[0] - origin.spread.left === origin.x)?.index ?? 0) : 0
  const showDialog = (name: OwnDialog) => dialogs.current?.show(name)
  const invoke = (command: string) => dialogs.current?.invoke(command)
  /** Moves the view as a View row asks (`view.ts`): fit an area, set a zoom, or fit the pasteboard. */
  const viewAction = (action: ViewAction) => {
    const handle = canvas.current
    const move = state && handle ? viewMove(action, state, pageInView) : null
    if (!handle || !move) return
    if ('area' in move) handle.show(move.area)
    else if ('zoom' in move) handle.zoomTo(move.zoom)
    else handle.fit()
  }
  const viewActions = useRef(viewAction)
  viewActions.current = viewAction
  // The frame's Fit (the status bar's button, Cmd+0) fits the spread in view, not the whole pasteboard.
  const frameCanvas = useMemo<RefObject<KitCanvasHandle | null>>(
    () => ({
      get current() {
        const handle = canvas.current
        return handle ? { ...handle, fit: () => viewActions.current('fitSpread') } : null
      },
    }),
    [],
  )
  useViewToolDoubleClicks(() => viewActions.current('fitSpread'), () => viewActions.current('actualSize'))
  /**
   * Bullets or numbering on the selected paragraphs (the Type menu's switch, its key, the Home
   * tab's button): on, or off when the paragraph at the selection already has that list.
   */
  const toggleList = async (kind: ListKind) => {
    const open = session.doc
    const text = state?.editingText || state?.selection.some((id) => findItem(state, id)?.item.story != null)
    if (!open || !text || host.readOnly) return
    const attrs = JSON.parse(await open.execute('text.selectionAttrs', {}).catch(() => 'null')) as { para?: { listType?: string } } | null
    await editor.run('text.para', { attrs: { listType: nextListType(attrs?.para?.listType, kind) } })
  }
  // The menus are made once: their handlers reach the latest selection through this.
  const lists = useRef(toggleList)
  lists.current = toggleList
  const infoNow = useRef(state)
  infoNow.current = state
  // Save as Kition Layout (Y8): an IDML package opens read-only as an import; this writes the
  // layout as a .klayout beside it through the host, and the host opens it in this tab, where the
  // person goes on. Writing IDML is only an export.
  const saveAsLayout = useRef(async () => {})
  saveAsLayout.current = async () => {
    if (!doc) return
    try {
      const bytes = await doc.invoke<Uint8Array>('klayoutBytes')
      const { path, name } = host.init.document
      const written = await host.exportFile(layoutPathFor(path, name), bytes)
      toast('success', t('layoutWritten', { name: written.slice(written.lastIndexOf('/') + 1) }))
      void host.peer.request('host/open', { link: { path: `/${written}` }, placement: 'tab' }).catch(() => undefined)
    } catch (error) {
      toast('error', t('layoutWriteFailed'), error instanceof Error ? error.message : String(error))
    }
  }
  // Fonts are not in the file (Y6): text in a font this machine lacks is drawn in a fallback font,
  // which can change its lines and pages; the person is told once per opened layout.
  useEffect(() => {
    if (!doc) return
    let current = true
    void doc
      .execute('font.list', {})
      .then((answer) => {
        const fonts = (JSON.parse(String(answer ?? '[]')) as { fontFamily?: string; missing?: boolean }[]).filter((font) => font.missing && font.fontFamily)
        const families = [...new Set(fonts.map((font) => font.fontFamily as string))]
        if (current && families.length) host.notify({ level: 'warning', title: t('fontsMissing', { count: families.length, fonts: families.slice(0, 5).join(', ') }) })
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [doc, host, t])
  const runKit = (command: string) => {
    if (viewer && !viewerCommand(command)) return
    const option = viewChange(command, viewShown.current)
    const list = LIST_ROWS.find(([kind]) => command === `kit:text.${kind}`)
    if (list) void lists.current(list[0])
    else if (option) setViewOptions(option)
    else if (command === 'kit:file.place') dialogs.current?.place()
    else if (command === FILE_NEW) showDialog('newDocument')
    else if (command === FILE_STARTERS) showDialog('starters')
    else if (command === FILE_SETUP) showDialog('documentSetup')
    else if (command === FILE_SAVE_AS_LAYOUT) void saveAsLayout.current()
    else if (command === 'kit:help.commands') dialogs.current?.palette()
    else if (command === 'kit:help.shortcuts') dialogs.current?.shortcuts()
    else if (command === 'kit:layout.goToPage') showDialog('goToPage')
    else if (command === 'kit:edit.preferences') showDialog('preferences')
    else if (command === 'kit:object.effects') {
      // Effects acts on the selected objects.
      if (infoNow.current?.selection.length) showDialog('effects')
      else toast('info', t('hint.needSelection'))
    }
    else if (command.startsWith('kit:view.')) viewActions.current(command.slice('kit:view.'.length) as ViewAction)
  }
  /**
   * The keys the frame does not give the engine's tools while they are idle: an
   * arrow nudges the selection (Shift ten times, Alt a copy), Cmd+arrow moves the caret to a line's
   * or story's end while typing; the view's keys; Escape puts the place cursor down.
   */
  const canvasKey = (event: KeyboardEvent<HTMLDivElement>) => {
    const command = event.metaKey || event.ctrlKey
    const view = VIEW_KEYS.find(([shortcut]) => shortcutMatches(shortcut, event, undefined, true))
    if (view) {
      viewActions.current(view[1])
      return true
    }
    // W switches between Normal and Preview (not while typing or in a field).
    if (event.key.toLowerCase() === 'w' && !command && !event.altKey && !event.shiftKey && !tools.wantsText && !inField(event.target)) {
      setViewOptions((now) => ({ ...now, screenMode: now.screenMode === 'normal' ? 'preview' : 'normal' }))
      return true
    }
    if (viewer) return event.key === 'Delete' || event.key === 'Backspace'
    // X swaps the selection's fill and stroke, D gives it the default ones (the
    // engine has no command for either: a fill and a stroke command, run as one undo step).
    const letter = event.key.toLowerCase()
    if ((letter === 'x' || (letter === 'd' && !event.shiftKey)) && !command && !event.altKey && !tools.wantsText && !inField(event.target) && state?.selected && !host.readOnly) {
      const items = state.selection.flatMap((id) => {
        const found = findItem(state, id)?.item
        return found ? [found as Item & { fillTint?: number; strokeDetail?: { tint?: number } }] : []
      })
      const steps = letter === 'x' ? swapFillStroke(items) : defaultFillStroke(state.selection)
      const open = session.doc
      if (!open) return true
      void (async () => {
        try {
          await open.invoke('runSteps', phrase(letter === 'x' ? 'Swap Fill and Stroke' : 'Default Fill and Stroke'), JSON.stringify(steps))
        } catch (error) {
          editor.report(t('commandFailed'), error)
        }
        await settle()
      })()
      return true
    }
    // Direct Selection's selected anchor points take Delete and Backspace (the points go, not
    // their paths), before the frame's Delete runs Clear.
    if ((event.key === 'Delete' || event.key === 'Backspace') && !command && tools.active === 'directSelection' && state?.selectedAnchors.length && !tools.wantsText && !inField(event.target) && !host.readOnly) {
      const zoomNow = canvas.current?.view()?.zoom ?? zoom
      void session.tool('toolKey', [event.key, JSON.stringify({ shift: event.shiftKey, alt: event.altKey, command: false, control: false, space: false }), zoomNow], true)
      return true
    }
    // A selected ruler guide takes the arrows, Delete and Escape.
    if (!tools.wantsText && !inField(event.target) && guideGestures.guideKey(event)) return true
    // Several graphics in the place cursor: the arrows bring the next (or the previous) to the front.
    if (ARROWS.has(event.key) && tools.active === 'placeGun' && !command && session.doc) {
      const open = session.doc
      const forward = event.key === 'ArrowRight' || event.key === 'ArrowDown'
      void open
        .invoke('placeCycle', forward)
        .then(settle)
        .catch(() => undefined)
      return true
    }
    if (ARROWS.has(event.key) && tools.active !== 'hand' && tools.active !== 'zoom') {
      const zoomNow = canvas.current?.view()?.zoom ?? zoom
      const mods = (cmd: boolean) => JSON.stringify({ shift: event.shiftKey, alt: event.altKey, command: cmd, control: false, space: false })
      if (tools.wantsText) {
        if (!command) return false
        void session.tool('toolKey', [event.key, mods(true), zoomNow], true)
        return true
      }
      if (command || !state?.selected || host.readOnly) return false
      void session.tool('toolKey', [event.key, mods(false), zoomNow], true)
      return true
    }
    // Escape drops the place cursor's front graphic (the last: the Selection tool comes back),
    // from a frame's selected graphic goes back to the frame, and from selected table cells back to
    // the cell's text (the Type tool's toggle; the cells take no typed text, so the editor does not
    // give it Esc itself).
    // Decided with the engine's latest answer and info, not this render's: a quick second Esc can
    // come before React renders the first one's answer (the cells it selected).
    const escape = event.key === 'Escape' && !command && !event.altKey && !event.shiftKey && !(tools.wantsText && tools.answers.get()?.wantsText)
      ? escapeAction(session.doc ? describe(session.doc.info) : state, tools.active)
      : null
    if (escape === 'placeSkip') {
      const open = session.doc
      void (async () => {
        const left = open ? await open.invoke<number>('placeSkip').catch(() => 0) : 0
        if (!left) tools.select('selection')
        await settle()
      })()
      return true
    }
    if (escape === 'cellText') {
      // The engine decides with the selection it has then (a quick second Esc meets the first's).
      const zoomNow = canvas.current?.view()?.zoom ?? zoom
      void session.tool('toolKey', ['Escape', JSON.stringify({ shift: false, alt: false, command: false, control: false, space: false }), zoomNow], true)
      return true
    }
    if (escape === 'frame' && state) {
      void editor.run('select.set', { ids: state.selection })
      return true
    }
    return false
  }
  // The page in view (0-based) and its spread: what page commands act on.
  const place = { page: pageInView, spread: spread?.index ?? 0 }
  const showPage = (index: number) => {
    const at = state?.spreads.find((item) => item.pages.some((page) => page.index === index))
    if (at) canvas.current?.show(at.area)
  }
  const tabs = useMemo<FrameTab[]>(
    () => {
      const menus = layoutMenuTabs({ commands, phrase, onCommand: invoke, onKitCommand: runKit, checked: (command) => viewChecked(command, viewShown.current), labels: SHARED_ROWS(t), viewer })
      if (viewer) {
        const viewing = menus.filter((tab) => tab.view)
        if (!otherFormat(host.init.document.path)) return viewing
        // A package of another format opened as an import (IDML): File › Save as Kition Layout.
        const saveRow = { path: ['File'], label: t('saveAsLayout'), command: FILE_SAVE_AS_LAYOUT, shortcut: null }
        const file = viewing.find((tab) => tab.id === 'File')
        if (file?.menu) return viewing.map((tab) => (tab === file ? { ...file, menu: { ...file.menu!, rows: [saveRow, { path: ['File'], label: '---', command: '---', shortcut: null }, ...file.menu!.rows] } } : tab))
        return [{ id: 'File', label: phrase('File'), view: true, menu: { rows: [saveRow] } } as FrameTab, ...viewing]
      }
      // File (KitCommon CM-S1): the shared rows (Place…, Export…, Properties…) in their order, and
      // New from Starter Layout… first (Layout's Starter Layouts dialog, below), Layout's own in the fourth group: New Layout… (beside the host's New), Document Setup…, then the catalog's File
      // rows (Preflight). Save a Copy… writes through the host.
      const catalogFile = menus.find((tab) => tab.id === 'File')?.menu?.rows ?? []
      const own: FileMenuRow[] = [
        { label: t('newDocumentMenu'), command: FILE_NEW },
        { label: t('documentSetupMenu'), command: FILE_SETUP },
        ...(otherFormat(host.init.document.path) ? [{ label: t('saveAsLayout'), command: FILE_SAVE_AS_LAYOUT }] : []),
        ...catalogFile.filter((row) => row.command !== '---' && row.command !== 'kit:file.place').map((row) => ({ label: phrase(row.label), command: row.command, shortcut: row.shortcut ?? null })),
      ]
      // New from Starter Layout… is the first group: Layout's Starter Layouts dialog, as the row the
      // frame draws at the top of File, above New and Open.
      const starters = { label: t('startersMenu'), icon: LayoutTemplateIcon, onSelect: () => runKit(FILE_STARTERS), testId: 'layout-control-file.starters' }
      const file = fileTab(editor, { own, before: [starters], onCommand: (command) => (command === 'file.place' ? dialogs.current?.place() : invoke(command)), onKitCommand: runKit })
      return [
        // Home first (its own ribbon; a drop-down panel in Menus), then the engine's menus.
        { id: 'home', label: t('homeTab'), ribbon: <HomeTab onDialog={showDialog} onCommand={invoke} onList={(kind) => void lists.current(kind)} /> },
        ...menus.map((tab) => (tab.id === 'File' ? file : tab)),
      ]
    },
    // The handlers read `dialogs` when they run.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [commands, phrase, t, editor.byId, editor.host, viewer],
  )
  // File › Export… (KitCommon CM-F): the shared dialog over `file.export`, with Layout's scopes (every
  // page, every size, the page in view, a range), its option labels, and a run that names a
  // picture per page as Layout does.
  const pageNow = useRef({ page: pageInView, pages: state?.pageCount ?? 1, layouts: state?.layouts.length ?? 1 })
  pageNow.current = { page: pageInView, pages: state?.pageCount ?? 1, layouts: state?.layouts.length ?? 1 }
  const exportOptions = useMemo<ExportOptions>(() => {
    const pictures = ['png', 'jpg']
    const paged = ['pdf', 'png', 'jpg']
    const count = state?.pageCount ?? 1
    const sizes = state?.layouts.length ?? 1
    return {
      defaultScope: 'all',
      scopes: [
        { id: 'all', label: t('allPages', { count }), formats: ['pdf'] },
        { id: 'allPictures', label: t('allPages', { count }), formats: pictures, params: () => ({ pages: `1-${pageNow.current.pages}` }) },
        ...(sizes > 1 ? [{ id: 'sizes', label: t('allSizes', { count: sizes }), formats: pictures, params: () => ({ sizes: true }) }] : []),
        { id: 'current', label: t('currentPage', { page: pageInView + 1 }), formats: paged, params: () => ({ pages: String(pageNow.current.page + 1) }) },
        { id: 'range', label: t('pageRange'), formats: paged, range: true },
      ],
      ppi: 72,
      formatLabels: { png: t('format.png'), jpg: t('format.jpeg'), pdf: t('format.pdf'), idml: t('format.idml'), epub: t('format.epub'), html: t('format.html') },
      baseName: () => exportStem(host.init.document.name || host.init.document.path.split('/').pop() || ''),
      fields: (value, _scope, made) => layoutExportFields(value.format, made, t),
      run: async (params, { editor: now, signal, progress }) => {
        const doc = now.session.doc
        if (!doc) throw new Error(t('commandFailed'))
        signal.throwIfAborted()
        const format = String(params.format) as Format
        let text: string | null
        try {
          text = await now.session.run('file.export', params)
        } catch (error) {
          throw new Error(errorText(error, errorWords(t, phrase, titles.current)))
        }
        if (text === null) throw new Error(t('commandFailed'))
        const stem = exportStem(host.init.document.name || host.init.document.path.split('/').pop() || '')
        signal.throwIfAborted()
        return exportedFiles(JSON.parse(text) as Record<string, unknown>, stem, format, pageNow.current.layouts, (id) => {
          signal.throwIfAborted()
          return doc.takeOutput(id)
        }, (fraction) => progress({ fraction }))
      },
    }
  }, [t, phrase, host, state?.pageCount, state?.layouts.length, pageInView])
  const shownMatch = useRef<{ story: number; start: number; end: number } | null>(null)
  const [search, setSearch] = useState<LayoutSearch>({ grep: false, scope: 'document' })
  // Find selects each match in the engine. Keep the original search area while the bar is open.
  const searchArea = useRef<{ story?: number; range?: [number, number]; objects?: number[] }>({})
  const findOptions: FindOptionsOfKit = {
    // Replace keeps the changed text selected for review (edit.replace takes `stay`); Enter goes on.
    replace: 'stay',
    options: () => {
      const scopes: SearchScope[] = ['document']
      if (searchArea.current.story !== undefined) scopes.push('story')
      if (searchArea.current.range) scopes.push('selection')
      return <SearchOptions search={search} scopes={scopes} onChange={setSearch} />
    },
    params: () => {
      const { story, range } = searchArea.current
      if (search.scope === 'selection' && range) return { grep: search.grep, scope: 'selection', story, range }
      if (search.scope === 'story' && story !== undefined) return { grep: search.grep, scope: 'story', story }
      return { grep: search.grep, scope: 'document' }
    },
    selectionText: () => {
      const info = infoNow.current
      const text = info?.textRange
      const { anchor, focus } = text ?? {}
      const story = text?.story ?? (info?.selection.length === 1 ? findItem(info, info.selection[0])?.item.story : undefined)
      const range: [number, number] | undefined = !text?.cell && anchor !== undefined && focus !== undefined && anchor !== focus ? [Math.min(anchor, focus), Math.max(anchor, focus)] : undefined
      searchArea.current = { story, range, objects: text ? undefined : info?.selection }
      if ((search.scope === 'selection' && !range) || (search.scope === 'story' && story === undefined)) setSearch({ ...search, scope: 'document' })
      return info?.selectedText
    },
    onMatch: (answer) => {
      if (Array.isArray(answer?.range) && answer.range.length === 2) searchArea.current.range = [Number(answer.range[0]), Number(answer.range[1])]
      const previous = shownMatch.current
      if (answer && typeof answer.story === 'number' && typeof answer.start === 'number' && typeof answer.end === 'number') {
        shownMatch.current = { story: answer.story, start: answer.start, end: answer.end }
        return
      }
      shownMatch.current = null
      const range = infoNow.current?.textRange
      if (previous && range?.story === previous.story && range.anchor === previous.start && range.focus === previous.end) {
        const objects = viewer ? [] : searchArea.current.objects
        if (objects) void runQuietRef.current('select.set', { ids: objects }).catch(() => undefined)
        else void runQuietRef.current('text.select', { story: previous.story, anchor: previous.end, focus: previous.end }).catch(() => undefined)
      }
    },
  }
  // File › Properties…: the labels of Layout's own facts.
  const propertiesOptions = useMemo(() => ({ factLabels: (key: string) => (FACTS.includes(key) ? t(`fact.${key}`) : undefined) }), [t])

  // The panels follow the document a moment after the canvas (a key
  // took 94–108 ms to reach the screen, the dock's panels rendering again before the page was
  // repainted). Each change renders the canvas first; the dock renders with the change in a
  // deferred render React runs after that, and while text is typed at most every `CALM_MS`.
  const typingNow = Boolean(state?.editingText)
  const dockEditor = useDeferredValue(useCalmValue(editor, typingNow))
  const dockTools = useDeferredValue(useCalmValue(tools, typingNow))
  const deferredInfo = useDeferredValue(useCalmValue(state, typingNow))
  const dockInfo = typingNow && deferredInfo?.textStory === state?.textStory ? deferredInfo : state
  const dockSpread = useDeferredValue(useCalmValue(spread, typingNow))
  const showSpread = useCallback((next: Spread) => canvas.current?.show(next.area), [])
  const [navigation, setNavigation] = useState<HTMLDivElement | null>(null)
  const openSetup = useCallback(() => dialogs.current?.show('documentSetup'), [])
  // Comments (KitCommon CM-C, Y5): the frame's button and panel over the engine's `comment.*`; a new
  // thread goes on the selected items, else at the middle of the view on its page; a thread's row
  // double-clicked goes to its place. Editorial notes (`note.*`) stay in the text.
  const viewNow = useRef(view)
  viewNow.current = view
  // The person's view (Y9): the page and camera, kept by the host per person and device. Restored
  // once the canvas is placed (`viewMemory` is set from then on): placing it overwrites a view given before.
  const keptView = useLayoutViewState(host, doc, canvas, view !== null && viewMemory.current !== null)
  // Where a new thread goes (comments-by-hand-1216): the selected text or items; a place a menu
  // was opened at; else the person presses a place on a page (Escape cancels, H2).
  const commentLabels = useMemo(() => ({ item: (name: string) => (name ? t('commentOn', { name }) : t('commentObject')), page: (page: number) => t('commentHere', { page }) }), [t])
  const [placeRequest, setPlaceRequest] = useState<PlaceRequest | null>(null)
  const nextCommentAt = useRef<{ x: number; y: number } | null>(null)
  // After a new thread's field closes the keyboard goes back to the document (H10): to the text
  // being typed, else the editor, unless the person went to another field meanwhile.
  const commentClosed = useCallback(() => {
    window.setTimeout(() => {
      const now = document.activeElement
      if (now && now !== document.body && !now.closest('[data-testid$="-comments-panel"], .kui-comment-popover')) return
      const sink = document.querySelector<HTMLTextAreaElement>('.kui-text-sink')
      ;(sink && typing.current() ? sink : document.querySelector<HTMLElement>('.kui-app'))?.focus({ preventScroll: true })
    }, 0)
  }, [])
  const askPlace = useCallback(
    () =>
      new Promise<CommentAnchor | null>((resolve) => {
        const answer = (anchor: CommentAnchor | null) => {
          setPlaceRequest((now) => (now === request ? null : now))
          resolve(anchor)
        }
        const request: PlaceRequest = { answer }
        setPlaceRequest(request)
      }),
    [],
  )
  // New Comment from a right-click menu: at the point of the page it was opened at, or on the selection.
  const newCommentAt = useCallback(
    (at: { x: number; y: number } | null) => {
      nextCommentAt.current = at
      void editor.run('comment.add')
    },
    [editor],
  )
  const commentOptions = useMemo<CommentsOptions | undefined>(
    () =>
      doc
        ? {
            markerVariant: (anchor) => (anchor.field === 'text' && anchor.range ? 'range' : 'pin'),
            markers: 'kit',
            revisionKey: change.revision,
            selectionAnchor: async () => {
              const at = nextCommentAt.current
              nextCommentAt.current = null
              if (at) {
                const anchor = pageAnchor(await sceneOf(doc), at.x, at.y, commentLabels)
                if (anchor) return anchor
              }
              return (await selectionAnchor(doc, () => sceneOf(doc), commentLabels)) ?? askPlace()
            },
            onActivate: (thread) => {
              void (async () => {
                const anchor = thread.anchor as CommentAnchor
                const spot = pinSpot(anchor, (await sceneOf(doc)).rows)
                const box = anchor.field === 'text' ? around(await textRects(doc, anchor)) : spot ? ([spot.x, spot.y, spot.x, spot.y] as const) : null
                if (!box) return
                // The place in the middle of the view, at the zoom the person has; zoomed out
                // only when it does not fit.
                const now = canvas.current?.view()
                const [w, h] = now ? [now.width / now.zoom, now.height / now.zoom] : [0, 0]
                if (now && box[2] - box[0] + 24 <= w && box[3] - box[1] + 24 <= h) canvas.current?.panTo((box[0] + box[2]) / 2 - w / 2, (box[1] + box[3]) / 2 - h / 2)
                else canvas.current?.show({ x0: box[0] - 60, y0: box[1] - 60, x1: box[2] + 60, y1: box[3] + 60 })
              })()
            },
          }
        : undefined,
    [doc, change.revision, commentLabels, askPlace],
  )
  const dock = useMemo(
    () =>
      dockInfo ? (
        <KitEditorProvider editor={dockEditor} tools={viewer ? null : dockTools}>
          <LayoutDock navigation={navigation} info={dockInfo} spread={dockSpread} onShow={showSpread} onSetup={openSetup} />
        </KitEditorProvider>
      ) : null,
    [viewer, navigation, dockEditor, dockTools, dockInfo, dockSpread, showSpread, openSetup],
  )
  return (
    <KitEditorProvider editor={editor} tools={viewer ? null : tools}>
      <EditorViewProvider value={editorView}>
      <MenuOpenerProvider value={openMenu}>
      <DialogsProvider value={dialogs}>
      <EditorFrame
        // An edit saves itself a moment later (KitCommon CM-S11): the top bar says Saved, and Save
        // shows only while an edit waits. A read-only document has nothing to save.
        autosave={!viewer}
        tabs={tabs}
        defaultTab="home"
        canvas={frameCanvas}
        zoom={zoom}
        // The status bar's zoom (KitCommon CM-S2): its menu's Actual Size is View › Actual Size (100%).
        zoomControl={{ min: 0.05, max: 40, onActualSize: () => viewActions.current('actualSize') }}
        saveCopy={viewer ? false : { extension: 'klayout' }}
        exportOptions={exportOptions}
        findOptions={findOptions}
        commentOptions={commentOptions}
        propertiesOptions={propertiesOptions}
        ownKeys={viewer ? kitManifest.ui.keys.filter((key) => !['D', 'X', 'Shift+X'].includes(key)) : kitManifest.ui.keys}
        shortcuts={[
          { group: phrase('View'), label: phrase('Preview'), keys: ['W'] },
          ...VIEW_KEY_ALIASES.map(([key, action]) => ({ group: phrase('View'), label: phrase(VIEW_ACTIONS.find(([id]) => id === action)![1]), keys: [key] })),
          ...(viewer ? [] : [
            { group: phrase('Object'), label: phrase('Swap Fill and Stroke'), keys: ['X', 'Shift+X'] },
            { group: phrase('Object'), label: phrase('Default Fill and Stroke'), keys: ['D'] },
          ]),
        ]}
        onKeyDown={(event) => {
          // The key of a row that asks first opens its dialog; a `kit:` row's key runs it.
          if (dialogs.current && menuKey(event, { commands, enabled: editor.enabled, dialogs: dialogs.current, onKitCommand: runKit })) return true
          if (!viewer && catchUpKey(event, { commands, enabled: editor.enabled, runWhenEnabled: editor.runWhenEnabled })) return true
          if (canvasKey(event)) return true
          // An idle tool gives Escape to the current selection (KitPointer 4.4).
          if (event.key !== 'Escape' || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || !state?.selected) return false
          void editor.run('select.set', { ids: [] })
          return true
        }}
        status={
          <>
            <span data-testid="layout-status">{!viewer && tools.status ? phrase(tools.status) : state ? t(state.pageCount === 1 ? 'summaryOne' : 'summary', { pages: state.pageCount }) : ''}</span>
            {state?.selected ? <span>{t('selectedCount', { count: state.selected })}</span> : null}
            {state ? <StatusInfo info={state} views={views} unit={viewOptions.unit} /> : null}
          </>
        }
        rail={<LayoutToolRail hidden={HIDDEN_TOOLS} />}
        sidebar={<div className="layout-navigation-slot" ref={setNavigation} />}
        panels={dock}
      >
        <div ref={workspace} className="kui-row" data-testid="layout-workspace" data-view={view ? `${view.zoom} ${view.x} ${view.y}` : undefined}>
          <CanvasFrame showRulers={rulers} rulers={(
            <>
              <span className="layout-ruler-corner" aria-hidden="true" />
              {state ? <Ruler axis="x" info={state} view={view} unit={viewOptions.unit} onGuide={guideGestures.fromRuler} /> : <span />}
              {state ? <Ruler axis="y" info={state} view={view} unit={viewOptions.unit} onGuide={guideGestures.fromRuler} /> : <span />}
            </>
          )}>
            <KitDocumentCanvas canvas={canvas} tool={engineTool} decorate={viewer ? tools.decorate : undefined} viewMemory={viewMemory} initialArea={state?.spreads[0]?.area ?? null} panBounds={panBounds} framed={false} animated={!viewer && Boolean(state?.editingText)} onView={(next) => {
              if (viewer) tools.viewZoom(next.zoom)
              setView(next)
              views.set(next)
              keptView.moved()
            }}>
              {/* The scrollbars: there only while the pasteboard is longer than the view. */}
              <CanvasScrollbars views={views} content={() => panBounds} canvas={canvas} />
              {doc && (host.init.capabilities.includes('presence') || host.init.capabilities.includes('lease') || host.init.capabilities.includes('history-authors')) && <Collaboration doc={doc} host={host} revision={change.revision} selection={state} view={view} />}
              {doc && <CommentPins doc={doc} view={view} revision={change.revision} place={placeRequest} labels={commentLabels} hint={t('commentPlace')} onClosed={commentClosed} />}
              <GuideOverlay drag={guideGestures.drag} info={state} view={view} unit={viewOptions.unit} />
            </KitDocumentCanvas>
          </CanvasFrame>
        </div>
        <LayoutDialogs api={dialogs} info={state} place={place} onShowPage={showPage} onShowArea={(area) => canvas.current?.show(area)} />
        <MenuHints info={state} />
        <PolygonDoubleClick onOpen={() => showDialog('polygon')} />
        <CanvasShims info={state} canvas={canvas} workspace={workspace} typing={() => typing.current()} onOpen={openMenu} spread={() => spread?.index ?? 0} />
        <LayoutContextMenu menu={menu} info={state} onClose={() => setMenu(null)} dialogs={dialogs} onView={(action) => viewActions.current(action)} view={viewOptions} onViewOption={runKit} commenting={!viewer || commenting} onNewComment={newCommentAt} />
        {!viewer && <PlaceCursorBadge queue={state?.placeQueue ?? []} tool={tools.active} />}
      </EditorFrame>
      </DialogsProvider>
      </MenuOpenerProvider>
      </EditorViewProvider>
    </KitEditorProvider>
  )
}

/**
 * The active layer follows the person: selecting objects on one layer makes it active, and in a
 * document that opened on an empty layer while another
 * shown, unlocked layer has objects, the person's first press on the canvas (before anything they
 * draw there exists) makes the topmost of those active (the sample's "Notes"). Not at the moment
 * the document opens: the editor runs nothing of its own while the host is still opening it. The
 * active layer is editor state (`layer.activate`, no undo step), and new objects go on it.
 */
function useActiveLayer(info: DocumentInfo | null, doc: unknown, run: RefObject<(command: string, params: Record<string, unknown>) => Promise<string | null>>) {
  const latest = useRef(info)
  latest.current = info
  const selection = info?.selection.join(',') ?? ''
  const activate = (selected: number[]) => {
    const now = latest.current
    if (!now) return
    const counts = new Map<number, number>()
    for (const spread of now.spreads) for (const item of spread.items) counts.set(item.layer, (counts.get(item.layer) ?? 0) + 1)
    const next = layerToActivate(now.layers, counts, now.activeLayer, selected)
    if (next != null) void run.current?.('layer.activate', { id: next }).catch(() => null)
  }
  // The selection's layer.
  useEffect(() => {
    const now = latest.current
    if (!now || !doc) return
    const selected = [...new Set(now.selection.flatMap((id) => findItem(now, id)?.item.layer ?? []))]
    if (selected.length) activate(selected)
    // Only when the person's selection changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc, selection])
  // A document's first press on the canvas: off an empty layer it opened on.
  useEffect(() => {
    if (!doc) return
    const onPress = (event: PointerEvent) => {
      if (!(event.target instanceof Element) || !event.target.closest('.kui-canvas-region')) return
      window.removeEventListener('pointerdown', onPress, true)
      if (!latest.current?.selection.length) activate([])
    }
    window.addEventListener('pointerdown', onPress, true)
    return () => window.removeEventListener('pointerdown', onPress, true)
    // Once per document.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc])
}

/** Whether a key went to a field of its own (a panel's number, a text box). */
function inField(target: EventTarget | null) {
  return target instanceof HTMLElement && (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement || target.isContentEditable)
}

/** A double click on a polygon tool's button (in the rail or its flyout) opens the polygon settings. */
function PolygonDoubleClick({ onOpen }: { onOpen: () => void }) {
  const latest = useRef(onOpen)
  latest.current = onOpen
  useEffect(() => {
    const onDoubleClick = (event: MouseEvent) => {
      const button = event.target instanceof Element ? event.target.closest('[data-kit-ui-id]') : null
      if (button && POLYGON_TOOLS.includes(button.getAttribute('data-kit-ui-id') ?? '')) latest.current()
    }
    document.addEventListener('dblclick', onDoubleClick)
    return () => document.removeEventListener('dblclick', onDoubleClick)
  }, [])
  return null
}

/**
 * What the editor adds to the canvas inside the editor's provider: the right-click
 * menus, the system clipboard, and files dropped on the canvas.
 */
function CanvasShims({ info, canvas, workspace, typing, onOpen, spread }: { info: DocumentInfo | null; canvas: RefObject<KitCanvasHandle | null>; workspace: RefObject<HTMLDivElement | null>; typing: () => boolean; onOpen: MenuOpener; spread: () => number }) {
  useCanvasContextMenu({ info, canvas, onOpen, spread })
  useSystemClipboard({ info, typing, canvas })
  useFileDrop(workspace, info, canvas)
  return null
}

/** The canvas reserves its ruler tracks only while rulers are visible. */
function CanvasFrame({ rulers, showRulers, children }: { rulers: ReactNode; showRulers: boolean; children: ReactNode }) {
  const track = showRulers ? `${RULER}px minmax(0, 1fr)` : 'minmax(0, 1fr)'
  return (
    <div className="layout-canvas-frame" style={{ gridTemplateColumns: track, gridTemplateRows: track }}>
      {showRulers ? rulers : null}
      {children}
    </div>
  )
}

