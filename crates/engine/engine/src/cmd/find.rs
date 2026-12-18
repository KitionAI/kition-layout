//! Edit › Find… and Replace… (KitCommon 1.0, CM-S7), the frame's find bar: plain text and
//! GREP (regular expressions) with `^`/`~` metacharacters (`^p`, `^t`, `~b`, …), optional
//! formatting in the change, scoped to the document, a story or the selection.

use kition_layout_doc::{StoryId, TextSel, story};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, cmd, has_doc, str_param};
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(noundo "edit.findObjects", "Find Object", [], None,
        "{fill?, stroke?: swatch, strokeWidth?, opacity? (0–1), kind?: text|graphic|shape|line|group, layer?, label?, select?: bool (default true)} → {ids} — Find/Change › Object, through the document",
        has_doc, |s, p| {
            let ids = find_objects(&s.doc()?.doc, p);
            if p.get("select").and_then(Value::as_bool).unwrap_or(true) && !ids.is_empty() {
                let st = s.doc_mut()?;
                st.selection = kition_layout_doc::Selection::items(ids.clone());
                st.revision += 1;
            }
            Ok(json!({"ids": ids.iter().map(|i| i.0).collect::<Vec<_>>()}))
        }),
        cmd!(
            "edit.replaceObjects",
            "Change All (Object)",
            [],
            None,
            "{fill?, stroke?: swatch, strokeWidth?, opacity?, kind?, layer?, label?, change: {fill?, stroke?, strokeWidth?, opacity?}} → {changed}",
            has_doc,
            |s, p| {
                let ids = find_objects(&s.doc()?.doc, p);
                let ch = p.get("change").cloned().unwrap_or(Value::Null);
                if !ch.is_object() {
                    return Err(bad("edit.replaceObjects", "`change` required"));
                }
                s.edit(|d, _| {
                    for id in &ids {
                        let Some(it) = d.item_mut(*id) else { continue };
                        if let Some(f) = ch.get("fill").and_then(Value::as_str) {
                            it.fill = kition_layout_doc::SwatchFill::swatch(f);
                        }
                        if let Some(c) = ch.get("stroke").and_then(Value::as_str) {
                            it.stroke.swatch = c.to_string();
                        }
                        if let Some(w) = ch.get("strokeWidth").and_then(Value::as_f64) {
                            it.stroke.width = w.max(0.0);
                        }
                        if let Some(o) = ch.get("opacity").and_then(Value::as_f64) {
                            it.opacity = o.clamp(0.0, 1.0) as f32;
                        }
                    }
                    Ok(json!({"changed": ids.len()}))
                })
            }
        ),
        cmd!(query "edit.find", "Find…", ["Edit"], None,
            "{text, matchCase?: bool, wholeWord?: bool, backward?: bool (the previous match), grep?: bool, scope?: document|story|selection, story?, range?: [start, end] in that story} — selects the next match after the selection (the same query again goes on; a new one finds from the selection's start) → {count, current (from 1, 0 without a match), story, start, end, matches: [{story, start, end, text}]}",
            has_doc, find),
        cmd!(
            "edit.replace",
            "Replace…",
            ["Edit"],
            None,
            "{text, replacement, all?: bool (every match; else the match selected, then the next is selected), stay?: bool (the match selected is changed and its new text stays selected; current is the match Find goes on to), matchCase?, wholeWord?, grep?, scope?, story?, range?: [start, end] in that story, attrs?: {character attributes applied to changed text}} → {count, current, replaced}",
            has_doc,
            change
        ),
    ]
}

