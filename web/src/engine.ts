import type { KitModuleManifest } from '@kition/sdk/editor'
import { canvasColor } from './backdrop'
import kitManifest from '../../kit.json'
import { LAZY_FONTS, PACKAGE_FONTS } from './packageFonts'

/** Where the package serves its font files from. */
const served = (files: string[]) => files.map((file) => new URL(`./fonts/${file}`, document.baseURI).href)

/** The engine, from this package's own folder, on the host's canvas color. Called after the theme is applied. */
export function engineManifest(): KitModuleManifest {
  const canvas = canvasColor()
  return {
    kitId: 'kit.layout',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_layout_kit',
    documentClass: 'LayoutDocument',
    setup: canvas ? [{ method: 'setBackdrop', args: [canvas] }] : [],
    // A person who may only comment on a read-only layout writes threads all the same, and
    // selects the text they comment on (H9).
    commentCommands: [...kitManifest.collaboration.comments.commands, 'text.select'],
    // Faces the web build does not embed (build-engine.sh copies them from kition-fonts).
    fonts: served(PACKAGE_FONTS),
    lazyFonts: served(LAZY_FONTS),
  }
}
