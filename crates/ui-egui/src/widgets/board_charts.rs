//! Boards in the UI, continued: the toolbar's charts picker, a popover with a picture of each kind
//! of chart and figure (a click places it with example data and opens the data), and a chart's part
//! of the bar over the selection.

use std::collections::HashMap;

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use figcraft_doc::{ChartKind, NodeId};
use serde_json::json;

use crate::FigApp;
use crate::a11y;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::theme::{Tokens, regular, semibold};
use crate::toolbar::tool_cell;

/// The picker's key while it is open (`app.ui.tool_flyout`).
pub(crate) const KEY: &str = "board_charts";
const CARD: egui::Vec2 = vec2(116.0, 92.0);
const PICTURE_H: f32 = 64.0;
const COLUMNS: usize = 5;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const TITLE_H: f32 = 26.0;

/// The charts button at `at` (its left edge, the toolbar's middle) and, while open, its picker
/// above the toolbar (whose top is `top`).
pub(crate) fn button(app: &mut FigApp, ui: &mut Ui, at: Pos2, top: f32, t: &Tokens) {
    let r = Rect::from_min_size(pos2(at.x, at.y - 16.0), vec2(32.0, 32.0));
    let open = app.ui.tool_flyout == Some(KEY);
    let resp = tool_cell(ui, t, r, KEY, Icon::Chart, open, tr("Charts and infographics"));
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

/// A kind's picture: its example, as it is placed.
fn picture(ctx: &egui::Context, kind: ChartKind) -> Option<egui::TextureHandle> {
    let (doc, layer) = figcraft_engine::board_chart::preview(kind)?;
    let n = doc.node(layer)?;
    let b = figcraft_geom::Rect::new(0.0, 0.0, n.width, n.height);
    let fit = (f64::from(CARD.x - 8.0) / b.width()).min(f64::from(PICTURE_H) / b.height());
    // Drawn twice as large, so thin lines and small letters stay smooth.
    let pix = figcraft_render::render_area(&doc, &[layer], b, (fit * 2.0 * f64::from(ctx.pixels_per_point())).min(1.0))?;
    let image = crate::render_worker::screen_image(&pix, doc.color_profile);
    Some(ctx.load_texture(format!("board-chart-{}", kind.id()), image, egui::TextureOptions::LINEAR))
}

/// The pictures, drawn the first time the picker opens.
#[derive(Clone, Default)]
struct Pictures(HashMap<&'static str, Option<egui::TextureHandle>>);

/// The picker: a card for each kind, its bottom at `bottom`, from the button `anchor`'s right edge
/// leftwards, or mirrored from its left edge rightwards (inside the canvas).
fn picker(app: &mut FigApp, ui: &mut Ui, anchor: Rect, bottom: f32, t: &Tokens) {
    let ctx = ui.ctx().clone();
    let mut pictures: Pictures = ctx.data(|d| d.get_temp(area_id())).unwrap_or_default();
    for kind in ChartKind::ALL {
        pictures.0.entry(kind.id()).or_insert_with(|| picture(&ctx, kind));
    }
    let rows = ChartKind::ALL.len().div_ceil(COLUMNS);
    let size = vec2(COLUMNS as f32 * (CARD.x + GAP) - GAP + 2.0 * PAD, TITLE_H + rows as f32 * (CARD.y + GAP) - GAP + 2.0 * PAD);
    let canvas = app.canvas.rect;
    let start = if app.ui.mirrored { anchor.min.x } else { anchor.max.x - size.x };
    let x = start.min(canvas.max.x - size.x - 8.0).max(canvas.min.x + 8.0);
    let mut chosen = None;
    egui::Area::new(area_id()).fixed_pos(pos2(x, bottom - size.y)).order(egui::Order::Foreground).show(&ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        a11y::container_bounds(ui, rect);
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(crate::theme::MENU_RADIUS), t.menu);
        let title = pos2(rect.min.x + PAD + 2.0, rect.min.y + PAD + 8.0);
        p.text(title, Align2::LEFT_CENTER, tr("Charts and infographics"), semibold(12.0), t.menu_text);
        for (i, kind) in ChartKind::ALL.into_iter().enumerate() {
            let (col, row) = (i % COLUMNS, i / COLUMNS);
            let at = pos2(rect.min.x + PAD + col as f32 * (CARD.x + GAP), rect.min.y + PAD + TITLE_H + row as f32 * (CARD.y + GAP));
            let r = Rect::from_min_size(at, CARD);
            let resp = ui.interact(r, ui.scope_id().with(("board_chart", i)), Sense::click());
            let label = tr(kind.label());
            a11y::menu_item(&resp, label, "", None);
            a11y::own_focus(&resp);
            let p = ui.painter();
            if resp.hovered() || resp.has_focus() {
                p.rect_filled(r, CornerRadius::same(8), t.menu_hover);
            }
            let pic = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(CARD.x - 8.0, PICTURE_H));
            p.rect_filled(pic, CornerRadius::same(6), egui::Color32::WHITE);
            if let Some(tex) = pictures.0.get(kind.id()).and_then(Option::as_ref) {
                let s = tex.size_vec2();
                let k = (pic.width() / s.x).min(pic.height() / s.y);
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                p.image(tex.id(), Rect::from_center_size(pic.center(), s * k), whole, egui::Color32::WHITE);
            }
            p.rect_stroke(pic, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
            p.text(pos2(r.min.x + 6.0, pic.max.y + 12.0), Align2::LEFT_CENTER, label, regular(12.0), t.menu_text);
            if resp.clicked() {
                chosen = Some(kind);
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(area_id(), pictures));
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ui.tool_flyout = None;
    }
    if let Some(kind) = chosen {
        app.run("board.chart", json!({"kind": kind.id(), "edit": true}));
        app.ui.tool_flyout = None;
    }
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
    let r = Rect::from_min_size(pos2(x, at.y - 14.0), vec2(crate::board_bar::OPEN_W - 8.0, 28.0));
    let resp = ui.interact(r, ui.scope_id().with("bb_chart_data"), Sense::click());
    a11y::button(&resp, tr("Edit data"));
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("Edit data"), semibold(11.0), t.text);
    if resp.clicked() {
        crate::chart_data::request(app, &json!({"id": id}));
    }
}
