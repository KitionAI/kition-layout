//! Every place a document names a swatch, and every object it holds: a rename, a deletion and a
//! count of uses reach the same places.

use std::collections::HashMap;
use std::sync::Arc;

use kition_layout_color::SwatchValue;

use crate::{
    AltFills, AltFillsAttrs, AltStrokes, AltStrokesAttrs, CellStroke, CellStrokeAttrs, CharAttrs, Content, Document, Item, ParaAttrs, Story,
    SwatchStroke, Table, TextFrameOptions,
};

fn read<T>(shared: &Arc<T>) -> &T {
    shared
}

fn change<T: Clone>(shared: &mut Arc<T>) -> &mut T {
    Arc::make_mut(shared)
}

/// The walk over the swatch names a document holds (not the swatches' own names, nor the lists of
/// them: colour groups and inks), written once for reading and once for changing them. The visitor
/// gets each name, and whether it paints as the document stands: an effect or a rule that is off
/// keeps its colour.
macro_rules! swatch_names {
    ($walk:ident, [$($m:tt)?], $each:ident, $values:ident, $open:ident) => {
        mod $walk {
            use super::*;

            type Visit<'f, 'a> = &'f mut dyn FnMut(&'a $($m)? String, bool);

            pub(super) fn document<'a>(d: &'a $($m)? Document, f: Visit<'_, 'a>) {
                for spread in d.spreads.$each().chain(d.parents.$each()) {
                    for it in $open(spread).items.$each() {
                        item($open(it), f);
                    }
                }
                for story in d.stories.$values() {
                    text($open(story), f);
                }
                let styles = $open(&$($m)? d.styles);
                for style in styles.paragraph.$each() {
                    chars(&$($m)? style.chars, f);
                    para(&$($m)? style.para, f);
                }
                for style in styles.character.$each() {
                    chars(&$($m)? style.chars, f);
                }
                for style in styles.object.$each() {
                    if let Some(fill) = &$($m)? style.fill {
                        f(&$($m)? fill.swatch, true);
                    }
                    if let Some(paint) = &$($m)? style.stroke {
                        stroke(paint, f);
                    }
                    if let Some(options) = &$($m)? style.text_frame {
                        frame_options(options, f);
                    }
                }
                for style in styles.cell.$each() {
                    set(&$($m)? style.fill, f);
                    if let Some(edge) = &$($m)? style.stroke {
                        cell_stroke(edge, f);
                    }
                    for edge in style.strokes.$each() {
                        set(&$($m)? edge.color, f);
                    }
                }
                for style in styles.table.$each() {
                    if let Some(edge) = &$($m)? style.border {
                        cell_stroke(edge, f);
                    }
                    for edge in style.borders.$each() {
                        set(&$($m)? edge.color, f);
                    }
                    if let Some(fills) = &$($m)? style.alternate_rows {
                        alternate_fills(fills, f);
                    }
                    for AltFillsAttrs { first_color, next_color, .. } in [&$($m)? style.row_fills, &$($m)? style.column_fills] {
                        set(first_color, f);
                        set(next_color, f);
                    }
                    for AltStrokesAttrs { first_stroke, next_stroke, .. } in [&$($m)? style.row_strokes, &$($m)? style.column_strokes] {
                        for CellStrokeAttrs { color, .. } in [first_stroke, next_stroke] {
                            set(color, f);
                        }
                    }
                }
                for swatch in d.swatches.$each() {
                    if let SwatchValue::Tint { base, .. } = &$($m)? swatch.value {
                        f(base, true);
                    }
                }
                let rule = &$($m)? d.footnote_options.rule;
                f(&$($m)? rule.color, rule.on);
            }

            fn item<'a>(it: &'a $($m)? Item, f: Visit<'_, 'a>) {
                f(&$($m)? it.fill.swatch, true);
                stroke(&$($m)? it.stroke, f);
                let effects = &$($m)? it.effects;
                f(&$($m)? effects.drop_shadow.color, effects.drop_shadow.on);
                f(&$($m)? effects.inner_shadow.color, effects.inner_shadow.on);
                f(&$($m)? effects.outer_glow.color, effects.outer_glow.on);
                f(&$($m)? effects.inner_glow.color, effects.inner_glow.on);
                f(&$($m)? effects.bevel.highlight, effects.bevel.on);
                f(&$($m)? effects.bevel.shadow, effects.bevel.on);
                f(&$($m)? effects.satin.color, effects.satin.on);
                match &$($m)? it.content {
                    Content::Group { items } => {
                        for child in items.$each() {
                            item($open(child), f);
                        }
                    }
                    Content::Text(frame) => frame_options(&$($m)? frame.options, f),
                    _ => {}
                }
            }

            /// A story, its tables, its notes and the objects anchored in it.
            fn text<'a>(story: &'a $($m)? Story, f: Visit<'_, 'a>) {
                for run in story.chars.$each() {
                    chars(&$($m)? run.format.over, f);
                }
                for format in story.paras.$each() {
                    chars(&$($m)? format.chars, f);
                    para(&$($m)? format.para, f);
                }
                for shared in story.tables.$values() {
                    let Table { cells, options, .. } = $open(shared);
                    for cell in cells.$each() {
                        f(&$($m)? cell.fill, true);
                        for edge in cell.strokes.$each() {
                            cell_stroke(edge, f);
                        }
                        text(&$($m)? cell.text, f);
                    }
                    cell_stroke(&$($m)? options.border, f);
                    for edge in options.borders.$each().flatten() {
                        cell_stroke(edge, f);
                    }
                    for fills in [&$($m)? options.alternate_rows, &$($m)? options.alternate_columns].into_iter().flatten() {
                        alternate_fills(fills, f);
                    }
                    for AltStrokes { first_stroke, next_stroke, .. } in [&$($m)? options.row_strokes, &$($m)? options.column_strokes].into_iter().flatten() {
                        cell_stroke(first_stroke, f);
                        cell_stroke(next_stroke, f);
                    }
                }
                for note in story.notes.$each().chain(story.endnotes.$each()) {
                    text(&$($m)? $open(note).text, f);
                }
                for object in story.objects.$each() {
                    item(&$($m)? $open(object).item, f);
                }
            }

            fn set<'a>(name: &'a $($m)? Option<String>, f: Visit<'_, 'a>) {
                if let Some(name) = name {
                    f(name, true);
                }
            }

            fn chars<'a>(a: &'a $($m)? CharAttrs, f: Visit<'_, 'a>) {
                for name in [&$($m)? a.fill, &$($m)? a.stroke, &$($m)? a.underline_color, &$($m)? a.strikethrough_color] {
                    set(name, f);
                }
            }

            fn para<'a>(a: &'a $($m)? ParaAttrs, f: Visit<'_, 'a>) {
                set(&$($m)? a.shading_color, f);
                set(&$($m)? a.border_color, f);
                for rule in [&$($m)? a.rule_above, &$($m)? a.rule_below].into_iter().flatten() {
                    f(&$($m)? rule.color, rule.on);
                }
            }

            fn stroke<'a>(s: &'a $($m)? SwatchStroke, f: Visit<'_, 'a>) {
                f(&$($m)? s.swatch, true);
                f(&$($m)? s.gap_swatch, true);
            }

            fn frame_options<'a>(o: &'a $($m)? TextFrameOptions, f: Visit<'_, 'a>) {
                f(&$($m)? o.column_rule_color, o.column_rule);
            }

            fn cell_stroke<'a>(s: &'a $($m)? CellStroke, f: Visit<'_, 'a>) {
                f(&$($m)? s.color, s.width > 0.0);
            }

            fn alternate_fills<'a>(a: &'a $($m)? AltFills, f: Visit<'_, 'a>) {
                f(&$($m)? a.first_color, true);
                f(&$($m)? a.next_color, true);
            }
        }
    };
}

