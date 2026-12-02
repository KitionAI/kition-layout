//! Durable lease subjects and geometry in document pixels. Text offsets on the wire count scalars.
use kition_layout_doc::{CellAddr, Item, Orientation, SpreadRef};
use kition_layout_geom::{Affine, Point, Rect};
use kition_layout_kdm::Ids;
use serde_json::{Value, json};

use crate::LayoutDocument;

fn bounds(rect: Rect) -> [f64; 4] {
    [rect.x0, rect.y0, rect.x1, rect.y1]
}

fn item_rows(rows: &mut Vec<Value>, ids: &Ids, item: &Item, parent: &str, page: Option<&str>, xf: Option<Affine>) {
    let Some(id) = ids.item(item.id) else { return };
    rows.push(json!({"id":id.as_str(), "local":item.id.0, "kind":"item", "group":matches!(item.content,kition_layout_doc::Content::Group{..}),
        "parent":parent,"page":page,"layer":ids.layers.object(item.layer.0).map(|id|id.as_str()),"bounds":xf.map(|m| bounds(m.transform_rect_bbox(item.bounds())))}));
    for child in item.children() {
        item_rows(rows, ids, child, id.as_str(), page, xf.map(|m| m * item.xf));
    }
}

impl LayoutDocument {
    pub(crate) fn collaboration_scene(&self) -> Result<Value, String> {
        let state = self.active()?;
        let doc = &state.doc;
        let ids = state.kdm().ok_or("no replica")?.model().ids();
        let layout = self.session.layout();
        let origin = self.origin();
        let mut rows = Vec::new();
        let mut page_index = 0;
        for (is_parent, spreads) in [(false, &doc.spreads), (true, &doc.parents)] {
            for (index, spread) in spreads.iter().enumerate() {
                let Some(id) = ids.spreads.object(spread.id.0) else { continue };
                let reference = if is_parent { SpreadRef::Parent(index) } else { SpreadRef::Doc(index) };
                let xf = layout.slots.iter().find(|s| s.spread == reference).map(|s| Affine::translate(-origin.to_vec2()) * s.xf);
                rows.push(json!({"id":id.as_str(),"kind":if is_parent {"parent"}else{"spread"},"local":spread.id.0,"index":index,"name":spread.parent.as_ref().map(|p|p.label()),"parent":"layout","bounds":xf.map(|m|bounds(m.transform_rect_bbox(spread.bounds())))}));
                let mut guide_index = 0;
                for (pi, p) in spread.pages.iter().enumerate() {
                    rows.push(json!({"id":ids.pages.object(p.id.0).map(|id|id.as_str()),"local":p.id.0,"kind":"page","index":if is_parent{pi}else{page_index},"parent":id.as_str(),"bounds":xf.map(|m| bounds(m.transform_rect_bbox(p.bounds())))}));
                    for (gi, guide) in p.guides.iter().enumerate() {
                        let area = if guide.spread { spread.bounds() } else { p.bounds() };
                        let line = match guide.orientation {
                            Orientation::Horizontal => Rect::new(area.x0, guide.position, area.x1, guide.position + 1.0),
                            Orientation::Vertical => Rect::new(guide.position, area.y0, guide.position + 1.0, area.y1),
                        };
                        if let (Some(subject), Some(page)) = (ids.guide(spread.id.0, guide_index), ids.pages.object(p.id.0)) {
                            rows.push(json!({"id":subject.as_str(),"kind":"guide","parent":page.as_str(),"pageIndex":pi,"spread":id.as_str(),"index":gi,
                                "layer":guide.layer.and_then(|l|ids.layers.object(l.0)).map(|id|id.as_str()),"bounds":xf.map(|m|bounds(m.transform_rect_bbox(line)))}));
                        }
                        guide_index += 1;
                    }
                    if !is_parent {
                        page_index += 1;
                    }
                }
                for item in &spread.items {
                    let page = spread.page_at_x(item.bounds().center().x).and_then(|pi| spread.pages.get(pi)).and_then(|p| ids.pages.object(p.id.0));
                    item_rows(&mut rows, ids, item, id.as_str(), page.map(|p| p.as_str()), xf);
                }
            }
        }
        for layer in &doc.layers {
            rows.push(json!({"id":ids.layers.object(layer.id.0).map(|id|id.as_str()),"local":layer.id.0,"kind":"layer","name":layer.name,"parent":"layout"}));
        }
        for (index, swatch) in doc.swatches.iter().enumerate() {
            rows.push(json!({"id":ids.swatch(index).map(|id|id.as_str()),"kind":"swatch","name":swatch.name,"parent":"layout"}));
        }
        macro_rules! styles {
            ($family:ident,$n:expr) => {
                for (index,style) in doc.styles.$family.iter().enumerate() {
                    rows.push(json!({"id":ids.style($n,index).map(|id|id.as_str()),"kind":stringify!($family),"name":style.name,"parent":"layout"}));
                }
            }
        }
        styles!(paragraph, 0);
        styles!(character, 1);
        styles!(object, 2);
        styles!(table, 3);
        styles!(cell, 4);
        let mut selection: Vec<String> = state.selection.items.iter().filter_map(|id| ids.item(*id).map(|id| id.as_str().to_owned())).collect();
        for story in doc.stories.values() {
            let Some(subject) = ids.story(story.id) else { continue };
            rows.push(json!({"id":subject.as_str(),"local":story.id.0,"kind":"story","frames":story.frames.iter().filter_map(|f|ids.item(*f).map(|id|id.as_str())).collect::<Vec<_>>(),"parent":"layout"}));
            if story.tables.is_empty() && story.notes.is_empty() {
                continue;
            }
            let composed = self.session.cache.get(doc, story.id, None);
            for frame in &composed.frames {
                let Some(xf) = self.frame_transform(frame.frame, &layout) else { continue };
                for table in &frame.tables {
                    let Some(table_id) = ids.table(story.id, table.table) else { continue };
                    rows.push(
                        json!({"id":table_id.as_str(),"kind":"table","parent":subject.as_str(),"bounds":bounds(xf.transform_rect_bbox(table.rect))}),
                    );
                    for cell in &table.cells {
                        let address = CellAddr { table: table.table, row: cell.row, col: cell.col };
                        if let Some(id) = ids.text_subject(story.id, Some(address)) {
                            rows.push(json!({"id":id.as_str(),"kind":"cell","parent":table_id.as_str(),"story":story.id.0,"cell":address,"bounds":bounds(xf.transform_rect_bbox(cell.rect))}));
                            if state
                                .selection
                                .cells
                                .is_some_and(|s| s.story == story.id && s.table == table.table && s.range.contains(cell.row, cell.col))
                            {
                                selection.push(id.as_str().to_owned());
                            }
                        }
                    }
                }
                for note in &frame.notes {
                    let address = CellAddr::footnote(note.id);
                    if let Some(id) = ids.text_subject(story.id, Some(address)) {
                        rows.push(json!({"id":id.as_str(),"kind":"footnote","parent":subject.as_str(),"story":story.id.0,"note":note.id,"bounds":bounds(xf.transform_rect_bbox(note.rect))}));
                    }
                }
            }
        }
        let mut presence = json!({"selection":selection});
        if let Some(t) = state.selection.text
            && let Some(story) = doc.text_story(t.story, t.cell)
            && let Some(subject) = ids.text_subject(t.story, t.cell)
        {
            let at =
                |offset: usize| json!({"object":subject.as_str(),"field":"text","offset":story.text.get(..offset).map_or(0,|s|s.chars().count())});
            presence["caret"] = at(t.focus);
            presence["textRange"] = json!({"anchor":at(t.anchor),"focus":at(t.focus)});
        }
        Ok(
            json!({"rows":rows,"presence":presence,"tool":self.session.tool_id(),"editingParents":state.editing_parents,"activeLayer":state.active_layer.0,"composing":self.session.composing()}),
        )
    }

