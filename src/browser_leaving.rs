//! Closing a tab or a window whose page may object with a `beforeunload` question.

use super::*;
use enzui_webkit::page::{PageEvent, ScriptDialogKind};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A page that has not answered by then is closed anyway.
const PATIENCE: Duration = Duration::from_secs(2);

/// The tabs whose pages were asked, by tab key.
#[derive(Default)]
pub(crate) struct Leaving {
    tabs: BTreeMap<u64, Instant>,
    pub(super) window: Option<BTreeMap<u64, Instant>>,
}

impl Leaving {
    fn asked(&self, key: u64) -> bool {
        self.tabs.contains_key(&key)
            || self
                .window
                .as_ref()
                .is_some_and(|window| window.contains_key(&key))
    }
}

fn after_patience() -> Task<Message> {
    Task::perform(tokio::time::sleep(PATIENCE), |()| {
        c(Command::CloseUnanswered)
    })
}

fn asks_to_stay(event: &PageEvent) -> bool {
    matches!(event, PageEvent::ScriptDialog(dialog) if dialog.kind == ScriptDialogKind::BeforeUnload)
}

impl App {
    pub(super) fn leave_question_open(&self) -> bool {
        self.browser
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.kind == ScriptDialogKind::BeforeUnload)
    }

    /// Asks the page of a tab whether it can be left. `false` where no page can object.
    fn ask_page(&mut self, index: usize) -> bool {
        let stopped = if index == self.browser.saved.active {
            self.webview.borrow().page_stopped()
        } else {
            self.browser
                .sleeping
                .get(index)
                .and_then(Option::as_ref)
                .is_none_or(|tab| tab.host.borrow().page_stopped())
        };
        !stopped && self.tab_action(index, BrowserAction::TryClose)
    }

    pub(super) fn ask_close_tab(&mut self, index: usize) -> Task<Message> {
        let Some(tab) = self.browser.saved.tabs.get(index) else {
            return Task::none();
        };
        let key = tab.key;
        if !tab.pinned {
            if self.browser.leaving.tabs.contains_key(&key) {
                return self.close_unanswered();
            }
            if self.ask_page(index) {
                self.browser.leaving.tabs.insert(key, Instant::now());
                self.browser.panel = Panel::None;
                return after_patience();
            }
        }
        self.browser_command(Command::Close(index))
    }

    /// `None` when the window can close now. Otherwise its pages were asked, and
    /// [`Command::CloseWindow`] follows once they agree or fail to answer.
    pub(crate) fn ask_close_window(&mut self) -> Option<Task<Message>> {
        if self.browser.leaving.window.is_some() {
            return Some(self.close_unanswered());
        }
        let mut waiting = BTreeMap::new();
        for index in 0..self.browser.saved.tabs.len() {
            if self.ask_page(index) {
                waiting.insert(self.browser.saved.tabs[index].key, Instant::now());
            }
        }
        if waiting.is_empty() {
            return None;
        }
        self.browser.leaving.window = Some(waiting);
        Some(after_patience())
    }

    /// Whether a page was asked long ago and has neither agreed nor objected.
    fn unanswered(&self, key: u64, asked: Instant) -> bool {
        asked.elapsed() >= PATIENCE
            && !(0..self.browser.saved.tabs.len())
                .any(|index| self.browser.saved.tabs[index].key == key && self.objects(index))
    }

    /// Closes what waits only for pages that do not answer. An open question
    /// comes first; its answer runs this again.
    pub(super) fn close_unanswered(&mut self) -> Task<Message> {
        if self.leave_question_open() {
            return Task::none();
        }
        if let Some(waiting) = &self.browser.leaving.window
            && waiting
                .iter()
                .all(|(key, asked)| self.unanswered(*key, *asked))
        {
            self.browser.leaving.window = None;
            return Task::done(c(Command::CloseWindow));
        }
        let silent: Vec<u64> = self
            .browser
            .leaving
            .tabs
            .iter()
            .filter(|(key, asked)| self.unanswered(**key, **asked))
            .map(|(key, _)| *key)
            .collect();
        Task::batch(
            silent
                .into_iter()
                .filter_map(|key| self.page_agreed_to_close(key))
                .collect::<Vec<_>>(),
        )
    }

    /// Takes a page's agreement to a close the person asked for.
    pub(super) fn page_agreed_to_close(&mut self, key: u64) -> Option<Task<Message>> {
        if let Some(waiting) = &mut self.browser.leaving.window
            && waiting.remove(&key).is_some()
        {
            return Some(self.close_unanswered());
        }
        self.browser.leaving.tabs.remove(&key)?;
        let index = self
            .browser
            .saved
            .tabs
            .iter()
            .position(|tab| tab.key == key)?;
        Some(self.browser_command(Command::Close(index)))
    }

    /// Staying also keeps the window. A page that may be left has to answer again.
    pub(super) fn leave_answered(&mut self, tab: Option<u64>, leave: bool) -> Task<Message> {
        let leaving = &mut self.browser.leaving;
        if !leave {
            leaving.window = None;
            if let Some(key) = tab {
                leaving.tabs.remove(&key);
            }
            return self.close_unanswered();
        }
        if let Some(key) = tab {
            for asked in [
                leaving.tabs.get_mut(&key),
                leaving.window.as_mut().and_then(|tabs| tabs.get_mut(&key)),
            ]
            .into_iter()
            .flatten()
            {
                *asked = Instant::now();
            }
        }
        Task::batch([self.close_unanswered(), after_patience()])
    }

    /// Whether a page's leave question waits to be shown.
    fn objects(&self, index: usize) -> bool {
        let objects =
            |host: &RefCell<WebViewService>| host.borrow().page_events.iter().any(asks_to_stay);
        if index == self.browser.saved.active {
            objects(&self.webview)
        } else {
            self.browser
                .sleeping
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|tab| objects(&tab.host))
        }
    }

    /// Brings a page that objects to the front, where its question is shown.
    pub(super) fn show_leave_question(&mut self) -> bool {
        if self.browser.prompt_tab.is_some() {
            return false;
        }
        let active = self.browser.saved.active;
        let Some(index) = (0..self.browser.saved.tabs.len()).find(|index| {
            self.browser
                .leaving
                .asked(self.browser.saved.tabs[*index].key)
                && (*index != active || self.browser.library.is_some())
                && self.objects(*index)
        }) else {
            return false;
        };
        if index == active {
            self.close_library();
        } else {
            self.select_tab(index);
        }
        true
    }
}
