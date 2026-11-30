import { Fragment, useState } from 'react'
import { Button, Checkbox, Choice, Dialog, NumberField, useKitEditor } from '@kition/sdk/editor'
import { Gallery, type GalleryItem } from '@kition/tessera/ui'
import type { DocumentInfo } from '../layout'
import { UNITS, type Unit } from '../units'
import { useEditorView } from '../viewContext'

/** Document sizes: print sizes, and the screen sizes Kition's designs start from (in points = px). */
export const PRESETS = [
  { id: 'letter', width: 612, height: 792, intent: 'print', unit: 'in' },
  { id: 'a4', width: 595.276, height: 841.89, intent: 'print', unit: 'mm' },
  { id: 'poster', width: 1080, height: 1440, intent: 'web', unit: 'px' },
  { id: 'square', width: 1080, height: 1080, intent: 'web', unit: 'px' },
  { id: 'story', width: 1080, height: 1920, intent: 'mobile', unit: 'px' },
  { id: 'landscape', width: 1920, height: 1080, intent: 'web', unit: 'px' },
] as const

type Preset = (typeof PRESETS)[number]['id'] | 'custom'

/** The cells of a size gallery (Document Setup, New Size): each preset's page shape, its name and its size. */
export function presetCells(presets: readonly (typeof PRESETS)[number][], t: (key: string, values?: Record<string, string | number>) => string, testId: string): GalleryItem[] {
  return presets.map((item) => {
    const name = t(`preset.${item.id}`)
    const size = item.unit === 'px' ? `${item.width} × ${item.height} px` : t(`presetSize.${item.id}`)
    return {
      key: item.id,
      label: `${name} (${size})`,
      className: 'layout-preset',
      testId: `${testId}-${item.id}`,
      preview: (
        <>
          <span className="layout-preset-shape" style={{ aspectRatio: `${item.width} / ${item.height}` }} aria-hidden="true" />
          <span>{name}</span>
          <span className="kui-muted">{size}</span>
        </>
      ),
    }
  })
}

/**
 * A size gallery's cells: three to a row, sharing the dialog's width (`fill`), as tall as the page
 * shape, the name and the size need.
 */
export const PRESET_GRID = { columns: 3, fill: true, cellSize: { width: 'auto', height: 'auto' }, gap: 8 } as const

/** The preset a page size is, if any (either orientation counts for print sizes). */
export function presetOf(width: number, height: number): Preset {
  const near = (a: number, b: number) => Math.abs(a - b) < 0.5
  return PRESETS.find((preset) => near(preset.width, width) && near(preset.height, height))?.id ?? 'custom'
}

/**
 * Document Setup with the New Document choices and Kition's design sizes: a preset or a
 * custom size in points, pixels, millimetres or inches, facing pages, four margins (linked or each
 * its own), columns and gutter, and bleed. Applied in one step each (`layout.documentSetup`, `layout.marginsAndColumns`).
 */
