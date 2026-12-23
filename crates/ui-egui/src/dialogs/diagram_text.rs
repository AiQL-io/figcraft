//! A diagram's text or a map's places on a board (`board.diagramEditor`, `board.mapEditor`: a
//! double-click or Enter on it, or Edit text or Edit places in the bar over the selection). The board shows it a moment after the typing stops; while it
//! can't be drawn, the window says which line and why, and the board keeps the last that could.

use egui::{Context, FontId, Id, RichText, vec2};
use figcraft_doc::{BoardMap, NodeId};
use figcraft_engine::board_diagram::{self, diagram_of};
use figcraft_engine::board_map::{self, map_of};
use serde_json::{Value, json};

use super::floating;
use crate::i18n::tr;
use crate::theme::Tokens;
use crate::{FigApp, a11y, widgets};

pub(crate) mod colors;

/// The window's width when it opens, and the narrowest it gets.
const WIDTH: (f32, f32) = (440.0, 340.0);
const TEXT_H: f32 = 320.0;
/// How long after the last key the board shows the text, in seconds.
const PAUSE: f64 = 0.35;

/// The window's state: which diagram or map, and its text as it is being typed.
#[derive(Clone, Debug)]
pub struct DiagramText {
    /// The document it is in: the window goes when another is in front.
    pub uid: u64,
    pub id: NodeId,
    pub text: String,
    /// The text as the field was last filled from the board, or as it was put there.
    seen: String,
    /// What the board said then: a map writes a place its own way.
    board: String,
    /// Why the text can't be drawn.
    pub wrong: Option<String>,
    /// When the last key was typed, while the board doesn't show it yet.
    typed: Option<f64>,
    /// The field takes the keyboard in the next frame.
    grab: bool,
}

/// What a layer has to type in.
enum Of {
    Diagram(String),
    Map(BoardMap),
}

impl Of {
    fn text(&self) -> String {
        match self {
            Of::Diagram(source) => source.clone(),
            Of::Map(m) => board_map::text_of(m),
        }
    }

    /// Why `text` can't be drawn as this.
    fn wrong(&self, text: &str) -> Option<String> {
        match self {
            Of::Diagram(_) => board_diagram::check(text).err(),
            Of::Map(m) => board_map::check(text, m).err(),
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Of::Diagram(_) => tr("Diagram text"),
            Of::Map(_) => tr("Places on the map"),
        }
    }

    fn hint(&self) -> &'static str {
        match self {
            Of::Diagram(_) => tr("Written in Mermaid's syntax. The board follows as you type."),
            Of::Map(_) => tr("A place on each line, like Berlin: 120 or Office (52.52, 13.40)."),
        }
    }
}

fn of(doc: &figcraft_doc::Document, id: NodeId) -> Option<Of> {
    diagram_of(doc, id).map(|d| Of::Diagram(d.source.clone())).or_else(|| map_of(doc, id).map(|m| Of::Map(m.clone())))
}

/// `board.diagramEditor {id}`, `board.mapEditor {id}`: the window for a diagram or a map of the
/// document in front.
pub fn request(app: &mut FigApp, data: &Value) {
    let id = data.get("id").and_then(figcraft_engine::params::id_of);
    let Ok(ds) = app.session.ds() else { return };
    let Some((id, text)) = id.and_then(|id| Some((id, of(&ds.doc, id)?.text()))) else { return };
    app.ui.diagram_text = Some(DiagramText { uid: ds.uid, id, seen: text.clone(), board: text.clone(), text, wrong: None, typed: None, grab: true });
}

/// The id of the field the text is typed in.
pub(crate) fn field_id() -> Id {
    Id::unique("diagram_text")
}

fn now(app: &FigApp, d: &DiagramText) -> Option<Of> {
    let ds = app.session.ds().ok().filter(|ds| ds.uid == d.uid)?;
    of(&ds.doc, d.id)
}

