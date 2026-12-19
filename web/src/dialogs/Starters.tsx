import { Button, Dialog, useEngineQuery, useKitEditor } from '@kition/sdk/editor'
import { Gallery } from '@kition/tessera/ui'

type Starter = { id: string; name: string; width: number; height: number }

/** A starter layout's preview, drawn from it when the package was made (`starters/<id>.png`). */
const preview = (id: string) => new URL(`./starters/${id}.png`, document.baseURI).href

/**
 * File › New from Starter Layout: Kition's starter layouts (Editorial, Event, Promotion, Quote).
 * The chosen one replaces the document's pages, parents, swatches and styles in one step (Undo
 * brings the document back); its named swatches (Primary, Text, Accent, Surface) recolour it.
 */
export function StartersDialog({ onClose }: { onClose: () => void }) {
  const { run, t } = useKitEditor()
  const starters = useEngineQuery<Starter[]>('file.listStarters', {}, 'starters') ?? []
  const choose = async (id: string) => {
    await run('file.applyStarter', { starter: id })
    onClose()
  }
  return (
    <Dialog title={t('starters')} onClose={onClose} testId="layout-starters-dialog" actions={<Button onClick={onClose}>{t('cancel')}</Button>}>
      {/* A click (or Enter or Space) on a starter layout applies it; the arrows move between them. */}
      <Gallery
        label={t('starters')}
        className="layout-gallery layout-starters"
        cellRole="button"
        columns={4}
        cellSize={{ width: 116, height: 'auto' }}
        gap={12}
        tooltip="none"
        onPick={(id) => void choose(id)}
        items={starters.map((starter) => ({
          key: starter.id,
          label: t(`starter.${starter.id}`),
          className: 'layout-starter',
          testId: `layout-starter-${starter.id}`,
          preview: (
            <>
              <img className="layout-starter-preview" src={preview(starter.id)} alt="" style={{ aspectRatio: `${starter.width} / ${starter.height}` }} />
              <span>{t(`starter.${starter.id}`)}</span>
              <span className="kui-muted">{`${starter.width} × ${starter.height} px`}</span>
            </>
          ),
        }))}
        testId="layout-starters"
      />
      <p className="kui-muted layout-note">{t('startersNote')}</p>
    </Dialog>
  )
}
