//! Links on board elements ([`figcraft_doc::ElementLink`]): adding, moving, listing and following
//! them, and where their circles sit.
//!
//! A circle is as large on the screen at every zoom, so it is not a layer: the UI draws it where
//! [`spot`] says, and pictures and exports leave it out.

use std::collections::BTreeMap;

use figcraft_doc::{BoardItem, Document, ElementLink, LinkAt, LinkTo, MAX_LINK_URL, NodeId, NodeKind, StackLayout, link_of, relink, set_link};
use figcraft_geom::{Point, Rect, Vec2};
use serde_json::{Map, Value, json};

use crate::board::{is_board, label_of, point_along, require, route_page_points, text_of};
use crate::cmd::CommandSpec;
use crate::params::{get, opt_id, req_num, req_targets, string};
use crate::{Result, Session, bad, spec};

/// Where a circle can be asked to sit, by name.
const PLACES: [(&str, f64, f64); 9] = [
    ("middle", 0.5, 0.5),
    ("top-right", 1.0, 0.0),
    ("top-left", 0.0, 0.0),
    ("bottom-right", 1.0, 1.0),
    ("bottom-left", 0.0, 1.0),
    ("top", 0.5, 0.0),
    ("right", 1.0, 0.5),
    ("bottom", 0.5, 1.0),
    ("left", 0.0, 0.5),
];

/// The most characters of an element's text its name takes.
const NAME: usize = 80;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "board.elementLink",
            "Add link",
            "{id? (the element; default the selected one), url? (a web or mail address), to? (instead: another element, or a page, of this board), position? (middle|top-right|top-left|bottom-right|bottom-left|top|right|bottom|left, or {x, y} in shares of the element's box, 0 to 1; default the middle or, with text there, near the top right corner; on a connector the middle of its line, clear of its label)} → {id, url | to, toName, toPage, x, y}  puts a link on an element, shown as a circle, or changes the one it has",
            true,
            link_cmd
        ),
        spec!(
            "board.elementLinkMove",
            "Move link",
            "{id, x, y} → {id, x, y}  moves the circle to a place on the page, kept near its element",
            true,
            move_cmd
        ),
        spec!("board.elementLinkRemove", "Remove link", "{id? | ids? (default the selection)} → {removed}", true, remove_cmd),
        spec!(
            "board.elementLinks",
            "Links on elements",
            "{page? (default every page)} → {links: [{id, name, page, url | to, toName, toPage, missing, x, y}]}  `missing`: what it goes to was deleted",
            false,
            list_cmd
        ),
        spec!(
            "board.elementLinkOpen",
            "Follow link",
            "{id? (default the selected element)} → {id, url | to}  opens its address, or shows the element or page it goes to",
            false,
            open_cmd
        ),
        spec!(
            "board.elementLinkEdit",
            "Edit link…",
            "{id? (default the selected element)}  opens the window to add or change a link",
            false,
            edit_cmd
        ),
        spec!(
            "board.elementLinkAbout",
            "Link preview",
            "{url, title?, text?, site?, icon? (its small picture: a PNG or JPEG in base64), picture? (its large one, the same), failed?} → {}  what the page at `url` says of itself, for the preview the host was asked for; not kept in the file; said again, it replaces what was said",
            false,
            about_cmd
        ),
    ]
}

/// The element a link on `id` belongs to: the whole object a part of it is in (a sticky's text, a
/// table's cell, a map's shape), the connector a label is on. A note keeps its own in a stack.
pub fn owner(doc: &Document, id: NodeId) -> NodeId {
    let whole = |i: &NodeId| doc.node(*i).is_some_and(|n| n.is_board_atom() && !matches!(n.board, Some(BoardItem::Stack { .. })));
    let top = doc.ancestors(id).into_iter().filter(whole).last().unwrap_or(id);
    match doc.node(top).map(|n| (&n.board, n.parent)) {
        Some((Some(BoardItem::Label { connector }), _)) if doc.contains(*connector) => *connector,
        Some((Some(BoardItem::StackCount), Some(stack))) => stack,
        _ => top,
    }
}

/// What to call element or page `id`: its text's first line, else its name.
pub fn name_of(doc: &Document, id: NodeId) -> String {
    let Some(n) = doc.node(id) else { return String::new() };
    let said = |i: NodeId| doc.node(i).and_then(|t| t.kind.text()).map(|t| t.characters.clone());
    let own = match &n.board {
        Some(BoardItem::Chart(c)) => Some(c.title.clone()),
        Some(BoardItem::Map(m)) => Some(m.title.clone()),
        Some(BoardItem::Connector(_)) => label_of(doc, id).and_then(|l| text_of(doc, l)).and_then(said),
        _ => said(text_of(doc, id).unwrap_or(id)),
    };
    let line = own.as_deref().and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty())).unwrap_or(&n.name);
    match line.char_indices().nth(NAME) {
        Some((cut, _)) => format!("{}…", line[..cut].trim_end()),
        None => line.to_string(),
    }
}

