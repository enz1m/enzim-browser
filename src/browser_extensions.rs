//! Browser-owned controls. A website cannot dispatch an extension command.
use super::*;
use crate::extensions::{Manifest, Registry, store};
#[path = "extension_store_ui.rs"]
mod store_ui;
use std::sync::Arc;

#[path = "extension_popup.rs"]
pub(crate) mod popup;
#[path = "extension_youtube.rs"]
pub(crate) mod youtube;

pub(super) const PHOTO_TAG: u64 = u64::MAX - 12;
pub(super) const CROP_TAG: u64 = u64::MAX - 13;
pub(super) const RECIPE_TAG: u64 = u64::MAX - 11;
pub(super) const EXTENSION_TAG: u64 = u64::MAX - 10;

#[derive(Clone, Debug)]
pub(crate) struct InstallReview {
    pub(crate) token: String,
    revision: String,
    manifest: Arc<Manifest>,
    replaces: Option<String>,
    pub(super) package: Option<store::Package>,
    reset: bool,
    /// The user's answer to a segment tool's lookups. Asked once, here.
    lookups: bool,
}

/// A new segment tool asks, during its review, whether to show segments on
/// videos, because that needs a lookup per video.
pub(super) fn offers_lookups(m: &Manifest) -> bool {
    m.toolbar_action == Some(crate::extensions::tools::Tool::Segments)
}
#[derive(Clone, Debug)]
pub(crate) enum ExtensionCommand {
    Popup(popup::Target, popup::Gesture),
    Shortcut(popup::Target),
    Filter(u64, String),
    Video(youtube::Event),
    Recover(popup::Target),
    ReviewResource {
        document: (u64, Option<enzui_webkit::web::view_id::ViewId>),
        revision: String,
        tab: u64,
        address: String,
        owner: String,
        tool: crate::extensions::tools::Tool,
        resource: String,
        serial: u64,
    },
    Store(store::Request),
    OpenStore,
    CheckStore,
    Checked(Option<store::Request>, Result<Arc<store::Batch>, String>),
    Choose,
    Install(String),
    CancelReview,
    Lookups(String, bool),
    RemoveGrant(String, String, usize),
    Loaded(Result<Arc<Manifest>, String>),
    Change(String, String, Option<bool>),
    PickLogin(u64, String, [u8; 32]),
    Refreshed(Result<(), String>),
}

fn message(command: ExtensionCommand) -> Message {
    c(Command::Extension(command))
}

pub(super) fn picker_origin(
    registry: &Registry,
    host: &WebViewService,
    shown: &str,
) -> Option<String> {
    if !host.is_visible()
        || host.loading
        || host.mixed_content
        || host.native_error.is_some()
        || host.profile != enzui_webkit::web::WebProfile::shared()
        || !crate::webview_native::certificate_verified(host.tls.as_deref())
    {
        return None;
    }
    let origin = registry.plan().picker_origin(host.location.as_deref()?)?;
    (registry.plan().picker_origin(shown).as_ref() == Some(&origin)).then_some(origin)
}

impl Registry {
    pub(crate) fn for_view(
        &self,
        private: bool,
        profile: &enzui_webkit::web::WebProfile,
    ) -> Option<Arc<crate::extensions::Plan>> {
        (!private
            && *profile == enzui_webkit::web::WebProfile::shared()
            && self.plan().has_page_policy())
        .then(|| Arc::clone(self.plan()))
    }
}

impl App {
    pub(crate) fn settings_page_is_open(&self) -> bool {
        !self.popup_window
            && match self.browser.library {
                Some(page) => page == InternalPage::Settings,
                None => {
                    InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                        == Some(InternalPage::Settings)
                }
            }
    }

