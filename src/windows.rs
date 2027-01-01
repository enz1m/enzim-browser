use crate::{App, Message, webview_native};
use enzui_widgets::title_bar_gesture::WindowCommand;
use iced::{Element, Subscription, Task, window};
use std::collections::BTreeMap;
#[cfg(feature = "center")]
mod agent;
#[cfg(feature = "center")]
mod agent_functions;
pub(crate) mod web_apps;
pub(crate) use web_apps::removal_failure;

/// The browser's functions, which the assistant also offers its model.
#[cfg(feature = "center")]
pub(crate) fn agent_registry()
-> Result<enzui_agent::center::AppFunctionRegistry<agent_functions::Request>, String> {
    agent_functions::registry()
}
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "Window-routed input remains by value to avoid allocating for every event."
)]
pub(crate) enum Event {
    Profile(crate::browser_profile::Event),
    Launched,
    WebApp(web_apps::WebAppEvent),
    App(window::Id, Message),
    Opened(window::Id),
    InitialScale(window::Id, f32),
    Rescaled(window::Id, f32),
    /// The person asked to close a window; its pages may object.
    AskClose(window::Id),
    /// The program that asked for a sign-in window has ended the sign-in.
    SignInDone,
    Close(window::Id),
    NativeReady,
    NotificationsRetired,
    SessionSaveFailed(String),
    A11y(enzui_core::app_runtime::AccessibilityWake),
    #[cfg(feature = "center")]
    Agent(agent::AgentEvent),
}
pub(crate) struct Windows {
    retiring_notifications: usize,
    chooser: Option<crate::browser_profile::Chooser>,
    instance: Option<crate::instance::Instance>,
    /// Web apps being removed; the program stays until they are.
    removals: Vec<web_apps::Removal>,
    badges: BTreeMap<String, enzui_core::launcher_badge::LauncherBadge>,
    activation: enzui_core::activation::ActivationBroker,
    apps: BTreeMap<window::Id, App>,
    /// What each window allows its containers to reach locally; profiles
    /// are shared between windows, so each window's sync includes the others'.
    local_claims: BTreeMap<window::Id, Vec<crate::browser::local::Claim>>,
    preferences: serde_json::Value,
    local_copy_urls: std::collections::BTreeSet<String>,
    /// The connection to the enzUI agent center, when the center provisioned
    /// the browser.
    #[cfg(feature = "center")]
    agent: Option<agent::Agent>,
}
impl Windows {
    fn collect_local_copy_urls(&self) -> std::collections::BTreeSet<String> {
        self.apps
            .values()
            .filter(|app| !app.browser.private)
            .flat_map(|app| app.browser.local_copy_urls())
            .collect()
    }

    fn prune_local_copies_on_startup(&mut self) {
        if crate::browser_profile::session().held() {
            return;
        }
        self.local_copy_urls = self.collect_local_copy_urls();
        #[cfg(not(test))]
        if self.apps.values().any(|app| !app.browser.private) {
            crate::local_copies::prune_async(
                crate::local_copies::root(),
                self.local_copy_urls.iter().cloned().collect(),
            );
        }
    }

    fn sync_local_copies(&mut self) {
        if crate::browser_profile::session().held()
            || !self.apps.values().any(|app| !app.browser.private)
        {
            return;
        }
        for app in self.apps.values_mut().filter(|app| !app.browser.private) {
            app.browser.note_local_documents();
        }
        let current = self.collect_local_copy_urls();
        let removed_any = self
            .local_copy_urls
            .iter()
            .any(|url| !current.contains(url));
        self.local_copy_urls = current;
        if removed_any {
            crate::local_copies::prune_async(
                crate::local_copies::root(),
                self.local_copy_urls.iter().cloned().collect(),
            );
        }
    }