/// Where a circle sits: a point on the page, and which way it is pushed off it, in shares of its
/// own radius, so it covers nothing of its element at any zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Point,
    pub off: Vec2,
}

/// How far a circle's middle is pushed off its element, in its radii: clear of the handles there.
const CLEAR: f64 = 2.3;

/// The longest picture a page is shown with, in base64.
const MOST_PICTURE: usize = 1024 * 1024;

/// How near a line of text a circle is on it, in page units: its own radius and a little.
const TEXT_GAP: f64 = 8.0;
/// The most texts of one element looked at.
const MOST_TEXTS: usize = 2000;

/// Where a circle nobody placed sits, in shares of its element's box: in the middle; with text
/// there, most of the way to the top right corner; with text there too, at that corner, outside.
fn free_place(written: impl Fn(f64, f64) -> bool) -> (f64, f64) {
    [(0.5, 0.5), (0.9, 0.1)].into_iter().find(|(u, v)| !written(*u, *v)).unwrap_or((1.0, 0.0))
}

/// Whether a line of text of element `id`, or of what is in it, is at page point `p`.
fn written_at(doc: &Document, id: NodeId, p: Point) -> bool {
    let on = |i: NodeId| {
        let n = doc.node(i)?;
        if !n.visible || !doc.world_bounds(i)?.inflate(TEXT_GAP, TEXT_GAP).contains(p) {
            return None;
        }
        let world = doc.world_transform(i);
        if world.determinant().abs() < 1e-12 {
            return None;
        }
        let (text, down) = figcraft_text::layout_node(n)?;
        let q = world.inverse() * p - Vec2::new(0.0, down);
        let on_line = text.lines.iter().any(|l| {
            let glyphs = text.glyphs.get(l.glyph_start..l.glyph_end).unwrap_or(&[]);
            let (x0, x1) = glyphs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), g| (a.min(g.x), b.max(g.x + g.advance)));
            x0 < x1 && Rect::new(x0, l.top, x1, l.top + l.height).inflate(TEXT_GAP, TEXT_GAP).contains(q)
        });
        on_line.then_some(())
    };
    let says = |i: &NodeId| doc.node(*i).and_then(|n| n.kind.text()).is_some_and(|t| !t.characters.trim().is_empty());
    doc.subtree(id).into_iter().filter(says).take(MOST_TEXTS).any(|i| on(i).is_some())
}

/// Where the circle of element `id` sits when it is at `at` (`None`: where [`free_place`] finds).
pub fn spot(doc: &Document, id: NodeId, at: Option<LinkAt>) -> Option<Spot> {
    let n = doc.node(id)?;
    if matches!(n.board, Some(BoardItem::Connector(_))) {
        let line = route_page_points(doc, id)?;
        let long: f64 = line.windows(2).map(|s| (s[1] - s[0]).hypot()).sum();
        let on = |share: f64| point_along(&line, long * share);
        let at = match at {
            Some(at) => on(at.u)?,
            None => match label_of(doc, id).and_then(|l| doc.world_bounds(l)) {
                // Away from the label, which is on the line too.
                Some(label) => {
                    let far = |p: &Point| (*p - label.center()).hypot();
                    [0.2, 0.8].into_iter().filter_map(on).max_by(|a, b| far(a).total_cmp(&far(b)))?
                }
                None => on(0.5)?,
            },
        };
        return Some(Spot { at, off: Vec2::ZERO });
    }
    let world = doc.world_transform(id);
    let LinkAt { u, v, dx, dy } = at.unwrap_or_else(|| {
        let (u, v) = free_place(|u, v| written_at(doc, id, world * Point::new(u * n.width, v * n.height)));
        LinkAt { u, v, dx: 0.0, dy: 0.0 }
    });
    let place = Point::new(u * n.width + dx, v * n.height + dy);
    // At an edge or a corner of the box: just outside it. Put anywhere else: right there.
    let side = |s: f64| {
        if s <= 0.0 {
            -1.0
        } else if s >= 1.0 {
            1.0
        } else {
            0.0
        }
    };
    let out = if dx == 0.0 && dy == 0.0 { Vec2::new(side(u), side(v)) } else { Vec2::ZERO };
    let turned = world * (place + out) - world * place;
    let off = if turned.hypot() > 0.0 { turned / turned.hypot() * CLEAR } else { Vec2::ZERO };
    let at = world * place;
    (at.x.is_finite() && at.y.is_finite()).then_some(Spot { at, off })
}

