//! Layout menu and Pages/Layers panels: pages, spreads, parents, margins & columns, layers.

use kition_layout_doc::stored::page_edges;
use kition_layout_doc::{LAYER_COLORS, Layer, LayerId, Margins, SpreadId};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_doc, ok, str_param};
use crate::Result;

/// The members of a page's margins, bleed and slug.
const EDGES: [&str; 4] = ["top", "bottom", "inside", "outside"];

/// Each page's margin box, by spread and page id.
fn margin_boxes(d: &kition_layout_doc::Document) -> Vec<(kition_layout_doc::SpreadRef, kition_layout_doc::PageId, kition_layout_geom::Rect)> {
    d.spread_refs()
        .filter_map(|r| d.spread(r).map(|sp| (r, sp)))
        .flat_map(|(r, sp)| sp.pages.iter().map(move |pg| (r, pg.id, pg.margin_rect())))
        .collect()
}

/// Layout Adjustment: objects on each page move and resize from its old margin box to its new
/// one (content keeps its size; frames that auto-fit refit).
fn adjust_layout(
    d: &mut kition_layout_doc::Document,
    before: &[(kition_layout_doc::SpreadRef, kition_layout_doc::PageId, kition_layout_geom::Rect)],
) {
    use kition_layout_geom::Affine;
    let after = margin_boxes(d);
    for (r, pid, old) in before {
        let Some((_, _, new)) = after.iter().find(|(r2, p2, _)| r2 == r && p2 == pid) else { continue };
        if old == new || old.width() < 1e-6 || old.height() < 1e-6 {
            continue;
        }
        let m = Affine::translate((new.x0, new.y0))
            * Affine::scale_non_uniform(new.width() / old.width(), new.height() / old.height())
            * Affine::translate((-old.x0, -old.y0));
        let Some(sp) = d.spread(*r) else { continue };
        // The page's objects (by centre, measured against the old boxes).
        let ids: Vec<kition_layout_doc::ItemId> = sp
            .items
            .iter()
            .filter(|it| {
                let c = it.bounds().center();
                // Pages share a spread side by side: the margin box's page is the one under the centre's x.
                before
                    .iter()
                    .filter(|(r2, _, _)| r2 == r)
                    .min_by(|a, b| dist(a.2, c.x).total_cmp(&dist(b.2, c.x)))
                    .is_some_and(|(_, p2, _)| p2 == pid)
            })
            .map(|it| it.id)
            .collect();
        for id in ids {
            let Some(it) = d.item_mut(id) else { continue };
            if matches!(it.content, kition_layout_doc::Content::Group { .. }) {
                it.xf = m * it.xf;
            } else {
                let inner = it.xf.inverse() * m * it.xf;
                it.path.transform(inner);
                let ib = it.inner_bounds();
                if let kition_layout_doc::Content::Graphic(g) = &mut it.content {
                    // Content keeps its size but moves with the frame; auto-fit refits.
                    let o = inner * kition_layout_geom::Point::ZERO;
                    g.xf = Affine::translate(o.to_vec2()) * g.xf;
                    if let Some(xf) = g.fitted(ib, g.auto_fit) {
                        g.xf = xf;
                    }
                }
            }
        }
    }
}

