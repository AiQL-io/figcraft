//! A chart's table as a small spreadsheet: a cell is selected with a click, the arrows, Tab or Enter;
//! typing replaces what it holds, a double-click or F2 edits it, and a drag or Shift selects several
//! to copy, paste over, clear or take out. The names stay in view while the rest scrolls.
//!
//! The selected cell always holds one real text field (so input methods, dictation and screen readers
//! work); every other cell is painted. Keys are taken from the frame's events in the order they came:
//! what follows a key that leaves the cell waits for the cell it went to.

use egui::{Align2, Color32, CornerRadius, Event, EventFilter, Id, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use figcraft_doc::{Chart, ChartKind, figure};

use super::ChartData;
use super::table::{At, Edit};
use crate::i18n::{tr, tr_noop, trf};
use crate::theme::{Tokens, regular, semibold};
use crate::{a11y, widgets};

const GUTTER: f32 = 30.0;
const NAME_W: f32 = 132.0;
const MIN_W: f32 = 84.0;
const HEAD_H: f32 = 30.0;
const ROW_H: f32 = 27.0;
const PAD: f32 = 8.0;

/// What a key or the pointer asked for; done once the cell's field has read what came before it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Go {
        by: (isize, isize),
        far: bool,
        extend: bool,
    },
    /// Tab (`true`: back).
    Next(bool),
    At(At, bool),
    /// The rows from the anchor to this one, whole.
    Row(usize, bool),
    All,
    /// F2: the caret goes in the cell.
    Open,
    Edit(Edit),
    Copy,
    Cut,
    Paste(String),
    Undo,
    Redo,
}

/// The field of the selected cell.
pub(super) fn editor_id(at: At) -> Id {
    Id::unique(("chart_cell", at.0, at.1))
}

/// What key `key` does in the grid; `caret`: the cell is being edited, so the keys that move within a
/// text are its own; `typing`: something was typed in it.
fn key_act(key: Key, m: Modifiers, caret: bool, typing: bool) -> Option<Act> {
    let go = |by| Some(Act::Go { by, far: m.command, extend: m.shift });
    match key {
        Key::Enter if !m.command => Some(Act::Go { by: (if m.shift { -1 } else { 1 }, 0), far: false, extend: false }),
        Key::Tab => Some(Act::Next(m.shift)),
        _ if caret => None,
        Key::ArrowUp if m.alt => Some(Act::Edit(Edit::MoveUp)),
        Key::ArrowDown if m.alt => Some(Act::Edit(Edit::MoveDown)),
        Key::ArrowUp => go((-1, 0)),
        Key::ArrowDown => go((1, 0)),
        Key::ArrowLeft => go((0, -1)),
        Key::ArrowRight => go((0, 1)),
        Key::F2 => Some(Act::Open),
        _ if typing => None,
        Key::Delete | Key::Backspace => Some(Act::Edit(Edit::Clear)),
        Key::A if m.command => Some(Act::All),
        Key::Z if m.command => Some(if m.shift { Act::Redo } else { Act::Undo }),
        Key::Y if m.command => Some(Act::Redo),
        _ => None,
    }
}

