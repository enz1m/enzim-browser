//! A tab moved to another window with its page as it is.
//!
//! A tab's page lives in its own view, which is not tied to a window: the
//! tab is taken out of one window's list and put into another's, and the
//! page neither reloads nor stops playing.

use super::*;

/// A tab on its way to another window.
pub(crate) struct MovedTab {
    pub(crate) tab: TabInfo,
    host: RefCell<WebViewService>,
    pdf: Option<crate::pdf::Page>,
    muted: bool,
    audible: bool,
    sharing: Option<(enzui_webkit::web::ViewId, String)>,
}

impl App {
    /// Whether tab `index` has a page that can go to another window as it
    /// is. A tab that never loaded has none, a pinned tab stays, and a tab
    /// with a download running keeps it here.
    fn movable(&self, index: usize) -> bool {
        let Some(tab) = self.browser.saved.tabs.get(index) else {
            return false;
        };
        if tab.pinned {
            return false;
        }
        let ready = |host: &RefCell<WebViewService>| {
            let host = host.borrow();
            host.native.is_some()
                && host
                    .live_view
                    .is_none_or(|view| !self.browser.downloads.owns_active(view))
        };
        if index == self.browser.saved.active {
            self.browser.library.is_none() && ready(&self.webview)
        } else {
            self.browser.sleeping[index]
                .as_ref()
                .is_some_and(|tab| ready(&tab.host))
        }
    }

    /// Takes tab `index` out of this window with its page. `None`, and
    /// nothing changed, where [`Self::movable`] says no. The window keeps
    /// a tab: its last one leaves a new tab behind.
    pub(super) fn detach_tab(&mut self, index: usize) -> Option<MovedTab> {
        if !self.movable(index) {
            return None;
        }
        if self.browser.saved.tabs.len() == 1 {
            self.browser.saved.tabs.push(TabInfo {
                local_documents: Vec::new(),
                key: next_tab_key(),
                favicon: None,
                page_copy: None,
                title: "New tab".into(),
                url: String::new(),
                pinned: false,
                group: None,
                container: self.browser.saved.tabs[index].container,
            });
            self.browser.sleeping.push(None);
        }
        if index == self.browser.saved.active {
            self.select_tab(if index == 0 { 1 } else { index - 1 });
        }
        let SleepingTab { host, pdf } = self.browser.sleeping.remove(index)?;
        let mut tab = self.browser.saved.tabs.remove(index);
        if self.browser.saved.active > index {
            self.browser.saved.active -= 1;
        }
        // Groups are a window's own.
        tab.group = None;
        self.browser.pdf_requests.remove(&tab.key);
        self.browser.popup_openers.remove(&tab.key);
        self.browser.panel = Panel::None;
        Some(MovedTab {
            muted: self.browser.muted.remove(&tab.key),
            audible: self.browser.audible.remove(&tab.key),
            sharing: self.browser.sharing.end(tab.key),
            tab,
            host,
            pdf,
        })
    }

    /// Adds a tab that came from another window, and turns to it.
    pub(crate) fn attach_tab(&mut self, moved: MovedTab) {
        let MovedTab {
            tab,
            host,
            pdf,
            muted,
            audible,
            sharing,
        } = moved;
        if muted {
            self.browser.muted.insert(tab.key);
        }
        if audible {
            self.browser.audible.insert(tab.key);
        }
        if let Some(page) = sharing {
            self.browser.sharing.start(tab.key, page);
        }
        let index = self.browser.saved.tabs.len();
        self.browser.saved.tabs.push(tab);
        self.browser.sleeping.push(Some(SleepingTab { host, pdf }));
        self.select_tab(index);
    }

    /// For a window just made: the tab it came with gives way to `moved`.
    pub(crate) fn adopt_only_tab(&mut self, moved: MovedTab) {
        self.attach_tab(moved);
        self.browser.saved.tabs.remove(0);
        self.browser.sleeping.remove(0);
        self.browser.saved.active = 0;
    }
}
