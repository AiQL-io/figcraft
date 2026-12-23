//! A page that keeps the files (`?files=host`): nothing the user does here opens, closes, copies or
//! shares a file, or offers to; the page still opens files and runs commands of its own.

use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use egui::{Event, Pos2, RawInput};
use figcraft_engine::Session;
use serde_json::{Value, json};

use crate::devmode_tail_tests::DroppedBytes;
use crate::layers_drag_tests::Ui;
use crate::pending_open::PendingOpen;
use crate::{FigApp, Services};

type Got = Arc<Mutex<Vec<String>>>;

#[derive(Default)]
struct Page(Got);

impl Services for Page {
    fn downloads(&self) -> bool {
        true
    }
    fn download(&mut self, name: &str, _bytes: &[u8]) -> bool {
        self.0.lock().unwrap().push(name.to_string());
        true
    }
    fn host_files(&self) -> bool {
        true
    }
}

fn one_file(board: bool) -> Session {
    let mut s = Session::empty();
    s.execute(if board { "file.newBoard" } else { "file.new" }, &json!({"name": "Plan"})).unwrap();
    s
}

fn uids(app: &FigApp) -> Vec<u64> {
    app.session.docs.iter().map(|d| d.uid).collect()
}

fn toast(app: &FigApp) -> String {
    app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
}

/// Every id a menu, a key or the Actions palette can run.
fn ids() -> std::collections::BTreeSet<&'static str> {
    let menu = figcraft_engine::catalog::MENU.iter().filter(|m| m.label != figcraft_engine::catalog::SEP).map(|m| m.id);
    let keys = figcraft_engine::keymap::KEYS.iter().map(|k| k.id);
    figcraft_engine::all_commands().iter().map(|c| c.id).chain(menu).chain(keys).collect()
}

#[test]
fn no_action_opens_closes_or_copies_a_file() {
    for id in ids() {
        // Save hands the page's file back to it.
        if id == "file.save" {
            continue;
        }
        let got = Got::default();
        let mut app = FigApp::new(one_file(true), Box::new(Page(got.clone())));
        let before = uids(&app);
        crate::menus::invoke(&mut app, id);
        app.handle_ui_requests();
        assert_eq!(uids(&app), before, "{id} changed which file is open");
        assert_eq!(app.session.doc().unwrap().name, "Plan", "{id} renamed the file");
        assert!(!app.ui.home, "{id} went to the start screen");
        let files: Vec<String> = got.lock().unwrap().iter().filter(|n| n.ends_with(".figcraft") || n.ends_with(".fig")).cloned().collect();
        assert!(files.is_empty(), "{id} handed out {files:?}");
    }
}

#[test]
fn what_the_page_does_is_not_offered() {
    let mut u = Ui::new(one_file(false));
    let offered = |app: &FigApp, q: &str| -> Vec<String> {
        crate::menus::palette_sections(app, q, crate::menus::PaletteTab::All).into_iter().flat_map(|(_, rows)| rows).map(|r| r.key).collect()
    };
    let all = ["file.new", "file.open", "file.saveAs", "file.close", "file.rename", "collab.publish", "help.about", "help.page"];
    for id in all {
        assert!(offered(&u.app, "").contains(&format!("command:{id}")), "{id} is offered on its own");
    }
    u.app.services = Box::new(Page::default());
    for id in all {
        assert!(!offered(&u.app, "").contains(&format!("command:{id}")), "{id}");
        assert!(!offered(&u.app, id).contains(&format!("command:{id}")), "{id} by its name");
    }
    assert!(offered(&u.app, "").contains(&"command:file.placeImage".to_string()), "pictures can still go in");
}

#[test]
fn a_dropped_document_is_refused_and_a_picture_goes_in() {
    let drop = |name: &str, bytes: &[u8]| {
        let mut u = Ui::new(one_file(true));
        u.app.services = Box::new(Page::default());
        let before = uids(&u.app);
        let at = Pos2::new(700.0, 450.0);
        let file = Arc::new(DroppedBytes(Path::new("figcraft-host-files").join(name), bytes.to_vec())) as egui::DroppedFileHandle;
        u.frame_raw(RawInput { events: vec![Event::PointerMoved(at)], dropped_files: vec![file], ..Default::default() });
        let said = toast(&u.app);
        for _ in 0..6 {
            u.frame(vec![]);
        }
        assert_eq!(uids(&u.app), before, "{name}");
        let doc = u.app.session.doc().unwrap();
        (said, doc.node(doc.pages[0]).unwrap().children.len())
    };
    let other = one_file(true).execute("file.saveAs", &json!({"data": true})).unwrap();
    let other = base64::engine::general_purpose::STANDARD.decode(other["data"].as_str().unwrap()).unwrap();
    let (said, layers) = drop("other.figcraft", &other);
    assert!(said.contains("other.figcraft"), "{said}");
    assert_eq!(layers, 0, "nothing of it went in");
    let (_, layers) = drop("box.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9"/></svg>"#);
    assert_eq!(layers, 1);
}

#[test]
fn a_file_from_the_page_takes_the_place_of_the_one_before() {
    let mut u = Ui::new(Session::empty());
    u.app.services = Box::new(Page::default());
    for name in ["First", "Second"] {
        let mut s = Session::empty();
        s.execute("file.new", &json!({"name": name})).unwrap();
        let data = s.execute("file.saveAs", &json!({"data": true})).unwrap()["data"].clone();
        u.app.ui.pending_opens.push(PendingOpen {
            label: name.into(),
            params: json!({"name": format!("{name}.figcraft"), "data": data}),
            command: "file.open",
            target: None,
            read: None,
            opened: Some(Box::new(|_, uid| assert!(uid.is_some(), "it opened"))),
        });
        for _ in 0..6 {
            u.frame(vec![]);
        }
        assert_eq!(u.app.session.docs.len(), 1);
        assert_eq!(u.app.session.doc().unwrap().name, name);
    }
}

/// What the page around the app runs over the control channel stays its own to run.
#[test]
fn the_page_still_takes_copies_of_the_file() {
    let mut u = Ui::new(one_file(true));
    u.app.services = Box::new(Page::default());
    let ctx = u.ctx.clone();
    let mut run = |command: &str, params: Value| {
        crate::control::handle(&mut u.app, &ctx, "engine.execute", &json!({"command": command, "params": params}))
            .map_err(|e| format!("{command}: {e}"))
    };
    assert!(run("file.saveAs", json!({"data": true})).unwrap()["data"].is_string());
    run("board.sticky", json!({"x": 0, "y": 0})).unwrap();
    run("select.none", json!({})).unwrap();
    assert!(run("file.export", json!({"format": "png"})).unwrap()["data"].is_string());
    // Refused for the link, not for who asked.
    let e = run("collab.join", json!({"link": "nonsense"})).unwrap_err();
    assert!(!e.contains("managed on the page"), "{e}");
}
