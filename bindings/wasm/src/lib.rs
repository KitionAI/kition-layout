//! # kition-layout-kit
//!
//! The Layout engine for Kition's in-page editor, on the Kition SDK. [`LayoutDocument`]
//! implements [`KitDocument`] for a Kition Layout layout (`.klayout`; IDML opens too), and
//! [`KitTools`] for Kition Layout's own tools, so the host runs its selection, frame, pen, and type
//! tools unchanged.
//!
//! Document pixels are points on Kition Layout's canvas, where the spreads are stacked top to
//! bottom, measured from the top-left of the spreads' union with a margin of pasteboard around
//! it.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::cell::RefCell;
use std::sync::Mutex;

mod addresses;
pub mod agent;
pub mod check;
mod chrome;
mod collab;
mod describe;
mod ghost;
mod live;
mod media;
pub use describe::NO_OUTPUT;

#[cfg(test)]
mod conformance;
pub mod files;
mod fonts;
mod params;
mod place;
mod readback;
pub mod render;
pub mod view;

use kition_kit::raster::{self, Frame};
use kition_kit::tools::{KitTools, PointerAction, ToolInfo, ToolMods, ToolOverlay, ToolPointer, ToolRequest, ToolResponse};
use kition_kit::{KitCommand, KitDocument, MAX_RENDER_SIDE};
use kition_layout_engine::{DocState, Session};
use kition_layout_engine::{UiRequest, ViewInfo};
use kition_layout_fonts::FontDb;
use kition_layout_geom::{Affine, Point, Rect};
use kition_layout_kdm::FileBase;
use kition_layout_render::{Placed, RenderOptions, Renderer};
use kition_layout_tools::{Cursor, Mods, PointerEvent, PointerKind, ToolKey};
use serde_json::{Value, json};
use view::{ScreenMode, ViewOptions};

/// Pasteboard shown around the spreads, in points.
const MARGIN: f64 = 72.0;
/// The pasteboard's colour, as Kition's canvas backdrop.
const PASTEBOARD: [u8; 4] = [243, 243, 246, 255];

/// All editor-only keys exposed by `inspect`, shared with the headless backend.
pub const EDITOR_STATE: &[&str] = &["/selection", "/activeLayer", "/tool"];

/// The key of [`LayoutDocument`]'s mark in the editor states it answers.
const OWNER: &str = "owner";

/// One open Kition Layout layout.
pub struct LayoutDocument {
    session: Session,
    outputs: kition_kit::outputs::Outputs,
    renderer: RefCell<Renderer>,
    media: Option<media::Preview>,
    /// Where the pointer hovers (no button held), for hover feedback.
    hover: Option<Point>,
    /// The canvas around the spreads (an editor's canvas color).
    pasteboard: [u8; 4],
    /// What the file holds after the last `save`, taken as the document's file by `mark_saved`
    /// once the host has stored those bytes (edits made in between stay unsaved).
    saving: Mutex<Option<FileBase>>,
    /// This document's own mark in the editor states it answers: a state it answered itself is
    /// put back as it is, while one of another document (the session a file reread replaces, the
    /// one a premise plan forks) must name only what this document has.
    editor_owner: u64,
    before_live_receive: Option<Value>,
    /// What the editor shows and snaps to (its state, never the document's).
    view: ViewOptions,
    /// How many presses in a row the next press completes (the editor counts them: the Kit tools'
    /// pointer event has no count), for the Type tool's double, triple and more clicks.
    clicks: u8,
    /// The last picture `draw` made, so the next one of the same view repaints only what changed
    /// (a typed character repaints the lines it reflows), and the renderer for those patches (its
    /// own canvas size, so the view's stays allocated).
    painted: RefCell<Option<Painted>>,
    patcher: RefCell<Renderer>,
    /// The revision of the fonts ([`FontDb::revision`]) the text was laid out with.
    fonts: std::cell::Cell<u64>,
    /// The layout's revision and that of the fonts when its fonts were last looked for
    /// ([`fonts::package_fonts`]).
    fonts_sought: std::cell::Cell<Option<(u64, u64)>>,
    /// The fonts it names ([`fonts::font_families`]).
    named: RefCell<fonts::Named>,
    /// The document and canvas as the tool event in progress found them, for the area it changed
    /// (`take_damage`: without it the page repainted the whole view after a key).
    event_start: Option<EventStart>,
}

/// What a tool event started from: the document, where its spreads sat on the canvas, and the
/// canvas origin.
struct EventStart {
    doc: std::sync::Arc<kition_layout_doc::Document>,
    slots: Vec<Placed>,
    origin: Point,
}

/// A picture `draw` made: what it showed and how.
struct Painted {
    doc: std::sync::Arc<kition_layout_doc::Document>,
    /// `x`, `y`, `scale` (bits), width and height.
    view: (u64, u64, u64, u32, u32),
    /// The render options and the revision of the fonts it was drawn with.
    look: String,
    slots: Vec<Placed>,
    pixels: Vec<u8>,
    /// The size of the last patch drawn into it (tests bound the repaint with it).
    patch: Option<(u32, u32)>,
}

/// Document pixels added around a tool event's damage (antialiased edges, a caret's overhang).
const DAMAGE_MARGIN: f64 = 2.0;

/// A patch is drawn when it covers less than this share of the view; above, the whole view is.
const PATCH_SHARE: f64 = 0.6;