swatch_names!(reading, [], iter, values, read);
swatch_names!(changing, [mut], iter_mut, values_mut, change);

impl Document {
    /// How often the document names each swatch: objects' paints and effects, text, tables, styles,
    /// tints. A special swatch (`[Black]`, `[Paper]`), which everything names from the start,
    /// counts only where it paints.
    pub fn swatch_uses(&self) -> HashMap<&str, usize> {
        let mut uses: HashMap<&str, usize> = HashMap::new();
        reading::document(self, &mut |name, paints| {
            if paints || !name.starts_with('[') {
                *uses.entry(name.as_str()).or_default() += 1;
            }
        });
        uses
    }

    /// Points everything that names the swatch `from` at the swatch `to`.
    pub fn repoint_swatch(&mut self, from: &str, to: &str) {
        changing::document(self, &mut |name, _| {
            if name == from {
                to.clone_into(name);
            }
        });
        for story in self.stories.values_mut() {
            Arc::make_mut(story).for_each_text_mut(&mut |text| text.rev += 1);
        }
    }

    /// Visits every object: the spreads' and the parents', those in groups, and those anchored in
    /// text.
    pub fn for_each_item_mut(&mut self, f: &mut dyn FnMut(&mut Item)) {
        fn visit(it: &mut Item, f: &mut dyn FnMut(&mut Item)) {
            f(it);
            for child in it.children_mut().into_iter().flatten() {
                visit(Arc::make_mut(child), f);
            }
        }
        for spread in self.spreads.iter_mut().chain(&mut self.parents) {
            for it in &mut Arc::make_mut(spread).items {
                visit(Arc::make_mut(it), f);
            }
        }
        for story in self.stories.values_mut() {
            Arc::make_mut(story).for_each_text_mut(&mut |text| {
                for object in &mut text.objects {
                    visit(&mut Arc::make_mut(object).item, f);
                }
            });
        }
    }
}
