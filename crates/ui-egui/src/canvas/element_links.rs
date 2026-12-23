//! Links on board elements ([`figcraft_engine::element_link`]): the circle with a pulse on each,
//! the card one click on it opens, and the window a link is added or changed in.
//!
//! A circle is as large on the screen at every zoom, so it is drawn over the canvas like a
//! comment's pin, and has the pointer before the tools do. A press that moves drags it along its
//! element; two quick clicks follow it, so one click waits out the double-click time before its
//! card opens. Someone who may only look can follow links, not change them.

use std::collections::BTreeMap;

use egui::{Align2, Color32, CornerRadius, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use figcraft_doc::{Document, ElementLink, LinkTo, NodeId, link_host, link_of};
use figcraft_engine::ToolId;
use figcraft_engine::element_link::{self as el, Spot};
use serde_json::{Value, json};

use crate::FigApp;
use crate::comments::popover_frame;
use crate::i18n::{tr, trf};
use crate::icons::{self, Icon};
use crate::theme::{Tokens, regular, semibold};
use crate::widgets::{self, elide_font};
use crate::{a11y, theme};

/// The dot's radius on the screen, at every zoom.
const RADIUS: f32 = 6.0;
/// A blue of its own, whatever the accent, and a white rim so that it shows on a blue element too.
const DOT: Color32 = Color32::from_rgb(0x1F, 0x7A, 0xFF);
const RIM: f32 = 1.5;
/// How far from its middle a dot is still hit, with a mouse and with a finger: a mouse has the
/// handles at its element's corner as well.
const REACH: f32 = 10.0;
const TOUCH_REACH: f32 = 24.0;
/// A press that moves further than this drags the circle, not a click any more.
const SLOP: f32 = 4.0;
const TOUCH_SLOP: f32 = 9.0;
/// One pulse and the rest after it, in seconds.
const PULSE: f64 = 1.3;
const REST: f64 = 1.1;
/// How long a dot takes to grow under the pointer, and to shrink again, in seconds.
const GROW: f32 = 0.16;
/// How long the view takes to glide to what a link goes to, in seconds: longer the further it is.
const GLIDE: std::ops::RangeInclusive<f64> = 0.35..=0.8;
/// How long what a link went to stays ringed.
const RING: f64 = 1.8;
const CARD_W: f32 = 300.0;
const PICTURE_H: f32 = 120.0;
const EDITOR_W: f32 = 300.0;
/// A picture of more layers than this would hold the page up.
const MOST_LAYERS: usize = 400;
/// The rows a search shows, and the pages whose words and pictures are kept.
const ROWS: usize = 40;
const KEPT: usize = 40;
/// The most pixels a side of a page's icon and of its picture.
const ICON_SIDE: u32 = 256;
const PICTURE_SIDE: u32 = 1200;

#[derive(Default)]
pub struct LinkUi {
    press: Option<Press>,
    /// A click that may still become two: its circle, when, and whether it closed its card.
    clicked: Option<(NodeId, f64, bool)>,
    card: Option<Card>,
    pub editor: Option<Editor>,
    /// What pages say of themselves, by address (`None`: asked, not answered yet).
    abouts: BTreeMap<String, Option<About>>,
    /// What a link just went to, ringed for a moment, and since when.
    ring: Option<(NodeId, Option<f64>)>,
    glide: Option<Glide>,
}

/// The view on its way to what a link goes to, as `[cx, cy, zoom]`.
struct Glide {
    doc: u64,
    page: NodeId,
    from: [f64; 3],
    to: [f64; 3],
    since: Option<f64>,
    /// Where it was put last: found elsewhere, someone else moved it.
    at: [f64; 3],
}

/// A circle held down.
struct Press {
    id: NodeId,
    from: Pos2,
    /// The pointer's offset from the circle's middle.
    grab: Vec2,
    movable: bool,
    moved: bool,
    slop: f32,
    /// The second of two quick clicks.
    second: bool,
    /// Its card was open and this press closed it.
    closed: bool,
    at: Pos2,
}

struct Card {
    id: NodeId,
    /// A picture of what it goes to, and the version of the board it was made of.
    picture: Option<(NodeId, usize, Option<egui::TextureHandle>)>,
    /// Opened from the keyboard: its button takes it.
    grab: bool,
}

/// The window a link is added or changed in.
pub struct Editor {
    pub id: NodeId,
    pub text: String,
    /// The target is being picked on the board.
    pub picking: bool,
    grab: bool,
    /// What is found for `text`, looked up when it changes.
    found: Option<(String, Vec<Found>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: NodeId,
    pub name: String,
    pub page: String,
}

/// What a page says of itself.
#[derive(Clone, Debug, Default)]
struct About {
    title: String,
    text: String,
    site: String,
    icon: Option<Shown>,
    picture: Option<Shown>,
}

/// A picture a page came with: read, then on the graphics card once a card shows it.
#[derive(Clone)]
enum Shown {
    Read(std::sync::Arc<egui::ColorImage>),
    Ready(egui::TextureHandle),
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shown")
    }
}

impl Shown {
    /// The PNG or JPEG in `base64`, at most `side` pixels a side: another site's, so anything else is
    /// no picture.
    fn read(base64: &str, side: u32) -> Option<Self> {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD.decode(base64).ok()?;
        let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok()?;
        if !matches!(reader.format(), Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)) {
            return None;
        }
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(side), Some(side), Some(16 * 1024 * 1024));
        reader.limits(limits);
        let rgba = reader.decode().ok()?.to_rgba8();
        let size = [usize::try_from(rgba.width()).ok()?, usize::try_from(rgba.height()).ok()?];
        (size[0] > 0 && size[1] > 0).then(|| Self::Read(std::sync::Arc::new(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))))
    }

    fn load(&mut self, ctx: &egui::Context) {
        if let Self::Read(image) = self {
            let image = egui::ImageData::Color(std::sync::Arc::clone(image));
            *self = Self::Ready(ctx.load_texture("element_link_page", image, egui::TextureOptions::LINEAR));
        }
    }
}