/// Horizontal distance from `x` to a margin box (0 inside).
fn dist(r: kition_layout_geom::Rect, x: f64) -> f64 {
    if x < r.x0 {
        r.x0 - x
    } else if x > r.x1 {
        x - r.x1
    } else {
        0.0
    }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "layout.pages.insert",
            "Insert Pages…",
            ["Layout", "Pages"],
            Some("Cmd+Shift+P"),
            "{count?: 1, after?: page index (default: last), parent?: \"A\"|null}",
            has_doc,
            |s, p| {
                let count = p.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 9999) as usize;
                let st = s.doc()?;
                let n = st.doc.page_count();
                let after = p.get("after").and_then(Value::as_u64).map(|v| v as usize).unwrap_or(n - 1);
                let parent = parent_ref(&st.doc, p.get("parent")).unwrap_or_else(|| st.doc.parents.first().map(|x| x.id));
                s.edit(|d, _| {
                    let ids = d.insert_pages(Some(after), count, parent)?;
                    Ok(json!({"pages": ids.len(), "total": d.page_count()}))
                })
            }
        ),
        cmd!(
            "layout.rotateSpreadView",
            "Rotate Spread",
            [],
            None,
            "{spread?: index (0), angle: 90 (clockwise) | -90 | 180 | 0 (clear)} — turn one spread on screen (output is unaffected)",
            has_doc,
            |s, p| {
                let si = p.get("spread").and_then(Value::as_u64).unwrap_or(0) as usize;
                let angle = p.get("angle").and_then(Value::as_i64).unwrap_or(90);
                s.edit(|d, _| {
                    let sp = d.spreads.get_mut(si).ok_or_else(|| bad("layout.rotateSpreadView", "no such spread"))?;
                    let pg = std::sync::Arc::make_mut(sp).pages.first_mut().ok_or_else(|| bad("layout.rotateSpreadView", "empty spread"))?;
                    pg.view_rotation = if angle == 0 { 0 } else { ((pg.view_rotation as i64 + angle.div_euclid(90)).rem_euclid(4)) as u8 };
                    Ok(json!({"rotation": pg.view_rotation as u32 * 90}))
                })
            }
        ),
        cmd!("layout.pages.delete", "Delete Pages", ["Layout", "Pages"], None, "{pages: [index]}", has_doc, |s, p| {
            let pages: Vec<usize> = p
                .get("pages")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect())
                .unwrap_or_default();
            s.edit(|d, sel| {
                d.delete_pages(&pages)?;
                sel.items.retain(|i| d.item(*i).is_some());
                sel.text = sel.text.filter(|t| d.story(t.story).is_some());
                ok()
            })
        }),
        cmd!("layout.pages.move", "Move Pages…", ["Layout", "Pages"], None, "{from, to}", has_doc, |s, p| {
            let from = p.get("from").and_then(Value::as_u64).ok_or_else(|| bad("layout.pages.move", "missing from"))? as usize;
            let to = p.get("to").and_then(Value::as_u64).ok_or_else(|| bad("layout.pages.move", "missing to"))? as usize;
            s.edit(|d, _| {
                d.move_page(from, to)?;
                ok()
            })
        }),
        cmd!("layout.pages.duplicateSpread", "Duplicate Spread", ["Layout", "Pages"], None, "{spread}", has_doc, |s, p| {
            let si = p.get("spread").and_then(Value::as_u64).unwrap_or(0) as usize;
            s.edit(|d, _| {
                let sp = d.spreads.get(si).cloned().ok_or_else(|| bad("layout.pages.duplicateSpread", "no such spread"))?;
                let after = d.first_page_of_spread(si) + sp.pages.len() - 1;
                let parent = sp.pages.first().and_then(|p| p.parent);
                d.insert_pages(Some(after), sp.pages.len(), parent)?;
                // Copy items onto the new spread(s) at the same positions.
                let src = d.clone();
                let ids: Vec<_> = sp.items.iter().map(|i| i.id).collect();
                let (nsi, _) = d.page_loc(after + 1).ok_or_else(|| bad("layout.pages.duplicateSpread", "insert failed"))?;
                super::object::duplicate_from(d, &src, &ids, kition_layout_doc::SpreadRef::Doc(nsi), kition_layout_geom::Vec2::ZERO)?;
                ok()
            })
        }),
        cmd!(
            "layout.pages.applyParent",
            "Apply Parent to Pages…",
            ["Layout", "Pages"],
            None,
            "{pages: [number] (from 1, as layout.section and frame.thread count), parent: \"A\"|null}",
            has_doc,
            |s, p| {
                let mut pages: Vec<usize> = Vec::new();
                for v in p.get("pages").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
                    let number =
                        v.as_u64().filter(|n| *n >= 1).ok_or_else(|| bad("layout.pages.applyParent", format!("pages count from 1, not {v}")))?;
                    let count = s.doc()?.doc.page_count();
                    if number as usize > count {
                        return Err(bad("layout.pages.applyParent", format!("no page {number} (the document has {count})")));
                    }
                    pages.push(number as usize - 1);
                }
                let parent = parent_ref(&s.doc()?.doc, p.get("parent")).unwrap_or(None);
                s.edit(|d, _| {
                    d.apply_parent(&pages, parent)?;
                    ok()
                })
            }
        ),
        cmd!("layout.parents.new", "New Parent…", ["Layout", "Pages"], None, "{prefix?, name?: \"Parent\"}", has_doc, |s, p| {
            let name = str_param(p, "name").unwrap_or("Parent").to_string();
            let prefix = match p.get("prefix") {
                None | Some(Value::Null) => None,
                Some(v) => Some(free_prefix(&s.doc()?.doc, v, None, "layout.parents.new")?),
            };
            s.edit(|d, _| {
                let prefix = prefix.unwrap_or_else(|| d.next_parent_prefix());
                let m = d.page(0).map(|p| (p.columns.count, p.columns.gutter, p.margins)).unwrap_or((1, 12.0, Margins::uniform(36.0)));
                let id = d.add_parent(&prefix, &name, m.0, m.1, m.2);
                Ok(json!({"id": id.0, "prefix": prefix}))
            })
        }),
        cmd!(
            "layout.parents.set",
            "Parent Page Options…",
            [],
            None,
            "{parent: \"A\" (prefix or label), prefix?, name?, basedOn?: parent | null (none), pages?: 1–10} — renames a parent, bases it on another parent (whose objects then show under its own), or sets how many pages it has (objects on pages taken away go with them) → {prefix, name, label}",
            has_doc,
            set_parent
        ),
        cmd!(
            "layout.parents.duplicate",
            "Duplicate Parent Spread",
            [],
            None,
            "{parent: \"A\" (prefix or label)} — a copy of the parent and its objects with the next free prefix, based on the same parent → {id, prefix}",
            has_doc,
            duplicate_parent
        ),
        cmd!(
            "layout.parents.delete",
            "Delete Parent Spread",
            [],
            None,
            "{parent: \"A\" (prefix or label), replaceWith?: parent | null (default: none)} — deletes the parent and its objects; the pages using it, and the parents based on it, take `replaceWith` → {deleted, pages}",
            has_doc,
            delete_parent
        ),
        cmd!(noundo "layout.parents.edit", "Edit Parents", [], None, "{on: bool} — show parent spreads on the canvas", has_doc, |s, p| {
            let st = s.doc_mut()?;
            st.editing_parents = p.get("on").and_then(Value::as_bool).unwrap_or(!st.editing_parents);
            st.selection = Default::default();
            st.revision += 1;
            ok()
        }),
        cmd!(
            "layout.marginsAndColumns",
            "Margins and Columns…",
            ["Layout"],
            None,
            "{pages?: [index] (default all), margins?: number|{top,bottom,inside,outside}, columns?, gutter?, adjustLayout?: bool (objects follow the margins)}",
            has_doc,
            |s, p| {
                let margins = super::sides_checked("layout.marginsAndColumns", p, "margins", EDGES)?.cloned();
                let pages: Option<Vec<usize>> =
                    p.get("pages").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect());
                let p = p.clone();
                let adjust = p.get("adjustLayout").and_then(Value::as_bool).unwrap_or(false);
                // Editing parents (the canvas shows the parent spreads), the parents' pages take
                // the margins and columns, as the pages the person sees (`pages` counts them in
                // the parents' order).
                let parents = s.doc()?.editing_parents;
                s.edit(|d, _| {
                    let before = (adjust && !parents).then(|| margin_boxes(d));
                    let locs: Vec<(usize, usize)> = if parents {
                        d.parents.iter().enumerate().flat_map(|(si, sp)| (0..sp.pages.len()).map(move |pi| (si, pi))).collect()
                    } else {
                        (0..d.page_count()).filter_map(|abs| d.page_loc(abs)).collect()
                    };
                    let chosen: Vec<(usize, usize)> = match &pages {
                        Some(list) if parents => list.iter().filter_map(|i| locs.get(*i).copied()).collect(),
                        Some(list) => list.iter().filter_map(|abs| d.page_loc(*abs)).collect(),
                        None => locs,
                    };
                    for (si, pi) in chosen {
                        let spreads = if parents { &mut d.parents } else { &mut d.spreads };
                        let Some(spread) = spreads.get_mut(si) else { continue };
                        let Some(pg) = std::sync::Arc::make_mut(spread).pages.get_mut(pi) else { continue };
                        if let Some(m) = margins.as_ref() {
                            let now = [pg.margins.top, pg.margins.bottom, pg.margins.inside, pg.margins.outside];
                            if let Some([top, bottom, inside, outside]) = page_edges::param(m, now) {
                                pg.margins = Margins { top, bottom, inside, outside };
                            }
                        }
                        if let Some(c) = p.get("columns").and_then(Value::as_u64) {
                            pg.columns.count = (c as u32).clamp(1, 216);
                        }
                        if let Some(g) = p.get("gutter").and_then(Value::as_f64) {
                            pg.columns.gutter = g.max(0.0);
                        }
                    }
                    if let Some(b) = before {
                        adjust_layout(d, &b);
                    }
                    ok()
                })
            }
        ),
        cmd!(
            "layout.documentSetup",
            "Document Setup…",
            ["File"],
            Some("Cmd+Alt+P"),
            "{width?, height?, pages?: count, startPage?: n, facingPages?, binding?: leftToRight|rightToLeft, intent?: print|web|mobile, bleed?, slug?: n | {top, bottom, inside, outside} (an edge left out keeps its value), adjustLayout?: bool (objects follow the new page size)} → the document setup",
            has_doc,
            |s, p| {
                let p = p.clone();
                if p.as_object().is_none_or(|o| o.is_empty()) {
                    return Ok(document_setup(&s.doc()?.doc));
                }
                const ID: &str = "layout.documentSetup";
                let (bleed, slug) = s.doc().map(|st| (st.doc.settings.bleed, st.doc.settings.slug)).unwrap_or_default();
                let edges = |k: &str, base: [f64; 4]| -> Result<Option<[f64; 4]>> {
                    Ok(super::sides_checked(ID, &p, k, EDGES)?.and_then(|v| page_edges::param(v, base)).map(|v| v.map(|e| e.max(0.0))))
                };
                let (bleed, slug) = (edges("bleed", bleed)?, edges("slug", slug)?);
                let intent: Option<kition_layout_doc::Intent> = super::choice_param(ID, &p, "intent", "print, web, mobile")?;
                let binding = match p.get("binding").filter(|v| !v.is_null()) {
                    None => None,
                    Some(v) if v == "leftToRight" => Some(false),
                    Some(v) if v == "rightToLeft" => Some(true),
                    Some(v) => return Err(bad(ID, format!("`binding` is one of leftToRight, rightToLeft, not {v}"))),
                };
                let pages = p.get("pages").and_then(Value::as_u64).map(|n| n.clamp(1, 9999) as usize);
                let adjust = p.get("adjustLayout").and_then(Value::as_bool).unwrap_or(false);
                s.edit(|d, _| {
                    let before = adjust.then(|| margin_boxes(d));
                    if let Some(f) = p.get("facingPages").and_then(Value::as_bool) {
                        d.settings.facing_pages = f;
                        d.refit_parents();
                    }
                    if let Some(b) = binding {
                        d.settings.right_to_left_binding = b;
                    }
                    if let Some(b) = bleed {
                        d.settings.bleed = b;
                    }
                    if let Some(b) = slug {
                        d.settings.slug = b;
                    }
                    if let Some(i) = intent {
                        d.settings.intent = i;
                    }
                    if let Some(n) = p.get("startPage").and_then(Value::as_u64) {
                        if !d.sections.iter().any(|x| x.start == 0) {
                            d.sections.insert(
                                0,
                                kition_layout_doc::Section {
                                    start: 0,
                                    start_number: None,
                                    style: Default::default(),
                                    prefix: String::new(),
                                    marker: String::new(),
                                    include_prefix: false,
                                },
                            );
                        }
                        if let Some(first) = d.sections.iter_mut().find(|x| x.start == 0) {
                            first.start_number = Some(n.max(1) as u32);
                        }
                    }
                    // Number of Pages: add at the end (with the last page's parent) or remove from the end.
                    if let Some(n) = pages {
                        let have = d.page_count();
                        if n > have {
                            let parent = d.page_loc(have - 1).and_then(|(si, pi)| d.spreads[si].pages[pi].parent);
                            d.insert_pages(Some(have - 1), n - have, parent)?;
                        } else if n < have {
                            d.delete_pages(&(n..have).collect::<Vec<_>>())?;
                        }
                    }
                    let w = p.get("width").and_then(Value::as_f64);
                    let h = p.get("height").and_then(Value::as_f64);
                    // Pages with a liquid rule re-flow their objects (Adjust Layout aside).
                    let liquid_before: Vec<(usize, usize, kition_layout_geom::Rect)> = if adjust {
                        vec![]
                    } else {
                        d.spreads
                            .iter()
                            .enumerate()
                            .flat_map(|(si, sp)| {
                                sp.pages.iter().enumerate().filter(|(_, pg)| !pg.liquid.is_off()).map(move |(pi, pg)| (si, pi, pg.bounds()))
                            })
                            .collect()
                    };
                    if w.is_some() || h.is_some() {
                        d.settings.page_width = w.unwrap_or(d.settings.page_width);
                        d.settings.page_height = h.unwrap_or(d.settings.page_height);
                        for sp in d.spreads.iter_mut().chain(d.parents.iter_mut()) {
                            let sp = std::sync::Arc::make_mut(sp);
                            for pg in &mut sp.pages {
                                pg.width = d.settings.page_width;
                                pg.height = d.settings.page_height;
                            }
                            sp.relayout();
                        }
                    }
                    d.repaginate();
                    if let Some(b) = before {
                        adjust_layout(d, &b);
                    }
                    for (si, pi, old) in liquid_before {
                        super::liquid::apply(d, kition_layout_doc::SpreadRef::Doc(si), pi, old);
                    }
                    Ok(document_setup(d))
                })
            }
        ),
        cmd!(
            "layout.pages.toSpread",
            "Add Page to Spread",
            ["Layout", "Pages"],
            None,
            "{page (1-based), spread (0-based)} — the page joins that spread (up to 10 pages; the spread stops shuffling)",
            has_doc,
            |s, p| {
                let page =
                    p.get("page").and_then(Value::as_u64).filter(|n| *n >= 1).ok_or_else(|| bad("layout.pages.toSpread", "missing page"))? as usize;
                let spread = p.get("spread").and_then(Value::as_u64).ok_or_else(|| bad("layout.pages.toSpread", "missing spread"))? as usize;
                s.edit(|d, _| {
                    d.page_to_spread(page - 1, spread)?;
                    Ok(json!({"spreads": d.spreads.len()}))
                })
            }
        ),
        cmd!(
            "layout.spreadShuffle",
            "Allow Selected Spread to Shuffle",
            ["Layout", "Pages"],
            None,
            "{spread (0-based), allow: bool} — off keeps the spread's pages together when pages are added or removed",
            has_doc,
            |s, p| {
                let si = p.get("spread").and_then(Value::as_u64).unwrap_or(0) as usize;
                let allow = p.get("allow").and_then(Value::as_bool).unwrap_or(true);
                s.edit(|d, _| {
                    let sp = d.spreads.get_mut(si).ok_or_else(|| bad("layout.spreadShuffle", "no such spread"))?;
                    std::sync::Arc::make_mut(sp).allow_shuffle = allow;
                    if allow {
                        d.repaginate();
                    }
                    ok()
                })
            }
        ),
        cmd!(
            "layout.pageSize",
            "Page Size",
            [],
            None,
            "{pages: [1-based page numbers], width?, height?, preset?: \"A4\"|\"Letter\"|…} — pages of their own size (Page tool); objects on the pages keep their place on them",
            has_doc,
            page_size
        ),
        cmd!(
            "layout.section",
            "Numbering & Section Options…",
            ["Layout"],
            None,
            "{page (1-based; starts a section there), startNumber?: n|null (continue), style?: arabic|upperRoman|lowerRoman|upperLetters|lowerLetters, prefix?, includePrefix?, marker?, remove?: bool}",
            has_doc,
            |s, p| {
                let page = p.get("page").and_then(Value::as_u64).ok_or_else(|| bad("layout.section", "missing page"))? as usize;
                let n = s.doc()?.doc.page_count();
                if page == 0 || page > n {
                    return Err(bad("layout.section", format!("no page {page}")));
                }
                let start = page - 1;
                let p = p.clone();
                s.edit(|d, _| {
                    if p.get("remove").and_then(Value::as_bool).unwrap_or(false) && start != 0 {
                        d.sections.retain(|x| x.start != start);
                        return ok();
                    }
                    let mut sec = d.sections.iter().find(|x| x.start == start).cloned().unwrap_or(kition_layout_doc::Section {
                        start,
                        start_number: None,
                        style: Default::default(),
                        prefix: String::new(),
                        marker: String::new(),
                        include_prefix: false,
                    });
                    match p.get("startNumber") {
                        Some(Value::Null) => sec.start_number = None,
                        Some(v) => sec.start_number = v.as_u64().map(|v| v.max(1) as u32),
                        None => {}
                    }
                    if let Some(v) = p.get("style") {
                        sec.style = serde_json::from_value(v.clone()).map_err(|e| bad("layout.section", e.to_string()))?;
                    }
                    if let Some(v) = p.get("prefix").and_then(Value::as_str) {
                        sec.prefix = v.into();
                    }
                    if let Some(v) = p.get("includePrefix").and_then(Value::as_bool) {
                        sec.include_prefix = v;
                    }
                    if let Some(v) = p.get("marker").and_then(Value::as_str) {
                        sec.marker = v.into();
                    }
                    d.sections.retain(|x| x.start != start);
                    d.sections.push(sec);
                    d.sections.sort_by_key(|x| x.start);
                    Ok(json!({"names": (0..d.page_count()).map(|i| d.page_name(i)).collect::<Vec<_>>()}))
                })
            }
        ),
        cmd!("layer.move", "Move Layer", [], None, "{id, to: index (0 = top/frontmost)}", has_doc, |s, p| {
            let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
            let to = p.get("to").and_then(Value::as_u64).unwrap_or(0) as usize;
            s.edit(|d, _| {
                let i = d.layers.iter().position(|l| l.id == id).ok_or_else(|| bad("layer.move", "no such layer"))?;
                let l = d.layers.remove(i);
                let to = to.min(d.layers.len());
                d.layers.insert(to, l);
                ok()
            })
        }),
        cmd!(noundo "layer.selectItems", "Select All on Layer", [], None, "{id}", has_doc, |s, p| {
            let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
            let st = s.doc_mut()?;
            let ids: Vec<_> = st.doc.spreads.iter().flat_map(|sp| sp.items.iter().filter(|i| i.layer == id && !i.locked).map(|i| i.id)).collect();
            st.selection = kition_layout_doc::Selection::items(ids);
            st.revision += 1;
            ok()
        }),
        cmd!("layer.new", "New Layer…", [], None, "{name?}", has_doc, |s, p| {
            let name = str_param(p, "name").map(str::to_string);
            let r = s.edit(|d, _| {
                let id = LayerId(d.alloc());
                let n = d.layers.len();
                let name = name.clone().unwrap_or_else(|| format!("Layer {}", n + 1));
                d.layers.insert(
                    0,
                    Layer {
                        id,
                        name,
                        color: LAYER_COLORS[n % LAYER_COLORS.len()].1,
                        hidden: false,
                        locked: false,
                        printable: true,
                        show_guides: true,
                        suppress_wrap_when_hidden: false,
                    },
                );
                Ok(id)
            })?;
            s.doc_mut()?.active_layer = r;
            Ok(json!({"id": r.0}))
        }),
        cmd!("layer.set", "Layer Options…", [], None, "{id, name?, hidden?, locked?, printable?, color?: [r,g,b]}", has_doc, |s, p| {
            let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
            let p = p.clone();
            s.edit(|d, _| {
                let l = d.layer_mut(id).ok_or_else(|| bad("layer.set", "no such layer"))?;
                if let Some(v) = p.get("name").and_then(Value::as_str) {
                    l.name = v.into();
                }
                if let Some(v) = p.get("hidden").and_then(Value::as_bool) {
                    l.hidden = v;
                }
                if let Some(v) = p.get("locked").and_then(Value::as_bool) {
                    l.locked = v;
                }
                if let Some(v) = p.get("printable").and_then(Value::as_bool) {
                    l.printable = v;
                }
                if let Some(c) = p.get("color").and_then(|c| serde_json::from_value(c.clone()).ok()) {
                    l.color = c;
                }
                ok()
            })
        }),
        cmd!("layer.delete", "Delete Layer", [], None, "{id}", has_doc, |s, p| {
            let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
            s.edit(|d, sel| {
                if d.layer(id).is_none() {
                    return Err(bad("layer.delete", "no such layer"));
                }
                if d.layers.len() < 2 {
                    return Err(bad("layer.delete", "a document needs at least one layer"));
                }
                for i in d.layer_items(id) {
                    let _ = d.remove_item(i);
                }
                d.layers.retain(|l| l.id != id);
                leave_no_layer_behind(d, d.default_layer());
                *sel = Default::default();
                ok()
            })
        }),
        cmd!(
            "layer.merge",
            "Merge Layers",
            [],
            None,
            "{ids: [layer ids], into?: layer id (default: the first)} — their objects move to `into`, the other layers are deleted",
            has_doc,
            |s, p| {
                let ids: Vec<LayerId> =
                    p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(LayerId).collect()).unwrap_or_default();
                let into = p
                    .get("into")
                    .and_then(Value::as_u64)
                    .map(LayerId)
                    .or_else(|| ids.first().copied())
                    .ok_or_else(|| bad("layer.merge", "no layers"))?;
                s.edit(|d, _| {
                    if d.layer(into).is_none() || ids.iter().any(|l| d.layer(*l).is_none()) {
                        return Err(bad("layer.merge", "no such layer"));
                    }
                    let gone: Vec<LayerId> = ids.iter().copied().filter(|l| *l != into).collect();
                    d.layers.retain(|l| !gone.contains(&l.id));
                    leave_no_layer_behind(d, into);
                    Ok(json!({"merged": gone.len()}))
                })
            }
        ),
        cmd!("layer.deleteUnused", "Delete Unused Layers", [], None, "{} — layers without objects (one layer always stays)", has_doc, |s, _| {
            s.edit(|d, _| {
                let used: std::collections::HashSet<LayerId> =
                    d.spreads.iter().chain(d.parents.iter()).flat_map(|sp| sp.items.iter().map(|i| i.layer)).collect();
                let before = d.layers.len();
                if used.is_empty() {
                    // Nothing anywhere: keep the first layer.
                    d.layers.truncate(1);
                } else {
                    d.layers.retain(|l| used.contains(&l.id));
                }
                leave_no_layer_behind(d, d.default_layer());
                Ok(json!({"deleted": before - d.layers.len()}))
            })
        }),
        cmd!(
            "layer.others",
            "Hide/Lock Others",
            [],
            None,
            "{id, hidden?: bool, locked?: bool, show?: true (Show All Layers), unlock?: true (Unlock All Layers)} — Hide Others / Lock Others: every layer but `id` becomes hidden or locked",
            has_doc,
            |s, p| {
                let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
                let f = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
                let (hide, lock, show, unlock) = (f("hidden"), f("locked"), f("show"), f("unlock"));
                s.edit(|d, _| {
                    for l in &mut d.layers {
                        if show {
                            l.hidden = false;
                        }
                        if unlock {
                            l.locked = false;
                        }
                        if l.id != id {
                            if hide {
                                l.hidden = true;
                            }
                            if lock {
                                l.locked = true;
                            }
                        }
                    }
                    ok()
                })
            }
        ),
        cmd!(noundo "layer.activate", "Set Active Layer", [], None, "{id}", has_doc, |s, p| {
            let id = LayerId(p.get("id").and_then(Value::as_u64).unwrap_or(0));
            let st = s.doc_mut()?;
            if st.doc.layer(id).is_none() {
                return Err(bad("layer.activate", "no such layer"));
            }
            st.active_layer = id;
            st.revision += 1;
            ok()
        }),
    ]
}

