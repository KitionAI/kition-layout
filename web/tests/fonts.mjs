// The fonts of the package (its `resources/fonts/` folder), with the built engine and no browser:
//   node tests/fonts.mjs
// Every file the engine may ask for is there, with its licence; a layout asks only for the fonts its
// text is set in: Latin and Chinese text never for the Korean face; Korean text does, and once the
// engine has it the open layout draws real glyphs, each syllable its own, not the missing-glyph box.
// Needs `pnpm engine`. Prints PASS or FAIL per step.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const web = fileURLToPath(new URL('..', import.meta.url))
const fonts = path.join(web, 'public/resources/fonts')
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

/** The files of the package beside the engine, Source Sans 3 Regular (which the engine has) for the font menu. */
const PACKAGE = [
  'BricolageGrotesque-Variable.ttf',
  'DroidSansFallbackFull.ttf',
  'Inter-Medium.ttf',
  'Inter-Regular.ttf',
  'Inter-SemiBold.ttf',
  'Inter-Variable.ttf',
  'JetBrainsMono-Regular.ttf',
  'JetBrainsMono-Variable.ttf',
  'Lora-Variable.ttf',
  'NanumGothic-Regular.ttf',
  'SourceSans3-Bold.ttf',
  'SourceSans3-It.ttf',
  'SourceSans3-Regular.ttf',
  'SourceSans3-Semibold.ttf',
  'SourceSerif4-Bold.ttf',
  'SourceSerif4-BoldIt.ttf',
  'SourceSerif4-It.ttf',
  'SourceSerif4-Regular.ttf',
  'SourceSerif4-Semibold.ttf',
]
const absent = PACKAGE.filter((file) => !fs.existsSync(path.join(fonts, file)))
step('every font is in the package', absent.length === 0, absent.join(', '))
const korean = 'NanumGothic-Regular.ttf'

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_layout_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_layout_kit_bg.wasm')) })
/** The font files the engine asks for, by name; the page reads each from its package's `resources/` folder. */
const FONTS = 'fonts/'
const names = (paths) => JSON.parse(paths).map((file) => {
  if (!file.startsWith(FONTS)) throw new Error(`${file} is no font`)
  return file.slice(FONTS.length)
})
const wanted = (doc) => names(doc.packageResources())
const give = (files) => files.filter((file) => engine.LayoutDocument.addPackageResource(FONTS + file, new Uint8Array(fs.readFileSync(path.join(fonts, file))))).length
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
step('Latin and Chinese text asks for its two fonts', files.join() === 'SourceSerif4-Regular.ttf,DroidSansFallbackFull.ttf', files.join())
picture(latin)
step('Latin and Chinese text asks for no more fonts', wanted(latin).length === 0)

const [an, nyeong] = [layout('\uc548'), layout('\ub155')]
const boxes = [picture(an), picture(nyeong)]
step('Korean text asks for the Korean font', wanted(an).join() === korean && wanted(nyeong).join() === korean, wanted(an).join())
step('without it each syllable is the same', same(boxes[0], boxes[1]))

const before = picture(latin)
step('the Korean font adds faces, and comes with its licence', give([korean]) > 0 && fs.existsSync(path.join(fonts, 'NanumGothic-OFL.txt')))
step('... and is asked for once', wanted(an).length === 0 && wanted(nyeong).length === 0)
const glyphs = [picture(an), picture(nyeong)]
step('with it each syllable of the open layouts is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('Latin and Chinese text looks as it did', same(picture(latin), before))
step('nothing is missing any more', [latin, an, nyeong].every((doc) => wanted(doc).length === 0))

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