impl LinkUi {
    /// The element whose card is open.
    pub fn open_card(&self) -> Option<NodeId> {
        self.card.as_ref().map(|c| c.id)
    }
}

/// Whether the one board element selected has a link; `None` when there isn't one that takes a
/// link now.
pub fn on_selection(app: &FigApp) -> Option<bool> {
    let ds = app.session.ds().ok().filter(|ds| figcraft_engine::board::is_board(&ds.doc) && editable(app))?;
    let [id] = ds.selection[..] else { return None };
    let n = ds.doc.node(el::owner(&ds.doc, id)).filter(|n| !n.is_page())?;
    Some(link_of(n).is_some())
}

/// A UI request about links (`board.elementLinkEdit` and what the engine sends beside it).
pub fn request(app: &mut FigApp, kind: &str, data: &Value) {
    let id = data.get("id").and_then(figcraft_engine::params::id_of);
    let ui = &mut app.ui.links;
    match (kind, id) {
        ("board.elementLinkEdit", Some(id)) if app.session.active_read_only().is_none() => edit(app, id),
        ("board.elementLinkShown", Some(id)) => {
            ui.ring = Some((id, None));
            if let Ok(from) = serde_json::from_value(data["from"].clone()) {
                set_off(app, from);
            }
        }
        ("board.elementLinkAbout", _) => {
            let said = |key: &str| data[key].as_str().unwrap_or_default().to_string();
            let shown = |key: &str, side: u32| Shown::read(data[key].as_str().unwrap_or_default(), side);
            let (icon, picture) = (shown("icon", ICON_SIDE), shown("picture", PICTURE_SIDE));
            let about = About { title: said("title"), text: said("text"), site: said("site"), icon, picture };
            // Only what was asked for.
            if let Some(kept) = ui.abouts.get_mut(data["url"].as_str().unwrap_or_default()) {
                *kept = Some(about);
            }
        }
        _ => {}
    }
}

/// Put the view back at `from`, to glide to where it is now.
fn set_off(app: &mut FigApp, from: [f64; 3]) {
    let still = app.reduce_motion();
    let Ok(ds) = app.session.ds_mut() else { return };
    let to = [ds.view.cx, ds.view.cy, ds.view.zoom];
    if still || from == to {
        return;
    }
    [ds.view.cx, ds.view.cy, ds.view.zoom] = from;
    app.ui.links.glide = Some(Glide { doc: ds.uid, page: ds.page, from, to, since: None, at: from });
}

/// Take the view a step on its way. A press, or the view moved by anything else, ends it there.
pub fn glide(app: &mut FigApp, ctx: &egui::Context) {
    let Some(mut g) = app.ui.links.glide.take() else { return };
    let (now, pressed) = ctx.input(|i| (i.time, i.pointer.any_pressed()));
    let Ok(ds) = app.session.ds_mut() else { return };
    let v = &mut ds.view;
    if pressed || ds.uid != g.doc || ds.page != g.page || [v.cx, v.cy, v.zoom] != g.at {
        return;
    }
    let since = *g.since.get_or_insert(now);
    let screens = (g.to[0] - g.from[0]).hypot(g.to[1] - g.from[1]) * g.from[2].min(g.to[2]) / v.vw.max(1.0);
    let took = (GLIDE.start() + 0.1 * screens).min(*GLIDE.end());
    let t = ((now - since) / took).clamp(0.0, 1.0);
    if t < 1.0 {
        let t = f64::from(egui::emath::easing::cubic_in_out(t as f32));
        let mid = |i: usize| g.from[i] + (g.to[i] - g.from[i]) * t;
        g.at = [mid(0), mid(1), g.from[2] * (g.to[2] / g.from[2]).powf(t)];
    } else {
        g.at = g.to;
    }
    [v.cx, v.cy, v.zoom] = g.at;
    if t < 1.0 {
        app.ui.links.glide = Some(g);
        ctx.request_repaint();
    }
}

