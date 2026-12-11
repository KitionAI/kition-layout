//! A path as SVG path data (`d`), absolute, in points in the spread's space: read for every path
//! item and written by `path.add`. Smooth and corner anchors follow from the handles.

use kition_layout_geom::{Affine, PathData, Point};
use serde_json::{Value, json};

use super::values::{Res, wrong};

pub const D_FORM: &str =
    "SVG path data with M, L, H, V, C and Z (absolute or relative), one subpath, in points in the spread's space, as `M 10 10 L 100 10 L 100 80 Z`";

fn fmt(x: f64) -> String {
    let r = (x * 1000.0).round() / 1000.0;
    if r == r.trunc() { format!("{}", r as i64) } else { format!("{r}") }
}

/// The item's path in the spread's space as `d`.
pub fn d_out(path: &PathData, xf: Affine) -> String {
    let mut out = Vec::new();
    for sub in &path.subpaths {
        let pts: Vec<_> = sub.anchors.iter().map(|a| (xf * a.p, xf * a.h_in, xf * a.h_out)).collect();
        let Some(first) = pts.first() else { continue };
        out.push(format!("M {} {}", fmt(first.0.x), fmt(first.0.y)));
        let n = pts.len();
        let segs = if sub.closed { n } else { n.saturating_sub(1) };
        for i in 0..segs {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if a.2 == a.0 && b.1 == b.0 {
                out.push(format!("L {} {}", fmt(b.0.x), fmt(b.0.y)));
            } else {
                out.push(format!("C {} {} {} {} {} {}", fmt(a.2.x), fmt(a.2.y), fmt(b.1.x), fmt(b.1.y), fmt(b.0.x), fmt(b.0.y)));
            }
        }
        if sub.closed {
            out.push("Z".to_owned());
        }
    }
    out.join(" ")
}

/// `d` as `path.add`'s anchors (`[{p, in, out}]`) and whether it is closed.
pub fn d_in(param: &str, v: &Value) -> Res<(Vec<Value>, bool)> {
    let bad = || wrong(param, v, D_FORM);
    let text = v.as_str().ok_or_else(bad)?;
    let mut tokens = Vec::new();
    let mut num = String::new();
    let flush = |num: &mut String, tokens: &mut Vec<String>| {
        if !num.is_empty() {
            tokens.push(std::mem::take(num));
        }
    };
    for ch in text.chars() {
        if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
            flush(&mut num, &mut tokens);
            tokens.push(ch.to_string());
        } else if ch == ',' || ch.is_whitespace() {
            flush(&mut num, &mut tokens);
        } else if ch == '-' && !num.is_empty() && !num.ends_with(['e', 'E']) {
            flush(&mut num, &mut tokens);
            num.push(ch);
        } else {
            num.push(ch);
        }
    }
    flush(&mut num, &mut tokens);
    // Anchors as (p, in, out).
    let mut anchors: Vec<(Point, Point, Point)> = Vec::new();
    let mut closed = false;
    let mut cur = Point::new(0.0, 0.0);
    let mut i = 0;
    let mut cmd = ' ';
    let mut started = false;
    let take = |i: &mut usize, tokens: &[String]| -> Res<f64> {
        let t = tokens.get(*i).ok_or_else(bad)?;
        *i += 1;
        t.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(bad)
    };
    while i < tokens.len() {
        if let Some(c) = tokens[i].chars().next().filter(|c| c.is_ascii_alphabetic()) {
            cmd = c;
            i += 1;
            if c == 'Z' || c == 'z' {
                if closed || !started {
                    return Err(bad());
                }
                closed = true;
                continue;
            }
        }
        if closed {
            return Err(format!("invalid-params: `{param}` has more than one subpath: {D_FORM}"));
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { Point::new(0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                if started {
                    return Err(format!("invalid-params: `{param}` has more than one subpath: {D_FORM}"));
                }
                let (x, y) = (take(&mut i, &tokens)?, take(&mut i, &tokens)?);
                cur = Point::new(base.x + x, base.y + y);
                anchors.push((cur, cur, cur));
                started = true;
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' | 'H' | 'V' if started => {
                let up = cmd.to_ascii_uppercase();
                let (x, y) = match up {
                    'L' => (base.x + take(&mut i, &tokens)?, base.y + take(&mut i, &tokens)?),
                    'H' => (base.x + take(&mut i, &tokens)?, cur.y),
                    _ => (cur.x, base.y + take(&mut i, &tokens)?),
                };
                cur = Point::new(x, y);
                anchors.push((cur, cur, cur));
            }
            'C' if started => {
                let mut n = [0.0; 6];
                for x in &mut n {
                    *x = take(&mut i, &tokens)?;
                }
                let c1 = Point::new(base.x + n[0], base.y + n[1]);
                let c2 = Point::new(base.x + n[2], base.y + n[3]);
                cur = Point::new(base.x + n[4], base.y + n[5]);
                if let Some(last) = anchors.last_mut() {
                    last.2 = c1;
                }
                anchors.push((cur, c2, cur));
            }
            _ => return Err(bad()),
        }
    }
    // A closed path that ends where it starts: the last anchor is the first one.
    if closed && anchors.len() > 2 {
        let (first, last) = (anchors[0], anchors[anchors.len() - 1]);
        if (first.0.x - last.0.x).abs() < 1e-9 && (first.0.y - last.0.y).abs() < 1e-9 {
            anchors[0].1 = last.1;
            anchors.pop();
        }
    }
    if anchors.len() < 2 {
        return Err(format!("invalid-params: `{param}` is {v}: a path has at least two points; {D_FORM}"));
    }
    let pt = |p: Point| json!([p.x, p.y]);
    Ok((anchors.into_iter().map(|(p, h_in, h_out)| json!({"p": pt(p), "in": pt(h_in), "out": pt(h_out)})).collect(), closed))
}
