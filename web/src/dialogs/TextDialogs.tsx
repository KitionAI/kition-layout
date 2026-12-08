import { useState } from 'react'
import { Checkbox, Choice, useFrameFind, useKitEditor } from '@kition/sdk/editor'
import { DialogFrame, useRunInDialog } from './DialogFrame'
import { NumberRow } from './controls'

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
    <DialogFrame command="table.insert" title={t('dialog.insertTable')} okDisabled={!(rows >= 1 && cols >= 1)} onOk={() => run('table.insert', { rows, columns: cols, headerRows, footerRows })} onClose={onClose}>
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