fn edit(app: &mut FigApp, id: NodeId) {
    let text = match app.session.doc().ok().and_then(|d| link_of(d.node(id)?)) {
        Some(ElementLink { to: LinkTo::Url(url), .. }) => url,
        _ => String::new(),
    };
    app.ui.links.card = None;
    app.ui.links.editor = Some(Editor { id, text, picking: false, grab: true, found: None });
}

fn editable(app: &FigApp) -> bool {
    app.ui.view_only.is_none() && app.session.active_read_only().is_none() && app.session.ds().is_ok_and(|d| d.preview.is_none())
}

fn middle(app: &FigApp, spot: Spot) -> Pos2 {
    app.to_screen(spot.at.x, spot.at.y) + vec2(spot.off.x as f32, spot.off.y as f32) * RADIUS
}

/// The circles on the page shown, from the bottom up: element, link and middle on the screen. One
/// being dragged is where it would be put.
fn circles(app: &FigApp) -> Vec<(NodeId, ElementLink, Pos2)> {
    let Ok(ds) = app.session.ds() else { return Vec::new() };
    let seen = app.canvas.rect.expand(RADIUS * 2.0);
    let held = app.ui.links.press.as_ref().filter(|p| p.moved);
    let one = |(id, link, spot): (NodeId, ElementLink, Spot)| {
        let dragged = held.filter(|p| p.id == id).and_then(|p| el::spot(&ds.doc, id, el::place_at(&ds.doc, id, app.to_page(p.at))));
        let at = middle(app, dragged.unwrap_or(spot));
        seen.contains(at).then_some((id, link, at))
    };
    el::shown_on(&ds.doc, ds.page).into_iter().filter_map(one).collect()
}

/// The circle under `pos`: the nearest whose reach it is in.
fn under(app: &FigApp, ctx: &egui::Context, pos: Pos2) -> Option<(NodeId, Pos2)> {
    let reach = if ctx.input(|i| i.any_touches()) { TOUCH_REACH } else { REACH };
    let near = circles(app).into_iter().map(|(id, _, at)| (id, at, at.distance(pos))).filter(|(.., d)| *d <= reach);
    near.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(id, at, _)| (id, at))
}

/// Whether the tool in hand leaves the circles to the pointer: not one that draws where it presses.
fn tool_leaves_them(app: &FigApp) -> bool {
    matches!(app.session.tool.tool, ToolId::Move | ToolId::Hand | ToolId::Scale) && !app.canvas.space_pan
}

/// A circle that is held, first of all the canvas does with the pointer: a finger that lifts is
/// gone from the canvas already. True while one is.
pub fn held(app: &mut FigApp, ctx: &egui::Context) -> bool {
    let Some(mut p) = app.ui.links.press.take() else { return false };
    let (down, at, fingers) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.multi_touch().is_some()));
    // A second finger makes it a pinch; Escape puts it back.
    if fingers || (p.moved && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))) {
        return true;
    }
    if let Some(at) = at {
        p.moved |= p.movable && at.distance(p.from) > p.slop;
        p.at = at - p.grab;
        // Let go somewhere else without dragging: not a click.
        if !down && !p.moved && at.distance(p.from) > TOUCH_REACH {
            return true;
        }
    }
    if down {
        if p.moved {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        app.ui.links.press = Some(p);
    } else if p.moved {
        let to = app.to_page(p.at);
        app.run("board.elementLinkMove", json!({"id": p.id, "x": to.x, "y": to.y}));
    } else if p.second {
        follow(app, p.id);
    } else {
        app.ui.links.clicked = Some((p.id, ctx.input(|i| i.time), p.closed));
        ctx.request_repaint();
    }
    true
}

/// Pointer handling, before the tools. True when the pointer is a circle's, or picks a target.
pub fn input(app: &mut FigApp, ctx: &egui::Context, pos: Pos2) -> bool {
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    if app.ui.links.editor.as_ref().is_some_and(|e| e.picking) {
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        if pressed && let Some(to) = pick(app, pos) {
            finish(app, json!({"to": to}));
        }
        return true;
    }
    if tool_leaves_them(app)
        && let Some((id, at)) = under(app, ctx, pos)
    {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        if pressed {
            let movable = editable(app) && !app.session.doc().is_ok_and(|d| figcraft_engine::tools::locked_in(d, id));
            let slop = if ctx.input(|i| i.any_touches()) { TOUCH_SLOP } else { SLOP };
            let ui = &mut app.ui.links;
            let second = ui.clicked.take().is_some_and(|(c, ..)| c == id);
            let closed = ui.card.take().is_some_and(|c| c.id == id);
            ui.press = Some(Press { id, from: pos, grab: pos - at, movable, moved: false, slop, second, closed, at });
            // Down and up in one frame.
            held(app, ctx);
        }
        return true;
    }
    // A press elsewhere on the canvas closes the card, and does nothing more.
    pressed && app.ui.links.card.take().is_some()
}