export function DocumentSetupDialog({ info, onClose }: { info: DocumentInfo; onClose: () => void }) {
  const { run, t } = useKitEditor()
  const page = info.spreads[0]?.pages[0]
  const [width, setWidth] = useState(info.settings.pageWidth)
  const [height, setHeight] = useState(info.settings.pageHeight)
  // The ruler unit the person chose; in points, a preset's own unit.
  const ruler = useEditorView().view.unit
  const [unit, setUnit] = useState<Unit>(() => (ruler !== 'pt' ? ruler : (PRESETS.find((preset) => preset.id === presetOf(info.settings.pageWidth, info.settings.pageHeight))?.unit ?? 'pt')))
  const [intent, setIntent] = useState(info.settings.intent || 'print')
  const [facing, setFacing] = useState(info.settings.facingPages)
  const start = page?.margins ?? { top: 36, bottom: 36, inside: 36, outside: 36 }
  const [margins, setMargins] = useState({ top: start.top, bottom: start.bottom, inside: start.inside, outside: start.outside })
  const [linked, setLinked] = useState(start.top === start.bottom && start.top === start.inside && start.top === start.outside)
  const [columns, setColumns] = useState(page?.columns ?? 1)
  const [gutter, setGutter] = useState(12)
  const [bleed, setBleed] = useState(0)
  const preset = presetOf(width, height)
  const k = UNITS[unit]
  const shown = (points: number) => Math.round((points / k) * 100) / 100
  const choose = (id: Preset) => {
    const found = PRESETS.find((item) => item.id === id)
    if (!found) return
    setWidth(found.width)
    setHeight(found.height)
    setUnit(found.unit)
    setIntent(found.intent)
    if (found.intent !== 'print') setFacing(false)
  }
  const apply = async () => {
    await run('layout.documentSetup', { width, height, facingPages: facing, intent, bleed })
    await run('layout.marginsAndColumns', { margins, columns, gutter })
    onClose()
  }
  const size = (label: string, value: number, set: (points: number) => void, testId: string, min = 0.01) => (
    <NumberField scrubSnap={false} label={label} value={shown(value)} min={min} max={100000} step={unit === 'in' ? 0.01 : 1} unit={unit} onChange={(next, final) => final && set(next * k)} testId={testId} />
  )
  return (
    <Dialog
      title={t('documentSetup')}
      onClose={onClose}
      testId="layout-setup-dialog"
      actions={
        <>
          <Button onClick={onClose}>{t('cancel')}</Button>
          <Button variant="primary" onClick={() => void apply()} data-testid="layout-setup-ok">
            {t('ok')}
          </Button>
        </>
      }
    >
      <Gallery
        label={t('presets')}
        className="layout-gallery layout-presets"
        {...PRESET_GRID}
        selected={preset}
        items={presetCells(PRESETS, t, 'layout-preset')}
        onPick={(id) => choose(id as Preset)}
        tooltip="none"
        testId="layout-presets"
      />
      <div className="layout-grid">
        <Choice label={t('units')} value={unit} choices={(Object.keys(UNITS) as Unit[]).map((value) => [value, t(`unit.${value}`)] as const)} onChange={setUnit} testId="layout-setup-unit" />
        <Choice label={t('intent')} value={intent} choices={['print', 'web', 'mobile'].map((value) => [value, t(`intent.${value}`)] as const)} onChange={setIntent} testId="layout-setup-intent" />
        {size(t('width'), width, setWidth, 'layout-setup-width')}
        {size(t('height'), height, setHeight, 'layout-setup-height')}
        {(['top', 'bottom', 'inside', 'outside'] as const).map((side) => (
          <Fragment key={side}>{size(`${t('margins')}: ${t(facing ? `side.${side}` : `side.${side === 'inside' ? 'left' : side === 'outside' ? 'right' : side}`)}`, margins[side], (points) => setMargins((now) => (linked ? { top: points, bottom: points, inside: points, outside: points } : { ...now, [side]: points })), `layout-setup-margin-${side}`, 0)}</Fragment>
        ))}
        {size(t('bleed'), bleed, setBleed, 'layout-setup-bleed', 0)}
        <NumberField scrubSnap={false} label={t('columns')} value={columns} min={1} max={216} step={1} onChange={(value, final) => final && setColumns(Math.round(value))} testId="layout-setup-columns" />
        {size(t('gutter'), gutter, setGutter, 'layout-setup-gutter', 0)}
      </div>
      <Checkbox label={t('dialog.linkSides')} checked={linked} onChange={setLinked} testId="layout-setup-margin-link" />
      <Checkbox label={t('facingPages')} checked={facing} onChange={setFacing} testId="layout-setup-facing" />
      <p className="kui-muted layout-note">{t('presetCustom', { size: `${shown(width)} × ${shown(height)} ${unit}` })}</p>
    </Dialog>
  )
}
