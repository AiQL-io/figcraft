//! A page that keeps the files ([`crate::Services::host_files`], `?files=host`): it decides which
//! file is open and what happens to it, so this window edits that one file. Commands that make,
//! open, close, rename, copy or share a file, and the pages about the app, are refused to the user
//! and not shown. The page itself may still run them over the control channel: it joins a session
//! or takes a copy of the file that way.

use figcraft_engine::EngineError;

use super::{FigApp, i18n, json};

/// What the page does itself. Every command that adds a tab, takes one away or puts another file in
/// front is here, with those that put the file elsewhere.
const PAGE_KEEPS: &[&str] = &[
    "file.new",
    "file.newBoard",
    "file.newFromTemplate",
    "file.open",
    "file.openRecent",
    "file.reopenClosed",
    "file.recover",
    "file.close",
    "file.rename",
    "file.duplicate",
    "file.revert",
    "file.moveTab",
    "file.copyId",
    "version.duplicate",
    "branch.create",
    "branch.open",
    "doc.home",
    "window.new",
    "collab.host",
    "collab.share",
    "collab.publish",
    "collab.stop",
    "collab.join",
    "collab.leave",
    "collab.openFile",
    "collab.recoverFile",
    "collab.manageFile",
    "collab.embedCode",
    "library.publishToServer",
    "pref.publishServer",
    "help.gettingStarted",
    "help.page",
    "help.about",
    "help.checkForUpdates",
    "app.checkForUpdates",
];

/// Copies of the whole file, which the page hands out: not offered in the menus, the Actions palette
/// or by key. The Export section of a selected layer stays, as do Save and its own `file.saveAs`.
const PAGE_COPIES: &[&str] = &[
    "file.saveAs",
    "file.export",
    "file.exportSvg",
    "file.exportLayers",
    "file.exportFramesPdf",
    "file.exportPrototypeHtml",
    "file.exportMarkdown",
    "motion.export",
    "motion.exportGif",
];

impl FigApp {
    /// Whether the page this app is in keeps the files.
    pub fn host_files(&self) -> bool {
        self.services.host_files()
    }

    /// Whether running `id` is the page's to do, not the user's here.
    pub(crate) fn host_keeps(&self, id: &str) -> bool {
        self.host_files() && PAGE_KEEPS.contains(&id)
    }

    /// [`Self::host_keeps`] for a menu item, a key or an Actions palette row.
    pub(crate) fn host_keeps_action(&self, id: &str) -> bool {
        self.host_keeps(id) || self.host_files() && PAGE_COPIES.contains(&id)
    }

    /// Whether the UI request `kind` is for what isn't here then: the start screen, other windows,
    /// pages about the app.
    pub(super) fn host_keeps_request(&self, kind: &str) -> bool {
        self.host_files() && matches!(kind, "home" | "home.templates" | "home.gettingStarted" | "window.new" | "open.help" | "dialog.about")
    }

    /// Whether the tab bar shows. The page that keeps the files shows which one is open; the bar is
    /// there only for the way back from a presentation, and to reach the copy a reconnected session
    /// leaves beside the file.
    pub(super) fn tab_bar_shown(&self) -> bool {
        !self.host_files() || !self.ui.presents.is_empty() || self.session.docs.len() > 1
    }

    /// Why command `id` was refused.
    pub(super) fn kept_by_host(id: &str) -> EngineError {
        EngineError::Disabled(id.into(), i18n::tr("files are managed on the page this editor is in").into())
    }

    /// Refuses action `id` when it is the page's, saying so. Whether it did.
    pub(crate) fn host_refuses(&mut self, id: &str) -> bool {
        let refused = self.host_keeps_action(id);
        if refused {
            self.toast(i18n::tr("Files are managed on the page this editor is in"));
        }
        refused
    }

    /// The page opened a file, now the tab `uid`: it takes the place of the one before, as there are
    /// no tabs to go back to that with.
    pub(crate) fn host_opened(&mut self, uid: u64) {
        while self.host_files()
            && let Some(i) = self.session.docs.iter().position(|d| d.uid != uid)
        {
            if let Err(e) = self.session.execute("file.close", &json!({"index": i, "force": true})) {
                log::warn!("couldn't close the file before: {e}");
                return;
            }
        }
    }
}
