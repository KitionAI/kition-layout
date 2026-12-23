//! Comment threads on a layout (KitModel M23, KitCommon CM-C): the shared `CommentThread` and
//! `Comment` objects of `kition_kit::kdm::comment`, beside the layout's content (nothing in the
//! content points at a thread, and the engine's document does not hold them).
//!
//! A layout anchor is KitCommon's anchor (CM-C3) in three forms:
//! - on items: `{ ids: [item, ...], page?, point?, quote?, label? }`; `point` is in points from the
//!   first item's top-left corner, so the thread follows the item when it moves (without `point` the
//!   pin sits at the item's top-right corner); `page` is the page the editor showed it on;
//! - on text: `{ ids: [owner], field: "text", range: { start, end }, quote?, page?, label? }`, the
//!   characters `[start, end)` of the `text` of a story, a table cell or a footnote (`owner`, the
//!   object the editor's presence names for that text). `quote` is the text the range held when the
//!   thread was made (read from the text when it is not given), `page` the page its first character
//!   was on. The range follows edits ([`followed_text`], [`follow_text`]): typing before it moves it,
//!   typing inside it widens it, deleting in it narrows it; once all its text is gone it is empty and
//!   the thread is `orphaned`, kept with its quote. Wherever the story's text is set now (a thread
//!   of frames), the thread's mark is there;
//! - on a page: `{ page, point, label? }`, `point` in points from the page's top-left corner.
//!
//! The layout's editorial notes (`note.*`, notes inside the text) are not comments: they stay in
//! the story and never reach the comments panel.
//!
//! Every write is one transaction of the session ([`crate::LayoutSession::write_comments`]): one
//! undo step of whoever wrote it. A comment is written as its caller ([`Caller`]); only its author
//! changes its text. What else a caller may change follows the one permission rule by the person's
//! role (KitCommon CM-C12, [`Role`]): one who may edit deletes and moves any comment or thread; one
//! who may only comment deletes only their own comments, and deletes or moves a thread only when
//! every comment in it is theirs; one who may only view changes nothing (`read-only`).
//!
//! `comment.add`, `comment.reply` and `comment.edit` take the people the text mentions (`mentions`,
//! `kdm.CommentMentions`, KitCommon CM-C13), checked against the body as the SDK checks them; an
//! edit replaces them. `comment.list` gives them back.

use std::collections::BTreeMap;

use kition_kit::comments::{COMMENT, Role, THREAD, comment_id, mentions_problem, thread_id};
use kition_kit::kdm::comment::{self, AnchorPoint, AnchorRange, CommentAnchor, CommentMention, NewComment};
use kition_kit::kdm::{KdmState, ObjectId, Tx};
use serde_json::{Value, json};

/// The longest comment, in characters.
pub const MAX_BODY: usize = 10_000;
/// The longest anchor label and display name, in characters.
pub const MAX_LABEL: usize = 200;
/// The most items one anchor names.
pub const MAX_ANCHOR_IDS: usize = 100;
/// The longest quote, in characters.
pub const MAX_QUOTE: usize = 2_000;
/// The field of a thread on text.
pub const TEXT_FIELD: &str = "text";
/// The objects whose `text` a thread can be on: a story, a table cell, a footnote.
pub const TEXT_OWNERS: &[&str] = &["Story", "Cell", "Inline"];

/// The commands that write threads.
pub const WRITES: &[&str] = &["comment.add", "comment.reply", "comment.edit", "comment.resolve", "comment.move", "comment.delete"];

/// Who runs a comment command and when.
pub struct Caller<'a> {
    /// The caller's principal: a comment is written as them.
    pub principal: &'a str,
    /// The page's own person, whose principal the host knows and passes as `author`.
    pub local: bool,
    /// Now, ISO 8601 UTC, for a comment written without `created`.
    pub now: &'a str,
    /// What the person the session serves may do with comments (KitCommon CM-C12): the host's
    /// permission, `setCommentRole`.
    pub role: Role,
    /// The caller's display name, written on a comment given no `name` and by which a comment whose
    /// author is only a name is theirs (CM-C12): the page's person's (the host's
    /// `document.comments.name`, `setCommentName`), also for a step the editor runs for them, or an
    /// agent's own (`kition_kit::comments::Caller::serving`).
    pub name: Option<&'a str>,
}

