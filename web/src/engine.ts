import type { KitModuleManifest } from '@kition/sdk/editor'
import { canvasColor } from './backdrop'
import kitManifest from '../../kit.json'

/** The engine, from this package's own folder, on the host's canvas color. Called after the theme is applied. */
export function engineManifest(): KitModuleManifest {
  const canvas = canvasColor()
  return {
    kitId: 'kit.layout',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_layout_kit',
    documentClass: 'LayoutDocument',
    locked: true,
    setup: canvas ? [{ method: 'setBackdrop', args: [canvas] }] : [],
    // A person who may only comment on a read-only layout writes threads all the same, and
    // selects the text they comment on (H9).
    commentCommands: [...kitManifest.collaboration.comments.commands, 'text.select'],
  }
}
