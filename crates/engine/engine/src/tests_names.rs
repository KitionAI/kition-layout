//! A swatch, a style, a layer or a parent renamed, replaced or deleted leaves no name behind that
//! means nothing any more, wherever the document holds it.

use std::sync::Arc;

use kition_layout_doc::color::{Swatch, SwatchValue};
use kition_layout_doc::vars::{TextVariable, Use, VarKind};
use kition_layout_doc::{
    AltFills, AltStrokes, AnchoredObject, CellStroke, CellStrokeAttrs, CellStyle, CharAttrs, Content, Document, GrepStyle, Guide, Item, ItemId,
    LayerId, NestedStyle, ObjectStyle, Orientation, ParaAttrs, Rule, Shape, StoryId, SwatchFill, SwatchStroke, TableOptions, TableStyle,
    TextFrameOptions, Toc, TocEntry,
};
use kition_layout_geom::{Rect, shapes};
use serde_json::{Value, json};

use super::*;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"pages": 1})).unwrap();
    s
}

fn text_frame(s: &mut Session, text: &str) -> (ItemId, StoryId) {
    let made = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 200}, "content": "text", "text": text})).unwrap();
    (ItemId(made["id"].as_u64().unwrap()), StoryId(made["story"].as_u64().unwrap()))
}

fn small(d: &mut Document, layer: LayerId) -> Item {
    Item::new(ItemId(d.alloc()), layer, Shape::Rectangle, shapes::rectangle(Rect::new(0.0, 0.0, 10.0, 10.0)))
}

/// How often the document holds the name `name` (as a value, or in a key).
fn held(s: &Session, name: &str) -> usize {
    serde_json::to_string(&*s.doc().unwrap().doc).unwrap().matches(name).count()
}

fn paint(it: &mut Item, name: &str) {
    it.fill = SwatchFill::swatch(name);
    it.stroke = SwatchStroke { swatch: name.into(), gap_swatch: name.into(), ..Default::default() };
    let e = &mut it.effects;
    for color in [
        &mut e.drop_shadow.color,
        &mut e.inner_shadow.color,
        &mut e.outer_glow.color,
        &mut e.inner_glow.color,
        &mut e.bevel.highlight,
        &mut e.bevel.shadow,
        &mut e.satin.color,
    ] {
        *color = name.into();
    }
    // Effects are stored when they are not the default ones: these are on.
    (e.inner_shadow.on, e.outer_glow.on, e.inner_glow.on, e.bevel.on, e.satin.on) = (true, true, true, true, true);
}