/// The element a link would go to at `pos`.
fn pick(app: &FigApp, pos: Pos2) -> Option<NodeId> {
    let ds = app.session.ds().ok()?;
    let hit = app.session.hit_pick(&ds.doc, ds.page, app.to_page(pos), 4.0 / ds.view.zoom.max(1e-6), true)?;
    let to = el::owner(&ds.doc, hit);
    (app.ui.links.editor.as_ref()?.id != to).then_some(to)
}

/// Where a link goes, at once.
fn follow(app: &mut FigApp, id: NodeId) {
    app.ui.links.card = None;
    let link = app.session.doc().ok().and_then(|d| link_of(d.node(id)?).map(|l| el::target(d, &l).is_none() && !matches!(l.to, LinkTo::Url(_))));
    match link {
        // Nothing to go to: its card says so.
        Some(true) => app.ui.links.card = Some(Card { id, picture: None, grab: false }),
        Some(false) => {
            app.run("board.elementLinkOpen", json!({"id": id}));
            app.handle_ui_requests();
        }
        None => {}
    }
}

/// Put the window's element to `to` (`{url}` or `{to}`) and close it.
fn finish(app: &mut FigApp, mut to: Value) {
    let Some(id) = app.ui.links.editor.as_ref().map(|e| e.id) else { return };
    to["id"] = json!(id);
    if app.run("board.elementLink", to).is_some() {
        app.ui.links.editor = None;
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing.

/// The circles, the ring round what a link went to, and the outline of what would be picked.
pub fn draw(app: &mut FigApp, ui: &Ui, painter: &egui::Painter) {
    let ctx = painter.ctx().clone();
    let still = app.reduce_motion();
    let now = ctx.input(|i| i.time);
    ring(app, painter, now, still);
    if app.ui.links.editor.as_ref().is_some_and(|e| e.picking)
        && let Some(id) = ctx.input(|i| i.pointer.hover_pos()).filter(|p| app.canvas.rect.contains(*p)).and_then(|p| pick(app, p))
        && let Some(r) = on_screen(app, id)
    {
        painter.rect_stroke(r.expand(3.0), CornerRadius::same(4), Stroke::new(2.0, theme::canvas_accent(&ctx)), StrokeKind::Outside);
    }
    let circles = circles(app);
    if circles.is_empty() {
        return;
    }
    let phase = now % (PULSE + REST);
    let hover = ctx.input(|i| i.pointer.hover_pos()).filter(|_| tool_leaves_them(app)).and_then(|p| under(app, &ctx, p)).map(|(id, _)| id);
    for (id, link, at) in &circles {
        if !still && phase < PULSE {
            let k = (phase / PULSE) as f32;
            painter.circle_filled(*at, RADIUS * (1.0 + k * 1.8), DOT.gamma_multiply(0.5 * (1.0 - k)));
        }
        let hot = hover == Some(*id) || app.ui.links.open_card() == Some(*id);
        let secs = if still { 0.0 } else { GROW };
        let grown = ctx.animate_bool_with_time_and_easing(Id::unique(("element_link_dot", *id)), hot, secs, egui::emath::easing::cubic_out);
        let r = RADIUS * (1.0 + 0.35 * grown);
        painter.circle_filled(*at, r + RIM, Color32::WHITE);
        painter.circle_filled(*at, r, DOT);
        key(app, ui, *id, link, Rect::from_center_size(*at, Vec2::splat(r * 2.0)));
    }
    if !still {
        // Nothing moves in the rest between two pulses.
        let wait = if phase < PULSE { 1.0 / 30.0 } else { PULSE + REST - phase };
        ctx.request_repaint_after_secs(wait as f32);
    }
}

/// A circle for the keyboard and screen readers; the mouse has it in [`input`].
fn key(app: &mut FigApp, ui: &Ui, id: NodeId, link: &ElementLink, r: Rect) {
    let resp = ui.interact(r, Id::unique(("element_link", id)), Sense::focusable_noninteractive());
    let Some(name) =
        app.session.doc().ok().map(|d| trf("Link from {name} to {target}", &[("name", &el::name_of(d, id)), ("target", &goes_to(d, link))]))
    else {
        return;
    };
    a11y::link(&resp, &name);
    let pressed = resp.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Space));
    if pressed || ui.input(|i| i.has_accesskit_action_request(resp.id, egui::accesskit::Action::Click)) {
        app.ui.links.card = Some(Card { id, picture: None, grab: true });
    }
}