fn is_keyboard(e: &Event) -> bool {
    matches!(e, Event::Text(_) | Event::Key { .. } | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

/// The first thing this frame's keys ask of the grid. What was typed before it stays for the cell's
/// field; what comes after it waits in `d.waiting` for the next frame, when its cell has the keyboard.
fn take_keys(ui: &Ui, d: &mut ChartData) -> Option<Act> {
    let ctx = ui.ctx();
    if ctx.current_pass_index() > 0 {
        // The frame drawn again: its keys were read.
        ctx.input_mut(|i| i.events.retain(|e| !is_keyboard(e)));
        return None;
    }
    if !ctx.memory(|m| m.has_focus(editor_id(d.table.cursor))) {
        d.waiting.clear();
        return None;
    }
    let mut waiting = std::mem::take(&mut d.waiting);
    let (mut typing, caret) = (d.was.is_some(), d.caret);
    let act = ctx.input_mut(|i| {
        waiting.append(&mut i.events);
        let (mut act, mut later) = (None, Vec::new());
        for e in waiting {
            if act.is_some() && is_keyboard(&e) {
                later.push(e);
                continue;
            }
            let found = match &e {
                Event::Key { key, pressed: true, modifiers, .. } => key_act(*key, *modifiers, caret, typing),
                Event::Copy if !typing => Some(Act::Copy),
                Event::Cut if !typing => Some(Act::Cut),
                Event::Paste(t) if !typing || figcraft_engine::board_chart::pasted_cells(t).is_some() => Some(Act::Paste(t.clone())),
                Event::Text(_) | Event::Ime(_) => {
                    typing = true;
                    None
                }
                _ => None,
            };
            if found.is_some() {
                act = found;
            } else {
                i.events.push(e);
            }
        }
        d.waiting = later;
        act
    });
    if !d.waiting.is_empty() {
        ctx.request_repaint();
    }
    act
}

/// Where everything is this frame.
#[derive(Clone, Copy)]
struct Place {
    /// The part of the table in view, and where its first cell would be.
    clip: Rect,
    origin: Pos2,
    col_w: f32,
    shown: (usize, usize),
}

impl Place {
    fn cell(&self, (row, col): At) -> Rect {
        // The names of the rows and columns stay at the edges.
        let (x, w) = match col {
            0 => (self.clip.min.x + GUTTER, NAME_W),
            c => (self.origin.x + GUTTER + NAME_W + (c - 1) as f32 * self.col_w, self.col_w),
        };
        let (y, h) = match row {
            0 => (self.clip.min.y, HEAD_H),
            r => (self.origin.y + HEAD_H + (r - 1) as f32 * ROW_H, ROW_H),
        };
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    /// The part of the view cells of this kind are drawn in: under the names, not over them.
    fn window(&self, (row, col): At) -> Rect {
        let min = pos2(self.clip.min.x + if col == 0 { GUTTER } else { GUTTER + NAME_W }, self.clip.min.y + if row == 0 { 0.0 } else { HEAD_H });
        Rect::from_min_max(min, self.clip.max)
    }

    /// The row and column at `p`; `None` for the column: on the row's number.
    fn at(&self, p: Pos2) -> (usize, Option<usize>) {
        let row = if p.y < self.clip.min.y + HEAD_H { 0 } else { 1 + ((p.y - self.origin.y - HEAD_H) / ROW_H).max(0.0) as usize };
        let x = p.x - self.clip.min.x;
        let col = if x < GUTTER {
            None
        } else if x < GUTTER + NAME_W {
            Some(0)
        } else {
            Some(1 + ((p.x - self.origin.x - GUTTER - NAME_W) / self.col_w).max(0.0) as usize)
        };
        (row.min(self.shown.0 - 1), col.map(|c| c.min(self.shown.1 - 1)))
    }
}

/// What an empty name says goes there.
fn hint(kind: ChartKind, (row, col): At) -> &'static str {
    let columns: &[&'static str] = match kind {
        ChartKind::Pie | ChartKind::Donut => &[tr_noop("Slice"), tr_noop("Value")],
        ChartKind::Scatter => &["X", "Y"],
        ChartKind::Number => &[tr_noop("Name"), tr_noop("Value"), tr_noop("Note")],
        ChartKind::Progress | ChartKind::Ring => &[tr_noop("Name"), tr_noop("Done"), tr_noop("Out of")],
        ChartKind::Timeline => &[tr_noop("When"), tr_noop("What"), tr_noop("Note")],
        ChartKind::Steps => &[tr_noop("Step"), tr_noop("What happens")],
        ChartKind::Compare => &[tr_noop("Point"), tr_noop("Option")],
        _ => &[tr_noop("Label"), tr_noop("Values")],
    };
    match (row, col) {
        (0, c) => columns
            .get(c)
            .or(columns.last().filter(|_| !matches!(kind, ChartKind::Pie | ChartKind::Donut | ChartKind::Steps)))
            .copied()
            .map_or("", tr),
        _ => "",
    }
}

/// Whether cell `at` should say a number, as `kind` is drawn, and doesn't.
pub(super) fn misread(kind: ChartKind, at: At, text: &str) -> bool {
    let number = match (kind, at) {
        (_, (0, _)) => false,
        (ChartKind::Scatter, _) => true,
        (_, (_, 0)) => false,
        (ChartKind::Pie | ChartKind::Donut, (_, c)) => c == 1,
        (ChartKind::Progress | ChartKind::Ring, (_, c)) => c <= 2,
        (k, _) => k.plots(),
    };
    number && !text.trim().is_empty() && figure(text).is_none()
}

/// The chart colour cell `at` names: a series' by its column, a slice's or a step's by its row.
fn color_of(now: &Chart, (row, col): At) -> Option<usize> {
    let by_row = matches!(now.kind, ChartKind::Pie | ChartKind::Donut | ChartKind::Number | ChartKind::Ring | ChartKind::Timeline | ChartKind::Steps);
    let i = match (by_row, row, col) {
        (true, 1.., 0) => row - 1,
        (false, 0, 1..) if now.kind != ChartKind::Progress => col - 1,
        _ => return None,
    };
    Some((usize::from(now.color) + i) % 8)
}

/// The table `height` tall in `ui`, its colours `colors` those the chart is drawn in; what was asked
/// for this frame.
pub(super) fn grid(ui: &mut Ui, d: &mut ChartData, now: &Chart, colors: &[Color32; 8], height: f32) -> Option<Act> {
    let mut act = take_keys(ui, d);
    let shown = d.table.shown();
    let across = (shown.1 - 1) as f32;
    let col_w = ((ui.available_width() - GUTTER - NAME_W) / across).max(MIN_W);
    let total = vec2(GUTTER + NAME_W + across * col_w, HEAD_H + (shown.0 - 1) as f32 * ROW_H);
    let t = Tokens::get(ui.ctx());
    let frame = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height.min(total.y)));
    ui.painter().rect_filled(frame, CornerRadius::same(6), t.field);
    egui::ScrollArea::both().id_salt(("chart_grid", d.id)).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
        let place = Place { clip: ui.clip_rect().intersect(frame), origin: rect.min, col_w, shown };
        #[cfg(test)]
        ui.data_mut(|data| data.insert_temp(Id::unique("chart_grid_place"), place));
        if std::mem::take(&mut d.reveal) {
            reveal(ui, d.table.cursor, rect, &place);
        }
        paint(ui, d, now, colors, &place, &t);
        // While a cell is only selected the grid takes the pointer over it too.
        let (caret, id) = (d.caret, Id::unique(("chart_grid_pointer", d.id)));
        let pointer = |ui: &Ui| ui.interact(place.clip, id, Sense::click_and_drag());
        let under = caret.then(|| pointer(ui));
        editor(ui, d, now, &place, &t);
        let resp = under.unwrap_or_else(|| pointer(ui));
        act = act.take().or_else(|| pointed(ui, d, &place, &resp));
        crate::right::context_popup(&resp).show(|ui| {
            if let Some(e) = menu(ui, d) {
                act = Some(Act::Edit(e));
            }
        });
    });
    ui.painter().rect_stroke(frame, CornerRadius::same(6), Stroke::new(1.0, t.border), StrokeKind::Inside);
    act
}

