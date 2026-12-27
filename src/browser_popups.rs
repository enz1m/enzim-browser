//! Windows that pages open (`window.open`, a link with a target). Each is a
//! real view related to its opener, so the two can talk: a sign-in window
//! hands its answer back. A window the page asked for as a popup (a size, or
//! bars turned off, as sign-in windows do) opens as a small window of its own
//! at that size; any other becomes a tab. Either loads nothing before it has
//! its tab's filters, scripts and policy.

use super::*;
use enzui_theme::text_scale::ui_px;

/// A popup on its way to a window of its own.
pub(crate) struct PopupWindow {
    /// The tab the window shows.
    pub(crate) tab: TabInfo,
    /// The address the page opened it for, loaded once the window has it.
    pub(crate) target: String,
    /// The engine's view, kept by the opener's worker until it is taken.
    pub(crate) popup: u64,
    /// The size of page area the page asked for, in CSS pixels.
    pub(crate) size: Option<(u32, u32)>,
    /// Asked for as a popup, which stays above its opener.
    pub(crate) small: bool,
}

/// The window size for `page` (the page area asked for): the page area plus
/// the popup's bar and frame, kept on a screen.
pub(crate) fn popup_window_size(page: Option<(u32, u32)>) -> iced::Size {
    #[allow(clippy::cast_precision_loss, reason = "window sizes are small")]
    let (width, height) = page.map_or((520.0, 640.0), |(w, h)| (w as f32, h as f32));
    // The bar above and the frame's margin on three sides.
    let (chrome_width, chrome_height) = (2.0 * 10.0, POPUP_BAR_HEIGHT + 10.0);
    iced::Size::new(
        (width + chrome_width).clamp(320.0, 1600.0),
        (height + chrome_height).clamp(260.0, 1200.0),
    )
}

/// What a window a page opened shows before its first document commits.
const POPUP_INITIAL_URL: &str = "about:blank";

/// The height of a popup window's bar.
pub(crate) const POPUP_BAR_HEIGHT: f32 = 44.0;

/// Only a committed tuple origin can identify a page. An isolated top-frame
/// report also distinguishes a sandboxed document from its URL.
pub(super) fn committed_origin(host: &WebViewService) -> Option<String> {
    let url = url::Url::parse(host.location.as_deref()?).ok()?;
    let origin = url.origin();
    if !origin.is_tuple() {
        return None;
    }
    let address = origin.ascii_serialization();
    (host.document_origin.as_deref() == Some(&address)).then_some(address)
}

/// A leave question can outlast the normal handoff timeout. The window
/// owns these views until the answer, even when their opener goes away.
#[derive(Default)]
pub(super) struct PendingPopups(Vec<(u64, u64, String)>);

impl PendingPopups {
    pub(super) fn push(&mut self, popup: (u64, u64, String)) {
        crate::webview_native::hold_popup(popup.1, true);
        self.0.push(popup);
    }
}

impl Drop for PendingPopups {
    fn drop(&mut self) {
        for (_, id, _) in self.0.drain(..) {
            crate::webview_native::reject_popup(id);
        }
    }
}

impl App {
    pub(super) fn open_pending_popups(&mut self) -> bool {
        if self.browser.pending_popups.0.is_empty()
            || self.leave_question_open()
            || self.objects(self.browser.saved.active)
        {
            return false;
        }
        for (opener, popup, url) in std::mem::take(&mut self.browser.pending_popups.0) {
            crate::webview_native::hold_popup(popup, false);
            self.popup_opened(opener, popup, url);
        }
        true
    }

    /// The page of tab `opener` opened a window, which that tab's worker
    /// keeps under `popup`.
    pub(super) fn popup_opened(&mut self, opener: u64, popup: u64, url: String) {
        let tabs = &self.browser.saved.tabs;
        let features = crate::webview_native::take_popup_features(popup);
        let Some(container) = tabs
            .iter()
            .find(|tab| tab.key == opener)
            .map(|tab| tab.container)
        else {
            crate::webview_native::reject_popup(popup);
            return;
        };
        let small = features.is_some_and(|features| features.popup);
        let app_tabs = self.browser.web_app.as_ref().is_some_and(|app| app.root);
        if app_tabs && !small && tabs.len() >= 16 {
            crate::webview_native::reject_popup(popup);
            return;
        }
        // Until its first navigation commits, the window shows a blank document
        // its opener can write to, so it is not yet `url`.
        let shown = String::from(POPUP_INITIAL_URL);
        // A popup window has no tabs to put another in: what it opens is a
        // popup window too.
        if small || (self.popup_window && !app_tabs) {
            if self.popup_out.is_some() {
                crate::webview_native::reject_popup(popup);
                return;
            }
            self.popup_out = Some(PopupWindow {
                tab: TabInfo {
                    local_documents: Vec::new(),
                    key: next_tab_key(),
                    favicon: None,
                    page_copy: None,
                    title: site_name(&shown),
                    url: shown,
                    pinned: false,
                    group: None,
                    container,
                },
                target: url,
                popup,
                size: if small || self.browser.web_app.is_none() {
                    features.and_then(|features| features.size)
                } else {
                    Some(web_apps_ui::PAGE)
                },
                small: small || self.browser.web_app.is_none(),
            });
            return;
        }
        let live: std::collections::BTreeSet<u64> =
            self.browser.saved.tabs.iter().map(|tab| tab.key).collect();
        self.browser
            .popup_openers
            .retain(|tab, _| live.contains(tab));
        let key = next_tab_key();
        self.browser.mark_tab_entrance(key);
        let index = self.browser.saved.tabs.len();
        self.browser.saved.tabs.push(TabInfo {
            local_documents: Vec::new(),
            key,
            favicon: None,
            page_copy: None,
            title: site_name(&shown),
            url: shown,
            pinned: false,
            group: None,
            container,
        });
        self.discard_tab_reservation();
        let mut host = WebViewService::new();
        host.adopt = Some(popup);
        self.browser.sleeping.push(Some(SleepingTab {
            host: RefCell::new(host),
            pdf: None,
        }));
        self.browser.popup_openers.insert(key, opener);
        self.select_tab(index);
        self.submit_browser_action(BrowserAction::ResumePopup(url));
    }