/// Moves what still names a layer the document no longer has to `to`: objects, those in groups and
/// in text too, and guides.
fn leave_no_layer_behind(d: &mut kition_layout_doc::Document, to: LayerId) {
    let kept: std::collections::HashSet<LayerId> = d.layers.iter().map(|l| l.id).collect();
    d.for_each_item_mut(&mut |it| {
        if !kept.contains(&it.layer) {
            it.layer = to;
        }
    });
    for sp in d.spreads.iter_mut().chain(&mut d.parents) {
        let guides = std::sync::Arc::make_mut(sp).pages.iter_mut().flat_map(|page| &mut page.guides);
        for layer in guides.filter_map(|guide| guide.layer.as_mut()).filter(|layer| !kept.contains(layer)) {
            *layer = to;
        }
    }
}

/// `"A"` → that parent's id; `null` → Some(None) (= [None]); missing → None (use default).
pub fn parent_ref(d: &kition_layout_doc::Document, v: Option<&Value>) -> Option<Option<SpreadId>> {
    match v? {
        Value::Null => Some(None),
        Value::String(s) if s == "[None]" => Some(None),
        Value::String(s) => Some(d.parents.iter().find(|p| p.parent.as_ref().is_some_and(|i| i.prefix == *s || i.label() == *s)).map(|p| p.id)),
        _ => None,
    }
}

