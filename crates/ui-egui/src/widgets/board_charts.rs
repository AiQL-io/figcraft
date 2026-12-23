//! Boards in the UI, continued: the toolbar's charts, diagrams and maps picker, a popover with a picture
//! of each kind (a click places it as an example and opens its data or text), and a chart's and a
//! map's part of the bar over the selection.

use std::collections::HashMap;

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use figcraft_doc::{ChartKind, Document, MapShow, NodeId};
use figcraft_engine::{Session, board_chart, board_diagram, board_map};
use serde_json::json;

use crate::FigApp;
use crate::a11y;
use crate::i18n::{tr, tr_noop};
use crate::icons::Icon;
use crate::theme::{Tokens, regular, semibold};
use crate::toolbar::tool_cell;

/// The picker's key while it is open (`app.ui.tool_flyout`).
pub(crate) const KEY: &str = "board_charts";
const CARD: egui::Vec2 = vec2(116.0, 92.0);
const PICTURE_H: f32 = 64.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const TITLE_H: f32 = 26.0;

/// The charts button at `at` (its left edge, the toolbar's middle) and, while open, its picker
/// above the toolbar (whose top is `top`).
pub(crate) fn button(app: &mut FigApp, ui: &mut Ui, at: Pos2, top: f32, t: &Tokens) {
    let r = Rect::from_min_size(pos2(at.x, at.y - 16.0), vec2(32.0, 32.0));
    let open = app.ui.tool_flyout == Some(KEY);
    let resp = tool_cell(ui, t, r, KEY, Icon::Chart, open, tr("Charts, diagrams and maps"));
    if open {
        a11y::popup(&mut app.ui.nav, resp.id, area_id());
    }
    if resp.clicked() {
        app.ui.tool_flyout = if open { None } else { Some(KEY) };
    }
    if app.ui.tool_flyout == Some(KEY) {
        picker(app, ui, r, top - 8.0, t);
    }
}

fn area_id() -> egui::Id {
    egui::Id::unique("board_charts_area")
}

/// Something a page that hosts the app places on a board with a window of its own, from what only
/// the page has. The picker offers those the host says it has (`app.ui.host_offers`); choosing one
/// asks the host for it (`app.ui.host_pick`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostOffer {
    /// A chart of the host's own data.
    Chart,
    /// A map of streets, or other streets for the selected map.
    StreetMap,
}

impl HostOffer {
    pub const ALL: [HostOffer; 2] = [HostOffer::Chart, HostOffer::StreetMap];

    /// Its name between the host and the app.
    pub fn id(self) -> &'static str {
        match self {
            HostOffer::Chart => "chart",
            HostOffer::StreetMap => "streetMap",
        }
    }

    fn label(self) -> &'static str {
        match self {
            HostOffer::Chart => tr_noop("Chart from analysis"),
            HostOffer::StreetMap => tr_noop("Street map"),
        }
    }

    fn preview(self) -> Option<(Document, NodeId)> {
        match self {
            HostOffer::Chart => {
                let cells = json!([["", "A", "B"], ["Q1", 4, 3], ["Q2", 6, 4], ["Q3", 5, 6], ["Q4", 8, 7]]);
                let mut s = Session::new();
                s.execute("file.newBoard", &json!({})).ok()?;
                let made = s.execute("board.chart", &json!({"kind": "column", "cells": cells, "x": 0, "y": 0})).ok()?;
                Some((s.doc().ok()?.clone(), figcraft_engine::params::id_of(&made["id"])?))
            }
            HostOffer::StreetMap => board_map::preview_streets(),
        }
    }
}

/// Something the picker offers.
#[derive(Clone, Copy)]
enum Offer {
    Chart(ChartKind),
    Diagram(&'static str),
    Map(MapShow),
    Host(HostOffer),
}

impl Offer {
    fn label(self) -> &'static str {
        match self {
            Offer::Chart(k) => k.label(),
            Offer::Diagram(k) => board_diagram::label(k),
            Offer::Map(k) => k.label(),
            Offer::Host(k) => k.label(),
        }
    }

    /// Its picture's key.
    fn key(self) -> (u8, &'static str) {
        match self {
            Offer::Chart(k) => (0, k.id()),
            Offer::Diagram(k) => (1, k),
            Offer::Map(k) => (2, k.id()),
            Offer::Host(k) => (3, k.id()),
        }
    }