/// The next [`LayoutDocument::editor_owner`].
static NEXT_EDITOR_OWNER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn engine_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl LayoutDocument {
    /// Refuses a parameter `command` does not take (a typo or a guessed name) before it runs,
    /// naming the one it resembles, instead of running without it (engine rule E7a). The schemas
    /// are the ones the catalogue offers agents, read once.
    pub(crate) fn refuse_unknown(&self, command: &str, params: &Value) -> Result<(), String> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        let schemas = SCHEMAS.get_or_init(|| self.commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect());
        schemas.get(command).map_or(Ok(()), |schema| kition_kit::schema::refuse_unknown(command, schema, params))
    }

    /// Every command as the person's editor has it, with the editor's own premise declarations
    /// (the agent's face is built over these; its premise answers read them).
    pub(crate) fn editor_commands(&self) -> Vec<KitCommand> {
        let mut commands: Vec<kition_kit::KitCommand> = {
            kition_layout_engine::cmd::command_specs()
                .iter()
                .map(|spec| {
                    KitCommand {
                        id: spec.id.to_owned(),
                        title: spec.label.trim_end_matches('…').to_owned(),
                        menu: (!spec.menu.is_empty()).then(|| spec.menu.iter().map(|part| (*part).to_owned()).collect()),
                        shortcut: spec.shortcut.map(str::to_owned),
                        params: Some(spec.params.to_owned()),
                        mutates: spec.journal,
                        enabled: spec.info(&self.session).enabled,
                        ..Default::default()
                    }
                    .with_kit_schema()
                })
                .collect()
        };
        commands.push(render::command());
        if files::served() {
            commands.retain(|command| !files::AGENT_EXCLUDED.contains(&command.id.as_str()));
        } else if cfg!(target_arch = "wasm32") {
            commands.retain(|command| command.id != "file.printers");
        }
        kition_kit::files::declare(&mut commands, files::FILES);
        describe::describe(&mut commands);
        for command in &mut commands {
            if let Some(schema) = command.schema.as_mut() {
                params::complete(&command.id, schema);
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(print) = commands.iter_mut().find(|command| command.id == "file.print") {
            print.description = "Returns the selected pages as PDF for the host to print.".into();
            print.params = Some("{pages?: a page range} → {format, data, bytes, pages}".into());
            print.schema = Some(json!({"pages": {"type": "string", "description": "Page range, for example 1-3,5. Omit for all pages."}}));
            print.output_schema = Some(json!({"type": "object"}));
            print.mutates = false;
        }
        addresses::declare(&mut commands);
        // Journaled for editor-state dependencies, but none of these changes the document: Copy and
        // the selection commands (a viewer selects too; the selection is the person's, not the file's).
        for command in &mut commands {
            if matches!(command.id.as_str(), "edit.copy" | "layer.selectItems") || command.id.starts_with("select.") {
                command.mutates = false;
            }
        }
        commands.extend(kition_kit::comments::navigation_commands());
        commands
    }

    fn from_session(session: Session) -> Self {
        let editor_owner = NEXT_EDITOR_OWNER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let document = Self {
            session,
            outputs: Default::default(),
            renderer: RefCell::new(Renderer::new()),
            media: None,
            hover: None,
            pasteboard: PASTEBOARD,
            saving: Mutex::new(None),
            editor_owner,
            before_live_receive: None,
            view: ViewOptions::default(),
            clicks: 1,
            painted: RefCell::new(None),
            patcher: RefCell::new(Renderer::new()),
            fonts: std::cell::Cell::new(FontDb::global().revision()),
            fonts_sought: std::cell::Cell::new(None),
            named: RefCell::default(),
            event_start: None,
        };
        document.commands();
        document
    }

    /// Serve multi-page pictures through KitFiles E16. Layout's page and alternate-layout
    /// metadata accompany each handle so the editor can name it after the host's document.
    fn command_result(&mut self, command: &str, mut result: Value) -> Result<Value, String> {
        if command != "file.export" || !result["files"].as_array().is_some_and(|files| files.len() > 1) {
            return Ok(result);
        }
        let title = self.active()?.title();
        let stem = std::path::Path::new(&title).file_stem().and_then(|part| part.to_str()).unwrap_or("Untitled");
        let format = result["extension"].as_str().ok_or("missing picture extension")?;
        let mime = if format == "jpg" { "image/jpeg" } else { "image/png" };
        let format = format.to_owned();
        let files = result["files"].as_array_mut().ok_or("missing pictures")?;
        self.outputs.clear();
        let mut outputs = Vec::with_capacity(files.len());
        for file in files {
            let data = file["data"].take();
            let bytes = kition_layout_engine::cmd::base64_decode(data.as_str().ok_or("missing picture data")?);
            let page = file["page"].as_u64().ok_or("missing picture page")?;
            let mut output = json!(self.outputs.keep(bytes, &format!("{stem}-{page}.{format}"), mime));
            for key in ["page", "layout", "width", "height"] {
                output[key] = file[key].take();
            }
            outputs.push(output);
        }
        let mut answer = json!({ "format": format, "extension": format, "outputs": outputs, "warnings": result["warnings"].take() });
        if let Some(note) = result.get_mut("note") {
            answer["note"] = note.take();
        }
        Ok(answer)
    }

    /// The layout as a `.klayout` file, whatever the open file is, with every picture in it: those of
    /// an IDML package are in this process alone. An error names a picture whose bytes are not here.
    pub fn as_layout_file(&self) -> Result<Vec<u8>, String> {
        let state = self.active()?;
        let kdm = state.kdm().ok_or_else(|| "the layout has no KDM state".to_owned())?;
        Ok(kition_layout_kdm::save_package(kdm, state.file_base()).map_err(engine_error)?.bytes)
    }

    fn active(&self) -> Result<&DocState, String> {
        self.session.active().ok_or_else(|| "no document is open".to_owned())
    }

    /// The canvas area document pixels cover: the spreads' union and a margin of pasteboard.
    fn bounds(&self) -> Rect {
        let layout = self.session.layout();
        let Ok(state) = self.active() else { return Rect::new(0.0, 0.0, 612.0, 792.0) };
        let mut union: Option<Rect> = None;
        for slot in &layout.slots {
            let Some(spread) = state.doc.spread(slot.spread) else { continue };
            let placed = slot.xf.transform_rect_bbox(spread.bounds());
            union = Some(union.map_or(placed, |all| all.union(placed)));
        }
        union.unwrap_or(Rect::new(0.0, 0.0, 612.0, 792.0)).inflate(MARGIN, MARGIN)
    }

    fn origin(&self) -> Point {
        let bounds = self.bounds();
        Point::new(bounds.x0, bounds.y0)
    }

    fn to_canvas(&self, x: f64, y: f64) -> Point {
        let origin = self.origin();
        Point::new(origin.x + x, origin.y + y)
    }

    /// Lays the text out again when fonts came since it was, and draws an SVG picture's text again:
    /// a face added, lent by the host or read from the package may be the one it is set in. Answers
    /// the fonts' revision.
    fn follow_fonts(&self) -> u64 {
        let fonts = FontDb::global().revision();
        if self.fonts.replace(fonts) != fonts {
            self.session.cache.clear();
            kition_layout_render::images::clear();
        }
        fonts
    }

    /// `width × height` straight-alpha pixels of the area at document pixel (`x`, `y`), `scale`
    /// screen pixels per point: paper-white pages on the pasteboard, as on screen.
    fn draw(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let state = self.active()?;
        let fonts = self.follow_fonts();
        let origin = self.origin();
        let layout = self.session.layout();
        let placed: Vec<Placed> = layout.slots.iter().map(|slot| Placed { spread: slot.spread, xf: slot.xf }).collect();
        let view = Affine::scale(scale) * Affine::translate((-(origin.x + x), -(origin.y + y)));
        // Preview and Bleed show what prints: no non-printing objects, nothing past the trim (or
        // the bleed) on the pasteboard.
        let preview = self.view.screen_mode != ScreenMode::Normal;
        let options = RenderOptions {
            background: Some(self.pasteboard),
            paper: true,
            page_shadow: true,
            soft_shadow: self.view.soft_shadow,
            greek_below_px: 3.0,
            printing_only: preview,
            ..Default::default()
        };
        let ghost = self.session.content_ghost();
        let key = (x.to_bits(), y.to_bits(), scale.to_bits(), width, height);
        let look = format!("{options:?} {fonts}");
        // The same view as the last picture, after an edit: repaint only what it changed.
        if ghost.is_none()
            && !preview
            && let Some(pixels) = self.patch(&state.doc, key, &look, &placed, view, &options)
        {
            return Ok(pixels);
        }
        let mut renderer = self.renderer.try_borrow_mut().map_err(|_| "the renderer is busy".to_owned())?;
        let mut pixels = renderer.render(&state.doc, &self.session.cache, &placed, width, height, view, &options).to_straight();
        if let Ok(mut painted) = self.painted.try_borrow_mut() {
            *painted = (ghost.is_none() && !preview).then(|| Painted {
                doc: state.doc.clone(),
                view: key,
                look,
                slots: placed.clone(),
                pixels: pixels.clone(),
                patch: None,
            });
        }
        // A graphic moved or sized inside its frame shows whole, faintly, outside the frame too.
        if let Some(copy) = ghost.and_then(|id| ghost::document(&state.doc, id)) {
            let bare = RenderOptions { background: None, paper: false, page_shadow: false, ..options.clone() };
            let faint = renderer.render(&copy, &self.session.cache, &placed, width, height, view, &bare).to_straight();
            ghost::blend(&mut pixels, &faint);
        }
        if preview {
            let shown: Vec<Rect> = layout
                .slots
                .iter()
                .filter_map(|slot| {
                    let spread = state.doc.spread(slot.spread)?;
                    let area = match self.view.screen_mode {
                        ScreenMode::Bleed => chrome::bleed_box(spread, state.doc.settings.bleed).unwrap_or_else(|| spread.bounds()),
                        _ => spread.bounds(),
                    };
                    Some(view.transform_rect_bbox(slot.xf.transform_rect_bbox(area)))
                })
                .collect();
            view::mask_outside(&mut pixels, width, height, &shown, self.pasteboard);
        }
        Ok(pixels)
    }

    fn view(&self, zoom: f64) -> ViewInfo {
        self.view.info(zoom)
    }

    /// The last picture with the parts `doc` changed since it drawn again, when it showed the same
    /// view with the same options and the change is small; `None` to draw the whole view.
    fn patch(
        &self,
        doc: &std::sync::Arc<kition_layout_doc::Document>,
        key: (u64, u64, u64, u32, u32),
        look: &str,
        placed: &[Placed],
        view: Affine,
        options: &RenderOptions,
    ) -> Option<Vec<u8>> {
        let mut slot = self.painted.try_borrow_mut().ok()?;
        let last = slot.as_mut()?;
        // The same document asked for again (fonts or images may have arrived): all of it.
        if last.view != key || last.look != look || last.slots.as_slice() != placed || std::sync::Arc::ptr_eq(&last.doc, doc) {
            return None;
        }
        let (width, height) = (key.3, key.4);
        let regions = kition_layout_render::damage::damage_with(&last.doc, doc, Some(&self.session.cache))?;
        let mut area: Option<Rect> = None;
        for (spread, rect) in regions {
            let at = placed.iter().find(|p| p.spread == spread)?;
            let r = (view * at.xf).transform_rect_bbox(rect);
            area = Some(area.map_or(r, |a| a.union(r)));
        }
        let Some(area) = area else {
            last.doc = doc.clone();
            last.patch = Some((0, 0));
            return Some(last.pixels.clone());
        };
        let x0 = area.x0.floor().max(0.0);
        let y0 = area.y0.floor().max(0.0);
        let x1 = area.x1.ceil().min(f64::from(width));
        let y1 = area.y1.ceil().min(f64::from(height));
        if x1 <= x0 || y1 <= y0 {
            last.doc = doc.clone();
            last.patch = Some((0, 0));
            return Some(last.pixels.clone());
        }
        if (x1 - x0) * (y1 - y0) > PATCH_SHARE * f64::from(width) * f64::from(height) {
            return None;
        }
        let (px, py, pw, ph) = (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
        let mut patcher = self.patcher.try_borrow_mut().ok()?;
        let patch = patcher.render(doc, &self.session.cache, placed, pw, ph, Affine::translate((-x0, -y0)) * view, options).to_straight();
        let row = pw as usize * 4;
        for r in 0..ph as usize {
            let to = ((py as usize + r) * width as usize + px as usize) * 4;
            let (Some(src), Some(dst)) = (patch.get(r * row..(r + 1) * row), last.pixels.get_mut(to..to + row)) else { return None };
            dst.copy_from_slice(src);
        }
        last.doc = doc.clone();
        last.patch = Some((pw, ph));
        Some(last.pixels.clone())
    }

    /// Where the spreads sit on the canvas now.
    fn slots(&self) -> Vec<Placed> {
        self.session.layout().slots.iter().map(|slot| Placed { spread: slot.spread, xf: slot.xf }).collect()
    }

    /// Notes the document a tool event starts from (`take_damage` compares with it).
    fn start_event(&mut self) {
        self.follow_fonts();
        self.event_start = self.active().ok().map(|state| EventStart { doc: state.doc.clone(), slots: self.slots(), origin: self.origin() });
    }

    /// The document pixels the last tool event changed: the parts of the spreads it changed
    /// (the composed lines that differ, objects added, moved or changed), or `None` when it cannot
    /// tell or the canvas itself changed (spreads added or moved, a graphic's ghost, Preview).
    fn event_damage(&mut self) -> Option<Rect> {
        let start = self.event_start.take()?;
        let state = self.active().ok()?;
        if std::sync::Arc::ptr_eq(&start.doc, &state.doc) || self.session.content_ghost().is_some() || self.view.screen_mode != ScreenMode::Normal {
            return None;
        }
        let slots = self.slots();
        let origin = self.origin();
        if slots != start.slots || origin != start.origin {
            return None;
        }
        let regions = kition_layout_render::damage::damage_with(&start.doc, &state.doc, Some(&self.session.cache))?;
        let mut area: Option<Rect> = None;
        for (spread, rect) in regions {
            let at = slots.iter().find(|p| p.spread == spread)?;
            let r = at.xf.transform_rect_bbox(rect);
            area = Some(area.map_or(r, |a| a.union(r)));
        }
        // A pixel more on each side: antialiased edges reach past the shapes' bounds.
        let area = area?.inflate(DAMAGE_MARGIN, DAMAGE_MARGIN);
        Some(Rect::new(area.x0 - origin.x, area.y0 - origin.y, area.x1 - origin.x, area.y1 - origin.y))
    }

    /// The engine's answer after an event: its requests, overlays with the selection and text
    /// display (in document pixels), its cursor, and whether it is busy or takes text.
    fn respond(&mut self, before_tool: &str, at: Option<Point>, mods: Mods, zoom: f64) -> ToolResponse {
        let view = self.view(zoom);
        let origin = self.origin();
        let mut requests: Vec<ToolRequest> = self.session.ui_requests.drain(..).filter_map(request_out).collect();
        if self.session.tool_id() != before_tool {
            requests.push(ToolRequest::SwitchTool { id: self.session.tool_id().to_owned() });
        }
        let mut engine = chrome::overlays(&self.session, zoom, &self.view);
        engine.extend(self.session.display_overlays(view, !self.view.viewer).into_iter().filter_map(chrome::from_tool));
        let overlays = engine.into_iter().filter_map(|overlay| shift(overlay, origin)).collect();
        let busy = self.session.tool_busy();
        let wants_text = self.session.wants_text();
        // The cursor follows the modifiers held: Space (outside text) and Alt while typing pan, as
        // the editor does with them; the tool says the rest (Alt with the Zoom tool zooms out).
        let cursor = match at {
            Some(_) if !busy && ((mods.space && !wants_text) || (mods.alt && wants_text)) => "grab".to_owned(),
            Some(point) => cursor_css(self.session.cursor(point, mods, view)),
            None => "default".to_owned(),
        };
        ToolResponse { requests, overlays, cursor, busy, wants_text }
    }
}

/// The parent spreads as `file.inspect` lists document spreads (with the read-backs), each page
/// named for its parent ("A-Parent" and its left or right page), for the editor while it edits
/// parents.
fn parent_spreads(doc: &kition_layout_doc::Document) -> Result<Value, String> {
    let mut copy = doc.clone();
    copy.spreads = doc.parents.clone();
    let mut scratch = files::session();
    scratch.add_document(DocState::new(copy.clone(), None));
    let mut listed = scratch.execute("file.inspect", &json!({})).map_err(engine_error)?;
    readback::extend(&mut listed, &copy, &scratch);
    let mut spreads = listed.get_mut("spreads").map(Value::take).unwrap_or_else(|| json!([]));
    if let Some(list) = spreads.as_array_mut() {
        for (index, spread) in list.iter_mut().enumerate() {
            let label = doc.parents.get(index).and_then(|parent| parent.parent.as_ref()).map(|info| info.label()).unwrap_or_default();
            let pages = spread.get_mut("pages").and_then(Value::as_array_mut);
            let count = pages.as_ref().map_or(0, |pages| pages.len());
            for (at, page) in pages.into_iter().flatten().enumerate() {
                let side = if count > 1 { if at == 0 { " L" } else { " R" } } else { "" };
                page["name"] = json!(format!("{label}{side}"));
                page["parent"] = Value::Null;
            }
            spread["parent"] = json!(label);
        }
    }
    Ok(spreads)
}

fn request_out(request: UiRequest) -> Option<ToolRequest> {
    match request {
        UiRequest::Dialog { id, params } => Some(ToolRequest::Dialog { name: id, params }),
        UiRequest::Pick { purpose, params } => Some(ToolRequest::Dialog { name: format!("pick.{purpose}"), params }),
        // View changes (zoom to a page) are the host's to make; Kition keeps its own view.
        UiRequest::View { .. } => None,
    }
}

/// An overlay in canvas points moved into document pixels.
fn shift(overlay: ToolOverlay, origin: Point) -> Option<ToolOverlay> {
    let (dx, dy) = (-origin.x, -origin.y);
    Some(match overlay {
        ToolOverlay::Marquee { x0, y0, x1, y1 } => ToolOverlay::Marquee { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy },
        ToolOverlay::Path { d, color, width, dashed } => {
            let path = kition_layout_geom::kurbo::BezPath::from_svg(&d).ok()?;
            ToolOverlay::Path { d: (Affine::translate((dx, dy)) * path).to_svg(), color, width, dashed }
        }
        ToolOverlay::Ants { d, color, width } => {
            let path = kition_layout_geom::kurbo::BezPath::from_svg(&d).ok()?;
            ToolOverlay::Ants { d: (Affine::translate((dx, dy)) * path).to_svg(), color, width }
        }
        ToolOverlay::Line { ax, ay, bx, by, color, dashed } => {
            ToolOverlay::Line { ax: ax + dx, ay: ay + dy, bx: bx + dx, by: by + dy, color, dashed }
        }
        ToolOverlay::Anchor { x, y, color, filled, size } => ToolOverlay::Anchor { x: x + dx, y: y + dy, color, filled, size },
        ToolOverlay::Handle { x, y, color } => ToolOverlay::Handle { x: x + dx, y: y + dy, color },
        ToolOverlay::Label { x, y, text, color } => ToolOverlay::Label { x: x + dx, y: y + dy, text, color },
        ToolOverlay::Measure { x, y, text } => ToolOverlay::Measure { x: x + dx, y: y + dy, text },
        ToolOverlay::Highlight { quad, color } => ToolOverlay::Highlight { quad: quad.map(|[x, y]| [x + dx, y + dy]), color },
        ToolOverlay::Swatch { x, y, color, selected } => ToolOverlay::Swatch { x: x + dx, y: y + dy, color, selected },
    })
}

fn mods_in(mods: ToolMods) -> Mods {
    Mods { shift: mods.shift, alt: mods.alt, cmd: mods.command, ctrl: mods.control, space: mods.space }
}

/// The engine's cursor as a CSS cursor name.
fn cursor_css(cursor: Cursor) -> String {
    match cursor {
        Cursor::Move => "move",
        Cursor::Crosshair | Cursor::Pen => "crosshair",
        Cursor::ResizeH => "ew-resize",
        Cursor::ResizeV => "ns-resize",
        Cursor::ResizeNwSe => "nwse-resize",
        Cursor::ResizeNeSw => "nesw-resize",
        Cursor::Text => "text",
        Cursor::Hand | Cursor::Rotate => "grab",
        Cursor::HandGrab => "grabbing",
        Cursor::ZoomIn => "zoom-in",
        Cursor::ZoomOut => "zoom-out",
        Cursor::Eyedropper | Cursor::LoadedText | Cursor::LoadedGraphic => "copy",
        // The loaded text cursor over a frame it can flow into, and over the linked frame a click
        // unthreads (the editor draws both).
        Cursor::ThreadLink => "alias",
        Cursor::Unthread => "no-drop",
        Cursor::NotAllowed => "not-allowed",
        // Over a frame's content grabber or its selected graphic (the editor draws a hand).
        Cursor::ContentHand => "pointer",
        // The Pen's states (the editor draws a pen with its sign): add an anchor on the outline,
        // delete the anchor, close the path, continue the path from its end point.
        Cursor::PenAdd => "copy",
        Cursor::PenDelete => "no-drop",
        Cursor::PenClose => "alias",
        Cursor::PenContinue => "cell",
        _ => "default",
    }
    .to_owned()
}

fn key_in(key: &str) -> Option<ToolKey> {
    Some(match key {
        "Enter" => ToolKey::Enter,
        "Escape" => ToolKey::Escape,
        "Backspace" => ToolKey::Backspace,
        "Delete" => ToolKey::Delete,
        "ArrowUp" | "Up" => ToolKey::Up,
        "ArrowDown" | "Down" => ToolKey::Down,
        "ArrowLeft" | "Left" => ToolKey::Left,
        "ArrowRight" | "Right" => ToolKey::Right,
        "Home" => ToolKey::Home,
        "End" => ToolKey::End,
        "Tab" => ToolKey::Tab,
        "PageUp" => ToolKey::PageUp,
        "PageDown" => ToolKey::PageDown,
        _ => return None,
    })
}

impl KitDocument for LayoutDocument {
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        Some(Box::new(|tx| kition_layout_kdm::check_batch(tx).map_err(|error| error.to_string())))
    }

    fn batch_applied(&mut self) {
        if let Ok(state) = self.active() {
            place::history::remember(&state.doc);
        }
    }

    /// The guard of an agent's write asks the page's engine too, when the layout is open there
    /// (`ai/premise`): it is answered as the headless kit answers it.
    fn as_agent<T>(&self, read: impl FnOnce(&Self) -> T) -> T {
        agent::as_agent(|| read(self))
    }

    /// To the guard of an agent's calls (the agent's face), objects are named by their typed tool
    /// ids (`shape:12`), and by their numbers in the editor's premise code: each answer is typed on
    /// its way out, each id untyped on its way in.
    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        if !agent::face() {
            return self.under_call(command, params);
        }
        let under = self.agent_under(command, params)?;
        let doc = &self.active()?.doc;
        Ok(under.map(|under| agent::typed_under(doc, &self.named(), under)))
    }

    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        if agent::face() {
            return self.agent_covered(command, params, objects);
        }
        self.covered_call(command, params, objects)
    }

    fn derived(&self, ids: &[Value], names: &[String]) -> Result<Vec<kition_kit::DerivedValues>, String> {
        if !agent::face() {
            return self.derived_values(ids, names);
        }
        let ids: Vec<Value> = ids.iter().map(agent::untype_value).collect();
        let mut values = self.derived_values(&ids, names)?;
        let doc = &self.active()?.doc;
        values.iter_mut().for_each(|v| agent::type_value(doc, &self.named(), &mut v.id));
        Ok(values)
    }

    fn carried(&self, ids: &[Value], changes: &[Value]) -> Result<Vec<kition_kit::Carried>, String> {
        if !agent::face() {
            return self.carried_values(ids, changes);
        }
        let ids: Vec<Value> = ids.iter().map(agent::untype_value).collect();
        let changes: Vec<Value> = changes
            .iter()
            .map(|change| {
                let mut change = change.clone();
                change["id"] = agent::untype_value(&change["id"]);
                change
            })
            .collect();
        let mut carried = self.carried_values(&ids, &changes)?;
        let doc = &self.active()?.doc;
        carried.iter_mut().for_each(|v| agent::type_value(doc, &self.named(), &mut v.id));
        Ok(carried)
    }
    fn editor_state(&self) -> Value {
        let mut state = serde_json::to_value(self.session.editor_snapshot()).unwrap_or_else(|error| json!({"snapshotError":error.to_string()}));
        if let Some(state) = state.as_object_mut() {
            state.insert(OWNER.into(), json!(self.editor_owner));
        }
        state
    }

    /// Puts back a state [`KitDocument::editor_state`] answered. This document's own state is put
    /// back as it is (what a call deleted is left out). A state of another document, such as the
    /// session a file reread replaces, is refused, naming what it is, when its selection names
    /// an item, story or table this document lacks: no default is chosen in its place.
    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        // The SDK worker puts back the pre-receive state. The import has already carried
        // this exact selection and the tool interaction onto the new document.
        if self.before_live_receive.take().as_ref() == Some(saved) {
            return Ok(());
        }
        let mut saved = saved.clone();
        let owner = saved.as_object_mut().and_then(|state| state.remove(OWNER)).and_then(|owner| owner.as_u64());
        let snapshot: kition_layout_engine::EditorSnapshot =
            serde_json::from_value(saved).map_err(|error| format!("invalid editor snapshot: {error}"))?;
        if owner != Some(self.editor_owner)
            && let Some(reason) = snapshot.unresolved_in(&self.active()?.doc)
        {
            return Err(reason);
        }
        self.session.restore_editor(snapshot);
        Ok(())
    }

    /// A clean outside reread: imports only the file difference into this session's KDM state as
    /// one `import` transaction outside both undo histories, keeping object identities, the editor
    /// state and the blobs. Refused, with this session left as it was, when the editor state names
    /// something the file no longer has.
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        let after = fresh.active()?.doc.clone();
        if let Some(reason) = self.session.editor_unresolved_in(&after) {
            return Err(reason);
        }
        self.session.active_mut().ok_or_else(|| "no document is open".to_owned())?.reconcile_file(&after).map_err(engine_error)?;
        // What an earlier save left for `mark_saved` is not what the file holds now.
        if let Ok(mut saving) = self.saving.lock() {
            *saving = None;
        }
        if let Ok(state) = self.active() {
            place::history::remember(&state.doc);
        }
        Ok(true)
    }

    fn set_context(&mut self, context: &kition_kit::CallContext) -> Result<(), String> {
        if agent::face() && (!context.on.is_empty() || context.part.is_some() || context.time.is_some()) {
            return Err("invalid-params: a step names what it acts on in its command's own parameters (`ids`, `id`, `spread`, a story's `id` and `range`), not in `on` or `target`".to_owned());
        }
        if context.part.is_some() || context.time.is_some() {
            return Err("invalid-params: Layout has no current page or time; give a command's explicit spread/page parameters".to_owned());
        }
        if !self.session.context_available() {
            return Err("the editor is in a live gesture or data preview; finish it before an agent call".to_owned());
        }
        let params = addresses::resolve("select.set", &json!({"ids":context.on}), self.session.kdm().map(|kdm| kdm.kdm_state()))?;
        let ids: Vec<_> = params["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|value| {
                let id = value.as_u64().map(kition_layout_engine::doc::ItemId).ok_or_else(|| format!("invalid-params: {value} is not an item id"))?;
                self.active()?.doc.item(id).ok_or_else(|| format!("invalid-params: no item {value}"))?;
                Ok(id)
            })
            .collect::<Result<_, String>>()?;
        if !context.on.is_empty() {
            let state = self.session.active_mut().ok_or_else(|| "no document is open".to_owned())?;
            state.selection = kition_layout_engine::doc::Selection::items(ids);
        }
        Ok(())
    }
    /// What is wrong with the document (KHP A21): its live preflight, see [`check`].
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        let mut found = check::check(&self.session);
        if agent::face()
            && let Ok(state) = self.active()
        {
            agent::typed_diagnostics(&state.doc, &mut found);
        }
        found
    }

    /// Opens a `.klayout` file (its content: the document's identity and object ids travel with
    /// the file, its history stays with the host, rule M16b), or an IDML package (imported into a
    /// new KDM state, never written in place).
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let mut session = files::session();
        if kition_layout_kdm::is_klayout(bytes) {
            session.add_document(DocState::open_klayout(bytes, None).map_err(engine_error)?);
        } else if kition_layout_idml::is_idml(bytes) {
            let base64 = kition_layout_engine::cmd::base64_encode(bytes);
            session.execute("file.openBytes", &json!({ "name": name, "base64": base64 })).map_err(engine_error)?;
            session.version().map_err(engine_error)?;
            if let Some(state) = session.active_mut() {
                state.mark_saved();
            }
        } else {
            return Err("not-a-layout: neither a .klayout file nor an IDML package".to_owned());
        }
        let document = Self::from_session(session);
        if let Ok(state) = document.active() {
            place::history::remember(&state.doc);
        }
        Ok(document)
    }

    /// A new one-page layout of `width × height` points with half-inch margins.
    fn create(name: &str, width: u32, height: u32) -> Result<Self, String> {
        let mut session = files::session();
        let title = std::path::Path::new(name).file_stem().map_or_else(|| "Untitled".to_owned(), |stem| stem.to_string_lossy().into_owned());
        session
            .execute("file.new", &json!({ "width": width, "height": height, "pages": 1, "facingPages": false, "margins": 36, "title": title }))
            .map_err(engine_error)?;
        if let Some(state) = session.active_mut() {
            // A new document draws characters its fonts lack from fallback fonts, so text typed in
            // any script shows (upstream's `glyphFallback` preference; files that were saved with
            // it off keep it off).
            std::sync::Arc::make_mut(&mut state.doc).settings.glyph_fallback = true;
        }
        // The KDM state is made now, holding the new layout in its creating transaction.
        session.version().map_err(engine_error)?;
        if let Some(state) = session.active_mut() {
            state.mark_saved();
        }
        Ok(Self::from_session(session))
    }

    fn width(&self) -> u32 {
        self.bounds().width().round().max(1.0) as u32
    }

    fn height(&self) -> u32 {
        self.bounds().height().round().max(1.0) as u32
    }

    /// What is in the layout: its pages, their size and the items on them, those in a group among
    /// them (`empty` with none). Not the canvas: `width` and `height` add the pasteboard around the
    /// spreads and stack every spread.
    fn summary(&self) -> String {
        let Ok(state) = self.active() else { return "no document is open".to_owned() };
        let mut sizes: Vec<(f64, f64)> = Vec::new();
        for (_, _, page) in state.doc.pages() {
            let size = (page.width.round(), page.height.round());
            if !sizes.contains(&size) {
                sizes.push(size);
            }
        }
        let count = state.doc.page_count();
        let pages = format!("{count} page{}", if count == 1 { "" } else { "s" });
        let pages = match sizes.as_slice() {
            [] => pages,
            [(width, height)] => format!("{pages}, {width} × {height} pt"),
            [(width, height), others @ ..] => {
                format!("{pages}, {width} × {height} pt and {} more size{}", others.len(), if others.len() == 1 { "" } else { "s" })
            }
        };
        match state.doc.all_items().len() {
            0 => format!("{pages}, empty"),
            1 => format!("{pages}, 1 item"),
            items => format!("{pages}, {items} items"),
        }
    }

    fn revision(&self) -> u64 {
        self.active().map_or(0, |state| state.revision)
    }

    fn dirty(&self) -> bool {
        self.active().is_ok_and(DocState::is_dirty)
    }

    /// Above 1:1 the layout is drawn at the zoom, so type stays sharp; below, at 1:1 and reduced
    /// exactly, as the contract requires.
    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, MAX_RENDER_SIDE), height.clamp(1, MAX_RENDER_SIDE));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        if scale >= 1.0 {
            return self.draw(x, y, scale, width, height);
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let span_x = ((f64::from(width) / scale).ceil() as i32).max(1);
        let span_y = ((f64::from(height) / scale).ceil() as i32).max(1);
        self.render_area(x0, y0, x0.saturating_add(span_x), y0.saturating_add(span_y), width, height)
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let w = u32::try_from(x1.saturating_sub(x0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        let h = u32::try_from(y1.saturating_sub(y0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        let full = self.draw(f64::from(x0), f64::from(y0), 1.0, w, h)?;
        Ok(raster::render_area(Frame { rgba: &full, width: w, height: h }, 0, 0, w as i32, h as i32, width, height))
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.follow_fonts();
        // The agent's face (the headless kit): an offered command runs in its one form.
        if agent::face() && agent::catalog::is_kept(command) {
            return self.agent_execute(command, &params, None);
        }
        if kition_kit::comments::NAVIGATION.contains(&command) {
            let listed = self.session.execute("comment.list", &serde_json::json!({})).map_err(engine_error)?;
            return kition_kit::comments::navigate(command, &params, &listed).map_err(|error| error.to_string());
        }
        self.refuse_unknown(command, &params)?;
        if command == render::ID {
            return render::run(self, &params);
        }
        let params = addresses::resolve(command, &params, self.session.kdm().map(|kdm| kdm.kdm_state()))?;
        let answer = self.session.execute(command, &params).map_err(engine_error);
        if answer.is_ok()
            && let Ok(state) = self.active()
        {
            place::history::remember(&state.doc);
        }
        self.command_result(command, answer?)
    }

    fn font_families(&self) -> Vec<kition_kit::fonts::FontUse> {
        fonts::font_families(self)
    }

    fn command_fonts(&self, command: &str, params: &Value) -> Vec<kition_kit::fonts::FontUse> {
        fonts::command_fonts(command, params)
    }

    fn add_fonts(files: Vec<kition_kit::fonts::FontFile>) -> usize {
        fonts::add_fonts(files)
    }

    fn set_font_families(families: &[kition_kit::fonts::FontFamilyEntry]) {
        fonts::set_font_families(families);
    }

    fn package_resources(&self) -> Vec<String> {
        kition_kit::resources::paths(kition_kit::resources::FONTS, fonts::package_fonts(self))
    }

    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| fonts::add_package_font(file, bytes) > 0)
    }

    fn take_output(&mut self, id: &str, max: Option<usize>) -> Result<Vec<u8>, String> {
        self.outputs.take(id, max)
    }

    /// The layout as JSON: pages, spreads, items, stories, styles, selection, and whether undo and
    /// redo have a step.
    fn inspect(&self) -> Result<Value, String> {
        self.follow_fonts();
        let state = self.active()?;
        place::history::remember(&state.doc);
        let mut scratch = files::session();
        // The scratch session reads the compositions the session already has (the copy holds the
        // same story, style and item allocations, which the cache keys on): with a cache of its
        // own it composed every story again on every inspect, which the editor asks for after
        // every command (typing in a long threaded story).
        scratch.cache = self.session.cache.clone();
        let mut copy = DocState::new((*state.doc).clone(), None);
        copy.selection = state.selection.clone();
        // The active layer is editor state too: new objects go on it (the Layers panel marks it).
        copy.active_layer = state.active_layer;
        scratch.add_document(copy);
        let mut inspected = scratch.execute("file.inspect", &json!({})).map_err(engine_error)?;
        // What the Properties panel and the status bar read back.
        readback::extend(&mut inspected, &state.doc, &scratch);
        // Editing parents, the canvas shows the parent spreads: `spreads` lists them (pages named
        // for their parent, their objects), as `canvas.spreads` places them.
        if state.editing_parents {
            let parents = parent_spreads(&state.doc)?;
            if let Some(object) = inspected.as_object_mut() {
                object.insert("spreads".into(), parents);
                object.insert("editingParents".into(), Value::Bool(true));
            }
        }
        let origin = self.origin();
        let layout = self.session.layout();
        let spreads: Vec<Value> = layout
            .slots
            .iter()
            .filter_map(|slot| {
                let spread = state.doc.spread(slot.spread)?;
                let placed = slot.xf.transform_rect_bbox(spread.bounds());
                // The ruler guides the editor's hands take: those shown and unlocked, each with its
                // page, its index on the page and its place (spread points).
                let guides: Vec<Value> = spread
                    .pages
                    .iter()
                    .enumerate()
                    .flat_map(|(page, p)| p.guides.iter().enumerate().map(move |(index, guide)| (page, index, guide)))
                    .filter(|(_, _, guide)| guide.editable_in(&state.doc))
                    .map(|(page, index, guide)| json!({ "page": page, "index": index, "orientation": guide.orientation, "position": guide.position, "spread": guide.spread }))
                    .collect();
                Some(json!({ "x": placed.x0 - origin.x, "y": placed.y0 - origin.y, "width": placed.width(), "height": placed.height(), "pages": spread.pages.len(), "guides": guides }))
            })
            .collect();
        if let Some(object) = inspected.as_object_mut() {
            object.insert("canUndo".into(), Value::Bool(state.can_undo()));
            object.insert("canRedo".into(), Value::Bool(state.can_redo()));
            object.insert("canvas".into(), json!({ "spreads": spreads }));
            object.insert("tool".into(), Value::String(self.session.tool_id().to_owned()));
            // A frame's graphic selected rather than the frame, the key object for Align, and the
            // graphics in the place cursor (the first is placed next).
            object.insert("selectionContent".into(), Value::Bool(state.selection.content));
            object.insert("keyObject".into(), state.selection.key.map_or(Value::Null, |key| json!(key.0)));
            let queue: Vec<Value> = self
                .session
                .place_queue()
                .into_iter()
                .map(|(asset, (width, height))| {
                    let name = state.doc.assets.get(&asset).map(|a| a.name.clone()).unwrap_or_default();
                    json!({ "asset": asset.0, "name": name, "width": width, "height": height })
                })
                .collect();
            object.insert("placeQueue".into(), Value::Array(queue));
        }
        if agent::face() {
            return self.agent_read(&inspected);
        }
        Ok(inspected)
    }

    /// The layout as an agent reads it through the person's editor (`ai/inspect`): the agent's
    /// face, typed ids and the values in their one form, as the headless kit serves it.
    fn agent_inspect(&self) -> Result<Value, String> {
        let inspected = self.inspect()?;
        if agent::face() {
            return Ok(inspected);
        }
        self.agent_read(&inspected)
    }

    /// The commands an agent is offered through the person's editor (`ai/commands`): the agent's
    /// face, each command in its one form ([`agent::catalog`]), and only what the kit's own check
    /// lets an agent reach ([`agent::catalog::allowed`]), never the editor's own.
    fn agent_commands(&self) -> Vec<KitCommand> {
        let mut commands = self.editor_commands();
        agent::agent_commands(&mut commands);
        commands.retain(|command| agent::catalog::allowed(&command.id));
        commands
    }

    /// The preflight as an agent reads it through the person's editor (`document/check`): each
    /// object by its typed id and each fix in the offered commands' form, as the headless kit
    /// answers it.
    fn agent_check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        let mut found = check::check(&self.session);
        if let Ok(state) = self.active() {
            agent::typed_diagnostics(&state.doc, &mut found);
        }
        found
    }

    /// The commands, as the agent's face offers them when this process serves agents.
    fn commands(&self) -> Vec<KitCommand> {
        let mut commands = self.editor_commands();
        if agent::face() {
            agent::agent_commands(&mut commands);
        }
        commands
    }

    /// The commands that cannot run now, without building the full list and its schemas: what
    /// Kition asks after every change for menu and shortcut states.
    fn disabled_commands(&self) -> Vec<String> {
        kition_layout_engine::cmd::command_specs()
            .iter()
            .filter(|spec| (spec.enabled)(&self.session).is_err())
            .map(|spec| spec.id.to_owned())
            .collect()
    }

    /// The layout as a `.klayout` file: the document's content (no history, rule M16b) and the
    /// images' blobs its state references, the same bytes while the document stays at the version
    /// saved; or as an IDML package when `name` says so.
    ///
    /// The content is the KDM state's (`content.json`, kition-sdk data model 7.4): it depends on the
    /// state alone, so an unchanged layout saves to the same bytes
    /// (`kition_layout_kdm::file::save_file`).
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        let state = self.active()?;
        if name.is_some_and(|name| name.to_ascii_lowercase().ends_with(".idml")) {
            return Ok(kition_layout_idml::export_idml(&state.doc));
        }
        let kdm = state.kdm().ok_or_else(|| "the layout has no KDM state".to_owned())?;
        let saved = kition_layout_kdm::save_file(kdm, state.file_base()).map_err(engine_error)?;
        if let Ok(mut saving) = self.saving.lock() {
            *saving = Some(saved.base);
        }
        Ok(saved.bytes)
    }

    /// A `.klayout` as a new document (`KitTemplates 1.0` TI1): its KDM state copied under a new
    /// id with no history, through the container functions the headless executable's
    /// `file.identity` and `file.fork` use, so a page forks as headless does. An IDML package
    /// holds no KDM state and comes back as it was.
    fn fork_file(bytes: &[u8], _format: &str) -> Result<Vec<u8>, String> {
        kition_kit::session::fork_embedded(
            bytes,
            kition_layout_kdm::schema(),
            kition_layout_kdm::file::embedded_kdm_state,
            kition_layout_kdm::file::replace_kdm_state,
        )
    }

    /// A layout made from a template (`KitTemplates 1.0` TI5): a `.klayout` keeps its comment
    /// threads in its KDM state, so they are left out unless the caller keeps them. The file has
    /// no template format, no times, no revision and no properties: everything else stays.
    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            kition_layout_kdm::schema(),
            kition_layout_kdm::file::embedded_kdm_state,
            kition_layout_kdm::file::replace_kdm_state,
        )
    }

    /// Records the last save as what the file holds (no edit: the state, the revision and the undo
    /// histories stay as they are).
    fn mark_saved(&mut self) {
        let saving = self.saving.get_mut().ok().and_then(Option::take);
        if let Some(state) = self.session.active_mut() {
            match saving {
                Some(base) => state.saved_as(base),
                None => state.mark_saved(),
            }
        }
    }
}