/// A document that names the spot swatch `Qzx` in every place a swatch is named.
fn names_a_swatch_everywhere() -> Session {
    let mut s = session();
    s.execute("swatch.add", &json!({"name": "Qzx", "color": {"rgb": "#336699"}, "spot": true})).unwrap();
    s.execute("swatch.add", &json!({"name": "Ocean", "color": {"rgb": "#0044AA"}, "spot": true})).unwrap();
    s.execute("swatch.newColorGroup", &json!({"name": "Brand", "swatches": ["Qzx"]})).unwrap();
    let (frame, story) = text_frame(&mut s, "One\nTwo");
    s.execute("text.select", &json!({"story": story.0, "anchor": 7, "focus": 7})).unwrap();
    s.execute("table.insert", &json!({"rows": 1, "columns": 1})).unwrap();
    s.edit(|d, _| {
        let layer = d.default_layer();
        let (mut in_text, mut in_cell) = (small(d, layer), small(d, layer));
        paint(&mut in_text, "Qzx");
        paint(&mut in_cell, "Qzx");
        let it = d.item_mut(frame).unwrap();
        paint(it, "Qzx");
        it.text_frame_mut().unwrap().options.column_rule_color = "Qzx".into();
        let name = || Some("Qzx".to_owned());
        let chars = CharAttrs { fill: name(), stroke: name(), underline_color: name(), strikethrough_color: name(), ..Default::default() };
        let rule = || Some(Rule { color: "Qzx".into(), ..Default::default() });
        let para = ParaAttrs { shading_color: name(), border_color: name(), rule_above: rule(), rule_below: rule(), ..Default::default() };
        let edge = || CellStroke { color: "Qzx".into(), ..Default::default() };
        let fills = || AltFills { first_color: "Qzx".into(), next_color: "Qzx".into(), ..Default::default() };
        let strokes = || AltStrokes { first_stroke: edge(), next_stroke: edge(), ..Default::default() };
        let st = d.story_mut(story).unwrap();
        st.chars[0].format.over = chars.clone();
        st.paras[0].para = para.clone();
        st.insert_object(1, AnchoredObject::new(in_text, Default::default()));
        let table = Arc::make_mut(st.tables.values_mut().next().unwrap());
        table.options = TableOptions {
            border: edge(),
            borders: [Some(edge()), None, None, None],
            alternate_rows: Some(fills()),
            alternate_columns: Some(fills()),
            row_strokes: Some(strokes()),
            column_strokes: Some(strokes()),
            ..Default::default()
        };
        let cell = &mut table.cells[0];
        cell.fill = "Qzx".into();
        cell.strokes = [edge(), edge(), edge(), edge()];
        cell.text.insert(0, "In");
        cell.text.chars[0].format.over = chars.clone();
        cell.text.insert_object(1, AnchoredObject::new(in_cell, Default::default()));
        d.footnote_options.rule.color = "Qzx".into();
        d.inks.to_process = vec!["Qzx".into()];
        d.inks.aliases = vec![("Qzx".into(), "Ocean".into())];
        d.swatches.push(Swatch {
            name: "Half".into(),
            value: SwatchValue::Tint { base: "Qzx".into(), tint: 0.5 },
            locked: false,
            named: true,
            hidden: false,
        });
        let styles = d.styles_mut();
        let basic = styles.paragraph[0].clone();
        styles.paragraph.push(kition_layout_doc::ParagraphStyle { name: "Lead".into(), para, chars: chars.clone(), ..basic });
        styles.character.push(kition_layout_doc::CharacterStyle { name: "Loud".into(), based_on: None, chars, shortcut: String::new() });
        styles.object.push(ObjectStyle {
            name: "Box".into(),
            fill: Some(SwatchFill::swatch("Qzx")),
            stroke: Some(SwatchStroke { swatch: "Qzx".into(), gap_swatch: "Qzx".into(), ..Default::default() }),
            text_frame: Some(TextFrameOptions { column_rule_color: "Qzx".into(), ..Default::default() }),
            ..Default::default()
        });
        let partial = || CellStrokeAttrs { color: name(), ..Default::default() };
        styles.cell.push(CellStyle {
            name: "Head".into(),
            fill: name(),
            stroke: Some(edge()),
            strokes: [partial(), partial(), partial(), partial()],
            ..Default::default()
        });
        let mut table = TableStyle { name: "Data".into(), border: Some(edge()), alternate_rows: Some(fills()), ..Default::default() };
        table.borders = [partial(), partial(), partial(), partial()];
        for fills in [&mut table.row_fills, &mut table.column_fills] {
            (fills.first_color, fills.next_color) = (name(), name());
        }
        for strokes in [&mut table.row_strokes, &mut table.column_strokes] {
            (strokes.first_stroke, strokes.next_stroke) = (partial(), partial());
        }
        styles.table.push(table);
        Ok(json!(null))
    })
    .unwrap();
    assert!(held(&s, "Qzx") > 90, "{}", held(&s, "Qzx"));
    s
}

#[test]
fn a_renamed_swatch_is_followed_wherever_it_is_named() {
    let commands =
        [("swatch.set", json!({"name": "Qzx", "rename": "Harbour"})), ("swatch.addToSwatches", json!({"swatch": "Qzx", "name": "Harbour"}))];
    for (command, params) in commands {
        let mut s = names_a_swatch_everywhere();
        let uses = held(&s, "Qzx");
        s.execute(command, &params).unwrap();
        assert_eq!((held(&s, "Qzx"), held(&s, "Harbour")), (0, uses), "{command}");
        s.doc().unwrap().doc.check().unwrap();
    }
}