    fn preview(self) -> Option<(Document, NodeId)> {
        match self {
            Offer::Chart(k) => board_chart::preview(k),
            Offer::Diagram(k) => board_diagram::preview(k),
            Offer::Map(k) => board_map::preview(k),
            Offer::Host(k) => k.preview(),
        }
    }

    fn place(self, app: &mut FigApp) {
        let made = match self {
            Offer::Chart(k) => app.run("board.chart", json!({"kind": k.id(), "edit": true})),
            Offer::Diagram(k) => app.run("board.diagram", json!({"kind": k, "edit": true})),
            Offer::Map(k) => app.run("board.map", json!({"show": k.id(), "edit": true})),
            Offer::Host(k) => {
                app.ui.host_pick = Some(k);
                None
            }
        };
        if let Some(id) = made.and_then(|m| figcraft_engine::params::id_of(&m["id"])) {
            show(app, id);
        }
    }
}

/// Moves the view to layer `id` when it isn't wholly in it: the free place it went to may be past
/// the edge. It is shown smaller only when it is larger than the view.
fn show(app: &mut FigApp, id: NodeId) {
    let Some(b) = app.session.doc().ok().and_then(|d| d.world_bounds(id)) else { return };
    let r = Rect::from_two_pos(app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1));
    // Clear of the bar above it and the toolbar below.
    let mut view = app.canvas.rect.shrink2(vec2(16.0, 0.0));
    (view.min.y, view.max.y) = (view.min.y + 72.0, view.max.y - 80.0);
    if view.contains_rect(r) {
        return;
    }
    let zoom = app.session.ds().map_or(1.0, |ds| ds.view.zoom);
    let fit = f64::from((view.width() / r.width()).min(view.height() / r.height()).min(1.0));
    app.run("view.set", json!({"cx": b.center().x, "cy": b.center().y, "zoom": zoom * fit}));
}

/// The picture of what is offered: its example, as it is placed.
fn picture(ctx: &egui::Context, offer: Offer) -> Option<egui::TextureHandle> {
    let (doc, layer) = offer.preview()?;
    let n = doc.node(layer)?;
    let b = figcraft_geom::Rect::new(0.0, 0.0, n.width, n.height);
    let fit = (f64::from(CARD.x - 8.0) / b.width()).min(f64::from(PICTURE_H) / b.height());
    // Drawn twice as large, so thin lines and small letters stay smooth.
    let pix = figcraft_render::render_area(&doc, &[layer], b, (fit * 2.0 * f64::from(ctx.pixels_per_point())).min(1.0))?;
    let image = crate::render_worker::screen_image(&pix, doc.color_profile);
    Some(ctx.load_texture(format!("board-chart-{:?}", offer.key()), image, egui::TextureOptions::LINEAR))
}