/// Translate text (`^p`) and GREP (`~b`) metacharacters to our story encoding.
fn metachars(s: &str, grep: bool) -> String {
    let pairs: &[(&str, &str)] = if grep {
        &[
            ("~b", "\n"),
            ("\\r", "\n"),
            ("~#", "\u{E000}"),
            ("~x", "\u{E001}"),
            ("~M", "\u{E002}"),
            ("~R", "\u{E003}"),
            ("~P", "\u{E004}"),
            ("~L", "\u{E011}"),
            ("~E", "\u{E012}"),
            ("~=", "\u{2014}"),
            ("~_", "\u{2014}"),
            ("~-", "\u{AD}"),
            ("~S", "\u{A0}"),
            ("~n", "\u{2028}"),
        ]
    } else {
        &[
            ("^p", "\n"),
            ("^t", "\t"),
            ("^n", "\u{2028}"),
            ("^#", "\u{E000}"),
            ("^_", "\u{2014}"),
            ("^=", "\u{2013}"),
            ("^-", "\u{AD}"),
            ("^s", "\u{A0}"),
            ("^^", "^"),
        ]
    };
    let mut out = s.to_string();
    for (a, b) in pairs {
        out = out.replace(a, b);
    }
    out
}

fn build(p: &Value) -> Result<regex::Regex> {
    let f = str_param(p, "text").ok_or_else(|| bad("find", "missing `text`"))?;
    if f.is_empty() {
        return Err(bad("find", "empty search"));
    }
    let grep = bool_or(p, "grep", false);
    let mut pat = if grep { metachars(f, true) } else { regex::escape(&metachars(f, false)) };
    if bool_or(p, "wholeWord", false) {
        pat = format!(r"\b(?:{pat})\b");
    }
    regex::RegexBuilder::new(&pat)
        .case_insensitive(!bool_or(p, "matchCase", false))
        .multi_line(true)
        .build()
        .map_err(|e| bad("find", format!("bad GREP: {e}")))
}

fn scope(s: &Session, p: &Value) -> Result<Vec<(StoryId, std::ops::Range<usize>)>> {
    let st = s.doc()?;
    let d = &st.doc;
    if let Some(sid) = p.get("story").and_then(Value::as_u64) {
        let sid = StoryId(sid);
        let story = d.story(sid).ok_or_else(|| bad("find", "no such story"))?;
        let bounds = if let Some(value) = p.get("range") {
            let [start, end]: [usize; 2] = serde_json::from_value(value.clone()).map_err(|_| bad("find", "expected [start, end] byte offsets"))?;
            if story.text.get(start..end).is_none() {
                return Err(bad("find", "range is outside the story or splits a character"));
            }
            start..end
        } else {
            0..story.len()
        };
        return Ok(vec![(sid, bounds)]);
    }
    if p.get("range").is_some() {
        return Err(bad("find", "a range needs its story"));
    }
    match str_param(p, "scope").unwrap_or("document") {
        "story" => {
            let t = st.selection.text.ok_or_else(|| bad("find", "no story selected"))?;
            Ok(vec![(t.story, 0..d.story(t.story).map(|x| x.len()).unwrap_or(0))])
        }
        "selection" => {
            let t = st.selection.text.ok_or_else(|| bad("find", "no text selected"))?;
            Ok(vec![(t.story, t.range())])
        }
        _ => Ok(d.stories.values().map(|x| (x.id, 0..x.len())).collect()),
    }
}