type Result<T> = std::result::Result<T, String>;

fn opt_str<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(format!("`{key}` must be a string")),
    }
}

/// Runs comment command `id` in the transaction; answers what it wrote.
pub fn write(tx: &mut Tx<'_>, id: &str, params: &Value, caller: &Caller<'_>) -> Result<Value> {
    if !params.is_object() {
        return Err("params must be an object".into());
    }
    if caller.role == Role::View && WRITES.contains(&id) {
        return Err(format!("read-only: {id} changes comments, and this document is open to view only"));
    }
    let kdm = |error: kition_kit::kdm::KdmError| error.to_string();
    match id {
        "comment.add" => {
            let anchor = anchor(tx, params.get("anchor"))?;
            let new = new_comment(params, caller)?;
            let mentions = mentions(params)?;
            let (thread, first) = comment::add_thread(tx, &anchor, &new).map_err(kdm)?;
            if let Some(mentions) = mentions {
                store_mentions(tx, &first, &mentions)?;
            }
            Ok(json!({ "thread": thread_id(&thread), "comment": comment_id(&first) }))
        }
        "comment.reply" => {
            let thread = thread(tx, params)?;
            let new = new_comment(params, caller)?;
            let mentions = mentions(params)?;
            let id = comment::reply(tx, &thread, &new).map_err(kdm)?;
            if let Some(mentions) = mentions {
                store_mentions(tx, &id, &mentions)?;
            }
            Ok(json!({ "thread": thread_id(&thread), "comment": comment_id(&id) }))
        }
        "comment.edit" => {
            let thread = thread(tx, params)?;
            let comment = own_comment(tx, &thread, params)?;
            let body = body(params)?;
            let who = author(params, caller)?;
            // Whoever may edit the layout changes only their own comments' text, as does a commenter.
            own(tx, &comment, caller, &who, "changes")?;
            let mentions = mentions(params)?;
            let length = tx.text_len(&comment, "body").map_err(kdm)?;
            if length > 0 {
                tx.text_delete(&comment, "body", 0, length).map_err(kdm)?;
            }
            tx.text_insert(&comment, "body", 0, &body).map_err(kdm)?;
            // The new text's mentions replace the old ones: none when left out.
            store_mentions(tx, &comment, &mentions.unwrap_or_default())?;
            Ok(json!({ "thread": thread_id(&thread), "comment": comment_id(&comment) }))
        }
        "comment.resolve" => {
            let thread = thread(tx, params)?;
            let resolved = match params.get("resolved") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(resolved)) => *resolved,
                Some(_) => return Err("`resolved` must be true or false".into()),
            };
            comment::set_resolved(tx, &thread, resolved).map_err(kdm)?;
            Ok(json!({ "thread": thread_id(&thread), "resolved": resolved }))
        }
        "comment.move" => {
            let thread = thread(tx, params)?;
            let who = author(params, caller)?;
            own_thread(tx, &thread, caller, &who, "moves")?;
            let anchor = anchor(tx, params.get("anchor"))?;
            tx.set(&thread, "anchor", serde_json::to_value(&anchor).map_err(|error| error.to_string())?).map_err(kdm)?;
            Ok(json!({ "thread": thread_id(&thread) }))
        }
        "comment.delete" => {
            let thread = thread(tx, params)?;
            let who = author(params, caller)?;
            match opt_str(params, "comment")? {
                Some(_) => {
                    let comment = own_comment(tx, &thread, params)?;
                    if caller.role != Role::Edit {
                        own(tx, &comment, caller, &who, "deletes")?;
                    }
                    comment::delete_comment(tx, &thread, &comment).map_err(kdm)?;
                }
                None => {
                    own_thread(tx, &thread, caller, &who, "deletes")?;
                    comment::delete_thread(tx, &thread).map_err(kdm)?;
                }
            }
            Ok(json!({ "thread": thread_id(&thread) }))
        }
        other => Err(format!("{other} is not a comment command")),
    }
}

