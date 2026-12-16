//! Comment threads (KitCommon CM-C, KitModel M23): `comment.list`, `comment.add`, `comment.reply`,
//! `comment.edit`, `comment.resolve`, `comment.move`, `comment.delete` on the document's replica
//! (`kition_layout_kdm::comments`). Each write is one undo step of whoever ran it; the layout's
//! content does not change. Editorial notes (`note.*`) are a different thing: they live in the text.

use serde_json::Value;

use super::{CommandSpec, cmd, has_doc};
use crate::{Result, Session};

/// Now as ISO 8601 UTC to the second, from the system's clock (the editor gives the page's).
pub fn system_now() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
        iso(millis)
    }
    #[cfg(target_arch = "wasm32")]
    {
        iso(0)
    }
}

/// The time `millis` after 1970-01-01T00:00Z as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn iso(millis: i64) -> String {
    let seconds = millis.div_euclid(1000);
    let days = seconds.div_euclid(86_400);
    // The civil date of a day count from 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let of_day = seconds.rem_euclid(86_400);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", of_day / 3600, of_day % 3600 / 60, of_day % 60)
}

fn write(s: &mut Session, id: &str, p: &Value, label: &str) -> Result<Value> {
    s.write_comments(id, p, label)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "comment.list", "Comments", [], None, "{} → {threads: [{id, anchor, resolved, orphaned, comments: [{id, author, name?, body, created}]}]}", has_doc, |s, _| s.comment_threads()),
        // Cmd+Alt+M, the shared key of New Comment, is Drop Shadow's in a layout (`object.dropShadow`):
        // New Comment has a key of its own beside it.
        cmd!(
            noundo "comment.add",
            "New Comment",
            [],
            Some("Cmd+Alt+Shift+M"),
            "{body, anchor: {ids, page?, point?, quote?, label?} | {ids: [story, cell or footnote], field: text, range: {start, end} (characters), quote?, page?, label?} | {page, point, label?}, author?, name?, created?} → {thread, comment}",
            has_doc,
            |s, p| write(s, "comment.add", p, "New Comment")
        ),
        cmd!(noundo "comment.reply", "Reply", [], None, "{id: thread, body, author?, name?, created?} → {thread, comment}", has_doc, |s, p| write(s, "comment.reply", p, "Reply")),
        cmd!(noundo "comment.edit", "Edit Comment", [], None, "{id: thread, comment, body, author?} → {thread, comment}", has_doc, |s, p| write(s, "comment.edit", p, "Edit Comment")),
        cmd!(noundo "comment.resolve", "Resolve Comment", [], None, "{id: thread, resolved? (true)} → {thread, resolved}", has_doc, |s, p| write(s, "comment.resolve", p, "Resolve Comment")),
        cmd!(noundo "comment.move", "Move Comment", [], None, "{id: thread, anchor} → {thread}", has_doc, |s, p| write(s, "comment.move", p, "Move Comment")),
        cmd!(noundo "comment.delete", "Delete Comment", [], None, "{id: thread, comment?} → {thread}", has_doc, |s, p| write(s, "comment.delete", p, "Delete Comment")),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_utc_to_the_second() {
        assert_eq!(super::iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::iso(951_782_400_000 + 3_723_000), "2000-02-29T01:02:03Z");
    }
}