/// Every match in the scope, in story order: (story, start, end).
fn matches(s: &Session, p: &Value) -> Result<Vec<(StoryId, usize, usize)>> {
    let re = build(p)?;
    let st = s.doc()?;
    let mut out = Vec::new();
    for (sid, r) in scope(s, p)? {
        let Some(story) = st.doc.story(sid) else { continue };
        let text = &story.text[r.clone()];
        for m in re.find_iter(text) {
            out.push((sid, r.start + m.start(), r.start + m.end()));
            if out.len() >= 10_000 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

/// The match to show (0-based) among `found`: after the selection, or before it with `backward`;
/// the match the selection is goes on to the next (or the previous). Text Replace and stay kept
/// selected is done: going forward starts after it, not inside it. Wraps around.
fn next_match(s: &Session, found: &[(StoryId, usize, usize)], backward: bool) -> Option<usize> {
    if found.is_empty() {
        return None;
    }
    let st = s.doc().ok()?;
    let order: Vec<StoryId> = st.doc.stories.keys().copied().collect();
    let rank = |sid: StoryId| order.iter().position(|x| *x == sid).unwrap_or(0);
    let Some(text) = st.selection.text else { return Some(if backward { found.len() - 1 } else { 0 }) };
    let (a, b) = (text.range().start, text.range().end);
    if let Some(k) = found.iter().position(|m| *m == (text.story, a, b)) {
        return Some(if backward { (k + found.len() - 1) % found.len() } else { (k + 1) % found.len() });
    }
    let kept = s.find_kept == Some((st.uid, text.story, a, b));
    let at = (rank(text.story), if kept { b } else { a });
    if backward {
        Some(found.iter().rposition(|m| (rank(m.0), m.1) < at).unwrap_or(found.len() - 1))
    } else {
        Some(found.iter().position(|m| (rank(m.0), m.1) >= at).unwrap_or(0))
    }
}

/// Selects match `k` of `found` (its story's first frame) and answers `{count, current, story, start, end}`.
fn show(s: &mut Session, found: &[(StoryId, usize, usize)], k: Option<usize>) -> Result<Value> {
    let Some(k) = k else { return Ok(json!({"count": found.len(), "current": 0})) };
    let (sid, a, b) = found[k];
    let frame = s.doc()?.doc.story(sid).and_then(|x| x.frames.first().copied());
    let st = s.doc_mut()?;
    st.selection = kition_layout_doc::Selection::text(TextSel { story: sid, anchor: a, focus: b, frame, cell: None });
    st.revision += 1;
    let _ = story::PAGE_NUMBER;
    Ok(json!({"count": found.len(), "current": k + 1, "story": sid.0, "start": a, "end": b}))
}

fn find(s: &mut Session, p: &Value) -> Result<Value> {
    let found = matches(s, p)?;
    let listed: Vec<Value> = {
        let st = s.doc()?;
        found
            .iter()
            .map(|(sid, a, b)| json!({"story": sid.0, "start": a, "end": b, "text": st.doc.story(*sid).map(|x| &x.text[*a..*b]).unwrap_or("")}))
            .collect()
    };
    let k = next_match(s, &found, bool_or(p, "backward", false));
    let mut answer = show(s, &found, k)?;
    answer["matches"] = Value::Array(listed);
    Ok(answer)
}

/// Expand `$1`… (GREP) or text metacharacters in the change string.
fn replacement(p: &Value) -> String {
    let c = str_param(p, "replacement").unwrap_or("");
    metachars(c, bool_or(p, "grep", false))
}

/// Answers Replace and stay without moving the selection (the changed text): `current` is the
/// match it is, or else the match Find goes on to; `story`, `start` and `end` are the changed text.
fn kept(s: &Session, found: &[(StoryId, usize, usize)]) -> Result<Value> {
    let Some(t) = s.doc()?.selection.text else { return Ok(json!({"count": found.len(), "current": 0})) };
    let (a, b) = (t.range().start, t.range().end);
    let k = found.iter().position(|m| *m == (t.story, a, b)).or_else(|| next_match(s, found, false));
    Ok(json!({"count": found.len(), "current": k.map_or(0, |k| k + 1), "story": t.story.0, "start": a, "end": b}))
}

fn change(s: &mut Session, p: &Value) -> Result<Value> {
    let re = build(p)?;
    let grep = bool_or(p, "grep", false);
    let rep = replacement(p);
    // Without `all`, only the match the selection is; when the selection is none, the next match
    // is selected first (as Find would) and nothing changes.
    let all = bool_or(p, "all", false);
    // Replace and stay: the changed text stays selected for review instead of the next match.
    let stay = !all && bool_or(p, "stay", false);
    let current = if all {
        None
    } else {
        let found = matches(s, p)?;
        let selected = s.doc()?.selection.text.map(|t| (t.story, t.range().start, t.range().end));
        match selected.filter(|sel| found.contains(sel)) {
            Some(sel) => Some(sel),
            None => {
                let k = next_match(s, &found, false);
                let mut answer = show(s, &found, k)?;
                answer["replaced"] = json!(0);
                return Ok(answer);
            }
        }
    };
    let attrs = p.get("attrs").cloned();
    let mut over = kition_layout_doc::CharAttrs::default();
    if let Some(o) = attrs.as_ref().and_then(Value::as_object) {
        for (k, v) in o {
            over.set_json(k, v).map_err(|e| bad("edit.replace", e))?;
        }
    }
    let targets = match current {
        Some((sid, a, b)) => vec![(sid, a..b)],
        None => scope(s, p)?,
    };
    // A bar searching a fixed selection keeps both endpoints as replacements change its length.
    let mut length_change: isize = 0;
    let replaced = s.edit(|d, sel| {
        let mut count = 0usize;
        for (sid, r) in targets {
            let Some(story) = d.story(sid) else { continue };
            // Collect matches first (positions refer to the original text), apply back to front.
            let text = story.text[r.clone()].to_string();
            let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
            for caps in re.captures_iter(&text) {
                let Some(m) = caps.get(0) else { continue };
                let mut out = String::new();
                if grep {
                    caps.expand(&rep, &mut out);
                } else {
                    out = rep.clone();
                }
                edits.push((r.start + m.start()..r.start + m.end(), out));
                if current.is_some() {
                    break;
                }
            }
            let Some(st) = d.story_mut(sid) else { continue };
            for (range, new) in edits.iter().rev() {
                length_change += new.len() as isize - range.len() as isize;
                st.replace(range.clone(), new);
                if !over.is_empty() && !new.is_empty() {
                    st.format_chars(range.start..range.start + new.len(), |f| f.over.merge(&over));
                }
                count += 1;
            }
            if let Some(t) = sel.text.as_mut().filter(|t| t.story == sid) {
                let len = st.len();
                t.anchor = t.anchor.min(len);
                t.focus = t.focus.min(len);
                // The replaced match: the caret goes after its new text, where Find goes on; with
                // `stay` the new text is selected.
                if let (Some((_, a, _)), Some((_, new))) = (current, edits.first()) {
                    let end = (a + new.len()).min(len);
                    t.anchor = if stay { a.min(end) } else { end };
                    t.focus = end;
                }
            }
        }
        Ok(count)
    })?;
    s.find_kept = None;
    if stay && replaced > 0 {
        let st = s.doc()?;
        s.find_kept = st.selection.text.map(|t| (st.uid, t.story, t.range().start, t.range().end));
    }
    // What is left: the next match after the replaced one is shown; after Replace All, none.
    let mut next_params = p.clone();
    if let Some(end) = p["range"][1].as_u64() {
        next_params["range"][1] = json!(end.saturating_add_signed(length_change as i64));
    }
    let found = matches(s, &next_params)?;
    let mut answer = if stay {
        kept(s, &found)?
    } else {
        let k = if all { None } else { next_match(s, &found, false) };
        show(s, &found, k)?
    };
    answer["replaced"] = json!(replaced);
    if let Some(range) = next_params.get("range") {
        answer["range"] = range.clone();
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn find_and_change_text_and_grep() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 264}, "content": "text", "text": "Call 555-1234 or 555-9876.\nColour and colour."}))
            .unwrap();
        let m = s.execute("edit.find", &json!({"text": "colour"})).unwrap();
        assert_eq!(m["count"], 2);
        assert_eq!(m["matches"].as_array().unwrap().len(), 2);
        let m = s.execute("edit.find", &json!({"text": "colour", "matchCase": true})).unwrap();
        assert_eq!(m["count"], 1);
        assert_eq!(m["matches"].as_array().unwrap().len(), 1);
        let r = s.execute("edit.replace", &json!({"text": r"(\d{3})-(\d{4})", "replacement": "($1) $2", "grep": true, "all": true})).unwrap();
        assert_eq!(r["replaced"], 2);
        let r = s.execute("edit.replace", &json!({"text": "colour", "replacement": "color", "attrs": {"fontStyle": "Italic"}, "all": true})).unwrap();
        assert_eq!(r["replaced"], 2);
        let d = s.execute("file.inspect", &json!({})).unwrap();
        let sid = d["stories"][0]["id"].as_u64().unwrap();
        let text = s.execute("story.get", &json!({"story": sid})).unwrap()["text"].as_str().unwrap().to_string();
        assert_eq!(text, "Call (555) 1234 or (555) 9876.\ncolor and color.");
        // Paragraph metacharacter in text mode.
        let found = s.execute("edit.find", &json!({"text": ".^pc"})).unwrap();
        assert_eq!(found["count"], 1);
        assert_eq!(found["matches"].as_array().unwrap().len(), 1);
        s.execute("edit.find", &json!({"text": "or"})).unwrap();
        assert!(s.doc().unwrap().selection.text.is_some());
    }

    #[test]
    fn selection_scope_keeps_its_range_as_the_shown_match_moves() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute(
            "frame.add",
            &json!({"frame": {"x": 10, "y": 10, "width": 240, "height": 190}, "content": "text", "text": "字 11 22 33", "caret": false}),
        )
        .unwrap();
        let story = s.doc().unwrap().doc.stories.keys().next().unwrap().0;
        let mut params = json!({"text": r"(\d)\d", "grep": true, "scope": "selection", "story": story, "range": [4, 9]});
        assert_eq!(s.execute("edit.find", &params).unwrap()["count"], 2);
        assert_eq!(s.execute("edit.find", &params).unwrap()["current"], 2);
        params["replacement"] = json!("字$1");
        let one = s.execute("edit.replace", &params).unwrap();
        assert_eq!(one["range"], json!([4, 11]));
        params["range"] = one["range"].clone();
        params["all"] = json!(true);
        let all = s.execute("edit.replace", &params).unwrap();
        assert_eq!(all["replaced"], 1);
        assert_eq!(all["range"], json!([4, 13]));
        assert_eq!(s.execute("story.get", &json!({"story": story})).unwrap()["text"], "字 字1 字2 33");
        params["range"] = json!([1, 1000]);
        assert!(s.execute("edit.replace", &params).is_err());
    }

    /// Find selects a match and goes on (or back) from it; Replace changes the match shown and
    /// shows the next.
    #[test]
    fn find_goes_on_and_replace_changes_the_match_shown() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute(
            "frame.add",
            &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 264}, "content": "text", "text": "one two one two one", "caret": false}),
        )
        .unwrap();
        let at = |s: &Session| s.doc().unwrap().selection.text.map(|t| (t.range().start, t.range().end));
        let first = s.execute("edit.find", &json!({"text": "one"})).unwrap();
        assert_eq!((first["count"].clone(), first["current"].clone()), (json!(3), json!(1)));
        assert_eq!(at(&s), Some((0, 3)));
        let next = s.execute("edit.find", &json!({"text": "one"})).unwrap();
        assert_eq!(next["current"], 2, "the same query again goes on");
        assert_eq!(at(&s), Some((8, 11)));
        let back = s.execute("edit.find", &json!({"text": "one", "backward": true})).unwrap();
        assert_eq!(back["current"], 1);
        let wrapped = s.execute("edit.find", &json!({"text": "one", "backward": true})).unwrap();
        assert_eq!(wrapped["current"], 3, "backward from the first wraps to the last");
        assert_eq!(s.execute("edit.find", &json!({"text": "none"})).unwrap()["count"], 0);
        // Replace: the match shown (the last "one"), then the next is shown.
        s.execute("edit.find", &json!({"text": "one"})).unwrap();
        let r = s.execute("edit.replace", &json!({"text": "one", "replacement": "1"})).unwrap();
        assert_eq!((r["replaced"].clone(), r["count"].clone(), r["current"].clone()), (json!(1), json!(2), json!(1)));
        let sid = s.execute("file.inspect", &json!({})).unwrap()["stories"][0]["id"].as_u64().unwrap();
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "1 two one two one");
        let all = s.execute("edit.replace", &json!({"text": "one", "replacement": "1", "all": true})).unwrap();
        assert_eq!((all["replaced"].clone(), all["count"].clone()), (json!(2), json!(0)));
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "1 two 1 two 1");
    }

    /// Replace with `stay` changes the match shown and keeps the changed text selected for review;
    /// Find then goes on to the next match, and a Replace without `stay` still goes on.
    #[test]
    fn replace_and_stay_keeps_the_changed_text_selected() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute(
            "frame.add",
            &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 264}, "content": "text", "text": "one two one two one", "caret": false}),
        )
        .unwrap();
        let at = |s: &Session| s.doc().unwrap().selection.text.map(|t| (t.range().start, t.range().end));
        let sid = s.execute("file.inspect", &json!({})).unwrap()["stories"][0]["id"].as_u64().unwrap();
        s.execute("edit.find", &json!({"text": "one"})).unwrap();
        s.execute("edit.find", &json!({"text": "one"})).unwrap();
        assert_eq!(at(&s), Some((8, 11)));
        let r = s.execute("edit.replace", &json!({"text": "one", "replacement": "uno!", "stay": true})).unwrap();
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "one two uno! two one");
        assert_eq!(at(&s), Some((8, 12)), "the changed text stays selected");
        assert_eq!(r["replaced"], 1);
        assert_eq!(r["count"], 2, "the matches left");
        assert_eq!(r["current"], 2, "the match Find goes on to");
        assert_eq!((r["story"].as_u64(), r["start"].clone(), r["end"].clone()), (Some(sid), json!(8), json!(12)));
        // Find goes on from the changed text to the next match.
        let next = s.execute("edit.find", &json!({"text": "one"})).unwrap();
        assert_eq!((next["count"].clone(), next["current"].clone()), (json!(2), json!(2)));
        assert_eq!(at(&s), Some((17, 20)));
        // Stay on the last match: nothing follows it, Find wraps to the first.
        let last = s.execute("edit.replace", &json!({"text": "one", "replacement": "1", "stay": true})).unwrap();
        assert_eq!(at(&s), Some((17, 18)));
        assert_eq!((last["replaced"].clone(), last["count"].clone(), last["current"].clone()), (json!(1), json!(1), json!(1)));
        // Without a selected match, Replace and stay selects the next match and changes nothing.
        let first = s.execute("edit.replace", &json!({"text": "one", "replacement": "1", "stay": true})).unwrap();
        assert_eq!((first["replaced"].clone(), first["current"].clone()), (json!(0), json!(1)));
        assert_eq!(at(&s), Some((0, 3)));
        // A replacement that still matches stays selected as that match.
        let again = s.execute("edit.replace", &json!({"text": "one", "replacement": "One", "stay": true})).unwrap();
        assert_eq!((again["replaced"].clone(), again["count"].clone(), again["current"].clone()), (json!(1), json!(1), json!(1)));
        assert_eq!(at(&s), Some((0, 3)));
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "One two uno! two 1");
        // `stay: false` is today's Replace: the next match is shown.
        s.execute("edit.find", &json!({"text": "two"})).unwrap();
        assert_eq!(at(&s), Some((4, 7)));
        let on = s.execute("edit.replace", &json!({"text": "two", "replacement": "2", "stay": false})).unwrap();
        assert_eq!((on["replaced"].clone(), on["count"].clone(), on["current"].clone()), (json!(1), json!(1), json!(1)));
        assert_eq!(at(&s), Some((11, 14)), "the next match is shown");
    }

    /// In a fixed selection, Replace and stay keeps the range's end in step with the change.
    #[test]
    fn replace_and_stay_in_a_fixed_selection_keeps_its_range() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute(
            "frame.add",
            &json!({"frame": {"x": 10, "y": 10, "width": 240, "height": 190}, "content": "text", "text": "ab ab ab ab", "caret": false}),
        )
        .unwrap();
        let story = s.doc().unwrap().doc.stories.keys().next().unwrap().0;
        let mut params = json!({"text": "ab", "scope": "selection", "story": story, "range": [3, 8]});
        assert_eq!(s.execute("edit.find", &params).unwrap()["current"], 1);
        params["replacement"] = json!("xyz");
        params["stay"] = json!(true);
        let r = s.execute("edit.replace", &params).unwrap();
        assert_eq!(r["range"], json!([3, 9]));
        assert_eq!((r["replaced"].clone(), r["count"].clone(), r["current"].clone()), (json!(1), json!(1), json!(1)));
        assert_eq!((r["start"].clone(), r["end"].clone()), (json!(3), json!(6)));
        assert_eq!(s.execute("story.get", &json!({"story": story})).unwrap()["text"], "ab xyz ab ab");
    }

    /// Text kept by Replace and stay that holds the search text without being a match ("cat" kept
    /// as "cats") is done: Find and Replace go on to the match after it, never into it.
    #[test]
    fn replace_and_stay_goes_on_after_the_kept_text() {
        let start = || {
            let mut s = Session::new();
            s.execute("file.new", &json!({})).unwrap();
            s.execute(
                "frame.add",
                &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 264}, "content": "text", "text": "cat dog cat", "caret": false}),
            )
            .unwrap();
            let sid = s.execute("file.inspect", &json!({})).unwrap()["stories"][0]["id"].as_u64().unwrap();
            assert_eq!(s.execute("edit.find", &json!({"text": "cat"})).unwrap()["current"], 1);
            let r = s.execute("edit.replace", &json!({"text": "cat", "replacement": "cats", "stay": true})).unwrap();
            assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "cats dog cat");
            assert_eq!((r["start"].clone(), r["end"].clone()), (json!(0), json!(4)), "the kept text is selected");
            assert_eq!((r["count"].clone(), r["current"].clone()), (json!(2), json!(2)), "Find goes on to the match after the kept text");
            (s, sid)
        };
        let at = |s: &Session| s.doc().unwrap().selection.text.map(|t| (t.range().start, t.range().end));
        // Find goes on to the next match after the kept text.
        let (mut s, _) = start();
        let next = s.execute("edit.find", &json!({"text": "cat"})).unwrap();
        assert_eq!((next["count"].clone(), next["current"].clone()), (json!(2), json!(2)));
        assert_eq!(at(&s), Some((9, 12)));
        // A second Replace and stay shows that match first and changes nothing ("catss" never).
        let (mut s, sid) = start();
        let again = s.execute("edit.replace", &json!({"text": "cat", "replacement": "cats", "stay": true})).unwrap();
        assert_eq!((again["replaced"].clone(), again["current"].clone()), (json!(0), json!(2)));
        assert_eq!(at(&s), Some((9, 12)));
        let third = s.execute("edit.replace", &json!({"text": "cat", "replacement": "cats", "stay": true})).unwrap();
        assert_eq!(third["replaced"], 1);
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "cats dog cats");
        // A Replace without `stay` after it goes on the same way.
        let (mut s, sid) = start();
        let on = s.execute("edit.replace", &json!({"text": "cat", "replacement": "cats"})).unwrap();
        assert_eq!((on["replaced"].clone(), on["current"].clone()), (json!(0), json!(2)));
        assert_eq!(at(&s), Some((9, 12)));
        assert_eq!(s.execute("story.get", &json!({"story": sid})).unwrap()["text"], "cats dog cat");
    }

    /// Without `stay`, a selection that holds the search text without being a match is where Find
    /// starts, as before: the match inside it is found first.
    #[test]
    fn find_from_a_selected_word_still_starts_inside_it() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        s.execute(
            "frame.add",
            &json!({"frame": {"x": 36, "y": 36, "width": 264, "height": 264}, "content": "text", "text": "cats dog cat", "caret": false}),
        )
        .unwrap();
        let story = s.doc().unwrap().doc.stories.keys().next().unwrap().0;
        s.execute("text.select", &json!({"story": story, "anchor": 0, "focus": 4})).unwrap();
        assert_eq!(s.execute("edit.find", &json!({"text": "cat"})).unwrap()["current"], 1);
    }
}