/// The threads, oldest first, as `comment.list` answers them: `{ threads: [{ id, anchor, resolved,
/// orphaned, comments: [{ id, author, name?, body, created, mentions? }] }] }`. A thread on items whose items
/// are all gone is `orphaned` (even while their page stays), a thread on a page whose page is gone,
/// and a thread on text whose text is all gone (its range is empty) or whose story, cell or
/// footnote is. Undo of the deletion brings the place back, and the thread is not orphaned again.
pub fn list(kdm_state: &KdmState) -> Result<Value> {
    let threads = comment::threads(kdm_state).map_err(|error| error.to_string())?;
    let alive = |id: &str| kdm_state.exists(&ObjectId::from_string(id));
    let out: Vec<Value> = threads
        .into_iter()
        .map(|thread| {
            let anchor = thread.anchor();
            let orphaned = anchor.as_ref().is_none_or(|anchor| {
                if anchor.field.is_some() {
                    !anchor.ids.first().is_some_and(|id| alive(id)) || anchor.range.is_none_or(|range| range.start >= range.end)
                } else if anchor.ids.is_empty() {
                    !anchor.page.as_deref().is_some_and(alive)
                } else {
                    // On items: their page staying does not keep the place (its point is on the items).
                    !anchor.ids.iter().any(|id| alive(id))
                }
            });
            json!({
                "id": thread_id(&thread.id),
                "anchor": thread.anchor,
                "resolved": thread.resolved,
                "orphaned": orphaned,
                "comments": thread.comments.iter().map(|c| {
                    let mut comment = json!({ "id": comment_id(&c.id), "author": c.author, "body": c.body });
                    if let Some(created) = &c.created {
                        comment["created"] = json!(created);
                    }
                    if let Some(name) = &c.name {
                        comment["name"] = json!(name);
                    }
                    if !c.mentions.is_empty() {
                        comment["mentions"] = json!(c.mentions);
                    }
                    comment
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "threads": out }))
}

/// The thread `id` names (`thread:<id>`, as `comment.list` gives it).
fn thread(tx: &Tx<'_>, params: &Value) -> Result<ObjectId> {
    let named = opt_str(params, "id")?.ok_or("`id` must be a comment thread's id (thread:<id>)")?;
    let id = ObjectId::from_string(
        named
            .strip_prefix(THREAD)
            .ok_or_else(|| format!("`id` {named:?} is no thread's id: a thread's id is thread:<id>, as comment.list gives it"))?,
    );
    if !tx.exists(&id) || tx.object_type(&id).ok().as_deref() != Some(comment::COMMENT_THREAD_TYPE) {
        return Err(format!("not-found: no comment thread {named}"));
    }
    Ok(id)
}

/// The comment `comment` names (`comment:<id>`, as `comment.list` gives it), one of `thread`'s.
fn own_comment(tx: &Tx<'_>, thread: &ObjectId, params: &Value) -> Result<ObjectId> {
    let named = opt_str(params, "comment")?.ok_or("`comment` must be a comment's id (comment:<id>)")?;
    let id = ObjectId::from_string(
        named
            .strip_prefix(COMMENT)
            .ok_or_else(|| format!("`comment` {named:?} is no comment's id: a comment's id is comment:<id>, as comment.list gives it"))?,
    );
    let listed = tx.list_items(thread, "comments").map_err(|error| error.to_string())?;
    if !tx.exists(&id) || !listed.contains(&id) {
        return Err(format!("not-found: no comment {named} in thread {}", thread_id(thread)));
    }
    Ok(id)
}

/// The principal written as the author of `comment` (empty when none is).
fn author_of(tx: &Tx<'_>, comment: &ObjectId) -> String {
    tx.get(comment, "author").ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Whether `comment` is the own comment of `caller`, who writes as `who` (CM-C12): by id, or for an
/// author that is only a name, by the person's display name (`kition_kit::comments::is_own`).
fn owns(tx: &Tx<'_>, comment: &ObjectId, caller: &Caller<'_>, who: &str) -> bool {
    let name = tx.get(comment, "name").ok().and_then(|value| value.as_str().map(str::to_owned));
    kition_kit::comments::is_own(&author_of(tx, comment), name.as_deref(), who, caller.name)
}

/// Refuses `comment` to a caller who is not its author: `does` is what they tried (`changes`,
/// `deletes`).
fn own(tx: &Tx<'_>, comment: &ObjectId, caller: &Caller<'_>, who: &str, does: &str) -> Result<()> {
    let written = author_of(tx, comment);
    if !owns(tx, comment, caller, who) {
        return Err(format!("the comment is {written:?}'s; only its author {does} it"));
    }
    Ok(())
}

/// Refuses `thread` to a caller who may only comment, unless every comment in it is theirs: `does`
/// is what they tried (`deletes`, `moves`).
fn own_thread(tx: &Tx<'_>, thread: &ObjectId, caller: &Caller<'_>, who: &str, does: &str) -> Result<()> {
    if caller.role == Role::Edit {
        return Ok(());
    }
    let listed = tx.list_items(thread, "comments").map_err(|error| error.to_string())?;
    for comment in listed.iter().filter(|comment| tx.exists(comment)) {
        let written = author_of(tx, comment);
        if !owns(tx, comment, caller, who) {
            return Err(format!(
                "the thread holds a comment of {written:?}'s: one who may only comment {does} a thread only when its every comment is their own"
            ));
        }
    }
    Ok(())
}

/// `params.mentions` (`kdm.CommentMentions`), or `None` when left out.
fn mentions(params: &Value) -> Result<Option<Vec<CommentMention>>> {
    match params.get("mentions") {
        None | Some(Value::Null) => Ok(None),
        Some(value @ Value::Array(_)) => serde_json::from_value(value.clone()).map(Some).map_err(|error| {
            format!("`mentions` is a list of {{person, name, start, length}} (start and length in UTF-16 units of `body`): {error}")
        }),
        Some(other) => Err(format!("`mentions` is {other}: a list of {{person, name, start, length}}")),
    }
}

/// Stores the people `comment`'s text mentions, checked against its body as the SDK checks them;
/// an empty list takes them out.
fn store_mentions(tx: &mut Tx<'_>, comment: &ObjectId, mentions: &[CommentMention]) -> Result<()> {
    let body = tx.text(comment, "body").map_err(|error| error.to_string())?;
    if let Some(problem) = mentions_problem(&body, mentions) {
        return Err(format!("`mentions`: {problem}"));
    }
    comment::set_mentions(tx, comment, mentions).map_err(|error| format!("`mentions`: {error}"))
}

fn body(params: &Value) -> Result<String> {
    let body = opt_str(params, "body")?.ok_or("`body` must be the comment's text")?;
    if body.trim().is_empty() {
        return Err("`body` is empty".into());
    }
    if body.chars().count() > MAX_BODY {
        return Err(format!("`body` is longer than {MAX_BODY} characters"));
    }
    Ok(body.to_owned())
}

/// Whom a comment is written as: the caller. The page's own person names themselves (`author`);
/// any other caller cannot write as someone else.
fn author(params: &Value, caller: &Caller<'_>) -> Result<String> {
    match opt_str(params, "author")? {
        Some(author) if caller.local || author == caller.principal => Ok(author.to_owned()),
        Some(author) => Err(format!("author {author:?} is not the caller ({}); a comment is written as its caller", caller.principal)),
        None => Ok(caller.principal.to_owned()),
    }
}

fn new_comment(params: &Value, caller: &Caller<'_>) -> Result<NewComment> {
    let body = body(params)?;
    let author = author(params, caller)?;
    let name = match opt_str(params, "name")? {
        Some(name) if name.chars().count() > MAX_LABEL => return Err(format!("`name` is longer than {MAX_LABEL} characters")),
        Some(name) if !name.trim().is_empty() => Some(name.to_owned()),
        _ => caller.name.map(str::to_owned),
    };
    let created = Some(opt_str(params, "created")?.unwrap_or(caller.now).to_owned());
    Ok(NewComment { author, name, body, created })
}

/// A layout anchor (see the module): items (and the page they were shown on), text, or a page and a
/// point.
fn anchor(tx: &Tx<'_>, value: Option<&Value>) -> Result<CommentAnchor> {
    const FORMS: &str = "{ ids, page?, point?, quote?, label? }, { ids: [story, cell or footnote], field: \"text\", range: { start, end }, quote?, page?, label? } or { page, point, label? }";
    let Some(Value::Object(fields)) = value else {
        return Err(format!("`anchor` must be {FORMS}"));
    };
    if let Some(key) = fields.keys().find(|key| !matches!(key.as_str(), "ids" | "field" | "range" | "point" | "page" | "quote" | "label")) {
        return Err(format!("`anchor.{key}` is not part of a layout anchor (ids, field, range, point, page, quote, label)"));
    }
    let is = |id: &ObjectId, ty: &str| tx.exists(id) && tx.object_type(id).ok().as_deref() == Some(ty);
    let field = match fields.get("field") {
        None | Some(Value::Null) => None,
        Some(Value::String(field)) if field == TEXT_FIELD => Some(TEXT_FIELD),
        Some(_) => return Err("`anchor.field` must be \"text\": the text of a story, a table cell or a footnote".into()),
    };
    let mut ids: Vec<String> = Vec::new();
    match fields.get("ids") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            if items.len() > MAX_ANCHOR_IDS {
                return Err(format!("`anchor.ids` names more than {MAX_ANCHOR_IDS} items"));
            }
            for item in items {
                let id = item.as_str().ok_or("`anchor.ids` must hold ids (strings)")?;
                let object = ObjectId::from_string(id);
                if field.is_some() {
                    if !TEXT_OWNERS.iter().any(|ty| is(&object, ty)) {
                        return Err(format!("not-found: no story, table cell or footnote {id}"));
                    }
                } else if !is(&object, "Item") {
                    let text = if TEXT_OWNERS.iter().any(|ty| is(&object, ty)) || id.starts_with("story:") {
                        " (a thread on a story's words also takes `field`: \"text\" and `range`)"
                    } else {
                        ""
                    };
                    return Err(format!("not-found: no item {id}{text}"));
                }
                if !ids.iter().any(|known| known == id) {
                    ids.push(id.to_owned());
                }
            }
        }
        Some(_) => return Err("`anchor.ids` must be a list of ids".into()),
    }
    let page = match fields.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) if is(&ObjectId::from_string(page), "Page") => Some(page.clone()),
        Some(Value::String(page)) => return Err(format!("not-found: no page {page}")),
        Some(_) => return Err("`anchor.page` must be a page id".into()),
    };
    if ids.is_empty() && page.is_none() {
        return Err("`anchor` names no item and no page".into());
    }
    let point = match fields.get("point") {
        None | Some(Value::Null) => None,
        Some(point) => {
            let coordinate = |key: &str| point.get(key).and_then(Value::as_f64).filter(|v| v.is_finite());
            match (coordinate("x"), coordinate("y")) {
                (Some(x), Some(y)) => Some(AnchorPoint { x, y }),
                _ => return Err("`anchor.point` must be { x, y } in points".into()),
            }
        }
    };
    let label = match fields.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(label)) if label.chars().count() > MAX_LABEL => {
            return Err(format!("`anchor.label` is longer than {MAX_LABEL} characters"));
        }
        Some(Value::String(label)) => Some(label.clone()).filter(|label| !label.trim().is_empty()),
        Some(_) => return Err("`anchor.label` must be a string".into()),
    };
    let quote = match fields.get("quote") {
        None | Some(Value::Null) => None,
        Some(Value::String(quote)) if quote.chars().count() > MAX_QUOTE => {
            return Err(format!("`anchor.quote` is longer than {MAX_QUOTE} characters"));
        }
        Some(Value::String(quote)) => Some(quote.clone()).filter(|quote| !quote.is_empty()),
        Some(_) => return Err("`anchor.quote` must be a string".into()),
    };
    let Some(field) = field else {
        if fields.get("range").is_some_and(|range| !range.is_null()) {
            return Err("`anchor.range` needs `field`: \"text\"".into());
        }
        if ids.is_empty() && point.is_none() {
            return Err("a page anchor needs `point`".into());
        }
        return Ok(CommentAnchor { ids, point, page, quote, label, ..CommentAnchor::default() });
    };
    // On text: one story, cell or footnote, and a range of its characters.
    let [owner] = ids.as_slice() else {
        return Err("a thread on text names one story, table cell or footnote in `anchor.ids`".into());
    };
    if point.is_some() {
        return Err("a thread on text has no `point`".into());
    }
    let text = tx.text(&ObjectId::from_string(owner), TEXT_FIELD).map_err(|error| error.to_string())?;
    // The final paragraph break is the KDM state's own (`crate::text`), not the story's text.
    let length = text.strip_suffix('\n').unwrap_or(&text).chars().count();
    let bound = |key: &str| fields.get("range").and_then(|range| range.get(key)).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
    let (Some(start), Some(end)) = (bound("start"), bound("end")) else {
        return Err("a thread on text needs `anchor.range`: { start, end } in characters".into());
    };
    if start >= end || end > length {
        return Err(format!("`anchor.range` must hold at least one of the {length} characters of the text: {start}..{end}"));
    }
    let quote = quote.or_else(|| Some(text.chars().skip(start).take((end - start).min(MAX_QUOTE)).collect()));
    Ok(CommentAnchor {
        ids,
        field: Some(field.to_owned()),
        range: Some(AnchorRange { start: start as u64, end: end as u64 }),
        point: None,
        page,
        quote,
        label,
        ..CommentAnchor::default()
    })
}