/// The pictures, drawn the first time the picker opens.
#[derive(Clone, Default)]
struct Pictures(HashMap<(u8, &'static str), Option<egui::TextureHandle>>);

/// The picker's groups, each under its title, the host's own at the end of theirs.
fn groups(host: &[HostOffer]) -> [(&'static str, Vec<Offer>); 3] {
    let hosts = |k: HostOffer| host.contains(&k).then_some(Offer::Host(k));
    [
        (tr("Charts and infographics"), ChartKind::ALL.into_iter().map(Offer::Chart).chain(hosts(HostOffer::Chart)).collect()),
        (tr("Diagrams"), board_diagram::KINDS.iter().map(|k| Offer::Diagram(k.0)).collect()),
        (tr("Maps"), MapShow::ALL.into_iter().map(Offer::Map).chain(hosts(HostOffer::StreetMap)).collect()),
    ]
}

/// The picker: a card for each kind, its bottom at `bottom`, from the button `anchor`'s right edge
/// leftwards, or mirrored from its left edge rightwards (inside the canvas).
fn picker(app: &mut FigApp, ui: &mut Ui, anchor: Rect, bottom: f32, t: &Tokens) {
    let ctx = ui.ctx().clone();
    let groups = groups(&app.ui.host_offers);
    let mut pictures: Pictures = ctx.data(|d| d.get_temp(area_id())).unwrap_or_default();
    for offer in groups.iter().flat_map(|g| &g.1) {
        pictures.0.entry(offer.key()).or_insert_with(|| picture(&ctx, *offer));
    }
    let canvas = app.canvas.rect;
    let height = |columns: usize| 2.0 * PAD + groups.iter().map(|g| TITLE_H + g.1.len().div_ceil(columns) as f32 * (CARD.y + GAP)).sum::<f32>() - GAP;
    // As narrow as the window is tall enough for.
    let columns = if bottom - height(5) >= canvas.min.y + 8.0 { 5 } else { 7 };
    let size = vec2(columns as f32 * (CARD.x + GAP) - GAP + 2.0 * PAD, height(columns));
    let start = if app.ui.mirrored { anchor.min.x } else { anchor.max.x - size.x };
    let x = start.min(canvas.max.x - size.x - 8.0).max(canvas.min.x + 8.0);
    let mut chosen = None;
    egui::Area::new(area_id()).fixed_pos(pos2(x, bottom - size.y)).order(egui::Order::Foreground).show(&ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        a11y::container_bounds(ui, rect);
        ui.painter().rect_filled(rect, CornerRadius::same(crate::theme::MENU_RADIUS), t.menu);
        let mut y = rect.min.y + PAD;
        for (title, offers) in &groups {
            let at = pos2(rect.min.x + PAD + 2.0, y + 8.0);
            ui.painter().text(at, Align2::LEFT_CENTER, *title, semibold(12.0), t.menu_text);
            y += TITLE_H;
            for (i, offer) in offers.iter().enumerate() {
                let at = pos2(rect.min.x + PAD + (i % columns) as f32 * (CARD.x + GAP), y + (i / columns) as f32 * (CARD.y + GAP));
                if card(ui, *offer, pictures.0.get(&offer.key()).and_then(Option::as_ref), at, t) {
                    chosen = Some(*offer);
                }
            }
            y += offers.len().div_ceil(columns) as f32 * (CARD.y + GAP);
        }
    });
    ctx.data_mut(|d| d.insert_temp(area_id(), pictures));
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ui.tool_flyout = None;
    }
    if let Some(offer) = chosen {
        offer.place(app);
        app.ui.tool_flyout = None;
    }
}

/// One card of the picker at `at`: its picture over its name. True when it is chosen.
fn card(ui: &mut Ui, offer: Offer, picture: Option<&egui::TextureHandle>, at: Pos2, t: &Tokens) -> bool {
    let r = Rect::from_min_size(at, CARD);
    let resp = ui.interact(r, ui.scope_id().with(("board_chart", offer.key())), Sense::click());
    let label = tr(offer.label());
    a11y::menu_item(&resp, label, "", None);
    a11y::own_focus(&resp);
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(r, CornerRadius::same(8), t.menu_hover);
    }
    let pic = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(CARD.x - 8.0, PICTURE_H));
    p.rect_filled(pic, CornerRadius::same(6), egui::Color32::WHITE);
    if let Some(tex) = picture {
        let s = tex.size_vec2();
        let k = (pic.width() / s.x).min(pic.height() / s.y);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(tex.id(), Rect::from_center_size(pic.center(), s * k), whole, egui::Color32::WHITE);
    }
    p.rect_stroke(pic, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
    p.text(pos2(r.min.x + 6.0, pic.max.y + 12.0), Align2::LEFT_CENTER, label, regular(12.0), t.menu_text);
    resp.clicked()
}

/// The kind menu's width: its name ("Progress rings") and the chevron.
const KIND_W: f32 = 116.0;
/// The chart part's width (with the gaps after it).
pub(crate) const CHART_PART_W: f32 = KIND_W + 8.0 + crate::board_bar::OPEN_W;