impl KitTools for LayoutDocument {
    fn tools(&self) -> Vec<ToolInfo> {
        kition_layout_tools::catalog::TOOL_GROUPS
            .iter()
            .filter(|tools| !tools.is_empty())
            .enumerate()
            .flat_map(|(group, tools)| {
                tools.iter().map(move |tool| ToolInfo {
                    id: tool.id.to_owned(),
                    label: tool.label.to_owned(),
                    shortcut: tool.shortcut.map(str::to_owned),
                    icon: tool.icon.to_owned(),
                    group,
                })
            })
            .collect()
    }

    fn tool(&self) -> String {
        self.session.tool_id().to_owned()
    }

    fn select_tool(&mut self, id: &str, zoom: f64) -> Result<ToolResponse, String> {
        self.start_event();
        // A tool a command started (the loaded text or place cursor, off the rail) stays as it is
        // when the editor confirms the engine's switch to it.
        if id == self.session.tool_id() {
            return Ok(self.respond(self.session.tool_id(), None, Mods::default(), zoom));
        }
        if kition_layout_tools::catalog::tool_info(id).is_none() {
            return Err(format!("no tool {id}"));
        }
        self.session.set_tool(id);
        let tool = self.session.tool_id();
        Ok(self.respond(tool, None, Mods::default(), zoom))
    }