/// The parent a parameter names (its prefix or its label); an error when it names none.
fn named_parent(d: &kition_layout_doc::Document, v: Option<&Value>, id: &str) -> Result<SpreadId> {
    match parent_ref(d, v) {
        Some(Some(parent)) => Ok(parent),
        _ => Err(bad(id, format!("no parent {}", v.map_or_else(|| "given".to_string(), Value::to_string)))),
    }
}

/// A parent parameter that may also be `null` (no parent): `None` when absent.
fn parent_or_none(d: &kition_layout_doc::Document, v: Option<&Value>, id: &str) -> Result<Option<Option<SpreadId>>> {
    match v {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(other) => match parent_ref(d, Some(other)) {
            Some(found @ Some(_)) => Ok(Some(found)),
            Some(None) => Ok(Some(None)),
            None => Err(bad(id, format!("no parent {other}"))),
        },
    }
}

/// A prefix for `parent` (`None`: a new one): pages and commands name a parent by it, so no other
/// has it.
fn free_prefix(d: &kition_layout_doc::Document, v: &Value, parent: Option<SpreadId>, id: &str) -> Result<String> {
    let text = v.as_str().map(str::trim).unwrap_or_default();
    // Prefixes are one to four characters; a hyphen would split the label.
    if text.is_empty() || text.chars().count() > 4 || text.contains('-') || text.starts_with('[') {
        return Err(bad(id, "a prefix is 1 to 4 characters, without a hyphen"));
    }
    if d.parents.iter().any(|other| Some(other.id) != parent && other.parent.as_ref().is_some_and(|info| info.prefix == text)) {
        return Err(bad(id, format!("another parent has the prefix `{text}`")));
    }
    Ok(text.to_string())
}