/// A chart's part of the bar over the selection from `x`: what it is drawn as, and its data.
pub(crate) fn chart_part(app: &mut FigApp, ui: &mut Ui, (id, kind): (NodeId, ChartKind), at: Pos2, t: &Tokens) {
    let (tip, name) = (tr("Chart type"), tr(kind.label()));
    let resp = crate::board_bar::menu_button(ui, (at, KIND_W), "bb_chart_kind", (tip, &format!("{tip} {name}")), name, t);
    crate::right::menu_popup(&resp).show(|ui| {
        for k in ChartKind::ALL {
            if crate::right::menu_check(ui, k == kind, tr(k.label()), "") {
                app.run("board.chartEdit", json!({"id": id, "kind": k.id()}));
                ui.close();
            }
        }
    });
    let x = crate::board_bar::divider(at.x + KIND_W);
    if edit_button(ui, pos2(x, at.y), "bb_chart_data", tr("Edit data"), t) {
        crate::chart_data::request(app, &json!({"id": id}));
    }
}

/// How the bar over a map changes where it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapWhere {
    /// A menu of the parts of the world.
    Menu,
    /// It is of streets, which the host changes.
    Host,
    /// It is of streets, and nothing here has others.
    Fixed,
}

impl MapWhere {
    pub(crate) fn of(streets: bool, host: &[HostOffer]) -> Self {
        match streets {
            false => Self::Menu,
            true if host.contains(&HostOffer::StreetMap) => Self::Host,
            true => Self::Fixed,
        }
    }
}

/// The width of a map's part of the bar: what it shows, where, its places.
pub(crate) fn map_part_w(place: MapWhere) -> f32 {
    let area = match place {
        MapWhere::Menu => AREA_W + 16.0,
        MapWhere::Host => crate::board_bar::OPEN_W + 8.0,
        MapWhere::Fixed => 8.0,
    };
    KIND_W + 32.0 + area + crate::board_bar::OPEN_W
}

const AREA_W: f32 = 72.0;

/// A map's part of the bar over the selection from `x`.
pub(crate) fn map_part(app: &mut FigApp, ui: &mut Ui, (id, show, place): (NodeId, MapShow, MapWhere), at: Pos2, t: &Tokens) {
    let (tip, name, wide) = (tr("Map type"), tr(show.label()), KIND_W + 32.0);
    let resp = crate::board_bar::menu_button(ui, (at, wide), "bb_map_show", (tip, &format!("{tip} {name}")), name, t);
    crate::right::menu_popup(&resp).show(|ui| {
        // Streets have no countries to colour.
        for k in MapShow::ALL.into_iter().filter(|k| place == MapWhere::Menu || *k != MapShow::Countries) {
            if crate::right::menu_check(ui, k == show, tr(k.label()), "") {
                app.run("board.mapEdit", json!({"id": id, "show": k.id()}));
                ui.close();
            }
        }
    });
    let mut x = crate::board_bar::divider(at.x + wide);
    if place == MapWhere::Menu {
        let area = tr("Area");
        let resp = crate::board_bar::menu_button(ui, (pos2(x, at.y), AREA_W), "bb_map_area", (area, area), area, t);
        crate::right::menu_popup(&resp).show(|ui| {
            let fit = std::iter::once((tr("Fit the places"), json!(null)));
            for (label, area) in fit.chain(board_map::areas().map(|a| (tr(a), json!(a)))) {
                if crate::right::menu_check(ui, false, label, "") {
                    app.run("board.mapEdit", json!({"id": id, "area": area}));
                    ui.close();
                }
            }
        });
        x = crate::board_bar::divider(x + AREA_W);
    }
    if place == MapWhere::Host {
        if edit_button(ui, pos2(x, at.y), "bb_map_streets", tr("Change area"), t) {
            app.ui.host_pick = Some(HostOffer::StreetMap);
        }
        x = crate::board_bar::divider(x + crate::board_bar::OPEN_W - 8.0);
    }
    if edit_button(ui, pos2(x, at.y), "bb_map_places", tr("Edit places"), t) {
        crate::diagram_text::request(app, &json!({"id": id}));
    }
}

/// A button at the end of the bar that opens the window an object is edited in. True when clicked.
pub(crate) fn edit_button(ui: &mut Ui, at: Pos2, key: &str, label: &str, t: &Tokens) -> bool {
    let r = Rect::from_min_size(pos2(at.x, at.y - 14.0), vec2(crate::board_bar::OPEN_W - 8.0, 28.0));
    let resp = ui.interact(r, ui.scope_id().with(key), Sense::click());
    a11y::button(&resp, label);
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, semibold(11.0), t.text);
    resp.clicked()
}
