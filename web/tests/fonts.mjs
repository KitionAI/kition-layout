// The fonts the editor serves its engine (src/packageFonts.ts), with the built engine and no browser:
//   node tests/fonts.mjs
// Every listed file is in the package with its licence; a layout of Latin and Chinese text never asks
// for the lazy ones; Korean text does, and once it has them the open layout draws real glyphs, each
// syllable its own, not the missing-glyph box. Needs `pnpm engine`. Prints PASS or FAIL per step.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { LAZY_FONTS, PACKAGE_FONTS } from '../src/packageFonts.ts'

const web = fileURLToPath(new URL('..', import.meta.url))
const fonts = path.join(web, 'public/fonts')
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

const absent = [...PACKAGE_FONTS, ...LAZY_FONTS].filter((file) => !fs.existsSync(path.join(fonts, file)))
step('every served font is in the package', absent.length === 0, absent.join(', '))
step('Nanum Gothic is served lazily, with its licence', LAZY_FONTS.includes('NanumGothic-Regular.ttf') && fs.existsSync(path.join(fonts, 'NanumGothic-OFL.txt')))

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_layout_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_layout_kit_bg.wasm')) })
const give = (files) => files.reduce((faces, file) => faces + engine.addFont(fs.readFileSync(path.join(fonts, file))), 0)
give(PACKAGE_FONTS)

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
picture(latin)
step('Latin and Chinese text asks for no more fonts', engine.wantsFonts() === false)

const [an, nyeong] = [layout('\uc548'), layout('\ub155')]
const boxes = [picture(an), picture(nyeong)]
step('Korean text asks for them', engine.wantsFonts() === true)
step('... once', engine.wantsFonts() === false)
step('without them each syllable is the same box', same(boxes[0], boxes[1]))

const before = picture(latin)
step('the lazy fonts add faces', give(LAZY_FONTS) > 0)
const glyphs = [picture(an), picture(nyeong)]
step('with them each syllable of the open layouts is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('Latin and Chinese text looks as it did', same(picture(latin), before))
step('nothing is missing any more', engine.wantsFonts() === false)

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