/// Scroll so cell `at` is in view, clear of the names at the edges.
fn reveal(ui: &Ui, at: At, table: Rect, place: &Place) {
    let natural = Rect::from_min_size(
        table.min + vec2(if at.1 == 0 { 0.0 } else { (at.1 - 1) as f32 * place.col_w }, if at.0 == 0 { 0.0 } else { (at.0 - 1) as f32 * ROW_H }),
        vec2(GUTTER + NAME_W + if at.1 == 0 { 0.0 } else { place.col_w }, HEAD_H + if at.0 == 0 { 0.0 } else { ROW_H }),
    );
    ui.scroll_to_rect(natural, None);
}

/// Every cell in view but the one with the field, the names last, over what scrolls under them.
fn paint(ui: &Ui, d: &ChartData, now: &Chart, colors: &[Color32; 8], place: &Place, t: &Tokens) {
    let first = ((place.clip.min.y - place.origin.y) / ROW_H).max(0.0) as usize + 1;
    let last = (first + (place.clip.height() / ROW_H) as usize + 1).min(place.shown.0 - 1);
    let several = d.table.cursor != d.table.anchor;
    for (rows, names) in [(first..=last, false), (first..=last, true), (0..=0, false), (0..=0, true)] {
        for row in rows {
            let columns = if names { 0..1 } else { 1..place.shown.1 };
            for col in columns {
                let at = (row, col);
                let p = ui.painter().with_clip_rect(place.window(at).expand(0.5));
                let r = place.cell(at);
                let named = row == 0 || col == 0;
                p.rect_filled(r, CornerRadius::ZERO, if named { t.panel } else { t.field });
                if several && d.table.is_selected(at) {
                    p.rect_filled(r, CornerRadius::ZERO, t.accent.gamma_multiply(0.18));
                }
                let line = Stroke::new(1.0, t.border);
                p.hline(r.x_range(), r.max.y - 0.5, line);
                p.vline(r.max.x - 0.5, r.y_range(), line);
                if at != d.table.cursor {
                    text(&p, d, now, at, r, colors, t);
                } else if let Some(c) = color_of(now, at).filter(|_| !d.table.cell(at).is_empty()) {
                    dot(&p, r, colors, c);
                }
            }
            if names {
                number(ui, d, row, place, t);
            }
        }
    }
}

