//! A chart's data on a board (`board.chartEditor`: a double-click or Enter on it, or Edit data in
//! the bar over the selection): what it is drawn as, its title, what to show, and its table as a
//! small spreadsheet ([`grid`]). Leaving a cell changes the chart, so the board shows it at once,
//! and each change is a step to undo.

mod grid;
mod table;

use egui::{Color32, Context, Event, Id, RichText, Ui, vec2};
use figcraft_doc::{Chart, NodeId};
use figcraft_engine::board_chart::{chart_of, pasted_cells};
use serde_json::{Value, json};

use self::grid::Act;
use self::table::{Edit, Table};
use super::floating;
use crate::i18n::tr;
use crate::theme::Tokens;
use crate::{FigApp, a11y, widgets};

const SWITCH_H: f32 = 24.0;
/// The window's width when it opens, and the narrowest it gets.
const WIDTH: (f32, f32) = (460.0, 380.0);
/// How tall the table gets before it scrolls.
const GRID_H: f32 = 300.0;

/// The window's state: which chart, its table as it is being typed, and where the keyboard is.
#[derive(Clone, Debug)]
pub struct ChartData {
    /// The document it is in: the window goes when another is in front.
    pub uid: u64,
    pub id: NodeId,
    /// The chart as the fields were last filled from it.
    pub seen: Chart,
    pub title: String,
    table: Table,
    /// What the selected cell held before it was typed in; `None` while it is only selected.
    was: Option<String>,
    /// The caret is in the cell (a double-click, F2): the arrows move in its text.
    caret: bool,
    /// The selected cell takes the keyboard, and scrolls into view, in the next frame.
    grab: bool,
    reveal: bool,
    dragging: bool,
    /// Keys that came after one that left the cell, for the cell it went to.
    waiting: Vec<Event>,
    /// The table is still the example the chart was made with.
    example: bool,
    /// Some of what was pasted didn't fit.
    cut_short: bool,
}

/// `board.chartEditor {id}`: the window for a chart of the document in front.
pub fn request(app: &mut FigApp, data: &Value) {
    let id = data.get("id").and_then(figcraft_engine::params::id_of);
    let Ok(ds) = app.session.ds() else { return };
    let Some((id, chart)) = id.and_then(|id| Some((id, chart_of(&ds.doc, id)?.clone()))) else { return };
    app.ui.chart_data = Some(ChartData {
        uid: ds.uid,
        id,
        title: chart.title.clone(),
        table: Table::new(&chart.cells),
        was: None,
        caret: false,
        grab: true,
        reveal: false,
        dragging: false,
        waiting: Vec::new(),
        example: chart.cells == figcraft_engine::board_chart::example(chart.kind),
        cut_short: false,
        seen: chart,
    });
}

impl ChartData {
    /// Whether something typed isn't in the chart yet.
    fn changed(&self) -> bool {
        self.title != self.seen.title || self.table.cells != self.seen.cells
    }

    /// The chart `now` with what was typed here: over it cell by cell, so what someone else typed in
    /// other cells meanwhile stays, unless the table's shape changed here.
    pub fn merged(&self, now: &Chart) -> Chart {
        let mut out = now.clone();
        if self.title != self.seen.title {
            out.title.clone_from(&self.title);
        }
        let shape = |c: &[Vec<String>]| (c.len(), c.iter().map(Vec::len).max().unwrap_or(0));
        let size = shape(&self.table.cells);
        if self.table.cells != self.seen.cells {
            if size == shape(&self.seen.cells) && size == shape(&now.cells) {
                for (row, (mine, seen)) in self.table.cells.iter().zip(&self.seen.cells).enumerate() {
                    for (col, _) in mine.iter().zip(seen).enumerate().filter(|(_, (a, b))| a != b) {
                        if let Some(c) = out.cells.get_mut(row).and_then(|r| r.get_mut(col)) {
                            c.clone_from(&mine[col]);
                        }
                    }
                }
            } else {
                out.cells.clone_from(&self.table.cells);
            }
        }
        out.tidied()
    }

    fn fill(&mut self, now: &Chart) {
        self.title.clone_from(&now.title);
        self.table.cells.clone_from(&now.cells);
        self.example &= self.seen.cells == now.cells;
        self.seen = now.clone();
    }

    #[cfg(test)]
    pub(crate) fn cursor(&self) -> (usize, usize) {
        self.table.cursor
    }

    /// The cell is left with what was typed in it.
    fn settle(&mut self) {
        self.was = None;
        self.caret = false;
    }

    /// Escape: a cell being typed in gets back what it held. False when none is.
    fn give_up(&mut self) -> bool {
        let typing = self.was.is_some() || self.caret;
        if let Some(was) = self.was.take() {
            self.table.set(self.table.cursor, was);
        }
        self.settle();
        self.grab |= typing;
        typing
    }
}