    fn pointer(&mut self, event: &ToolPointer) -> Result<ToolResponse, String> {
        self.start_event();
        let at = self.to_canvas(event.x, event.y);
        let kind = match event.action {
            PointerAction::Down => PointerKind::Down,
            PointerAction::Drag => PointerKind::Drag,
            PointerAction::Up => PointerKind::Up,
            PointerAction::Move => PointerKind::Move,
            PointerAction::DoubleClick => PointerKind::DoubleClick,
        };
        self.hover = (event.action == PointerAction::Move).then_some(at);
        let before = self.session.tool_id();
        let mods = mods_in(event.mods);
        // A press takes the count the editor gave for it (one when it gave none).
        let clicks = if kind == PointerKind::Down { std::mem::replace(&mut self.clicks, 1) } else { 1 };
        let ev = PointerEvent::new(kind, at.x, at.y).with_mods(mods).with_clicks(clicks);
        self.session.pointer(&ev, self.view(event.zoom)).map_err(engine_error)?;
        Ok(self.respond(before, Some(at), mods, event.zoom))
    }

    fn key(&mut self, key: &str, mods: ToolMods, zoom: f64) -> Result<ToolResponse, String> {
        self.start_event();
        let before = self.session.tool_id();
        if let Some(engine_key) = key_in(key) {
            let view = self.view(zoom);
            self.session.tool_key(engine_key, mods_in(mods), view).map_err(engine_error)?;
        }
        Ok(self.respond(before, None, Mods::default(), zoom))
    }

    /// Typed text goes into the story at the caret, as the Type tool does.
    fn text(&mut self, text: &str, zoom: f64) -> Result<ToolResponse, String> {
        self.start_event();
        let before = self.session.tool_id();
        if self.session.wants_text() {
            // Typing joins one undo step per word (the editor ends it at a pause: `endTyping`).
            self.session.type_text(text).map_err(engine_error)?;
        }
        Ok(self.respond(before, None, Mods::default(), zoom))
    }

    fn state(&mut self, x: f64, y: f64, mods: ToolMods, zoom: f64) -> ToolResponse {
        self.event_start = None;
        let at = self.to_canvas(x, y);
        let before = self.session.tool_id();
        self.respond(before, Some(at), mods_in(mods), zoom)
    }

    /// The area the last event changed: a typed key repaints the lines it changed, not the whole
    /// view, so the change reaches the screen sooner.
    fn take_damage(&mut self) -> Option<kition_kit::tools::ToolDamage> {
        self.event_damage().map(|area| kition_kit::tools::ToolDamage { x0: area.x0, y0: area.y0, x1: area.x1, y1: area.y1 })
    }
}

kition_kit::export_kit_document!(LayoutDocument as "LayoutDocument");
kition_kit::export_comment_members!(__kition_kit_export::WebDocument as "LayoutDocument");

impl LayoutDocument {
    /// Adds a font file's faces (TTF, OTF, TTC) the person chose (a system font, a file), so the
    /// family can be set; text already set in it is laid out again. Returns the faces added.
    /// Editor state: the document and its history do not change (the font is not embedded).
    pub fn add_font_file(&mut self, bytes: &[u8]) -> usize {
        let added = FontDb::global().add_font(bytes.to_vec());
        self.follow_fonts();
        added
    }

    /// How many presses in a row the next pointer press completes (2 to 255; the editor counts
    /// presses close in time and place). Editor state, used once.
    pub fn set_click_count(&mut self, count: u32) {
        self.clicks = u8::try_from(count.clamp(1, 255)).unwrap_or(1);
    }

    /// An input method's marked text at the caret, shown in place and underlined (empty clears
    /// it); `active` is the clause being converted, in characters of `text`. No undo step: the
    /// committed text arrives as typed text (`toolText`), which takes the marked text's place.
    pub fn ime_preedit(&mut self, text: &str, active: Option<std::ops::Range<usize>>) -> Result<(), String> {
        self.session.ime_preedit(text, active).map_err(engine_error)
    }

    /// Takes the marked text away (a composition that ended or was cancelled); false when none
    /// was showing.
    pub fn ime_cancel(&mut self) -> bool {
        self.session.ime_cancel()
    }

    /// Where the input method's candidate window goes, in document pixels: the caret line
    /// `[x0, y0, x1, y1]` (top to bottom), or None when nothing takes typed text.
    pub fn ime_caret(&mut self, zoom: f64) -> Option<[f64; 4]> {
        let view = self.view(zoom);
        let origin = self.origin();
        let (a, b) = self.session.ime_caret(view)?;
        let out = [a.x - origin.x, a.y - origin.y, b.x - origin.x, b.y - origin.y];
        out.iter().all(|v| v.is_finite()).then_some(out)
    }

    /// Ends the typing in progress: the next text typed (`toolText`) is a new undo step.
    pub fn end_typing(&mut self) {
        self.session.end_typing();
    }

    /// The arrow keys in the place cursor with several graphics loaded: the next (`forward`) or
    /// the previous one comes to the front. Editor state; answers how many are loaded.
    pub fn place_cycle(&mut self, forward: bool) -> usize {
        self.session.place_cycle(forward)
    }

    /// Escape in the place cursor: the graphic in front is put down unplaced, the next comes to
    /// the front (none left: the Selection tool). Answers how many are left.
    pub fn place_skip(&mut self) -> usize {
        self.session.place_skip()
    }

    /// A placed graphic's bytes as the document holds them (the Links panel's Unembed writes them
    /// to a file through the host first), or None when there is no such graphic.
    pub fn asset_bytes(&self, asset: u64) -> Option<Vec<u8>> {
        let state = self.active().ok()?;
        state.doc.assets.get(&kition_layout_doc::AssetId(asset)).map(|a| a.data.as_ref().clone())
    }

    /// Several commands as one undo step named `label` (`steps`: a JSON array of `[command,
    /// params]`), for an editor action the engine spells as more than one command (Swap Fill and
    /// Stroke). Each command is checked as `execute` checks it; one failing leaves the document
    /// as it was.
    pub fn run_steps(&mut self, label: &str, steps: &str) -> Result<Value, String> {
        let list: Vec<(String, Value)> =
            serde_json::from_str(steps).map_err(|error| format!("steps are a JSON array of [command, params]: {error}"))?;
        if list.len() > 64 {
            return Err("at most 64 steps".into());
        }
        let mut resolved = Vec::with_capacity(list.len());
        for (command, params) in list {
            self.refuse_unknown(&command, &params)?;
            let params = addresses::resolve(&command, &params, self.session.kdm().map(|kdm| kdm.kdm_state()))?;
            resolved.push((command, params));
        }
        let answers = self.session.execute_steps(label, &resolved).map_err(engine_error)?;
        if let Ok(state) = self.active() {
            place::history::remember(&state.doc);
        }
        Ok(Value::Array(answers))
    }

    /// The editor's view options (`view::ViewOptions`, a JSON object): what the canvas shows over
    /// the pages, the screen mode, what drags snap to and the ruler unit. Editor state: the
    /// document, its file and its history do not change.
    pub fn set_view(&mut self, json: &str) -> Result<(), String> {
        self.view = ViewOptions::parse(json)?;
        Ok(())
    }

    /// A dialog's live preview of `command` with `params` (JSON): shown on the document as it was
    /// when the preview began, replacing the last; no history step until `commit_preview`.
    pub fn preview_command(&mut self, command: &str, params: &str) -> Result<(), String> {
        let params = kition_kit::parse_params(params)?;
        self.refuse_unknown(command, &params)?;
        let params = addresses::resolve(command, &params, self.session.kdm().map(|kdm| kdm.kdm_state()))?;
        self.session.preview_command(command, &params).map_err(engine_error)
    }

    /// A dialog's live preview of several commands (`steps`: a JSON array of `[command, params]`),
    /// kept as one history step named `label` (the Effects dialog).
    pub fn preview_steps(&mut self, label: &str, steps: &str) -> Result<(), String> {
        let list: Vec<(String, Value)> =
            serde_json::from_str(steps).map_err(|error| format!("steps are a JSON array of [command, params]: {error}"))?;
        if list.len() > 64 {
            return Err("at most 64 steps".into());
        }
        let mut resolved = Vec::with_capacity(list.len());
        for (command, params) in list {
            self.refuse_unknown(&command, &params)?;
            let params = addresses::resolve(&command, &params, self.session.kdm().map(|kdm| kdm.kdm_state()))?;
            resolved.push((command, params));
        }
        self.session.preview_steps(label, &resolved).map_err(engine_error)
    }

    /// Keeps the dialog's preview as one history step; false when none was showing.
    pub fn commit_preview(&mut self) -> Result<bool, String> {
        let kept = self.session.commit_preview().map_err(engine_error)?;
        if kept && let Ok(state) = self.active() {
            place::history::remember(&state.doc);
        }
        Ok(kept)
    }

    /// Takes the dialog's preview back, leaving no undo or redo step; false when none was showing.
    pub fn cancel_preview(&mut self) -> bool {
        self.session.cancel_preview()
    }

    /// The canvas around the spreads in `#rrggbb` (the editor's canvas color).
    pub fn set_backdrop(&mut self, color: &str) -> Result<(), String> {
        let hex = color.trim().trim_start_matches('#');
        let channel = |at: usize| hex.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok());
        match (hex.len(), channel(0), channel(2), channel(4)) {
            (6, Some(r), Some(g), Some(b)) => {
                self.pasteboard = [r, g, b, 255];
                Ok(())
            }
            _ => Err(format!("{color} is not a #rrggbb color")),
        }
    }
}