/// The uses go to the replacement; the colour group and the ink settings of the swatch go with it.
#[test]
fn a_deleted_swatch_hands_every_use_to_its_replacement() {
    let mut s = names_a_swatch_everywhere();
    s.execute("swatch.delete", &json!({"name": "Qzx", "replaceWith": "Ocean"})).unwrap();
    assert_eq!(held(&s, "Qzx"), 0);
    let d = s.doc().unwrap().doc.clone();
    assert!(d.color_groups[0].swatches.is_empty(), "{:?}", d.color_groups);
    assert_eq!((d.inks.to_process.len(), d.inks.aliases.len()), (0, 0), "{:?}", d.inks);
}

/// A document that names the paragraph style `Qzx`, or the character style, wherever one is named.
fn names_a_style_everywhere(character: bool) -> Session {
    let mut s = session();
    let (_, story) = text_frame(&mut s, "One\nTwo");
    let kind = if character { "style.character.add" } else { "style.paragraph.add" };
    s.execute(kind, &json!({"name": "Qzx"})).unwrap();
    s.execute(kind, &json!({"name": "Other"})).unwrap();
    s.edit(|d, _| {
        let name = || "Qzx".to_owned();
        let header = VarKind::RunningHeader { style: name(), use_: Use::FirstOnPage, character };
        d.text_variables.push(TextVariable { name: "Now".into(), before: String::new(), after: String::new(), kind: header });
        if character {
            d.footnote_options.ref_char_style = name();
            let nested = Some(vec![NestedStyle { style: name(), ..Default::default() }]);
            let grep = Some(vec![GrepStyle { style: name(), pattern: "\\d".into() }]);
            let st = d.story_mut(story).unwrap();
            st.chars[0].format.style = name();
            st.paras[0].para = ParaAttrs { nested_styles: nested, grep_styles: grep, ..Default::default() };
            d.styles_mut().default_character = name();
        } else {
            d.footnote_options.paragraph_style = name();
            d.endnote_options.heading_style = name();
            d.endnote_options.paragraph_style = name();
            d.xml.style_map = vec![(name(), "p".into())];
            d.toc = Some(Toc { story, title: "Contents".into(), entries: vec![TocEntry { style: name(), level: 1 }], page_numbers: true });
            d.story_mut(story).unwrap().paras[0].style = name();
            let styles = d.styles_mut();
            styles.default_paragraph = name();
            styles.object.push(ObjectStyle { name: "Box".into(), paragraph_style: Some(name()), ..Default::default() });
            styles.cell.push(CellStyle { name: "Head".into(), paragraph_style: Some(name()), ..Default::default() });
        }
        Ok(json!(null))
    })
    .unwrap();
    s.execute("style.exportTag", &json!({"style": "Qzx", "character": character, "tag": "h2"})).unwrap();
    s
}

#[test]
fn a_renamed_style_is_followed_wherever_it_is_named() {
    for character in [false, true] {
        let mut s = names_a_style_everywhere(character);
        let uses = held(&s, "Qzx");
        assert!(uses > 6, "{uses}");
        let command = if character { "style.character.edit" } else { "style.paragraph.edit" };
        s.execute(command, &json!({"name": "Qzx", "rename": "Harbour"})).unwrap();
        assert_eq!((held(&s, "Qzx"), held(&s, "Harbour")), (0, uses), "{command}");
        let d = &s.doc().unwrap().doc;
        assert_eq!(d.styles.export_tag("Harbour", character).unwrap().tag, "h2", "{command}");
    }
}