    fn share_local_claims(&mut self) {
        for (id, app) in &mut self.apps {
            app.browser.local_elsewhere = self
                .local_claims
                .iter()
                .filter(|(other, _)| *other != id)
                .flat_map(|(_, claims)| claims.iter().cloned())
                .collect();
            app.sync_local_origins();
        }
    }
}
fn open() -> (window::Id, Task<Event>) {
    open_sized(iced::Size::new(1400., 900.))
}
fn open_sized(size: iced::Size) -> (window::Id, Task<Event>) {
    open_with(size, iced::Size::new(420., 360.), None, None)
}
/// The window a process starts with.
fn open_first(app: &App) -> (window::Id, Task<Event>) {
    if app.welcome.is_some() {
        open_sized(iced::Size::new(760., 680.))
    } else if app.sign_in_root {
        open_with(
            crate::browser::popups::popup_window_size(Some((540, 620))),
            iced::Size::new(320., 260.),
            None,
            None,
        )
    } else {
        open()
    }
}
/// `parent` makes the window a child of another: desktops keep it above that
/// window, and tiling desktops float it at its own size. `launcher` is the
/// desktop entry of a web app, whose windows are listed under it.
fn open_with(
    size: iced::Size,
    min_size: iced::Size,
    parent: Option<window::Id>,
    launcher: Option<&str>,
) -> (window::Id, Task<Event>) {
    #[allow(
        clippy::expect_used,
        reason = "The application ID is a valid compile-time desktop basename."
    )]
    let identity =
        enzui_widgets::app_shell::DesktopApplicationIdentity::new(crate::desktop::APP_ID)
            .expect("valid static desktop identity");
    let identity = launcher
        .and_then(|id| enzui_widgets::app_shell::DesktopApplicationIdentity::new(id).ok())
        .unwrap_or(identity);
    let settings = window::Settings {
        size,
        min_size: Some(min_size),
        parent,
        exit_on_close_request: false,
        decorations: false,
        transparent: true,
        ..enzui_widgets::app_shell::enz_window_settings(
            enzui_widgets::app_shell::ShellLayout::ContentOnly,
        )
    };
    let (id, task) = window::open(identity.apply_to_window_settings(settings));
    (id, task.map(Event::Opened))
}
impl Windows {
    pub(crate) fn boot() -> (Self, Task<Event>) {
        if crate::browser_profile::chooser_requested() {
            let (id, opened) = open_sized(iced::Size::new(720., 600.));
            let (chooser, task) = crate::browser_profile::Chooser::new(id);
            return (
                Self {
                    retiring_notifications: 0,
                    chooser: Some(chooser),
                    instance: None,
                    removals: Vec::new(),
                    badges: BTreeMap::new(),
                    activation: Default::default(),
                    apps: BTreeMap::new(),
                    local_claims: BTreeMap::new(),
                    preferences: serde_json::Value::Null,
                    local_copy_urls: std::collections::BTreeSet::new(),
                    #[cfg(feature = "center")]
                    agent: None,
                },
                Task::batch([opened, task.map(Event::Profile)]),
            );
        }
        if let Some(Ok(request)) = crate::web_apps::requested(&std::env::args().collect::<Vec<_>>())
        {
            return Self::boot_web_app(request);
        }
        let (mut app, task) = App::boot();
        let (id, opened) = open_first(&app);
        app.window_id = Some(id);
        let mut windows = Self {
            retiring_notifications: 0,
            chooser: None,
            instance: crate::browser_profile::take_instance(),
            removals: Vec::new(),
            badges: BTreeMap::new(),
            activation: Default::default(),
            preferences: preferences(&app.browser.saved),
            local_copy_urls: std::collections::BTreeSet::new(),
            apps: std::iter::once((id, app)).collect(),
            local_claims: BTreeMap::new(),
            #[cfg(feature = "center")]
            agent: if crate::sign_in_window::address().is_some() {
                None
            } else {
                agent::Agent::start()
            },
        };
        let opened = windows.restore_windows(id, opened);
        windows.prune_local_copies_on_startup();
        (
            windows,
            Task::batch([opened, task.map(move |message| Event::App(id, message))]),
        )
    }
    fn boot_web_app(request: crate::web_apps::Request) -> (Self, Task<Event>) {
        let opens = matches!(request, crate::web_apps::Request::Open(_));
        let mut windows = Self {
            retiring_notifications: 0,
            chooser: None,
            instance: crate::browser_profile::take_instance(),
            removals: Vec::new(),
            badges: BTreeMap::new(),
            activation: Default::default(),
            preferences: serde_json::Value::Null,
            local_copy_urls: std::collections::BTreeSet::new(),
            apps: BTreeMap::new(),
            local_claims: BTreeMap::new(),
            #[cfg(feature = "center")]
            agent: if opens { agent::Agent::start() } else { None },
        };
        let task = windows.web_app_request(request, None);
        (windows, task)
    }
    pub(crate) fn update(&mut self, event: Event) -> Task<Event> {
        let sync = match &event {
            Event::NativeReady => self
                .apps
                .values()
                .any(|app| !app.browser.maintenance.is_empty()),
            Event::App(_, Message::Chrome(command)) => !matches!(
                command,
                crate::browser::Command::Pointer(_)
                    | crate::browser::Command::Pdf(_)
                    | crate::browser::Command::Zoom(_)
                    | crate::browser::Command::Input(
                        crate::browser_input::InputCommand::Bounds(..)
                            | crate::browser_input::InputCommand::Start { .. }
                            | crate::browser_input::InputCommand::Cancel
                            | crate::browser_input::InputCommand::Click(_)
                            | crate::browser_input::InputCommand::Release
                            | crate::browser_input::InputCommand::Tick(_)
                    )
                    | crate::browser::Command::Viewport(_)
                    | crate::browser::Command::Dev(_)
                    | crate::browser::Command::Inspect(_)
                    | crate::browser::Command::Notifications(
                        crate::website_notifications::Command::Wake
                    )
                    | crate::browser::Command::ChooserWake
            ),
            Event::App(
                _,
                Message::Assistant(
                    crate::assistant::Msg::Set(_)
                    | crate::assistant::Msg::SignInProgress(
                        _,
                        crate::assistant::chatgpt::Progress::Done(Ok(_)),
                    )
                    | crate::assistant::Msg::SignOut
                    | crate::assistant::Msg::Models(_, Ok(_))
                    | crate::assistant::Msg::ServiceSaved(Ok(_))
                    | crate::assistant::Msg::RemoveService(_)
                    | crate::assistant::Msg::Pick(..)
                    | crate::assistant::Msg::SavePrompt
                    | crate::assistant::Msg::Worker(_, crate::assistant::worker::Event::Memory(_))
                    | crate::assistant::Msg::Enrolled(Ok(())),
                ),
            ) => true,
            _ => false,
        };
        let mut closing_container = None;
        if let Event::App(id, Message::Chrome(command)) = &event
            && let Some(source) = self.apps.get(id)
        {
            use crate::browser::{Command, ContainerCommand, cookies::CookieCommand};
            let private = source.browser.private;
            let private_scope = std::rc::Rc::clone(&source.browser.private_scope);
            let related = |app: &App| {
                app.browser.private == private
                    && (!private || std::rc::Rc::ptr_eq(&app.browser.private_scope, &private_scope))
            };
            match command {
                Command::Container(ContainerCommand::DeleteConfirm)
                    if source.browser.panel == crate::browser::Panel::ContainerDelete =>
                {
                    if let Some(container) = source.browser.container_edit {
                        if !private {
                            closing_container = Some(container);
                        }
                        for (other, app) in &mut self.apps {
                            if other != id && related(app) {
                                close_container_tabs(app, container);
                                app.retire_container_cookie_host(container);
                            }
                        }
                    }
                }
                Command::Cookies(CookieCommand::Confirm) => {
                    if let Some(container) = source.website_data_clear_target() {
                        for app in self.apps.values_mut().filter(|app| related(app)) {
                            app.clear_page_copies(container);
                            app.clear_site_icons();
                        }
                    }
                }
                _ => {}
            }
        }
        let imported_history = match &event {
            Event::App(
                id,
                Message::Chrome(crate::browser::Command::Import(
                    crate::browser::import_page::ImportCommand::Applied(
                        generation,
                        _,
                        options,
                        Ok(_),
                    ),
                )),
            ) => {
                options.history
                    && self.apps.get(id).is_some_and(|app| {
                        !app.browser.private && app.browser.importing.generation == *generation
                    })
            }
            _ => false,
        };
        let credential_update = match &event {
            Event::App(
                _,
                Message::Chrome(crate::browser::Command::Credential(
                    crate::browser::credentials_ui::CredentialCommand::Configured(
                        _,
                        settings,
                        Ok(publication),
                    ),
                )),
            ) => Some((settings.clone(), publication.identity)),
            _ => None,
        };
        let mut tasks = vec![self.handle(event)];
        if let Some(container) = closing_container {
            tasks.push(self.close_web_apps_in(container));
        }
        if let Some((settings, identity)) = credential_update {
            for app in self.apps.values_mut() {
                app.credential_preferences_changed(&settings, identity);
            }
        }
        if imported_history {
            for app in self.apps.values_mut().filter(|app| !app.browser.private) {
                if let Ok(history) = app.browser.history_store.query("", 0) {
                    app.browser.saved.history = history;
                }
            }
        }
        if sync {
            for container in self.sync_preferences() {
                tasks.push(self.close_web_apps_in(container));
            }
        }
        tasks.push(self.web_app_requests());
        self.sync_local_copies();
        // A page that opened a popup window, from a message or from its
        // worker's report, gets the window now.
        let popups: Vec<_> = self
            .apps
            .iter_mut()
            .filter_map(|(id, app)| {
                app.popup_out
                    .take()
                    .map(|popup| (*id, app.browser.private, popup))
            })
            .collect();
        for (parent, private, popup) in popups {
            tasks.push(self.open_window(parent, private, None, None, None, Some(popup)));
        }
        for (id, app) in &mut self.apps {
            let id = *id;
            tasks.extend(
                std::mem::take(&mut app.pending_tasks)
                    .into_iter()
                    .map(move |task| task.map(move |message| Event::App(id, message))),
            );
        }
        Task::batch(tasks)
    }
    fn handle(&mut self, event: Event) -> Task<Event> {
        match event {
            Event::Profile(event) => {
                let Some(chooser) = self.chooser.as_mut() else {
                    return Task::none();
                };
                match event {
                    crate::browser_profile::Event::Theme(event) => {
                        return chooser.theme.update(*event).map(|event| {
                            Event::Profile(crate::browser_profile::Event::Theme(Box::new(event)))
                        });
                    }
                    crate::browser_profile::Event::Window(WindowCommand::Close) => {
                        return iced::exit();
                    }
                    crate::browser_profile::Event::Window(command) => {
                        return command.into_task(chooser.window);
                    }
                    event => match chooser.update(event) {
                        Ok(Some(entry)) => {
                            match crate::browser_profile::activate(entry) {
                                Ok(true) => return iced::exit(),
                                Ok(false) => {}
                                Err(error) => {
                                    chooser.notice = error;
                                    return Task::none();
                                }
                            }
                            self.instance = crate::browser_profile::take_instance();
                            let id = chooser.window;
                            let (mut app, task) = App::boot();
                            app.window_id = Some(id);
                            self.preferences = preferences(&app.browser.saved);
                            self.apps.insert(id, app);
                            self.chooser = None;
                            let others = self.restore_windows(id, Task::none());
                            self.prune_local_copies_on_startup();
                            #[cfg(feature = "center")]
                            {
                                self.agent = agent::Agent::start();
                            }
                            return Task::batch([
                                others,
                                task.map(move |message| Event::App(id, message)),
                                window::scale_factor(id)
                                    .map(move |scale| Event::InitialScale(id, scale)),
                                window::size(id).map(move |size| {
                                    Event::App(
                                        id,
                                        Message::Chrome(crate::browser::Command::Viewport(size)),
                                    )
                                }),
                            ]);
                        }
                        Ok(None) => {}
                        Err(error) => chooser.notice = error,
                    },
                }
                Task::none()
            }
            Event::Opened(id) => {
                window::scale_factor(id).map(move |scale| Event::InitialScale(id, scale))
            }
            Event::InitialScale(id, scale) => {
                if let Some(app) = self.apps.get_mut(&id)
                    && app.window_scale.is_none()
                {
                    app.set_window_scale(scale);
                }
                Task::none()
            }
            Event::Rescaled(id, scale) => {
                if let Some(app) = self.apps.get_mut(&id) {
                    app.set_window_scale(scale);
                }
                Task::none()
            }
            #[cfg(feature = "center")]
            Event::Agent(event) => self.agent_event(event),
            Event::SessionSaveFailed(error) => {
                for app in self.apps.values_mut().filter(|app| !app.browser.private) {
                    app.browser.session_save_error(&error);
                }
                Task::none()
            }
            Event::NotificationsRetired => {
                self.retiring_notifications = self.retiring_notifications.saturating_sub(1);
                if self.finished() {
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            // Closing cancels the sign-in; its page has no say in it.
            Event::AskClose(id)
                if self
                    .apps
                    .get(&id)
                    .is_some_and(|app| app.browser.temporary_sign_in) =>
            {
                self.update(Event::Close(id))
            }
            Event::SignInDone => iced::exit(),
            Event::AskClose(id) => match self.apps.get_mut(&id).and_then(App::ask_close_window) {
                Some(waiting) => waiting.map(move |message| Event::App(id, message)),
                None => self.update(Event::Close(id)),
            },
            Event::Close(id) => {
                let saved = self.apps.get(&id).is_some_and(|app| !app.browser.private);
                let mut retire = Task::none();
                let mut downloads = Vec::new();
                if let Some(mut app) = self.apps.remove(&id) {
                    app.welcome_left();
                    for entry in app
                        .browser
                        .downloads
                        .entries
                        .iter()
                        .filter(|entry| entry.viewed)
                    {
                        if let Some(path) = &entry.path {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    if !app.browser.private {
                        downloads = app.browser.downloads.own_archive();
                        // A window without a tab strip saves the list of the last normal one.
                        if app.browser.borrows_session && self.normal_window().is_none() {
                            crate::browser::web_apps_ui::keep_downloads(std::mem::take(
                                &mut downloads,
                            ));
                        }
                    }
                    let snapshot = app.browser.note_session();
                    let last = self.normal_window().is_none();
                    crate::browser::web_apps_ui::window_closed(app.browser.session_window, last);
                    // Otherwise a remaining normal window saves, once it has
                    // the downloads of this one.
                    if last && let Some(snapshot) = snapshot {
                        app.browser.publish_session(snapshot);
                    }
                    for tab in &app.browser.saved.tabs {
                        crate::page_ids::forget(tab.key);
                    }
                    if let Some(shutdown) = app.browser.desktop_notifications.shutdown() {
                        self.retiring_notifications += 1;
                        retire = shutdown.map(|()| Event::NotificationsRetired);
                    }
                    if app.browser.private && (!app.popup_window || app.sign_in_root) {
                        let popups: Vec<_> = self
                            .apps
                            .iter()
                            .filter(|(_, candidate)| {
                                candidate.popup_window
                                    && std::rc::Rc::ptr_eq(
                                        &candidate.browser.private_scope,
                                        &app.browser.private_scope,
                                    )
                            })
                            .map(|(id, _)| *id)
                            .collect();
                        let profiles = std::iter::once(&app)
                            .chain(popups.iter().filter_map(|id| self.apps.get(id)))
                            .flat_map(|window| window.browser.private_profiles.values())
                            .map(enzui_webkit::web::WebProfile::id)
                            .collect();
                        for popup in popups {
                            retire = Task::batch([retire, self.handle(Event::Close(popup))]);
                        }
                        drop(app);
                        crate::webview_native::release_profiles(profiles);
                    }
                }
                if saved
                    && let Some(app) = self
                        .normal_window()
                        .and_then(|normal| self.apps.get_mut(&normal))
                {
                    app.browser.downloads.adopt(&downloads);
                    app.browser.save();
                }
                if self.local_claims.remove(&id).is_some() {
                    self.share_local_claims();
                }
                #[cfg(feature = "center")]
                if self.apps.is_empty()
                    && let Some(agent) = self.agent.take()
                {
                    agent.shutdown();
                }
                let close = if self.finished() {
                    iced::exit()
                } else {
                    let single = self.apps.len() == 1;
                    for app in self.apps.values_mut() {
                        app.allow_quiet = single;
                    }
                    window::close(id)
                };
                Task::batch([close, retire])
            }
            Event::App(
                id,
                Message::Chrome(
                    crate::browser::Command::Exit
                    | crate::browser::Command::Window(WindowCommand::Close),
                ),
            ) => self.update(Event::AskClose(id)),
            Event::App(id, Message::Chrome(crate::browser::Command::CloseWindow)) => {
                self.update(Event::Close(id))
            }
            Event::App(id, message) => {
                let completed_welcome =
                    matches!(
                        &message,
                        Message::Chrome(crate::browser::Command::Welcome(
                            crate::welcome::Command::Completed(Ok(()))
                        ))
                    ) && self.apps.get(&id).is_some_and(|app| app.welcome.is_some());
                if completed_welcome {
                    return self.finish_welcome_window(id, message);
                }
                let Some(app) = self.apps.get_mut(&id) else {
                    return Task::none();
                };
                let task = app
                    .update(message)
                    .map(move |message| Event::App(id, message));
                let claims = app.local_claims();
                if self.local_claims.get(&id) != Some(&claims) {
                    self.local_claims.insert(id, claims);
                    self.share_local_claims();
                }
                let Some(app) = self.apps.get_mut(&id) else {
                    return task;
                };
                let calls = std::mem::take(&mut app.assistant.calls);
                let new_window = app.new_window.take();
                let moved = app.moved_out.take();
                let private = app.browser.private;
                let calls = if calls.is_empty() {
                    Task::none()
                } else {
                    self.run_assistant_calls(id, calls)
                };
                if let Some((private, url, container)) = new_window {
                    return Task::batch([
                        task,
                        calls,
                        self.open_window(id, private, url, container, None, None),
                    ]);
                }
                if let Some(moved) = moved {
                    return Task::batch([
                        task,
                        calls,
                        self.open_window(id, private, None, None, Some(moved), None),
                    ]);
                }
                Task::batch([task, calls])
            }
            Event::WebApp(event) => self.web_app_event(event),
            Event::Launched => {
                let Some(instance) = self.instance.as_mut() else {
                    return Task::none();
                };
                let launches = instance.drain();
                Task::batch(launches.into_iter().map(|launch| self.launched(launch)))
            }
            Event::NativeReady => {
                self.pump_removals();
                Task::batch(self.apps.iter_mut().map(|(id, app)| {
                    let id = *id;
                    app.update(Message::WebViewNativeReady)
                        .map(move |message| Event::App(id, message))
                }))
            }
            Event::A11y(wake) => {
                let actions =
                    enzui_core::app_runtime::drain_accessibility_wake(wake).unwrap_or_default();
                Task::batch(actions.iter().flat_map(|action| {
                    let id = action.window();
                    if self
                        .chooser
                        .as_ref()
                        .is_some_and(|chooser| chooser.window == id)
                    {
                        return vec![
                            enzui_widgets::a11y_actions::apply_accessibility_action(action)
                                .map(Event::Profile),
                        ];
                    }
                    crate::message::a11y_action_tasks(action)
                        .into_iter()
                        .map(move |task| task.map(move |message| Event::App(id, message)))
                        .collect::<Vec<_>>()
                }))
            }
        }
    }
    /// A launch while the browser runs.
    fn launched(&mut self, launch: crate::instance::Launch) -> Task<Event> {
        let mut context = launch.context;
        let mut tasks = Vec::new();
        let mut visits = Vec::new();
        let mut shown = None;
        let requests = crate::browser_profile::forwarded(launch.intent);
        let plain = requests.is_empty();
        for request in requests {
            if let Some(web_app) = request.web_app {
                tasks.push(self.web_app_request(web_app, context.take()));
                continue;
            }
            // With only web apps open, a link opens in the saved session.
            let target = self.normal_window().or_else(|| {
                (!request.new_window && !request.private && self.only_web_apps()).then(|| {
                    let (id, opened) = self.open_session_window();
                    tasks.push(opened);
                    id
                })
            });
            let parent = target.or_else(|| self.apps.keys().next().copied());
            if request.new_window || request.private || target.is_none() {
                let Some(parent) = parent else {
                    continue;
                };
                tasks.push(self.open_window(
                    parent,
                    request.private,
                    request.url,
                    None,
                    None,
                    None,
                ));
            } else {
                shown = target;
                visits.extend(request.url);
            }
        }
        if plain {
            if self.only_web_apps() {
                tasks.push(self.open_session_window().1);
            } else {
                shown = self
                    .normal_window()
                    .or_else(|| self.apps.keys().next().copied());
            }
        }
        if let Some(window) = shown {
            if let Some(app) = self.apps.get_mut(&window) {
                tasks.push(
                    app.open_external_urls(visits)
                        .map(move |message| Event::App(window, message)),
                );
            }
            tasks.push(crate::instance::raise(window, context));
        }
        Task::batch(tasks)
    }
    fn only_web_apps(&self) -> bool {
        self.apps
            .values()
            .all(|app| app.browser.web_app.is_some() && !app.browser.private)
    }
    fn finish_welcome_window(&mut self, previous: window::Id, message: Message) -> Task<Event> {
        let Some(mut app) = self.apps.remove(&previous) else {
            return Task::none();
        };
        let (id, opened) = open();
        // Wayland owns placement; a fresh normal window avoids growing beyond the work area.
        app.window_id = Some(id);
        app.window_scale = None;
        let task = app
            .update(message)
            .map(move |message| Event::App(id, message));
        let prepare = app
            .browser_command(crate::browser::Command::Viewport(iced::Size::new(
                1400., 900.,
            )))
            .map(move |message| Event::App(id, message));
        let opened = opened.chain(window::size(id).map(move |size| {
            Event::App(id, Message::Chrome(crate::browser::Command::Viewport(size)))
        }));
        self.apps.insert(id, app);
        Task::batch([opened, prepare, task, window::close(previous)])
    }
    fn open_window(
        &mut self,
        parent: window::Id,
        private: bool,
        url: Option<String>,
        container: Option<u64>,
        moved: Option<crate::browser::tab_move::MovedTab>,
        popup: Option<crate::browser::popups::PopupWindow>,
    ) -> Task<Event> {
        let Some(source) = self.apps.get(&parent) else {
            return Task::none();
        };
        let preferences = source.browser.shared_saved().into_owned();
        let web_app = popup.as_ref().and_then(|_| {
            let window = source.browser.web_app.as_ref()?;
            Some((window.app.clone(), window.container))
        });
        let parent_private = source.browser.private;
        let source_profiles = source.browser.private_profiles.clone();
        let private_scope = std::rc::Rc::clone(&source.browser.private_scope);
        let applied_routes = source.browser.container_routes.clone();
        let (theme, theme_task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
        let mut next = App::with_browser(
            theme.theme().clone(),
            crate::browser::Browser::load_with_privacy(private),
        );
        next.theme = theme;
        if !parent_private || private {
            copy_preferences(&preferences, &mut next.browser.saved);
            next.browser.container_routes = applied_routes;
        }
        if private {
            next.browser.saved.extensions = Default::default();
            next.browser.saved.store_clock = Default::default();
            next.browser.saved.site_permissions.clear();
            next.browser.saved.local_sites.clear();
        }
        let url = url
            .map(|url| next.browser.saved.search.resolve(&url))
            .unwrap_or_default();
        next.browser.library = None;
        next.browser.saved.tabs = vec![crate::browser::TabInfo {
            local_documents: Vec::new(),
            key: crate::browser::next_tab_key(),
            favicon: None,
            page_copy: None,
            title: if url.is_empty() {
                "New tab".into()
            } else {
                url.clone()
            },
            url: url.clone(),
            pinned: false,
            group: None,
            container,
        }];
        next.browser.saved.active = 0;
        next.browser.sleeping = vec![None];
        next.browser_mode = true;
        next.address = url;
        next.browser.saved.groups.clear();
        let mut navigation = if next.address.is_empty() {
            crate::browser::focus("start-search")
        } else {
            Task::done(Message::BrowserGo)
        };
        if let Some(moved) = moved {
            // The tab comes with its page: nothing is loaded for it.
            next.adopt_only_tab(moved);
            navigation = Task::none();
        }
        let launcher = web_app.as_ref().map(|(app, _)| app.launcher_id());
        if let Some((app, container)) = web_app {
            next.browser.downloads = crate::downloads::Store::default();
            next.browser.become_web_app(app, container, false);
        }
        // Another full window of an app stands on its own.
        let above = popup
            .as_ref()
            .is_none_or(|popup| popup.small)
            .then_some(parent);
        let size = popup
            .as_ref()
            .map(|popup| crate::browser::popups::popup_window_size(popup.size));
        if let Some(popup) = popup {
            next.browser.private_scope = private_scope;
            // A popup shares its opener's storage, a private one included,
            // or a sign-in would not reach the page that asked for it.
            next.browser.private_profiles.clone_from(&source_profiles);
            next.take_popup_window(popup);
            navigation = Task::none();
        }
        let (new_id, opened) = match size {
            Some(size) => open_with(
                size,
                iced::Size::new(320., 260.),
                above,
                launcher.as_deref(),
            ),
            None => open(),
        };
        if !private && !next.popup_window {
            navigation = Task::batch([navigation, App::check_launcher()]);
        }
        next.window_id = Some(new_id);
        self.apps.insert(new_id, next);
        for app in self.apps.values_mut() {
            app.allow_quiet = false;
        }
        if let Some(source) = self.apps.get_mut(&parent)
            && std::mem::take(&mut source.browser.tab_leaving)
        {
            source.browser.note_session();
            if let Some(app) = self.apps.get_mut(&new_id) {
                app.browser.save();
            }
        }
        let opened = match self.apps.get(&new_id) {
            Some(app) if !private && !app.popup_window => {
                crate::browser::web_apps_ui::forget_closed_window();
                if app.browser.saved.startup == crate::startup::Mode::Restore {
                    self.restore_windows(new_id, opened)
                } else {
                    crate::browser::web_apps_ui::forget_waiting_windows();
                    opened
                }
            }
            _ => opened,
        };
        Task::batch([
            opened,
            theme_task.map(move |event| Event::App(new_id, Message::Theme(event))),
            navigation.map(move |message| Event::App(new_id, message)),
        ])
    }
    /// The containers that went away.
    fn sync_preferences(&mut self) -> std::collections::BTreeSet<u64> {
        let mut gone = std::collections::BTreeSet::new();
        let changed = self
            .apps
            .values()
            .find(|app| {
                !app.browser.private && preferences(&app.browser.shared_saved()) != self.preferences
            })
            .map(|app| app.browser.shared_saved().into_owned());
        if let Some(source) = changed {
            let extensions_changed = self.preferences["extensions"] != source.extensions.revision();
            self.preferences = preferences(&source);
            for app in self.apps.values_mut().filter(|app| !app.browser.private) {
                let removed: Vec<_> = app
                    .browser
                    .saved
                    .containers
                    .iter()
                    .filter(|container| !source.containers.iter().any(|c| c.id == container.id))
                    .map(|c| c.id)
                    .collect();
                gone.extend(&removed);
                copy_preferences(&source, &mut app.browser.saved);
                if !removed.is_empty() {
                    app.browser.reread_web_app();
                }
                app.browser.overlay_web_app();
                if extensions_changed {
                    app.refresh_extensions();
                }
                if !app.browser.saved.search.suggestions {
                    app.browser.remote_search.clear();
                }
                for container in &source.containers {
                    app.browser
                        .container_routes
                        .entry(container.id)
                        .or_insert_with(|| crate::container_privacy::route(&container.privacy));
                }
                for container in removed {
                    app.browser.container_routes.remove(&container);
                    close_container_tabs(app, container);
                    app.cookie_container_removed(container);
                    app.clear_site_icons();
                }
                for (index, host) in std::iter::once((app.browser.saved.active, &app.webview))
                    .chain(
                        app.browser
                            .sleeping
                            .iter()
                            .enumerate()
                            .filter_map(|(index, tab)| tab.as_ref().map(|tab| (index, &tab.host))),
                    )
                {
                    let host = host.borrow();
                    if let (Some(native), Some(view)) = (&host.native, host.live_view) {
                        let _ = native.browse(
                            &host.router,
                            view,
                            crate::webview_native::BrowserAction::Privacy(Box::new(
                                app.effective_privacy(index),
                            )),
                        );
                        let container = app.browser.saved.tabs[index].container;
                        let choices = app
                            .browser
                            .saved
                            .site_permissions
                            .iter()
                            .filter(|c| c.container == container)
                            .cloned()
                            .collect();
                        let _ = native.browse(
                            &host.router,
                            view,
                            crate::webview_native::BrowserAction::PermissionChoices(choices),
                        );
                        let _ = native.browse(
                            &host.router,
                            view,
                            crate::webview_native::BrowserAction::NotificationsEnabled(
                                app.browser.saved.notifications
                                    == crate::website_notifications::Policy::Ask,
                            ),
                        );
                    }
                }
            }
        }
        gone
    }
    pub(crate) fn view(&self, id: window::Id) -> Element<'_, Event> {
        crate::i18n::localizer().view(|| {
            if let Some(chooser) = &self.chooser
                && chooser.window == id
            {
                chooser.view().map(Event::Profile)
            } else if let Some(app) = self.apps.get(&id) {
                app.view().map(move |message| Event::App(id, message))
            } else {
                iced::widget::Space::new().into()
            }
        })
    }
    pub(crate) fn title(&self, id: window::Id) -> String {
        if self
            .chooser
            .as_ref()
            .is_some_and(|chooser| chooser.window == id)
        {
            return "Choose a profile — enzim Browser".into();
        }
        self.apps.get(&id).map_or_else(String::new, App::title)
    }
    pub(crate) fn theme(&self, id: window::Id) -> iced::Theme {
        if let Some(chooser) = &self.chooser
            && chooser.window == id
        {
            return chooser.theme.iced_theme();
        }
        self.apps
            .get(&id)
            .map_or_else(|| enzui_theme::EnzTheme::dark().iced_theme(), App::theme)
    }
    pub(crate) fn subscription(&self) -> Subscription<Event> {
        Subscription::batch(
            self.apps
                .iter()
                .map(|(id, app)| {
                    app.subscription()
                        .with(*id)
                        .map(|(id, message)| Event::App(id, message))
                })
                .chain([
                    self.apps
                        .iter()
                        .find(|(_, a)| !a.browser.private && !a.popup_window && a.welcome.is_none())
                        .map_or_else(Subscription::none, |(id, app)| {
                            app.store_subscription()
                                .with(*id)
                                .map(|(id, m)| Event::App(id, m))
                        }),
                    self.chooser
                        .as_ref()
                        .map_or_else(Subscription::none, |chooser| {
                            chooser.theme.subscription().map(|event| {
                                Event::Profile(crate::browser_profile::Event::Theme(Box::new(
                                    event,
                                )))
                            })
                        }),
                    self.instance
                        .as_ref()
                        .map_or_else(Subscription::none, |instance| {
                            instance.subscription(|| Event::Launched)
                        }),
                    window::close_requests().map(Event::AskClose),
                    window::events().filter_map(|(id, event)| match event {
                        window::Event::Rescaled(scale) => Some(Event::Rescaled(id, scale)),
                        _ => None,
                    }),
                    webview_native::notification_subscription().map(|()| Event::NativeReady),
                    webview_native::main_thread_subscription().map(|()| Event::NativeReady),
                    enzui_core::app_runtime::accessibility_wake_subscription(Event::A11y),
                    if self.chooser.is_none() && self.apps.values().any(|app| !app.browser.private)
                    {
                        iced::Subscription::run(crate::session_save::watch_errors)
                            .map(Event::SessionSaveFailed)
                    } else {
                        Subscription::none()
                    },
                    if crate::sign_in_window::address().is_some() {
                        iced::Subscription::run(crate::sign_in_window::caller_done)
                            .map(|()| Event::SignInDone)
                    } else {
                        Subscription::none()
                    },
                    self.agent_subscription(),
                ]),
        )
    }
}

impl Windows {
    #[cfg(feature = "center")]
    fn agent_subscription(&self) -> Subscription<Event> {
        self.agent
            .as_ref()
            .map_or_else(Subscription::none, agent::Agent::subscription)
    }
    #[cfg(not(feature = "center"))]
    #[allow(
        clippy::unused_self,
        reason = "the same call with the agent center left out"
    )]
    fn agent_subscription(&self) -> Subscription<Event> {
        Subscription::none()
    }
    #[cfg(feature = "center")]
    fn run_assistant_calls(
        &mut self,
        id: window::Id,
        calls: Vec<(String, String, serde_json::Value)>,
    ) -> Task<Event> {
        self.assistant_calls(id, calls)
    }
    /// Without the browser's functions every call fails.
    #[cfg(not(feature = "center"))]
    #[allow(
        clippy::unused_self,
        reason = "the same call with the agent center left out"
    )]
    fn run_assistant_calls(
        &mut self,
        id: window::Id,
        calls: Vec<(String, String, serde_json::Value)>,
    ) -> Task<Event> {
        Task::batch(calls.into_iter().map(move |(call, _, _)| {
            Task::done(Event::App(
                id,
                Message::Assistant(crate::assistant::Msg::ToolResult(
                    call,
                    Err("This build has no page functions.".into()),
                )),
            ))
        }))
    }
}

