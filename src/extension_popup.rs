//! The browser owns presentation, focus and dispatch. A snapshot belongs to
//! exactly one opening, one installed policy, one tab and one document.
use super::*;
use enzui_theme::text_scale::ui_px;
#[path = "extension_actions.rs"]
pub(crate) mod actions_ui;
#[path = "extension_surface.rs"]
mod surface;
use enzui_widgets::button::{ButtonKind, ButtonSize, enz_button};
use iced::widget::{Id, column, text};

#[derive(Clone, Debug, Default)]
pub(crate) struct Popup {
    pub(super) epoch: u64,
    selection: Option<Target>,
    reopen: Option<Target>,
    query: String,
    about: bool,
    tool: actions_ui::State,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    epoch: u64,
    document: u64,
    view: Option<enzui_webkit::web::view_id::ViewId>,
    revision: String,
    tab: u64,
    url: String,
    owner: String,
}

impl Popup {
    pub(crate) fn reset(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Default::default()
        };
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Gesture {
    Show,
    Pin,
    Tool(actions_ui::Input),
    Disable,
    Back,
    About,
}

fn control<'a>(
    label: impl Into<String>,
    icon: &str,
    id: impl Into<String>,
    command: Command,
) -> Element<'a, Message> {
    enz_button(label.into(), c(command))
        .icon(icon)
        .id(Id::from(id.into()))
        .kind(ButtonKind::Quiet)
        .size(ButtonSize::Md)
        .into_element()
}
/// Opens Settings scrolled to the extensions it manages.
pub(super) fn manage_command() -> Command {
    Command::Settings(super::settings_search::SettingsCommand::Open(
        super::settings_search::Section::Extensions,
    ))
}
/// Opens the extension store in a new tab.
pub(super) fn store_command() -> Command {
    Command::Extension(ExtensionCommand::OpenStore)
}
fn gesture(target: &Target, click: Gesture) -> Command {
    Command::Extension(ExtensionCommand::Popup(target.clone(), click))
}