/// Layout's own additions to the exported class, for its embedded editor.
#[cfg(target_arch = "wasm32")]
pub mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    /// An origin in the KDM's commit form, the JSON array `[kind, principal, label]`.
    fn origin_of(origin: &str) -> Result<kition_kit::kdm::Origin, JsError> {
        kition_kit::kdm::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))
    }

    #[wasm_bindgen(js_class = "LayoutDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// Geometry and durable identities for local presence and leases.
        #[wasm_bindgen(js_name = collaborationScene)]
        pub fn collaboration_scene(&self) -> Result<String, JsError> {
            self.0.collaboration_scene().map(|s| s.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = collaborationText)]
        pub fn collaboration_text(&self, target: &str) -> Result<String, JsError> {
            let target = serde_json::from_str(target).map_err(|e| error(e.to_string()))?;
            Ok(self.0.collaboration_text(&target).to_string())
        }

        /// The selected text as the parts of a comment anchor (`LayoutDocument::comment_selection`).
        #[wasm_bindgen(js_name = commentSelection)]
        pub fn comment_selection(&self) -> Result<String, JsError> {
            self.0.comment_selection().map(|s| s.to_string()).map_err(error)
        }

        /// Where a thread on text is set now, as rectangles in document pixels (`LayoutDocument::comment_rects`).
        #[wasm_bindgen(js_name = commentRects)]
        pub fn comment_rects(&self, anchor: &str) -> Result<String, JsError> {
            let anchor = serde_json::from_str(anchor).map_err(|e| error(e.to_string()))?;
            Ok(self.0.comment_rects(&anchor).to_string())
        }

        /// Where every thread on text is set now (`LayoutDocument::comment_marks`).
        #[wasm_bindgen(js_name = commentMarks)]
        pub fn comment_marks(&self) -> String {
            self.0.comment_marks().to_string()
        }

        /// The story text under a document point, for selecting text without an editing tool (a
        /// person who may only comment): `{ story, offset }` (a UTF-8 byte offset, as `text.select`
        /// takes it), or null off a story's text (a table cell, a footnote, no text frame).
        #[wasm_bindgen(js_name = textAt)]
        pub fn text_at(&mut self, x: f64, y: f64, zoom: f64) -> Option<String> {
            let at = self.0.to_canvas(x, y);
            let view = self.0.view(zoom);
            let (story, offset, cell) = self.0.session.text_hit(at, view)?;
            cell.is_none().then(|| serde_json::json!({"story": story.0, "offset": offset}).to_string())
        }

        /// Uses the same document hit test as the active tool.
        #[wasm_bindgen(js_name = collaborationHit)]
        pub fn collaboration_hit(&mut self, x: f64, y: f64, zoom: f64) -> Option<String> {
            let at = self.0.to_canvas(x, y);
            let view = self.0.view(zoom);
            let hit = self.0.session.tool_hit(at, view)?;
            self.0.session.kdm()?.model().ids().item(hit).map(|id| id.as_str().to_owned())
        }

        /// The leases an edit needs, planned by a trial run (`crate::live`): `request` is JSON
        /// `{command, params}` or `{steps}`, with an agent's `state` or `on`; answers a JSON array
        /// of scope strings.
        #[wasm_bindgen(js_name = collaborationScopes)]
        pub fn collaboration_scopes(&self, request: &str) -> Result<String, JsError> {
            let request = serde_json::from_str(request).map_err(|e| error(e.to_string()))?;
            self.0.collaboration_scopes(&request).map(|scopes| serde_json::Value::from(scopes).to_string()).map_err(error)
        }

        /// Resolve script syntax with the engine parser before requesting its edit leases.
        #[wasm_bindgen(js_name = collaborationSteps)]
        pub fn collaboration_steps(&self, text: &str) -> Result<String, JsError> {
            let steps = kition_layout_engine::script::parse(text).map_err(error)?;
            Ok(serde_json::Value::Array(steps.into_iter().map(|step| serde_json::json!([step.command, step.params])).collect()).to_string())
        }

        /// The canvas around the spreads in `#rrggbb` (the editor's canvas color).
        #[wasm_bindgen(js_name = setBackdrop)]
        pub fn set_backdrop(&mut self, color: &str) -> Result<(), JsError> {
            self.0.set_backdrop(color).map_err(error)
        }

        // Engine contract 2 (`crate::collab`): shapes mirror `kition-sdk`'s `session::web`.

        pub fn version(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.version().map_err(error)
        }

        #[wasm_bindgen(js_name = exportChanges)]
        pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.export_changes(since).map_err(error)
        }

        #[wasm_bindgen(js_name = importChanges)]
        pub fn import_changes(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            self.0.import_changes(bytes).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        pub fn snapshot(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.snapshot().map_err(error)
        }

        pub fn undo(&mut self) -> Result<String, JsError> {
            self.0.undo().map(|(done, damage)| serde_json::json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        pub fn redo(&mut self) -> Result<String, JsError> {
            self.0.redo().map(|(done, damage)| serde_json::json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        /// The editor's view options as JSON (see `view::ViewOptions`); the editor repaints after.
        #[wasm_bindgen(js_name = setView)]
        pub fn set_view(&mut self, json: &str) -> Result<(), JsError> {
            self.0.set_view(json).map_err(error)
        }

        /// A dialog's live preview of `command` with `params` (JSON text).
        #[wasm_bindgen(js_name = previewCommand)]
        pub fn preview_command(&mut self, command: &str, params: &str) -> Result<(), JsError> {
            self.0.preview_command(command, params).map_err(error)
        }

        /// A dialog's live preview of several commands as one step (JSON `[[command, params], …]`).
        #[wasm_bindgen(js_name = previewSteps)]
        pub fn preview_steps(&mut self, label: &str, steps: &str) -> Result<(), JsError> {
            self.0.preview_steps(label, steps).map_err(error)
        }

        /// Keeps the dialog's preview as one history step.
        #[wasm_bindgen(js_name = commitPreview)]
        pub fn commit_preview(&mut self) -> Result<bool, JsError> {
            self.0.commit_preview().map_err(error)
        }

        /// Takes the dialog's preview back (no undo or redo step).
        #[wasm_bindgen(js_name = cancelPreview)]
        pub fn cancel_preview(&mut self) -> bool {
            self.0.cancel_preview()
        }

        /// The layout as a `.klayout` file, whatever the open file is (an IDML package opened
        /// read-only and saved as a Kition layout, Y8).
        #[wasm_bindgen(js_name = klayoutBytes)]
        pub fn klayout_bytes(&self) -> Result<Vec<u8>, JsError> {
            self.0.as_layout_file().map_err(error)
        }

        /// Drops the gesture under way: no undo step, the document as before its press.
        #[wasm_bindgen(js_name = cancelGesture)]
        pub fn cancel_gesture(&mut self) {
            self.0.session.cancel_gesture();
        }

        /// How many presses in a row the next pointer press completes (a triple click: 3).
        #[wasm_bindgen(js_name = setClickCount)]
        pub fn set_click_count(&mut self, count: u32) {
            self.0.set_click_count(count);
        }

        /// An input method's marked text at the caret (empty clears it); `start` and `end` are the
        /// clause being converted in characters of `text` (negative: none).
        #[wasm_bindgen(js_name = imePreedit)]
        pub fn ime_preedit(&mut self, text: &str, start: i32, end: i32) -> Result<(), JsError> {
            let active = match (usize::try_from(start), usize::try_from(end)) {
                (Ok(a), Ok(b)) => Some(a..b),
                _ => None,
            };
            self.0.ime_preedit(text, active).map_err(error)
        }

        /// Takes an input method's marked text away (no undo or redo step).
        #[wasm_bindgen(js_name = imeCancel)]
        pub fn ime_cancel(&mut self) -> bool {
            self.0.ime_cancel()
        }

        /// The caret line for the input method's candidate window, `[x0, y0, x1, y1]` in document
        /// pixels as JSON, or `null`.
        #[wasm_bindgen(js_name = imeCaret)]
        pub fn ime_caret(&mut self, zoom: f64) -> String {
            self.0.ime_caret(zoom).map_or_else(|| "null".to_owned(), |c| serde_json::json!(c).to_string())
        }

        /// Ends the typing in progress, so the next text typed is a new undo step: the editor
        /// calls it when the person pauses.
        #[wasm_bindgen(js_name = endTyping)]
        pub fn end_typing(&mut self) {
            self.0.end_typing();
        }

        /// The place cursor's arrow keys: brings the next (or previous) loaded graphic to the
        /// front; answers how many are loaded.
        #[wasm_bindgen(js_name = placeCycle)]
        pub fn place_cycle(&mut self, forward: bool) -> u32 {
            u32::try_from(self.0.place_cycle(forward)).unwrap_or(u32::MAX)
        }

        /// Escape in the place cursor: drops the graphic in front; answers how many are left.
        #[wasm_bindgen(js_name = placeSkip)]
        pub fn place_skip(&mut self) -> u32 {
            u32::try_from(self.0.place_skip()).unwrap_or(u32::MAX)
        }

        #[wasm_bindgen(js_name = mediaOpen)]
        pub fn media_open(&mut self, asset: f64) -> Result<String, JsError> {
            self.0.media_open(asset as u64).map(|meta| meta.to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = mediaFrame)]
        pub fn media_frame(&mut self, asset: f64, time: f64) -> Result<Vec<u8>, JsError> {
            self.0.media_frame(asset as u64, time).map_err(error)
        }

        #[wasm_bindgen(js_name = mediaAudio)]
        pub fn media_audio(&mut self, asset: f64) -> Vec<u8> {
            self.0.media_audio(asset as u64)
        }

        #[wasm_bindgen(js_name = mediaClose)]
        pub fn media_close(&mut self, asset: f64) {
            self.0.media_close(asset as u64);
        }

        /// A placed graphic's bytes (empty when there is none), for the Links panel's Unembed.
        #[wasm_bindgen(js_name = assetBytes)]
        pub fn asset_bytes(&self, asset: f64) -> Vec<u8> {
            if !(asset.is_finite() && asset >= 0.0) {
                return Vec::new();
            }
            self.0.asset_bytes(asset as u64).unwrap_or_default()
        }

        /// Several commands as one undo step: `steps` is a JSON array of `[command, params]`;
        /// answers the commands' answers as a JSON array.
        #[wasm_bindgen(js_name = runSteps)]
        pub fn run_steps(&mut self, label: &str, steps: &str) -> Result<String, JsError> {
            self.0.run_steps(label, steps).map(|answers| answers.to_string()).map_err(error)
        }

        /// Adds a font file's faces the person chose (a system font, a file) and lays out the
        /// text set in it again; returns how many faces it added.
        #[wasm_bindgen(js_name = addFontFile)]
        pub fn add_font_file(&mut self, bytes: &[u8]) -> u32 {
            u32::try_from(self.0.add_font_file(bytes)).unwrap_or(u32::MAX)
        }

        #[wasm_bindgen(js_name = canUndo)]
        pub fn can_undo(&self) -> bool {
            self.0.can_undo()
        }

        #[wasm_bindgen(js_name = canRedo)]
        pub fn can_redo(&self) -> bool {
            self.0.can_redo()
        }

        /// `origin` is the KDM's commit form, the JSON array `[kind, principal, label]`; `published`
        /// says the parameters are in the form the kit's tools list (a host's step from the tools).
        #[wasm_bindgen(js_name = executeAs)]
        pub fn execute_as(&mut self, command: &str, params: &str, origin: &str, published: Option<bool>) -> Result<String, JsError> {
            let params = kition_kit::parse_params(params).map_err(error)?;
            let origin = origin_of(origin)?;
            kition_kit::dispatch::in_page(origin.kind, published.unwrap_or(false), || self.0.execute_as(command, params, &origin))
                .map(|value| value.to_string())
                .map_err(error)
        }

        /// A draft's changes taken in as one undo step, recorded with `origin` (`[kind, principal,
        /// label]`): `{"damage", "summary"}`. A refusal fails with the KDM's message.
        #[wasm_bindgen(js_name = mergeChanges)]
        pub fn merge_changes(&mut self, changes: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.merge_changes(changes, &origin).map(|answer| answer.to_string()).map_err(error)
        }

        /// What merging a draft's changes would change now, as `StateDiff` JSON; changes nothing.
        #[wasm_bindgen(js_name = compareChanges)]
        pub fn compare_changes(&self, changes: &[u8]) -> Result<String, JsError> {
            self.0.compare_changes(changes).map(|answer| answer.to_string()).map_err(error)
        }

        /// Writes the state a snapshot holds over the layout as one change of `origin`; answers
        /// the damage JSON.
        #[wasm_bindgen(js_name = restoreState)]
        pub fn restore_state(&mut self, snapshot: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.restore_state(snapshot, &origin).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        /// An agent's reply (JSON text) with its object ids named as the tool interface names them.
        #[wasm_bindgen(js_name = modelReply)]
        pub fn model_reply(&self, value: &str) -> Result<String, JsError> {
            self.0.model_reply(value).map_err(error)
        }

        /// What changed since the version `since` (a receipt): `{"changes": StateDiff}`, or
        /// `{"changes": null, "unavailable"}` when the KDM state's log does not hold it.
        #[wasm_bindgen(js_name = changesSince)]
        pub fn changes_since(&self, since: &[u8]) -> String {
            self.0.changes_since(since).to_string()
        }

        /// `model/describe` as JSON text.
        #[wasm_bindgen(js_name = modelDescribe)]
        pub fn model_describe(&mut self) -> Result<String, JsError> {
            self.0.model_describe().map(|answer| answer.to_string()).map_err(error)
        }

        /// `model/batch`: the request and the answer as JSON text; a failure's message is the
        /// error's JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelBatch)]
        pub fn model_batch(&mut self, request: &str) -> Result<String, JsError> {
            let request: serde_json::Value = serde_json::from_str(request).map_err(|parse| {
                error(serde_json::json!({ "code": "invalid-op", "index": null, "message": format!("the batch is not JSON: {parse}") }).to_string())
            })?;
            self.0.model_batch(&request).map(|answer| answer.to_string()).map_err(error)
        }

        /// The blobs another KDM state needs: an empty bundle (the host keeps the placed files).
        pub fn blobs(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.blobs().map_err(error)
        }

        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), JsError> {
            self.0.add_blobs(bytes).map_err(error)
        }

        /// The blobs for the changes since `since`: an empty bundle, as `blobs`.
        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.blobs_since(since).map_err(error)
        }

        /// The references (`kition-asset:<sha256>`) of placed files whose bytes the engine lacks,
        /// as a JSON array: the editor asks the host for them (`getAsset`) and hands them back.
        #[wasm_bindgen(js_name = wantedAssets)]
        pub fn wanted_assets(&self) -> String {
            serde_json::Value::from(self.0.wanted_assets()).to_string()
        }

        /// Hands the engine the bytes the host keeps for `reference` (not an edit).
        #[wasm_bindgen(js_name = addAsset)]
        pub fn add_asset(&mut self, reference: &str, bytes: &[u8]) -> Result<bool, JsError> {
            self.0.add_asset(reference, bytes).map_err(error)
        }

        /// `[[reference, mime], …]` of the placed files whose bytes the engine has (JSON).
        #[wasm_bindgen(js_name = heldAssets)]
        pub fn held_assets(&mut self) -> Result<String, JsError> {
            self.0.held_assets().map(|held| serde_json::json!(held).to_string()).map_err(error)
        }

        /// The bytes the engine has for `reference` (empty when it has none).
        #[wasm_bindgen(js_name = assetBytesOf)]
        pub fn asset_bytes_of(&mut self, reference: &str) -> Result<Vec<u8>, JsError> {
            self.0.asset_bytes_of(reference).map(Option::unwrap_or_default).map_err(error)
        }

        #[wasm_bindgen(js_name = kdmResets)]
        pub fn kdm_resets(&self) -> u32 {
            self.0.kdm_resets()
        }

        #[wasm_bindgen(js_name = schemaVersion)]
        pub fn schema_version(&self) -> u32 {
            self.0.schema_version()
        }

        #[wasm_bindgen(js_name = authorSchemaVersion)]
        pub fn author_schema_version(&self) -> Option<u32> {
            self.0.author_schema_version()
        }

        /// Opens a file with the KDM state a host stored for it: a `.klayout` file of the same
        /// document is taken into the stored KDM state, and empty `bytes` open the KDM state alone.
        /// `fileUnchanged`: the file is as it was when the KDM state was stored, so the KDM state's
        /// comments (a commenter's among them) stay.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            crate::LayoutDocument::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, file_unchanged == Some(true)).map(Self).map_err(error)
        }

        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            self.0.has_kdm_state()
        }

        /// The KDM state's own document id, for the Kit UI protocol's `kdm_state/info`.
        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> Option<String> {
            self.0.doc_id()
        }
    }
}
kition_kit::export_kit_tools!(LayoutDocument as "LayoutDocument");

#[cfg(test)]
mod tests {
    use super::*;
    use kition_kit::testing::check_contract;
    use kition_kit::tools::PointerButton;

    /// A Letter page with a red rectangle near its top-left.
    fn fixture() -> Vec<u8> {
        let mut doc = LayoutDocument::create("Flyer.klayout", 612, 792).unwrap();
        doc.execute("swatch.add", json!({ "name": "Red", "color": { "rgb": "#FF0000" } })).unwrap();
        let frame = doc.execute("frame.add", json!({ "frame": {"x": 72, "y": 72, "width": 144, "height": 72}, "content": "unassigned" })).unwrap();
        doc.execute("object.fill", json!({ "swatch": "Red", "ids": [frame["id"]] })).unwrap();
        doc.save(None).unwrap()
    }