/// The threads on text whose range holds text, with their anchors as stored now: what the
/// editor marks (it reads them on every change, so the marks follow typing at once).
pub fn text_threads(kdm_state: &KdmState) -> Vec<(ObjectId, CommentAnchor)> {
    if !kdm_state.schema().types.contains_key(comment::COMMENT_THREAD_TYPE) {
        return Vec::new();
    }
    kdm_state
        .objects_of_type(comment::COMMENT_THREAD_TYPE)
        .into_iter()
        .filter_map(|thread| {
            let anchor = serde_json::from_value::<CommentAnchor>(kdm_state.get(&thread, "anchor").ok()?).ok()?;
            let live = anchor.field.as_deref() == Some(TEXT_FIELD) && anchor.range.is_some_and(|range| range.start < range.end);
            live.then_some((thread, anchor))
        })
        .collect()
}

/// One thread on text before an edit: the thread, its anchor, and the object whose text it is on.
pub struct FollowedText {
    thread: ObjectId,
    anchor: CommentAnchor,
    owner: ObjectId,
}

/// The threads on text whose range still holds text, with the text each is on as `tx` reads it
/// now: what [`follow_text_anchors`] needs after the edit. Empty (and cheap) without threads.
pub fn followed_text(tx: &Tx<'_>) -> (Vec<FollowedText>, BTreeMap<ObjectId, String>) {
    let mut followed = Vec::new();
    let mut texts = BTreeMap::new();
    for thread in tx.objects_of_type(comment::COMMENT_THREAD_TYPE) {
        let Some(anchor) = tx.get(&thread, "anchor").ok().and_then(|value| serde_json::from_value::<CommentAnchor>(value).ok()) else { continue };
        if anchor.field.as_deref() != Some(TEXT_FIELD) || anchor.range.is_none_or(|range| range.start >= range.end) {
            continue;
        }
        let Some(owner) = anchor.ids.first().map(ObjectId::from_string) else { continue };
        if !tx.exists(&owner) {
            continue;
        }
        if !texts.contains_key(&owner) {
            let Ok(text) = tx.text(&owner, TEXT_FIELD) else { continue };
            texts.insert(owner.clone(), text);
        }
        followed.push(FollowedText { thread, anchor, owner });
    }
    (followed, texts)
}

