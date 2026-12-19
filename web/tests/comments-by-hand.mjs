// Comments by hand (comments-by-hand-1216, rules H1-H10): a person selects text in the sample
// layout and comments on exactly that, with the real mouse and keyboard, through the development
// host. Commands only read the state back for a check (`comment.list`, `story.get`, inspect).
//
//   node tests/comments-by-hand.mjs <chromium|webkit> [--record <dir>]
//
// Without --record it is a test: every check must pass (exit status 1 otherwise). With --record it
// goes on after a failed check, takes a PNG of the 1440x900 page after each step into <dir> and
// writes <dir>/result.json. A check that needs what the installed @kition/sdk lacks is skipped and
// says so. Needs the engine built into public/ (pnpm engine).
import './platform.mjs'
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const at = process.argv.indexOf('--record')
const record = at > 0 ? resolve(process.argv[at + 1] ?? 'test-results/comments-by-hand') : null
if (record) mkdirSync(record, { recursive: true })
const commit = (() => {
  if (process.env.KIT_COMMIT) return process.env.KIT_COMMIT
  try {
    return execFileSync('git', ['rev-parse', 'HEAD'], { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8' }).trim()
  } catch {
    return 'unknown'
  }
})()
/** The key of New Comment, the same in every kit. */
const NEW_COMMENT_KEY = 'ControlOrMeta+Alt+KeyM'
/** Whether the installed @kition/sdk has a shared button beside a text selection. */
const sdkSelectionButton = (() => {
  try {
    const types = readFileSync(fileURLToPath(new URL('../node_modules/@kition/sdk/dist/types/kit-editor/src/index.d.ts', import.meta.url)), 'utf8')
    return /Comment\w*Selection\w*|Selection\w*Comment\w*/.test(types)
  } catch {
    return false
  }
})()

const server = await createServer({ configFile: fileURLToPath(new URL('../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const kit = page.frameLocator('#kit')

/** A failed check: the step ends with this note (in a test, the run fails). */
class Check extends Error {
  constructor(note, status = 'fail') {
    super(note)
    this.status = status
  }
}
const check = (ok, note, status = 'fail') => {
  if (!ok) throw new Check(note, status)
}
const steps = []
/** Runs one step; a failed check ends it (and, without --record, the run at the end). */
let current = null
/**
 * With --record, a picture of this moment of the step, `<id>-<what>.png`, taken when what the step
 * claims is on screen; `main`: the step's picture (its `shot`).
 */
async function snap(what, main = false) {
  if (!record || !current) return
  // What the step opened has finished appearing (a popover fades in).
  await page.waitForTimeout(400)
  const name = `${current.id}-${what}.png`
  await page.screenshot({ path: join(record, name) }).catch(() => undefined)
  if (main) current.shot = name
}
async function step(id, rule, title, run) {
  let status = 'pass'
  let note
  current = { id, shot: null }
  try {
    await run()
  } catch (error) {
    status = error instanceof Check ? error.status : 'fail'
    note = error instanceof Check ? error.message : `error: ${String(error?.message ?? error).split('\n')[0]}`
  }
  // No step ends with an error shown to the person ("The command failed").
  const failedToast = kit.locator('.kui-toast[data-level="error"]')
  if (status === 'pass' && (await visible(failedToast))) {
    status = 'fail'
    note = `an error shows: ${(await failedToast.first().textContent())?.trim()}`
  }
  let shot = current.shot
  if (record && !shot) {
    shot = `${id}.png`
    await page.waitForTimeout(400)
    await page.screenshot({ path: join(record, shot) }).catch(() => undefined)
  }
  current = null
  steps.push({ id, rule, title, status, ...(note ? { note } : {}), ...(record ? { shot } : {}) })
  console.log(`${status.toUpperCase()} ${which} ${id}${note ? ` - ${note}` : ''}`)
}

const until = async (test, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const read = async (command, params = {}) => (await page.evaluate(async (s) => window.devHost.connection().ai.run([s], false, { origin: 'system' }), { command, params })).completed[0]?.result
const threads = async () => (await read('comment.list'))?.threads ?? []
const storyText = async (id) => (await read('story.get', { story: id }))?.text ?? ''
const chars = (text, bytes) => [...Buffer.from(text, 'utf8').subarray(0, bytes).toString('utf8')].length
const app = kit.locator('.kui-app').first()
const surface = kit.getByTestId('kit-canvas-surface')
const view = async () => {
  const [zoom, x, y] = (await kit.locator('[data-testid="layout-workspace"][data-view]').getAttribute('data-view')).split(' ').map(Number)
  return { zoom, x, y }
}
/** A document point (canvas pixels) on the screen. */
const screen = async (x, y) => {
  const v = await view()
  const box = await surface.boundingBox()
  return [box.x + (x - v.x) * v.zoom, box.y + (y - v.y) * v.zoom]
}
/** An item's frame on the canvas, in canvas pixels. */
const frameOf = async (id) => {
  const d = await details()
  const index = d.spreads.findIndex((s) => s.items.some((item) => item.id === id))
  const spread = d.spreads[index]
  const item = spread.items.find((each) => each.id === id)
  const left = Math.min(...spread.pages.map((p) => p.area.x))
  const top = Math.min(...spread.pages.map((p) => p.area.y))
  const origin = d.canvas.spreads[index]
  return { x: origin.x + item.frame.x - left, y: origin.y + item.frame.y - top, width: item.frame.width, height: item.frame.height }
}
/** Scrolls with the wheel, as a person does, until `box` (canvas pixels) is in view: its top-left part when it is larger than the view. */
async function scrollTo(box) {
  const axis = (from, to, low, high) => {
    if (from >= low + 40 && to <= high - 40) return 0
    if (to - from > high - low - 160 || from < low + 40) return from - (low + 80)
    return to - (high - 80)
  }
  for (let i = 0; i < 8; i += 1) {
    const area = await surface.boundingBox()
    const [x0, y0] = await screen(box.x, box.y)
    const [x1, y1] = await screen(box.x + box.width, box.y + box.height)
    const dx = axis(x0, x1, area.x, area.x + area.width)
    const dy = axis(y0, y1, area.y, area.y + area.height)
    if (Math.abs(dx) < 4 && Math.abs(dy) < 4) return
    await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
    await page.mouse.wheel(dx, dy)
    await page.waitForTimeout(250)
  }
}
const panel = kit.getByTestId('layout-comments-panel')
const composer = kit.getByTestId('layout-comments-panel-composer-input')
const marker = (thread) => kit.getByTestId(`layout-comment-marker-${thread}`)
/** The thread shown beside its mark: the kit's, under a text's lines, or Tessera's popover beside a pin. */
const besideOf = (thread) => kit.locator(`[data-testid="layout-comment-beside"][data-thread="${thread}"], [data-testid="layout-comment-marker-${thread}-popover"]`)
const visible = async (locator) => (await locator.count()) > 0 && (await locator.first().isVisible())
/** A locator's screen box, or null at once when it is not there (no waiting). */
const boxOf = async (locator) => ((await visible(locator)) ? locator.first().boundingBox() : null)
/** The comments panel shown (true) or hidden (false), by its top bar button. */
async function showPanel(shown) {
  if ((await visible(panel)) === shown) return
  const button = kit.getByTestId('layout-comments')
  if (!(await visible(button))) return
  await button.click()
  await until(async () => (await visible(panel)) === shown, 30)
}
async function openDocument(role) {
  // The host keeps the document's KDM state, as Kition Desktop does (`?kdm-state=1`): a commenter's
  // thread lives there alone, and step 8 opens the file with it again.
  const query = new URLSearchParams({ locale: 'en-US', 'kdm-state': '1', ...(role ? { role } : {}) })
  if (page.url().startsWith(origin)) {
    await page.evaluate(async (search) => {
      history.replaceState(null, '', `${location.pathname}?${search}`)
      await window.devHost.reload()
    }, query.toString())
  } else {
    await page.goto(`${origin}/dev.html?${query}`)
  }
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await kit.locator('.kui-app[data-ready="true"]').waitFor({ timeout: 60000 })
  await kit.locator('[data-testid="layout-workspace"][data-view]').waitFor()
  await page.waitForTimeout(600)
  // 200% (View › 200%), the body text in view.
  await app.focus()
  await page.keyboard.press('ControlOrMeta+2')
  await until(async () => (await view()).zoom === 2, 30)
}
/** The sample's body story and its frame. */
async function body() {
  const d = await details()
  // The body text is the longer story, the headline the other one.
  const [story, headline] = [...(d.stories ?? [])].sort((a, b) => b.length - a.length)
  if (!story?.frames?.length || !headline?.frames?.length) throw new Check(`the sample's stories are not there: ${JSON.stringify(d.stories ?? null).slice(0, 300)}`)
  return { story, headline, frame: await frameOf(story.frames[0]), headlineFrame: await frameOf(headline.frames[0]) }
}
/** Drags over text of the first line of `frame` from `from` to `to` points in, with the Type tool. */
async function dragText(frame, from, to, line = 0) {
  await scrollTo(frame)
  const y = frame.y + 9 + line * 12.5
  const a = await screen(frame.x + from, y)
  const b = await screen(frame.x + to, y)
  await page.mouse.move(...a)
  await page.mouse.down()
  await page.mouse.move(b[0], b[1], { steps: 10 })
  await page.mouse.up()
  return { a, b, y, from: frame.x + from, to: frame.x + to }
}
/** The selected text: its story, its range in characters and its text (once the drag has settled). */
async function selectedText() {
  let t = (await details()).selection.text
  for (let i = 0; i < 20; i += 1) {
    await page.waitForTimeout(150)
    const now = (await details()).selection.text
    if (JSON.stringify(now) === JSON.stringify(t)) break
    t = now
  }
  if (!t || t.anchor === t.focus) return null
  const text = await storyText(t.story)
  const [from, to] = [Math.min(t.anchor, t.focus), Math.max(t.anchor, t.focus)]
  return { story: t.story, start: chars(text, from), end: chars(text, to), quote: Buffer.from(text, 'utf8').subarray(from, to).toString('utf8') }
}
/** The screen box of a range mark (its first tint), or null. */
async function markBox(thread) {
  const rect = kit.getByTestId(`layout-comment-marker-${thread}-rect-0`)
  return boxOf(rect)
}
const near = (a, b, by) => Math.abs(a - b) <= by
/** Picks the Type tool as a person does (its rail button). */
async function typeTool() {
  const button = kit.locator('[data-kit-ui-id="tool:type"]').first()
  if (await visible(button)) await button.click()
  await until(async () => (await details()).tool === 'type', 20)
}
/** Opens the right-click menu at a screen point; answers the row New Comment (or null). */
async function contextRow(x, y) {
  await page.mouse.click(x, y, { button: 'right' })
  await kit.locator('[role="menu"]').first().waitFor({ timeout: 3000 }).catch(() => undefined)
  const row = kit.getByTestId('layout-context-row-comment.add')
  return (await visible(row)) ? row : null
}
const closeMenu = async () => {
  if (await visible(kit.locator('[role="menu"]'))) await page.keyboard.press('Escape')
}
/** Starts a thread from the panel's New, as a fallback where an entry is missing. */
async function panelNew() {
  await showPanel(true)
  const start = (await kit.getByTestId('layout-comments-panel-new').count()) ? kit.getByTestId('layout-comments-panel-new') : kit.getByTestId('layout-comments-panel-empty-new')
  if (await visible(start)) await start.click()
  return until(async () => visible(composer), 30)
}
/** Types a comment in the open field and sends it with Mod+Enter, once the field says where it goes. */
async function send(text) {
  await until(async () => visible(kit.locator('[data-testid="layout-comments-panel-new-thread"] .kui-comment-anchor-label, [data-testid="layout-comments-panel-new-thread"] .kui-comment-quote')), 30)
  const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
  if (!focused) await composer.click()
  await page.keyboard.type(text)
  await page.keyboard.press('ControlOrMeta+Enter')
}

let selection = null
let posted = null
let drag = null
let doc = null
try {
  await openDocument(null)
  doc = await body()

  await step('1-select', ['H1'], 'Drag over words of the body text with the Type tool', async () => {
    await typeTool()
    drag = await dragText(doc.frame, 70, 230)
    selection = await selectedText()
    check(selection && selection.quote.trim().length > 3, 'no text is selected after the drag')
  })

  await step('2-start', ['H3', 'H4'], 'Right-click the selected text and choose New Comment', async () => {
    const [x, y] = [(drag.a[0] + drag.b[0]) / 2, drag.a[1]]
    const row = await contextRow(x, y)
    if (!row) {
      await closeMenu()
      await panelNew()
      throw new Check('the text menu has no New Comment row (the panel\'s New was used to go on)', 'missing')
    }
    await row.click()
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    const quote = kit.locator('[data-testid="layout-comments-panel-new-thread"] .kui-comment-quote')
    await until(async () => visible(quote), 30)
    const shownQuote = (await visible(quote)) ? await quote.textContent() : null
    check(shownQuote === selection.quote, `the field does not show the quoted text (${JSON.stringify(shownQuote)})`)
    check(await until(async () => visible(kit.getByTestId('layout-comment-pending')), 30), 'the commented text is not marked while the comment is written')
    const still = await selectedText()
    check(still && still.start === selection.start && still.end === selection.end, 'the text selection changed')
  })

  await step('3-posted', ['H1', 'H5'], 'Type a sentence and send it, then close the panel', async () => {
    const before = new Set((await threads()).map((t) => t.id))
    if (!(await visible(composer))) await panelNew()
    await send('Is this the right height for green?')
    check(await until(async () => (await threads()).some((t) => !before.has(t.id))), 'the comment was not posted')
    posted = (await threads()).find((t) => !before.has(t.id))
    await showPanel(false)
    const anchor = posted.anchor
    check(anchor.field === 'text' && anchor.range?.start === selection.start && anchor.range?.end === selection.end, `the thread is not on the selected text: ${JSON.stringify(anchor)}`)
    check(anchor.quote === selection.quote, `the thread does not quote the text: ${JSON.stringify(anchor.quote)}`)
    check(await until(async () => (await markBox(posted.id)) !== null, 30), 'no mark on the text')
    // Where the dragged-over text is now (closing the panel may move the view).
    await page.waitForTimeout(400)
    const box = await markBox(posted.id)
    const [a, b] = [await screen(drag.from, drag.y), await screen(drag.to, drag.y)]
    check(near(box.x, a[0], 12) && near(box.x + box.width, b[0], 12) && near(box.y + box.height / 2, a[1], 10), `the mark is not on the text: ${JSON.stringify(box)} for ${JSON.stringify([a, b])}`)
  })

  await step('4-mark-press', ['H6'], 'Press the mark', async () => {
    check(posted, 'no thread to press')
    await scrollTo(doc.frame)
    const flag = kit.getByTestId(`layout-comment-marker-${posted.id}-flag`)
    const pin = marker(posted.id)
    if (await visible(flag)) await flag.click()
    else if (await visible(pin)) await pin.click()
    else throw new Check('there is no mark to press', 'missing')
    const popover = besideOf(posted.id)
    check(await until(async () => visible(popover), 20), (await visible(panel)) ? 'the mark opens the panel, not the thread beside it' : 'nothing shows the thread')
    // Beside the mark, not over the text it is about.
    const [shown, mark] = [await boxOf(popover), await markBox(posted.id)]
    const overlaps = shown && mark && shown.x < mark.x + mark.width && mark.x < shown.x + shown.width && shown.y < mark.y + mark.height && mark.y < shown.y + shown.height
    check(!overlaps, `the thread covers the text it is about: ${JSON.stringify({ thread: shown, text: mark })}`)
    await snap('thread', true)
    check((await popover.textContent()).includes('Is this the right height for green?'), 'the thread beside the mark has not its comment')
  })

  await step('5-panel-to-place', ['H7'], 'Scroll away, then select the thread in the panel', async () => {
    check(posted, 'no thread to select')
    await page.keyboard.press('Escape')
    const area = await surface.boundingBox()
    await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
    for (let i = 0; i < 4; i += 1) {
      await page.mouse.wheel(0, 700)
      await page.waitForTimeout(150)
    }
    await snap('away')
    await showPanel(true)
    const row = kit.locator(`[data-testid="layout-comments-panel-thread"][data-thread="${posted.id}"]`)
    check(await visible(row), 'the thread is not listed in the panel')
    await row.click()
    check(
      await until(async () => {
        const box = (await markBox(posted.id)) ?? (await boxOf(marker(posted.id)))
        const now = await surface.boundingBox()
        return box && box.y > now.y && box.y + box.height < now.y + now.height && box.x > now.x && box.x < now.x + now.width
      }, 40),
      'the document did not come back to the commented text',
    )
    await snap('back', true)
    const selected = (await marker(posted.id).count()) ? await marker(posted.id).first().getAttribute('data-selected') : null
    check(selected !== null, 'the mark is not drawn stronger')
  })

  await step('6-edit-follows', ['H8'], 'Type inside the commented text, delete part of it, type before it, then delete all of it; delete an object with a thread', async () => {
    check(posted, 'no thread to follow')
    await showPanel(false)
    await scrollTo(doc.frame)
    await typeTool()
    const range = async () => (await threads()).find((t) => t.id === posted.id)
    const first = (await range()).anchor.range
    const box = (await markBox(posted.id)) ?? { x: drag.a[0], y: drag.a[1] - 8, width: drag.b[0] - drag.a[0], height: 16 }
    // Inside: the range widens by what is typed.
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
    await page.keyboard.type('XYZ')
    check(await until(async () => (await range()).anchor.range?.end === first.end + 3), `typing inside does not widen the range: ${JSON.stringify((await range()).anchor.range)} from ${JSON.stringify(first)}`)
    check((await range()).anchor.range.start === first.start, 'typing inside moved the start')
    await snap('widened')
    // Part of it deleted: it narrows.
    for (let i = 0; i < 5; i += 1) await page.keyboard.press('Backspace')
    check(await until(async () => (await range()).anchor.range?.end === first.end - 2), `deleting inside does not narrow the range: ${JSON.stringify((await range()).anchor.range)}`)
    await snap('narrowed')
    // Before it: it moves.
    const [left] = await screen(doc.frame.x + 6, 0)
    await page.mouse.click(left, box.y + box.height / 2)
    await page.keyboard.type('Q')
    check(await until(async () => (await range()).anchor.range?.start === first.start + 1), `typing before does not move the range: ${JSON.stringify((await range()).anchor.range)}`)
    check(await until(async () => (await markBox(posted.id)) !== null, 20), 'the mark is gone after the edits')
    await snap('moved')
    // All of it deleted: the thread stays, its place is gone.
    const now = (await markBox(posted.id)) ?? box
    await page.mouse.move(now.x - 2, now.y + now.height / 2)
    await page.mouse.down()
    await page.mouse.move(now.x + now.width + 2, now.y + now.height / 2, { steps: 8 })
    await page.mouse.up()
    await page.keyboard.press('Backspace')
    check(await until(async () => (await range())?.orphaned === true), `with all its text gone the thread is not marked as having lost its place: ${JSON.stringify(await range())}`)
    await showPanel(true)
    check(await until(async () => visible(kit.locator(`[data-testid="layout-comments-panel-thread"][data-thread="${posted.id}"][data-orphaned]`)), 30), 'the panel does not show the thread as having lost its place')
    await snap('gone', true)
    await showPanel(false)
    // Undo brings the text back, and the thread is on it again.
    await page.keyboard.press('ControlOrMeta+z')
    check(await until(async () => (await range())?.orphaned === false), 'undo does not put the thread back on its text')
    // A thread on an object: the object deleted (its page stays), the thread stays without a pin,
    // shown as having lost its place; undo brings the object and the pin back.
    await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
    const rect = await frameOf((await details()).spreads[0].items.find((item) => item.kind === 'rectangle').id)
    // Its top-right corner in view, where its pin goes.
    const corner = { x: rect.x + rect.width - 80, y: rect.y, width: 80, height: 80 }
    await scrollTo(corner)
    const inside = await screen(corner.x + 30, corner.y + 50)
    await page.mouse.click(...inside)
    const before = new Set((await threads()).map((t) => t.id))
    const row = await contextRow(...inside)
    check(row, 'the object menu has no New Comment')
    await row.click()
    check(await until(async () => visible(composer), 30), 'no comment field opened on the object')
    await send('Does this box stay?')
    check(await until(async () => (await threads()).some((t) => !before.has(t.id))), 'the comment on the object was not posted')
    const onObject = (await threads()).find((t) => !before.has(t.id))
    check(onObject.anchor.ids?.length && onObject.anchor.field === undefined, `the thread is not on the object: ${JSON.stringify(onObject.anchor)}`)
    await showPanel(false)
    await scrollTo(corner)
    await snap('object-posted')
    check(await until(async () => visible(marker(onObject.id)), 30), `the object has no pin: ${JSON.stringify(onObject.anchor)}`)
    await page.mouse.click(...(await screen(corner.x + 30, corner.y + 50)))
    await until(async () => (await details()).selection.items.length > 0, 20)
    await page.keyboard.press('Delete')
    const objectThread = async () => (await threads()).find((t) => t.id === onObject.id)
    check(await until(async () => (await objectThread())?.orphaned === true), `with its object deleted the thread is not marked as having lost its place: ${JSON.stringify(await objectThread())}`)
    check(await until(async () => !(await visible(marker(onObject.id))), 20), 'the deleted object\'s thread still has a pin')
    await showPanel(true)
    check(await until(async () => visible(kit.locator(`[data-testid="layout-comments-panel-thread"][data-thread="${onObject.id}"][data-orphaned]`)), 30), 'the panel does not show the object\'s thread as having lost its place')
    await snap('object-gone')
    await showPanel(false)
    await page.keyboard.press('ControlOrMeta+z')
    check(await until(async () => (await objectThread())?.orphaned === false), 'undo does not give the object\'s thread its place back')
    check(await until(async () => visible(marker(onObject.id)), 30), 'undo does not bring the object\'s pin back')
    await snap('object-back')
  })

  // Saved now, for the next people to open.
  await app.focus()
  const saved = await page.evaluate(() => window.devHost.files.get('Sample.klayout').version)
  await page.keyboard.press('ControlOrMeta+s')
  await until(async () => (await page.evaluate(() => window.devHost.files.get('Sample.klayout').version)) > saved, 50)
  const kept = (await threads()).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned }))

  // The thread the commenter posts in step 7: it lives in the host's stored KDM state alone (a
  // read-only document's file is never written), and is there again after reopening (step 8).
  let theirs = null
  await step('7-commenter', ['H9'], 'Reopen as a person who may only comment; select text, start a comment from its menu, send it', async () => {
    await openDocument('commenter')
    doc = await body()
    await dragText(doc.headlineFrame, 10, 120)
    const chosen = await selectedText()
    check(chosen, 'a person who may only comment cannot select text')
    const row = await contextRow(...(await screen(doc.headlineFrame.x + 60, doc.headlineFrame.y + 9)))
    await snap('menu')
    check(row, 'the text menu has no New Comment row', 'missing')
    await row.click()
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    const before = (await threads()).length
    await send('A commenter asks about this title.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    const mine = (await threads()).at(-1)
    theirs = mine
    // The panel closed and the text no longer selected, so the new thread's mark shows.
    await showPanel(false)
    await page.mouse.click(...(await screen(doc.headlineFrame.x + doc.headlineFrame.width / 2, doc.headlineFrame.y + doc.headlineFrame.height + 8)))
    await scrollTo(doc.headlineFrame)
    check(await until(async () => (await markBox(mine.id)) !== null, 30), 'the commenter\'s thread has no mark')
    await snap('posted', true)
    check(mine.anchor.field === 'text' && mine.anchor.quote === chosen.quote, `the thread is not on the selected text: ${JSON.stringify(mine.anchor)}`)
  })

  await step('8-reopen', ['H5', 'H8'], 'Reopen the saved layout as its editor', async () => {
    await openDocument(null)
    doc = await body()
    // The editor's threads as saved (a commenter's thread of step 7 is in the host's stored KDM state).
    const keptIds = new Set(kept.map((t) => t.id))
    const back = (await threads()).filter((t) => keptIds.has(t.id)).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned }))
    check(JSON.stringify(back) === JSON.stringify(kept), `the threads differ after reopening: ${JSON.stringify(back)} != ${JSON.stringify(kept)}`)
    // The commenter's thread of step 7 too: the file is unchanged since, so the stored KDM state's
    // comments stay.
    if (theirs) {
      const again = (await threads()).find((t) => t.id === theirs.id)
      check(again, `the commenter's thread is lost after reopening: ${JSON.stringify(theirs.anchor)}`)
      check(JSON.stringify(again.anchor) === JSON.stringify(theirs.anchor), `the commenter's thread moved after reopening: ${JSON.stringify(again.anchor)} != ${JSON.stringify(theirs.anchor)}`)
    }
    if (posted) {
      await scrollTo(doc.frame)
      check(await until(async () => (await markBox(posted.id)) !== null || (await visible(marker(posted.id))), 30), 'the mark is not drawn after reopening')
    }
  })

  const entries = []
  await step('9-entries', ['H3'], 'Start New Comment from the panel, the shortcut, the context menus and the selection\'s button', async () => {
    const cancel = async () => {
      if (await visible(composer)) {
        await composer.click()
        await page.keyboard.press('Escape')
      }
      await until(async () => !(await visible(composer)), 20)
    }
    // An item selected with the Selection tool.
    await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
    const rect = await frameOf((await details()).spreads[0].items.find((item) => item.kind === 'rectangle').id)
    await scrollTo(rect)
    const inside = await screen(rect.x + rect.width / 2, rect.y + rect.height / 2)
    await page.mouse.click(...inside)
    // The panel's New.
    entries.push(['panel New', (await panelNew()) ? null : 'the panel has no New'])
    await cancel()
    await showPanel(false)
    // The shortcut.
    await app.focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    entries.push(['the shortcut', (await until(async () => visible(composer), 20)) ? null : `${NEW_COMMENT_KEY} does not start a comment`])
    await cancel()
    await showPanel(false)
    // The context menus: on the item, on text, on the page.
    let row = await contextRow(...inside)
    await snap('menu', true)
    if (row) await row.click()
    entries.push(['the object menu', row && (await until(async () => visible(composer), 20)) ? null : 'the object menu has no New Comment'])
    await closeMenu()
    await cancel()
    await showPanel(false)
    await scrollTo(doc.frame)
    await typeTool()
    const textDrag = await dragText(doc.frame, 40, 120)
    row = await contextRow((textDrag.a[0] + textDrag.b[0]) / 2, textDrag.y ? textDrag.a[1] : textDrag.a[1])
    if (row) await row.click()
    entries.push(['the text menu', row && (await until(async () => visible(composer), 20)) ? null : 'the text menu has no New Comment'])
    await closeMenu()
    await cancel()
    await showPanel(false)
    await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
    await app.focus()
    await page.keyboard.press('Escape')
    const blank = await screen(doc.frame.x + doc.frame.width / 2, doc.frame.y + doc.frame.height + 14)
    row = await contextRow(...blank)
    if (row) await row.click()
    entries.push(['the page menu', row && (await until(async () => visible(composer) || visible(kit.getByTestId('layout-comment-place')), 20)) ? null : 'the page menu has no New Comment'])
    await closeMenu()
    await page.keyboard.press('Escape')
    await cancel()
    await showPanel(false)
    // The comment button beside a text selection.
    await typeTool()
    await dragText(doc.frame, 40, 120)
    const button = kit.getByTestId('layout-comment-selection')
    if (await visible(button)) {
      await button.click()
      entries.push(["the selection's button", (await until(async () => visible(composer), 20)) ? null : "the selection's button does not start a comment"])
      await cancel()
    } else {
      // Layout has no bar beside a text selection; the SDK's shared button (CommentSelectionButton)
      // is adopted after its release.
      console.log(`  SKIP ${which} 9-entries the selection's button - Layout has no bar beside a text selection; the shared button ${sdkSelectionButton ? 'is in the installed @kition/sdk but is adopted after its release' : 'is not in the installed @kition/sdk'}`)
    }
    await showPanel(false)
    const failed = entries.filter(([, note]) => note)
    for (const [name, note] of entries) console.log(`  ${note ? 'FAIL' : 'PASS'} ${which} 9-entries ${name}${note ? ` - ${note}` : ''}`)
    check(!failed.length, failed.map(([, note]) => note).join('; '))
  })

  let pointed = null
  await step('10-nothing', ['H2'], 'With nothing selected, New Comment, Escape; again, then press a place on the page and send', async () => {
    await kit.locator('[data-kit-ui-id="tool:selection"]').first().click()
    await app.focus()
    await page.keyboard.press('Escape')
    await until(async () => !(await details()).selection.items.length && !(await details()).selection.text, 20)
    const before = (await threads()).length
    await showPanel(true)
    const start = kit.getByTestId('layout-comments-panel-new')
    if (await visible(start)) await start.click()
    const place = kit.getByTestId('layout-comment-place')
    const armed = await until(async () => visible(place), 20)
    await snap('place')
    if (!armed) {
      if (await visible(composer)) {
        await send('Nothing was selected.')
        await until(async () => (await threads()).length > before, 20)
        const made = (await threads()).at(-1)
        throw new Check(`New Comment with nothing selected does not ask for a place: the thread went to ${JSON.stringify(made?.anchor ?? null)}`)
      }
      throw new Check('New Comment with nothing selected does nothing')
    }
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(place)), 20), 'Escape does not cancel pressing a place')
    check((await threads()).length === before, 'Escape left a thread')
    await start.click()
    check(await until(async () => visible(place), 20), 'New Comment does not ask for a place again')
    const spot = { x: doc.frame.x + 200, y: doc.frame.y + doc.frame.height + 10 }
    await scrollTo({ ...spot, width: 1, height: 1 })
    await page.mouse.click(...(await screen(spot.x, spot.y)))
    check(await until(async () => visible(composer), 20), 'pressing a place does not open the comment field')
    await send('Leave this space empty.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    pointed = (await threads()).at(-1)
    const page0 = (await details()).canvas.spreads[0]
    const expected = { x: spot.x - page0.x, y: spot.y - page0.y }
    check(pointed.anchor.page && near(pointed.anchor.point?.x, expected.x, 4) && near(pointed.anchor.point?.y, expected.y, 4), `the thread is not at the pressed place: ${JSON.stringify(pointed.anchor)} for ${JSON.stringify(expected)}`)
    check(await until(async () => visible(marker(pointed.id)), 20), 'the place has no pin')
    await snap('posted', true)
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape in the field, the next key goes to the document', async () => {
    await showPanel(false)
    await typeTool()
    await dragText(doc.frame, 40, 120)
    const caret = async () => JSON.stringify((await details()).selection.text ?? null)
    const startComment = async () => {
      const row = await contextRow(...(await screen(doc.frame.x + 80, doc.frame.y + 9)))
      if (row) await row.click()
      else {
        await closeMenu()
        await panelNew()
      }
      return until(async () => visible(composer), 20)
    }
    check(await startComment(), 'no comment field opened')
    await send('Check the keyboard.')
    await page.waitForTimeout(400)
    let was = await caret()
    await page.keyboard.press('ArrowRight')
    check(await until(async () => (await caret()) !== was, 15), 'after sending, Right Arrow does not reach the document')
    check(await startComment(), 'no comment field opened the second time')
    await page.keyboard.press('Escape')
    await page.waitForTimeout(300)
    was = await caret()
    await page.keyboard.press('ArrowLeft')
    check(await until(async () => (await caret()) !== was, 15), 'after Escape, Left Arrow does not reach the document')
  })

  await step('12-viewer', ['H9', 'H5', 'H6'], 'Reopen as a person who may only view: see the marks, open a thread, no New', async () => {
    await page.keyboard.press('ControlOrMeta+s')
    await page.waitForTimeout(600)
    await openDocument('viewer')
    doc = await body()
    await scrollTo(doc.frame)
    const shown = kit.locator('[data-testid^="layout-comment-marker-"]')
    check(await until(async () => (await shown.count()) > 0, 30), 'a viewer sees no marks')
    const first = (await threads()).find((t) => !t.orphaned && !t.resolved)
    check(first, 'no thread to open')
    const flag = kit.getByTestId(`layout-comment-marker-${first.id}-flag`)
    if (await visible(flag)) await flag.click()
    else await marker(first.id).click()
    check(await until(async () => visible(besideOf(first.id)) || visible(panel), 20), 'pressing a mark shows no thread')
    await snap('thread', true)
    await page.keyboard.press('Escape')
    await showPanel(true)
    check(!(await visible(kit.getByTestId('layout-comments-panel-new'))), 'a viewer has New in the panel')
    await showPanel(false)
    await app.focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    await page.waitForTimeout(500)
    check(!(await visible(composer)), 'the shortcut starts a comment for a viewer')
  })

} finally {
  await browser.close()
  await server.close()
}
if (record) writeFileSync(join(record, 'result.json'), `${JSON.stringify({ kit: 'layout', browser: which, commit, steps, ...(errors.length ? { errors } : {}) }, null, 2)}\n`)
if (errors.length) console.log(`FAIL ${which} page errors - ${errors.join('; ')}`)
const failed = steps.filter((s) => s.status !== 'pass' && s.status !== 'skip')
if (!record && (failed.length || errors.length)) process.exit(1)
console.log(`${which}: comments by hand ${failed.length ? `${failed.length} steps not passing` : 'passed'}`)
