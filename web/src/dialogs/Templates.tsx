import { Button, Dialog, useEngineQuery, useKitEditor } from '@kition/sdk/editor'
import { Gallery } from '@kition/tessera/ui'

type Template = { id: string; name: string; width: number; height: number }

/** A template's preview, drawn from it when the package was made (`templates/<id>.png`). */
const preview = (id: string) => new URL(`./templates/${id}.png`, document.baseURI).href

/**
 * File › New from Template: Kition's starter layouts (Editorial, Event, Promotion, Quote). The
 * chosen one replaces the document's pages, parents, swatches and styles in one step (Undo brings
 * the document back); its named swatches (Primary, Text, Accent, Surface) recolour it.
 */
export function TemplatesDialog({ onClose }: { onClose: () => void }) {
  const { run, t } = useKitEditor()
  const templates = useEngineQuery<Template[]>('template.list', {}, 'templates') ?? []
  const choose = async (id: string) => {
    await run('file.applyTemplate', { template: id })
    onClose()
  }
  return (
    <Dialog title={t('templates')} onClose={onClose} testId="layout-templates-dialog" actions={<Button onClick={onClose}>{t('cancel')}</Button>}>
      {/* A click (or Enter or Space) on a template applies it; the arrows move between them. */}
      <Gallery
        label={t('templates')}
        className="layout-gallery layout-templates"
        cellRole="button"
        columns={4}
        cellSize={{ width: 116, height: 'auto' }}
        gap={12}
        tooltip="none"
        onPick={(id) => void choose(id)}
        items={templates.map((template) => ({
          key: template.id,
          label: t(`template.${template.id}`),
          className: 'layout-template',
          testId: `layout-template-${template.id}`,
          preview: (
            <>
              <img className="layout-template-preview" src={preview(template.id)} alt="" style={{ aspectRatio: `${template.width} / ${template.height}` }} />
              <span>{t(`template.${template.id}`)}</span>
              <span className="kui-muted">{`${template.width} × ${template.height} px`}</span>
            </>
          ),
        }))}
        testId="layout-templates"
      />
      <p className="kui-muted layout-note">{t('templatesNote')}</p>
    </Dialog>
  )
}
