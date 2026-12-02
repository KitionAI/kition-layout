import { useState } from 'react'
import { PlusIcon as Plus, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { Button, Dialog, IconButton, NumberField, PanelFooter, TextInput, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { Gallery, ListBox } from '@kition/tessera/ui'
import { PanelHeading } from './fields'
import type { DocumentInfo, LayoutInfo, Spread } from '../layout'
import { PRESETS, PRESET_GRID, presetCells, presetOf } from '../dialogs/DocumentSetup'

/** The screen sizes a document is usually made in again (the print sizes stay in Document Setup). */
const SIZE_PRESETS = PRESETS.filter((preset) => preset.unit === 'px')

const round = (value: number) => Math.round(value * 100) / 100

/**
 * Sizes: the document's alternate layouts (Layout › Create Alternate Layout), each a
 * copy of the original at another size whose objects follow the liquid rules. A click shows the
 * size; New makes one from a preset or a custom size; Delete removes an alternate size.
 */
export function SizesSection({ info, onShow }: { info: DocumentInfo; onShow: (spread: Spread) => void }) {
  const { run, t } = useKitEditor()
  const readOnly = useReadOnly()
  const [chosen, setChosen] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const spreadOf = (layout: LayoutInfo) => info.spreads.find((spread) => spread.pages.some((page) => page.index === layout.firstPage - 1))
  const selected = info.layouts.find((layout) => layout.name != null && layout.name === chosen) ?? null
  /** A size chosen (the original's key is ''): its first spread is shown. */
  const show = (key: string) => {
    const layout = info.layouts.find((item) => (item.name ?? '') === key)
    if (!layout) return
    setChosen(layout.name)
    const spread = spreadOf(layout)
    if (spread) onShow(spread)
  }
  return (
    <div className="layout-panel" data-testid="layout-sizes">
      <PanelHeading title={t('sizes')} actions={!readOnly && <IconButton icon={Plus} label={t('newSize')} onClick={() => setAdding(true)} data-testid="layout-new-size" />} />
      <div data-testid="layout-size-list" data-count={info.layouts.length}>
        {/* A click on a size (or Enter or Space) shows its pages; the arrows move between sizes without showing them. */}
        <ListBox
          label={t('sizes')}
          className="layout-panel-list"
          selectionFollowsFocus={false}
          selected={chosen != null ? [chosen] : []}
          onSelect={(_keys, { key }) => key != null && show(key)}
          rows={info.layouts.map((layout) => ({
            key: layout.name ?? '',
            label: layout.name ?? t('originalSize'),
            labelClassName: 'layout-row-text',
            testId: `layout-size-${layout.name ?? 'original'}`,
            trailing: <span className="kui-muted layout-count">{t('sizeOf', { width: round(layout.width), height: round(layout.height) })}</span>,
          }))}
        />
      </div>
      {!readOnly && <PanelFooter
        end={
          <IconButton
            icon={Trash}
            label={t('deleteSize')}
            disabled={readOnly || !selected}
            onClick={() => selected?.name && void run('layout.deleteAlternate', { name: selected.name }).then(() => setChosen(null))}
            data-testid="layout-delete-size"
          />
        }
      />}
      {adding ? <NewSizeDialog info={info} onClose={() => setAdding(false)} onMade={setChosen} /> : null}
    </div>
  )
}

/** New size: a preset or a custom size (in pixels, which are points here) and the size's name. */
function NewSizeDialog({ info, onClose, onMade }: { info: DocumentInfo; onClose: () => void; onMade: (name: string) => void }) {
  const { run, t } = useKitEditor()
  const taken = new Set(info.layouts.map((layout) => layout.name).filter((name): name is string => name != null))
  const original = info.layouts[0]
  const first = SIZE_PRESETS.find((preset) => !original || presetOf(original.width, original.height) !== preset.id) ?? SIZE_PRESETS[0]
  const [width, setWidth] = useState<number>(first.width)
  const [height, setHeight] = useState<number>(first.height)
  const preset = presetOf(width, height)
  const suggested = (id: string) => {
    const base = id === 'custom' ? t('sizeOf', { width: round(width), height: round(height) }) : t(`preset.${id}`)
    let name = base
    for (let n = 2; taken.has(name); n += 1) name = `${base} ${n}`
    return name
  }
  const [name, setName] = useState<string | null>(null)
  const shown = name ?? suggested(preset)
  const valid = shown.trim() !== '' && !taken.has(shown.trim())
  const make = async () => {
    if (!valid) return
    await run('layout.addAlternate', { name: shown.trim(), width, height })
    onMade(shown.trim())
    onClose()
  }
  return (
    <Dialog
      title={t('newSize')}
      onClose={onClose}
      testId="layout-size-dialog"
      actions={
        <>
          <Button onClick={onClose}>{t('cancel')}</Button>
          <Button variant="primary" disabled={!valid} onClick={() => void make()} data-testid="layout-size-ok">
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
        items={presetCells(SIZE_PRESETS, t, 'layout-size-preset')}
        onPick={(id) => {
          const item = SIZE_PRESETS.find((entry) => entry.id === id)
          if (!item) return
          setWidth(item.width)
          setHeight(item.height)
        }}
        tooltip="none"
        testId="layout-size-presets"
      />
      <div className="layout-grid">
        <NumberField scrubSnap={false} label={t('width')} value={width} min={1} max={15552} step={1} unit="px" onChange={(value, final) => final && setWidth(value)} testId="layout-size-width" />
        <NumberField scrubSnap={false} label={t('height')} value={height} min={1} max={15552} step={1} unit="px" onChange={(value, final) => final && setHeight(value)} testId="layout-size-height" />
      </div>
      <label className="layout-field">
        <span>{t('sizeName')}</span>
        <TextInput size="xs" value={shown} onChange={(event) => setName(event.target.value)} data-testid="layout-size-name" />
      </label>
      {taken.has(shown.trim()) ? <p className="kui-muted layout-note">{t('sizeNameTaken')}</p> : <p className="kui-muted layout-note">{t('sizeNote')}</p>}
    </Dialog>
  )
}