/// For tests: where a cell is drawn.
#[cfg(test)]
pub(crate) fn cell_rect(ctx: &Context, d: &ChartData, at: (usize, usize)) -> Option<egui::Rect> {
    grid::cell_rect(ctx, d, at)
}

/// Does what the grid was asked for.
fn perform(app: &mut FigApp, ctx: &Context, d: &mut ChartData, act: Act) {
    if act != Act::Open {
        d.settle();
    }
    d.cut_short = false;
    let row_end = d.table.columns().saturating_sub(1);
    d.reveal = !matches!(act, Act::Copy | Act::Row(..) | Act::All);
    match act {
        Act::Go { by, far, extend } => d.table.step(by, far, extend),
        Act::Next(back) => d.table.next(back),
        Act::At(at, extend) => d.table.go(at, extend),
        Act::Row(row, extend) => {
            let from = if extend { d.table.anchor.0 } else { row };
            d.table.go((row, 0), true);
            d.table.anchor = (from, row_end);
        }
        Act::All => d.table.select_all(),
        Act::Open => {
            d.caret = true;
            let end = egui::text::CCursor::new(d.table.cell(d.table.cursor).chars().count());
            let id = grid::editor_id(d.table.cursor);
            let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ctx, id);
        }
        Act::Edit(e) => d.table.edit(e),
        Act::Copy => ctx.copy_text(d.table.copied()),
        Act::Cut => {
            ctx.copy_text(d.table.copied());
            d.table.clear();
        }
        Act::Paste(text) => {
            let cells = pasted_cells(&text).unwrap_or_else(|| vec![vec![text.trim().replace(['\n', '\r', '\t'], " ")]]);
            d.cut_short = !d.table.paste(cells, d.example);
        }
        // The window is filled again from the chart as it was.
        Act::Undo if !d.changed() => {
            app.run("edit.undo", json!({}));
        }
        Act::Redo if !d.changed() => {
            app.run("edit.redo", json!({}));
        }
        Act::Undo | Act::Redo => {}
    }
    d.grab = true;
    ctx.memory_mut(|m| m.request_focus(grid::editor_id(d.table.cursor)));
}

/// What was typed goes in the chart.
fn put(app: &mut FigApp, d: &mut ChartData, now: &Chart) {
    if !d.changed() {
        return;
    }
    let next = d.merged(now);
    if next != *now {
        app.run("board.chartEdit", json!({"id": d.id, "title": next.title, "cells": next.cells}));
    }
    if let Some(c) = app.session.doc().ok().and_then(|doc| chart_of(doc, d.id)).cloned() {
        d.fill(&c);
    }
}

/// The buttons under the table, and what to know about it.
fn foot(ui: &mut Ui, d: &ChartData, now: &Chart, act: &mut Option<Act>) -> bool {
    let t = Tokens::get(ui.ctx());
    let mut done = false;
    ui.horizontal_wrapped(|ui| {
        for (label, edit) in [(tr("Add row"), Edit::RowBelow), (tr("Add column"), Edit::ColumnAfter), (tr("Swap rows and columns"), Edit::Swap)] {
            if widgets::button(ui, label, false, d.table.can(edit)).clicked() {
                *act = Some(Act::Edit(edit));
            }
        }
        let more = widgets::button(ui, tr("More"), false, true);
        crate::right::menu_popup(&more).show(|ui| {
            if let Some(e) = grid::menu(ui, d) {
                *act = Some(Act::Edit(e));
            }
        });
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let words = d.table.cells.iter().enumerate().any(|(r, line)| line.iter().enumerate().any(|(c, text)| grid::misread(now.kind, (r, c), text)));
        let (said, color) = if d.cut_short {
            (tr("Some cells didn't fit: a chart holds 200 rows and 9 columns."), t.warning)
        } else if words {
            (tr("Coloured cells aren't numbers, so they aren't drawn."), t.warning)
        } else {
            (tr("Paste cells from a spreadsheet to fill the table."), t.text_secondary)
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            done = widgets::button(ui, tr("Done"), true, true).clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(said).color(color)).wrap());
            });
        });
    });
    done
}

/// The switches under the title: what they change of the chart.
fn switches(ui: &mut Ui, now: &Chart) -> Option<Value> {
    let mut change = None;
    ui.horizontal(|ui| {
        let mut toggle = |ui: &mut Ui, on: bool, key: &str, label: &str| {
            ui.allocate_ui(vec2(120.0, SWITCH_H), |ui| {
                if widgets::checkbox(ui, on, label) {
                    change = Some(json!({key: !on}));
                }
            });
        };
        if now.kind.stacks() {
            toggle(ui, now.stacked, "stacked", tr("Stacked"));
        }
        if now.kind.plots() && now.kind != figcraft_doc::ChartKind::Scatter {
            toggle(ui, now.labels.unwrap_or(now.kind.is_round() || (!now.stacked && now.rows() * now.series() <= 12)), "labels", tr("Values"));
        }
        if now.kind.plots() {
            toggle(ui, now.legend.unwrap_or(now.kind.is_round() || now.series() > 1), "legend", tr("Legend"));
        }
    });
    change
}