    /// A long story threaded through a frame on each of many pages (Smart Text Reflow adds them),
    /// with the Type tool's caret at its start: a 22-page story.
    fn long_threaded_story() -> (LayoutDocument, u64) {
        let mut doc = LayoutDocument::create("Long.klayout", 612, 792).unwrap();
        let frame =
            doc.execute("frame.add", json!({ "frame": {"x": 36, "y": 36, "width": 540, "height": 720}, "content": "text", "caret": false })).unwrap();
        let (id, story) = (frame["id"].as_u64().unwrap(), frame["story"].as_u64().unwrap());
        doc.execute("select.set", json!({ "ids": [id] })).unwrap();
        doc.execute("object.primaryTextFrame", json!({ "ids": [id], "on": true })).unwrap();
        let para = "The aurora is a natural light display in the sky, seen mostly in high-latitude regions. It forms when the solar wind disturbs the magnetosphere and charged particles fall into the upper atmosphere. ";
        let text: Vec<String> = (1..=160).map(|i| format!("{i}. {para}{para}")).collect();
        doc.execute("text.select", json!({ "story": story, "anchor": 0, "focus": 0 })).unwrap();
        doc.execute("text.insert", json!({ "text": text.join("\n") })).unwrap();
        doc.execute("text.select", json!({ "story": story, "anchor": 0, "focus": 0 })).unwrap();
        doc.select_tool("type", 1.0).unwrap();
        (doc, story)
    }

    /// A typed character composes the story once. The editor inspects the layout after every
    /// command, its panels' queries included; each inspect composed every story again in a
    /// scratch session with a cache of its own, so 200 characters typed at the start of a 22-page
    /// story arrived 179 s late.
    #[test]
    fn a_typed_character_composes_a_long_story_once() {
        let (mut doc, story) = long_threaded_story();
        assert!(doc.inspect().unwrap()["pageCount"].as_u64().unwrap() >= 10, "a long threaded story");
        let composed = |_: &LayoutDocument| kition_layout_engine::compose::compositions_on_this_thread();
        let start = composed(&doc);
        let began = std::time::Instant::now();
        for letter in ["T", "y", "p", "e", "d"] {
            kition_kit::tools::KitTools::text(&mut doc, letter, 1.0).unwrap();
            // What the editor asks after a key: the info after the change, the panels' queries
            // (each answered with the info again) and a picture of the page.
            for _ in 0..5 {
                doc.inspect().unwrap();
            }
            doc.execute("text.selectionAttrs", json!({})).unwrap();
            doc.render(0.0, 0.0, 1.0, 400, 300).unwrap();
        }
        let per_key = (composed(&doc) - start) as f64 / 5.0;
        eprintln!("compositions per key {per_key}, {:?} a key", began.elapsed() / 5);
        assert!(per_key <= 1.0, "a typed character composes the story once, not {per_key} times");
        let text = doc.execute("story.get", json!({ "story": story })).unwrap()["text"].as_str().unwrap().to_owned();
        assert!(text.starts_with("Typed1. "), "{}", &text[..20]);
    }

    /// After a typed character the same view is drawn again by repainting the lines the character
    /// reflowed, and the picture is the one a full render gives.
    #[test]
    fn a_typed_character_repaints_the_lines_it_reflows() {
        let (mut doc, _) = long_threaded_story();
        let (w, h) = (900u32, 700u32);
        doc.render(0.0, 0.0, 1.0, w, h).unwrap();
        let mut patched = 0;
        for letter in "Typed at the start, enough to move words to the next line and add one: ".split_inclusive(|_: char| true) {
            kition_kit::tools::KitTools::text(&mut doc, letter, 1.0).unwrap();
            let picture = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            let patch = doc.painted.borrow().as_ref().and_then(|p| p.patch);
            // The same picture drawn whole, by a renderer that has drawn nothing before.
            *doc.painted.borrow_mut() = None;
            *doc.renderer.borrow_mut() = Renderer::new();
            let full = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            let off = picture.iter().zip(&full).filter(|(a, b)| a.abs_diff(**b) > 2).count();
            assert_eq!(off, 0, "after {letter:?} the repainted picture differs from a full one in {off} channels");
            if let Some((pw, ph)) = patch {
                assert!(u64::from(pw) * u64::from(ph) * 4 < u64::from(w) * u64::from(h), "a patch of {pw}×{ph} for one character");
                patched += 1;
            }
        }
        assert!(patched > 40, "most characters repaint a patch, not the view: {patched}");
    }

