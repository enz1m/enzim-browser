use std::cell::RefCell;

use enzui_theme::EnzTheme;
use iced::{Element, Subscription, Task};

use crate::{Message, webview, webview_native};

pub(crate) struct App {
    pub(crate) welcome: Option<crate::welcome::State>,
    pub(crate) window_id: Option<iced::window::Id>,
    pub(crate) window_scale: Option<f32>,
    /// A window to open: whether it is private, and the address it opens on.
    pub(crate) new_window: Option<(bool, Option<String>, Option<u64>)>,
    /// A tab to open a window around, with its page as it is.
    pub(crate) moved_out: Option<crate::browser::tab_move::MovedTab>,
    /// A window a page opened as a popup, to open as a small window of its own.
    pub(crate) popup_out: Option<crate::browser::popups::PopupWindow>,
    /// What a web app asks the other windows for.
    pub(crate) web_app_out: Vec<crate::browser::web_apps_ui::Out>,
    /// This window is a popup a page opened: no tabs, and the address only shown.
    pub(crate) popup_window: bool,
    /// The first window of a temporary sign-in: a popup window without an
    /// opener, which its page cannot close.
    pub(crate) sign_in_root: bool,
    /// The assistant's panel; its chat exists once the panel first opened.
    pub(crate) assistant: crate::assistant::Panel,
    pub(crate) allow_quiet: bool,
    #[cfg(feature = "benchmark")]
    pub(crate) input_sync_fast: bool,
    pub(crate) webview: RefCell<webview::WebViewService>,
    pub(crate) theme: enzui_core::theme_file::integration::ThemeIntegration,
    pub(crate) pending_tasks: Vec<Task<Message>>,
    pub(crate) local_files: crate::desktop_files::Sources,
    pub(crate) pending_pdf: Option<std::path::PathBuf>,
    pub(crate) browser: crate::browser::Browser,
    pub(crate) download_activity: crate::download_activity::DownloadActivity,
    pub(crate) renderer_ready: bool,
    pub(crate) web_system_font_ready: bool,
    pub(crate) web_system_font: Option<String>,
    pub(crate) pending_native_open: bool,
    /// Pages reopened for one navigation after their worker stopped; a page
    /// that keeps stopping is reported instead of reopened again.
    pub(crate) stopped_page_reopens: u8,
    pub(crate) prepared_new_tab: Option<crate::prepared_tab::PreparedTab>,
    pub(crate) prepared_new_tab_due: Option<std::time::Instant>,
    pub(crate) address_preparation_until: Option<std::time::Instant>,
    pub(crate) browser_mode: bool,
    pub(crate) address: String,
    pub(crate) address_dirty: bool,
    pub(crate) last_location: Option<String>,
    pub(crate) native_dispatch_publication: std::cell::Cell<bool>,
    pub(crate) pending_native_traversal: std::cell::Cell<Option<enzui_core::focus::Traversal>>,
    pub(crate) pending_navigation: Option<crate::webview_native::BrowserAction>,
}

/// Copies a document the portal lends, so that its tab still opens when the
/// session is restored after the grant has ended.
pub(crate) fn keep_lent_document(uri: &str, active_urls: Vec<String>) {
    let Some(path) = crate::desktop_files::file_path(uri) else {
        return;
    };
    if !crate::local_copies::lent(&path) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("local-document-copy".into())
        .spawn(move || {
            if let Err(error) =
                crate::local_copies::keep(&crate::local_copies::root(), &path, &active_urls)
            {
                eprintln!("Browser could not keep an opened document: {error}");
            }
        });
}

impl App {
    pub(crate) fn set_window_scale(&mut self, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 || self.window_scale == Some(scale) {
            return;
        }
        self.window_scale = Some(scale);
    }

    pub(crate) fn new(theme: EnzTheme) -> Self {
        Self::with_browser(theme, crate::browser::Browser::load())
    }
    pub(crate) fn with_browser(theme: EnzTheme, browser: crate::browser::Browser) -> Self {
        let web_system_font = crate::web_fonts::cached();
        Self {
            welcome: None,
            window_id: None,
            window_scale: None,
            new_window: None,
            moved_out: None,
            popup_out: None,
            web_app_out: Vec::new(),
            popup_window: false,
            sign_in_root: false,
            assistant: crate::assistant::Panel::default(),
            allow_quiet: true,
            #[cfg(feature = "benchmark")]
            input_sync_fast: std::env::var_os("ENZIM_BENCH_INPUT_SYNC_FULL").is_none(),
            webview: RefCell::new(webview::WebViewService::new()),
            theme: enzui_core::theme_file::integration::ThemeIntegration::unmanaged_compiled_theme(
                theme,
            )
            .0,
            browser,
            download_activity: crate::download_activity::DownloadActivity::default(),
            pending_tasks: Vec::new(),
            pending_pdf: None,
            local_files: crate::desktop_files::Sources::default(),
            renderer_ready: false,
            web_system_font_ready: web_system_font.is_some(),
            web_system_font: web_system_font.flatten(),
            pending_native_open: false,
            stopped_page_reopens: 0,
            prepared_new_tab: None,
            prepared_new_tab_due: None,
            address_preparation_until: None,
            browser_mode: false,
            address: "https://en.wikipedia.org/wiki/Rust_(programming_language)".into(),
            pending_navigation: None,
            native_dispatch_publication: std::cell::Cell::new(false),
            pending_native_traversal: std::cell::Cell::new(None),
            address_dirty: false,
            last_location: None,
        }
    }