/// After an edit in the same transaction: each thread of [`followed_text`] follows its text
/// ([`follow_text`]); a range whose text is all gone stays, empty, where the text was.
pub fn follow_text_anchors(tx: &mut Tx<'_>, followed: Vec<FollowedText>, before: &BTreeMap<ObjectId, String>) -> kition_kit::kdm::Result<()> {
    let mut after: BTreeMap<ObjectId, Option<String>> = BTreeMap::new();
    for FollowedText { thread, mut anchor, owner } in followed {
        let (Some(was), Some(range)) = (before.get(&owner), anchor.range) else { continue };
        if !after.contains_key(&owner) {
            let now = if tx.exists(&owner) { tx.text(&owner, TEXT_FIELD).ok() } else { None };
            after.insert(owner.clone(), now);
        }
        let Some(Some(now)) = after.get(&owner) else { continue };
        if now == was {
            continue;
        }
        let span = (usize::try_from(range.start).unwrap_or(usize::MAX), usize::try_from(range.end).unwrap_or(usize::MAX));
        let (start, end) = follow_text(was, now, span).unwrap_or_else(|at| (at, at));
        let next = AnchorRange { start: start as u64, end: end as u64 };
        if next == range || !tx.exists(&thread) {
            continue;
        }
        anchor.range = Some(next);
        let value = serde_json::to_value(&anchor).map_err(|error| kition_kit::kdm::KdmError::Engine(error.to_string()))?;
        tx.set(&thread, "anchor", value)?;
    }
    Ok(())
}

