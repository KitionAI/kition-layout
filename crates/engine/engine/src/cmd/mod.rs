//! The command registry. Ids follow the command naming standard (`namespace.action`).

pub mod agent;
mod anchored;
pub mod anchors;
mod articles;
mod background;
pub mod book;
mod buttons;
pub(crate) mod captions;
mod changes;
mod colorsettings;
pub mod comments;
mod conditions;
mod content;
mod datamerge;
mod edit;
mod editorial;
mod endnotes;
mod export;
mod export_bytes;
mod export_image;
mod file;
mod find;
pub use find::{find_objects, object_query_facts, object_query_matches};
mod fit_text;
mod fonts;
mod guides;
pub use guides::guide_ref;
mod index;
mod inspect;
mod interactive;
pub mod interchange;
mod layout;
pub use layout::parent_ref;
pub use liquid::layouts;
pub mod library;
mod linked;
mod links;
mod liquid;
mod lists;
mod mathexpr;
mod media;
mod notes;
mod object;
pub use object::{find_gap, gap_at, move_destination};
mod overrides;
pub use overrides::parent_items;
mod package;
mod panels;
mod path_type;
mod paths;
mod pdflayers;
mod place_text;
pub mod preflight;
mod prefs;
mod print;
mod qr;
mod scripts;
mod select;
pub mod spelling;
mod states;
mod strokes;
mod style;
pub mod table;
pub mod templates;
pub mod text;
mod thread;
mod toc;
mod transitions;
mod variables;
mod xml;
mod xref;

use kition_layout_doc::{ItemId, SpreadRef};
use kition_layout_geom::{Point, Rect};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{EngineError, Result, Session};

pub type Run = fn(&mut Session, &Value) -> Result<Value>;
pub type Enabled = fn(&Session) -> std::result::Result<(), String>;

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Menu placement, e.g. `["Object", "Arrange"]`. Empty = not in menus.
    pub menu: &'static [&'static str],
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: Enabled,
    pub run: Run,
    pub journal: bool,
    /// Record an undo step when the document changes.
    pub undoable: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommandInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: Vec<&'static str>,
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

impl CommandSpec {
    pub fn info(&self, s: &Session) -> CommandInfo {
        let e = (self.enabled)(s);
        CommandInfo {
            id: self.id,
            label: self.label,
            menu: self.menu.to_vec(),
            shortcut: self.shortcut,
            params: self.params,
            enabled: e.is_ok(),
            disabled_reason: e.err(),
        }
    }
}

pub fn always(_: &Session) -> std::result::Result<(), String> {
    Ok(())
}
pub fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}
/// Why [`has_selection`] disables a command. A command that documents `ids` still runs when the
/// call names its objects (see [`named_targets`]).
pub const NOTHING_SELECTED: &str = "nothing selected";
/// [`has_text_or_frames`]'s refusal: like [`NOTHING_SELECTED`], a call that names its frames
/// (`ids`) needs no selection.
pub const NO_TEXT_OR_FRAMES: &str = "select text or a text frame";
pub fn has_selection(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| !d.selection.items.is_empty()) { Ok(()) } else { Err(NOTHING_SELECTED.into()) }
}
pub fn has_text(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| d.selection.text.is_some()) { Ok(()) } else { Err("no text insertion point".into()) }
}
pub fn has_text_or_frames(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| d.selection.text.is_some() || d.selection.items.iter().any(|i| d.doc.item(*i).is_some_and(|x| x.is_text_frame()))) {
        Ok(())
    } else {
        Err(NO_TEXT_OR_FRAMES.into())
    }
}

macro_rules! cmd {
    ($id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: true, undoable: true }
    };
    (query $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: false, undoable: false }
    };
    (noundo $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, journal: true, undoable: false }
    };
}
pub(crate) use cmd;

pub fn command_specs() -> &'static [CommandSpec] {
    static SPECS: std::sync::OnceLock<Vec<CommandSpec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(|| {
        let mut v = Vec::new();
        v.extend(file::specs());
        v.extend(interchange::specs());
        v.extend(export::specs());
        v.extend(export_bytes::specs());
        v.extend(edit::specs());
        v.extend(endnotes::specs());
        v.extend(editorial::specs());
        v.extend(object::specs());
        v.extend(thread::specs());
        v.extend(fit_text::specs());
        v.extend(background::specs());
        v.extend(templates::specs());
        v.extend(anchors::specs());
        v.extend(articles::specs());
        v.extend(paths::specs());
        v.extend(book::specs());
        v.extend(buttons::specs());
        v.extend(captions::specs());
        v.extend(colorsettings::specs());
        v.extend(changes::specs());
        v.extend(comments::specs());
        v.extend(conditions::specs());
        v.extend(library::specs());
        v.extend(lists::specs());
        v.extend(linked::specs());
        v.extend(mathexpr::specs());
        v.extend(media::specs());
        v.extend(pdflayers::specs());
        v.extend(liquid::specs());
        v.extend(xml::specs());
        v.extend(strokes::specs());
        v.extend(scripts::specs());
        v.extend(states::specs());
        v.extend(transitions::specs());
        v.extend(path_type::specs());
        v.extend(qr::specs());
        v.extend(select::specs());
        v.extend(package::specs());
        v.extend(print::specs());
        v.extend(text::specs());
        v.extend(style::specs());
        v.extend(table::specs());
        v.extend(layout::specs());
        v.extend(overrides::specs());
        v.extend(prefs::specs());
        v.extend(inspect::specs());
        v.extend(find::specs());
        v.extend(variables::specs());
        v.extend(toc::specs());
        v.extend(notes::specs());
        v.extend(xref::specs());
        v.extend(index::specs());
        v.extend(anchored::specs());
        v.extend(guides::specs());
        v.extend(links::specs());
        v.extend(panels::specs());
        v.extend(fonts::specs());
        v.extend(spelling::specs());
        v.extend(datamerge::specs());
        v.extend(interactive::specs());
        v.extend(preflight::specs());
        v
    })
}

pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    if id == agent::CALL {
        return Some(&agent::SPEC);
    }
    command_specs().iter().find(|c| c.id == id)
}

// ---------- param helpers ----------

pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

/// `msg` with the stable code of a refusal a person can meet (`[refusal:<code>]` at its end): an
/// editor words the refusal in its own language by the code, never by the English text.
pub(crate) fn coded(code: &str, msg: &str) -> String {
    format!("{msg} [refusal:{code}]")
}

/// A refusal a person can meet ([`coded`]), as the command's parameter error.
pub(crate) fn refused(cmd: &str, code: &str, msg: &str) -> EngineError {
    bad(cmd, coded(code, msg))
}

/// `p` with `key` set to `v`. Parameters come from callers (the editor, MCP, scripts) and
/// may not be an object: `p[key] = v` panics on an array or a string, so start from `{}` then.
pub(crate) fn with_param(p: &Value, key: &str, v: Value) -> Value {
    let mut m = p.as_object().cloned().unwrap_or_default();
    m.insert(key.to_string(), v);
    Value::Object(m)
}
pub(crate) fn f64_or(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}
pub(crate) fn bool_or(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}
pub(crate) fn str_param<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}
/// Plain text from a parameter, with CR LF and lone CR (classic Mac line ends) as
/// `\n`, the paragraph separator, as edit.paste and text import already do. Kept as they were,
/// the CRs joined the paragraphs into one.
pub(crate) fn text_param(p: &Value, key: &str) -> String {
    str_param(p, key).unwrap_or("").replace("\r\n", "\n").replace('\r', "\n")
}
pub(crate) fn id_param(p: &Value, key: &str) -> Option<ItemId> {
    p.get(key).and_then(Value::as_u64).map(ItemId)
}
pub(crate) fn ids_param(p: &Value, key: &str) -> Option<Vec<ItemId>> {
    p.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(ItemId).collect())
}
pub(crate) fn point_param(p: &Value, key: &str) -> Option<Point> {
    let a = p.get(key)?.as_array()?;
    Some(Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}
/// A rectangle parameter, written as a frame: `{x, y, width, height}` in points, `x` and `y` its
/// top-left corner. `None` when the call leaves `key` out; a value of another form is refused with
/// the form to write.
pub(crate) fn frame_param(p: &Value, cmd: &str, key: &str) -> Result<Option<Rect>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let wrong = || bad(cmd, format!("`{key}` is a frame {{\"x\", \"y\", \"width\", \"height\"}} in points, not {v}"));
    let o = v.as_object().ok_or_else(wrong)?;
    if let Some(other) = o.keys().find(|k| !matches!(k.as_str(), "x" | "y" | "width" | "height")) {
        return Err(bad(cmd, format!("`{key}` has no member `{other}`: a frame is {{\"x\", \"y\", \"width\", \"height\"}} in points")));
    }
    let n = |m: &str| o.get(m).and_then(Value::as_f64).ok_or_else(wrong);
    let (x, y, width, height) = (n("x")?, n("y")?, n("width")?, n("height")?);
    Ok(Some(Rect::new(x, y, x + width, y + height)))
}

/// A four-sided parameter (`names`: its members, `{top, left, bottom, right}` or `{top, bottom,
/// inside, outside}`), written as that object (a member left out keeps its value) or as one number
/// every side takes. `None` when the call leaves `key` out; a value of another form (a list, a
/// member it does not have, a member that is not a number) is refused before the command changes
/// anything, naming the parameter, what was given and the form to write.
pub(crate) fn sides_checked<'a>(cmd: &str, p: &'a Value, key: &str, names: [&str; 4]) -> Result<Option<&'a Value>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let form = format!("{{{}}} in points (a member left out keeps its value) or one number for every side", names.join(", "));
    let number = |v: &Value| v.as_f64().is_some_and(f64::is_finite);
    match v {
        Value::Object(o) => {
            if let Some(other) = o.keys().find(|k| !names.contains(&k.as_str())) {
                return Err(bad(cmd, format!("`{key}` has no member `{other}`: write `{key}` as {form}")));
            }
            if let Some((name, value)) = o.iter().find(|(_, value)| !number(value)) {
                return Err(bad(cmd, format!("`{key}.{name}` is a number of points, not {value}")));
            }
            Ok(Some(v))
        }
        v if number(v) => Ok(Some(v)),
        v => Err(bad(cmd, format!("`{key}` is {form}, not {v}"))),
    }
}