/// What the chart is drawn as.
fn kind_menu(ui: &mut Ui, now: &Chart, change: &mut Option<Value>) {
    let name = tr(now.kind.label());
    let resp = widgets::dropdown(ui, name, 180.0, None);
    a11y::combo(&resp, tr("Chart type"), name, a11y::menu_open(&resp));
    crate::right::menu_popup(&resp).show(|ui| {
        for k in figcraft_doc::ChartKind::ALL {
            if crate::right::menu_check(ui, k == now.kind, tr(k.label()), "") {
                *change = Some(json!({"kind": k.id()}));
                ui.close();
            }
        }
    });
}

/// Where a window `size` big opens for layer `id`: right of it, or left of it, wherever there is room; else in the
/// canvas's top right corner.
pub(crate) fn beside(app: &FigApp, id: NodeId, size: egui::Vec2) -> egui::Pos2 {
    let canvas = app.canvas.rect;
    let corner = egui::pos2(canvas.max.x - size.x - 16.0, canvas.min.y + 56.0);
    let Some(b) = app.session.doc().ok().and_then(|doc| doc.world_bounds(id)) else { return corner };
    let (min, max) = (app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1));
    let y = min.y.min(canvas.max.y - size.y - 90.0).max(canvas.min.y + 56.0);
    if max.x + 16.0 + size.x < canvas.max.x {
        egui::pos2(max.x + 16.0, y)
    } else if min.x - 16.0 - size.x > canvas.min.x {
        egui::pos2(min.x - 16.0 - size.x, y)
    } else {
        corner
    }
}

/// The window beside the chart.
pub fn show(app: &mut FigApp, ctx: &Context) {
    let Some(mut d) = app.ui.chart_data.take() else { return };
    let editable = app.session.active_read_only().is_none();
    let now = app.session.ds().ok().filter(|ds| ds.uid == d.uid && editable).and_then(|ds| chart_of(&ds.doc, d.id).cloned());
    // Gone with its chart, or with the file.
    let Some(now) = now else { return };
    if now != d.seen && !d.changed() {
        d.fill(&now);
    }
    let colors: [Color32; 8] = figcraft_engine::board_chart::colors(&app.session).map(crate::theme::c32);
    let (mut open, mut done, mut change, mut act, mut left) = (true, false, None, None, false);
    // Each chart's window opens beside it; moved, it stays where it was put.
    let window = floating(tr("Chart data"), ctx).id(Id::unique(("chart_data", d.id))).open(&mut open).default_pos(beside(
        app,
        d.id,
        vec2(WIDTH.0 + 40.0, 520.0),
    ));
    window.resizable([true, false]).default_width(WIDTH.0).min_width(WIDTH.1).show(ctx, |ui| {
        ui.horizontal(|ui| {
            kind_menu(ui, &now, &mut change);
            let title = egui::TextEdit::singleline(&mut d.title).hint_text(tr("Title")).desired_width(f32::INFINITY);
            let title = ui.add(title.id(Id::unique("chart_title")));
            a11y::text(&title, tr("Title"), &d.title);
            left = title.lost_focus();
        });
        ui.add_space(4.0);
        change = switches(ui, &now).or(change.take());
        ui.add_space(4.0);
        act = grid::grid(ui, &mut d, &now, &colors, GRID_H);
        ui.add_space(8.0);
        done = foot(ui, &d, &now, &mut act);
    });
    let close = !open || done;
    let leaves = act.as_ref().is_some_and(|a| *a != Act::Open);
    if let Some(act) = act {
        perform(app, ctx, &mut d, act);
    }
    // The keyboard went elsewhere, such as to the title.
    if d.was.is_some() && !d.grab && !ctx.memory(|m| m.has_focus(grid::editor_id(d.table.cursor))) {
        d.settle();
        left = true;
    }
    if close {
        // The canvas gets the keyboard back.
        ctx.memory_mut(|m| m.surrender_focus(grid::editor_id(d.table.cursor)));
    }
    if leaves || left || close {
        put(app, &mut d, &now);
    }
    if let Some(mut p) = change {
        p["id"] = json!(d.id);
        app.run("board.chartEdit", p);
    }
    app.ui.chart_data = (!close).then_some(d);
}

/// Escape: a cell being typed in gets back what it held; else the window goes.
pub(crate) fn close(app: &mut FigApp) {
    let Some(mut d) = app.ui.chart_data.take() else { return };
    if d.give_up() {
        app.ui.chart_data = Some(d);
        return;
    }
    let now = app.session.ds().ok().filter(|ds| ds.uid == d.uid).and_then(|ds| chart_of(&ds.doc, d.id).cloned());
    if let Some(now) = now {
        put(app, &mut d, &now);
    }
}
