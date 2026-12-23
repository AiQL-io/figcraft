//! A diagram's text on a board (`board.diagramEditor`: a double-click or Enter on it, or Edit text
//! in the bar over the selection). The board shows it a moment after the typing stops; while it
//! can't be drawn, the window says which line and why, and the board keeps the last that could.

use egui::{Context, FontId, Id, RichText, vec2};
use figcraft_doc::{Diagram, NodeId};
use figcraft_engine::board_diagram::{check, diagram_of};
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

/// The window's state: which diagram, and its text as it is being typed.
#[derive(Clone, Debug)]
pub struct DiagramText {
    /// The document it is in: the window goes when another is in front.
    pub uid: u64,
    pub id: NodeId,
    pub text: String,
    /// The diagram's text as the field was last filled from it, or as it was put there.
    seen: String,
    /// Why the text can't be drawn.
    pub wrong: Option<String>,
    /// When the last key was typed, while the board doesn't show it yet.
    typed: Option<f64>,
    /// The field takes the keyboard in the next frame.
    grab: bool,
}

/// `board.diagramEditor {id}`: the window for a diagram of the document in front.
pub fn request(app: &mut FigApp, data: &Value) {
    let id = data.get("id").and_then(figcraft_engine::params::id_of);
    let Ok(ds) = app.session.ds() else { return };
    let Some((id, d)) = id.and_then(|id| Some((id, diagram_of(&ds.doc, id)?))) else { return };
    let text = d.source.clone();
    app.ui.diagram_text = Some(DiagramText { uid: ds.uid, id, seen: text.clone(), text, wrong: None, typed: None, grab: true });
}

/// The id of the field the text is typed in.
pub(crate) fn field_id() -> Id {
    Id::unique("diagram_text")
}

fn now(app: &FigApp, d: &DiagramText) -> Option<Diagram> {
    let ds = app.session.ds().ok().filter(|ds| ds.uid == d.uid)?;
    diagram_of(&ds.doc, d.id).cloned()
}

/// The diagram becomes what was typed, when that can be drawn.
fn put(app: &mut FigApp, d: &mut DiagramText) {
    d.typed = None;
    if d.text.trim_end() == d.seen.trim_end() || d.wrong.is_some() {
        return;
    }
    if app.run("board.diagramEdit", json!({"id": d.id, "source": d.text})).is_some() {
        d.seen.clone_from(&d.text);
    }
}

/// The window beside the diagram.
pub fn show(app: &mut FigApp, ctx: &Context) {
    let Some(mut d) = app.ui.diagram_text.take() else { return };
    // Gone with its diagram, or with the file.
    if app.session.active_read_only().is_some() {
        return;
    }
    let Some(shown) = now(app, &d) else { return };
    // Undone, or typed by someone else, while nothing is being typed here.
    if d.text == d.seen && shown.source.trim_end() != d.seen.trim_end() {
        d.text.clone_from(&shown.source);
        d.seen.clone_from(&shown.source);
        d.wrong = None;
    }
    let t = Tokens::get(ctx);
    let (mut open, mut done) = (true, false);
    let at = super::chart_data::beside(app, d.id, vec2(WIDTH.0 + 40.0, TEXT_H + 160.0));
    let window = floating(tr("Diagram text"), ctx).id(Id::unique(("diagram_text", d.id))).open(&mut open).default_pos(at);
    window.resizable([true, false]).default_width(WIDTH.0).min_width(WIDTH.1).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(TEXT_H).min_scrolled_height(TEXT_H).show(ui, |ui| {
            // "line 3: …" says which line it is about.
            let wrong = d.wrong.as_deref().and_then(|w| w.strip_prefix("line ")?.split(':').next()?.parse().ok());
            let mut colored = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                let job = colors::job(text.as_str(), wrong, &t, wrap);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let field = egui::TextEdit::multiline(&mut d.text).layouter(&mut colored).id(field_id()).font(FontId::monospace(12.0)).lock_focus(false);
            let resp = ui.add(field.desired_rows(16).desired_width(f32::INFINITY).char_limit(figcraft_doc::DIAGRAM_MAX_SOURCE / 4));
            a11y::label(&resp, tr("Diagram text"));
            if std::mem::take(&mut d.grab) {
                resp.request_focus();
            }
            if resp.changed() {
                d.wrong = check(&d.text).err();
                d.typed = Some(ctx.input(|i| i.time));
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let (said, color) = match &d.wrong {
                Some(why) => (why.as_str(), t.warning),
                None => (tr("Written in Mermaid's syntax. The board follows as you type."), t.text_secondary),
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