/// Parent Page Options: a parent's prefix and name, the parent it is based on, its page count.
fn set_parent(s: &mut crate::Session, p: &Value) -> Result<Value> {
    const ID: &str = "layout.parents.set";
    let d = &s.doc()?.doc;
    let id = named_parent(d, p.get("parent"), ID)?;
    let based = parent_or_none(d, p.get("basedOn"), ID)?;
    let prefix = match p.get("prefix") {
        None => None,
        Some(v) => Some(free_prefix(d, v, Some(id), ID)?),
    };
    let name = match p.get("name") {
        None => None,
        Some(v) => {
            let text = v.as_str().map(str::trim).unwrap_or_default();
            if text.is_empty() {
                return Err(bad(ID, "a parent needs a name"));
            }
            Some(text.to_string())
        }
    };
    if let Some(Some(base)) = based
        && d.parent_basis_cycles(id, base)
    {
        return Err(bad(ID, "a parent can't be based on itself or on a parent based on it"));
    }
    let pages = match p.get("pages") {
        None => None,
        Some(v) => Some(v.as_u64().filter(|n| (1..=10).contains(n)).ok_or_else(|| bad(ID, "a parent has 1 to 10 pages"))? as usize),
    };
    s.edit(|d, sel| {
        let pi = d.parent_index(id).ok_or_else(|| bad(ID, "no such parent"))?;
        if let Some(n) = pages {
            resize_parent(d, pi, n)?;
            sel.items.retain(|i| d.item(*i).is_some());
        }
        let sp = d.parents.get_mut(pi).ok_or_else(|| bad(ID, "no such parent"))?;
        let sp = std::sync::Arc::make_mut(sp);
        let info = sp.parent.get_or_insert_with(|| kition_layout_doc::ParentInfo { prefix: String::new(), name: String::new(), based_on: None });
        if let Some(text) = &prefix {
            info.prefix = text.clone();
        }
        if let Some(text) = &name {
            info.name = text.clone();
        }
        if let Some(base) = based {
            info.based_on = base;
        }
        Ok(json!({"prefix": info.prefix, "name": info.name, "label": info.label()}))
    })
}

/// Give parent spread `pi` `n` pages: new pages copy its last page; pages taken away from the end
/// take the objects on them. In a facing document the first page is a left page, the rest right.
fn resize_parent(d: &mut kition_layout_doc::Document, pi: usize, n: usize) -> Result<()> {
    use kition_layout_doc::PageSide;
    let have = d.parents.get(pi).map_or(0, |sp| sp.pages.len());
    if n == have {
        return Ok(());
    }
    if n < have {
        let Some(sp) = d.parents.get(pi) else { return Ok(()) };
        let doomed: Vec<kition_layout_doc::ItemId> =
            sp.items.iter().filter(|it| sp.page_at_x(it.bounds().center().x).is_some_and(|at| at >= n)).map(|it| it.id).collect();
        for item in doomed {
            let _ = d.remove_item(item);
        }
    }
    let fresh: Vec<kition_layout_doc::PageId> = (have..n).map(|_| kition_layout_doc::PageId(d.alloc())).collect();
    let facing = d.settings.facing_pages;
    let sp = d.parents.get_mut(pi).ok_or_else(|| bad("layout.parents.set", "no such parent"))?;
    let sp = std::sync::Arc::make_mut(sp);
    if n < have {
        sp.pages.truncate(n);
    } else if let Some(last) = sp.pages.last().cloned() {
        for id in fresh {
            let mut page = last.clone();
            page.id = id;
            page.guides.clear();
            sp.pages.push(page);
        }
    }
    let count = sp.pages.len();
    for (i, page) in sp.pages.iter_mut().enumerate() {
        page.side = match (facing, i, count) {
            (false, _, _) => PageSide::Single,
            (true, 0, 1) => PageSide::Right,
            (true, 0, _) => PageSide::Left,
            (true, _, _) => PageSide::Right,
        };
    }
    sp.relayout();
    Ok(())
}

/// Duplicate Parent Spread: a copy with the next free prefix, its objects copied.
fn duplicate_parent(s: &mut crate::Session, p: &Value) -> Result<Value> {
    const ID: &str = "layout.parents.duplicate";
    let id = named_parent(&s.doc()?.doc, p.get("parent"), ID)?;
    s.edit(|d, _| {
        let pi = d.parent_index(id).ok_or_else(|| bad(ID, "no such parent"))?;
        let from = d.parents.get(pi).cloned().ok_or_else(|| bad(ID, "no such parent"))?;
        let prefix = d.next_parent_prefix();
        let nid = SpreadId(d.alloc());
        let mut sp = (*from).clone();
        sp.id = nid;
        sp.items.clear();
        let info = from.parent.clone();
        sp.parent = Some(kition_layout_doc::ParentInfo {
            prefix: prefix.clone(),
            name: info.as_ref().map_or_else(|| "Parent".to_string(), |i| i.name.clone()),
            based_on: info.and_then(|i| i.based_on),
        });
        for page in &mut sp.pages {
            page.id = kition_layout_doc::PageId(d.alloc());
        }
        d.parents.push(std::sync::Arc::new(sp));
        let at = d.parents.len() - 1;
        let src = d.clone();
        let ids: Vec<_> = from.items.iter().map(|it| it.id).collect();
        super::object::duplicate_from(d, &src, &ids, kition_layout_doc::SpreadRef::Parent(at), kition_layout_geom::Vec2::ZERO)?;
        Ok(json!({"id": nid.0, "prefix": prefix}))
    })
}