/// One of a parameter's named choices, read as `T` (`choices`: the words it takes, for the
/// refusal). `None` when the call leaves `key` out; any other value is refused, never read as the
/// default.
pub(crate) fn choice_param<T: serde::de::DeserializeOwned>(cmd: &str, p: &Value, key: &str, choices: &str) -> Result<Option<T>> {
    let Some(v) = p.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    serde_json::from_value(v.clone()).map(Some).map_err(|_| bad(cmd, format!("`{key}` is one of {choices}, not {v}")))
}

/// An angle parameter in degrees, clockwise on the page (x+ toward y+), as the document stores
/// it, in the engine's counter-clockwise sense.
pub(crate) fn angle_param(p: &Value, key: &str) -> Option<f64> {
    p.get(key).and_then(Value::as_f64).map(kition_layout_doc::stored::clockwise::flip)
}

/// A ratio parameter (1 for 100%), as the document stores it, as the engine's percentage.
pub(crate) fn ratio_param(p: &Value, key: &str) -> Option<f64> {
    p.get(key).and_then(Value::as_f64).map(kition_layout_doc::stored::ratio::percent)
}

/// An `f32` as its shortest decimal (0.4, not 0.4000000059604645), for reads of values the engine
/// keeps as `f32`.
pub(crate) fn short(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(f64::from(v))
}

/// A frame as the frame parameters take it and reads give it: `{x, y, width, height}`.
pub(crate) fn frame_json(r: Rect) -> Value {
    json!({"x": r.x0, "y": r.y0, "width": r.width(), "height": r.height()})
}
/// A spread: its index (`0`), `{"kind": "doc"|"parent", "index"}`, or a parent spread's prefix
/// (`"A"`) or label (`"A-Parent"`); absent, spread 0. A value that names no spread of the document
/// is refused, never read as spread 0.
pub fn spread_param(s: &Session, p: &Value, key: &str) -> Result<SpreadRef> {
    let d = &s.doc()?.doc;
    let named = match p.get(key) {
        None | Some(Value::Null) => SpreadRef::Doc(0),
        Some(Value::Number(n)) => {
            SpreadRef::Doc(n.as_u64().map(|v| v as usize).ok_or_else(|| bad(key, format!("`{key}` must be a spread index from 0")))?)
        }
        Some(Value::String(name)) => d
            .parents
            .iter()
            .position(|parent| parent.parent.as_ref().is_some_and(|info| info.prefix == *name || info.label() == *name))
            .map(SpreadRef::Parent)
            .ok_or_else(|| bad(key, format!("no parent spread `{name}`")))?,
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
            bad(key, format!("`{key}` must be a spread index, {{\"kind\": \"doc\"|\"parent\", \"index\"}} or a parent's prefix, not {v}"))
        })?,
    };
    match named {
        SpreadRef::Doc(i) if i >= d.spreads.len() => Err(bad(key, format!("no spread {i} (the document has {})", d.spreads.len()))),
        SpreadRef::Parent(i) if i >= d.parents.len() => Err(bad(key, format!("no parent spread {i} (the document has {})", d.parents.len()))),
        spread => Ok(spread),
    }
}

/// The objects a call names with a non-empty `ids` or an `id`, for a command whose params
/// document `ids` (it acts on [`targets`]). `None` when the call names none.
pub(crate) fn named_targets(spec: &CommandSpec, p: &Value) -> Option<Vec<ItemId>> {
    if !spec.params.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "ids") {
        return None;
    }
    // As `targets` reads them: `ids`, when given, wins over `id` (an empty list names nothing).
    if let Some(ids) = ids_param(p, "ids") {
        return (!ids.is_empty()).then_some(ids);
    }
    id_param(p, "id").map(|i| vec![i])
}

/// Targets: `ids` / `id` params or the selection.
pub(crate) fn targets(s: &Session, p: &Value) -> Result<Vec<ItemId>> {
    if let Some(ids) = ids_param(p, "ids") {
        return Ok(ids);
    }
    if let Some(id) = id_param(p, "id") {
        return Ok(vec![id]);
    }
    Ok(s.doc()?.selection.items.clone())
}

pub(crate) fn ok() -> Result<Value> {
    Ok(Value::Null)
}

pub fn file_bytes(d: &kition_layout_doc::Document) -> Vec<u8> {
    file::to_bytes(d)
}
pub fn file_from(b: &[u8]) -> Result<kition_layout_doc::Document> {
    file::from_bytes(b)
}
pub(crate) use datamerge::sync_placeholders;
pub(crate) use file::load_document_fonts;
pub use file::{base64_decode, base64_encode, from_bytes, to_bytes};
pub(crate) use place_text::autoflow as place_text_autoflow;