/// Objects matching Find/Change › Object criteria, in document order (nested ones included).
pub fn find_objects(d: &kition_layout_doc::Document, p: &Value) -> Vec<kition_layout_doc::ItemId> {
    let mut out = Vec::new();
    for sp in d.spreads.iter().chain(d.parents.iter()) {
        for top in &sp.items {
            top.walk(&mut |it| {
                if object_query_matches(d, p, &object_query_facts(it)) {
                    out.push(it.id);
                }
            });
        }
    }
    out
}

/// Scalar query inputs, also used to evaluate an observed query against historical facts.
pub fn object_query_facts(it: &kition_layout_doc::Item) -> Value {
    use kition_layout_doc::{Content, Shape};
    let kind = match (&it.content, it.shape) {
        (_, Shape::Group) => "group",
        (Content::Text(_), _) => "text",
        (Content::Graphic(_), _) => "graphic",
        (_, Shape::GraphicLine) => "line",
        _ => "shape",
    };
    json!({"queryFill":it.fill.swatch,"queryStroke":it.stroke.swatch,"queryStrokeWidth":it.stroke.width,
        "queryOpacity":it.opacity as f64,"queryKind":kind,"queryLayer":it.layer.0,"queryLabel":it.label})
}

pub fn object_query_matches(d: &kition_layout_doc::Document, p: &Value, facts: &Value) -> bool {
    let fill = str_param(p, "fill");
    let stroke = str_param(p, "stroke");
    let weight = p.get("strokeWidth").and_then(Value::as_f64);
    let opacity = p.get("opacity").and_then(Value::as_f64);
    let kind = str_param(p, "kind");
    let layer = p
        .get("layer")
        .filter(|v| !v.is_null())
        .and_then(|value| d.layers.iter().find(|l| value.as_u64() == Some(l.id.0) || value.as_str() == Some(l.name.as_str())).map(|l| l.id.0));
    if p.get("layer").is_some_and(|v| !v.is_null()) && layer.is_none() {
        return false;
    }
    let label = str_param(p, "label");
    fill.is_none_or(|f| facts["queryFill"] == f)
        && stroke.is_none_or(|c| facts["queryStroke"] == c && facts["queryStrokeWidth"].as_f64().is_some_and(|w| w > 0.0))
        && weight.is_none_or(|w| facts["queryStrokeWidth"].as_f64().is_some_and(|v| (v - w).abs() < 1e-6))
        && opacity.is_none_or(|o| facts["queryOpacity"].as_f64().is_some_and(|v| (v - o).abs() < 1e-3))
        && kind.is_none_or(|k| facts["queryKind"] == k)
        && layer.is_none_or(|l| facts["queryLayer"] == l)
        && label.is_none_or(|l| facts["queryLabel"] == l)
}