impl App {
    #[expect(
        clippy::too_many_arguments,
        reason = "context-menu authorization checks each snapshot component"
    )]
    pub(super) fn review_resource(
        &mut self,
        document: (u64, Option<enzui_webkit::web::view_id::ViewId>),
        revision: String,
        tab: u64,
        address: String,
        owner: String,
        tool: crate::extensions::tools::Tool,
        resource: String,
    ) -> Task<Message> {
        let target = self.popup_target(&owner);
        if self.browser.panel != Panel::None
            || self.popup_window
            || self.browser.private
            || (target.document, target.view) != document
            || target.revision != revision
            || target.tab != tab
            || target.url != address
            || !crate::extensions::web_origin(&address).is_some_and(|site| {
                crate::extensions::menu::resource_allowed(tool, &resource, &site)
            })
        {
            return Task::none();
        }
        let task = self.browser_command(Command::Panel(Panel::Extensions));
        let target = self.popup_target(&owner);
        if let Some(site) = self.popup_origin(&target)
            && let Some(entry) = self.popup_entry(&target)
            && entry.manifest.matches_site(&site)
            && entry.manifest.toolbar_action == Some(tool)
        {
            self.browser.extension_popup.selection = Some(target);
            if !resource.is_empty() {
                self.browser
                    .extension_popup
                    .tool
                    .review_resource(tool, resource);
            }
        } else {
            self.browser.panel = Panel::None;
        }
        task
    }

    pub(crate) fn extension_recovery(&self) -> Option<(String, Command)> {
        if self.browser.private
            || self.popup_window
            || self.browser.library.is_some()
            || self.browser.pdf.is_some()
        {
            return None;
        }
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let host = self.webview.borrow();
        if tab.container.is_some()
            || host.profile != enzui_webkit::web::WebProfile::shared()
            || !matches!(
                host.native_worker_error,
                Some(crate::webview_native::NativeWorkerError::Http {
                    status: 404 | 410 | 500..=599
                })
            )
            || self.address != tab.url
            || host.loading
            || !host.is_visible()
        {
            return None;
        }
        let site = crate::extensions::web_origin(&tab.url)?;
        let entry = self.browser.saved.extensions.entries().iter().find(|e| {
            e.enabled
                && e.manifest.matches_site(&site)
                && e.manifest.toolbar_action == Some(crate::extensions::tools::Tool::Archive)
        })?;
        let target = self.popup_target(&entry.manifest.id);
        let url = crate::extensions::services::public_page(&target.url)?;
        Some((url, Command::Extension(ExtensionCommand::Recover(target))))
    }
    pub(super) fn open_recovery(&mut self, selected: Target) -> Task<Message> {
        if let Some((url, Command::Extension(ExtensionCommand::Recover(current)))) =
            self.extension_recovery()
            && current == selected
        {
            self.new_tab(format!("https://web.archive.org/web/*/{url}"));
        }
        Task::none()
    }
    pub(super) fn open_pinned(&mut self, target: Target) -> Task<Message> {
        if self.browser.private
            || self.popup_window
            || target != self.popup_target(&target.owner)
            || !self
                .browser
                .saved
                .extensions
                .entries()
                .iter()
                .any(|e| e.pinned && e.enabled && e.manifest.id == target.owner)
        {
            return Task::none();
        }
        if self.browser.panel == Panel::Extensions {
            if self.browser.extension_popup.selection.as_ref() == Some(&target) {
                return self.browser_command(Command::Dismiss);
            }
            self.browser.extension_popup.reset();
        }
        let task = if self.browser.panel == Panel::Extensions {
            Task::none()
        } else {
            self.browser_command(Command::Panel(Panel::Extensions))
        };
        if self.browser.panel == Panel::Extensions {
            let selected = self.popup_target(&target.owner);
            self.browser.extension_popup.selection = Some(selected.clone());
            return Task::batch([task, self.read_volume(selected)]);
        }
        task
    }
    pub(crate) fn extension_pins(&self) -> Element<'_, Message> {
        use iced::widget::row;
        let mut icons = row![].spacing(3).align_y(iced::Alignment::Center);
        let origin = std::cell::OnceCell::new();
        for e in self
            .browser
            .saved
            .extensions
            .entries()
            .iter()
            .filter(|e| e.enabled && e.pinned)
        {
            let m = &e.manifest;
            let target = self.popup_target(&m.id);

            let count = if m.toolbar_action == Some(crate::extensions::tools::Tool::Gain) {
                self.browser
                    .saved
                    .tabs
                    .iter()
                    .filter(|tab| {
                        tab.container.is_none()
                            && self.browser.audible.contains(&tab.key)
                            && !self.browser.muted.contains(&tab.key)
                    })
                    .count()
            } else {
                let site = origin.get_or_init(|| crate::extensions::web_origin(&target.url));
                e.grants
                    .iter()
                    .filter(|g| g.enabled && Some(&g.origin) == site.as_ref())
                    .count()
            };
            let label = if count == 0 {
                m.name.clone()
            } else {
                format!("{} · {count} active", m.name)
            };
            icons = icons.push(
                enzui_widgets::toolbar_icon::enz_toolbar_icon(
                    "puzzle",
                    message(ExtensionCommand::Shortcut(target)),
                )
                .icon_source(m.icon_source())
                .id(Id::from(format!("extension-pin-{}", m.id)))
                .aria_label(label.clone())
                .tooltip(label)
                .into_element(),
            );
            if count != 0 {
                icons = icons.push(text(count.min(99).to_string()).size(ui_px(11.0)));
            }
        }
        icons.into()
    }
    fn popup_target(&self, id: &str) -> Target {
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let host = self.webview.borrow();
        Target {
            epoch: self.browser.extension_popup.epoch,
            document: host.extension_epoch,
            view: host.live_view,
            revision: self.browser.saved.extensions.revision().into(),
            tab: tab.key,
            // A pathological address must not be copied into every button.
            url: if tab.url.len() <= 8192 {
                tab.url.clone()
            } else {
                String::new()
            },
            owner: id.into(),
        }
    }
    fn popup_entry(&self, target: &Target) -> Option<&crate::extensions::Entry> {
        if self.browser.panel != Panel::Extensions
            || self.browser.private
            || self.popup_window
            || self.popup_target(&target.owner) != *target
        {
            return None;
        }
        self.browser
            .saved
            .extensions
            .entries()
            .iter()
            .find(|e| e.enabled && e.manifest.id == target.owner)
    }
    fn popup_origin(&self, target: &Target) -> Option<String> {
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let host = self.webview.borrow();
        if self.popup_entry(target).is_none()
            || tab.container.is_some()
            || self.browser.library.is_some()
            || self.browser.pdf.is_some()
            || !host.is_visible()
            || host.native_error.is_some()
            || host.loading
            || host.mixed_content
            || host.profile != enzui_webkit::web::WebProfile::shared()
            || !crate::webview_native::certificate_verified(host.tls.as_deref())
            || host.location.as_deref() != Some(&target.url)
        {
            return None;
        }
        crate::extensions::web_origin(&target.url)
    }
    pub(super) fn refresh_extension_popup(&mut self) {
        let reopen = self.browser.extension_popup.reopen.take().filter(|t| {
            self.popup_origin(t).is_some_and(|site| {
                self.popup_entry(t)
                    .is_some_and(|e| e.manifest.matches_site(&site))
            })
        });
        self.browser.extension_popup.reset();
        if let Some(prior) = reopen {
            let fresh = self.popup_target(&prior.owner);
            self.browser.extension_popup.selection = Some(fresh);
            self.pending_tasks
                .push(surface::start("extension-action-go-more"));
        }
    }

    pub(in crate::browser) fn escape_extension_sheet(&mut self) -> Option<Task<Message>> {
        let popup = &self.browser.extension_popup;
        if self.browser.panel != Panel::Extensions || popup.tool.is_busy() {
            return None;
        }
        let target = popup.selection.clone()?;
        let entry = self.popup_entry(&target)?;
        if popup.about {
            return Some(self.popup_gesture(target, Gesture::About));
        }
        if !self
            .popup_origin(&target)
            .is_some_and(|s| entry.manifest.matches_site(&s))
        {
            return None;
        }
        let key = popup.tool.escape_choice()?;
        Some(self.popup_gesture(target, Gesture::Tool(actions_ui::Input::Choose(key.into()))))
    }

    pub(super) fn popup_gesture(&mut self, target: Target, click: Gesture) -> Task<Message> {
        let Some(_entry) = self.popup_entry(&target) else {
            return Task::none();
        };
        if matches!(click, Gesture::Show) {
            if self
                .browser
                .extension_popup
                .selection
                .as_ref()
                .is_some_and(|t| self.popup_entry(t).is_none())
            {
                self.browser.extension_popup.reset();
            }
            if self.browser.extension_popup.selection.is_none() {
                let selected = self.popup_target(&target.owner);
                self.browser.extension_popup.selection = Some(selected.clone());
                return Task::batch([surface::start("extension-back"), self.read_volume(selected)]);
            }
            return Task::none();
        }
        if self.browser.extension_popup.selection.as_ref() != Some(&target) {
            return Task::none();
        }
        match click {
            Gesture::About => {
                let popup = &mut self.browser.extension_popup;
                if popup.tool.is_busy() {
                    return Task::none();
                }
                popup.about = !popup.about;
                popup.tool.cancel_review();
                return if popup.about || popup.tool.heading() == Some("More") {
                    surface::start("extension-about")
                } else if popup.tool.heading().is_some() {
                    focus("extension-action-go-back")
                } else {
                    focus("extension-back")
                };
            }
            Gesture::Tool(input) => {
                if self.browser.extension_popup.about {
                    return Task::none();
                }
                return self.handle_tool(target, input);
            }
            Gesture::Show => {}
            Gesture::Pin => match self
                .browser
                .saved
                .extensions
                .pin(&target.revision, &target.owner)
            {
                Ok(()) => {
                    self.browser.extension_popup.reset();
                    self.browser.save();
                    self.browser
                        .toasts
                        .done("Toolbar updated. Pins appear in wide windows.");
                }
                Err(err) => self.browser.toasts.error("extensions", err),
            },
            Gesture::Back => {
                let query = std::mem::take(&mut self.browser.extension_popup.query);
                self.browser.extension_popup.reset();
                self.browser.extension_popup.query = query;
                return surface::start("extension-search");
            }
            Gesture::Disable => {
                if !self.browser.extension_popup.about && _entry.manifest.toolbar_action.is_some() {
                    return Task::none();
                }
                if self
                    .browser
                    .saved
                    .extensions
                    .change(&target.revision, &target.owner, Some(false))
                    .is_ok()
                {
                    self.browser.extension_popup.reset();
                    self.browser.save();
                    self.browser
                        .toasts
                        .done("Extension off. Reload to clear earlier page changes.");
                }
            }
        }
        Task::none()
    }
    pub(super) fn search_tools(&mut self, epoch: u64, search: String) -> Task<Message> {
        let popup = &mut self.browser.extension_popup;
        if self.browser.panel == Panel::Extensions
            && !self.browser.private
            && !self.popup_window
            && popup.selection.is_none()
            && popup.epoch == epoch
            && search.len() <= 96
            && !search.chars().any(char::is_control)
        {
            popup.query = search;
        }
        Task::none()
    }
    pub(crate) fn extensions_panel(&self) -> Element<'_, Message> {
        let registry = &self.browser.saved.extensions;
        let popup = &self.browser.extension_popup;
        let mut rows = column![].spacing(7);
        let height = self.browser.viewport.height;
        let head;
        if let Some(target) = popup.selection.as_ref()
            && let Some(entry) = self.popup_entry(target)
        {
            let m = &entry.manifest;
            let site = self.popup_origin(target);
            let available = site.as_deref().is_some_and(|s| m.matches_site(s));
            let subtitle = match site {
                Some(site) if available => site.trim_start_matches("https://").to_owned(),
                Some(_) => "Not available on this site".into(),
                None => "No verified regular web page".into(),
            };
            let has_tool = m.toolbar_action.is_some() && !popup.about;
            let sheet = if has_tool && available {
                popup.tool.heading()
            } else {
                None
            };
            let more = has_tool
                && available
                && m.toolbar_action
                    .is_some_and(|tool| popup.tool.has_menu(tool));
            head = surface::header(target, entry, subtitle.clone(), popup.about, sheet, more);
            if has_tool {
                let (body, tail) = self.tool_view(target);
                let style = m.popup_style.unwrap_or_default();
                let frame = surface::frame(head, body, tail, height, style.layout);
                return iced::widget::themer(style.theme(&self.theme.iced_theme()), frame).into();
            }
            rows = rows
                .push(surface::strong(m.name.clone(), 15.))
                .push(surface::muted(subtitle));
            for item in m.review() {
                rows = rows.push(surface::muted(item));
            }
            rows = rows
                .push(settings_divider())
                .push(surface::muted(format!("{} · v{}", m.id, m.version)))
                .push(
                    enz_button(
                        crate::i18n::tr("browser-turn-off-everywhere"),
                        c(gesture(target, Gesture::Disable)),
                    )
                    .icon("power")
                    .id(Id::new("extension-off"))
                    .kind(ButtonKind::QuietDestructive)
                    .size(ButtonSize::Lg)
                    .into_element(),
                );
        } else {
            let enabled = registry.entries().iter().filter(|e| e.enabled).count();
            head = surface::title(enabled);
            if enabled == 0 {
                let installed = registry.entries().len();
                let (title, detail) = if installed == 0 {
                    (
                        "No extensions yet".to_owned(),
                        "Add tools for video, privacy and reading from the enzim extension store.",
                    )
                } else {
                    (
                        match installed {
                            1 => "1 extension is off".to_owned(),
                            n => format!("{n} extensions are off"),
                        },
                        "Turn them on in Settings, or find more in the extension store.",
                    )
                };
                return surface::frame(
                    head,
                    surface::empty(title, detail, installed > 0),
                    None,
                    height,
                    Default::default(),
                );
            } else {
                let query = popup.query.trim().to_lowercase();
                let mut filtered = registry
                    .entries()
                    .iter()
                    .filter(|e| {
                        e.enabled
                            && (query.is_empty()
                                || e.manifest.name.to_lowercase().contains(&query)
                                || e.manifest.id.contains(&query))
                    })
                    .peekable();
                let epoch = popup.epoch;
                let mut input =
                    enzui_widgets::search_field::enz_search_field(&popup.query, move |s| {
                        message(ExtensionCommand::Filter(epoch, s))
                    })
                    .placeholder(crate::i18n::tr("browser-find-an-enabled-extension"))
                    .responsive(false)
                    .id(Id::new("extension-search"));
                if let Some(first) = filtered.peek() {
                    input = input.on_submit(c(gesture(
                        &self.popup_target(&first.manifest.id),
                        Gesture::Show,
                    )));
                }
                rows = rows.push(input.into_element());
                if filtered.peek().is_none() {
                    rows = rows.push(surface::muted("No matching tools. Try a shorter name."));
                }
                let mut list = column![].spacing(1);
                let site = filtered
                    .peek()
                    .and_then(|entry| self.popup_origin(&self.popup_target(&entry.manifest.id)));
                for entry in filtered {
                    let m = &entry.manifest;
                    let target = self.popup_target(&m.id);
                    let here = site.as_deref().is_some_and(|s| m.matches_site(s));
                    let active = entry
                        .grants
                        .iter()
                        .any(|g| g.enabled && Some(&g.origin) == site.as_ref());
                    let label = if !here {
                        "Not on this site"
                    } else if entry.pinned {
                        "Pinned"
                    } else if active {
                        "Saved here"
                    } else {
                        ""
                    };
                    list = list.push(surface::launcher(
                        m.name.clone(),
                        m.icon_source(),
                        label,
                        &target,
                    ));
                }
                rows = rows.push(list);
            }
        }
        surface::frame(
            head,
            rows.into(),
            Some(
                iced::widget::row![
                    control(
                        "Manage extensions",
                        "settings",
                        "extension-manage",
                        manage_command(),
                    ),
                    iced::widget::Space::new().width(iced::Length::Fill),
                    control("Get more", "store", "extension-store", store_command()),
                ]
                .align_y(iced::Alignment::Center)
                .into(),
            ),
            height,
            Default::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut app = browser_tests::app();
        app.browser_mode = true;
        let reg = &mut app.browser.saved.extensions;
        reg.add(Manifest::parse(include_bytes!("../examples/extensions/quiet-wiki.json")).unwrap())
            .unwrap();
        let revision = reg.revision().to_owned();
        reg.change(&revision, "quiet-wiki", Some(true)).unwrap();
        app.browser.saved.tabs[0].url = "https://en.wikipedia.org/wiki/Test".into();
        app.webview.borrow_mut().location = Some(app.browser.saved.tabs[0].url.clone());
        app.webview.borrow_mut().tls = Some(crate::webview_native::CERTIFICATE_VERIFIED.into());
        let _ = app.browser_command(Command::Panel(Panel::Extensions));
        assert_eq!(app.browser.panel, Panel::Extensions);
        app
    }
    #[test]
    fn popup_ignores_stale_and_wrong_context_gestures() {
        let mut app = app();
        let target = app.popup_target("quiet-wiki");
        assert_eq!(
            app.popup_origin(&target).as_deref(),
            Some("https://en.wikipedia.org")
        );
        let _ = app.browser_command(gesture(&target, Gesture::Show));
        app.webview.borrow_mut().mixed_content = true;
        assert!(app.popup_origin(&target).is_none());
        app.webview.borrow_mut().mixed_content = false;
        app.browser.saved.tabs[0].key += 1;
        let _ = app.browser_command(gesture(&target, Gesture::Disable));
        assert!(app.browser.saved.extensions.entries()[0].enabled);
        app.browser.saved.tabs[0].key -= 1;
        let _ = app.browser_command(Command::Escape);
        assert_eq!(app.browser.panel, Panel::None);
        let _ = app.browser_command(Command::Panel(Panel::Extensions));
        let _ = app.browser_command(gesture(&target, Gesture::Show));
        assert!(app.browser.extension_popup.selection.is_none());
        let _ = app.browser_command(Command::Dismiss);
        app.browser.private = true;
        let _ = app.browser_command(Command::Panel(Panel::Extensions));
        assert_eq!(app.browser.panel, Panel::None);
    }
}
