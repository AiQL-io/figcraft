//! Boards in the UI, continued: the toolbar's theme gallery, a popover with a small picture of a
//! board in each theme. A click gives the whole board that theme (`board.theme`); the gallery stays
//! open, so themes can be tried one after another.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use figcraft_color::Color;
use figcraft_doc::{BOARD_COLORS, BOARD_PAGE};
use figcraft_engine::board_theme::{BoardTheme, THEMES, current};
use serde_json::json;

use crate::FigApp;
use crate::a11y;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::theme::{Tokens, c32, regular, semibold};
use crate::toolbar::tool_cell;

/// The gallery's key while it is open (`app.ui.tool_flyout`).
pub(crate) const KEY: &str = "board_themes";
const CARD: egui::Vec2 = vec2(124.0, 104.0);
const PICTURE_H: f32 = 76.0;
const COLUMNS: usize = 4;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const TITLE_H: f32 = 26.0;

/// The themes button at `at` (its left edge, the toolbar's middle) and, while open, its gallery
/// above the toolbar (whose top is `top`).
pub(crate) fn button(app: &mut FigApp, ui: &mut Ui, at: Pos2, top: f32, t: &Tokens) {
    let r = Rect::from_min_size(pos2(at.x, at.y - 16.0), vec2(32.0, 32.0));
    let open = app.ui.tool_flyout == Some(KEY);
    let resp = tool_cell(ui, t, r, KEY, Icon::Palette, open, tr("Themes"));
    if open {
        a11y::popup(&mut app.ui.nav, resp.id, area_id());
    }
    if resp.clicked() {
        app.ui.tool_flyout = if open { None } else { Some(KEY) };
    }
    if app.ui.tool_flyout == Some(KEY) {
        gallery(app, ui, r, top - 8.0, t);
    }
}

fn area_id() -> egui::Id {
    egui::Id::unique("board_themes_area")
}

/// A theme's picture in `r`: a line of heading and one of text on its page, three notes in its
/// colours and a row of the others.
fn picture(p: &egui::Painter, r: Rect, theme: Option<&BoardTheme>) {
    let page = theme.map_or(BOARD_PAGE, BoardTheme::page);
    let surface = theme.map_or(Color::WHITE, BoardTheme::surface);
    let text = theme.map_or(Color::from_rgb8_const(0x1E, 0x1E, 0x1E), BoardTheme::text);
    let color = |i: usize| theme.map_or(BOARD_COLORS.get(i).map_or(Color::WHITE, |c| c.1), |t| t.color(i));
    let ink = |i: usize| theme.map_or(text, |t| t.ink(i));
    p.rect_filled(r, CornerRadius::same(6), c32(page));
    let line = |at: Pos2, w: f32, h: f32, c: Color| {
        p.rect_filled(Rect::from_min_size(at, vec2(w, h)), CornerRadius::same(1), c32(c));
    };
    line(r.min + vec2(10.0, 9.0), 46.0, 5.0, text);
    line(r.min + vec2(10.0, 18.0), 70.0, 2.0, page.lerp(text, 0.55));
    let card = Rect::from_min_max(r.min + vec2(8.0, 25.0), r.max - vec2(8.0, 18.0));
    p.rect_filled(card, CornerRadius::same(3), c32(surface));
    let w = (card.width() - 16.0) / 3.0;
    for i in 0..3_usize {
        let at = card.min + vec2(4.0 + i as f32 * (w + 4.0), 4.0);
        p.rect_filled(Rect::from_min_size(at, vec2(w, card.height() - 8.0)), CornerRadius::same(2), c32(color(i)));
        line(at + vec2(4.0, 6.0), w - 12.0, 2.0, ink(i));
        line(at + vec2(4.0, 11.0), w - 16.0, 2.0, ink(i));
    }
    for i in 0..BOARD_COLORS.len() {
        p.circle_filled(pos2(r.min.x + 14.0 + i as f32 * 12.0, r.max.y - 9.0), 3.5, c32(color(i)));
    }
}

/// The gallery: no theme and each theme, its bottom at `bottom`, from the button `anchor`'s right
/// edge leftwards, or mirrored from its left edge rightwards (inside the canvas).
fn gallery(app: &mut FigApp, ui: &mut Ui, anchor: Rect, bottom: f32, t: &Tokens) {
    let ctx = ui.ctx().clone();
    let now = app.session.page().ok().and_then(|p| current(app.session.doc().ok()?, p)).map(|t| t.id);
    let count = THEMES.len() + 1;
    let rows = count.div_ceil(COLUMNS);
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
        p.text(pos2(rect.min.x + PAD + 2.0, rect.min.y + PAD + 8.0), Align2::LEFT_CENTER, tr("Themes"), semibold(12.0), t.menu_text);
        for i in 0..count {
            let (col, row) = (i % COLUMNS, i / COLUMNS);
            let at = pos2(rect.min.x + PAD + col as f32 * (CARD.x + GAP), rect.min.y + PAD + TITLE_H + row as f32 * (CARD.y + GAP));
            let r = Rect::from_min_size(at, CARD);
            let theme = i.checked_sub(1).and_then(|i| THEMES.get(i));
            // Themes go by their names in every language.
            let label = theme.map_or(tr("No theme"), |t| t.name);
            let on = theme.map(|t| t.id) == now;
            let resp = ui.interact(r, ui.scope_id().with(("board_theme", i)), Sense::click());
            a11y::menu_item(&resp, label, "", Some(on));
            a11y::own_focus(&resp);
            let p = ui.painter();
            if resp.hovered() || resp.has_focus() {
                p.rect_filled(r, CornerRadius::same(8), t.menu_hover);
            }
            let pic = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(CARD.x - 8.0, PICTURE_H));
            picture(p, pic, theme);
            let edge = if on { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
            p.rect_stroke(pic, CornerRadius::same(6), edge, StrokeKind::Inside);
            let font = if on { semibold(12.0) } else { regular(12.0) };
            p.text(pos2(r.min.x + 6.0, pic.max.y + 13.0), Align2::LEFT_CENTER, label, font, t.menu_text);
            if resp.clicked() {
                chosen = Some(theme.map_or("none", |t| t.id));
            }
        }
    });
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ui.tool_flyout = None;
    }
    if let Some(name) = chosen {
        app.run("board.theme", json!({"name": name}));
    }
}