#[cfg(test)]
mod object_find_tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn find_and_change_objects_by_attributes() {
        let mut s = Session::new();
        s.execute("file.new", &json!({})).unwrap();
        let a =
            s.execute("frame.add", &json!({"frame": {"x": 10, "y": 10, "width": 40, "height": 40}, "content": "unassigned"})).unwrap()["id"].clone();
        let _b =
            s.execute("frame.add", &json!({"frame": {"x": 60, "y": 10, "width": 30, "height": 40}, "content": "unassigned"})).unwrap()["id"].clone();
        s.execute("object.fill", &json!({"swatch": "[Black]", "ids": [a]})).unwrap();
        s.execute("frame.add", &json!({"frame": {"x": 10, "y": 60, "width": 80, "height": 30}, "content": "text", "text": "t"})).unwrap();
        let r = s.execute("edit.findObjects", &json!({"fill": "[Black]"})).unwrap();
        assert_eq!(r["ids"], json!([a]));
        assert_eq!(s.doc().unwrap().selection.items.len(), 1, "found objects are selected");
        assert_eq!(s.execute("edit.findObjects", &json!({"kind": "text", "select": false})).unwrap()["ids"].as_array().unwrap().len(), 1);
        let c = s.execute("edit.replaceObjects", &json!({"kind": "shape", "change": {"opacity": 0.5}})).unwrap();
        assert_eq!(c["changed"], 2);
        assert_eq!(s.execute("edit.findObjects", &json!({"opacity": 0.5, "select": false})).unwrap()["ids"].as_array().unwrap().len(), 2);
    }
}