fn preferences(saved: &crate::browser::Saved) -> serde_json::Value {
    serde_json::json!({"store_clock":saved.store_clock,"extensions":saved.extensions.revision(),"startup":saved.startup,"startup_page":saved.startup_page,"middle_autoscroll":saved.middle_autoscroll,"external_pdfs":saved.external_pdfs,"layout":saved.layout,"right":saved.right,"bookmarks":saved.bookmarks,"bookmark_folders":saved.bookmark_folders,"folders":saved.folders,"containers":saved.containers,"search":saved.search,"privacy":saved.privacy,"permissions":saved.site_permissions,"notifications":saved.notifications,"local_sites":saved.local_sites,"local_without_asking":saved.local_without_asking,"site_zoom":saved.site_zoom,"download_folder":saved.download_folder,"ask_download_place":saved.ask_download_place,"bookmarks_bar":saved.bookmarks_bar,"immersive":saved.immersive,"immersive_style":saved.immersive_style,"spell_check":saved.spell_check,"spell_languages":saved.spell_languages,"assistant":saved.assistant,"memory_mode":saved.memory_mode})
}
fn copy_preferences(source: &crate::browser::Saved, target: &mut crate::browser::Saved) {
    target.extensions.clone_from(&source.extensions);
    target.store_clock.clone_from(&source.store_clock);
    target.local_sites.clone_from(&source.local_sites);
    target.local_without_asking = source.local_without_asking;
    target.middle_autoscroll = source.middle_autoscroll;
    target.external_pdfs = source.external_pdfs;
    target.notifications = source.notifications;
    target.startup = source.startup;
    target.startup_page.clone_from(&source.startup_page);
    target.layout = source.layout;
    target.right = source.right;
    target.bookmarks.clone_from(&source.bookmarks);
    target.folders.clone_from(&source.folders);
    target.bookmark_folders.clone_from(&source.bookmark_folders);
    target.containers.clone_from(&source.containers);
    target.search.clone_from(&source.search);
    target.privacy.clone_from(&source.privacy);
    target.site_permissions.clone_from(&source.site_permissions);
    target.site_zoom.clone_from(&source.site_zoom);
    target.download_folder.clone_from(&source.download_folder);
    target.ask_download_place = source.ask_download_place;
    target.bookmarks_bar = source.bookmarks_bar;
    target.immersive = source.immersive;
    target.assistant.clone_from(&source.assistant);
    target.immersive_style = source.immersive_style;
    target.spell_check = source.spell_check;
    target.memory_mode = source.memory_mode;
    target.spell_languages.clone_from(&source.spell_languages);
}

