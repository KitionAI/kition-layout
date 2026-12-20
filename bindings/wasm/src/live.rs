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
    pub fn collaboration_scene(&self) -> Result<Value, String> {
        let state = self.active()?;
        let doc = &state.doc;
        let ids = state.kdm().ok_or("no KDM state")?.model().ids();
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

    /// The selected text as the parts of a comment anchor on it: `{ ids: [owner], field: "text",
    /// range: { start, end }, quote, page? }`, the range in characters of the `text` of the story,
    /// table cell or footnote (`owner`, the object presence names for that text) and `page` the
    /// page its first character is set on; beside them `pageNumber`, that page's place among the
    /// document's pages (1 first), for the editor's label (not part of an anchor). With a caret,
    /// the word at the caret. Null without
    /// text selected, and for a caret in no word.
    pub fn comment_selection(&self) -> Result<Value, String> {
        let state = self.active()?;
        let Some(t) = state.selection.text else { return Ok(Value::Null) };
        let doc = &state.doc;
        let ids = state.kdm().ok_or("no KDM state")?.model().ids();
        let (Some(story), Some(owner)) = (doc.text_story(t.story, t.cell), ids.text_subject(t.story, t.cell)) else { return Ok(Value::Null) };
        let floor = |at: usize| {
            let mut at = at.min(story.text.len());
            while !story.text.is_char_boundary(at) {
                at -= 1;
            }
            at
        };
        let (mut from, mut to) = (floor(t.anchor.min(t.focus)), floor(t.anchor.max(t.focus)));
        // A caret: the word it is in or next to (H2); none in a space between words.
        if from == to {
            let word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
            from = story
                .text
                .get(..from)
                .map_or(from, |before| before.char_indices().rev().take_while(|(_, c)| word(*c)).last().map_or(from, |(at, _)| at));
            to = story
                .text
                .get(to..)
                .map_or(to, |after| to + after.char_indices().take_while(|(_, c)| word(*c)).last().map_or(0, |(at, c)| at + c.len_utf8()));
        }
        let (Some(before), Some(quote)) = (story.text.get(..from), story.text.get(from..to)) else { return Ok(Value::Null) };
        if quote.is_empty() {
            return Ok(Value::Null);
        }
        let start = before.chars().count();
        let end = start + quote.chars().count();
        let quote: String = quote.chars().take(kition_layout_kdm::comments::MAX_QUOTE).collect();
        let mut anchor = json!({"ids":[owner.as_str()],"field":"text","range":{"start":start,"end":end},"quote":quote});
        if let Some((page, number)) = self.page_of_text(t.story, t.cell, from) {
            anchor["page"] = json!(page);
            if let Some(number) = number {
                anchor["pageNumber"] = json!(number);
            }
        }
        Ok(anchor)
    }

    /// The page (its object id) the character at byte `at` of a story, cell or footnote is set on.
    fn page_of_text(&self, story: kition_layout_doc::StoryId, cell: Option<CellAddr>, at: usize) -> Option<(String, Option<usize>)> {
        let state = self.active().ok()?;
        let doc = &state.doc;
        let composed = self.session.cache.get(doc, story, None);
        let fi = match cell {
            Some(cell) if cell.footnote_id().is_some() => kition_layout_compose::find_note(&composed, cell.footnote_id()?)?.0,
            Some(cell) => kition_layout_compose::find_cell(&composed, cell.table, cell.row, cell.col)?.0,
            None => kition_layout_compose::caret(&composed, at).map_or(0, |(fi, ..)| fi),
        };
        let frame = composed.frames.get(fi)?.frame;
        let loc = doc.find(frame)?;
        let item = doc.item_at(&loc)?;
        let spread = doc.spread(loc.spread)?;
        let x = doc.parent_xf(&loc).transform_rect_bbox(item.bounds()).center().x;
        let page = spread.pages.get(spread.page_at_x(x)?)?;
        // Its place among the document's pages (none on a parent spread).
        let number = doc.spreads.iter().flat_map(|spread| &spread.pages).position(|p| p.id == page.id).map(|index| index + 1);
        state.kdm()?.model().ids().pages.object(page.id.0).map(|id| (id.as_str().to_owned(), number))
    }

    /// Where a comment thread's text is set now, as rectangles in document pixels (every frame of a
    /// thread of frames the text runs through): `anchor` is the thread's anchor on text (`ids`,
    /// `range`). Null for an anchor on no text the layout has.
    pub fn comment_rects(&self, anchor: &Value) -> Value {
        let state = match self.active() {
            Ok(state) => state,
            Err(_) => return Value::Null,
        };
        let Some(ids) = state.kdm().map(|kdm| kdm.model().ids()) else { return Value::Null };
        let Some(owner) = anchor["ids"].get(0).and_then(Value::as_str).map(kition_kit::kdm::ObjectId::from_string) else { return Value::Null };
        let (Some(start), Some(end)) = (anchor["range"]["start"].as_u64(), anchor["range"]["end"].as_u64()) else { return Value::Null };
        let owned = ids.stories.local(&owner).map(|story| (story, None)).or_else(|| {
            state.doc.stories.values().find_map(|story| {
                let cells = story.tables.iter().flat_map(|(table, t)| {
                    (0..t.rows.len()).flat_map(move |row| (0..t.columns.len()).map(move |col| CellAddr { table: *table, row, col }))
                });
                let notes = story.notes.iter().chain(&story.endnotes).map(|note| CellAddr::footnote(note.id));
                cells.chain(notes).find(|cell| ids.text_subject(story.id, Some(*cell)).as_ref() == Some(&owner)).map(|cell| (story.id, Some(cell)))
            })
        });
        let Some((story, cell)) = owned else { return Value::Null };
        let at = |offset: u64| json!({"object":owner.as_str(),"field":"text","offset":offset});
        let mut target = json!({"story":story.0,"target":{"anchor":at(start),"focus":at(end)}});
        match cell {
            Some(cell) if cell.footnote_id().is_some() => target["note"] = json!(cell.footnote_id()),
            Some(cell) => target["cell"] = json!(cell),
            None => {}
        }
        self.text_rects(&target).map_or(Value::Null, |rects| json!(rects))
    }

    /// Where every thread on text is set now: `{ thread:<id>: [[x0, y0, x1, y1], ...] }` in
    /// document pixels, from the anchors as stored now (a thread whose text is gone has none).
    pub fn comment_marks(&self) -> Value {
        let Some(kdm) = self.active().ok().and_then(|state| state.kdm()) else { return json!({}) };
        let mut marks = serde_json::Map::new();
        for (thread, anchor) in kition_layout_kdm::comments::text_threads(kdm.kdm_state()) {
            let Ok(anchor) = serde_json::to_value(&anchor) else { continue };
            if let Value::Array(rects) = self.comment_rects(&anchor)
                && !rects.is_empty()
            {
                marks.insert(kition_kit::comments::thread_id(&thread), Value::Array(rects));
            }
        }
        Value::Object(marks)
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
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

/// Commands that need no lease: they save, open or close a file, take back the person's own
/// steps, or only move the view, the tool or the selection.
const NO_LEASE: &[&str] = &["edit.undo", "edit.redo"];
const NO_LEASE_PREFIX: &[&str] = &["file.", "view.", "tool.", "select.", "zoom."];

/// Fields that are no one's edit: read-only numbers and addresses the bridge keeps.
const BOOKKEEPING: &[&str] = &["number", "address", "parentLabel", "paragraphName", "characterName", "objectName", "tableName", "cellName"];

/// List and tree fields whose members are planned one by one (created, moved, deleted), not as a
/// field of their holder. A story's `frames` (its threading) is planned as a field.
const MEMBERS: &[&str] = &[
    "spreads",
    "parents",
    "layers",
    "items",
    "stories",
    "paragraphStyles",
    "characterStyles",
    "objectStyles",
    "tableStyles",
    "cellStyles",
    "swatches",
    "assets",
    "sections",
    "hyperlinks",
    "placeholders",
    "conditions",
    "textVariables",
    "xrefFormats",
    "comments",
    "pages",
    "guides",
    "inlines",
    "tables",
    "rows",
    "columns",
    "cells",
];

fn order(container: &str) -> String {
    json!({"type":"page","page":format!("order:{container}")}).to_string()
}
fn object(container: &str, id: &str) -> String {
    json!({"type":"object","page":container,"id":id}).to_string()
}
fn page(id: &str) -> String {
    json!({"type":"page","page":id}).to_string()
}

/// One row of [`LayoutDocument::collaboration_scene`], as the planning reads it.
struct Row {
    kind: String,
    parent: String,
    layer: Option<String>,
    page: Option<String>,
    index: Option<usize>,
    name: Option<String>,
    group: bool,
}

/// The leases of a trial run's difference, against the scene before it. See
/// [`LayoutDocument::collaboration_scopes`].
struct Plan {
    rows: std::collections::HashMap<String, Row>,
    scopes: std::collections::BTreeSet<String>,
}

impl Plan {
    fn new(scene: &Value) -> Self {
        let mut rows = std::collections::HashMap::new();
        for row in scene["rows"].as_array().into_iter().flatten() {
            let Some(id) = row["id"].as_str() else { continue };
            let text = |key: &str| row[key].as_str().map(str::to_owned);
            rows.insert(
                id.to_owned(),
                Row {
                    kind: text("kind").unwrap_or_default(),
                    parent: text("parent").unwrap_or_default(),
                    layer: text("layer"),
                    page: text("page"),
                    name: text("name"),
                    index: row["index"].as_u64().and_then(|i| usize::try_from(i).ok()),
                    group: row["group"].as_bool().unwrap_or(false),
                },
            );
        }
        Self { rows, scopes: std::collections::BTreeSet::new() }
    }

    /// An existing thing in the scene: itself in each container around it (every tree parent,
    /// its layer, its page); a group, layer, spread or page also as a container of its own; with
    /// `structural`, the order of its parent too. False when the scene has no row for it.
    fn hold(&mut self, id: &str, structural: bool) -> bool {
        let Some(row) = self.rows.get(id) else { return false };
        let mut containers = Vec::new();
        let mut parent = Some(row.parent.clone());
        while let Some(p) = parent.filter(|p| !p.is_empty() && !containers.contains(p)) {
            parent = self.rows.get(&p).map(|r| r.parent.clone());
            containers.push(p);
        }
        containers.extend(row.layer.clone());
        containers.extend(row.page.clone());
        let mut scopes: Vec<String> = containers.iter().map(|c| object(c, id)).collect();
        if row.group || matches!(row.kind.as_str(), "layer" | "spread" | "parent" | "page") {
            scopes.push(page(id));
            scopes.push(order(id));
        }
        if structural {
            scopes.push(order(&row.parent));
        }
        self.scopes.extend(scopes);
        true
    }

    /// The order of the list or tree a position names.
    fn order_of(&mut self, at: &kition_kit::kdm::diff::Position, spread: Option<&str>) {
        match (at.parent.as_str(), at.field.as_str()) {
            ("layout", "items") => {
                if let Some(spread) = spread {
                    self.scopes.insert(order(spread));
                }
            }
            ("layout", "spreads" | "parents") => {
                self.scopes.insert(order("layout"));
            }
            ("layout", "layers") => {
                self.scopes.insert(order("layout.layers"));
            }
            ("layout", _) => {}
            (parent, _) => {
                if self.rows.get(parent).is_some_and(|r| r.kind == "spread" || r.kind == "parent") {
                    // A spread's pages: the order of the document's pages.
                    self.scopes.insert(order("layout"));
                }
                self.scopes.insert(order(parent));
            }
        }
    }

    /// What an edit that cannot run names: the items of its `ids`, `id` or `frame` (engine numbers
    /// or object ids), else the selected items, each held as a change holds it.
    fn subject(&mut self, session: &kition_layout_engine::Session, kdm: &kition_layout_kdm::LayoutSession, command: &str, params: &Value) {
        let ids = kdm.model().ids();
        let mut named: Vec<String> = Vec::new();
        // A definition by its name: a swatch, or a style of the family the command names.
        let family =
            if command.starts_with("swatch.") { Some("swatch") } else { command.strip_prefix("style.").and_then(|rest| rest.split('.').next()) };
        if let Some(family) = family.filter(|_| !command.ends_with(".apply")) {
            let names: Vec<&str> = ["name", "names", "swatch", "swatches"]
                .iter()
                .flat_map(|key| match &params[*key] {
                    Value::Array(values) => values.iter().filter_map(Value::as_str).collect::<Vec<_>>(),
                    value => value.as_str().into_iter().collect(),
                })
                .collect();
            let defs: Vec<String> = self
                .rows
                .iter()
                .filter(|(_, r)| r.kind == family && r.name.as_deref().is_some_and(|n| names.contains(&n)))
                .map(|(id, _)| id.clone())
                .collect();
            for id in defs {
                self.hold(&id, false);
            }
            return;
        }
        for key in ["ids", "id"] {
            let values = match &params[key] {
                Value::Array(values) => values.clone(),
                Value::Null => Vec::new(),
                value => vec![value.clone()],
            };
            for value in values {
                let local = value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse().ok()));
                match (local, value.as_str()) {
                    (Some(local), _) => named.extend(ids.item(kition_layout_doc::ItemId(local)).map(|id| id.as_str().to_owned())),
                    (None, Some(object)) => named.push(object.to_owned()),
                    _ => {}
                }
            }
        }
        if named.is_empty()
            && let Some(st) = session.active()
        {
            named = st.selection.items.iter().filter_map(|id| ids.item(*id).map(|id| id.as_str().to_owned())).collect();
        }
        for id in named {
            self.hold(&id, false);
        }
    }

    fn between(&mut self, diff: &kition_kit::kdm::diff::StateDiff) {
        let spread_of = |change: &kition_kit::kdm::diff::ObjectChange| -> Option<String> {
            change.values.as_ref().and_then(|v| v.get("spread")).and_then(Value::as_str).map(str::to_owned)
        };
        for change in &diff.created {
            match change.ty.as_str() {
                // A new frame, shape, page, spread or layer goes into an order others may change.
                "Item" | "Spread" | "Page" | "Layer" | "TableRow" | "TableColumn" => {
                    if let Some(at) = &change.at {
                        let spread = spread_of(change);
                        self.order_of(at, spread.as_deref());
                    }
                }
                _ => {}
            }
        }
        for change in &diff.deleted {
            // What leaves an order others may change: an item, a page, a spread, a layer.
            let structural = matches!(change.ty.as_str(), "Item" | "Spread" | "Page" | "Layer");
            if !self.hold(&change.id, structural) {
                self.scopes.insert(object("layout", &change.id));
            }
            if let Some(at) = &change.at
                && !matches!(change.ty.as_str(), "Item" | "Swatch" | "Style" | "Guide")
            {
                self.order_of(at, None);
            }
        }
        for moved in &diff.moved {
            let structural = matches!(moved.ty.as_str(), "Item" | "Spread" | "Page" | "Layer");
            if !self.hold(&moved.id, structural) {
                self.scopes.insert(object("layout", &moved.id));
            }
            let new_spread = diff
                .changed
                .iter()
                .find(|c| c.id == moved.id)
                .and_then(|c| c.edits.as_ref())
                .and_then(|edits| edits.iter().find(|e| e.field == "spread"))
                .and_then(|e| e.after.as_str().map(str::to_owned))
                .or_else(|| self.rows.get(&moved.id).map(|r| r.parent.clone()));
            let old_spread = self.rows.get(&moved.id).map(|r| r.parent.clone());
            // A page or spread moved past others moves them too (the fewest moves name only one).
            if let (Some(from), Some(to)) = (&moved.from, &moved.to) {
                let shifted: Vec<String> = match moved.ty.as_str() {
                    "Spread" if from.parent == to.parent && from.field == to.field => {
                        let kind = if from.field == "parents" { "parent" } else { "spread" };
                        let (low, high) = (from.index.min(to.index), from.index.max(to.index));
                        self.rows
                            .iter()
                            .filter(|(_, r)| r.kind == kind && r.index.is_some_and(|i| (low..=high).contains(&i)))
                            .map(|(id, _)| id.clone())
                            .collect()
                    }
                    "Page" => self
                        .rows
                        .iter()
                        .filter(|(_, r)| r.kind == "page" && (r.parent == from.parent || r.parent == to.parent))
                        .map(|(id, _)| id.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                for id in shifted {
                    self.hold(&id, false);
                }
            }
            if let Some(at) = &moved.from {
                self.order_of(at, old_spread.as_deref());
            }
            if let Some(at) = &moved.to {
                self.order_of(at, new_spread.as_deref());
            }
        }
        for change in &diff.changed {
            let fields: Vec<&str> = change.fields.iter().map(String::as_str).filter(|f| !BOOKKEEPING.contains(f) && !MEMBERS.contains(f)).collect();
            match change.ty.as_str() {
                // Text and its formatting merge character by character.
                "Story" | "Cell" | "Inline" | "Comment" => {
                    for field in fields.iter().filter(|f| **f != "text" && **f != "body") {
                        self.scopes.insert(object("layout", &format!("{}#{field}", change.id)));
                    }
                }
                "Layout" => {
                    for field in fields {
                        self.scopes.insert(object("layout", &format!("layout#{field}")));
                    }
                }
                "Item" => {
                    if !fields.is_empty() {
                        let structural = fields.iter().any(|f| matches!(*f, "spread" | "layer"));
                        if !self.hold(&change.id, structural) {
                            self.scopes.insert(object("layout", &change.id));
                        }
                    }
                }
                _ => {
                    if !fields.is_empty() && !self.hold(&change.id, false) {
                        self.scopes.insert(object("layout", &change.id));
                    }
                }
            }
        }
    }
}

impl LayoutDocument {
    /// The leases (scope strings) an edit needs before it runs, planned by running it on a copy
    /// of the document ([`kition_layout_engine::Session::planning_copy`]) and comparing what the
    /// KDM state would record with the scene before it. `request` is `{command, params}` or
    /// `{steps: [[command, params], …]}` (a script, a dialog's preview of several commands), with
    /// an agent's saved editor `state` (JSON text) or the objects it acts `on`.
    ///
    /// - an existing item, guide, page, spread, layer, swatch or style it changes: the thing in
    ///   each container around it (`object(container, id)`); a group, layer, spread or page also
    ///   as a container (`page(id)`, `order:id`), so locking a group excludes its members;
    /// - deleting, restacking or moving into another group, spread or layer: also the order it
    ///   leaves and the order it joins; a new item: the order of its spread or group (frame and
    ///   shape tools alike); pages and spreads: the document's page order (`order:layout`), layers:
    ///   `order:layout.layers`;
    /// - a story's options, a table's structure and options, a cell's span, style and props, an
    ///   inline's data, a hyperlink, condition, text variable, cross-reference format, section or
    ///   asset: the object (`object("layout", id)`, a field of a text holder as `id#field`); the
    ///   document's own fields and settings: `object("layout", "layout#<field>")`;
    /// - nothing for text and its formatting (they merge character by character) or for new
    ///   definitions nobody else can hold yet.
    ///
    /// Nothing for a command that changes no document (a query, a file or view command, undo and
    /// redo, which take back the person's own steps), or one that fails on the copy (it fails
    /// when it runs as well). An error when the plan cannot be made: the editor then refuses the
    /// edit instead of running it unleased.
    pub fn collaboration_scopes(&self, request: &Value) -> Result<Vec<String>, String> {
        let mut steps: Vec<(String, Value)> = Vec::new();
        if let Some(command) = request["command"].as_str() {
            steps.push((command.to_owned(), request.get("params").cloned().unwrap_or_else(|| json!({}))));
        }
        for step in request["steps"].as_array().into_iter().flatten() {
            let command = step[0].as_str().ok_or("a step names no command")?;
            steps.push((command.to_owned(), step.get(1).cloned().unwrap_or_else(|| json!({}))));
        }
        steps.retain(|(command, _)| {
            let spec = kition_layout_engine::cmd::find_command(command);
            !NO_LEASE.contains(&command.as_str())
                && !NO_LEASE_PREFIX.iter().any(|prefix| command.starts_with(prefix))
                && spec.is_none_or(|spec| spec.undoable || spec.journal)
        });
        if steps.is_empty() {
            return Ok(Vec::new());
        }
        // A comment thread is held while it is written (a new one is nobody else's yet); comments
        // never change the layout, so they are planned without a trial run.
        if steps.iter().all(|(command, _)| command.starts_with("comment.")) {
            let threads: std::collections::BTreeSet<String> = steps
                .iter()
                .filter(|(command, _)| command != "comment.add")
                .filter_map(|(_, params)| params["id"].as_str().map(|thread| object("layout", thread)))
                .collect();
            return Ok(threads.into_iter().collect());
        }
        let state = self.active()?;
        let Some(kdm) = state.kdm() else { return Ok(Vec::new()) };
        let kdm_state = kdm.kdm_state();
        let mut copy = self.session.planning_copy().map_err(|error| error.to_string())?;
        if let Some(saved) = request["state"].as_str() {
            let mut saved: Value = serde_json::from_str(saved).map_err(|error| format!("agent state: {error}"))?;
            if let Some(object) = saved.as_object_mut() {
                object.remove(crate::OWNER);
            }
            let snapshot: kition_layout_engine::EditorSnapshot = serde_json::from_value(saved).map_err(|error| format!("agent state: {error}"))?;
            copy.restore_editor(snapshot);
        }
        if let Some(on) = request["on"].as_array().filter(|on| !on.is_empty()) {
            let resolved = crate::addresses::resolve("select.set", &json!({ "ids": on }), Some(kdm_state))?;
            let ids = resolved["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(kition_layout_engine::doc::ItemId).collect();
            if let Some(st) = copy.active_mut() {
                st.selection = kition_layout_engine::doc::Selection::items(ids);
            }
        }
        let mut plan = Plan::new(&self.collaboration_scene()?);
        let mut resolved = Vec::with_capacity(steps.len());
        for (command, params) in &steps {
            let checked = self.refuse_unknown(command, params).and_then(|()| crate::addresses::resolve(command, params, Some(kdm_state)));
            match checked {
                Ok(params) => resolved.push((command.clone(), params)),
                Err(_) => {
                    // It fails when it runs too; the items it names (or the selection) are held,
                    // so a conflict is told before its error.
                    plan.subject(&copy, kdm, command, params);
                    return Ok(plan.scopes.into_iter().collect());
                }
            }
        }
        match copy.trial(&resolved) {
            Ok(after) => plan.between(&kdm.changes_to(&after).map_err(|error| error.to_string())?),
            Err(_) => {
                for (command, params) in &resolved {
                    plan.subject(&copy, kdm, command, params);
                }
            }
        }
        Ok(plan.scopes.into_iter().collect())
    }
}
