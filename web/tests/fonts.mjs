// The fonts the kit brings (the files `resources.lock.json` lists, which `pnpm engine` lays out in
// `public/resources/`), with the built engine and no browser:
//   node tests/fonts.mjs
// Every file the engine may ask for is there, with its licence; a layout asks only for the fonts its
// text is set in: Latin and Chinese text never for the Korean face; Korean text does, and once the
// engine has it the open layout draws real glyphs, each syllable its own, not the missing-glyph box.
// Needs `pnpm engine`. Prints PASS or FAIL per step.
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const web = fileURLToPath(new URL('..', import.meta.url))
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

const lock = JSON.parse(fs.readFileSync(path.join(web, '../resources.lock.json'), 'utf8'))
const locked = new Map(lock.files.map((file) => [file.path, file]))
/** The bytes of a file of the lock: its name in the folder is its content's. */
const read = (name) => fs.readFileSync(path.join(web, 'public/resources/fonts', `${locked.get(name).sha256}${path.extname(name)}`))
const lacks = (names) => names.filter((name) => {
  try {
    return crypto.createHash('sha256').update(read(name)).digest('hex') !== locked.get(name).sha256
  } catch {
    return true
  }
})
/** The faces the engine is set in and the font menu shows, each in the lock. */
const PACKAGE = [
  'bricolage-grotesque/BricolageGrotesque-Variable.ttf',
  'droid-sans-fallback/DroidSansFallbackFull.ttf',
  'inter-static/Inter-Medium.ttf',
  'inter-static/Inter-Regular.ttf',
  'inter-static/Inter-SemiBold.ttf',
  'inter/Inter-Variable.ttf',
  'jetbrains-mono-static/JetBrainsMono-Regular.ttf',
  'jetbrains-mono/JetBrainsMono-Variable.ttf',
  'lora/Lora-Variable.ttf',
  'nanum-gothic/NanumGothic-Regular.ttf',
  'source-sans-3/SourceSans3-Bold.ttf',
  'source-sans-3/SourceSans3-It.ttf',
  'source-sans-3/SourceSans3-Regular.ttf',
  'source-sans-3/SourceSans3-Semibold.ttf',
  'source-serif-4/SourceSerif4-Bold.ttf',
  'source-serif-4/SourceSerif4-BoldIt.ttf',
  'source-serif-4/SourceSerif4-It.ttf',
  'source-serif-4/SourceSerif4-Regular.ttf',
  'source-serif-4/SourceSerif4-Semibold.ttf',
]
const unlisted = PACKAGE.filter((file) => !locked.has(`fonts/${file}`))
const absent = lacks(lock.files.map((file) => file.path))
step('every font is in the package', unlisted.length === 0 && absent.length === 0, [...unlisted, ...absent].join(', '))
const korean = 'nanum-gothic/NanumGothic-Regular.ttf'

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_layout_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_layout_kit_bg.wasm')) })
/** The font files the engine asks for, by name; the page reads each as the lock names it. */
const FONTS = 'fonts/'
const names = (paths) => JSON.parse(paths).map((file) => {
  if (!file.startsWith(FONTS)) throw new Error(`${file} is no font`)
  return file.slice(FONTS.length)
})
const wanted = (doc) => names(doc.packageResources())
const give = (files) => files.filter((file) => engine.LayoutDocument.addPackageResource(FONTS + file, new Uint8Array(read(FONTS + file)))).length
/** Gives the engine what `doc` asks for until it needs nothing new, as the editor's worker does; answers the files. */
function settle(doc) {
  const given = []
  for (let files = wanted(doc); files.length; files = wanted(doc)) {
    if (!(give(files) > 0)) throw new Error(`${files} have no face`)
    given.push(...files)
  }
  return given
}

/** A layout whose one frame says `text`. */
function layout(text) {
  const doc = engine.LayoutDocument.create('Fonts.klayout', 612, 792)
  doc.execute('frame.add', JSON.stringify({ frame: { x: 72, y: 72, width: 400, height: 120 }, content: 'text', text }))
  doc.execute('edit.deselectAll', '{}')
  return doc
}
const picture = (doc) => Buffer.from(doc.render(0, 0, 2, 800, 500))
const same = (a, b) => Buffer.compare(a, b) === 0

const latin = layout('Quarterly report \u4e2d\u6587')
const files = settle(latin)
step('Latin and Chinese text asks for its two fonts', files.join() === 'source-serif-4/SourceSerif4-Regular.ttf,droid-sans-fallback/DroidSansFallbackFull.ttf', files.join())
picture(latin)
step('Latin and Chinese text asks for no more fonts', wanted(latin).length === 0)

const [an, nyeong] = [layout('\uc548'), layout('\ub155')]
const boxes = [picture(an), picture(nyeong)]
step('Korean text asks for the Korean font', wanted(an).join() === korean && wanted(nyeong).join() === korean, wanted(an).join())
step('without it each syllable is the same', same(boxes[0], boxes[1]))

const before = picture(latin)
step('the Korean font adds faces, and comes with its licence', give([korean]) > 0 && read(locked.get(FONTS + korean).license.text).length > 0)
step('... and is asked for once', wanted(an).length === 0 && wanted(nyeong).length === 0)
const glyphs = [picture(an), picture(nyeong)]
step('with it each syllable of the open layouts is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('Latin and Chinese text looks as it did', same(picture(latin), before))
step('nothing is missing any more', [latin, an, nyeong].every((doc) => wanted(doc).length === 0))

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