fn close_container_tabs(app: &mut App, container: u64) {
    app.clear_page_copies(Some(container));
    let indices: Vec<_> = app
        .browser
        .saved
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, tab)| tab.container == Some(container))
        .map(|(index, _)| index)
        .collect();
    for index in indices.into_iter().rev() {
        app.browser.saved.tabs[index].pinned = false;
        drop(app.browser_command(crate::browser::Command::Close(index)));
    }
    if app.browser.saved.tabs.len() == 1 && app.browser.saved.tabs[0].url.is_empty() {
        app.browser.saved.tabs[0].container = None;
    }
    app.browser
        .closed
        .retain(|tab| tab.container != Some(container));
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn windows() -> (Windows, window::Id, window::Id) {
        let a = window::Id::unique();
        let b = window::Id::unique();
        let first = crate::browser::browser_tests::app();
        let mut second = crate::browser::browser_tests::app();
        second.browser.saved = first.browser.saved.clone();
        second
            .browser
            .container_routes
            .clone_from(&first.browser.container_routes);
        let prefs = preferences(&first.browser.saved);
        let mut apps = BTreeMap::new();
        apps.insert(a, first);
        apps.insert(b, second);
        (
            Windows {
                retiring_notifications: 0,
                chooser: None,
                instance: None,
                removals: Vec::new(),
                badges: BTreeMap::new(),
                activation: Default::default(),
                apps,
                local_claims: BTreeMap::new(),
                preferences: prefs,
                local_copy_urls: std::collections::BTreeSet::new(),
                #[cfg(feature = "center")]
                agent: None,
            },
            a,
            b,
        )
    }
    #[test]
    fn the_pdf_preview_choice_reaches_every_window() {
        let (mut windows, a, b) = windows();
        windows
            .apps
            .get_mut(&a)
            .expect("app")
            .browser
            .saved
            .external_pdfs = true;
        windows.sync_preferences();
        assert!(windows.apps[&b].browser.saved.external_pdfs);
    }

    #[test]
    fn closing_the_last_regular_window_does_not_prune_kept_copies() {
        let (mut windows, a, b) = windows();
        windows.apps.remove(&b);
        let root = crate::local_copies::root();
        let src_dir = std::env::temp_dir().join(format!("enzim-last-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src_dir);
        std::fs::create_dir_all(&src_dir).expect("fixture");
        let doc = src_dir.join("keep.txt");
        std::fs::write(&doc, "hello").expect("write");
        let kept = crate::local_copies::keep(&root, &doc, &[]).expect("keep");
        let uri = crate::desktop_files::file_uri(&doc).expect("uri");
        windows.apps.get_mut(&a).expect("app").browser.saved.tabs[0].url = uri;
        windows.local_copy_urls = windows.collect_local_copy_urls();

        let private = window::Id::unique();
        let mut private_app = crate::browser::browser_tests::app();
        private_app.browser.private = true;
        windows.apps.insert(private, private_app);

        let _ = windows.update(Event::Close(a));
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!(
            kept.exists(),
            "closing the last regular window must not prune kept copies"
        );

        let _ = std::fs::remove_dir_all(&src_dir);
        let _ = std::fs::remove_dir_all(kept.parent().expect("kept dir"));
    }

    #[test]
    fn imported_history_and_bookmark_paths_reach_regular_windows_but_not_private_windows() {
        use crate::{
            browser::{Command, import_page::ImportCommand},
            imports::{Bookmark, Family, Options, Preview, Source},
        };
        use std::sync::Arc;
        let root = std::env::temp_dir().join(format!(
            "enzim-import-windows-{}-{}",
            std::process::id(),
            crate::browser::next_tab_key()
        ));
        enzui_security::secure_dir::ensure_private_dir(&root).expect("private fixture");
        let path = root.join("history.sqlite");
        let (mut windows, first, second) = windows();
        for app in windows.apps.values_mut() {
            app.browser.history_store = crate::history::Store::open(Some(&path));
        }
        let private = window::Id::unique();
        let mut app = crate::browser::browser_tests::app();
        app.browser.private = true;
        windows.apps.insert(private, app);
        let visits = vec![crate::history::Visit {
            id: 0,
            url: "https://example.org/imported".into(),
            title: "Imported page".into(),
            visited_at: 1_700_000_000_123,
            container: None,
        }];
        assert_eq!(
            crate::history::Store::open(Some(&path))
                .import_visits(&visits)
                .expect("history worker"),
            1
        );
        let data = Arc::new(Preview {
            folders: Vec::new(),
            source: Source {
                family: Some(Family::Firefox),
                browser: "Firefox".into(),
                name: "Work".into(),
                path: "/unused".into(),
            },
            bookmarks: vec![Bookmark {
                url: "https://example.org/imported".into(),
                title: "Imported bookmark".into(),
                folders: vec!["Research".into()],
            }],
            history: visits,
            engines: Vec::new(),
            notes: Vec::new(),
        });
        windows
            .apps
            .get_mut(&first)
            .expect("source")
            .browser
            .importing
            .generation = 3;
        let _ = windows.update(Event::App(
            first,
            Message::Chrome(Command::Import(ImportCommand::Applied(
                3,
                data,
                Options::default(),
                Ok(1),
            ))),
        ));
        for id in [first, second] {
            let app = &windows.apps[&id];
            assert_eq!(app.browser.saved.history.len(), 1);
            assert_eq!(app.browser.saved.bookmarks.len(), 1);
            assert_eq!(
                app.browser.saved.bookmark_folders["https://example.org/imported"],
                ["Imported from Firefox · Work", "Research"]
            );
        }
        assert!(windows.apps[&private].browser.saved.history.is_empty());
        assert!(windows.apps[&private].browser.saved.bookmarks.is_empty());
        drop(windows);
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn an_empty_saved_window_opens_with_a_tab_or_not_at_all() {
        use crate::browser::web_apps_ui;
        let (mut windows, private, other) = windows();
        windows.apps.remove(&other);
        windows.apps.get_mut(&private).unwrap().browser.private = true;
        web_apps_ui::add_waiting(&Default::default());
        let _ = windows.open_window(private, false, None, None, None, None);
        assert_eq!(windows.apps.len(), 2);

        let mut app = crate::browser::browser_tests::app();
        app.browser.restore_window(Default::default());
        assert_eq!(app.browser.saved.tabs.len(), 1);
    }

    #[test]
    fn local_copy_urls_span_all_normal_windows_and_reopenable_closed_tabs() {
        let mut windows = Windows {
            retiring_notifications: 0,
            chooser: None,
            instance: None,
            removals: Vec::new(),
            badges: BTreeMap::new(),
            activation: Default::default(),
            preferences: serde_json::Value::Null,
            local_copy_urls: std::collections::BTreeSet::new(),
            apps: BTreeMap::new(),
            local_claims: BTreeMap::new(),
            #[cfg(feature = "center")]
            agent: None,
        };
        let mut app_a = crate::browser::browser_tests::app();
        app_a.browser.saved.tabs[0].url = "file:///run/flatpak/doc/a1/one.pdf".into();
        let mut closed_tab = app_a.browser.saved.tabs[0].clone();
        closed_tab.url = "file:///run/flatpak/doc/b2/closed.pdf".into();
        app_a.browser.closed.push(closed_tab);

        let mut app_b = crate::browser::browser_tests::app();
        app_b.browser.saved.tabs[0].url = "file:///run/flatpak/doc/c3/two.pdf".into();

        let mut private_app = crate::browser::browser_tests::app();
        private_app.browser.private = true;
        private_app.browser.saved.tabs[0].url = "file:///run/flatpak/doc/p4/private.pdf".into();

        let [id_a, id_b, id_p] = [
            window::Id::unique(),
            window::Id::unique(),
            window::Id::unique(),
        ];
        windows.apps.insert(id_a, app_a);
        windows.apps.insert(id_b, app_b);
        windows.apps.insert(id_p, private_app);

        let urls = windows.collect_local_copy_urls();
        assert!(urls.contains("file:///run/flatpak/doc/a1/one.pdf"));
        assert!(urls.contains("file:///run/flatpak/doc/b2/closed.pdf"));
        assert!(urls.contains("file:///run/flatpak/doc/c3/two.pdf"));
        assert!(!urls.contains("file:///run/flatpak/doc/p4/private.pdf"));

        // Navigating away drops the URL so pruning can delete its copy.
        windows.apps.get_mut(&id_b).unwrap().browser.saved.tabs[0].url =
            "https://example.org/".into();
        let after_nav = windows.collect_local_copy_urls();
        assert!(!after_nav.contains("file:///run/flatpak/doc/c3/two.pdf"));
        assert!(after_nav.contains("file:///run/flatpak/doc/b2/closed.pdf"));

        // Only a web app is left, and the session still has the tabs.
        let mut last = windows.apps.remove(&id_a).expect("window");
        last.browser.saved.tabs[0].url = "file:///run/flatpak/doc/d5/kept.pdf".into();
        crate::browser::web_apps_ui::note_tabs(1, &last.browser.saved, Vec::new());
        assert!(
            windows
                .collect_local_copy_urls()
                .contains("file:///run/flatpak/doc/d5/kept.pdf")
        );
    }
}
