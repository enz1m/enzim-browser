//! The whole screen, for a page that asks for it (a video, a game) or for
//! the person who does (F11).
//!
//! The engine tells a page it is fullscreen and lays its element out across
//! the view; the window and what is drawn around the view are the browser's.
//! So while either asked, the window takes the screen and a website is shown
//! bare, without the bars and the tabs. A page's request belongs to its tab:
//! turning to another tab ends it.

use super::*;

/// Runs in the page to end the fullscreen it asked for.
const LEAVE: &str =
    "(document.exitFullscreen||document.webkitExitFullscreen||function(){}).call(document)";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Fullscreen {
    /// The person asked: until they ask again.
    pub(crate) window: bool,
    shown: Option<(u64, String)>,
    /// A page asked: the tab it is in.
    pub(crate) page: Option<u64>,
}

impl Fullscreen {
    pub(crate) fn on(&self) -> bool {
        self.window || self.page.is_some()
    }
}

impl App {
    fn fullscreen_notice(&mut self, key: &str) {
        let notice = format!("Press {key} to leave full screen");
        let origin = self
            .browser
            .web_app
            .as_ref()
            .map(|_| self.popup_site_address());
        self.browser.fullscreen.shown = origin.as_ref().map(|address| {
            (
                self.browser.saved.tabs[self.browser.saved.active].key,
                address.clone(),
            )
        });
        self.browser.toasts.done(match origin {
            Some(address) => format!("{address}  ·  {notice}"),
            None => notice,
        });
    }

    pub(crate) fn refresh_fullscreen_notice(&mut self) {
        if !self.browser.fullscreen.on() || self.browser.web_app.is_none() {
            self.browser.fullscreen.shown = None;
            return;
        }
        let tab = self.browser.saved.tabs[self.browser.saved.active].key;
        if self
            .browser
            .fullscreen
            .shown
            .as_ref()
            .is_none_or(|(key, address)| *key != tab || *address != self.popup_site_address())
        {
            self.fullscreen_notice(if self.browser.fullscreen.window {
                "F11"
            } else {
                "Esc"
            });
        }
    }

    fn window_mode(&self) -> Task<Message> {
        let mode = if self.browser.fullscreen.on() {
            iced::window::Mode::Fullscreen
        } else {
            iced::window::Mode::Windowed
        };
        match self.window_id {
            Some(id) => iced::window::set_mode(id, mode),
            None => iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode)),
        }
    }

    /// The page of the tab on screen entered or left fullscreen.
    pub(super) fn page_fullscreen(&mut self, entered: bool) {
        let was = self.browser.fullscreen.on();
        let tab = self.browser.saved.tabs[self.browser.saved.active].key;
        if entered {
            self.browser.fullscreen.page = Some(tab);
            if !was {
                self.fullscreen_notice("Esc");
            }
        } else if self.browser.fullscreen.page == Some(tab) {
            self.browser.fullscreen.page = None;
        }
        if was != self.browser.fullscreen.on() {
            let task = self.window_mode();
            self.pending_tasks.push(task);
        }
    }

    /// F11.
    pub(super) fn fullscreen_toggle(&mut self) -> Task<Message> {
        if self.browser.fullscreen.on() {
            self.browser.fullscreen.window = false;
            self.leave_page_fullscreen();
        } else {
            self.browser.fullscreen.window = true;
            self.fullscreen_notice("F11");
        }
        self.window_mode()
    }

    /// Escape: ends a page's fullscreen. `None` where there was none to end.
    pub(super) fn fullscreen_escape(&mut self) -> Option<Task<Message>> {
        self.browser.fullscreen.page?;
        self.leave_page_fullscreen();
        Some(self.window_mode())
    }

    /// Tells the page that asked that its fullscreen is over. The page's own
    /// report of leaving finds nothing left to do.
    fn leave_page_fullscreen(&mut self) {
        let Some(owner) = self.browser.fullscreen.page.take() else {
            return;
        };
        let action = BrowserAction::Script(LEAVE.into());
        if self.browser.saved.tabs[self.browser.saved.active].key == owner {
            self.submit_browser_action(action);
        } else if let Some(tab) = self
            .browser
            .saved
            .tabs
            .iter()
            .position(|tab| tab.key == owner)
            .and_then(|index| self.browser.sleeping.get(index))
            .and_then(Option::as_ref)
        {
            let host = tab.host.borrow();
            if let (Some(page), Some(view)) = (&host.native, host.live_view) {
                let _ = page.browse(&host.router, view, action);
            }
        }
    }

    /// A page's fullscreen ends when its tab is no longer the one on screen.
    /// Runs after every message.
    pub(crate) fn settle_fullscreen(&mut self) {
        let Some(owner) = self.browser.fullscreen.page else {
            return;
        };
        let active = self
            .browser
            .saved
            .tabs
            .get(self.browser.saved.active)
            .map(|tab| tab.key);
        if active == Some(owner) && self.browser.library.is_none() {
            return;
        }
        self.leave_page_fullscreen();
        let task = self.window_mode();
        self.pending_tasks.push(task);
    }

    /// Whether the website is shown alone. The bars stay for the browser's
    /// own pages, which are reached through them, and come back for a panel
    /// that hangs from one of their buttons.
    pub(crate) fn fullscreen_bare(&self) -> bool {
        self.browser.fullscreen.on()
            && self.browser.library.is_none()
            && self.browser.pdf.is_none()
            && !self.browser.devtools.open
            && InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                .is_none()
            && self.webview.borrow().native_error.is_none()
            && self.webview.borrow().live_view.is_some()
            && matches!(
                self.browser.panel,
                Panel::None | Panel::Script | Panel::SignIn | Panel::Options
            )
    }
}