    pub(super) fn extension_file_chosen(&self, paths: Vec<std::path::PathBuf>) -> Task<Message> {
        if self.browser.private || paths.len() != 1 {
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || Manifest::read(&paths[0]).map(Arc::new))
                    .await
                    .map_err(|_| "Extension review was interrupted.".to_owned())?
            },
            |result| message(ExtensionCommand::Loaded(result)),
        )
    }

    pub(super) fn extension_command(&mut self, command: ExtensionCommand) -> Task<Message> {
        use ExtensionCommand::*;
        if self.browser.private {
            return Task::none();
        }
        match command {
            Store(req) => return self.start_store(Some(req)),
            CheckStore => return self.start_store(None),
            Checked(target, result) => {
                self.finish_store(target, result);
                return Task::none();
            }
            _ => {}
        }
        if let OpenStore = command {
            if self.popup_window {
                return Task::none();
            }
            self.browser.panel = Panel::None;
            self.browser.extension_popup.reset();
            self.new_tab(store::SITE.into());
            return Task::none();
        }
        if let Video(event) = command {
            return self.video_event(event);
        }
        if let Filter(epoch, search) = command {
            return self.search_tools(epoch, search);
        }
        if let Shortcut(target) = command {
            return self.open_pinned(target);
        }
        if let Recover(target) = command {
            return self.open_recovery(target);
        }
        if let ReviewResource {
            document,
            revision,
            tab,
            address,
            owner,
            tool,
            resource,
            serial,
        } = command
        {
            if !self
                .browser
                .extension_menu
                .claim(serial, &owner, tool, &resource)
            {
                return Task::none();
            }
            return self.review_resource(document, revision, tab, address, owner, tool, resource);
        }
        if let Popup(target, click) = command {
            return self.popup_gesture(target, click);
        }
        if let PickLogin(key, origin, stamp) = &command {
            let tab = &self.browser.saved.tabs[self.browser.saved.active];
            let allowed = !self.popup_window
                && tab.key == *key
                && tab.container.is_none()
                && self.browser.library.is_none()
                && self.browser.pdf.is_none()
                && self.browser.panel == Panel::None
                && picker_origin(
                    &self.browser.saved.extensions,
                    &self.webview.borrow(),
                    &tab.url,
                )
                .as_ref()
                    == Some(origin)
                && self.extension_login_form(origin).as_ref() == Some(stamp);
            return if allowed {
                self.credential_command(CredentialCommand::OpenSite)
            } else {
                self.browser.toasts.error(
                    "extension-picker",
                    "Choose a login field on a verified sign-in page.",
                );
                Task::none()
            };
        }
        if let Refreshed(result) = command {
            if result.is_err() {
                self.browser.toasts.error(
                    "extensions",
                    "A tab could not update extensions. Reload it to retry.",
                );
            }
            return Task::none();
        }
        if !self.settings_page_is_open() {
            return Task::none();
        }
        let installed = matches!(command, Install(_));
        let result = match command {
            CancelReview => {
                self.browser.extension_review = None;
                return Task::none();
            }
            Lookups(token, value) => {
                if let Some(review) = self
                    .browser
                    .extension_review
                    .as_mut()
                    .filter(|r| r.token == token && r.replaces.is_none())
                {
                    review.lookups = value && offers_lookups(&review.manifest);
                }
                return Task::none();
            }
            Install(token) => {
                let Some(review) = self
                    .browser
                    .extension_review
                    .as_ref()
                    .filter(|r| r.token == token)
                else {
                    return Task::none();
                };
                let update = review.replaces.is_some();
                let reset = review.reset;
                let lookups = review.lookups && !update;
                let id = review.manifest.id.clone();
                let name = review.manifest.name.clone();
                let saved = &mut self.browser.saved;
                let result = if saved.extensions.revision() != review.revision {
                    Err("Extensions changed. Review again.".into())
                } else if let Some(package) = &review.package {
                    saved
                        .extensions
                        .install_store(package, true, &saved.store_clock)
                        .map(|()| {
                            saved
                                .store_clock
                                .pending
                                .retain(|r| r.id != package.manifest.id);
                            if saved.store_clock.next == 0 {
                                saved.store_clock.next = store::now() + store::DAY;
                            }
                        })
                } else {
                    saved
                        .extensions
                        .install(&review.revision, (*review.manifest).clone())
                };
                self.browser.extension_review = None;
                let result = result.and_then(|()| {
                    if lookups {
                        saved.extensions.grant_lookups(&id)?;
                    }
                    Ok(())
                });
                result.map(|()| {
                    if !update {
                        format!("{name} is on. Find it under Extensions in the toolbar.")
                    } else if reset {
                        "Update installed. Earlier site rules were cleared.".to_owned()
                    } else {
                        "Update installed. Site rules and pins kept.".to_owned()
                    }
                })
            }
            RemoveGrant(rev, id, index) => self
                .browser
                .saved
                .extensions
                .edit(&rev, &id, crate::extensions::tools::Edit::Remove(index))
                .map(|()| "Site rule removed. Reload to clear earlier changes.".to_owned()),
            Choose => {
                self.browser.extension_review = None;
                if let Err(error) = self.browser.chooser.start(
                    (EXTENSION_TAG, enzui_webkit::page::PageRequestId::new(0)),
                    enzui_core::portal::backend::PortalOperation::OpenFile,
                    enzui_core::portal::chooser::ChooserOptions::new().title(crate::i18n::tr(
                        "browser-review-a-local-extension-package-json",
                    )),
                ) {
                    self.browser
                        .toasts
                        .error("extensions", format!("Cannot open file chooser: {error:?}"));
                }
                return Task::none();
            }
            Loaded(result) => {
                self.browser.extension_review = None;
                let registry = &self.browser.saved.extensions;
                match result.and_then(|m| {
                    let replaces = registry
                        .update_candidate(&m)?
                        .map(|old| format!("{} · v{}", old.name, old.version));
                    let revision = registry.revision().to_owned();
                    let token = format!("{}:{}", revision, m.digest());
                    Ok(InstallReview {
                        token,
                        revision,
                        package: None,
                        reset: false,
                        lookups: replaces.is_none() && offers_lookups(&m),
                        manifest: m,
                        replaces,
                    })
                }) {
                    Ok(review) => self.browser.extension_review = Some(review),
                    Err(error) => self.browser.toasts.error("extensions", error),
                }
                return Task::none();
            }
            Change(revision, id, enabled) => self
                .browser
                .saved
                .extensions
                .change(&revision, &id, enabled)
                .map(|()| "Extensions updated. Reload open pages to see all changes.".to_owned()),
            Store(_)
            | OpenStore
            | CheckStore
            | Checked(..)
            | Shortcut(..)
            | Video(_)
            | Filter(..)
            | Recover(..)
            | ReviewResource { .. }
            | Popup(..)
            | PickLogin(..)
            | Refreshed(_) => return Task::none(),
        };
        match result {
            Ok(notice) => {
                self.browser.extension_popup.reset();
                self.browser.extension_review = None;
                self.browser.save();
                self.browser.toasts.done(notice);
                if installed {
                    // Show the new entry and its switch, not the top of Settings.
                    return self.settings_command(super::settings_search::SettingsCommand::Reveal(
                        super::settings_search::Section::Extensions,
                    ));
                }
            }
            Err(error) => self.browser.toasts.error("extensions", error),
        }
        Task::none()
    }

    pub(crate) fn refresh_extensions(&mut self) {
        if self.browser.private {
            return;
        }
        self.refresh_extension_popup();
        self.browser.video_tools.invalidate();
        self.browser
            .video_tools
            .prune(&self.browser.saved.extensions);
        self.browser.extension_menu.begin();
        self.discard_prepared_tab();
        let mut tasks = Vec::new();
        for host in std::iter::once(&self.webview)
            .chain(self.browser.sleeping.iter().flatten().map(|tab| &tab.host))
        {
            let host = host.borrow();
            if host.profile != enzui_webkit::web::WebProfile::shared() {
                continue;
            }
            if let (Some(native), Some(view)) = (&host.native, host.live_view) {
                let (job, reply) = crate::native_jobs::Job::new();
                let action = BrowserAction::RefreshExtensions {
                    extensions: self.browser.saved.extensions.for_view(false, &host.profile),
                    job,
                };
                if native.browse(&host.router, view, action).is_ok() {
                    tasks.push(Task::perform(
                        crate::native_jobs::receive(reply),
                        |result| message(ExtensionCommand::Refreshed(result.map(|_| ()))),
                    ));
                } else {
                    self.browser.toasts.error(
                        "extensions",
                        "Reload the tab to apply the extension change.",
                    );
                }
            }
        }
        self.pending_tasks.extend(tasks);
        self.sync_video_tools();
    }

    pub(super) fn extension_settings(&self) -> Element<'_, Message> {
        use enzui_widgets::preferences_row::enz_preferences_row;
        use iced::widget::{column, text};
        let registry = &self.browser.saved.extensions;
        let mut rows = column![
            self.settings_row(
                crate::browser::settings_search::Section::Extensions,
                "Extension store",
                enz_preferences_row("Extension store")
                    .icon("puzzle")
                    .action("Browse store", c(Command::Visit(store::SITE.into())))
                    .into_element()
            ),
            self.settings_row(
                crate::browser::settings_search::Section::Extensions,
                "Local extensions",
                enz_preferences_row("Local extensions")
                    .id(iced::widget::Id::new("extensions-add"))
                    .icon("puzzle")
                    .action("Open package…", message(ExtensionCommand::Choose))
                    .into_element()
            ),
            text(crate::i18n::tr(
                "browser-new-extensions-start-off-check-the-sites-and-act"
            ))
            .size(13),
        ]
        .spacing(8);
        if self.browser.store_request.is_some() {
            return section(
                "Extensions",
                text(crate::i18n::tr(
                    "browser-verifying-the-signed-store-catalogue-and-package",
                )),
            );
        }
        if let Some(review) = &self.browser.extension_review {
            use enzui_widgets::button::{ButtonKind, ButtonSize, enz_button};
            let m = &review.manifest;
            if review.package.is_some() {
                rows = column![text(crate::i18n::tr("browser-review-store-extension")).size(20)]
                    .spacing(8);
            }
            rows = rows.push(settings_divider()).push(
                iced::widget::row![
                    m.icon_source().into_element(24.),
                    text(format!("{} · v{}", m.name, m.version))
                        .size(16)
                        .width(iced::Length::Fill)
                ]
                .align_y(iced::Alignment::Center)
                .spacing(10),
            );
            if let Some(package) = &review.package {
                let s = &package.source;
                let network = if s.network.is_empty() {
                    "None".to_owned()
                } else {
                    s.network.join(", ")
                };
                rows = rows
                    .push(text(format!("Publisher · {} · {}", s.publisher, m.id)))
                    .push(text(format!("Network destinations · {network}")).size(14));
                if cfg!(feature = "store-preview") {
                    rows = rows.push(
                        text(crate::i18n::tr("browser-preview-catalogue-test-key-only")).size(14),
                    );
                }
            } else {
                rows = rows.push(text(format!("{} · unsigned local file", m.id)).size(12));
            }
            if let Some(old) = &review.replaces {
                let policy = if review.reset {
                    "Permissions or publisher details changed. Installing clears its saved site rules."
                } else {
                    "Permissions are unchanged. Existing settings and enabled status stay in place."
                };
                rows = rows.push(text(format!("Replaces {old}. {policy}")).size(13));
            }
            if review.reset
                && let Some(old) = registry.entries().iter().find(|e| e.manifest.id == m.id)
            {
                rows = rows.push(text(crate::i18n::tr("browser-current-access")).size(15));
                if let Some(source) = &old.store {
                    rows = rows.push(text(format!("Publisher · {}", source.publisher)).size(13));
                    if !source.network.is_empty() {
                        rows = rows.push(
                            text(format!(
                                "Network destinations · {}",
                                source.network.join(", ")
                            ))
                            .size(13),
                        );
                    }
                }
                for line in old.manifest.review() {
                    rows = rows.push(text(line).size(13));
                }
                rows = rows.push(text(crate::i18n::tr("browser-requested-access")).size(15));
            }
            for line in m.review() {
                rows = rows.push(
                    text(line)
                        .size(13)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
            let digest = m.digest();
            rows = rows.push(
                text(format!(
                    "Snapshot SHA-256 · {}…",
                    digest.get(..16).expect("SHA-256 prefix")
                ))
                .size(12),
            );
            if review.replaces.is_none() && offers_lookups(m) {
                let token = review.token.clone();
                rows = rows.push(
                    enz_preferences_row("Show segment markers on YouTube")
                        .id(iced::widget::Id::new("extension-review-lookups"))
                        .icon("skip-forward")
                        .subtitle("Marks sponsor segments and offers Skip. Sends a short hash prefix of each video ID to sponsor.ajay.app, never your account or cookies. Change it later in the tool's More menu.")
                        .switch(review.lookups, move |value| {
                            message(ExtensionCommand::Lookups(token.clone(), value))
                        })
                        .into_element(),
                );
            }
            rows = rows.push(
                enz_button(
                    if review.replaces.is_some() {
                        "Install update"
                    } else {
                        "Add extension"
                    },
                    message(ExtensionCommand::Install(review.token.clone())),
                )
                .kind(ButtonKind::Accent)
                .size(ButtonSize::Lg)
                .width(iced::Length::Fill)
                .id(iced::widget::Id::new("extension-confirm-install"))
                .into_element(),
            );
            rows = rows.push(
                enz_button(
                    crate::i18n::tr("browser-cancel"),
                    message(ExtensionCommand::CancelReview),
                )
                .kind(ButtonKind::Quiet)
                .id(iced::widget::Id::new("extension-cancel-install"))
                .into_element(),
            );
            return section("Extensions", rows);
        }
        if registry.is_empty() {
            rows = rows.push(
                self.settings_row(
                    crate::browser::settings_search::Section::Extensions,
                    "Installed extensions",
                    text(crate::i18n::tr(
                        "browser-no-extensions-installed-choose-a-local-package-t",
                    ))
                    .size(13)
                    .into(),
                ),
            );
        } else {
            rows = rows.push(
                self.settings_row(
                    crate::browser::settings_search::Section::Extensions,
                    "Installed extensions",
                    text(crate::i18n::tr("browser-installed-extensions"))
                        .size(14)
                        .into(),
                ),
            );
        }
        for entry in registry.entries() {
            let manifest = &entry.manifest;
            let revision = registry.revision().to_owned();
            let id = manifest.id.clone();
            let remove = ExtensionCommand::Change(revision.clone(), id.clone(), None);
            rows = rows.push(settings_divider()).push(
                iced::widget::row![
                    manifest.icon_source().into_element(20.),
                    self.settings_row(
                        crate::browser::settings_search::Section::Extensions,
                        &manifest.name,
                        enz_preferences_row(manifest.name.clone())
                            .id(iced::widget::Id::from(format!("extensions-toggle-{id}")))
                            .subtitle(format!("{} · v{}", manifest.id, manifest.version))
                            .switch(entry.enabled, move |enabled| {
                                message(ExtensionCommand::Change(
                                    revision.clone(),
                                    id.clone(),
                                    Some(enabled),
                                ))
                            })
                            .into_element()
                    )
                ]
                .align_y(iced::Alignment::Center)
                .spacing(6),
            );
            if let Some(source) = &entry.store {
                rows = rows.push(text(format!("Publisher · {}", source.publisher)).size(13));
                if !source.allowed() {
                    rows = rows.push(
                        text(crate::i18n::tr(
                            "browser-disabled-by-the-store-or-unavailable-in-this-bui",
                        ))
                        .size(13),
                    );
                } else if let Some(req) = self
                    .browser
                    .saved
                    .store_clock
                    .pending
                    .iter()
                    .find(|r| r.id == manifest.id)
                {
                    rows = rows.push(
                        enz_preferences_row(format!("Review update to {}", req.version))
                            .action(
                                "Review changes",
                                message(ExtensionCommand::Store(req.clone())),
                            )
                            .into_element(),
                    );
                }
            }
            for line in manifest.review() {
                rows = rows.push(
                    text(line)
                        .size(13)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
            for (i, grant) in entry.grants.iter().enumerate() {
                rows = rows.push(
                    enz_preferences_row(grant.origin.clone())
                        .subtitle(format!(
                            "{} · {}",
                            grant.rule.title(),
                            if grant.enabled { "automatic" } else { "paused" }
                        ))
                        .action(
                            "Forget",
                            message(ExtensionCommand::RemoveGrant(
                                registry.revision().into(),
                                manifest.id.clone(),
                                i,
                            )),
                        )
                        .into_element(),
                );
            }
            rows = rows.push(
                enzui_widgets::button::enz_button(
                    crate::i18n::tr("browser-remove"),
                    message(remove),
                )
                .id(iced::widget::Id::from(format!(
                    "extensions-remove-{}",
                    manifest.id
                )))
                .icon("trash-2")
                .kind(enzui_widgets::button::ButtonKind::Quiet)
                .size(enzui_widgets::button::ButtonSize::Md)
                .into_element(),
            );
        }
        section("Extensions", rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use enzui_webkit::web::WebProfile;

    const QUIET: &[u8] = include_bytes!("../examples/extensions/quiet-wiki.json");
    const LOGIN: &[u8] = include_bytes!("../examples/extensions/login-shortcut.json");

    fn install(app: &mut App, bytes: &[u8]) {
        let addon = Manifest::parse(bytes).expect("example");
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Loaded(Ok(Arc::new(
            addon,
        )))));
        if let Some(review) = &app.browser.extension_review {
            let _ = app.browser_command(Command::Extension(ExtensionCommand::Install(
                review.token.clone(),
            )));
        }
    }

    fn change(app: &mut App, id: &str, value: Option<bool>) {
        let revision = app.browser.saved.extensions.revision().to_owned();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Change(
            revision,
            id.into(),
            value,
        )));
    }

    #[test]
    fn settings_panel_allows_enabling_installed_extensions() {
        let mut app = browser_tests::app();
        let _ = app.browser_command(Command::Panel(Panel::Settings));
        assert!(app.browser.library.is_none());
        install(&mut app, QUIET);
        assert!(app.browser.saved.extensions.entries()[0].enabled);
        change(&mut app, "quiet-wiki", Some(false));
        assert!(!app.browser.saved.extensions.entries()[0].enabled);
        change(&mut app, "quiet-wiki", Some(true));
        assert!(app.browser.saved.extensions.entries()[0].enabled);
    }

    fn review_segments(app: &mut App, lookups: bool) {
        let addon = Manifest::parse(crate::extensions::tools::DEV_FIXTURES[1]).expect("fixture");
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Loaded(Ok(Arc::new(
            addon,
        )))));
        let token = app
            .browser
            .extension_review
            .as_ref()
            .expect("review")
            .token
            .clone();
        assert!(
            app.browser
                .extension_review
                .as_ref()
                .is_some_and(|r| r.lookups)
        );
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Lookups(
            token.clone(),
            lookups,
        )));
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Install(token)));
    }

    #[test]
    fn segment_markers_follow_the_install_review_switch() {
        use crate::extensions::tools::{Inline, Rule};
        let mut app = browser_tests::app();
        let _ = app.browser_command(Command::Panel(Panel::Settings));
        review_segments(&mut app, true);
        let entry = &app.browser.saved.extensions.entries()[0];
        assert!(entry.enabled);
        assert_eq!(
            app.browser.settings_search.revealed_section(),
            Some(super::settings_search::Section::Extensions)
        );
        let mut origins: Vec<_> = entry
            .grants
            .iter()
            .filter(|g| g.enabled && g.rule == Rule::Inline(Inline::Ask))
            .map(|g| g.origin.as_str())
            .collect();
        origins.sort_unstable();
        assert_eq!(
            origins,
            [
                "https://m.youtube.com",
                "https://www.youtube.com",
                "https://youtube.com"
            ]
        );
        assert!(
            app.browser
                .saved
                .extensions
                .plan()
                .tools
                .contains_key(&crate::extensions::tools::world("segment-skip"))
        );

        let mut app = browser_tests::app();
        let _ = app.browser_command(Command::Panel(Panel::Settings));
        review_segments(&mut app, false);
        let entry = &app.browser.saved.extensions.entries()[0];
        assert!(
            entry.enabled && entry.grants.is_empty(),
            "no lookups without consent"
        );
    }

    #[test]
    fn launch_argument_reveals_the_requested_settings_section() {
        use super::settings_search::Section;
        for args in [
            vec!["browser".into(), "enzim://settings/passwords".into()],
            vec![
                "browser".into(),
                "--browser".into(),
                "enzim://settings/passwords".into(),
            ],
        ] {
            let mut app = browser_tests::app();
            app.open_launch_urls(crate::browser_profile::launch_urls(&args));
            let _ = app.launch_navigation();
            assert!(app.settings_page_is_open());
            assert_eq!(
                app.browser.settings_search.revealed_section(),
                Some(Section::Passwords)
            );
        }
    }

    #[test]
    fn manage_extensions_opens_settings_at_the_extensions_section() {
        use super::settings_search::{Section, SettingsCommand};
        let mut app = browser_tests::app();
        app.browser.saved.tabs[0].url = "https://example.org/".into();
        let _ = app.browser_command(popup::manage_command());
        assert!(app.settings_page_is_open());
        assert_eq!(
            app.browser.settings_search.revealed_section(),
            Some(Section::Extensions)
        );
        let _ = app.browser_command(Command::Settings(SettingsCommand::Query("google".into())));
        assert_eq!(app.browser.settings_search.revealed_section(), None);
        let _ = app.browser_command(Command::Settings(SettingsCommand::Submit));
        assert_eq!(
            app.browser.settings_search.revealed_section(),
            Some(Section::Browsing)
        );
        assert!(app.browser.settings_search.query.is_empty());
        app.submit_browser_action(crate::webview_native::BrowserAction::Navigate(
            "enzim://settings/passwords".into(),
        ));
        assert_eq!(
            app.browser.saved.tabs[app.browser.saved.active].url,
            "enzim://settings"
        );
        assert_eq!(
            app.browser.settings_search.revealed_section(),
            Some(Section::Passwords)
        );
    }

    #[test]
    fn popups_and_library_overlays_cannot_grant_or_revoke() {
        for covered in [false, true] {
            let mut app = browser_tests::app();
            let _ = app.browser_command(Command::Panel(Panel::Settings));
            if covered {
                app.browser.library = Some(InternalPage::Bookmarks);
            } else {
                app.popup_window = true;
            }
            assert!(!app.settings_page_is_open());
            install(&mut app, QUIET);
            assert!(app.browser.saved.extensions.is_empty());
            app.browser.library = None;
            app.popup_window = false;
            install(&mut app, QUIET);
            assert_eq!(app.browser.saved.extensions.entries().len(), 1);
            if covered {
                app.browser.library = Some(InternalPage::Bookmarks);
            } else {
                app.popup_window = true;
            }
            change(&mut app, "quiet-wiki", Some(false));
            assert!(app.browser.saved.extensions.entries()[0].enabled);
            change(&mut app, "quiet-wiki", None);
            assert_eq!(app.browser.saved.extensions.entries().len(), 1);
        }
    }

    #[test]
    fn only_settings_in_regular_windows_can_grant_and_revoke() {
        let mut app = browser_tests::app();
        install(&mut app, QUIET);
        assert!(app.browser.saved.extensions.is_empty());
        let _ = app.browser_command(Command::Panel(Panel::Settings));
        app.browser.private = true;
        install(&mut app, QUIET);
        assert!(app.browser.saved.extensions.is_empty());
        app.browser.private = false;
        install(&mut app, QUIET);
        assert_eq!(app.browser.saved.extensions.entries().len(), 1);
        assert!(app.browser.saved.extensions.entries()[0].enabled);
        let state: Saved =
            serde_json::from_slice(&serde_json::to_vec(&app.browser.saved).expect("save"))
                .expect("restore");
        let registry = state.extensions;
        assert!(registry.for_view(false, &WebProfile::shared()).is_some());
        assert!(registry.for_view(true, &WebProfile::shared()).is_none());
        assert!(registry.for_view(false, &WebProfile::ephemeral()).is_none());
        assert!(
            registry
                .for_view(false, &WebProfile::persistent("container"))
                .is_none()
        );
        change(&mut app, "quiet-wiki", Some(false));
        assert!(app.browser.saved.extensions.plan().network.is_none());
        change(&mut app, "quiet-wiki", None);
        assert!(app.browser.saved.extensions.is_empty());
        assert!(
            serde_json::to_value(&app.browser.saved)
                .expect("legacy")
                .get("extensions")
                .is_none()
        );
    }

    fn login_app() -> App {
        let mut app = browser_tests::app();
        app.browser_mode = true;
        app.browser.library = Some(InternalPage::Settings);
        install(&mut app, LOGIN);
        change(&mut app, "login-shortcut", Some(true));
        app.browser.library = None;
        app.browser.credentials.settings = crate::credentials::Settings::enabled_defaults();
        app.browser.saved.tabs[0].url = "https://github.com/login".into();
        app.webview.borrow_mut().location = Some("https://github.com/login".into());
        app.webview.borrow_mut().tls = Some(crate::webview_native::CERTIFICATE_VERIFIED.into());
        app
    }

    fn form(app: &mut App) {
        report_form(app, "1", "https://github.com");
    }

    fn report_form(app: &mut App, target: &str, action: &str) {
        app.credential_bridge_message(enzui_security::secret::SecretText::new(serde_json::json!({
            "kind":"ready","document":"0123456789abcdef0123456789abcdef",
            "origin":"https://github.com","target":target,"action":action,"password":true,"otp":false
        }).to_string()));
    }

    fn click(app: &mut App, key: u64, site: &str) {
        let stamp = app.extension_login_form(site).unwrap_or_default();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::PickLogin(
            key,
            site.into(),
            stamp,
        )));
    }

    #[test]
    fn editable_context_menu_offers_the_picker_only_for_a_matching_login_document() {
        use enzui_core::context_menu::MenuMove;
        use enzui_webkit::page::{ContextTarget, PageEvent};
        use enzui_widgets::context_menu_host::ContextMenuEvent;
        fn last_entry(app: &mut App, editable: bool) -> Command {
            app.webview
                .borrow_mut()
                .page_events
                .push(PageEvent::ContextMenu(ContextTarget {
                    editable,
                    ..ContextTarget::default()
                }));
            app.sync_browser_metadata();
            assert!(app.browser.context.is_open());
            let _ =
                app.browser_command(Command::Context(ContextMenuEvent::Navigate(MenuMove::Last)));
            let highlighted = app
                .browser
                .context
                .highlighted()
                .expect("last command")
                .clone();
            app.browser.context.close();
            highlighted
        }
        let mut app = login_app();
        assert!(!matches!(last_entry(&mut app, true), Command::Extension(_)));
        form(&mut app);
        assert!(!matches!(
            last_entry(&mut app, false),
            Command::Extension(_)
        ));
        let selected = last_entry(&mut app, true);
        assert!(matches!(
            selected,
            Command::Extension(ExtensionCommand::PickLogin(..))
        ));
        assert_eq!(app.browser.panel, Panel::None);
        let _ = app.browser_command(selected);
        assert_eq!(app.browser.panel, Panel::Passwords);
    }

    #[test]
    fn picker_is_a_user_gesture_not_a_password_api() {
        let mut app = login_app();
        let key = app.browser.saved.tabs[0].key;
        let origin = "https://github.com";
        click(&mut app, key, origin);
        assert_eq!(app.browser.panel, Panel::None, "no login form");
        form(&mut app);
        assert!(app.extension_login_form(origin).is_some());
        assert_eq!(app.browser.panel, Panel::None, "no automatic popup");
        click(&mut app, key + 1, origin);
        click(&mut app, key, "https://gitlab.com");
        assert_eq!(app.browser.panel, Panel::None, "stale tab or origin");
        click(&mut app, key, origin);
        assert_eq!(
            app.browser.panel,
            Panel::Passwords,
            "uses existing browser picker"
        );
    }

    #[test]
    fn picker_rechecks_every_authority_at_click_time() {
        type Change = fn(&mut App);
        let changes: &[(&str, Change)] = &[
            ("target changed", |a| {
                report_form(a, "2", "https://github.com");
            }),
            ("cross-origin action", |a| {
                report_form(a, "1", "https://other.example");
            }),
            ("private", |a| a.browser.private = true),
            ("container", |a| a.browser.saved.tabs[0].container = Some(5)),
            ("unverified", |a| a.webview.borrow_mut().tls = None),
            ("mixed content", |a| {
                a.webview.borrow_mut().mixed_content = true;
            }),
            ("loading", |a| a.webview.borrow_mut().loading = true),
            ("hidden", |a| a.webview.borrow_mut().hide_view()),
            ("failed", |a| {
                a.webview.borrow_mut().native_error = Some("error".into());
            }),
            ("shown-site change", |a| {
                a.browser.saved.tabs[0].url = "https://gitlab.com/".into();
            }),
            ("native-site change", |a| {
                a.webview.borrow_mut().location = Some("https://other.example/".into());
            }),
            ("manager off", |a| {
                a.browser.credentials.settings.enabled = false;
            }),
            ("autofill off", |a| {
                a.browser.credentials.settings.autofill = false;
            }),
            ("extension revoked", |a| {
                a.browser.saved.extensions = Registry::default();
            }),
        ];
        for (case, alter) in changes {
            let mut app = login_app();
            let key = app.browser.saved.tabs[0].key;
            form(&mut app);
            let stamp = app
                .extension_login_form("https://github.com")
                .expect("valid fixture");
            alter(&mut app);
            let _ = app.browser_command(Command::Extension(ExtensionCommand::PickLogin(
                key,
                "https://github.com".into(),
                stamp,
            )));
            assert_eq!(app.browser.panel, Panel::None, "must reject {case}");
        }
    }
}