    /// For a window just made around a popup: its only tab is the popup,
    /// which loads what it was opened for.
    pub(crate) fn take_popup_window(&mut self, window: PopupWindow) {
        let PopupWindow {
            tab, target, popup, ..
        } = window;
        self.popup_window = true;
        self.browser.borrows_session = true;
        self.browser.library = None;
        self.browser.saved.tabs = vec![tab];
        self.browser.sleeping = vec![None];
        self.browser.saved.active = 0;
        {
            let mut host = self.webview.borrow_mut();
            host.adopt = Some(popup);
            // Shown, as a selected tab is: a page that thinks itself hidden
            // has its timers held back, and a sign-in page that closes itself
            // after a moment would not.
            host.show_view();
        }
        self.address.clone_from(&self.browser.saved.tabs[0].url);
        self.submit_browser_action(BrowserAction::ResumePopup(target));
    }

    pub(super) fn popup_site_address(&self) -> String {
        committed_origin(&self.webview.borrow()).unwrap_or_else(|| "Unknown page".into())
    }

    /// The bar of a popup window: who the page is from, where it is, and the
    /// window's controls. A sign-in window shows its address so that the
    /// person can see which site asks for their password; it cannot be
    /// edited, as in other browsers' popups.
    pub(super) fn popup_bar(&self) -> Element<'_, Message> {
        use iced::widget::{container, row, text};
        let p = &self.look().palette;
        let address = text(self.popup_site_address())
            .size(ui_px(13.0))
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::Start);
        let field = p.field;
        let body = container(
            row![self.address_identity(), address]
                .spacing(4)
                .align_y(iced::Alignment::Center),
        )
        .padding([0, 6])
        .height(32)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center)
        .style(move |_| container::Style {
            background: Some(field.into()),
            border: iced::Border {
                radius: 9.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        let loading = self.webview.borrow().loading;
        row![
            body,
            enzui_widgets::toolbar_icon::enz_toolbar_icon(
                if loading { "x" } else { "rotate-cw" },
                if loading {
                    c(Command::Stop)
                } else {
                    Message::BrowserReload
                },
            )
            .aria_label(if loading { "Stop loading" } else { "Reload" })
            .tooltip("")
            .into_element(),
            enzui_widgets::window_controls::enz_window_controls(c(Command::Exit))
                .show_minimize(true, c(Command::Minimize))
                .into_element(),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// A page asked to close its window. Only a window a page opened may be
    /// closed by a page. Only the selected tab returns focus to its opener.
    pub(super) fn popup_close_requested(&mut self, key: u64) -> Task<Message> {
        if let Some(task) = self.page_agreed_to_close(key) {
            return task;
        }
        // A popup window holds only the window the page opened.
        if self.sign_in_root
            || self
                .browser
                .web_app
                .as_ref()
                .is_some_and(|window| window.root && self.browser.saved.tabs[0].key == key)
        {
            return Task::none();
        }
        if self.popup_window
            && self.browser.saved.tabs.len() == 1
            && self.browser.saved.tabs.iter().any(|tab| tab.key == key)
        {
            return Task::done(c(Command::CloseWindow));
        }
        let Some(opener) = self.browser.popup_openers.remove(&key) else {
            return Task::none();
        };
        let Some(index) = self
            .browser
            .saved
            .tabs
            .iter()
            .position(|tab| tab.key == key)
        else {
            return Task::none();
        };
        let selected = self.browser.saved.active == index;
        let task = self.browser_command(Command::Close(index));
        if selected
            && let Some(opener) = self
                .browser
                .saved
                .tabs
                .iter()
                .position(|tab| tab.key == opener)
        {
            self.select_tab(opener);
        }
        task
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_site_address_uses_the_origin_without_credentials_path_or_query() {
        let app = browser_tests::app();
        for (url, expected) in [
            (
                "https://decoy.example@real.example:8443/decoy.example?private=1",
                "https://real.example:8443",
            ),
            ("about:blank", "Unknown page"),
            ("data:text/html,https://decoy.example", "Unknown page"),
            ("blob:https://real.example/f81730da", "https://real.example"),
        ] {
            app.webview.borrow_mut().location = Some(url.into());
            app.webview.borrow_mut().document_origin = Some(expected.into());
            assert_eq!(app.popup_site_address(), expected);
        }
    }

    #[test]
    fn companion_closes_back_to_its_opener_and_keeps_the_main_page() {
        let mut app = browser_tests::app();
        app.popup_window = true;
        let site = crate::web_apps::tests::app("notes", "https://notes.example/", None);
        app.browser.become_web_app(site, None, true);
        let main = app.browser.saved.tabs[0].key;
        app.popup_opened(main, 12, "https://id.example/".into());
        assert_eq!(app.browser.saved.active, 1);
        let child = app.browser.saved.tabs[1].key;
        let _ = app.browser_command(Command::Close(0));
        assert_eq!(app.browser.saved.tabs[0].key, main);
        let _ = app.popup_close_requested(child);
        assert_eq!(app.browser.saved.active, 0);
        assert_eq!(app.browser.saved.tabs.len(), 1);
        assert!(app.browser.closed.is_empty());
    }

    #[test]
    fn closing_a_background_tab_during_a_history_write_keeps_the_selected_tab() {
        use enzui_webkit::page::{LoadStage, PageEvent};
        let mut app = browser_tests::app();
        app.browser.history_store = crate::history::Store::open(None);
        let main = app.browser.saved.tabs[0].key;
        app.popup_opened(main, 14, "https://id.example/".into());
        app.popup_opened(main, 15, "https://notes.example/".into());
        app.select_tab(1);
        let selected = app.browser.saved.tabs[1].key;
        let child = app.browser.saved.tabs[2].key;
        let host = app.navigation_host(child).unwrap();
        host.borrow_mut().location = Some("https://notes.example/".into());
        host.borrow_mut().page_events.extend([
            PageEvent::Load(LoadStage::Finished),
            PageEvent::CloseRequested,
        ]);
        app.sync_browser_metadata();
        assert_eq!(app.browser.saved.tabs.len(), 2);
        assert_eq!(
            app.browser.saved.tabs[app.browser.saved.active].key,
            selected
        );
        assert!(app.navigation_host(child).is_none());
        assert!(
            app.browser
                .history_store
                .visited_domains(0, None)
                .unwrap()
                .contains("notes.example")
        );
    }

    #[test]
    fn related_view_waits_for_a_background_leave_question() {
        use enzui_webkit::page::{PageEvent, PageRequestId, ScriptDialogKind, ScriptDialogRequest};
        let mut app = browser_tests::app();
        let main = app.browser.saved.tabs[0].key;
        app.popup_opened(main, 20, "https://notes.example/".into());
        let behind = app.browser.saved.tabs[1].key;
        app.popup_opened(main, 21, "https://draft.example/".into());
        app.select_tab(0);
        let draft = app.browser.saved.tabs[2].key;
        app.browser.leaving.window = Some([(draft, std::time::Instant::now())].into());
        app.navigation_host(draft)
            .unwrap()
            .borrow_mut()
            .page_events
            .push(PageEvent::ScriptDialog(ScriptDialogRequest {
                id: PageRequestId::new(22),
                kind: ScriptDialogKind::BeforeUnload,
                message: String::new(),
            }));
        app.navigation_host(behind)
            .unwrap()
            .borrow_mut()
            .page_events
            .push(PageEvent::PopupOpened {
                id: PageRequestId::new(23),
                url: enzui_webkit::web::policy::PolicyUrl::new("https://id.example/"),
                user_initiated: true,
                background: false,
            });
        app.sync_browser_metadata();
        app.sync_browser_metadata();
        assert!(app.leave_question_open());
        assert_eq!(app.browser.saved.tabs.len(), 3);
        app.browser.dialog = None;
        app.browser.prompt_tab = None;
        let _ = app.leave_answered(Some(draft), false);
        app.sync_browser_metadata();
        assert_eq!(app.browser.saved.active, 3);
        assert_eq!(
            app.browser.popup_openers[&app.browser.saved.tabs[3].key],
            behind
        );
    }

    #[test]
    fn a_page_cannot_close_a_tab_the_person_opened() {
        let mut app = browser_tests::app();
        app.browser_mode = true;
        let _ = app.update(c(Command::Action(ActionCommand::VisitBackground(
            "https://other.example/".into(),
        ))));
        assert_eq!(app.browser.saved.tabs.len(), 2);
        let key = app.browser.saved.tabs[1].key;
        let _ = app.popup_close_requested(key);
        assert_eq!(app.browser.saved.tabs.len(), 2);
        // Nor does a window whose opener is gone open a tab.
        app.popup_opened(key + 1000, 5, "https://id.example/".into());
        assert_eq!(app.browser.saved.tabs.len(), 2);
    }
}