/// The diagram or map becomes what was typed, when that can be drawn.
fn put(app: &mut FigApp, d: &mut DiagramText) {
    d.typed = None;
    if d.text.trim_end() == d.seen.trim_end() || d.wrong.is_some() {
        return;
    }
    let done = match now(app, d) {
        Some(Of::Diagram(_)) => app.run("board.diagramEdit", json!({"id": d.id, "source": d.text})),
        Some(Of::Map(_)) => app.run("board.mapEdit", json!({"id": d.id, "text": d.text})),
        None => None,
    };
    if done.is_some() {
        d.seen.clone_from(&d.text);
        d.board = now(app, d).map(|o| o.text()).unwrap_or_default();
    }
}

/// The window beside the diagram or map.
pub fn show(app: &mut FigApp, ctx: &Context) {
    let Some(mut d) = app.ui.diagram_text.take() else { return };
    // Gone with its diagram, or with the file.
    if app.session.active_read_only().is_some() {
        return;
    }
    let Some(shown) = now(app, &d) else { return };
    // Undone, or typed by someone else, while nothing is being typed here.
    let board = shown.text();
    if d.text == d.seen && board.trim_end() != d.board.trim_end() {
        (d.text, d.seen, d.board) = (board.clone(), board.clone(), board);
        d.wrong = None;
    }
    let t = Tokens::get(ctx);
    let (mut open, mut done) = (true, false);
    let at = super::chart_data::beside(app, d.id, vec2(WIDTH.0 + 40.0, TEXT_H + 160.0));
    let window = floating(shown.title(), ctx).id(Id::unique(("diagram_text", d.id))).open(&mut open).default_pos(at);
    window.resizable([true, false]).default_width(WIDTH.0).min_width(WIDTH.1).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(TEXT_H).min_scrolled_height(TEXT_H).show(ui, |ui| {
            // "line 3: …" says which line it is about.
            let wrong = d.wrong.as_deref().and_then(|w| w.strip_prefix("line ")?.split(':').next()?.parse().ok());
            let mut colored = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                let job = colors::job(text.as_str(), matches!(shown, Of::Map(_)), wrong, &t, wrap);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let field = egui::TextEdit::multiline(&mut d.text).layouter(&mut colored).id(field_id()).font(FontId::monospace(12.0)).lock_focus(false);
            let resp = ui.add(field.desired_rows(16).desired_width(f32::INFINITY).char_limit(figcraft_doc::DIAGRAM_MAX_SOURCE / 4));
            a11y::label(&resp, shown.title());
            if std::mem::take(&mut d.grab) {
                resp.request_focus();
            }
            if resp.changed() {
                d.wrong = shown.wrong(&d.text);
                d.typed = Some(ctx.input(|i| i.time));
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let (said, color) = match &d.wrong {
                Some(why) => (why.as_str(), t.warning),
                None => (shown.hint(), t.text_secondary),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                done = widgets::button(ui, tr("Done"), true, d.wrong.is_none()).clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let r = ui.add(egui::Label::new(RichText::new(said).color(color)).wrap());
                    a11y::announce(&r, said);
                });
            });
        });
    });
    if let Some(typed) = d.typed {
        let left = PAUSE - (ctx.input(|i| i.time) - typed);
        if left <= 0.0 {
            put(app, &mut d);
        } else {
            ctx.request_repaint_after_secs(left as f32);
        }
    }
    app.ui.diagram_text = Some(d);
    if !open || done {
        close(app, ctx);
    }
}

/// The window goes, and what was typed is drawn if it can be.
pub(crate) fn close(app: &mut FigApp, ctx: &Context) {
    let Some(mut d) = app.ui.diagram_text.take() else { return };
    if now(app, &d).is_some() {
        put(app, &mut d);
    }
    // The canvas gets the keyboard back.
    ctx.memory_mut(|m| m.surrender_focus(field_id()));
}