/// Delete Parent Spread: its objects go; the pages using it and the parents based on it take
/// `replaceWith` (none by default).
fn delete_parent(s: &mut crate::Session, p: &Value) -> Result<Value> {
    const ID: &str = "layout.parents.delete";
    let d = &s.doc()?.doc;
    let id = named_parent(d, p.get("parent"), ID)?;
    let replace = parent_or_none(d, p.get("replaceWith"), ID)?.flatten();
    if replace == Some(id) {
        return Err(bad(ID, "a parent can't replace itself"));
    }
    s.edit(|d, sel| {
        let pi = d.parent_index(id).ok_or_else(|| bad(ID, "no such parent"))?;
        let label = d.parents.get(pi).and_then(|sp| sp.parent.as_ref()).map(|info| info.label());
        let items: Vec<kition_layout_doc::ItemId> = d.parents.get(pi).map(|sp| sp.items.iter().map(|it| it.id).collect()).unwrap_or_default();
        for item in &items {
            let _ = d.remove_item(*item);
        }
        let pi = d.parent_index(id).ok_or_else(|| bad(ID, "no such parent"))?;
        d.parents.remove(pi);
        let mut pages = 0;
        for spread in d.spreads.iter_mut() {
            if !spread.pages.iter().any(|page| page.parent == Some(id)) {
                continue;
            }
            for page in &mut std::sync::Arc::make_mut(spread).pages {
                if page.parent == Some(id) {
                    page.parent = replace;
                    page.overridden.retain(|over| !items.contains(over));
                    pages += 1;
                }
            }
        }
        let based: Vec<SpreadId> =
            d.parents.iter().filter(|parent| parent.parent.as_ref().is_some_and(|info| info.based_on == Some(id))).map(|parent| parent.id).collect();
        for own in based {
            // Unbased first, so the cycle check sees the chain without the deleted parent.
            let at = d.parent_index(own);
            if let Some(info) = at.and_then(|at| d.parents.get_mut(at)).and_then(|parent| std::sync::Arc::make_mut(parent).parent.as_mut()) {
                info.based_on = None;
            }
            let next = replace.filter(|r| !d.parent_basis_cycles(own, *r));
            if let Some(info) = at.and_then(|at| d.parents.get_mut(at)).and_then(|parent| std::sync::Arc::make_mut(parent).parent.as_mut()) {
                info.based_on = next;
            }
        }
        sel.items.retain(|i| d.item(*i).is_some());
        Ok(json!({"deleted": label, "pages": pages}))
    })
}

/// Layout › Page Size (the Page tool): resize pages one by one. Left pages grow to the left
/// (the spine stays put); objects move with their page.
fn page_size(s: &mut crate::Session, p: &Value) -> Result<Value> {
    let pages: Vec<usize> =
        p.get("pages").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|n| n as usize).collect()).unwrap_or_default();
    let n = s.doc()?.doc.page_count();
    if pages.is_empty() || pages.iter().any(|x| *x == 0 || *x > n) {
        return Err(bad("layout.pageSize", "give `pages` (1-based)"));
    }
    let (mut w, mut h) = (p.get("width").and_then(Value::as_f64), p.get("height").and_then(Value::as_f64));
    if let Some(name) = str_param(p, "preset") {
        let pr = kition_layout_doc::build::PRESETS
            .iter()
            .find(|x| x.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| bad("layout.pageSize", format!("no preset `{name}`")))?;
        w = Some(pr.width);
        h = Some(pr.height);
    }
    s.edit(|d, _| {
        resize_pages(d, &pages, w, h);
        Ok(json!({"pages": pages.len()}))
    })
}

/// Give `pages` (1-based) their own size. Objects stay on their page; pages with a liquid rule
/// re-flow their objects by it.
pub(crate) fn resize_pages(d: &mut kition_layout_doc::Document, pages: &[usize], w: Option<f64>, h: Option<f64>) {
    {
        for page in pages {
            let Some((si, pi)) = d.page_loc(page - 1) else { continue };
            let sp = std::sync::Arc::make_mut(&mut d.spreads[si]);
            let old: Vec<f64> = sp.pages.iter().map(|x| x.x).collect();
            let old_bounds = sp.pages[pi].bounds();
            let pg = &mut sp.pages[pi];
            let dw = w.map_or(0.0, |w| w.max(1.0) - pg.width);
            if let Some(w) = w {
                pg.width = w.max(1.0);
            }
            if let Some(h) = h {
                pg.height = h.max(1.0);
            }
            let left = pg.side == kition_layout_doc::PageSide::Left;
            sp.relayout();
            // Keep the spine: shift the whole spread back when a left page grows.
            if left && dw != 0.0 {
                for q in &mut sp.pages {
                    q.x -= dw;
                }
            }
            let new: Vec<f64> = sp.pages.iter().map(|x| x.x).collect();
            // Objects follow their page.
            let shifts: Vec<(f64, f64, f64)> =
                sp.pages.iter().enumerate().map(|(k, q)| (old[k], old[k] + q.width - if k == pi { dw } else { 0.0 }, new[k] - old[k])).collect();
            for it in &mut sp.items {
                let cx = it.bounds().center().x;
                if let Some((_, _, dx)) = shifts.iter().find(|(a, b, _)| cx >= *a && cx < *b)
                    && *dx != 0.0
                {
                    let it = std::sync::Arc::make_mut(it);
                    it.xf = kition_layout_geom::Affine::translate((*dx, 0.0)) * it.xf;
                }
            }
            // Page guides move with their page.
            for (k, q) in sp.pages.iter_mut().enumerate() {
                let dx = new[k] - old[k];
                if dx != 0.0 {
                    for g in q.guides.iter_mut().filter(|g| g.orientation == kition_layout_doc::Orientation::Vertical) {
                        g.position += dx;
                    }
                }
            }
            // Liquid rules: objects were carried along with the page's left edge.
            let moved = old_bounds + kition_layout_geom::Vec2::new(new[pi] - old[pi], 0.0);
            super::liquid::apply(d, kition_layout_doc::SpreadRef::Doc(si), pi, moved);
        }
    }
}

/// File › Document Setup values.
fn document_setup(d: &kition_layout_doc::Document) -> Value {
    let st = &d.settings;
    let start = d.sections.iter().find(|x| x.start == 0).and_then(|x| x.start_number).unwrap_or(1);
    json!({"width": st.page_width, "height": st.page_height, "pages": d.page_count(), "startPage": start, "facingPages": st.facing_pages,
        "binding": if st.right_to_left_binding { "rightToLeft" } else { "leftToRight" }, "intent": st.intent, "bleed": page_edges::json(&st.bleed), "slug": page_edges::json(&st.slug)})
}

#[cfg(test)]
mod setup_tests {
    use serde_json::json;