    /// A key took 94–108 ms to reach the screen while the page rendered its whole view after every
    /// key. A typed character answers the area it changed, for most characters a band of lines
    /// well under a quarter of the view, and the view drawn whole afterwards differs from the one
    /// before only inside that area.
    #[test]
    fn a_typed_character_answers_the_lines_it_changed() {
        let (mut doc, _) = long_threaded_story();
        let (w, h) = (900u32, 700u32);
        let (mut answered, mut small) = (0, 0);
        for letter in "Typed at the start, enough to move words to the next line and add one: ".split_inclusive(|_: char| true) {
            *doc.painted.borrow_mut() = None;
            let before = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            kition_kit::tools::KitTools::text(&mut doc, letter, 1.0).unwrap();
            let Some(area) = kition_kit::tools::KitTools::take_damage(&mut doc) else { continue };
            assert!(kition_kit::tools::KitTools::take_damage(&mut doc).is_none(), "the damage is taken once");
            // In view: a band of lines for most characters (a line that wraps anew moves every line
            // after it, which the area covers too).
            let shown = (area.x1.min(f64::from(w)) - area.x0.max(0.0)).max(0.0) * (area.y1.min(f64::from(h)) - area.y0.max(0.0)).max(0.0);
            if shown * 4.0 < f64::from(w) * f64::from(h) {
                small += 1;
            }
            *doc.painted.borrow_mut() = None;
            let after = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            let mut outside = 0;
            for (i, (a, b)) in before.chunks(4).zip(after.chunks(4)).enumerate() {
                let (x, y) = ((i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5);
                let inside = x >= area.x0 && x <= area.x1 && y >= area.y0 && y <= area.y1;
                if !inside && a.iter().zip(b).any(|(p, q)| p.abs_diff(*q) > 2) {
                    outside += 1;
                }
            }
            assert_eq!(outside, 0, "after {letter:?} {outside} pixels changed outside {area:?}");
            answered += 1;
        }
        // Enter and Backspace (the line count changes, every later line moves): nothing outside.
        for key in ["Enter", "Enter", "Backspace", "Backspace", "Enter"] {
            *doc.painted.borrow_mut() = None;
            let before = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            kition_kit::tools::KitTools::key(&mut doc, key, ToolMods::default(), 1.0).unwrap();
            let area = kition_kit::tools::KitTools::take_damage(&mut doc).expect("Enter and Backspace answer their damage");
            *doc.painted.borrow_mut() = None;
            let after = doc.render(0.0, 0.0, 1.0, w, h).unwrap();
            let outside = before
                .chunks(4)
                .zip(after.chunks(4))
                .enumerate()
                .filter(|(i, (a, b))| {
                    let (x, y) = ((*i as u32 % w) as f64 + 0.5, (*i as u32 / w) as f64 + 0.5);
                    !(x >= area.x0 && x <= area.x1 && y >= area.y0 && y <= area.y1) && a.iter().zip(b.iter()).any(|(p, q)| p.abs_diff(*q) > 2)
                })
                .count();
            assert_eq!(outside, 0, "after {key} {outside} pixels changed outside {area:?}");
        }
        assert!(answered > 60, "the characters answer their damage: {answered}");
        assert!(small > 40, "most characters change a band of lines in view: {small} of {answered}");
        // A tool event that changes nothing answers none (the page repaints nothing).
        kition_kit::tools::KitTools::state(&mut doc, 10.0, 10.0, ToolMods::default(), 1.0);
        assert!(kition_kit::tools::KitTools::take_damage(&mut doc).is_none());
    }

    #[test]
    fn a_picture_range_delivers_each_page_through_kit_files() {
        let mut doc = LayoutDocument::create("Poster.klayout", 144, 144).unwrap();
        doc.execute("layout.pages.insert", json!({"count": 1})).unwrap();
        let pictures = kition_kit::testing::check_outputs(&mut doc, "file.export", json!({"format": "png", "pages": "1-2", "dpi": 18})).unwrap();
        assert_eq!(pictures.len(), 2);
        for (index, (info, bytes)) in pictures.iter().enumerate() {
            assert_eq!(info.suggested_name, format!("Poster-{}.png", index + 1));
            assert_eq!(info.mime, "image/png");
            assert!(bytes.starts_with(b"\x89PNG"));
        }
    }

    #[test]
    fn keeps_the_kit_contract() {
        check_contract::<LayoutDocument>(&fixture(), "Flyer.klayout", |doc| {
            let frame = doc.execute("frame.add", json!({ "frame": {"x": 300, "y": 300, "width": 100, "height": 100}, "content": "unassigned" }))?;
            doc.execute("object.fill", json!({ "swatch": "Black", "ids": [frame["id"]] }))?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn takes_a_font_for_text_its_own_faces_do_not_cover() {
        let add_font = |bytes: &[u8]| LayoutDocument::create("Fonts.klayout", 612, 792).unwrap().add_font_file(bytes);
        assert_eq!(add_font(b"not a font"), 0);
        // A synthetic family, never one of the kit's faces, so this is deterministically new.
        let bytes = kition_layout_fonts::testing::font_with("Host-Served Test Face", &['A']).unwrap();
        assert!(add_font(&bytes) > 0);
        // A face it already has is not added twice.
        assert_eq!(add_font(&bytes), 0);
        // New documents draw missing glyphs from fallback fonts.
        let doc = LayoutDocument::create("New.klayout", 612, 792).unwrap();
        assert!(doc.session.doc().unwrap().doc.settings.glyph_fallback);
    }

    #[test]
    fn inspect_reads_back_what_the_properties_panel_shows() {
        // The stroke, the corners, a text frame's options, every swatch's colour (unnamed ones
        // too), and a story's words and overset characters.
        let mut doc = LayoutDocument::create("Panel.klayout", 612, 792).unwrap();
        let text = "Words keep coming and the frame fills up quickly with them. ".repeat(12);
        let frame = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 100, "y": 100, "width": 200, "height": 60}, "content": "text", "text": text, "caret": false }),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        doc.execute(
            "object.stroke",
            json!({ "ids": [frame], "width": 2, "cap": "round", "join": "bevel", "align": "inside", "end": "triangle", "type": {"kind": "dotted"} }),
        )
        .unwrap();
        doc.execute(
            "object.textFrameOptions",
            json!({ "ids": [frame], "gutter": 18, "inset": {"top": 1, "left": 2, "bottom": 3, "right": 4}, "verticalJustification": "center" }),
        )
        .unwrap();
        doc.execute("object.color", json!({ "ids": [frame], "color": {"cmyk": [0.1, 0.2, 0.3, 0.4]} })).unwrap();
        let inspected = doc.inspect().unwrap();
        let item = inspected["spreads"][0]["items"].as_array().unwrap().iter().find(|item| item["id"] == json!(frame)).unwrap().clone();
        assert_eq!(item["strokeDetail"]["cap"], json!("round"), "{item}");
        assert_eq!(item["strokeDetail"]["join"], json!("bevel"));
        assert_eq!(item["strokeDetail"]["align"], json!("inside"));
        assert_eq!(item["strokeDetail"]["end"], json!("triangle"));
        assert_eq!(item["strokeDetail"]["type"]["kind"], json!("dotted"));
        assert_eq!(item["corners"].as_object().map(serde_json::Map::len), Some(4));
        assert_eq!(item["textFrame"]["gutter"], json!(18.0));
        assert_eq!(item["textFrame"]["inset"], json!({"top": 1.0, "left": 2.0, "bottom": 3.0, "right": 4.0}));
        assert_eq!(item["textFrame"]["verticalJustification"], json!("center"));
        let fill = item["fill"].as_str().unwrap();
        assert_eq!(inspected["colors"][fill]["color"], json!({"cmyk": [0.1, 0.2, 0.3, 0.4]}), "{}", inspected["colors"]);
        let story = inspected["stories"].as_array().unwrap().iter().find(|story| story["frames"] == json!([frame])).unwrap();
        assert_eq!(story["words"], json!(12 * 11));
        assert!(story["oversetChars"].as_u64().unwrap() > 0, "{story}");
    }

    #[test]
    fn the_active_layer_reads_back_as_the_editor_set_it() {
        // `inspect()` answered the document's default layer whatever `layer.activate` had set, so
        // the editor could not tell which layer new objects go on.
        let mut doc = LayoutDocument::create("Layers.klayout", 612, 792).unwrap();
        let first = doc.inspect().unwrap()["layers"][0]["id"].as_u64().unwrap();
        doc.execute("layer.new", json!({ "name": "Notes" })).unwrap();
        let layers = doc.inspect().unwrap()["layers"].as_array().unwrap().iter().filter_map(|layer| layer["id"].as_u64()).collect::<Vec<_>>();
        assert_eq!(layers.len(), 2);
        for id in layers.iter().copied().chain([first]) {
            doc.execute("layer.activate", json!({ "id": id })).unwrap();
            assert_eq!(doc.inspect().unwrap()["activeLayer"], json!(id));
            let made =
                doc.execute("frame.add", json!({ "frame": {"x": 10, "y": 10, "width": 40, "height": 40}, "content": "graphic" })).unwrap()["id"]
                    .as_u64()
                    .unwrap();
            let spread = &doc.inspect().unwrap()["spreads"][0]["items"];
            let item = spread.as_array().unwrap().iter().find(|item| item["id"] == json!(made)).unwrap().clone();
            assert_eq!(item["layer"], json!(id));
        }
    }

    #[test]
    fn renders_the_page_on_the_pasteboard() {
        let doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        assert_eq!((doc.width(), doc.height()), (612 + 144, 792 + 144));
        let at = |x: u32, y: u32| doc.render(f64::from(x), f64::from(y), 1.0, 1, 1).unwrap();
        assert_eq!(at(10, 10), vec![243, 243, 246, 255], "pasteboard");
        assert_eq!(at(72 + 36, 72 + 300), vec![255, 255, 255, 255], "paper");
        assert_eq!(at(72 + 100, 72 + 100), vec![255, 0, 0, 255], "the rectangle");
        // An editor's canvas color replaces the pasteboard's.
        let mut doc = doc;
        doc.set_backdrop("#f6f5f4").unwrap();
        assert!(doc.set_backdrop("blue").is_err());
        assert_eq!(doc.render(10.0, 10.0, 1.0, 1, 1).unwrap(), vec![0xf6, 0xf5, 0xf4, 255]);
    }

    #[test]
    fn the_type_tool_takes_text_into_a_new_frame() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        assert!(doc.tools().iter().any(|tool| tool.id == "type"));
        doc.select_tool("type", 1.0).unwrap();
        let event = |action, x, y| ToolPointer {
            action,
            x,
            y,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        doc.pointer(&event(PointerAction::Down, 72.0 + 72.0, 72.0 + 300.0)).unwrap();
        doc.pointer(&event(PointerAction::Drag, 72.0 + 400.0, 72.0 + 400.0)).unwrap();
        let up = doc.pointer(&event(PointerAction::Up, 72.0 + 400.0, 72.0 + 400.0)).unwrap();
        assert!(up.wants_text, "a caret in the new frame: {up:?}");
        let typed = KitTools::text(&mut doc, "Hello", 1.0).unwrap();
        assert!(typed.overlays.iter().any(|overlay| matches!(overlay, ToolOverlay::Line { .. })), "the caret: {:?}", typed.overlays);
        let inspected = doc.inspect().unwrap().to_string();
        assert!(inspected.contains("Hello"), "{inspected}");
    }

    /// The out port's click loads the text cursor; the editor's confirming `selectTool` keeps
    /// it, and a click on an empty frame threads it.
    #[test]
    fn the_out_port_click_threads_through_the_tools() {
        let mut doc = LayoutDocument::create("Story.klayout", 612, 792).unwrap();
        let text = "Words keep coming and the frame fills up quickly with them. ".repeat(12);
        let a = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 100, "y": 100, "width": 200, "height": 100}, "content": "text", "text": text, "caret": false }),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let b =
            doc.execute("frame.add", json!({ "frame": {"x": 100, "y": 300, "width": 200, "height": 200}, "content": "unassigned" })).unwrap()["id"]
                .as_u64()
                .unwrap();
        doc.execute("select.set", json!({ "ids": [a] })).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        let event = |action, x: f64, y: f64| ToolPointer {
            action,
            x: 72.0 + x,
            y: 72.0 + y,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        let shown = doc.state(72.0 + 300.0, 72.0 + 188.0, ToolMods::default(), 1.0);
        assert!(shown.overlays.iter().any(|o| matches!(o, ToolOverlay::Line { color, .. } if *color == [230, 20, 20, 255])), "the overset plus");
        doc.pointer(&event(PointerAction::Down, 300.0, 188.0)).unwrap();
        let up = doc.pointer(&event(PointerAction::Up, 300.0, 188.0)).unwrap();
        assert!(up.requests.iter().any(|r| matches!(r, ToolRequest::SwitchTool { id } if id == "loadedText")), "{:?}", up.requests);
        assert_eq!(up.cursor, "copy");
        assert!(up.busy, "Escape goes to the tool");
        let kept = doc.select_tool("loadedText", 1.0).unwrap();
        assert_eq!((doc.tool(), kept.cursor.as_str()), ("loadedText".to_owned(), "default"));
        doc.pointer(&event(PointerAction::Down, 200.0, 400.0)).unwrap();
        let done = doc.pointer(&event(PointerAction::Up, 200.0, 400.0)).unwrap();
        assert!(done.requests.iter().any(|r| matches!(r, ToolRequest::SwitchTool { id } if id == "selection")));
        let story = doc.execute("story.get", json!({ "id": a })).unwrap();
        assert_eq!(story["frames"], json!([a, b]), "{story}");
        assert!(doc.select_tool("loadedText", 1.0).is_err(), "not on the rail once unloaded");
    }

    #[test]
    fn the_selection_shows_as_overlays() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        let event = |action| ToolPointer {
            action,
            x: 72.0 + 100.0,
            y: 72.0 + 100.0,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        doc.pointer(&event(PointerAction::Down)).unwrap();
        let up = doc.pointer(&event(PointerAction::Up)).unwrap();
        let handles = up.overlays.iter().filter(|overlay| matches!(overlay, ToolOverlay::Anchor { .. })).count();
        assert!(handles >= 8, "eight handles: {:?}", up.overlays);
    }

    #[test]
    fn viewer_selection_shows_an_outline_without_handles_or_text_ports() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let frame = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 40, "y": 40, "width": 200, "height": 100}, "content": "text", "text": "Headline", "caret": false }),
            )
            .unwrap();
        doc.execute("select.set", json!({ "ids": [frame["id"]] })).unwrap();
        doc.set_view(r#"{"viewer": true, "screenMode": "preview"}"#).unwrap();
        let overlays = doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays;
        assert!(overlays.iter().any(|o| matches!(o, ToolOverlay::Path { .. })));
        assert!(!overlays.iter().any(|o| matches!(o, ToolOverlay::Anchor { .. } | ToolOverlay::Handle { .. })));
    }

    /// The view options decide what shows over the pages; they are editor state, so the file saves
    /// the same bytes however the layout is viewed.
    #[test]
    fn the_view_options_show_and_hide_the_aids_and_never_reach_the_file() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        doc.execute("guide.add", json!({ "orientation": "horizontal", "position": 300 })).unwrap();
        doc.execute(
            "frame.add",
            json!({ "frame": {"x": 300, "y": 400, "width": 100, "height": 100}, "content": "text", "text": "Hi", "caret": false }),
        )
        .unwrap();
        doc.execute("select.set", json!({ "ids": [] })).unwrap();
        let saved = doc.save(None).unwrap();
        doc.mark_saved();
        let guide = |overlays: &[ToolOverlay]| overlays.iter().any(|o| matches!(o, ToolOverlay::Path { color, .. } if *color == [74, 200, 245, 255]));
        let edges = |overlays: &[ToolOverlay]| overlays.iter().filter(|o| matches!(o, ToolOverlay::Path { color, .. } if color[3] == 120)).count();
        let shown = doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays;
        assert!(guide(&shown), "the ruler guide is drawn: {shown:?}");
        assert!(edges(&shown) > 0, "frame edges");
        // Preview: no guides, no frame edges, no margins; and the pasteboard hides what lies on it.
        doc.set_view(r#"{"screenMode": "preview"}"#).unwrap();
        let preview = doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays;
        assert!(!guide(&preview) && edges(&preview) == 0 && preview.len() < shown.len(), "{preview:?}");
        assert_eq!(doc.render(10.0, 10.0, 1.0, 1, 1).unwrap(), vec![243, 243, 246, 255]);
        doc.set_view(r#"{"guides": false, "frameEdges": false}"#).unwrap();
        let hidden = doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays;
        assert!(!guide(&hidden) && edges(&hidden) == 0);
        doc.set_view(r#"{"baselineGrid": true, "documentGrid": true}"#).unwrap();
        assert!(doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays.len() > shown.len() + 20, "the grids add lines");
        assert!(doc.set_view(r#"{"guidez": false}"#).is_err());
        assert_eq!(doc.save(None).unwrap(), saved, "the view is no part of the file");
        assert!(!doc.dirty());
    }

    /// An overset story shows its red plus on its last frame whether or not it is selected.
    #[test]
    fn an_overset_frame_shows_its_plus_unselected() {
        let mut doc = LayoutDocument::create("Story.klayout", 612, 792).unwrap();
        let text = "Words keep coming and the frame fills up quickly with them. ".repeat(12);
        doc.execute(
            "frame.add",
            json!({ "frame": {"x": 100, "y": 100, "width": 200, "height": 100}, "content": "text", "text": text, "caret": false }),
        )
        .unwrap();
        doc.execute("select.set", json!({ "ids": [] })).unwrap();
        let shown = doc.state(0.0, 0.0, ToolMods::default(), 1.0).overlays;
        assert!(shown.iter().any(|o| matches!(o, ToolOverlay::Line { color, .. } if *color == [230, 20, 20, 255])), "{shown:?}");
    }

    /// Hidden characters: a space's dot and the story's end mark, as labels.
    #[test]
    fn hidden_characters_mark_spaces_and_the_story_end() {
        let mut doc = LayoutDocument::create("Story.klayout", 612, 792).unwrap();
        doc.execute(
            "frame.add",
            json!({ "frame": {"x": 100, "y": 100, "width": 200, "height": 100}, "content": "text", "text": "One two", "caret": false }),
        )
        .unwrap();
        let marks = |doc: &mut LayoutDocument| {
            doc.state(0.0, 0.0, ToolMods::default(), 1.0)
                .overlays
                .into_iter()
                .filter_map(|o| match o {
                    ToolOverlay::Label { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(marks(&mut doc).is_empty());
        doc.set_view(r#"{"hiddenCharacters": true}"#).unwrap();
        let shown = marks(&mut doc);
        assert!(shown.contains(&"·".to_owned()) && shown.contains(&"#".to_owned()), "{shown:?}");
    }

    /// A dialog's preview through the editor's methods: Cancel leaves no undo or redo, OK one step.
    #[test]
    fn a_dialog_preview_through_the_editor_methods() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        let frame = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 300, "y": 300, "width": 100, "height": 100}, "content": "text", "text": "Hi", "caret": false }),
            )
            .unwrap()["id"]
            .clone();
        doc.execute("select.set", json!({ "ids": [frame] })).unwrap();
        let history = |doc: &mut LayoutDocument| doc.execute("file.history", json!({})).unwrap();
        let before = history(&mut doc);
        doc.preview_command("object.textFrameOptions", r#"{"columns": 3}"#).unwrap();
        assert!(doc.preview_command("object.textFrameOptions", r#"{"colums": 3}"#).is_err(), "an unknown key is refused");
        assert!(doc.cancel_preview());
        assert_eq!(history(&mut doc), before);
        assert!(!doc.can_redo());
        doc.preview_command("object.textFrameOptions", r#"{"columns": 2}"#).unwrap();
        assert!(doc.commit_preview().unwrap());
        let after = history(&mut doc);
        assert_eq!(after["undo"].as_array().map(Vec::len), before["undo"].as_array().map(|undo| undo.len() + 1), "{after}");
    }

    /// The cursor follows the modifiers held: Space over the canvas is the hand.
    #[test]
    fn the_cursor_follows_the_held_modifiers() {
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        doc.select_tool("rectangle", 1.0).unwrap();
        assert_eq!(doc.state(72.0 + 400.0, 72.0 + 400.0, ToolMods::default(), 1.0).cursor, "crosshair");
        let space = ToolMods { space: true, ..ToolMods::default() };
        assert_eq!(doc.state(72.0 + 400.0, 72.0 + 400.0, space, 1.0).cursor, "grab");
    }

    /// The editor counts presses in a row (the Kit tools' event has no count): a triple click
    /// with the Type tool selects the line, a press after it counts one again.
    #[test]
    fn the_editors_click_count_reaches_the_type_tool() {
        let mut doc = LayoutDocument::create("Clicks.klayout", 612, 792).unwrap();
        let frame = doc
            .execute("frame.add", json!({ "frame": {"x": 100, "y": 100, "width": 300, "height": 200}, "content": "text", "text": "One two three\nFour", "caret": false }))
            .unwrap();
        let story = frame["story"].as_u64().unwrap();
        doc.select_tool("type", 1.0).unwrap();
        let event = |action| ToolPointer {
            action,
            x: 72.0 + 110.0,
            y: 72.0 + 108.0,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        let range = |doc: &LayoutDocument| doc.active().unwrap().selection.text.map(|t| t.range());
        doc.set_click_count(3);
        doc.pointer(&event(PointerAction::Down)).unwrap();
        doc.pointer(&event(PointerAction::Up)).unwrap();
        assert_eq!(range(&doc), Some(0..13), "the line of story {story}");
        doc.pointer(&event(PointerAction::Down)).unwrap();
        doc.pointer(&event(PointerAction::Up)).unwrap();
        assert_eq!(range(&doc).map(|r| r.is_empty()), Some(true), "one click: a caret");
        doc.set_click_count(0);
        doc.set_click_count(5);
        doc.pointer(&event(PointerAction::Down)).unwrap();
        assert_eq!(range(&doc), Some(0..18), "five: the story");
    }

    /// Input-method marked text through the editor methods: shown in place, underlined, with the
    /// candidate window at the caret; the committed text is one step and a cancel leaves none.
    #[test]
    fn marked_text_through_the_editor_methods() {
        let mut doc = LayoutDocument::create("Marked.klayout", 612, 792).unwrap();
        let frame = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 100, "y": 100, "width": 300, "height": 200}, "content": "text", "text": "ab", "caret": true }),
            )
            .unwrap();
        let story = frame["story"].as_u64().unwrap();
        doc.select_tool("type", 1.0).unwrap();
        let text = |doc: &mut LayoutDocument| doc.execute("story.get", json!({ "story": story })).unwrap()["text"].as_str().unwrap().to_owned();
        let history = |doc: &mut LayoutDocument| doc.execute("file.history", json!({})).unwrap();
        let caret = doc.ime_caret(1.0).unwrap();
        assert!(caret[3] > caret[1] && caret[0] > 100.0, "{caret:?}");
        let before = history(&mut doc);
        doc.ime_preedit("ni", None).unwrap();
        assert_eq!(text(&mut doc), "abni");
        let shown = doc.state(0.0, 0.0, ToolMods::default(), 1.0);
        assert!(shown.overlays.iter().any(|o| matches!(o, ToolOverlay::Line { color, .. } if *color == [0, 0, 0, 255])), "{:?}", shown.overlays);
        assert!(doc.ime_cancel());
        assert_eq!(text(&mut doc), "ab");
        assert_eq!(history(&mut doc), before, "a cancelled composition leaves no step");
        doc.ime_preedit("ni", Some(0..2)).unwrap();
        KitTools::text(&mut doc, "你", 1.0).unwrap();
        assert_eq!(text(&mut doc), "ab你");
        assert!(!doc.ime_cancel(), "the commit took the marked text away");
        doc.end_typing();
        let after = history(&mut doc);
        assert_eq!(after["undo"].as_array().map(Vec::len), before["undo"].as_array().map(|undo| undo.len() + 1), "{after}");
    }

    /// A red square `side` points (and pixels) wide, as a PNG.
    fn red_png(side: u32) -> Vec<u8> {
        kition_layout_render::Rendered { width: side, height: side, pixels: [255, 0, 0, 255].repeat((side * side) as usize) }.to_png()
    }

    /// With the Selection tool the content grabber takes hold of a placed graphic; while it moves,
    /// the part its frame crops shows faintly with the page; the graphic's own box and handles
    /// show; the cursor over the grabber is the editor's hand.
    #[test]
    fn a_graphic_moves_inside_its_frame_with_its_ghost_showing() {
        let mut doc = LayoutDocument::create("Ghost.klayout", 612, 792).unwrap();
        let png = kition_layout_engine::cmd::base64_encode(&red_png(10));
        let frame =
            doc.execute("file.place", json!({ "base64": png, "name": "red.png", "x": 100, "y": 100, "width": 100 })).unwrap()["id"].as_u64().unwrap();
        // The graphic twice the frame's width: its right half is cropped.
        doc.execute("transform.set", json!({ "ids": [frame], "content": true, "frame": {"x": 100, "y": 100, "width": 200, "height": 100} })).unwrap();
        doc.select_tool("selection", 1.0).unwrap();
        let px = |doc: &LayoutDocument, x: f64, y: f64| doc.render(72.0 + x, 72.0 + y, 1.0, 1, 1).unwrap();
        assert_eq!(px(&doc, 250.0, 150.0), vec![255, 255, 255, 255], "cropped: paper");
        let event = |action, x: f64, y: f64| ToolPointer {
            action,
            x: 72.0 + x,
            y: 72.0 + y,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        assert_eq!(doc.state(72.0 + 150.0, 72.0 + 150.0, ToolMods::default(), 1.0).cursor, "pointer", "the grabber's hand");
        doc.pointer(&event(PointerAction::Down, 150.0, 150.0)).unwrap();
        assert!(doc.inspect().unwrap()["selectionContent"].as_bool().unwrap(), "the graphic, not the frame");
        doc.pointer(&event(PointerAction::Drag, 154.0, 150.0)).unwrap();
        let faint = px(&doc, 250.0, 150.0);
        assert!(faint[0] == 255 && faint[1] < 255 && faint[1] > 100, "the cropped part shows faintly: {faint:?}");
        let up = doc.pointer(&event(PointerAction::Up, 154.0, 150.0)).unwrap();
        assert_eq!(px(&doc, 250.0, 150.0), vec![255, 255, 255, 255], "no ghost once let go");
        // The graphic's own box: its handles at its corners (304, 200 on the spread).
        assert!(
            up.overlays.iter().any(|o| matches!(o, ToolOverlay::Anchor { x, y, color, .. } if *color == chrome::CONTENT_BOX && (*x - 304.0 - 72.0).abs() < 1e-6 && (*y - 200.0 - 72.0).abs() < 1e-6)),
            "{:?}",
            up.overlays
        );
        assert_eq!(doc.execute("transform.info", json!({ "ids": [frame], "content": true })).unwrap()["x"], json!(104.0));
    }

    /// X is one undo step (`runSteps`), the place cursor's queue cycles and drops through the
    /// editor methods and reads back in `inspect`.
    #[test]
    fn steps_and_the_place_queue_through_the_editor_methods() {
        let mut doc = LayoutDocument::create("Steps.klayout", 612, 792).unwrap();
        let id = doc.execute("frame.add", json!({ "frame": {"x": 10, "y": 10, "width": 40, "height": 40}, "content": "unassigned" })).unwrap()["id"]
            .as_u64()
            .unwrap();
        let undo = |doc: &mut LayoutDocument| doc.execute("file.history", json!({})).unwrap()["undo"].as_array().map_or(0, Vec::len);
        let before = undo(&mut doc);
        let steps =
            json!([["object.fill", { "ids": [id], "swatch": "[Black]" }], ["object.stroke", { "ids": [id], "swatch": "[None]" }]]).to_string();
        doc.run_steps("Swap Fill and Stroke", &steps).unwrap();
        assert_eq!(undo(&mut doc), before + 1);
        assert!(doc.run_steps("Bad", "[[\"object.fill\", {\"nope\": 1}]]").is_err(), "unknown parameters are refused");
        assert!(doc.run_steps("Bad", "not json").is_err());
        let png = kition_layout_engine::cmd::base64_encode(&red_png(4));
        doc.execute("place.load", json!({ "base64": png, "name": "one.png" })).unwrap();
        doc.execute("place.load", json!({ "base64": png, "name": "two.png", "queue": true })).unwrap();
        let names = |doc: &LayoutDocument| {
            doc.inspect().unwrap()["placeQueue"].as_array().unwrap().iter().map(|q| q["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names(&doc), ["one.png", "two.png"]);
        assert_eq!(doc.place_cycle(true), 2);
        assert_eq!(names(&doc), ["two.png", "one.png"]);
        assert_eq!(doc.place_skip(), 1);
        assert_eq!(names(&doc), ["one.png"]);
        assert_eq!(doc.place_skip(), 0);
        assert_eq!(doc.tool(), "selection");
        assert!(doc.asset_bytes(999_999).is_none());
    }

    /// With the loaded text cursor, the cursor says what a click does.
    #[test]
    fn the_loaded_text_cursor_names_link_and_unlink() {
        let mut doc = LayoutDocument::create("Threads.klayout", 612, 792).unwrap();
        let a = doc
            .execute(
                "frame.add",
                json!({ "frame": {"x": 100, "y": 100, "width": 200, "height": 100}, "content": "text", "text": "x", "caret": false }),
            )
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        let b = doc
            .execute("frame.add", json!({ "frame": {"x": 100, "y": 300, "width": 200, "height": 100}, "content": "text", "caret": false }))
            .unwrap()["id"]
            .as_u64()
            .unwrap();
        doc.execute("frame.add", json!({ "frame": {"x": 350, "y": 300, "width": 150, "height": 100}, "content": "unassigned" })).unwrap();
        doc.execute("frame.thread", json!({ "from": a, "to": b })).unwrap();
        doc.execute("frame.loadText", json!({ "id": a, "side": "out" })).unwrap();
        doc.select_tool("loadedText", 1.0).unwrap();
        let cursor = |doc: &mut LayoutDocument, x: f64, y: f64| doc.state(72.0 + x, 72.0 + y, ToolMods::default(), 1.0).cursor;
        assert_eq!(cursor(&mut doc, 200.0, 350.0), "no-drop", "the linked frame: a click unthreads");
        assert_eq!(cursor(&mut doc, 420.0, 350.0), "alias", "an empty frame: a click threads");
        assert_eq!(cursor(&mut doc, 200.0, 600.0), "copy", "empty space: the loaded cursor");
    }

    /// The Pen's cursor says what a click on a selected path does (add, delete, continue, close),
    /// as CSS names the editor draws as pens; Direct Selection drags the points a marquee chose on
    /// two paths as one undo step, and the arrows move them.
    #[test]
    fn the_pen_and_direct_selection_on_selected_paths() {
        let mut doc = LayoutDocument::create("Paths.klayout", 612, 792).unwrap();
        let a = doc.execute("path.add", json!({ "anchors": [{ "p": [100, 100] }, { "p": [200, 100] }, { "p": [200, 200] }] })).unwrap()["id"]
            .as_u64()
            .unwrap();
        doc.select_tool("pen", 1.0).unwrap();
        let cursor = |doc: &mut LayoutDocument, x: f64, y: f64| doc.state(72.0 + x, 72.0 + y, ToolMods::default(), 1.0).cursor;
        assert_eq!(cursor(&mut doc, 150.0, 100.0), "copy", "on the outline: add an anchor");
        assert_eq!(cursor(&mut doc, 200.0, 100.0), "no-drop", "on an anchor: delete it");
        assert_eq!(cursor(&mut doc, 200.0, 200.0), "cell", "on an end point: continue");
        assert_eq!(cursor(&mut doc, 400.0, 400.0), "crosshair", "elsewhere: the pen");
        let event = |action, x: f64, y: f64| ToolPointer {
            action,
            x: 72.0 + x,
            y: 72.0 + y,
            mods: ToolMods::default(),
            pressure: 1.0,
            zoom: 1.0,
            button: PointerButton::default(),
            clicks: 1,
        };
        let click = |doc: &mut LayoutDocument, x: f64, y: f64| {
            doc.pointer(&event(PointerAction::Down, x, y)).unwrap();
            doc.pointer(&event(PointerAction::Up, x, y)).unwrap();
        };
        click(&mut doc, 200.0, 200.0);
        click(&mut doc, 100.0, 200.0);
        assert_eq!(cursor(&mut doc, 100.0, 100.0), "alias", "on the first anchor while drawing: close");
        click(&mut doc, 100.0, 100.0);
        let path = |doc: &LayoutDocument| doc.active().unwrap().doc.item(kition_layout_engine::doc::ItemId(a)).unwrap().path.subpaths[0].clone();
        assert_eq!((path(&doc).anchors.len(), path(&doc).closed), (4, true));
        // `inspect()` reads the path's points back on the spread, for the editor.
        let read = doc.inspect().unwrap()["spreads"][0]["items"].as_array().unwrap().iter().find(|item| item["id"] == a).unwrap()["subpaths"].clone();
        assert_eq!(read[0]["closed"], true);
        assert_eq!(read[0]["anchors"].as_array().map(Vec::len), Some(4));
        assert_eq!(read[0]["anchors"][1], json!([200.0, 100.0]), "on the spread");
        let b = doc.execute("path.add", json!({ "anchors": [{ "p": [100, 400] }, { "p": [200, 400] }] })).unwrap()["id"].as_u64().unwrap();
        doc.execute("select.set", json!({ "ids": [] })).unwrap();
        doc.select_tool("directSelection", 1.0).unwrap();
        doc.pointer(&event(PointerAction::Down, 180.0, 50.0)).unwrap();
        doc.pointer(&event(PointerAction::Drag, 220.0, 450.0)).unwrap();
        doc.pointer(&event(PointerAction::Up, 220.0, 450.0)).unwrap();
        let inspected = doc.inspect().unwrap();
        assert_eq!(inspected["selection"]["anchors"], json!([[a, 0, 1], [a, 0, 2], [b, 0, 1]]), "the points inside, of both paths");
        let steps = |doc: &LayoutDocument| doc.active().unwrap().undo_steps();
        let before = steps(&doc);
        doc.pointer(&event(PointerAction::Down, 200.0, 400.0)).unwrap();
        doc.pointer(&event(PointerAction::Drag, 200.0, 430.0)).unwrap();
        doc.pointer(&event(PointerAction::Up, 200.0, 430.0)).unwrap();
        assert_eq!(steps(&doc), before + 1, "one drag, one step");
        let at = |doc: &LayoutDocument, id: u64, i: usize| {
            let p = doc.active().unwrap().doc.item(kition_layout_engine::doc::ItemId(id)).unwrap().path.subpaths[0].anchors[i].p;
            (p.x.round(), p.y.round())
        };
        // Both by the same drag (the dragged point may snap: the other follows it).
        let (moved_a, moved_b) = (at(&doc, a, 1), at(&doc, b, 1));
        assert_eq!((moved_a.1, moved_b.1, moved_a.0), (130.0, 430.0, moved_b.0));
        doc.key("ArrowLeft", ToolMods::default(), 1.0).unwrap();
        assert_eq!((at(&doc, a, 1), at(&doc, b, 1)), ((moved_a.0 - 1.0, 130.0), (moved_b.0 - 1.0, 430.0)));
        assert_eq!(steps(&doc), before + 2);
    }

    /// The style options, Swatch Options and the Effects dialog read back what they show; the
    /// Effects dialog previews several commands as one step; while parents are edited, `spreads`
    /// lists the parent spreads the canvas shows.
    #[test]
    fn the_panels_read_back_styles_swatches_and_effects() {
        let mut doc = LayoutDocument::create("Panels.klayout", 612, 792).unwrap();
        doc.execute("style.paragraph.add", json!({ "name": "Head", "chars": { "fontSize": 24 }, "para": { "spaceAfter": 9 } })).unwrap();
        doc.execute("style.paragraph.add", json!({ "name": "Sub", "basedOn": "Head", "chars": { "tracking": 20 } })).unwrap();
        doc.execute("style.character.add", json!({ "name": "Em", "chars": { "fontStyle": "Italic" } })).unwrap();
        doc.execute("swatch.add", json!({ "name": "Spot Red", "color": { "cmyk": [0, 1, 1, 0] }, "spot": true })).unwrap();
        let id =
            doc.execute("frame.add", json!({ "frame": {"x": 10, "y": 10, "width": 100, "height": 100}, "content": "unassigned" })).unwrap()["id"]
                .as_u64()
                .unwrap();
        doc.execute("object.opacity", json!({ "ids": [id], "opacity": 0.5, "blend": "multiply" })).unwrap();
        doc.execute("object.dropShadow", json!({ "ids": [id], "on": true, "distance": 4 })).unwrap();
        let inspected = doc.inspect().unwrap();
        let sub = inspected["styleDefs"]["paragraph"].as_array().unwrap().iter().find(|style| style["name"] == "Sub").unwrap().clone();
        assert_eq!(sub["basedOn"], "Head");
        assert_eq!(sub["chars"]["tracking"], 20.0, "what it sets itself");
        assert!(sub["chars"].get("fontSize").is_none());
        assert_eq!(sub["resolvedChars"]["fontSize"], 24.0, "with its Based On chain");
        assert_eq!(sub["resolvedPara"]["spaceAfter"], 9.0);
        let em = inspected["styleDefs"]["character"].as_array().unwrap().iter().find(|style| style["name"] == "Em").unwrap().clone();
        assert_eq!(em["chars"]["fontStyle"], "Italic");
        assert_eq!(inspected["colors"]["Spot Red"]["spot"], true);
        assert_eq!(inspected["colors"]["Spot Red"]["color"], json!({"cmyk": [0.0, 1.0, 1.0, 0.0]}));
        assert_eq!(inspected["colors"]["Spot Red"]["uses"], 0, "nothing uses it yet");
        assert_eq!(sub["uses"], 0);
        doc.execute("object.fill", json!({ "ids": [id], "swatch": "Spot Red" })).unwrap();
        assert_eq!(doc.inspect().unwrap()["colors"]["Spot Red"]["uses"], 1, "the rectangle's fill");
        let item = inspected["spreads"][0]["items"].as_array().unwrap().iter().find(|item| item["id"] == json!(id)).unwrap().clone();
        assert_eq!(item["blend"], "multiply");
        assert_eq!(item["effects"]["dropShadow"]["on"], true);
        assert_eq!(item["effects"]["dropShadow"]["distance"], 4.0);
        assert_eq!(item["effects"]["innerShadow"]["on"], false, "every effect, the ones off too");

        // The Effects dialog's preview: several commands, Cancel leaves no step, OK one.
        let undo = |doc: &mut LayoutDocument| doc.execute("file.history", json!({})).unwrap()["undo"].as_array().map_or(0, Vec::len);
        let before = undo(&mut doc);
        let steps = json!([["object.opacity", { "ids": [id], "opacity": 0.2 }], ["object.innerShadow", { "ids": [id], "on": true }]]).to_string();
        doc.preview_steps("Effects", &steps).unwrap();
        assert!(doc.cancel_preview());
        assert_eq!(undo(&mut doc), before);
        doc.preview_steps("Effects", &steps).unwrap();
        assert!(doc.commit_preview().unwrap());
        assert_eq!(undo(&mut doc), before + 1);
        assert!(doc.preview_steps("Effects", "[[\"object.opacity\", {\"nope\": 1}]]").is_err(), "unknown parameters are refused");

        // Editing parents: the parent spreads, their pages named for the parent.
        doc.execute("layout.parents.edit", json!({ "on": true })).unwrap();
        let editing = doc.inspect().unwrap();
        assert_eq!(editing["editingParents"], true);
        let spreads = editing["spreads"].as_array().unwrap();
        assert_eq!(spreads.len(), editing["canvas"]["spreads"].as_array().unwrap().len());
        assert!(spreads[0]["pages"][0]["name"].as_str().unwrap().starts_with("A-"), "{}", spreads[0]["pages"]);
        assert_eq!(editing["pageCount"], inspected["pageCount"], "the document's pages still count");
        doc.execute("layout.parents.edit", json!({ "on": false })).unwrap();
        assert!(doc.inspect().unwrap().get("editingParents").is_none());
    }

    #[test]
    fn bad_input_is_an_error_not_a_panic() {
        assert!(LayoutDocument::open("Broken.klayout", b"not a layout").is_err());
        let mut doc = LayoutDocument::open("Flyer.klayout", &fixture()).unwrap();
        assert!(doc.execute("no.such.command", json!({})).is_err());
        assert!(doc.select_tool("no-such-tool", 1.0).is_err());
    }
}