/// What a link goes to, in a few words.
fn goes_to(doc: &Document, link: &ElementLink) -> String {
    match (&link.to, el::target(doc, link)) {
        (LinkTo::Url(url), _) => link_host(url).to_string(),
        (_, Some(to)) => el::name_of(doc, to),
        _ => tr("something deleted").to_string(),
    }
}

fn on_screen(app: &FigApp, id: NodeId) -> Option<Rect> {
    let b = app.session.doc().ok()?.world_bounds(id)?;
    Some(Rect::from_two_pos(app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1)))
}

fn ring(app: &mut FigApp, painter: &egui::Painter, now: f64, still: bool) {
    let Some((id, since)) = app.ui.links.ring else { return };
    // Its moment starts when the view is there.
    let since = if app.ui.links.glide.is_some() { None } else { since };
    let since = since.unwrap_or(now);
    app.ui.links.ring = Some((id, Some(since)));
    let gone = now - since;
    let here = app.session.ds().is_ok_and(|d| d.doc.page_of(id) == Some(d.page));
    let Some(r) = on_screen(app, id).filter(|_| here && gone < RING) else {
        app.ui.links.ring = None;
        return;
    };
    let k = if still { 1.0 } else { (1.0 - gone / RING) as f32 };
    let accent = theme::canvas_accent(painter.ctx());
    painter.rect_stroke(r.expand(6.0), CornerRadius::same(8), Stroke::new(3.0, accent.gamma_multiply(k)), StrokeKind::Outside);
    let next = if still { RING - gone } else { 1.0 / 60.0 };
    painter.ctx().request_repaint_after_secs(next.max(0.01) as f32);
}

// ---------------------------------------------------------------------------------------------
// The card and the window.

/// A click that turned out to be one, the card and the window.
pub fn show(app: &mut FigApp, ctx: &egui::Context) {
    if let Some((id, at, closed)) = app.ui.links.clicked {
        let wait = ctx.memory(|m| m.options.input_options.max_double_click_delay) - (ctx.input(|i| i.time) - at);
        if wait > 0.0 {
            ctx.request_repaint_after_secs(wait as f32);
        } else {
            app.ui.links.clicked = None;
            if !closed {
                app.ui.links.card = Some(Card { id, picture: None, grab: false });
            }
        }
    }
    window(app, ctx);
    card(app, ctx);
}

/// Where a card `size` big goes beside a circle at `at`: right of it, else left, in the canvas.
fn beside(at: Pos2, size: Vec2, canvas: Rect) -> Pos2 {
    let right = at.x + RADIUS + 10.0;
    let x = if right + size.x > canvas.max.x - 8.0 { at.x - RADIUS - 10.0 - size.x } else { right };
    let x = x.min(canvas.max.x - 8.0 - size.x).max(canvas.min.x + 8.0);
    pos2(x, (at.y - 24.0).min(canvas.max.y - 8.0 - size.y).max(canvas.min.y + 8.0))
}

/// How big area `id` was, for its place this time.
fn size_of(ctx: &egui::Context, id: Id, or: Vec2) -> Vec2 {
    ctx.memory(|m| m.area_rect(id)).map_or(or, |r| r.size())
}

enum Act {
    Follow,
    Edit,
    Remove,
}