    pub(crate) fn collaboration_text(&self, target: &Value) -> Value {
        self.text_rects(target).map_or(Value::Null, |rects| json!(rects))
    }

    fn frame_transform(&self, frame: kition_layout_doc::ItemId, layout: &kition_layout_tools::CanvasLayout) -> Option<Affine> {
        let doc = &self.active().ok()?.doc;
        let loc = doc.find(frame)?;
        let slot = layout.slot(loc.spread)?;
        Some(Affine::translate(-self.origin().to_vec2()) * slot.xf * doc.parent_xf(&loc) * doc.text_xf(doc.item(frame)?))
    }

    fn text_rects(&self, target: &Value) -> Option<Vec<[f64; 4]>> {
        let cell = target
            .get("note")
            .and_then(Value::as_u64)
            .map(CellAddr::footnote)
            .or_else(|| target.get("cell").and_then(|v| serde_json::from_value::<CellAddr>(v.clone()).ok()));
        let owner = target.get("story").and_then(Value::as_u64);
        let target = target.get("target").unwrap_or(target);
        let focus = target.get("focus").unwrap_or(target);
        let anchor = target.get("anchor").unwrap_or(focus);
        if focus["field"] != "text" || anchor["object"] != focus["object"] || anchor["field"] != focus["field"] {
            return None;
        }
        let state = self.active().ok()?;
        let ids = state.kdm()?.model().ids();
        let subject = kition_kit::kdm::ObjectId::from_string(focus["object"].as_str()?);
        let id = owner.map(kition_layout_doc::StoryId).or_else(|| ids.stories.local(&subject))?;
        if ids.text_subject(id, cell)? != subject {
            return None;
        }
        let story = state.doc.text_story(id, cell)?;
        let at = |pos: &Value| -> Option<usize> {
            let offset = usize::try_from(pos["offset"].as_u64()?).ok()?;
            Some(story.text.char_indices().nth(offset).map_or(story.text.len(), |(i, _)| i))
        };
        let (a, b) = (at(anchor)?, at(focus)?);
        let composed = self.session.cache.get(&state.doc, id, None);
        let layout = self.session.layout();
        let nested;
        let (composed, nested_xf) = if let Some(cell) = cell {
            let (fi, origin, text) = if let Some(id) = cell.footnote_id() {
                let (fi, note) = kition_layout_compose::find_note(&composed, id)?;
                (fi, note.origin, &note.text)
            } else {
                let (fi, _, placed) = kition_layout_compose::find_cell(&composed, cell.table, cell.row, cell.col)?;
                (fi, placed.origin, &placed.text)
            };
            nested = text.clone();
            (&*nested, Some(self.frame_transform(composed.frames.get(fi)?.frame, &layout)? * Affine::translate(origin.to_vec2())))
        } else {
            (&*composed, None)
        };
        let frame_xf = |frame| nested_xf.or_else(|| self.frame_transform(frame, &layout));
        if a == b {
            let (fi, x, base, asc, desc) = kition_layout_compose::caret(composed, a)?;
            let xf = frame_xf(composed.frames.get(fi)?.frame)?;
            return Some(vec![bounds(xf.transform_rect_bbox(Rect::new(x, base - asc, x, base + desc)))]);
        }
        let mut rects = Vec::new();
        for frame in &composed.frames {
            let Some(xf) = frame_xf(frame.frame) else { continue };
            for line in &frame.lines {
                let start = a.min(b).max(line.range.start);
                let end = a.max(b).min(line.range.end);
                if start >= end {
                    continue;
                }
                for quad in kition_layout_compose::highlight_quads(line, start, end, false) {
                    let [p, q, r, s] = quad.map(|p: Point| xf * p);
                    rects.push(bounds(Rect::from_points(p, q).union(Rect::from_points(r, s))));
                }
            }
        }
        Some(rects)
    }
}