/// What keeps the circle of element `id` at page point `p` as the element moves, turns and changes
/// size; on a connector, the point of its line nearest `p`.
pub fn place_at(doc: &Document, id: NodeId, p: Point) -> Option<LinkAt> {
    let n = doc.node(id)?;
    if matches!(n.board, Some(BoardItem::Connector(_))) {
        let line = route_page_points(doc, id)?;
        let (mut gone, mut best) = (0.0, (f64::INFINITY, 0.0));
        for s in line.windows(2) {
            let (run, to) = (s[1] - s[0], p - s[0]);
            let long = run.hypot();
            let along = if long > 0.0 { (to.dot(run) / long).clamp(0.0, long) } else { 0.0 };
            let away = (p - (s[0] + if long > 0.0 { run * (along / long) } else { Vec2::ZERO })).hypot();
            if away < best.0 {
                best = (away, gone + along);
            }
            gone += long;
        }
        let u = if gone > 0.0 { best.1 / gone } else { 0.5 };
        return LinkAt { u, v: 0.0, dx: 0.0, dy: 0.0 }.bounded();
    }
    let world = doc.world_transform(id);
    if world.determinant().abs() < 1e-12 {
        return None;
    }
    let q = world.inverse() * p;
    let share = |q: f64, size: f64| if size > 0.0 { (q / size).clamp(0.0, 1.0) } else { 0.0 };
    let (u, v) = (share(q.x, n.width), share(q.y, n.height));
    LinkAt { u, v, dx: q.x - u * n.width, dy: q.y - v * n.height }.bounded()
}

/// Whether element `id` shows on its page: it and all it is in are visible, nothing it is in hides
/// or clips it away, and it isn't under the others of a stack.
pub fn shows(doc: &Document, id: NodeId) -> bool {
    let seen = |i: NodeId| doc.node(i).is_some_and(|n| n.visible && n.opacity > 0.0);
    let Some(own) = doc.world_bounds(id) else { return false };
    let mut below = id;
    seen(id)
        && doc.ancestors(id).into_iter().all(|a| {
            let Some(n) = doc.node(a) else { return false };
            let under = matches!(n.board, Some(BoardItem::Stack { layout: StackLayout::Pile }))
                && n.children.iter().rfind(|c| doc.node(**c).is_some_and(|c| matches!(c.board, Some(BoardItem::Sticky { .. })))) != Some(&below);
            below = a;
            let clipped = n.clip && !n.is_page() && doc.world_bounds(a).is_some_and(|b| apart(b, own));
            (n.is_page() || seen(a)) && !under && !clipped && !matches!(n.kind, NodeKind::Section { contents_hidden: true })
        })
}

/// Whether two boxes don't meet. Not by area: a straight connector has none.
fn apart(a: Rect, b: Rect) -> bool {
    a.x0 > b.x1 || a.x1 < b.x0 || a.y0 > b.y1 || a.y1 < b.y0
}

/// The links on `page` whose circles show, from the bottom up.
pub fn shown_on(doc: &Document, page: NodeId) -> Vec<(NodeId, ElementLink, Spot)> {
    if !is_board(doc) {
        return Vec::new();
    }
    let linked = doc.nodes().filter(|n| !n.is_page() && n.plugin_data.contains_key(figcraft_doc::ELEMENT_LINK_KEY));
    linked
        .filter(|n| doc.page_of(n.id) == Some(page) && shows(doc, n.id))
        .filter_map(|n| {
            let link = link_of(n)?;
            let spot = spot(doc, n.id, link.at)?;
            Some((n.id, link, spot))
        })
        .collect()
}

/// The element or page a link goes to, while it is there.
pub fn target(doc: &Document, link: &ElementLink) -> Option<NodeId> {
    match link.to {
        LinkTo::Node(to) => doc.page_of(to).filter(|p| doc.pages.contains(p)).map(|_| to),
        _ => None,
    }
}

/// In-file copies of layers (`map`: each original → its copy): links between them join the copies.
pub(crate) fn rejoin(doc: &mut Document, map: &BTreeMap<NodeId, NodeId>) {
    let originals: Vec<_> = map.iter().filter_map(|(o, c)| Some((*c, link_of(doc.node(*o)?)?))).collect();
    relink(doc, &originals, map, false);
}