fn card(app: &mut FigApp, ctx: &egui::Context) {
    let Some(mut card) = app.ui.links.card.take() else { return };
    // Its circle went: the element was deleted, hidden or scrolled away, or the page changed.
    let Some((_, link, at)) = circles(app).into_iter().find(|(id, ..)| *id == card.id) else { return };
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        return;
    }
    let t = Tokens::get(ctx);
    let edits = editable(app);
    let about = match &link.to {
        LinkTo::Url(url) => about(app, ctx, url),
        _ => None,
    };
    let to = app.session.doc().ok().and_then(|d| el::target(d, &link));
    if let Some(to) = to {
        picture(app, ctx, &mut card, to);
    }
    let area = Id::unique("element_link_card");
    let mut act = None;
    let place = beside(at, size_of(ctx, area, vec2(CARD_W, 140.0)), app.canvas.rect);
    let shown = egui::Area::new(area).order(egui::Order::Foreground).fixed_pos(place).show(ctx, |ui| {
        popover_frame(&t).show(ui, |ui| {
            ui.set_width(CARD_W - 24.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            let go = match (&link.to, to) {
                (LinkTo::Url(url), _) => {
                    outside(ui, url, about.as_ref(), &t);
                    Some(tr("Open in new window"))
                }
                (_, Some(to)) => {
                    inside(app, ui, to, &card, &t);
                    Some(if app.session.doc().is_ok_and(|d| d.pages.contains(&to)) { tr("Go to page") } else { tr("Go to element") })
                }
                _ => {
                    said(ui, tr("What this link goes to was deleted"), semibold(12.0), t.text);
                    None
                }
            };
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(go) = go {
                    let b = widgets::button(ui, go, true, true);
                    if std::mem::take(&mut card.grab) {
                        b.request_focus();
                    }
                    if b.clicked() {
                        act = Some(Act::Follow);
                    }
                }
                if edits {
                    if widgets::button(ui, if go.is_some() { tr("Edit") } else { tr("Change") }, go.is_none(), true).clicked() {
                        act = Some(Act::Edit);
                    }
                    if widgets::button(ui, tr("Remove"), false, true).clicked() {
                        act = Some(Act::Remove);
                    }
                }
            });
        })
    });
    match act {
        Some(Act::Follow) => follow(app, card.id),
        Some(Act::Edit) => edit(app, card.id),
        Some(Act::Remove) => {
            app.run("board.elementLinkRemove", json!({"id": card.id}));
        }
        // A press, not a click: the click that opened it ends in this very frame.
        None if ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p))) => {}
        None => app.ui.links.card = Some(card),
    }
}

/// A wrapped line of at most three rows.
fn said(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat { font_id: font, color, ..Default::default() });
    job.wrap = egui::text::TextWrapping { max_width: ui.available_width(), max_rows: 3, ..Default::default() };
    ui.add(egui::Label::new(job).selectable(false));
}

/// What an address is: its page's own words when they are known, and always where it really goes.
fn outside(ui: &mut Ui, url: &str, about: Option<&Option<About>>, t: &Tokens) {
    let host = link_host(url);
    match about {
        Some(Some(a)) => {
            if let Some(Shown::Ready(picture)) = &a.picture {
                cover(ui, picture);
            }
            let site = if a.site.is_empty() { host } else { &a.site };
            match &a.icon {
                Some(Shown::Ready(icon)) => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // Drawn for a browser's light tab: a dark one would be lost on a dark card.
                        ui.add(egui::Image::new((icon.id(), vec2(16.0, 16.0))).bg_fill(Color32::WHITE).corner_radius(CornerRadius::same(3)));
                        said(ui, site, regular(11.0), t.text_secondary);
                    });
                }
                _ if site != host || !a.title.is_empty() => said(ui, site, regular(11.0), t.text_secondary),
                _ => {}
            }
            said(ui, if a.title.is_empty() { host } else { &a.title }, semibold(13.0), t.text);
            if !a.text.is_empty() {
                said(ui, &a.text, regular(11.0), t.text_secondary);
            }
        }
        waiting => {
            said(ui, host, semibold(13.0), t.text);
            if waiting.is_some() {
                said(ui, tr("Loading preview…"), regular(11.0), t.text_secondary);
            }
        }
    }
    let width = ui.available_width();
    let short = elide_font(ui, url, width, regular(11.0));
    ui.add(egui::Label::new(egui::RichText::new(short).font(regular(11.0)).color(t.text_tertiary)).selectable(false)).on_hover_text(url);
}

/// A page's picture over the width of the card, in the shape most sites give theirs: a little is
/// cut off one of nearly that shape, any other is shown whole.
fn cover(ui: &mut Ui, picture: &egui::TextureHandle) {
    let width = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(width, (width / 1.91).round()), Sense::hover());
    let size = picture.size_vec2();
    let corners = CornerRadius::same(6);
    let (wide, high) = (size.x / r.width(), size.y / r.height());
    if wide.max(high) > 1.4 * wide.min(high) {
        ui.painter().rect_filled(r, corners, Color32::WHITE);
        let whole = Rect::from_center_size(r.center(), size / wide.max(high));
        egui::Image::new((picture.id(), size)).corner_radius(corners).paint_at(ui, whole);
        return;
    }
    let uv = Rect::from_center_size(pos2(0.5, 0.5), r.size() * wide.min(high) / size);
    egui::Image::new((picture.id(), size)).uv(uv).corner_radius(corners).paint_at(ui, r);
}

