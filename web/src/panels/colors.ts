/**
 * Colours as the Properties panel's colour picker reads and writes them:
 * RGB bytes for the picker, CMYK percentages as a printer reads them, and the colour value the
 * engine's commands take and read, the shared `kdm.Color` (`{rgb: "#RRGGBB"}`, or
 * `{cmyk: [c, m, y, k]}` with each amount 0 to 1, kept as CMYK). The screen shows CMYK by the
 * simple conversion (no colour profile), as the picker's preview. Pure, so it is tested in Node.
 */

export type Rgb = readonly [number, number, number]
export type Cmyk = readonly [number, number, number, number]
/** A colour the person chose, in the model they chose it in. */
export type PickedColor = { model: 'rgb'; rgb: Rgb } | { model: 'cmyk'; cmyk: Cmyk }
/** A colour as the engine stores, takes and reads it: the shared `kdm.Color`, in the forms a layout prints. */
export type KdmColor = { rgb: string } | { rgbFloat: readonly number[] } | { cmyk: readonly number[] } | { gray: number }

const byte = (value: number) => Math.max(0, Math.min(255, Math.round(value)))
const percent = (value: number) => Math.max(0, Math.min(100, Math.round(value * 10) / 10))

/** `#rrggbb` (or `rrggbb`, `#rgb`) as RGB bytes, or null. */
export function hexToRgb(text: string): Rgb | null {
  const hex = text.trim().replace(/^#/, '')
  const full = /^[0-9a-f]{3}$/i.test(hex) ? hex.replace(/./g, (digit) => digit + digit) : hex
  if (!/^[0-9a-f]{6}$/i.test(full)) return null
  return [Number.parseInt(full.slice(0, 2), 16), Number.parseInt(full.slice(2, 4), 16), Number.parseInt(full.slice(4, 6), 16)]
}

export function rgbToHex([r, g, b]: Rgb) {
  return `#${[r, g, b].map((value) => byte(value).toString(16).padStart(2, '0')).join('')}`
}

/** CMYK percentages on screen (no profile). */
export function cmykToRgb([c, m, y, k]: Cmyk): Rgb {
  const ink = (part: number) => 255 * (1 - Math.max(0, Math.min(100, part)) / 100) * (1 - Math.max(0, Math.min(100, k)) / 100)
  return [byte(ink(c)), byte(ink(m)), byte(ink(y))]
}

/** RGB bytes as CMYK percentages (no profile; black from the darkest channel). */
export function rgbToCmyk([r, g, b]: Rgb): Cmyk {
  const [rr, gg, bb] = [r / 255, g / 255, b / 255]
  const k = 1 - Math.max(rr, gg, bb)
  if (k >= 1) return [0, 0, 0, 100]
  const part = (channel: number) => percent(((1 - channel - k) / (1 - k)) * 100)
  return [part(rr), part(gg), part(bb), percent(k * 100)]
}

/** The colour as RGB bytes, for the picker and the swatch chip. */
export function pickedRgb(color: PickedColor): Rgb {
  return color.model === 'rgb' ? color.rgb : cmykToRgb(color.cmyk)
}

/** RGB bytes as the `kdm.Color` the engine takes (`{rgb: "#RRGGBB"}`). */
export function rgbParam(rgb: Rgb): KdmColor {
  return { rgb: rgbToHex(rgb).toUpperCase() }
}

/** The colour as the engine's commands take it (`object.color`, `swatch.add`): a `kdm.Color`, CMYK as fractions to a thousandth of a percent's tenth. */
export function colorParam(color: PickedColor): KdmColor {
  if (color.model === 'rgb') return rgbParam(color.rgb)
  return { cmyk: color.cmyk.map((part) => Math.round(percent(part) * 10) / 1000) }
}

/** A `kdm.Color`'s CMYK as percentages (to a tenth), or null when it is not a CMYK colour. */
export function cmykPercent(color: KdmColor | undefined): Cmyk | null {
  if (!color || !('cmyk' in color) || color.cmyk.length !== 4) return null
  const [c, m, y, k] = color.cmyk.map((part) => Math.round(part * 1000) / 10)
  return [c, m, y, k]
}

/** A swatch's colour as the engine reports it (`inspect().colors`: `hex` as the screen shows it, `color` as stored): CMYK when defined so, else RGB. */
export function swatchColor(entry: { hex?: string; color?: KdmColor } | undefined): PickedColor | null {
  if (!entry) return null
  const cmyk = cmykPercent(entry.color)
  if (cmyk) return { model: 'cmyk', cmyk }
  const rgb = entry.hex ? hexToRgb(entry.hex) : null
  return rgb ? { model: 'rgb', rgb } : null
}

/** Whether two colours are the same to the engine (what it would store). */
export function sameColor(a: PickedColor, b: PickedColor) {
  return JSON.stringify(colorParam(a)) === JSON.stringify(colorParam(b))
}
