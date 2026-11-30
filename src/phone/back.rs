//! The phone's system Back.

use super::*;

impl App {
    pub(crate) fn phone_back(&mut self, task: Task<Message>) -> Task<Message> {
        // Phone Back closes the top thing first (a panel, the tabs, suggestions, a
        // picker, an assistant dialog, page fullscreen), then goes back in the page's
        // history; with nothing left it leaves the app (a phone shell takes minimize as
        // Home) instead of waiting out the compositor's no-redraw probe, which a live
        // page never passes.
        // the in-app file chooser is cancelled first, as its Cancel
        if self.browser.chooser.is_fallback_open() {
            return self.browser_command(crate::browser::Command::ChooserEvent(
                enzui_widgets::file_chooser::FallbackEvent::Cancel,
            ));
        }
        // an open context menu closes itself on Back (enzUI menus take Alt+Left)
        if self.browser.context.is_open() {
            return task;
        }
        let b = &self.browser;
        let layered = b.panel != crate::browser::Panel::None
            || b.tabs_open
            || b.date.is_some()
            || b.address_suggestions_open
            || b.start_suggestions_open
            || b.engine_edit
            || b.input.anchor.is_some()
            || b.fullscreen.page.is_some()
            || self.assistant.draft.is_some()
            || self.assistant.prompt.is_some();
        if layered {
            // leaving the address field by Back gives it the page's address again
            if self.browser.address_suggestions_open && self.address_dirty {
                self.address = self.browser.saved.tabs[self.browser.saved.active]
                    .url
                    .clone();
                self.address_dirty = false;
            }
            return self.browser_command(crate::browser::Command::Escape);
        }
        if self.address_dirty {
            self.address = self.browser.saved.tabs[self.browser.saved.active]
                .url
                .clone();
            self.address_dirty = false;
            return task;
        }
        // the assistant's panel closes before the page goes back
        if self.assistant.open {
            return self.assistant_update(crate::assistant::Msg::Close);
        }
        // developer tools close before the page goes back
        if self.browser.devtools.open {
            return self.browser_command(crate::browser::Command::Dev(
                crate::browser::devtools::DevCommand::Toggle,
            ));
        }
        // immersive view: Back sends the sidebar away, then leaves immersive view (a
        // finger has no edge to rest at)
        if self.immersive() {
            let command = if self.browser.immersive.shown {
                crate::browser::immersive::ImmersiveCommand::Tap
            } else {
                crate::browser::immersive::ImmersiveCommand::Toggle
            };
            return self.browser_command(crate::browser::Command::Immersive(command));
        }
        if self.browser.phone_site_tools {
            self.browser.phone_site_tools = false;
            return task;
        }
        if self.browser.library.is_some() || self.webview.borrow().can_go_back {
            return self.update_webview(Message::BrowserBack, task);
        }
        // a tab a page opened (a link in a new tab, reader view …) is left as Chrome
        // leaves it: Back closes it, back to the page it came from
        if let Some(task) = self.back_to_opener() {
            return task;
        }
        iced::window::latest().and_then(|id| iced::window::minimize(id, true))
    }
    /// Phone Back with no history left: a tab a page opened closes, back to that page's tab
    pub(crate) fn back_to_opener(&mut self) -> Option<Task<Message>> {
        let active = self.browser.saved.active;
        let key = self.browser.saved.tabs.get(active)?.key;
        let opener = *self.browser.tab_openers.get(&key)?;
        self.browser
            .saved
            .tabs
            .iter()
            .position(|t| t.key == opener)?;
        self.browser.tab_openers.remove(&key);
        let close = self.browser_command(Command::Close(active));
        let index = self
            .browser
            .saved
            .tabs
            .iter()
            .position(|t| t.key == opener)?;
        Some(Task::batch([
            close,
            self.browser_command(Command::Select(index)),
        ]))
    }
}