/// What an element or a page of this board is: a picture of it, its name and its page.
fn inside(app: &FigApp, ui: &mut Ui, to: NodeId, card: &Card, t: &Tokens) {
    if let Some((.., Some(picture))) = &card.picture {
        let size = picture.size_vec2() / ui.ctx().pixels_per_point();
        let fit = (ui.available_width() / size.x).min(PICTURE_H / size.y).min(1.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y * fit + 12.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(6), theme::canvas_page(ui.ctx()));
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        ui.painter().image(picture.id(), Rect::from_center_size(r.center(), size * fit), uv, Color32::WHITE);
    }
    let Ok(ds) = app.session.ds() else { return };
    said(ui, &el::name_of(&ds.doc, to), semibold(13.0), t.text);
    let page = ds.doc.page_of(to);
    let name = page.and_then(|p| ds.doc.node(p)).map(|n| n.name.as_str()).unwrap_or_default();
    let where_ = match page {
        _ if page == Some(to) => tr("A page of this board").to_string(),
        p if p == Some(ds.page) => tr("On this page").to_string(),
        _ => trf("On the page {name}", &[("name", &name)]),
    };
    said(ui, &where_, regular(11.0), t.text_secondary);
}

/// Make the card's picture of `to` once, and again when the board changed.
fn picture(app: &FigApp, ctx: &egui::Context, card: &mut Card, to: NodeId) {
    let Ok(ds) = app.session.ds() else { return };
    let version = std::sync::Arc::as_ptr(&ds.doc) as usize;
    if card.picture.as_ref().is_some_and(|(id, revision, _)| *id == to && *revision == version) {
        return;
    }
    let made = || {
        let doc = &ds.doc;
        if doc.subtree(to).len() > MOST_LAYERS {
            return None;
        }
        let layers = if doc.pages.contains(&to) { doc.node(to)?.children.clone() } else { vec![to] };
        let b = doc.world_bounds(to).filter(|b| b.width() > 0.0 || b.height() > 0.0)?.inflate(4.0, 4.0);
        let ppp = f64::from(ctx.pixels_per_point());
        let fit = (f64::from(CARD_W - 24.0) / b.width()).min(f64::from(PICTURE_H) / b.height()).min(1.0);
        let pix = figcraft_render::render_area(doc, &layers, b, fit * ppp)?;
        let image = crate::render_worker::screen_image(&pix, doc.color_profile);
        Some(ctx.load_texture("element_link_picture", image, egui::TextureOptions::LINEAR))
    };
    card.picture = Some((to, version, made()));
}

/// What the page at `url` says of itself; the host is asked the first time. `None`: no host to ask.
fn about(app: &mut FigApp, ctx: &egui::Context, url: &str) -> Option<Option<About>> {
    if let Some(known) = app.ui.links.abouts.get_mut(url) {
        if let Some(a) = known {
            for shown in [&mut a.icon, &mut a.picture].into_iter().flatten() {
                shown.load(ctx);
            }
        }
        return Some(known.clone());
    }
    if url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")) || !app.services.link_preview(url) {
        return None;
    }
    if app.ui.links.abouts.len() >= KEPT {
        app.ui.links.abouts.clear();
    }
    app.ui.links.abouts.insert(url.to_string(), None);
    Some(None)
}

/// The address typed, as a link takes it: `example.com/a` too.
pub fn typed_address(text: &str) -> Option<String> {
    let text = text.trim();
    if figcraft_doc::followable(text) {
        return Some(text.to_string());
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or("");
    let domain = host.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && end.chars().count() > 1 && end.chars().all(char::is_alphabetic));
    let full = format!("https://{text}");
    (domain && !host.contains([':', '@']) && figcraft_doc::followable(&full)).then_some(full)
}

/// The pages and elements of the board whose name has `query` in it, this page's first. Nothing
/// typed: the pages.
pub fn search(doc: &Document, page: NodeId, on: NodeId, query: &str) -> Vec<Found> {
    let query = query.trim().to_lowercase();
    let mut pages: Vec<NodeId> = doc.pages.iter().copied().filter(|p| !doc.is_divider(*p)).collect();
    pages.sort_by_key(|p| *p != page);
    let named = |id: NodeId, on: NodeId| Found { id, name: el::name_of(doc, id), page: doc.node(on).map(|n| n.name.clone()).unwrap_or_default() };
    let mut found: Vec<Found> = pages.iter().map(|p| named(*p, *p)).filter(|f| f.name.to_lowercase().contains(&query)).collect();
    if query.is_empty() {
        return found;
    }
    for p in pages {
        for id in doc.subtree(p) {
            if found.len() >= ROWS {
                return found;
            }
            if id != p && id != on && el::owner(doc, id) == id && el::shows(doc, id) {
                let one = named(id, p);
                if one.name.to_lowercase().contains(&query) {
                    found.push(one);
                }
            }
        }
    }
    found
}

