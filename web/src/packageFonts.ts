/**
 * The font files the editor gives the engine, in this order: `scripts/build-engine.sh` copies them
 * from kition-fonts into the package's `fonts/`, as the web build of the engine embeds none of them.
 */

/** Before a layout opens: a CJK fallback and the four OFL families of Kition's designs. */
export const PACKAGE_FONTS = ['DroidSansFallbackFull.ttf', 'Inter-Variable.ttf', 'Lora-Variable.ttf', 'JetBrainsMono-Variable.ttf', 'BricolageGrotesque-Variable.ttf']

/**
 * Once a layout's text has a character none of the engine's faces covers (its `wantsFonts`): Korean.
 * After the CJK fallback, so what that one draws stays as it is.
 */
export const LAZY_FONTS = ['NanumGothic-Regular.ttf']