/// Where a link goes and where its circle is, as commands say it.
fn told(doc: &Document, id: NodeId, link: &ElementLink) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    match &link.to {
        LinkTo::Url(url) => {
            o.insert("url".into(), json!(url));
        }
        LinkTo::Node(_) | LinkTo::Lost => match target(doc, link) {
            Some(to) => {
                o.insert("to".into(), json!(to));
                o.insert("toName".into(), json!(name_of(doc, to)));
                o.insert("toPage".into(), json!(doc.page_of(to)));
            }
            None => {
                o.insert("missing".into(), json!(true));
            }
        },
    }
    if let Some(s) = spot(doc, id, link.at) {
        o.insert("x".into(), json!(s.at.x.round()));
        o.insert("y".into(), json!(s.at.y.round()));
    }
    o
}

/// The one element `p` names (`id`, default the selection).
fn element(cmd: &str, s: &Session, p: &Value) -> Result<NodeId> {
    require(s, cmd)?;
    let ids = req_targets(cmd, s, p)?;
    let [id] = ids[..] else { return Err(bad(cmd, "name one element")) };
    let doc = s.doc()?;
    if doc.get(id)?.is_page() {
        return Err(bad(cmd, "a link goes on an element, not on a page"));
    }
    Ok(owner(doc, id))
}

/// The element `p` names and the link it has.
fn linked(cmd: &str, s: &Session, p: &Value) -> Result<(NodeId, ElementLink)> {
    let id = element(cmd, s, p)?;
    let link = link_of(s.doc()?.get(id)?).ok_or_else(|| bad(cmd, format!("{id} has no link")))?;
    Ok((id, link))
}

fn goes_to(cmd: &str, doc: &Document, id: NodeId, p: &Value) -> Result<Option<LinkTo>> {
    match (string(p, "url"), opt_id(cmd, p, "to")?) {
        (Some(_), Some(_)) => Err(bad(cmd, "give `url` or `to`, not both")),
        (Some(url), None) => {
            let url = url.trim();
            if !figcraft_doc::followable(url) {
                return Err(bad(cmd, format!("`url` is a web address with https:// or http://, or mailto:, of at most {MAX_LINK_URL} characters")));
            }
            Ok(Some(LinkTo::Url(url.to_string())))
        }
        (None, Some(to)) => {
            doc.get(to)?;
            let to = owner(doc, to);
            if to == id {
                return Err(bad(cmd, "a link can't go to the element it is on"));
            }
            if doc.is_divider(to) || !doc.page_of(to).is_some_and(|p| doc.pages.contains(&p)) {
                return Err(bad(cmd, "`to` is an element or a page of this board"));
            }
            Ok(Some(LinkTo::Node(to)))
        }
        (None, None) => Ok(None),
    }
}

fn position(cmd: &str, p: &Value) -> Result<Option<LinkAt>> {
    let Some(v) = get(p, "position") else { return Ok(None) };
    let (u, v) = match v {
        Value::String(name) => {
            let found = PLACES.iter().find(|(n, ..)| n == name);
            let names = PLACES.map(|(n, ..)| n).join(", ");
            found.map(|(_, u, v)| (*u, *v)).ok_or_else(|| bad(cmd, format!("`position` is one of {names}, or {{x, y}}")))?
        }
        at => (req_num(cmd, at, "x")?, req_num(cmd, at, "y")?),
    };
    Ok(LinkAt { u, v, dx: 0.0, dy: 0.0 }.bounded())
}

fn link_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLink";
    let id = element(cmd, s, p)?;
    let doc = s.doc()?;
    let had = link_of(doc.get(id)?);
    let to = goes_to(cmd, doc, id, p)?.or_else(|| had.as_ref().map(|l| l.to.clone()));
    let to = to.ok_or_else(|| bad(cmd, "say where it goes: `url`, or `to` another element or page"))?;
    let at = position(cmd, p)?.or_else(|| had.as_ref().and_then(|l| l.at));
    let link = ElementLink { to, at };
    if had.as_ref() != Some(&link) {
        set_link(s.doc_mut()?.get_mut(id)?, Some(&link));
    }
    Ok(Value::Object(told(s.doc()?, id, &link)))
}

fn move_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLinkMove";
    let (id, mut link) = linked(cmd, s, p)?;
    let to = Point::new(req_num(cmd, p, "x")?, req_num(cmd, p, "y")?);
    link.at = Some(place_at(s.doc()?, id, to).ok_or_else(|| bad(cmd, "the circle can't go there"))?);
    set_link(s.doc_mut()?.get_mut(id)?, Some(&link));
    Ok(Value::Object(told(s.doc()?, id, &link)))
}