fn window(app: &mut FigApp, ctx: &egui::Context) {
    let Some(mut e) = app.ui.links.editor.take() else { return };
    let Ok(ds) = app.session.ds() else { return };
    let Some(n) = ds.doc.node(e.id) else { return };
    if !editable(app) {
        return;
    }
    let had = link_of(n);
    let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let t = Tokens::get(ctx);
    if e.picking {
        let label = tr("Click what the link goes to. You can change page first.");
        let cancel = widgets::canvas_banner(ctx, Id::unique("element_link_pick"), app.canvas.rect, |ui| {
            let r = ui.label(egui::RichText::new(label).font(semibold(11.0)).color(t.text));
            a11y::announce(&r, label);
            widgets::button(ui, tr("Cancel"), false, true).clicked()
        });
        e.picking = !(cancel || escape);
        e.grab = !e.picking;
        app.ui.links.editor = Some(e);
        return;
    }
    if escape {
        return;
    }
    if e.found.as_ref().is_none_or(|(q, _)| *q != e.text) {
        e.found = Some((e.text.clone(), search(&ds.doc, ds.page, e.id, &e.text)));
    }
    // The click that opened it is no click elsewhere.
    let first = e.grab;
    let address = typed_address(&e.text);
    let found = e.found.as_ref().map(|f| f.1.clone()).unwrap_or_default();
    // By its circle, else where that would be.
    let spot = if ds.doc.page_of(e.id) == Some(ds.page) { el::spot(&ds.doc, e.id, had.as_ref().and_then(|l| l.at)) } else { None };
    let at = spot.map_or(app.canvas.rect.center(), |s| middle(app, s));
    let (mut done, mut remove, mut close) = (None, false, false);
    let area = Id::unique("element_link_editor");
    let place = beside(at, size_of(ctx, area, vec2(EDITOR_W, 260.0)), app.canvas.rect);
    let shown = egui::Area::new(area).order(egui::Order::Foreground).fixed_pos(place).show(ctx, |ui| {
        popover_frame(&t).show(ui, |ui| {
            ui.set_width(EDITOR_W - 24.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            ui.label(egui::RichText::new(if had.is_some() { tr("Edit link") } else { tr("Add link") }).font(semibold(12.0)).color(t.text));
            let hint = tr("Paste an address or search this board");
            let field = Id::unique("element_link_text");
            let enter = ui.memory(|m| m.has_focus(field)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            let width = ui.available_width();
            let r = widgets::text_input(ui, field, &mut e.text, width, hint);
            a11y::text(&r, hint, &e.text);
            if std::mem::take(&mut e.grab) {
                r.request_focus();
            }
            widgets::select_all_on_focus(ui, &r, &e.text);
            if enter {
                let first = found.first().filter(|_| !e.text.trim().is_empty()).map(|f| json!({"to": f.id}));
                done = address.clone().map(|url| json!({"url": url})).or(first);
            }
            egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(url) = &address
                    && row(ui, Icon::Link, url, link_host(url), &t)
                {
                    done = Some(json!({"url": url}));
                }
                for f in &found {
                    let page = app.session.doc().is_ok_and(|d| d.pages.contains(&f.id));
                    let (icon, second) = if page { (Icon::Page, tr("Page")) } else { (Icon::Layers, f.page.as_str()) };
                    if row(ui, icon, &f.name, second, &t) {
                        done = Some(json!({"to": f.id}));
                    }
                }
                if address.is_none() && found.is_empty() {
                    let r = ui.label(egui::RichText::new(tr("Nothing found")).font(regular(11.0)).color(t.text_secondary));
                    a11y::announce(&r, tr("Nothing found"));
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                e.picking = widgets::button(ui, tr("Pick on the board"), false, true).clicked();
                remove = had.is_some() && widgets::button(ui, tr("Remove"), false, true).clicked();
                close = widgets::button(ui, tr("Cancel"), false, true).clicked();
            });
        })
    });
    let id = e.id;
    if !close && (first || e.picking || !shown.response.clicked_elsewhere()) {
        app.ui.links.editor = Some(e);
    }
    if remove {
        app.ui.links.editor = None;
        app.run("board.elementLinkRemove", json!({"id": id}));
    } else if let Some(to) = done {
        finish(app, to);
    }
}

/// A row of the window: an icon, a name and where that is. True when it was chosen.
fn row(ui: &mut Ui, icon: Icon, name: &str, second: &str, t: &Tokens) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    a11y::button(&resp, &format!("{name}, {second}"));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.min.x + 14.0, r.center().y), Vec2::splat(14.0)), icon, t.icon_secondary);
    let (x, room) = (r.min.x + 28.0, r.width() - 34.0);
    let name = elide_font(ui, name, room, regular(12.0));
    let second = elide_font(ui, second, room, regular(10.0));
    ui.painter().text(pos2(x, r.min.y + 11.0), Align2::LEFT_CENTER, name, regular(12.0), t.text);
    ui.painter().text(pos2(x, r.min.y + 25.0), Align2::LEFT_CENTER, second, regular(10.0), t.text_secondary);
    resp.clicked()
}