/// A row's number at the left edge; the names' row has none.
fn number(ui: &Ui, d: &ChartData, row: usize, place: &Place, t: &Tokens) {
    let mut window = place.window((row, 0));
    window.min.x = place.clip.min.x;
    let cell = place.cell((row, 0));
    let r = Rect::from_min_size(pos2(place.clip.min.x, cell.min.y), vec2(GUTTER, cell.height()));
    let p = ui.painter().with_clip_rect(window);
    let (from, to) = d.table.range();
    let on = (from.0..=to.0).contains(&row);
    p.rect_filled(r, CornerRadius::ZERO, t.panel);
    p.vline(r.max.x - 0.5, r.y_range(), Stroke::new(1.0, t.border));
    p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, t.border));
    if row > 0 && row < d.table.rows() {
        p.text(r.center(), Align2::CENTER_CENTER, row.to_string(), regular(10.0), if on { t.text } else { t.text_tertiary });
    } else if row > 0 {
        p.text(r.center(), Align2::CENTER_CENTER, "+", regular(12.0), t.text_tertiary);
    }
}

const DOT: f32 = 14.0;

fn dot(p: &egui::Painter, r: Rect, colors: &[Color32; 8], i: usize) {
    if let Some(c) = colors.get(i) {
        p.circle_filled(pos2(r.min.x + PAD + 4.0, r.center().y), 4.0, *c);
    }
}

/// Whether cell `at` is written at its right edge, as numbers are.
fn to_the_right(d: &ChartData, now: &Chart, at: At) -> bool {
    at.0 > 0 && at.1 > 0 && !matches!(now.kind, ChartKind::Timeline | ChartKind::Steps | ChartKind::Compare) && figure(d.table.cell(at)).is_some()
}

/// The text of cell `at`, or what goes in it.
fn text(p: &egui::Painter, d: &ChartData, now: &Chart, at: At, r: Rect, colors: &[Color32; 8], t: &Tokens) {
    let said = d.table.cell(at);
    let inside = at.0 < d.table.rows() && at.1 < d.table.columns();
    let (shown, color) = if !said.is_empty() {
        (said, if misread(now.kind, at, said) { t.warning } else { t.text })
    } else if inside || at == (0, d.table.columns()) {
        (hint(now.kind, at), t.text_tertiary)
    } else {
        return;
    };
    let mut x = r.min.x + PAD;
    if let Some(c) = color_of(now, at).filter(|_| !said.is_empty()) {
        dot(p, r, colors, c);
        x += DOT;
    }
    let font = if at.0 == 0 && !said.is_empty() { semibold(11.0) } else { regular(11.0) };
    let mut job = egui::text::LayoutJob::simple_singleline(shown.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((r.max.x - PAD - x).max(0.0));
    let g = p.layout_job(job);
    let x = if to_the_right(d, now, at) { r.max.x - PAD - g.size().x } else { x };
    p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, color);
}