fn remove_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLinkRemove";
    require(s, cmd)?;
    let ids = req_targets(cmd, s, p)?;
    let doc = s.doc()?;
    // One that can't be read goes too.
    let has = |i: &NodeId| doc.node(*i).is_some_and(|n| n.plugin_data.contains_key(figcraft_doc::ELEMENT_LINK_KEY));
    let removed: std::collections::BTreeSet<NodeId> = ids.into_iter().map(|i| owner(doc, i)).filter(has).collect();
    if !removed.is_empty() {
        let doc = s.doc_mut()?;
        for id in &removed {
            set_link(doc.get_mut(*id)?, None);
        }
    }
    Ok(json!({"removed": removed}))
}

fn list_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLinks";
    require(s, cmd)?;
    let page = opt_id(cmd, p, "page")?;
    let doc = s.doc()?;
    let mut links = Vec::new();
    for on in doc.pages.iter().filter(|on| page.is_none_or(|p| p == **on)) {
        for id in doc.subtree(*on) {
            let Some(link) = doc.node(id).filter(|n| !n.is_page()).and_then(link_of) else { continue };
            let mut o = told(doc, id, &link);
            o.insert("name".into(), json!(name_of(doc, id)));
            o.insert("page".into(), json!(on));
            links.push(Value::Object(o));
        }
    }
    Ok(json!({"links": links}))
}

fn open_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLinkOpen";
    let (id, link) = linked(cmd, s, p)?;
    if let LinkTo::Url(url) = &link.to {
        s.request_ui("open.url", json!({"url": url}));
        return Ok(json!({"id": id, "url": url}));
    }
    let doc = s.doc()?;
    let to = target(doc, &link).ok_or_else(|| bad(cmd, "what this link goes to was deleted"))?;
    let page = doc.page_of(to).ok_or_else(|| bad(cmd, "what this link goes to was deleted"))?;
    let ds = s.ds_mut()?;
    // Where the view was, for the UI to glide from; another page is shown at once.
    let from = (ds.page == page).then_some([ds.view.cx, ds.view.cy, ds.view.zoom]);
    if ds.page != page {
        ds.open_page(page);
        ds.selection.clear();
        ds.text_edit = None;
    }
    if to != page {
        if let Some(b) = ds.doc.world_bounds(to) {
            bring(&mut ds.view, b);
        }
        s.request_ui("board.elementLinkShown", json!({"id": to, "from": from}));
    }
    Ok(json!({"id": id, "to": to}))
}

/// Move the view to `b` unless it already shows well: whole, clear of the bars, and not tiny.
fn bring(view: &mut crate::ViewState, b: Rect) {
    let half = (view.vw / 2.0 / view.zoom, view.vh / 2.0 / view.zoom);
    let edge = |px: f64| px / view.zoom;
    let seen = Rect::new(view.cx - half.0 + edge(24.0), view.cy - half.1 + edge(72.0), view.cx + half.0 - edge(24.0), view.cy + half.1 - edge(96.0));
    let whole = b.x0 >= seen.x0 && b.x1 <= seen.x1 && b.y0 >= seen.y0 && b.y1 <= seen.y1;
    let tiny = b.width().max(b.height()) * view.zoom < 48.0 && view.zoom < 1.0;
    if !whole || tiny {
        let zoom = view.zoom;
        view.fit(b, if tiny { 1.0 } else { zoom });
    }
}

fn edit_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = element("board.elementLinkEdit", s, p)?;
    s.request_ui("board.elementLinkEdit", json!({"id": id}));
    Ok(json!({"id": id}))
}

fn about_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.elementLinkAbout";
    let url = string(p, "url").filter(|u| figcraft_doc::followable(u)).ok_or_else(|| bad(cmd, "`url` is the address asked about"))?;
    // Another site's words: one line each, of a length a card has room for.
    let line = |key: &str, most: usize| {
        let said = string(p, key).unwrap_or_default();
        let plain: String = said.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect::<String>()
    };
    let failed = crate::params::boolean(p, "failed").unwrap_or(false);
    // Too large for a card: left out.
    let image = |key: &str| string(p, key).filter(|b| b.len() <= MOST_PICTURE).unwrap_or_default();
    let (icon, picture) = (image("icon"), image("picture"));
    s.request_ui(
        cmd,
        json!({"url": url, "title": line("title", 200), "text": line("text", 300), "site": line("site", 80), "icon": icon, "picture": picture, "failed": failed}),
    );
    Ok(json!({}))
}