    pub(crate) fn boot() -> (Self, Task<Message>) {
        let (theme, theme_task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
        let mut app = Self::new(theme.theme().clone());
        app.theme = theme;
        app.browser_mode = true;
        app.address
            .clone_from(&app.browser.saved.tabs[app.browser.saved.active].url);
        if let Some(address) = crate::sign_in_window::address() {
            app.become_sign_in_window(address);
            app.publish_look();
            app.appearance_own_read();
            let corners = app.appearance_corners();
            return (
                app,
                Task::batch([
                    theme_task.map(Message::Theme),
                    Task::done(Message::BrowserGo),
                    corners,
                ]),
            );
        }
        let args = std::env::args().collect::<Vec<_>>();
        app.claim_session(&args);
        app.start(&args, theme_task.map(Message::Theme))
    }

    /// The saved session, for `args` or on its own.
    pub(crate) fn boot_session(args: &[String]) -> (Self, Task<Message>) {
        let (theme, theme_task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
        let mut app = Self::with_browser(
            theme.theme().clone(),
            crate::browser::Browser::load_with_privacy(false),
        );
        app.theme = theme;
        app.browser_mode = true;
        app.address
            .clone_from(&app.browser.saved.tabs[app.browser.saved.active].url);
        app.claim_session(args);
        app.start(args, theme_task.map(Message::Theme))
    }

    /// Makes this the first window of the saved session, whose tabs it loaded.
    /// A new window is one more, next to those of the session.
    fn claim_session(&mut self, args: &[String]) {
        if self.browser.private {
            return;
        }
        let restore = self.browser.saved.startup == crate::startup::Mode::Restore;
        if restore && args.iter().any(|arg| arg == "--new-window") {
            return;
        }
        crate::browser::web_apps_ui::claim_window(self.browser.session_window);
        if !restore {
            crate::browser::web_apps_ui::forget_waiting_windows();
        } else if self
            .browser
            .saved
            .tabs
            .iter()
            .any(|tab| !tab.url.is_empty())
            && crate::startup::interrupted()
            && crate::browser_profile::launch_urls(args).is_empty()
        {
            self.browser.leave_tabs_unloaded();
            self.address.clear();
        }
    }

    fn start(self, args: &[String], theme_task: Task<Message>) -> (Self, Task<Message>) {
        let mut app = self;
        if args.iter().any(|a| a == "--new-window") {
            app.browser.library = None;
            app.browser.saved.tabs = vec![crate::browser::TabInfo {
                local_documents: Vec::new(),
                key: crate::browser::next_tab_key(),
                favicon: None,
                page_copy: None,
                url: String::new(),
                title: "New tab".into(),
                pinned: false,
                group: None,
                container: None,
            }];
            app.browser.saved.active = 0;
            app.browser.sleeping = vec![None];
            app.address.clear();
        }
        if !app.browser.private
            && !args.iter().any(|arg| arg == "--skip-welcome")
            && app.browser.saved.welcome_version == Some(0)
        {
            let look = app.appearance_choices();
            app.welcome = Some(crate::welcome::State::new(
                &app.browser.saved,
                &app.browser.credentials.settings,
                look,
            ));
        }
        app.open_launch_urls(crate::browser_profile::launch_urls(args));
        let nav = app.launch_navigation();
        let credentials = Task::done(Message::Chrome(crate::browser::Command::Credential(
            crate::browser::credentials_ui::CredentialCommand::Initialize,
        )));
        #[cfg(feature = "wpe")]
        if !cfg!(test)
            && !app.browser.private
            && app.welcome.is_none()
            && app.browser.library.is_none()
            && !app.address.is_empty()
            && crate::browser::InternalPage::from_url(&app.address).is_none()
        {
            let container = app.browser.saved.tabs[app.browser.saved.active].container;
            if let Ok(profile) = app.profile_for_container(container) {
                crate::webview_native::prewarm_launch_session(profile);
            }
        }
        app.publish_look();
        app.appearance_own_read();
        let corners = app.appearance_corners();
        (
            app,
            Task::batch([
                theme_task,
                nav,
                credentials,
                corners,
                Self::check_launcher(),
            ]),
        )
    }

    /// Makes this the window of a temporary sign-in that starts at `address`.
    pub(crate) fn become_sign_in_window(&mut self, address: &str) {
        self.popup_window = true;
        self.sign_in_root = true;
        self.browser.temporary_sign_in = true;
        self.browser.library = None;
        let tab = &mut self.browser.saved.tabs[0];
        tab.url = address.into();
        tab.title = crate::browser::site_name(address);
        self.address = address.into();
        // A program's own sign-in page on this computer is what was asked for.
        if let Some(origin) = crate::browser::local::loopback_origin(address) {
            self.browser.local_grants.push((None, origin));
        }
    }

    pub(crate) fn launch_navigation(&mut self) -> Task<Message> {
        if let Some(page) = self.browser.library {
            let section = crate::browser::settings_search::Section::from_url(&self.address);
            if self.welcome.is_none() || section.is_none() {
                self.address = page.url().into();
            }
            self.webview.borrow_mut().hide_view();
            self.refresh_library_menu();
            if !cfg!(test) {
                self.browser.save();
            }
            if self.welcome.is_none()
                && let Some(section) = section
            {
                return self.settings_command(
                    crate::browser::settings_search::SettingsCommand::Reveal(section),
                );
            }
        }
        if self.welcome.is_some() || self.browser.library.is_some() {
            Task::none()
        } else if self.address.is_empty() {
            crate::browser::focus("start-search")
        } else {
            Task::done(Message::BrowserGo)
        }
    }

    pub(crate) fn open_launch_urls(&mut self, urls: Vec<String>) {
        if let Some(welcome) = self.welcome.as_mut() {
            welcome.has_launch_urls |= !urls.is_empty();
        }
        for url in urls {
            if let Some(page) = crate::browser::InternalPage::from_url(&url) {
                self.browser.library = Some(page);
            } else {
                if !self.browser.private {
                    keep_lent_document(&url, self.browser.local_copy_urls());
                }
                crate::startup::open_launch(&mut self.browser.saved, &url);
                self.browser
                    .sleeping
                    .resize_with(self.browser.saved.tabs.len(), || None);
                self.browser.library = None;
            }
            self.address = url;
        }
    }

    pub(crate) fn theme(&self) -> iced::Theme {
        self.look_iced()
    }

    pub(crate) fn subscription(&self) -> Subscription<Message> {
        let shortcuts = if self.browser_mode {
            iced::event::listen_with(|event, status, window| {
                if status == iced::event::Status::Ignored
                    && let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key,
                        modifiers,
                        ..
                    }) = &event
                    && !modifiers.alt()
                    && !modifiers.control()
                {
                    let action = match key.as_ref() {
                        iced::keyboard::Key::Named(
                            iced::keyboard::key::Named::PageDown
                            | iced::keyboard::key::Named::ArrowRight,
                        ) => Some(crate::browser_pdf::PdfCommand::Step(1)),
                        iced::keyboard::Key::Named(
                            iced::keyboard::key::Named::PageUp
                            | iced::keyboard::key::Named::ArrowLeft,
                        ) => Some(crate::browser_pdf::PdfCommand::Step(-1)),
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Home) => {
                            Some(crate::browser_pdf::PdfCommand::First)
                        }
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::End) => {
                            Some(crate::browser_pdf::PdfCommand::Last)
                        }
                        _ => None,
                    };
                    if let Some(action) = action {
                        return Some((
                            window,
                            Message::Chrome(crate::browser::Command::Pdf(action)),
                        ));
                    }
                    use crate::browser::prompts::PromptCommand as P;
                    let list = match key.as_ref() {
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                            Some(P::ListMove(1))
                        }
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                            Some(P::ListMove(-1))
                        }
                        iced::keyboard::Key::Character(text) => {
                            let mut letters = text.chars();
                            letters
                                .next()
                                .filter(|_| letters.next().is_none())
                                .map(P::ListType)
                        }
                        _ => None,
                    };
                    if let Some(list) = list {
                        return Some((
                            window,
                            Message::Chrome(crate::browser::Command::Prompt(list)),
                        ));
                    }
                }