/// Where the characters `range` of `before` are in `after`, the text an edit made of it: an edit
/// before the range moves it, typing inside it widens it, deleting in it narrows it (text typed at
/// either end is outside it). When the edit changed text on both sides of an untouched range (a
/// replacement in several places) the range's text is found again between them. `Err(at)` once
/// none of its text is left: `at` is where it was.
pub fn follow_text(before: &str, after: &str, range: (usize, usize)) -> std::result::Result<(usize, usize), usize> {
    let (a, b) = (before.as_bytes(), after.as_bytes());
    let mut prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !before.is_char_boundary(prefix) || !after.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let mut suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    while !before.is_char_boundary(a.len() - suffix) || !after.is_char_boundary(b.len() - suffix) {
        suffix -= 1;
    }
    // The edit replaced characters [p, old_end) of `before` with [p, new_end) of `after`.
    let p = before[..prefix].chars().count();
    let old_end = p + before[prefix..a.len() - suffix].chars().count();
    let new_end = p + after[prefix..b.len() - suffix].chars().count();
    let (start, end) = range;
    // An untouched range between two changed places: its text, found again in the changed part.
    if start > p && end < old_end {
        let quote: String = before.chars().skip(start).take(end - start).collect();
        let middle = &after[prefix..b.len() - suffix];
        let wanted = start - p;
        let found = middle.match_indices(quote.as_str()).map(|(at, _)| middle[..at].chars().count()).min_by_key(|at| at.abs_diff(wanted));
        if let Some(at) = found {
            return Ok((p + at, p + at + (end - start)));
        }
    }
    let shift = |at: usize| at + new_end - old_end;
    let start = if start < p {
        start
    } else if start >= old_end {
        shift(start)
    } else {
        new_end
    };
    let end = if end <= p {
        end
    } else if end >= old_end {
        shift(end)
    } else {
        p
    };
    if start < end { Ok((start, end)) } else { Err(start.min(end)) }
}