/// The uses go to the replacement; the deleted style's export tag and XML mapping go with it, not
/// over the replacement's own.
#[test]
fn a_deleted_style_hands_every_use_to_its_replacement() {
    for character in [false, true] {
        let mut s = names_a_style_everywhere(character);
        let command = if character { "style.character.delete" } else { "style.paragraph.delete" };
        s.execute(command, &json!({"name": "Qzx", "replaceWith": "Other"})).unwrap();
        assert_eq!(held(&s, "Qzx"), 0, "{command}");
        let d = &s.doc().unwrap().doc;
        assert!(d.styles.export_tag("Other", character).is_none() && d.xml.style_map.is_empty(), "{command}");
    }
}

/// The replacement may be based on the style deleted, itself or through others: it takes that
/// style's base, and no style ends up based on itself.
#[test]
fn a_style_based_on_the_deleted_one_can_replace_it() {
    for kind in ["paragraph", "character"] {
        let mut s = session();
        let run = |s: &mut Session, verb: &str, params: Value| s.execute(&format!("style.{kind}.{verb}"), &params);
        for (name, base) in [("Root", None), ("Gone", Some("Root")), ("Mid", Some("Gone")), ("Heir", Some("Mid")), ("Side", Some("Gone"))] {
            run(&mut s, "add", json!({"name": name, "basedOn": base})).unwrap();
        }
        run(&mut s, "delete", json!({"name": "Gone", "replaceWith": "Heir"})).unwrap();
        let styles = s.doc().unwrap().doc.styles.clone();
        let base = |name: &str| match kind {
            "paragraph" => styles.para(name).unwrap().based_on.clone(),
            _ => styles.char_style(name).unwrap().based_on.clone(),
        };
        assert_eq!((base("Heir").as_deref(), base("Mid").as_deref(), base("Side").as_deref()), (Some("Mid"), Some("Root"), Some("Heir")), "{kind}");

        let before = s.doc().unwrap().doc.clone();
        for refused in [json!({"name": "Heir", "replaceWith": "Heir"}), json!({"name": "Heir", "replaceWith": "Nope"}), json!({"name": "Nope"})] {
            assert!(run(&mut s, "delete", refused.clone()).is_err(), "{kind} {refused}");
        }
        assert_eq!(*s.doc().unwrap().doc, *before, "{kind}: a refused delete changes nothing");
    }
}

#[test]
fn an_object_style_based_on_the_deleted_one_can_replace_it() {
    let mut s = session();
    for (name, base) in [("Root", None), ("Gone", Some("Root")), ("Mid", Some("Gone")), ("Heir", Some("Mid")), ("Side", Some("Gone"))] {
        s.execute("style.object.add", &json!({"name": name, "fromSelection": false})).unwrap();
        s.execute("style.object.edit", &json!({"name": name, "basedOn": base})).unwrap();
    }
    s.execute("style.object.delete", &json!({"name": "Gone", "replaceWith": "Heir"})).unwrap();
    let styles = s.doc().unwrap().doc.styles.clone();
    let base = |name: &str| styles.object_style(name).unwrap().based_on.clone();
    assert_eq!((base("Heir").as_deref(), base("Mid").as_deref(), base("Side").as_deref()), (Some("Mid"), Some("Root"), Some("Heir")));
}

/// Objects anchored in text have an object style as the others do.
#[test]
fn an_object_style_is_followed_to_objects_anchored_in_text() {
    let mut s = session();
    let (_, story) = text_frame(&mut s, "One");
    for name in ["Qzx", "Other"] {
        s.execute("style.object.add", &json!({"name": name, "fromSelection": false})).unwrap();
    }
    s.edit(|d, _| {
        let layer = d.default_layer();
        let mut it = small(d, layer);
        it.object_style = "Qzx".into();
        d.story_mut(story).unwrap().insert_object(1, AnchoredObject::new(it, Default::default()));
        Ok(json!(null))
    })
    .unwrap();
    s.execute("style.object.edit", &json!({"name": "Qzx", "rename": "Harbour"})).unwrap();
    assert_eq!((held(&s, "Qzx"), held(&s, "Harbour")), (0, 2));
    let answer = s.execute("style.object.delete", &json!({"name": "Harbour", "replaceWith": "Other"})).unwrap();
    assert_eq!((answer["objects"].as_u64(), held(&s, "Harbour"), held(&s, "Other")), (Some(1), 0, 2));
}

