// The form values Tessera submits for explicit choices, before the SDK adds displayed defaults.
import assert from 'node:assert/strict'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { ExportDialog, exportFields, exportParams } from '@kition/sdk/editor'
import manifest from '../../kit.json' with { type: 'json' }
import descriptions from '../../bindings/wasm/src/commands.json' with { type: 'json' }
import { layoutExportFields } from '../src/exporting.ts'

export function exportRequest(value) {
  const command = manifest.agent.export.command
  const schema = descriptions[command].params
  const formats = manifest.exports.map(({ extension }) => ({ id: extension, extension, label: extension }))
  const made = exportFields({ schema }, { formats: formats.map(({ id }) => id), ppi: 72 })
  const fields = layoutExportFields(value.format, made, (key) => key)
  // pages and path come from scope/destination, not the format controls. Even a scope that
  // supplies a raw path cannot forward it to the web engine.
  const scope = { id: 'range', label: 'Range', range: true, params: () => ({ path: value.path }) }
  let params
  renderToStaticMarkup(createElement(ExportDialog, {
    formats, scopes: [scope], scope: scope.id, value, fields,
    extraActions: ({ fields: submitted }) => {
      const options = { command: { schema }, scope, fields, ppi: 72 }
      const defaults = exportParams({ format: value.format }, options)
      params = exportParams(submitted, { ...options, fields: fields.filter(field => field.name in submitted) })
      assert.deepEqual(exportParams(submitted, options), { ...defaults, ...params })
      return null
    },
  }))
  return { command, params }
}
