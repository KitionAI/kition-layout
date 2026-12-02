import { useState } from 'react'
import { Button, Checkbox, Choice, Dialog, useFrameFind, useKitEditor } from '@kition/sdk/editor'
import { refusalReason } from '../menus/context'
import { DialogFrame, useDialogPlace, useRunInDialog } from './DialogFrame'
import { NumberRow, TextRow } from './controls'

/** Table › Insert Table…: body rows, columns, header and footer rows, at the text insertion point; the caret is then in the first cell. */
export function InsertTableDialog({ onClose }: { onClose: () => void }) {
  const { t } = useKitEditor()
  const run = useRunInDialog()
  const [rows, setRows] = useState(4)
  const [cols, setCols] = useState(4)
  const [headerRows, setHeaderRows] = useState(0)
  const [footerRows, setFooterRows] = useState(0)
  const count = (label: string, value: number, set: (value: number) => void, min: number, testId: string) => (
    <NumberRow label={label} value={value} min={min} max={1000} decimals={0} onChange={(next) => next !== null && next >= min && set(Math.round(next))} testId={testId} />
  )
  return (
    <DialogFrame command="table.insert" title={t('dialog.insertTable')} okDisabled={!(rows >= 1 && cols >= 1)} onOk={() => run('table.insert', { rows, cols, headerRows, footerRows })} onClose={onClose}>
      <div className="layout-dialog-fields">
        {count(t('param.rows'), rows, setRows, 1, 'layout-table-rows')}
        {count(t('param.cols'), cols, setCols, 1, 'layout-table-cols')}
        {count(t('param.headerRows'), headerRows, setHeaderRows, 0, 'layout-table-header')}
        {count(t('param.footerRows'), footerRows, setFooterRows, 0, 'layout-table-footer')}
      </div>
    </DialogFrame>
  )
}

export type SearchScope = 'document' | 'story' | 'selection'
export type LayoutSearch = { grep: boolean; scope: SearchScope }

/** Engine-specific controls in the frame's find and replace bar. */
export function SearchOptions({ search, scopes, onChange }: { search: LayoutSearch; scopes: SearchScope[]; onChange: (next: LayoutSearch) => void }) {
  const { t } = useKitEditor()
  const find = useFrameFind()
  const change = (next: LayoutSearch) => {
    onChange(next)
    if (find?.query) find.setQuery(find.query)
  }
  const replaced = find?.match?.replaced
  return <>
    <Checkbox label={t('param.grep')} checked={search.grep} onChange={(grep) => change({ ...search, grep })} testId="layout-find-grep" />
    <Choice label={t('find.scope')} value={search.scope} choices={scopes.map((scope) => [scope, t(`find.scope.${scope}`)] as const)} onChange={(scope) => change({ ...search, scope })} testId="layout-find-scope" />
    {typeof replaced === 'number' && <span role="status" data-testid="layout-find-status">{t('find.changed', { count: replaced })}</span>}
  </>
}

/** Change the selected text literally, leaving the caret there unless Change/Find is pressed. */
export function FindChangeDialog({ onClose, selected }: { onClose: () => void; selected: boolean }) {
  const { t, session, report } = useKitEditor()
  const find = useFrameFind()
  const [replacement, setReplacement] = useState('')
  const [status, setStatus] = useState('')
  const [busy, setBusy] = useState(false)
  const place = useDialogPlace()
  const change = async (advance: boolean) => {
    setBusy(true)
    try {
      await session.run('text.insert', { text: replacement, raw: true })
      setStatus(t('find.changed', { count: 1 }))
      if (advance) find?.next()
    } catch (error) {
      const reason = refusalReason(error)
      if (reason) setStatus(t(`hint.${reason}`))
      else report(t('commandFailed'), error)
    } finally {
      setBusy(false)
    }
  }
  const openReplace = () => {
    onClose()
    find?.show(true)
  }
  return (
    <Dialog title={t('dialog.findChange')} modal={false} position={place.position} onMove={place.onMove} onClose={onClose} testId="layout-find-dialog"
      actions={<>
        <Button onClick={onClose} data-testid="layout-find-done">{t('find.done')}</Button>
        <Button onClick={openReplace} data-testid="layout-find-open-bar">{t('commonReplace')}</Button>
        <Button disabled={busy || !selected || !find?.query} onClick={() => void change(true)} data-testid="layout-find-change-find">{t('find.changeFind')}</Button>
        <Button variant="primary" disabled={busy || !selected} onClick={() => void change(false)} data-testid="layout-find-change">{t('find.changeOne')}</Button>
      </>}>
      <TextRow label={t('find.changeTo')} value={replacement} onChange={setReplacement} testId="layout-find-change-text" autoFocus />
      <p className="layout-note" role="status">{status}</p>
    </Dialog>
  )
}