/// The layers the document's objects name, in groups and in text too.
fn layers_named(s: &Session) -> std::collections::BTreeSet<LayerId> {
    let d = &s.doc().unwrap().doc;
    let mut named = std::collections::BTreeSet::new();
    for it in d.spreads.iter().chain(&d.parents).flat_map(|spread| &spread.items) {
        it.walk(&mut |it| {
            named.insert(it.layer);
        });
    }
    named.extend(d.stories.values().flat_map(|story| &story.objects).map(|object| object.item.layer));
    named.extend(d.spreads.iter().flat_map(|spread| &spread.pages).flat_map(|page| &page.guides).filter_map(|guide| guide.layer));
    named
}

/// A layer that goes is named by nothing afterwards: not by an object in a group on another layer,
/// nor by one in text, nor by a guide.
#[test]
fn a_layer_that_goes_is_named_by_nothing() {
    let layered = || {
        let mut s = session();
        let (_, story) = text_frame(&mut s, "One");
        let kept = s.doc().unwrap().doc.default_layer();
        let gone = LayerId(s.execute("layer.new", &json!({"name": "Notes"})).unwrap()["id"].as_u64().unwrap());
        s.edit(|d, _| {
            let mut group = small(d, kept);
            group.shape = Shape::Group;
            group.content = Content::Group { items: vec![Arc::new(small(d, gone)), Arc::new(small(d, kept))] };
            let anchored = small(d, gone);
            d.story_mut(story).unwrap().insert_object(1, AnchoredObject::new(anchored, Default::default()));
            let spread = Arc::make_mut(&mut d.spreads[0]);
            spread.items.push(Arc::new(group));
            spread.pages[0].guides.push(Guide {
                orientation: Orientation::Vertical,
                position: 40.0,
                spread: false,
                locked: false,
                layer: Some(gone),
                liquid: false,
            });
            Ok(json!(null))
        })
        .unwrap();
        (s, kept, gone)
    };
    for command in ["layer.delete", "layer.merge", "layer.deleteUnused"] {
        let (mut s, kept, gone) = layered();
        assert!(layers_named(&s).contains(&gone));
        let params = if command == "layer.merge" { json!({"ids": [gone.0], "into": kept.0}) } else { json!({"id": gone.0}) };
        s.execute(command, &params).unwrap();
        let d = s.doc().unwrap().doc.clone();
        assert!(d.layer(gone).is_none(), "{command}");
        assert_eq!(layers_named(&s), [kept].into(), "{command}");
        assert_eq!(d.spreads[0].items.last().unwrap().children().len(), 2, "{command}: the group keeps its objects");
    }
    let (mut s, ..) = layered();
    assert!(s.execute("layer.delete", &json!({"id": 9999})).is_err(), "no such layer");
}

/// Pages and commands name a parent by its prefix: a new one does not take another's.
#[test]
fn a_new_parent_has_a_prefix_of_its_own() {
    let mut s = session();
    let taken = s.doc().unwrap().doc.parents[0].parent.as_ref().unwrap().prefix.clone();
    let before = s.doc().unwrap().doc.clone();
    for prefix in [taken.as_str(), "", "A-B", "Longer"] {
        assert!(s.execute("layout.parents.new", &json!({"prefix": prefix, "name": "Other"})).is_err(), "`{prefix}`");
    }
    assert_eq!(*s.doc().unwrap().doc, *before);
    assert_eq!(s.execute("layout.parents.new", &json!({"prefix": "Z", "name": "Other"})).unwrap()["prefix"], "Z");
}