#[cfg(test)]
mod tests {
    use super::follow_text;

    #[test]
    fn a_range_moves_widens_narrows_and_goes_with_its_text() {
        let text = "the quick brown fox";
        // "quick" is 4..9.
        assert_eq!(follow_text(text, "a the quick brown fox", (4, 9)), Ok((6, 11)), "typed before: moves");
        assert_eq!(follow_text(text, "the quiXXck brown fox", (4, 9)), Ok((4, 11)), "typed inside: widens");
        assert_eq!(follow_text(text, "the qk brown fox", (4, 9)), Ok((4, 6)), "deleted inside: narrows");
        assert_eq!(follow_text(text, "the Xquick brown fox", (4, 9)), Ok((5, 10)), "typed at its start: outside");
        assert_eq!(follow_text(text, "the quickX brown fox", (4, 9)), Ok((4, 9)), "typed at its end: outside");
        assert_eq!(follow_text(text, "the ick brown fox", (4, 9)), Ok((4, 7)), "its start deleted: narrows");
        assert_eq!(follow_text(text, "the  brown fox", (4, 9)), Err(4), "all of it deleted");
        assert_eq!(follow_text(text, "thbrown fox", (4, 9)), Err(2), "deleted with more around it");
        // Changed on both sides at once (a replacement in two places): found again between them.
        assert_eq!(follow_text(text, "THE quick brown FOX", (4, 9)), Ok((4, 9)));
        // Characters, not bytes.
        assert_eq!(follow_text("é quick", "éé quick", (2, 7)), Ok((3, 8)));
    }
}