    #[test]
    fn document_setup_pages_start_bleed_slug() {
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({"pages": 2})).unwrap();
        let r = s.execute("layout.documentSetup", &json!({})).unwrap();
        assert_eq!(r["pages"], 2);
        assert_eq!(r["startPage"], 1);
        let r = s
            .execute(
                "layout.documentSetup",
                &json!({"pages": 5, "startPage": 2, "bleed": 9, "slug": {"top": 0, "bottom": 18, "inside": 0, "outside": 0}, "intent": "web"}),
            )
            .unwrap();
        assert_eq!(r["pages"], 5);
        assert_eq!(r["startPage"], 2);
        assert_eq!(r["bleed"], json!({"top": 9.0, "bottom": 9.0, "inside": 9.0, "outside": 9.0}));
        assert_eq!(r["slug"], json!({"top": 0.0, "bottom": 18.0, "inside": 0.0, "outside": 0.0}));
        assert_eq!(r["intent"], "web");
        let d = &s.doc().unwrap().doc;
        assert_eq!(d.page_name(0), "2");
        assert_eq!(d.page(0).unwrap().side, kition_layout_doc::PageSide::Left);
        assert_eq!(d.spreads[0].pages.len(), 2, "pages 2–3 form the first spread");
        let r = s.execute("layout.documentSetup", &json!({"pages": 3})).unwrap();
        assert_eq!(r["pages"], 3);
        s.doc().unwrap().doc.check().unwrap();
    }

    #[test]
    fn right_to_left_binding_reverses_spreads() {
        use kition_layout_doc::PageSide::{Left, Right};
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({"pages": 4})).unwrap();
        // A frame on page 2 stays on page 2.
        let w = s.doc().unwrap().doc.settings.page_width;
        let f = s
            .execute("frame.add", &json!({"frame": {"x": w + 72.0, "y": 72, "width": 128.0, "height": 128.0}, "content": "text", "text": "two"}))
            .unwrap();
        let r = s.execute("layout.documentSetup", &json!({"binding": "rightToLeft"})).unwrap();
        assert_eq!(r["binding"], "rightToLeft");
        let d = &s.doc().unwrap().doc;
        let shape: Vec<Vec<(kition_layout_doc::PageSide, f64)>> =
            d.spreads.iter().map(|sp| sp.pages.iter().map(|p| (p.side, p.x)).collect()).collect();
        // Page 1 alone on the left; pages 2–3 with 2 on the right; page 4 alone on the right.
        assert_eq!(shape, vec![vec![(Left, 0.0)], vec![(Right, w), (Left, 0.0)], vec![(Right, 0.0)]]);
        let (si, _) = d.page_loc(1).unwrap();
        assert_eq!(si, 1);
        let it = d.item(kition_layout_doc::ItemId(f["id"].as_u64().unwrap())).unwrap();
        assert_eq!(d.spreads[si].page_at_x(it.bounds().center().x), Some(0), "the frame is still on page 2");
        assert!(it.bounds().x0 >= w, "page 2 is the right page now");
        d.check().unwrap();
        // And back.
        s.execute("layout.documentSetup", &json!({"binding": "leftToRight"})).unwrap();
        let d = &s.doc().unwrap().doc;
        assert_eq!(d.spreads[1].pages.iter().map(|p| (p.side, p.x)).collect::<Vec<_>>(), vec![(Left, 0.0), (Right, w)]);
    }

    /// Multi-column frames filled the left column first in a right-to-left document:
    /// stories made in a right-to-left-bound document start their columns on the right.
    #[test]
    fn new_stories_follow_the_binding_direction() {
        use kition_layout_doc::TextDirection::{LeftToRight, RightToLeft};
        let text = (1..=12).map(|i| format!("الفقرة {i}")).collect::<Vec<_>>().join("\n");
        for (binding, expected) in [("rightToLeft", RightToLeft), ("leftToRight", LeftToRight)] {
            let mut s = crate::Session::new();
            s.execute("file.new", &json!({"preset": "A4", "pages": 1})).unwrap();
            s.execute("layout.documentSetup", &json!({"binding": binding})).unwrap();
            let f =
                s.execute("frame.add", &json!({"frame": {"x": 40, "y": 170, "width": 515, "height": 90}, "content": "text", "text": text})).unwrap();
            s.execute("object.textFrameOptions", &json!({"ids": [f["id"]], "columns": 2, "gutter": 20})).unwrap();
            let sid = kition_layout_doc::StoryId(f["story"].as_u64().unwrap());
            let st = s.doc().unwrap();
            assert_eq!(st.doc.story(sid).unwrap().direction, expected, "{binding}");
            let cs = s.cache.get(&st.doc, sid, None);
            let fr = &cs.frames[0];
            let (first, last) = (fr.lines.first().unwrap(), fr.lines.last().unwrap());
            assert!(fr.columns.len() == 2 && first.x0 != last.x0, "the text fills both columns: {:?}", fr.columns);
            assert_eq!(first.x0 > last.x0, expected == RightToLeft, "{binding}: the first line is in the first column");
            // An empty frame given text content starts a story too.
            let g = s.execute("frame.add", &json!({"frame": {"x": 40, "y": 400, "width": 515, "height": 100}})).unwrap();
            s.execute("object.content", &json!({"ids": [g["id"]], "kind": "text"})).unwrap();
            let d = &s.doc().unwrap().doc;
            let tf = d.item(kition_layout_doc::ItemId(g["id"].as_u64().unwrap())).unwrap().text_frame().unwrap().story;
            assert_eq!(d.story(tf).unwrap().direction, expected, "{binding}: object.content");
        }
    }
}

#[cfg(test)]
mod layer_tests {
    use serde_json::json;

    #[test]
    fn merge_delete_unused_hide_and_lock_others() {
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({})).unwrap();
        let l1 = s.doc().unwrap().doc.layers[0].id.0;
        let l2 = s.execute("layer.new", &json!({"name": "Art"})).unwrap()["id"].as_u64().unwrap();
        let l3 = s.execute("layer.new", &json!({"name": "Empty"})).unwrap()["id"].as_u64().unwrap();
        s.execute("layer.activate", &json!({"id": l2})).unwrap();
        let f = s.execute("frame.add", &json!({"frame": {"x": 0, "y": 0, "width": 10, "height": 10}})).unwrap()["id"].as_u64().unwrap();
        s.execute("layer.others", &json!({"id": l2, "hidden": true, "locked": true})).unwrap();
        let d = s.doc().unwrap().doc.clone();
        assert!(d.layers.iter().all(|l| (l.id.0 == l2) == !l.hidden && (l.id.0 != l2) == l.locked));
        s.execute("layer.others", &json!({"id": l2, "show": true, "unlock": true})).unwrap();
        assert!(s.doc().unwrap().doc.layers.iter().all(|l| !l.hidden && !l.locked));
        let r = s.execute("layer.deleteUnused", &json!({})).unwrap();
        assert_eq!(r["deleted"], 2, "the empty default layer and Empty");
        let _ = (l1, l3);
        let l4 = s.execute("layer.new", &json!({"name": "Into"})).unwrap()["id"].as_u64().unwrap();
        s.execute("layer.merge", &json!({"ids": [l4, l2]})).unwrap();
        let d = &s.doc().unwrap().doc;
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.item(kition_layout_doc::ItemId(f)).unwrap().layer.0, l4);
    }

    /// With no object on any layer, Delete Unused Layers keeps the first layer of the list (the
    /// one at the top of the Layers panel), whichever that is.
    #[test]
    fn delete_unused_keeps_the_first_layer_when_nothing_is_used() {
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({})).unwrap();
        let l2 = s.execute("layer.new", &json!({"name": "Art"})).unwrap()["id"].as_u64().unwrap();
        s.execute("layer.new", &json!({"name": "Empty"})).unwrap();
        s.execute("layer.move", &json!({"id": l2, "to": 0})).unwrap();
        let first = s.doc().unwrap().doc.layers[0].id.0;
        assert_eq!(first, l2);
        let r = s.execute("layer.deleteUnused", &json!({})).unwrap();
        assert_eq!(r["deleted"], 2);
        let d = &s.doc().unwrap().doc;
        assert_eq!(d.layers.iter().map(|l| l.id.0).collect::<Vec<_>>(), vec![first]);
    }
}