                browser_shortcut(event).map(|message| (window, message))
            })
            .with((
                self.window_id,
                self.browser.chooser.is_fallback_open(),
                // Anchored popovers route Escape inside the overlay.
                // The global shortcut must not dispatch a second copy.
                matches!(
                    self.browser.panel,
                    crate::browser::Panel::Extensions | crate::browser::Panel::PermissionQuestion
                ) || (self.browser.panel == crate::browser::Panel::Theme
                    && matches!(
                        self.effective_tab_layout(),
                        Some(crate::browser::Layout::Sidebar | crate::browser::Layout::Icons)
                    ))
                    || self.browser.container_menu_state.is_open()
                    || self.browser.menu_state.is_open()
                    || self.browser.zoom_menu_state.is_open()
                    || self.browser.credentials.inline_open(),
                self.browser.address_suggestions_open,
                self.welcome.is_some(),
                self.browser.options.is_some(),
                // Typing on the Settings page starts a settings search.
                self.browser.panel == crate::browser::Panel::None && self.settings_page_is_open(),
            ))
            .filter_map(
                |(
                    (target, modal, menu, address_suggestions, welcome, list, typing),
                    (window, message),
                )| {
                    (target == Some(window)
                        && (list
                            || (typing
                                && matches!(
                                    message,
                                    Message::Chrome(crate::browser::Command::Prompt(
                                        crate::browser::prompts::PromptCommand::ListType(_)
                                    ))
                                ))
                            || !matches!(
                                message,
                                Message::Chrome(crate::browser::Command::Prompt(
                                    crate::browser::prompts::PromptCommand::ListMove(_)
                                        | crate::browser::prompts::PromptCommand::ListType(_)
                                ))
                            ))
                        && (!welcome
                            || matches!(
                                message,
                                Message::Chrome(crate::browser::Command::Viewport(_))
                            ))
                        && !((menu || address_suggestions)
                            && matches!(message, Message::Chrome(crate::browser::Command::Escape)))
                        && (!modal
                            || matches!(
                                message,
                                Message::Chrome(
                                    crate::browser::Command::Viewport(_)
                                        | crate::browser::Command::Pointer(_)
                                )
                            )))
                    .then_some(message)
                },
            )
        } else {
            Subscription::none()
        };
        let sound = if self.browser_mode && self.sound_animates() {
            iced::time::every(crate::browser::sound::BEAT)
                .map(|_| Message::Chrome(crate::browser::Command::SoundBeat))
        } else {
            Subscription::none()
        };
        let maintenance = if self.browser.maintenance.is_empty() {
            Subscription::none()
        } else {
            iced::time::every(std::time::Duration::from_millis(200))
                .map(|_| Message::Chrome(crate::browser::Command::MaintenancePoll))
        };
        let autoscroll = if self.browser.input.anchor.is_some() {
            Subscription::batch([
                iced::time::every(std::time::Duration::from_millis(16)).map(|time| {
                    Message::Chrome(crate::browser::Command::Input(
                        crate::browser_input::InputCommand::Tick(time),
                    ))
                }),
                iced::event::listen_with(|event, _, _| {
                    let command = match event {
                        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(button)) => {
                            crate::browser_input::InputCommand::Click(button)
                        }
                        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { .. })
                        | iced::Event::Window(iced::window::Event::Unfocused) => {
                            crate::browser_input::InputCommand::Cancel
                        }
                        _ => return None,
                    };
                    Some(Message::Chrome(crate::browser::Command::Input(command)))
                }),
            ])
        } else {
            Subscription::none()
        };
        let devtools_resize = if self.browser.devtools.resizing {
            iced::event::listen_with(|event, _, window| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                ))
                | iced::Event::Window(iced::window::Event::Unfocused) => Some((
                    window,
                    Message::Chrome(crate::browser::Command::Dev(
                        crate::browser::devtools::DevCommand::ResizeEnd,
                    )),
                )),
                _ => None,
            })
            .with(self.window_id)
            .filter_map(|(target, (window, message))| (target == Some(window)).then_some(message))
        } else {
            Subscription::none()
        };
        let web_font = if self.web_system_font_ready {
            Subscription::none()
        } else {
            Subscription::run(crate::web_fonts::read_once)
                .with(self.window_id)
                .map(|(_, font)| Message::WebSystemFont(font))
        };
        let credentials = if self.browser.credentials.settings.enabled
            || self.browser.credentials.service.is_some()
        {
            Subscription::batch([
                self.browser.credentials.subscription(
                    self.browser.library == Some(crate::browser::InternalPage::Passwords)
                        || crate::browser::InternalPage::from_url(
                            &self.browser.saved.tabs[self.browser.saved.active].url,
                        ) == Some(crate::browser::InternalPage::Passwords),
                    self.welcome.is_none()
                        && (!self.browser.private
                            || self.browser.credentials.settings.private_fill),
                ),
                enzui_core::portal::session_monitor::subscription().map(|event| {
                    Message::Chrome(crate::browser::Command::Credential(
                        crate::browser::credentials_ui::CredentialCommand::Session(event),
                    ))
                }),
            ])
        } else {
            Subscription::none()
        };
        Subscription::batch([
            shortcuts,
            self.welcome_subscription(),
            credentials,
            self.browser.desktop_notifications.subscription(),
            self.browser
                .toasts
                .subscription()
                .map(|event| Message::Chrome(crate::browser::Command::Toast(event))),
            devtools_resize,
            self.assistant_subscription(),
            autoscroll,
            maintenance,
            sound,
            self.theme.subscription().map(Message::Theme),
            web_font,
            self.browser
                .chooser
                .subscription()
                .map(|_| Message::Chrome(crate::browser::Command::ChooserWake)),
        ])
    }

    pub(crate) fn title(&self) -> String {
        if let Some(window) = &self.browser.web_app {
            let service = self.webview.borrow();
            return match service.dom_report.as_deref() {
                Some(title) if !title.is_empty() => title.to_owned(),
                _ => window.app.name.clone(),
            };
        }
        if self.browser_mode {
            let mut suffix = if self.browser.private {
                "enzim Browser (Private)".to_owned()
            } else {
                "enzim Browser".to_owned()
            };
            if crate::browser_profile::name() != "Default" {
                suffix.push_str(" · ");
                suffix.push_str(crate::browser_profile::name());
            }
            if let Some(page) = self.browser.library {
                return format!("{} - {suffix}", page.title());
            }
            if let Some(pdf) = &self.browser.pdf {
                return format!(
                    "{} - {suffix}",
                    pdf.path.file_name().unwrap_or_default().to_string_lossy()
                );
            }
            if let Some(page) = crate::browser::InternalPage::from_url(
                &self.browser.saved.tabs[self.browser.saved.active].url,
            ) {
                return format!("{} - {suffix}", page.title());
            }
            let service = self.webview.borrow();
            match service.dom_report.as_deref() {
                Some(title) if !title.is_empty() => format!("{title} - {suffix}"),
                _ => suffix,
            }
        } else {
            "enzUI web view probe".into()
        }
    }

    pub(crate) fn submit_browser_action(&mut self, action: crate::webview_native::BrowserAction) {
        // WebKit would reload the document it kept when the new load failed.
        let action = if matches!(action, crate::webview_native::BrowserAction::Reload)
            && self.webview.borrow().uncommitted_failure()
            && !self.address_dirty
        {
            crate::webview_native::BrowserAction::Navigate(self.address.clone())
        } else {
            action
        };
        let action = if let crate::webview_native::BrowserAction::Navigate(uri) = &action
            && uri.starts_with("file:")
        {
            self.close_library();
            let opened = self.local_files.open(uri);
            if opened.is_ok() && !self.browser.private {
                keep_lent_document(uri, self.browser.local_copy_urls());
            }
            match opened {
                Ok(crate::desktop_files::Opened::Pdf(path)) => {
                    let old = std::mem::replace(
                        &mut self.webview,
                        RefCell::new(webview::WebViewService::new()),
                    );
                    self.retain_download_host(old);
                    self.pending_navigation = None;
                    self.pending_native_open = false;
                    self.address =
                        crate::desktop_files::file_uri(&path).unwrap_or_else(|| uri.clone());
                    self.browser.saved.tabs[self.browser.saved.active]
                        .url
                        .clone_from(&self.address);
                    let task = self.open_pdf(path, None);
                    self.pending_tasks.push(task);
                    return;
                }
                Ok(crate::desktop_files::Opened::Web { uri, file_uri }) => {
                    self.address.clone_from(&file_uri);
                    self.browser.saved.tabs[self.browser.saved.active].url = file_uri;
                    crate::webview_native::BrowserAction::Navigate(uri)
                }
                Err(error) => {
                    self.pending_navigation = None;
                    self.pending_native_open = false;
                    let mut view = self.webview.borrow_mut();
                    view.uncover_page();
                    view.note_failure();
                    view.native_error =
                        Some(format!("{}: {error}", crate::desktop_files::OPEN_FAILED));
                    return;
                }
            }
        } else {
            action
        };
        if matches!(
            action,
            crate::webview_native::BrowserAction::Navigate(_)
                | crate::webview_native::BrowserAction::Fixture
        ) {
            self.close_library();
        }
        if matches!(
            action,
            crate::webview_native::BrowserAction::Navigate(_)
                | crate::webview_native::BrowserAction::Reload
                | crate::webview_native::BrowserAction::Back
                | crate::webview_native::BrowserAction::Forward
        ) {
            // A restored tab's first load visits its address again, as a
            // history step does.
            let key = self.browser.saved.tabs[self.browser.saved.active].key;
            let repeated = self.browser.restored_addresses.remove(&key).is_some_and(|saved| {
                matches!(&action, crate::webview_native::BrowserAction::Navigate(url) if same_origin(url, &saved))
            });
            {
                let mut webview = self.webview.borrow_mut();
                webview.cancel_pending_paste();
                webview.host_navigation = true;
                webview.history_navigation = repeated
                    || !matches!(action, crate::webview_native::BrowserAction::Navigate(_));
                if matches!(action, crate::webview_native::BrowserAction::Forward) {
                    webview.sign_in_answer = None;
                }
                webview.history_step = matches!(
                    action,
                    crate::webview_native::BrowserAction::Back
                        | crate::webview_native::BrowserAction::Forward
                );
                // The tab is going elsewhere: a refusal on the page it leaves
                // must not send it back there.
                webview.discard_destination_refusal();
            }
            self.browser.input.anchor = None;
            self.browser.input.hovered_link = None;
            let key = self.browser.saved.tabs[self.browser.saved.active].key;
            self.browser.pdf_requests.remove(&key);
            if self
                .browser
                .pdf_prefetch
                .as_ref()
                .is_some_and(|(owner, _)| *owner == key)
            {
                self.browser.pdf_prefetch = None;
            }
        }
        let action = if matches!(&action,crate::webview_native::BrowserAction::Navigate(url) if url=="enzim://qa"&&std::env::var_os("ENZIM_QA").is_some())
        {
            crate::webview_native::BrowserAction::Fixture
        } else {
            action
        };
        if let crate::webview_native::BrowserAction::Navigate(url) = &action
            && let Some(page) = crate::browser::InternalPage::from_url(url)
        {
            let section = crate::browser::settings_search::Section::from_url(url);
            self.show_internal_page(page);
            if let Some(section) = section {
                let task = self.settings_command(
                    crate::browser::settings_search::SettingsCommand::Reveal(section),
                );
                self.pending_tasks.push(task);
            }
            return;
        }
        // A reload would send a failed form again without asking.
        if matches!(
            action,
            crate::webview_native::BrowserAction::Reload
                | crate::webview_native::BrowserAction::ReloadFresh
        ) && self.webview.borrow().form_failed()
        {
            let task = self.return_to_page();
            self.pending_tasks.push(task);
            return;
        }
        if matches!(action, crate::webview_native::BrowserAction::Navigate(_)) {
            self.adopt_blank_prepared_tab();
        }
        let action = self.reopen_stopped_page(action);
        if self.webview.borrow().native.is_none()
            && !matches!(
                action,
                crate::webview_native::BrowserAction::Navigate(_)
                    | crate::webview_native::BrowserAction::ResumePopup(_)
                    | crate::webview_native::BrowserAction::Fixture
            )
        {
            match action {
                crate::webview_native::BrowserAction::Credential(fill) => {
                    fill.job.complete(Err("Open a web page first.".into()));
                }
                crate::webview_native::BrowserAction::Evaluate { job, .. }
                | crate::webview_native::BrowserAction::ExtensionCache { job, .. }
                | crate::webview_native::BrowserAction::ClearDataJob { job, .. }
                | crate::webview_native::BrowserAction::RemoveSite { job, .. }
                | crate::webview_native::BrowserAction::Console { job, .. }
                | crate::webview_native::BrowserAction::ExportPdf { job, .. }
                | crate::webview_native::BrowserAction::ExportScreenshot { job }
                | crate::webview_native::BrowserAction::ExportHtml { job }
                | crate::webview_native::BrowserAction::ExportMhtml { job } => {
                    job.complete(Err("Open a web page first.".into()));
                }
                _ => {}
            }
            return;
        }
        if self.webview.borrow().native.is_none() {
            let container = self.browser.saved.tabs[self.browser.saved.active].container;
            let profile = match self.profile_for_container(container) {
                Ok(profile) => profile,
                Err(error) => {
                    if container.is_some_and(|id| {
                        !self
                            .browser
                            .saved
                            .containers
                            .iter()
                            .any(|entry| entry.id == id)
                    }) {
                        self.pending_navigation = None;
                        self.pending_native_open = false;
                        self.browser.pdf = None;
                        self.pending_pdf = None;
                    }
                    self.webview.borrow_mut().native_error = Some(error);
                    return;
                }
            };
            self.webview.borrow_mut().profile = profile;
        }
        if matches!(
            action,
            crate::webview_native::BrowserAction::Navigate(_)
                | crate::webview_native::BrowserAction::ResumePopup(_)
                | crate::webview_native::BrowserAction::Back
                | crate::webview_native::BrowserAction::Forward
                | crate::webview_native::BrowserAction::Reload
                | crate::webview_native::BrowserAction::Fixture
        ) {
            self.clear_devtools_document();
            self.webview.borrow_mut().loading = true;
            self.webview
                .borrow_mut()
                .initial_paint
                .load(enzui_webkit::page::LoadStage::Started);
            self.browser.pdf = None;
            self.pending_pdf = None;
            // Invalidate late PDF results when the tab starts another document.
            let active = self.browser.saved.active;
            self.browser
                .replace_tab_key(active, crate::browser::next_tab_key());
        }
        self.pending_navigation = Some(action);
        #[cfg(feature = "benchmark")]
        crate::webview_native::trace_navigation("navigation-submitted");
        if self.webview.borrow().native.is_none() {
            if self.renderer_ready {
                self.webview.borrow_mut().open_native();
            } else {
                self.pending_native_open = true;
            }
        }
        self.flush_browser_navigation();
    }

    /// A page whose worker stopped (a renderer that never started, or a
    /// failed graphics fallback) refuses every command. Drop it so this
    /// navigation opens a new page; a reload or history step then loads the
    /// tab's address again.
    fn reopen_stopped_page(
        &mut self,
        action: crate::webview_native::BrowserAction,
    ) -> crate::webview_native::BrowserAction {
        use crate::webview_native::BrowserAction;
        if self.stopped_page_reopens >= 2 || !self.webview.borrow_mut().reap_finished_native() {
            return action;
        }
        self.stopped_page_reopens += 1;
        let url = &self.browser.saved.tabs[self.browser.saved.active].url;
        match action {
            BrowserAction::Reload | BrowserAction::Back | BrowserAction::Forward
                if !url.is_empty() && crate::browser::InternalPage::from_url(url).is_none() =>
            {
                BrowserAction::Navigate(url.clone())
            }
            action => action,
        }
    }

    pub(crate) fn sync_web_theme(&self) {
        let dark = self.look().mode() == enzui_theme::EnzThemeMode::Dark;
        for host in std::iter::once(&self.webview)
            .chain(self.browser.sleeping.iter().flatten().map(|tab| &tab.host))
            .chain(self.browser.download_hosts.iter())
            .chain(self.prepared_new_tab.iter().map(|prepared| &prepared.host))
        {
            let mut service = host.borrow_mut();
            if service.preferred_system_font != self.web_system_font
                && let Some(font) = &self.web_system_font
                && let (Some(native), Some(view)) = (&service.native, service.live_view)
                && native
                    .browse(
                        &service.router,
                        view,
                        crate::webview_native::BrowserAction::SystemFont(font.clone()),
                    )
                    .is_ok()
            {
                service
                    .preferred_system_font
                    .clone_from(&self.web_system_font);
            }
            if service.preferred_dark == Some(dark) {
                continue;
            }
            if let (Some(native), Some(view)) = (&service.native, service.live_view)
                && native
                    .browse(
                        &service.router,
                        view,
                        crate::webview_native::BrowserAction::ColorScheme(dark),
                    )
                    .is_ok()
            {
                service.preferred_dark = Some(dark);
            }
        }
    }
    pub(crate) fn flush_browser_navigation(&mut self) {
        self.sync_web_theme();
        if !self.web_system_font_ready || self.webview.borrow().native.is_none() {
            return;
        }
        if let Some(action) = self.pending_navigation.take() {
            if matches!(
                action,
                crate::webview_native::BrowserAction::Navigate(_)
                    | crate::webview_native::BrowserAction::ResumePopup(_)
                    | crate::webview_native::BrowserAction::Fixture
                    | crate::webview_native::BrowserAction::Reload
                    | crate::webview_native::BrowserAction::Back
                    | crate::webview_native::BrowserAction::Forward
            ) {
                {
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::Privacy(Box::new(
                                self.effective_privacy(self.browser.saved.active),
                            )),
                        );
                    }
                }
                {
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let container =
                            self.browser.saved.tabs[self.browser.saved.active].container;
                        let choices = self
                            .browser
                            .saved
                            .site_permissions
                            .iter()
                            .filter(|choice| choice.container == container)
                            .cloned()
                            .collect();
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::PermissionChoices(choices),
                        );
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::SpellCheck(
                                self.spelling_languages(),
                            ),
                        );
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::NotificationsEnabled(
                                !self.browser.private
                                    && self.browser.saved.notifications
                                        == crate::website_notifications::Policy::Ask,
                            ),
                        );
                    }
                }
                if let Some(window) = &self.browser.web_app {
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::WebApp(window.app.origin()),
                        );
                    }
                }
                {
                    let mut origins = self.local_origins(
                        self.browser.saved.tabs[self.browser.saved.active].container,
                    );
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let document_uri = match &action {
                            crate::webview_native::BrowserAction::Navigate(uri)
                            | crate::webview_native::BrowserAction::ResumePopup(uri) => {
                                Some(uri.as_str())
                            }
                            _ => service.location.as_deref(),
                        };
                        if let Some(uri) = document_uri
                            && self.local_files.display_uri(uri).is_some()
                            && let Ok(uri) = url::Url::parse(uri)
                        {
                            origins.push(uri.origin().ascii_serialization());
                        }
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::LocalOrigins(origins),
                        );
                    }
                }
                {
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::DeveloperTools(
                                self.browser.devtools.open,
                            ),
                        );
                    }
                }
                {
                    let service = self.webview.borrow();
                    if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                        let _ = native.browse(
                            &service.router,
                            view,
                            crate::webview_native::BrowserAction::Zoom(
                                f64::from(service.zoom_percent) / 100.,
                            ),
                        );
                    }
                }
                self.prepare_navigation(action);
            } else {
                // Keep the error page visible through zoom and theme changes.
                let leaves = matches!(
                    action,
                    crate::webview_native::BrowserAction::Reload
                        | crate::webview_native::BrowserAction::Back
                        | crate::webview_native::BrowserAction::Forward
                );
                let mut service = self.webview.borrow_mut();
                if let (Some(native), Some(view)) = (&service.native, service.live_view) {
                    match native.browse(&service.router, view, action) {
                        Err(error) => service.native_error = Some(error),
                        Ok(()) if leaves => service.native_error = None,
                        Ok(()) => {}
                    }
                }
            }
        }
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let content = if self.browser_mode {
            let shell = enzui_widgets::app_shell::enz_app_shell(|| {
                self.welcome
                    .as_ref()
                    .map_or_else(|| self.chrome_view(), |welcome| welcome.view(self.look()))
            })
            .layout(enzui_widgets::app_shell::ShellLayout::ContentOnly)
            .tokens({
                let mut tokens = enzui_widgets::app_shell::ShellTokens::flat_page()
                    .gap(0.0)
                    .radius(self.frame_cut())
                    .show_close(false);
                // The shell fill would hide the chrome's transparent glass frame.
                if self.welcome.is_none()
                    && matches!(
                        self.chrome_metrics().frame,
                        crate::appearance::Frame::Glass(_)
                    )
                {
                    tokens.shell_tone = enzui_widgets::surface::SurfaceTone::Transparent;
                }
                tokens
            })
            .on_window_gesture(|command| Message::Chrome(crate::browser::Command::Window(command)))
            .into_element();
            enzui_widgets::toast_host::enz_toast_layer(
                shell,
                self.browser.toasts.view().map(|toasts| {
                    toasts.map(|event| Message::Chrome(crate::browser::Command::Toast(event)))
                }),
                self.toast_placement(),
            )
        } else {
            enzui_widgets::scroll_view::enz_scrollable(
                iced::widget::container(self.view_webview())
                    .width(iced::Length::Fill)
                    .padding(iced::Padding::new(40.0)),
            )
            .height(iced::Length::Fill)
            .into()
        };
        // Keep frame geometry mounted across switches to and from compositor glass.
        let content = enzui_widgets::desktop_glass::enz_desktop_glass(
            &self.backdrop().window_glass(),
            content,
        )
        .into_element();
        let mut layers = iced::widget::stack![
            content,
            enzui_webview::gpu::renderer_probe().on_support(|_| Message::WebViewRendererReady)
        ];
        if let Some(dispatcher) = webview_native::main_thread_dispatcher(|unavailable| {
            self.dispatch_native_ready(unavailable)
        }) {
            layers = layers.push(dispatcher);
        }
        layers.into()
    }

    /// Toasts sit in the bottom-right corner, above the welcome's action bar
    /// (16 px padding around a 32 px button) and above the find bar while
    /// either is showing.
    fn toast_placement(&self) -> enzui_widgets::toast_host::ToastOverlayPlacement {
        let placement = enzui_widgets::toast_host::ToastOverlayPlacement::default();
        if self.welcome.is_some() {
            placement.bottom_inset(64.0)
        } else if self.browser.panel == crate::browser::Panel::Find && !self.browser.devtools.open {
            placement.bottom_inset(self.find_bar_clearance())
        } else {
            placement
        }
    }

    fn dispatch_native_ready(&self, unavailable: bool) -> Option<Message> {
        if unavailable {
            self.webview.borrow_mut().detach_gpu_source();
        }
        let previous = self.webview.borrow().native_visual_revision;
        let discarded = self.webview.borrow_mut().discard_refused_gpu_frame();
        webview_native::pump_main_thread();
        let traversal = self.webview.borrow_mut().ingest_native();
        if let Some(prepared) = &self.prepared_new_tab {
            prepared.host.borrow_mut().ingest_native();
        }
        let mut background_changed = false;
        for tab in self.browser.sleeping.iter().flatten() {
            let old = tab.host.borrow().native_visual_revision;
            tab.host.borrow_mut().ingest_native();
            background_changed |= old != tab.host.borrow().native_visual_revision;
        }
        for host in &self.browser.download_hosts {
            let old = host.borrow().native_visual_revision;
            host.borrow_mut().ingest_native();
            background_changed |= old != host.borrow().native_visual_revision;
        }
        if let Some(direction) = traversal {
            self.pending_native_traversal.set(Some(direction));
        }
        let publish = unavailable
            || background_changed
            || discarded
            || traversal.is_some()
            || self.webview.borrow().native_visual_revision != previous;
        if publish {
            self.native_dispatch_publication.set(true);
        }
        publish.then_some(Message::WebViewNativeReady)
    }
}