/// The selected cell's field over the cell, and the frame around the cell.
fn editor(ui: &mut Ui, d: &mut ChartData, now: &Chart, place: &Place, t: &Tokens) {
    let at = d.table.cursor;
    let (id, r, window) = (editor_id(at), place.cell(at), place.window(at));
    // A selected cell keeps the arrows and Tab from moving the keyboard to other controls.
    let keeps = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
    let had = ui.memory(|m| m.has_focus(id));
    if d.grab || had {
        ui.memory_mut(|m| m.request_focus_with_filter(id, keeps));
    }
    // The window's first frame only measures it and drops the keyboard: ask until the cell has it.
    d.grab &= !had;
    let has = had || d.grab;
    let mut said = d.table.cell(at).to_string();
    let open = d.was.is_some() || d.caret;
    if !open {
        // All of it is selected, so what is typed takes its place.
        widgets::select_all(ui, id, &said);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
    child.set_clip_rect(window);
    if !open {
        let v = child.visuals_mut();
        v.selection.bg_fill = Color32::TRANSPARENT;
        v.selection.stroke.color = t.text;
        v.text_cursor.stroke = Stroke::NONE;
        v.text_cursor.preview = false;
    } else {
        child.painter().rect_filled(r, CornerRadius::ZERO, t.bg);
    }
    let mut inner = r.shrink2(vec2(PAD - 1.0, 2.0));
    if !said.is_empty() && color_of(now, at).is_some() {
        inner.min.x += DOT;
    }
    let align = if !open && to_the_right(d, now, at) { egui::Align::RIGHT } else { egui::Align::LEFT };
    let edit = egui::TextEdit::singleline(&mut said)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(if at.0 == 0 { semibold(11.0) } else { regular(11.0) })
        .text_color(if misread(now.kind, at, d.table.cell(at)) { t.warning } else { t.text })
        .hint_text(hint(now.kind, at))
        .vertical_align(egui::Align::Center)
        .horizontal_align(align)
        .desired_width(inner.width());
    let resp = child.put(inner, edit);
    // The field set its own filter, which lets Tab go.
    ui.memory_mut(|m| {
        if m.has_focus(id) {
            m.request_focus_with_filter(id, keeps);
        }
    });
    let place_name = trf("Row {row}, column {column}", &[("row", &at.0.to_string()), ("column", &at.1.to_string())]);
    a11y::text(&resp, &place_name, &said);
    if resp.changed() {
        if d.was.is_none() {
            d.was = Some(d.table.cell(at).to_string());
        }
        d.table.set(at, said);
    }
    let edge = Stroke::new(if has { 2.0 } else { 1.0 }, if has { t.accent } else { t.border_strong });
    child.painter().rect_stroke(r, CornerRadius::ZERO, edge, StrokeKind::Inside);
}

/// What the pointer asks for: a click selects, a drag or Shift selects several, a double-click edits.
fn pointed(ui: &Ui, d: &mut ChartData, place: &Place, resp: &Response) -> Option<Act> {
    let p = resp.interact_pointer_pos()?;
    let (row, col) = place.at(p);
    let shift = ui.input(|i| i.modifiers.shift);
    let act = match col {
        None => Act::Row(row.max(1), shift),
        Some(col) => Act::At((row, col), shift),
    };
    if resp.secondary_clicked() {
        // The menu is for the cell under it, or for the range it is in.
        let inside = col.is_some_and(|c| d.table.is_selected((row, c)));
        return (!inside).then_some(act);
    }
    if resp.double_clicked() {
        return Some(Act::Open);
    }
    let tapped = resp.clicked() && !d.dragging;
    // The cell keeps the keyboard: a click on a row's number is outside of it.
    d.grab |= resp.clicked();
    if tapped || (resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed())) {
        d.dragging = !tapped;
        return Some(act);
    }
    if d.dragging && resp.dragged_by(egui::PointerButton::Primary) {
        return match act {
            Act::Row(row, _) => Some(Act::Row(row, true)),
            Act::At(at, _) if at != d.table.cursor => Some(Act::At(at, true)),
            _ => None,
        };
    }
    d.dragging = false;
    None
}

/// The menu on the grid: everything for the selected rows and columns.
pub(super) fn menu(ui: &mut Ui, d: &ChartData) -> Option<Edit> {
    let mut picked = None;
    let groups: [&[(&'static str, Edit)]; 4] = [
        &[(tr_noop("Insert row above"), Edit::RowAbove), (tr_noop("Insert row below"), Edit::RowBelow), (tr_noop("Remove row"), Edit::RemoveRows)],
        &[
            (tr_noop("Insert column before"), Edit::ColumnBefore),
            (tr_noop("Insert column after"), Edit::ColumnAfter),
            (tr_noop("Remove column"), Edit::RemoveColumns),
        ],
        &[(tr_noop("Move row up"), Edit::MoveUp), (tr_noop("Move row down"), Edit::MoveDown)],
        &[(tr_noop("Sort ascending"), Edit::Ascending), (tr_noop("Sort descending"), Edit::Descending), (tr_noop("Clear cells"), Edit::Clear)],
    ];
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        for (label, edit) in group.iter().filter(|(_, e)| d.table.can(*e)) {
            if crate::right::menu_item(ui, tr(label), "") {
                picked = Some(*edit);
                ui.close();
            }
        }
    }
    picked
}

#[cfg(test)]
pub(super) fn cell_rect(ctx: &egui::Context, d: &ChartData, at: At) -> Option<Rect> {
    let place = ctx.data(|data| data.get_temp::<Place>(Id::unique("chart_grid_place")))?;
    let (rows, columns) = d.table.shown();
    (at.0 < rows && at.1 < columns).then(|| place.cell(at))
}