#[cfg(test)]
mod page_size_tests {
    use serde_json::json;

    #[test]
    fn page_size_per_page_keeps_objects_on_their_page() {
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({"pages": 3})).unwrap();
        // Page 3 is the right page of spread 2 (pages 2–3); an object on it.
        let d = s.doc().unwrap().doc.clone();
        let (si, pi) = d.page_loc(2).unwrap();
        let x0 = d.spreads[si].pages[pi].x;
        let id = s.execute("frame.add", &json!({"spread": si, "frame": {"x": x0 + 100.0, "y": 100, "width": 100.0, "height": 100.0}})).unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("layout.pageSize", &json!({"pages": [2], "width": 300, "height": 500})).unwrap();
        let d = s.doc().unwrap().doc.clone();
        let left = &d.spreads[si].pages[0];
        assert_eq!((left.width, left.height), (300.0, 500.0));
        assert_eq!(d.spreads[si].pages[1].x, x0, "the spine stays");
        let it = d.item(kition_layout_doc::ItemId(id)).unwrap();
        assert_eq!(it.bounds().x0, x0 + 100.0);
        assert_eq!(d.page_of_item(it.id), Some(2));
        s.execute("layout.pageSize", &json!({"pages": [3], "preset": "A4"})).unwrap();
        let d = s.doc().unwrap().doc.clone();
        assert!((d.spreads[si].pages[1].width - 595.276).abs() < 0.01);
        assert!(s.execute("layout.pageSize", &json!({"pages": [9], "width": 100})).is_err());
    }
}

#[cfg(test)]
mod spread_tests {
    use serde_json::json;

    #[test]
    fn three_page_spread_survives_page_inserts() {
        let mut s = crate::Session::new();
        s.execute("file.new", &json!({"pages": 5})).unwrap();
        // [1] [2 3] [4 5]: page 4 joins spread 1 → [1] [2 3 4] [5].
        let d = s.doc().unwrap().doc.clone();
        let (si, pi) = d.page_loc(3).unwrap();
        let x = d.spreads[si].pages[pi].x;
        let id = s.execute("frame.add", &json!({"spread": si, "frame": {"x": x + 50.0, "y": 50, "width": 100.0, "height": 100.0}})).unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("layout.pages.toSpread", &json!({"page": 4, "spread": 1})).unwrap();
        let d = s.doc().unwrap().doc.clone();
        assert_eq!(d.spreads[1].pages.len(), 3);
        assert!(!d.spreads[1].allow_shuffle);
        assert_eq!(d.page_of_item(kition_layout_doc::ItemId(id)), Some(3), "the object went with its page");
        // Adding a page at the start reshuffles the others but keeps the 3-page spread.
        s.execute("layout.pages.insert", &json!({"after": 0, "count": 1})).unwrap();
        let d = s.doc().unwrap().doc.clone();
        assert!(d.spreads.iter().any(|sp| sp.pages.len() == 3 && !sp.allow_shuffle));
        assert_eq!(d.page_count(), 6);
        d.check().unwrap();
    }
}

#[cfg(test)]
mod page_numbering_view_tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn section_and_absolute_page_numbering_view() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 4})).unwrap();
        s.execute("layout.section", &json!({"page": 1, "startNumber": 1, "style": "lowerRoman"})).unwrap();
        s.execute("layout.section", &json!({"page": 3, "startNumber": 1})).unwrap();
        assert_eq!((0..4).map(|i| s.page_label(i)).collect::<Vec<_>>(), ["i", "ii", "1", "2"]);
        assert_eq!(s.resolve_page("ii"), Some(1));
        assert_eq!(s.resolve_page("1"), Some(2), "section name first");
        assert_eq!(s.resolve_page("+1"), Some(0), "+n is a position");
        s.execute("prefs.set", &json!({"absolutePageNumbers": true})).unwrap();
        assert_eq!((0..4).map(|i| s.page_label(i)).collect::<Vec<_>>(), ["1", "2", "3", "4"]);
        assert_eq!(s.resolve_page("1"), Some(0));
        assert_eq!(s.resolve_page("9"), None);
    }
}

#[cfg(test)]
mod adjust_tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn adjust_layout_follows_the_new_page_size_and_margins() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 1, "facingPages": false})).unwrap();
        // Letter, 36 pt margins: a frame filling the left half of the margin box.
        let id = s.execute("frame.add", &json!({"frame": {"x": 36, "y": 36, "width": 270, "height": 720}})).unwrap()["id"].as_u64().unwrap();
        s.execute("layout.documentSetup", &json!({"width": 1224, "adjustLayout": true})).unwrap();
        let b = s.doc().unwrap().doc.item(kition_layout_doc::ItemId(id)).unwrap().bounds();
        assert!((b.x0 - 36.0).abs() < 1e-6 && (b.x1 - 612.0).abs() < 1e-6, "half of the wider margin box: {b:?}");
        s.execute("layout.marginsAndColumns", &json!({"margins": 72, "adjustLayout": true})).unwrap();
        let b = s.doc().unwrap().doc.item(kition_layout_doc::ItemId(id)).unwrap().bounds();
        assert!((b.x0 - 72.0).abs() < 1e-6 && (b.y0 - 72.0).abs() < 1e-6 && (b.y1 - 720.0).abs() < 1e-6, "{b:?}");
        // Without the option objects stay put.
        s.execute("layout.marginsAndColumns", &json!({"margins": 36})).unwrap();
        let b2 = s.doc().unwrap().doc.item(kition_layout_doc::ItemId(id)).unwrap().bounds();
        assert_eq!(b, b2);
    }

    /// New Document's margins and columns reach A-Parent: editing parents, Margins and Columns sets the parents' pages (what the canvas
    /// shows), not the document's; back on the pages it sets the pages and leaves the parents.
    #[test]
    fn margins_and_columns_while_editing_parents_set_the_parents() {
        let mut s = Session::new();
        s.execute("file.new", &json!({"pages": 2, "facingPages": true})).unwrap();
        let parent = |s: &Session| {
            s.doc().unwrap().doc.parents[0].pages.iter().map(|p| (p.margins.top, p.columns.count, p.columns.gutter)).collect::<Vec<_>>()
        };
        let page = |s: &Session| s.doc().unwrap().doc.page(0).map(|p| (p.margins.top, p.columns.count)).unwrap();
        let before = page(&s);
        s.execute("layout.parents.edit", &json!({"on": true})).unwrap();
        s.execute("layout.marginsAndColumns", &json!({"margins": 50, "columns": 3, "gutter": 10})).unwrap();
        assert!(parent(&s).iter().all(|m| *m == (50.0, 3, 10.0)), "{:?}", parent(&s));
        assert_eq!(page(&s), before, "the document's pages keep theirs");
        s.execute("layout.parents.edit", &json!({"on": false})).unwrap();
        s.execute("layout.marginsAndColumns", &json!({"margins": 20})).unwrap();
        assert_eq!(page(&s).0, 20.0);
        assert!(parent(&s).iter().all(|m| m.0 == 50.0), "the parents keep theirs");
    }
}