fn same_origin(a: &str, b: &str) -> bool {
    matches!((url::Url::parse(a), url::Url::parse(b)), (Ok(a), Ok(b)) if a.origin() == b.origin())
}

fn browser_shortcut(event: iced::Event) -> Option<Message> {
    use crate::browser::actions::ActionCommand as A;
    let action = |command| Message::Chrome(crate::browser::Command::Action(command));
    if let iced::Event::Window(iced::window::Event::Resized(size)) = event {
        return Some(Message::Chrome(crate::browser::Command::Viewport(size)));
    }
    if let iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) = event {
        return Some(Message::Chrome(crate::browser::Command::Pointer(position)));
    }
    match event {
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Back)) => {
            return Some(Message::BrowserBack);
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Forward)) => {
            return Some(Message::BrowserForward);
        }
        _ => {}
    }
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = &event
    {
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F6)
        ) {
            return Some(Message::BrowserFocusAddress);
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
        ) {
            return Some(Message::Chrome(crate::browser::Command::Escape));
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab)
        ) && !modifiers.control()
        {
            return Some(Message::Chrome(crate::browser::Command::QuestionFocus(
                modifiers.shift(),
            )));
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
        ) && modifiers.is_empty()
        {
            return Some(Message::Chrome(crate::browser::Command::Prompt(
                crate::browser::prompts::PromptCommand::Confirm,
            )));
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F11)
        ) {
            return Some(Message::Chrome(crate::browser::Command::Fullscreen));
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F12)
        ) {
            return Some(Message::Chrome(crate::browser::Command::Dev(
                crate::browser::devtools::DevCommand::Toggle,
            )));
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F5)
        ) {
            return Some(if modifiers.control() {
                action(A::HardReload)
            } else {
                Message::BrowserReload
            });
        }
        if matches!(
            key.as_ref(),
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F3)
        ) {
            return Some(Message::Chrome(crate::browser::Command::FindNext(
                modifiers.shift(),
            )));
        }
        if modifiers.alt() {
            match key.as_ref() {
                iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowLeft) => {
                    return Some(Message::BrowserBack);
                }
                iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight) => {
                    return Some(Message::BrowserForward);
                }
                iced::keyboard::Key::Character("d" | "D") => {
                    return Some(Message::BrowserFocusAddress);
                }
                _ => {}
            }
        }
    }
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = event
        && modifiers.control()
    {
        use crate::browser::{Command as C, Panel};
        match key.as_ref() {
            iced::keyboard::Key::Character("+" | "=") => return Some(Message::Chrome(C::Zoom(10))),
            iced::keyboard::Key::Character("-" | "_") => {
                return Some(Message::Chrome(C::Zoom(-10)));
            }
            iced::keyboard::Key::Character("0") => return Some(Message::Chrome(C::Zoom(0))),
            iced::keyboard::Key::Character("j" | "J") if modifiers.shift() => {
                return Some(Message::Chrome(C::Dev(
                    crate::browser::devtools::DevCommand::Console,
                )));
            }
            iced::keyboard::Key::Character("i" | "I") if modifiers.shift() => {
                return Some(Message::Chrome(C::Dev(
                    crate::browser::devtools::DevCommand::Toggle,
                )));
            }
            iced::keyboard::Key::Character("s" | "S") => {
                return Some(Message::Chrome(C::Export(
                    crate::browser::export::ExportCommand::Open,
                )));
            }
            iced::keyboard::Key::Character("p" | "P") => {
                return Some(Message::Chrome(C::Print));
            }
            iced::keyboard::Key::Character("o" | "O") if modifiers.shift() => {
                return Some(Message::Chrome(C::Panel(Panel::Bookmarks)));
            }
            iced::keyboard::Key::Character("o" | "O") => {
                return Some(Message::Chrome(C::OpenPdf));
            }
            iced::keyboard::Key::Character("w" | "W") => {
                return Some(Message::Chrome(C::CloseActive));
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                return Some(Message::Chrome(C::Cycle(modifiers.shift())));
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageDown) => {
                return Some(Message::Chrome(C::Cycle(false)));
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::PageUp) => {
                return Some(Message::Chrome(C::Cycle(true)));
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete) if modifiers.shift() => {
                return Some(Message::Chrome(C::Panel(Panel::History)));
            }
            iced::keyboard::Key::Character(
                digit @ ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8"),
            ) => {
                let nth = usize::from(digit.as_bytes()[0] - b'1');
                return Some(action(A::SelectNth(nth)));
            }
            iced::keyboard::Key::Character("9") => {
                return Some(action(A::SelectNth(crate::browser::actions::LAST_TAB)));
            }
            iced::keyboard::Key::Character("h" | "H") => {
                return Some(Message::Chrome(C::Panel(Panel::History)));
            }
            iced::keyboard::Key::Character("x" | "X") if modifiers.shift() => {
                return Some(Message::Chrome(C::Panel(Panel::Extensions)));
            }
            iced::keyboard::Key::Character("j" | "J") if !modifiers.shift() => {
                return Some(Message::Chrome(C::Panel(Panel::Downloads)));
            }
            iced::keyboard::Key::Character("b" | "B") if modifiers.shift() => {
                return Some(Message::Chrome(C::Bookmarks(
                    crate::browser::bookmarks::BookmarkCommand::Bar,
                )));
            }
            iced::keyboard::Key::Character("k" | "K") => {
                return Some(Message::BrowserFocusAddress);
            }
            iced::keyboard::Key::Character("u" | "U") => {
                return Some(action(A::ViewSource));
            }
            iced::keyboard::Key::Character("r" | "R") if modifiers.shift() => {
                return Some(action(A::HardReload));
            }
            iced::keyboard::Key::Character("t" | "T") => {
                return Some(Message::Chrome(if modifiers.shift() {
                    C::Reopen
                } else {
                    C::New
                }));
            }
            iced::keyboard::Key::Character("n" | "N") => {
                return Some(Message::Chrome(if modifiers.shift() {
                    C::NewPrivateWindow
                } else {
                    C::NewWindow
                }));
            }
            iced::keyboard::Key::Character("g" | "G") => {
                return Some(Message::Chrome(C::FindNext(modifiers.shift())));
            }
            iced::keyboard::Key::Character("f" | "F") => {
                return Some(Message::Chrome(C::Panel(Panel::Find)));
            }
            iced::keyboard::Key::Character("a" | "A") if modifiers.shift() => {
                return Some(Message::Assistant(crate::assistant::Msg::Toggle));
            }
            iced::keyboard::Key::Character("e" | "E") if modifiers.shift() => {
                return Some(Message::Chrome(C::Immersive(
                    crate::browser::immersive::ImmersiveCommand::Toggle,
                )));
            }
            iced::keyboard::Key::Character("d" | "D") => {
                return Some(Message::Chrome(C::Bookmark));
            }
            iced::keyboard::Key::Character("l" | "L") if modifiers.shift() => {
                return Some(Message::Chrome(C::Credential(
                    crate::browser::credentials_ui::CredentialCommand::OpenSite,
                )));
            }
            iced::keyboard::Key::Character("l" | "L") => {
                return Some(Message::BrowserFocusAddress);
            }
            iced::keyboard::Key::Character("r" | "R") => {
                return Some(Message::BrowserReload);
            }
            _ => {}
        }
    }
    None
}
