import { useMemo, useRef, useState } from 'react'
import { BlendIcon as Blend, PlusIcon as Plus, Settings2Icon as Settings2, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { Button, Choice, Dialog, IconButton, NumberField, PanelFooter, TextInput, useKitEditor, useReadOnly } from '@kition/sdk/editor'
import { GradientStops, ListBox, PaintPair, type PaintPairPaint } from '@kition/tessera/ui'
import { findItem, type DocumentInfo, type Item, type SwatchInfo } from '../layout'
import { DialogFrame, useRunInDialog } from '../dialogs/DialogFrame'
import { useCommandPreview } from '../dialogs/preview'
import { ColorEditor } from './ColorWell'
import { cmykPercent, colorParam, hexToRgb, pickedRgb, rgbToHex, swatchColor, type PickedColor } from './colors'
import { swatchEdit, swatchReplacements, type SwatchDraft } from './swatchRules'
import { nameChoice, shownName } from '../strings'
import { addStop, cssGradient, gradientDraft, gradientEdit, gradientParam, moveStop, newGradientDraft, removeStop, type GradientDraft } from './gradientRules'
import { defaultFillStroke, swapFillStroke } from './panelLogic'
import { usePanelQuery } from './query'
import { useEditorView } from '../viewContext'

type Target = 'fill' | 'stroke'

/** Swatches that cannot be changed or deleted (the ones in brackets), and the ones that have no colour to change. */
const editable = (swatch: SwatchInfo) => swatch.kind === 'color' || swatch.kind === 'tint' || swatch.kind === 'paper' || swatch.kind === 'gradient'

/**
 * The Swatches panel: every swatch with its colour (spot inks marked); a click applies it
 * to the selection's fill or stroke (the toggle above the list), at the tint under it; a
 * double-click (or the options button) opens Swatch Options. New Swatch makes a colour (RGB or
 * CMYK, process or spot); Delete asks which swatch takes the place of one that is in use.
 */
export function SwatchesSection({ info }: { info: DocumentInfo }) {
  const { run, phrase: p, t } = useKitEditor()
  const readOnly = useReadOnly()
  const [target, setTarget] = useState<Target>('fill')
  const [tint, setTint] = useState(100)
  const [chosen, setChosen] = useState<string | null>(null)
  const [creating, setCreating] = useState(false)
  const [options, setOptions] = useState<string | null>(null)
  const [deleting, setDeleting] = useState<string | null>(null)
  // A gradient swatch's dialog: a new one (''), or the one being edited.
  const [gradient, setGradient] = useState<string | null>(null)
  const openOptions = (swatch: SwatchInfo) => (swatch.kind === 'gradient' ? setGradient(swatch.name) : setOptions(swatch.name))
  const apply = (swatch: SwatchInfo) => {
    setChosen(swatch.name)
    if (readOnly || (!info.selection.length && !info.editingText)) return
    if (info.editingText) void run('text.char', { attrs: target === 'fill' ? { fill: swatch.name } : { stroke: swatch.name } })
    else if (target === 'fill') void run('object.fill', { swatch: swatch.name, tint: tint / 100, ids: info.selection })
    else void run('object.stroke', { swatch: swatch.name, tint: tint / 100, ids: info.selection })
  }
  const deletable = info.swatchColors.find((swatch) => swatch.name === chosen && !swatch.locked && swatch.kind !== 'none' && swatch.kind !== 'paper' && swatch.kind !== 'registration')
  const optionable = info.swatchColors.find((swatch) => swatch.name === chosen && editable(swatch) && (!swatch.locked || swatch.kind === 'paper'))
  const remove = (name: string) => {
    // In use: ask which swatch takes its place; else it goes at once.
    if ((info.colors[name]?.uses ?? 0) > 0) setDeleting(name)
    else void run('swatch.delete', { name }).then(() => setChosen(null))
  }
  return (
    <div className="layout-panel" data-testid="layout-swatches">
      <div className="layout-bar">
        {info.editingText ? <TextPaintPair info={info} target={target} onTarget={setTarget} /> : <ObjectPaintPair info={info} target={target} onTarget={setTarget} />}
        <NumberField label={t('tint')} value={tint} min={0} max={100} step={1} unit="%" width={64} scrubSnap={false} onChange={(value) => setTint(value)} testId="layout-swatch-tint" />
      </div>
      {/* A click (or Enter or Space) applies the swatch, a double-click opens its options; the arrows move between swatches without applying. */}
      <ListBox
        label={p('Swatches')}
        className="layout-panel-list"
        selectionFollowsFocus={false}
        selected={chosen ? [chosen] : []}
        onSelect={(_keys, { key }) => {
          const swatch = key == null ? undefined : info.swatchColors.find((entry) => entry.name === key)
          if (swatch) apply(swatch)
        }}
        onActivate={(key) => {
          const swatch = info.swatchColors.find((entry) => entry.name === key)
          if (swatch && !readOnly && editable(swatch) && (!swatch.locked || swatch.kind === 'paper')) openOptions(swatch)
        }}
        rows={info.swatchColors.map((swatch) => ({
          key: swatch.name,
          label: shownName(swatch.name, p),
          labelClassName: 'layout-row-text',
          testId: `layout-swatch-${swatch.name}`,
          lead: (
            <span
              className="layout-chip"
              data-kind={swatch.kind}
              style={swatch.kind === 'gradient' ? { background: cssGradient(info.colors[swatch.name]?.gradient, { asOnPage: true }) ?? swatch.color ?? undefined } : swatch.color ? { background: swatch.color } : undefined}
              aria-hidden="true"
            />
          ),
          trailing: (
            <>
              {info.colors[swatch.name]?.spot ? (
                <span className="layout-swatch-mark kui-muted" title={t('swatch.spot')}>
                  ◉
                </span>
              ) : null}
              {cmykPercent(info.colors[swatch.name]?.color) ? <span className="layout-swatch-mark kui-muted">CMYK</span> : swatch.kind === 'color' ? <span className="layout-swatch-mark kui-muted">RGB</span> : null}
            </>
          ),
        }))}
      />
      <PanelFooter
        end={
          <>
            <IconButton icon={Settings2} label={t('swatch.options')} disabled={readOnly || !optionable} onClick={() => optionable && openOptions(optionable)} data-testid="layout-swatch-options-button" />
            <IconButton icon={Plus} label={t('newSwatch')} disabled={readOnly} onClick={() => setCreating(true)} data-testid="layout-new-swatch" />
            <IconButton icon={Blend} label={t('gradient.new')} disabled={readOnly} onClick={() => setGradient('')} data-testid="layout-new-gradient" />
            <IconButton icon={Trash} label={t('deleteSwatch')} disabled={readOnly || !deletable} onClick={() => deletable && remove(deletable.name)} data-testid="layout-delete-swatch" />
          </>
        }
      />
      {creating ? <NewSwatchDialog onClose={() => setCreating(false)} /> : null}
      {gradient != null ? (
        <GradientSwatchDialog
          info={info}
          name={gradient || null}
          onClose={(made) => {
            setGradient(null)
            if (made) setChosen(made)
          }}
        />
      ) : null}
      {options ? (
        <SwatchOptionsDialog
          info={info}
          name={options}
          onClose={(renamed) => {
            setOptions(null)
            if (renamed) setChosen(renamed)
          }}
        />
      ) : null}
      {deleting ? (
        <DeleteSwatchDialog
          info={info}
          name={deleting}
          onClose={(deleted) => {
            setDeleting(null)
            if (deleted) setChosen(null)
          }}
        />
      ) : null}
    </div>
  )
}

/** A swatch by name as a paint sample: its colour, a gradient's ramp, or none ([None], or a name the document lacks). */
function paintOf(info: DocumentInfo, name: string | undefined): PaintPairPaint {
  if (!name) return { color: null }
  const swatch = info.swatchColors.find((entry) => entry.name === name)
  if (swatch?.kind === 'none') return { color: null }
  if (swatch?.kind === 'gradient') return { color: null, paint: cssGradient(info.colors[name]?.gradient, { asOnPage: true }) }
  return { color: info.colors[name]?.hex ?? swatch?.color ?? null }
}

/** One paint for several objects or runs: theirs when they agree, else mixed. */
function paintOfAll(info: DocumentInfo, names: readonly string[]): PaintPairPaint {
  return names.every((name) => name === names[0]) ? paintOf(info, names[0]) : { color: null, mixed: true }
}

type PairProps = { info: DocumentInfo; target: Target; onTarget: (target: Target) => void }

/**
 * The fill and stroke proxy at the top of Swatches: the selection's fill and stroke, the
 * one a swatch click applies to in front (a click on the one behind brings it forward). The corner
 * buttons swap them and put the defaults back (no fill, a black 1 pt stroke), as X and D do on the
 * canvas, in one undo step. With nothing selected it shows the defaults new shapes get.
 */
function ObjectPaintPair({ info, target, onTarget }: PairProps) {
  const { phrase: p, session, report, t } = useKitEditor()
  const readOnly = useReadOnly()
  const { settle } = useEditorView()
  const items = info.selection.flatMap((id) => {
    const found = findItem(info, id)?.item
    return found ? [found as Item & { fillTint?: number; strokeDetail?: { tint?: number } }] : []
  })
  const steps = async (label: string, list: Array<[string, Record<string, unknown>]>) => {
    const open = session.doc
    if (!open) return
    try {
      await open.invoke('runSteps', label, JSON.stringify(list))
    } catch (error) {
      report(t('commandFailed'), error)
    }
    await settle()
  }
  const acts = items.length > 0 && !readOnly
  return (
    <PaintPair
      fill={items.length ? paintOfAll(info, items.map((item) => item.fill)) : paintOf(info, '[None]')}
      stroke={items.length ? paintOfAll(info, items.map((item) => item.stroke.swatch)) : paintOf(info, '[Black]')}
      active={target}
      onActiveChange={onTarget}
      onSwap={acts ? () => void steps(p('Swap Fill and Stroke'), swapFillStroke(items)) : undefined}
      onDefault={acts ? () => void steps(p('Default Fill and Stroke'), defaultFillStroke(info.selection)) : undefined}
      labels={{ fill: p('Fill'), stroke: p('Stroke'), swap: p('Swap Fill and Stroke'), default: p('Default Fill and Stroke') }}
      size={36}
      testId="layout-swatch-target"
    />
  )
}

/** The proxy while text is edited: the selected text's fill and stroke (Character's), swapped or put back (black, no stroke) by `text.char`. */
function TextPaintPair({ info, target, onTarget }: PairProps) {
  const { phrase: p, run } = useKitEditor()
  const readOnly = useReadOnly()
  const chars = usePanelQuery<{ chars?: { fill?: string; stroke?: string } }>('text.selectionAttrs', {}, `${info.selection.join(',')}:${info.editingText}`)?.chars
  const fill = chars?.fill ?? '[Black]'
  const stroke = chars?.stroke ?? '[None]'
  return (
    <PaintPair
      fill={paintOf(info, fill)}
      stroke={paintOf(info, stroke)}
      active={target}
      onActiveChange={onTarget}
      onSwap={readOnly ? undefined : () => void run('text.char', { attrs: { fill: stroke, stroke: fill } })}
      onDefault={readOnly ? undefined : () => void run('text.char', { attrs: { fill: '[Black]', stroke: '[None]' } })}
      labels={{ fill: p('Fill'), stroke: p('Stroke'), swap: p('Swap Fill and Stroke'), default: p('Default Fill and Stroke') }}
      size={36}
      testId="layout-swatch-target"
    />
  )
}

/**
 * New Swatch: a name and a colour from the colour picker (RGB, HSB and hex, or CMYK parts, kept
 * as CMYK), or typed as hex; process or spot.
 */
function NewSwatchDialog({ onClose }: { onClose: () => void }) {
  const { run, t } = useKitEditor()
  const [name, setName] = useState('')
  const [color, setColor] = useState<PickedColor>({ model: 'rgb', rgb: [0x56, 0x45, 0xd4] })
  const [hex, setHex] = useState('#5645d4')
  const [spot, setSpot] = useState(false)
  const valid = /^#[0-9a-f]{6}$/i.test(hex)
  const create = async () => {
    if (!valid) return
    const params: Record<string, unknown> = name.trim() ? { name: name.trim(), color: colorParam(color) } : { color: colorParam(color) }
    if (spot) params.spot = true
    await run('swatch.add', params)
    onClose()
  }
  return (
    <Dialog
      title={t('newSwatch')}
      onClose={onClose}
      testId="layout-new-swatch-dialog"
      actions={
        <>
          <Button onClick={onClose}>{t('cancel')}</Button>
          <Button variant="primary" disabled={!valid} onClick={() => void create()} data-testid="layout-new-swatch-ok">
            {t('ok')}
          </Button>
        </>
      }
    >
      <label className="layout-field">
        <span>{t('swatchName')}</span>
        <TextInput size="xs" value={name} placeholder={t('swatchNameHint')} onChange={(event) => setName(event.target.value)} data-testid="layout-new-swatch-name" />
      </label>
      <Choice label={t('swatch.type')} value={spot ? 'spot' : 'process'} choices={[['process', t('swatch.process')] as const, ['spot', t('swatch.spot')] as const]} onChange={(next) => setSpot(next === 'spot')} testId="layout-new-swatch-type" />
      <ColorEditor
        value={color}
        onChange={(next) => {
          setColor(next)
          setHex(rgbToHex(pickedRgb(next)))
        }}
        testId="layout-new-swatch-picker"
      />
      <label className="layout-field">
        <span>{t('swatchColor')}</span>
        <TextInput
          size="xs"
          value={hex}
          onChange={(event) => {
            const text = event.target.value.trim()
            setHex(text)
            const rgb = hexToRgb(text)
            if (rgb && /^#[0-9a-f]{6}$/i.test(text)) setColor({ model: 'rgb', rgb })
          }}
          data-testid="layout-new-swatch-color"
        />
      </label>
    </Dialog>
  )
}

/**
 * Swatch Options: the swatch's name, process or spot, and its colour
 * (RGB or CMYK); a tint swatch's tint. Every object and text using it changes as the values do
 * (the engine's preview of `swatch.set`); Cancel takes it back, OK keeps it as one undo step.
 */
function SwatchOptionsDialog({ info, name, onClose }: { info: DocumentInfo; name: string; onClose: (renamed: string | null) => void }) {
  const { t, phrase: p } = useKitEditor()
  const run = useRunInDialog()
  const swatch = info.swatchColors.find((entry) => entry.name === name)
  const opened = useMemo<SwatchDraft>(() => {
    const value = info.colors[name]
    return { name, spot: Boolean(value?.spot), color: swatchColor(value), tint: value?.tint != null ? Math.round(value.tint * 1000) / 10 : null }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const [draft, setDraft] = useState<SwatchDraft>(opened)
  const params = swatchEdit(name, opened, draft)
  const preview = useCommandPreview('swatch.set', params)
  const tint = swatch?.kind === 'tint'
  const locked = Boolean(swatch?.locked)
  return (
    <DialogFrame
      command="swatch.set" leaseParams={{name}}
      title={t('swatch.optionsTitle', { name: shownName(name, p) })}
      testId="layout-swatch-options"
      preview={preview}
      onOk={async () => {
        if (!params) return
        if (preview && (await preview.keep(params))) return
        await run('swatch.set', params)
      }}
      onClose={(committed) => onClose(committed ? (typeof params?.rename === 'string' ? params.rename : name) : null)}
    >
      <label className="layout-field">
        <span>{t('swatchName')}</span>
        <TextInput size="xs" value={locked ? shownName(draft.name, p) : draft.name} disabled={locked} onChange={(event) => setDraft({ ...draft, name: event.target.value })} data-testid="layout-swatch-options-name" />
      </label>
      {tint ? (
        <label className="layout-field">
          <span>
            {t('tint')} <span className="kui-muted">(%)</span>
          </span>
          <TextInput size="xs" inputMode="decimal" value={draft.tint ?? ''} onChange={(event) => setDraft({ ...draft, tint: event.target.value === '' ? null : Number(event.target.value) })} data-testid="layout-swatch-options-tint" />
        </label>
      ) : draft.color ? (
        <>
          {swatch?.kind === 'color' ? (
            <Choice label={t('swatch.type')} value={draft.spot ? 'spot' : 'process'} choices={[['process', t('swatch.process')] as const, ['spot', t('swatch.spot')] as const]} onChange={(next) => setDraft({ ...draft, spot: next === 'spot' })} testId="layout-swatch-options-type" />
          ) : null}
          <ColorEditor value={draft.color} onChange={(color) => setDraft({ ...draft, color })} testId="layout-swatch-options-color" />
        </>
      ) : null}
      <p className="kui-muted">{t('swatch.usesNote', { count: info.colors[name]?.uses ?? 0 })}</p>
    </DialogFrame>
  )
}

/** Delete Swatch when it is in use: which swatch takes its place. */
function DeleteSwatchDialog({ info, name, onClose }: { info: DocumentInfo; name: string; onClose: (deleted: boolean) => void }) {
  const { t, phrase: p } = useKitEditor()
  const run = useRunInDialog()
  const choices = swatchReplacements(info.swatchColors, name)
  const [replaceWith, setReplaceWith] = useState(choices[0] ?? '[Black]')
  return (
    <DialogFrame
      command="swatch.delete" leaseParams={{name}}
      title={t('swatch.deleteTitle', { name })}
      okLabel={t('style.deleteOk')}
      testId="layout-delete-swatch-dialog"
      onOk={async () => {
        await run('swatch.delete', { name, replaceWith })
      }}
      onClose={onClose}
    >
      <p className="kui-muted">{t('swatch.deleteNote', { count: info.colors[name]?.uses ?? 0 })}</p>
      <Choice label={t('style.replaceWith')} value={replaceWith} choices={choices.map((choice) => nameChoice(choice, p))} onChange={setReplaceWith} testId="layout-delete-swatch-replace" />
    </DialogFrame>
  )
}

/**
 * New Gradient Swatch and a gradient swatch's options: its name, linear
 * or radial, and the stops on a bar under the gradient (a click on the bar adds a stop with the
 * colour there; a stop is dragged along it, or off it to remove it). The chosen stop's colour comes
 * from a colour swatch or the colour picker, with its location and the midpoint to the next stop.
 * Editing one, everything using it changes as the values do (the engine's preview of
 * `swatch.set`); Cancel takes it back, OK keeps it as one undo step.
 */
function GradientSwatchDialog({ info, name, onClose }: { info: DocumentInfo; name: string | null; onClose: (made: string | null) => void }) {
  const { t, phrase: p } = useKitEditor()
  const run = useRunInDialog()
  // Each stop carries a key of its own, so a stop dragged past another stays the one dragged.
  const keys = useRef(0)
  const keyed = (stop: GradientDraft['stops'][number]) => ({ ...stop, key: `stop-${(keys.current += 1)}` })
  const opened = useMemo<GradientDraft>(() => {
    const draft = name ? gradientDraft(name, info.colors[name]?.gradient) : newGradientDraft('')
    return { ...draft, stops: draft.stops.map(keyed) }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  const [draft, setDraft] = useState<GradientDraft>(opened)
  const [chosenKey, setChosenKey] = useState(keyOfStop(opened.stops[0]))
  const chosen = Math.max(0, draft.stops.findIndex((one) => keyOfStop(one) === chosenKey))
  const params = name ? gradientEdit(name, opened, draft) : null
  const preview = useCommandPreview('swatch.set', params)
  const stop = draft.stops[chosen] ?? draft.stops[0]
  const colorSwatches = info.swatchColors.filter((swatch) => ['color', 'tint', 'paper'].includes(swatch.kind) && info.colors[swatch.name])
  const setStop = (patch: Partial<GradientDraft['stops'][number]>) => setDraft({ ...draft, stops: draft.stops.map((one, index) => (index === chosen ? { ...one, ...patch } : one)) })
  return (
    <DialogFrame
      command={name ? 'swatch.set' : 'swatch.add'} leaseParams={name ? {name} : undefined}
      title={name ? t('gradient.optionsTitle', { name }) : t('gradient.new')}
      testId="layout-gradient-dialog"
      preview={name ? preview : undefined}
      onOk={async () => {
        if (!name) {
          const given = draft.name.trim()
          const answer = await run('swatch.add', given ? { name: given, gradient: gradientParam(draft) } : { gradient: gradientParam(draft) })
          onClose((JSON.parse(answer) as { name?: string } | null)?.name ?? null)
          return
        }
        const all = gradientEdit(name, opened, draft, true)
        if (!all) return
        if (preview && !all.rename && (await preview.keep(all))) return
        await run('swatch.set', all)
      }}
      onClose={(committed) => {
        if (name) onClose(committed ? draft.name.trim() || name : null)
        else if (!committed) onClose(null)
      }}
    >
      <label className="layout-field">
        <span>{t('swatchName')}</span>
        <TextInput size="xs" value={draft.name} placeholder={t('gradient.namePlaceholder')} onChange={(event) => setDraft({ ...draft, name: event.target.value })} data-testid="layout-gradient-name" />
      </label>
      <Choice label={t('gradient.kind')} value={draft.kind} choices={[['linear', t('gradient.linear')] as const, ['radial', t('gradient.radial')] as const]} onChange={(kind) => setDraft({ ...draft, kind })} testId="layout-gradient-kind" />
      <GradientStopBar draft={draft} chosen={chosenKey} onDraft={setDraft} onChoose={setChosenKey} keyed={keyed} />
      <p className="kui-muted">{t('gradient.barNote')}</p>
      {stop ? (
        <div className="layout-stack" data-testid="layout-gradient-stop">
          <Choice
            label={t('gradient.stopColor')}
            value=""
            choices={[['', t('gradient.fromSwatch')] as const, ...colorSwatches.map((swatch) => nameChoice(swatch.name, p))]}
            onChange={(swatchName) => {
              const color = swatchColor(info.colors[swatchName])
              if (color) setStop({ color })
            }}
            testId="layout-gradient-stop-swatch"
          />
          <ColorEditor value={stop.color} onChange={(color) => setStop({ color })} testId="layout-gradient-stop-color" />
          <div className="layout-grid">
            <label className="layout-field">
              <span>
                {t('gradient.location')} <span className="kui-muted">(%)</span>
              </span>
              <TextInput
                size="xs"
                inputMode="decimal"
                value={stop.location}
                onChange={(event) => {
                  const value = Number(event.target.value)
                  if (Number.isFinite(value)) setDraft({ ...draft, stops: moveStop(draft.stops, chosen, value).stops })
                }}
                data-testid="layout-gradient-location"
              />
            </label>
            <label className="layout-field">
              <span>
                {t('gradient.midpoint')} <span className="kui-muted">(%)</span>
              </span>
              <TextInput
                size="xs"
                inputMode="decimal"
                value={stop.midpoint}
                disabled={chosen >= draft.stops.length - 1}
                onChange={(event) => {
                  const value = Number(event.target.value)
                  if (Number.isFinite(value)) setStop({ midpoint: Math.max(13, Math.min(87, value)) })
                }}
                data-testid="layout-gradient-midpoint"
              />
            </label>
          </div>
        </div>
      ) : null}
      {name ? <p className="kui-muted">{t('swatch.usesNote', { count: info.colors[name]?.uses ?? 0 })}</p> : null}
    </DialogFrame>
  )
}

/** Where a midpoint may sit between its two stops, as the Midpoint field (13–87 %). */
const MIDPOINT_RANGE = [0.13, 0.87] as const

/** A gradient stop's own key (`GradientSwatchDialog` gives every stop one). */
function keyOfStop(stop: GradientDraft['stops'][number] | undefined) {
  return (stop as { key?: string } | undefined)?.key ?? ''
}

/**
 * The stop bar: Tessera's GradientStops, the gradient with a marker under it for each stop (the
 * chosen one marked) and a diamond over it for each midpoint. A click on the bar adds a stop there
 * with the gradient's colour; a marker dragged along the bar moves its stop (live, the dialog's
 * preview), dragged down off it removes it (two stops always stay); a diamond dragged moves the
 * midpoint (13–87 %, as the Midpoint field). The arrow keys move the focused stop or midpoint,
 * Delete removes a stop, Escape during a drag puts it back.
 */
function GradientStopBar({ draft, chosen, onDraft, onChoose, keyed }: { draft: GradientDraft; chosen: string; onDraft: (change: (draft: GradientDraft) => GradientDraft) => void; onChoose: (key: string) => void; keyed: (stop: GradientDraft['stops'][number]) => GradientDraft['stops'][number] }) {
  const { t } = useKitEditor()
  const sorted = [...draft.stops].sort((a, b) => a.location - b.location)
  const percent = (at: number) => Math.round(at * 1000) / 10
  return (
    <div className="layout-gradient-editor">
      <GradientStops
        stops={sorted.map((stop, index) => ({ key: keyOfStop(stop), at: stop.location / 100, color: rgbToHex(pickedRgb(stop.color)), testId: `layout-gradient-marker-${index}` }))}
        midpoints={sorted.slice(0, -1).map((stop) => stop.midpoint / 100)}
        midpointRange={MIDPOINT_RANGE}
        selected={chosen}
        onSelect={onChoose}
        onMove={(key, at) =>
          onDraft((now) => {
            const index = now.stops.findIndex((stop) => keyOfStop(stop) === key)
            return index < 0 ? now : { ...now, stops: moveStop(now.stops, index, percent(at)).stops }
          })
        }
        onAdd={(at) => {
          const next = addStop(draft.stops, percent(at))
          const stops = next.stops.map((stop, index) => (index === next.index ? keyed(stop) : stop))
          onDraft((now) => ({ ...now, stops }))
          onChoose(keyOfStop(stops[next.index]))
        }}
        onRemove={(key) => {
          const index = draft.stops.findIndex((stop) => keyOfStop(stop) === key)
          if (index < 0) return
          const stops = removeStop(draft.stops, index)
          onDraft((now) => ({ ...now, stops }))
          onChoose(keyOfStop(stops[Math.max(0, index - 1)]))
        }}
        onMidpoint={(index, fraction) =>
          onDraft((now) => {
            const key = keyOfStop([...now.stops].sort((a, b) => a.location - b.location)[index])
            const midpoint = Math.max(13, Math.min(87, percent(fraction)))
            return { ...now, stops: now.stops.map((stop) => (keyOfStop(stop) === key ? { ...stop, midpoint } : stop)) }
          })
        }
        labels={{ stop: (stop) => t('gradient.stopAt', { location: percent(stop.at) }) }}
        testId="layout-gradient"
      />
    </div>
  )
}
