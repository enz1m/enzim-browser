//! Windows of web apps: opening and raising them, what they ask of the normal
//! windows, and removing an app.
use super::{Event, Windows, copy_preferences, open_with, preferences};
use crate::browser::web_apps_ui::{self, Out};
use crate::web_apps::{self, Request, Scope, WebApp, launcher};
use crate::webview::WebViewService;
use crate::webview_native::BrowserAction;
use crate::{App, Message};
use enzui_core::activation::{ActivationContext, ActivationResponse};
use enzui_core::launcher_badge::{BadgeState, LauncherBadge};
use iced::{Task, window};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Debug)]
pub(crate) enum WebAppEvent {
    /// A token of the window that was clicked, for the one to bring forward.
    Raise(window::Id, Arc<Mutex<Option<ActivationResponse>>>),
    /// The app's windows are closed and the engine can start.
    Clear(String),
    Cleared(String, Result<(), String>),
    Removed(String, Result<(), String>),
}

/// An app on its way out.
pub(super) struct Removal {
    id: String,
    name: String,
    site: String,
    origin: String,
    container: Option<u64>,
    /// Nothing is deleted besides the app without one.
    scope: Option<Scope>,
    host: Option<RefCell<WebViewService>>,
}

static FAILURE: Mutex<Option<String>> = Mutex::new(None);

/// Why the removal this process was started for did not work.
pub(crate) fn removal_failure() -> Option<String> {
    FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

fn tab(url: String, container: Option<u64>) -> crate::browser::TabInfo {
    crate::browser::TabInfo {
        local_documents: Vec::new(),
        key: crate::browser::next_tab_key(),
        favicon: None,
        page_copy: None,
        title: crate::browser::site_name(&url),
        url,
        pinned: false,
        group: None,
        container,
    }
}

impl Windows {
    /// A window with the tabs of the session, for launches and links meant for
    /// normal tabs.
    pub(super) fn normal_window(&self) -> Option<window::Id> {
        self.apps
            .iter()
            .find(|(_, app)| !app.browser.private && !app.popup_window)
            .map(|(id, _)| *id)
    }

    pub(super) fn finished(&self) -> bool {
        self.apps.is_empty() && self.retiring_notifications == 0 && self.removals.is_empty()
    }

    /// Opens the saved session, when only web apps run.
    pub(super) fn open_session_window(&mut self) -> (window::Id, Task<Event>) {
        let (mut app, task) = App::boot_session(&[]);
        if let Some(source) = self.apps.values().find(|app| !app.browser.private) {
            copy_preferences(&source.browser.shared_saved(), &mut app.browser.saved);
            app.browser
                .container_routes
                .clone_from(&source.browser.container_routes);
        }
        let (id, opened) = super::open_first(&app);
        self.insert(id, app);
        let opened = self.restore_windows(id, opened);
        (
            id,
            Task::batch([opened, task.map(move |message| Event::App(id, message))]),
        )
    }

    /// Opens the other windows of the saved session, and then, in front of
    /// them, the `first` one with `opened`.
    pub(super) fn restore_windows(
        &mut self,
        first: window::Id,
        opened: Task<Event>,
    ) -> Task<Event> {
        let Some(source) = self.apps.get(&first) else {
            return opened;
        };
        if source.browser.private || source.welcome.is_some() {
            return opened;
        }
        let preferences = source.browser.shared_saved().into_owned();
        let routes = source.browser.container_routes.clone();
        web_apps_ui::forget_blank_windows();
        let wait = web_apps_ui::windows_waiting() && crate::startup::interrupted();
        let mut windows = Vec::new();
        let mut tasks = Vec::new();
        while web_apps_ui::windows_waiting() {
            let (theme, theme_task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
            let mut app = App::with_browser(
                theme.theme().clone(),
                crate::browser::Browser::load_with_privacy(false),
            );
            let Some(window) = web_apps_ui::claim_window(app.browser.session_window) else {
                break;
            };
            app.theme = theme;
            app.browser_mode = true;
            copy_preferences(&preferences, &mut app.browser.saved);
            app.browser.container_routes.clone_from(&routes);
            app.browser.restore_window(window);
            if wait {
                app.browser.leave_tabs_unloaded();
            }
            app.address
                .clone_from(&app.browser.saved.tabs[app.browser.saved.active].url);
            let navigation = app.launch_navigation();
            let (id, window) = super::open();
            self.insert(id, app);
            windows.push(window);
            tasks.extend([
                theme_task.map(move |event| Event::App(id, Message::Theme(event))),
                navigation.map(move |message| Event::App(id, message)),
            ]);
        }
        tasks.push(Task::batch(windows).chain(opened));
        Task::batch(tasks)
    }

    fn insert(&mut self, id: window::Id, mut app: App) {
        app.window_id = Some(id);
        if self.preferences.is_null() {
            self.preferences = preferences(&app.browser.shared_saved());
        }
        self.apps.insert(id, app);
        let single = self.apps.len() == 1;
        for app in self.apps.values_mut() {
            app.allow_quiet = single;
        }
    }

    /// A browser without tabs of its own: for an app's window, or for work
    /// that needs no window.
    fn bare(&self) -> (App, Task<Message>) {
        let (theme, theme_task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
        let mut next = App::with_browser(
            theme.theme().clone(),
            crate::browser::Browser::load_with_privacy(false),
        );
        next.theme = theme;
        next.browser_mode = true;
        next.popup_window = true;
        next.browser.borrows_session = true;
        next.browser.library = None;
        next.browser.downloads = crate::downloads::Store::default();
        next.browser.saved.groups.clear();
        next.browser.saved.tab_order.clear();
        if let Some(source) = self.apps.values().find(|app| !app.browser.private) {
            copy_preferences(&source.browser.shared_saved(), &mut next.browser.saved);
            next.browser
                .container_routes
                .clone_from(&source.browser.container_routes);
        }
        (next, theme_task.map(Message::Theme))
    }

    fn open_web_app(
        &mut self,
        mut app: WebApp,
        container: Option<u64>,
        url: Option<String>,
    ) -> Task<Event> {
        let (mut next, theme) = self.bare();
        let exists = |id: Option<u64>| {
            id.is_none_or(|id| next.browser.saved.containers.iter().any(|c| c.id == id))
        };
        if !exists(app.container)
            && let Ok(updated) = web_apps::update(&app.id, |app| {
                app.container = None;
                app.own_container = None;
            })
        {
            app = updated;
        }
        let container = container.filter(|id| exists(Some(*id)));
        // A removal of another app must leave alone, or name, what this one
        // saves there.
        match web_apps::update(&app.id, |app| {
            app.opened_in.insert(container);
        }) {
            Ok(updated) => app = updated,
            Err(error) => return self.tell(&error, None),
        }
        if let Some(id) = container {
            web_apps::share_containers(&[id].into(), Some(&app.id));
        }
        let url = url.unwrap_or_else(|| app.start_url.clone());
        next.browser.saved.tabs = vec![tab(url.clone(), container)];
        next.browser.saved.active = 0;
        next.browser.sleeping = vec![None];
        // An app on this computer or the local network was installed from there.
        if let Some(origin) = crate::browser::local::network_origin(&app.start_url) {
            next.browser.local_grants.push((container, origin));
        }
        next.address = url;
        let launcher = app.launcher_id();
        next.browser.become_web_app(app, container, true);
        next.publish_look();
        next.appearance_own_read();
        let corners = next.appearance_corners();
        let (id, opened) = open_with(
            crate::browser::popups::popup_window_size(Some(web_apps_ui::PAGE)),
            iced::Size::new(360., 300.),
            None,
            Some(&launcher),
        );
        self.insert(id, next);
        let credentials = Task::done(Message::Chrome(crate::browser::Command::Credential(
            crate::browser::credentials_ui::CredentialCommand::Initialize,
        )));
        Task::batch([
            opened,
            Task::batch([theme, corners, credentials, Task::done(Message::BrowserGo)])
                .map(move |message| Event::App(id, message)),
        ])
    }

    pub(super) fn web_app_request(
        &mut self,
        request: Request,
        context: Option<ActivationContext>,
    ) -> Task<Event> {
        let id = match request {
            Request::Remove { id, delete } => return self.remove_web_app(id, delete),
            Request::Open(id) | Request::Ask(id) => id,
        };
        let app = match web_apps::find(&id) {
            Ok(Some(app)) => app,
            Ok(None) => {
                // The launcher outlived the browser's data.
                let launcher = web_apps::launcher_id(&id);
                return Task::batch([
                    self.tell("This web app is no longer installed.", context),
                    Task::perform(
                        async move { launcher::uninstall(&launcher).await },
                        |result| {
                            if let Err(error) = result {
                                eprintln!("The launcher could not be removed: {error}");
                            }
                        },
                    )
                    .discard(),
                ]);
            }
            Err(error) => return self.tell(&error, context),
        };
        let open = self.apps.iter().find(|(_, window)| {
            window.browser.web_app.as_ref().is_some_and(|window| {
                window.root && window.app.id == id && window.container == app.container
            })
        });
        if let Some((window, _)) = open {
            return crate::instance::raise(*window, context);
        }
        let container = app.container;
        self.open_web_app(app, container, None)
    }

    /// Says something in a normal window, opening one if there is none.
    fn tell(&mut self, error: &str, context: Option<ActivationContext>) -> Task<Event> {
        let (id, task) = match self.normal_window() {
            Some(id) => (id, crate::instance::raise(id, context)),
            None => self.open_session_window(),
        };
        if let Some(app) = self.apps.get_mut(&id) {
            app.browser.toasts.error("web-app", error);
        }
        task
    }

    /// What the windows asked for since the last update.
    pub(super) fn web_app_requests(&mut self) -> Task<Event> {
        let asked: Vec<_> = self
            .apps
            .iter_mut()
            .flat_map(|(id, app)| {
                std::mem::take(&mut app.web_app_out)
                    .into_iter()
                    .map(|out| (*id, out))
            })
            .collect();
        let tasks: Vec<_> = asked
            .into_iter()
            .map(|(source, out)| match out {
                Out::Open {
                    app,
                    container,
                    url,
                } => self.open_web_app(*app, container, url),
                Out::Visit { url, container } => self.visit(source, &url, container),
                Out::Remove { id, delete } => self.remove_web_app(id, delete),
            })
            .collect();
        self.share_web_app_changes();
        self.show_badges();
        Task::batch(tasks)
    }

    fn visit(&mut self, source: window::Id, url: &str, container: Option<u64>) -> Task<Event> {
        let (id, shown) = match self.normal_window() {
            Some(id) => (id, self.raise_from(source, id)),
            None => self.open_session_window(),
        };
        let Some(app) = self.apps.get_mut(&id) else {
            return shown;
        };
        let task = app.update(Message::Chrome(crate::browser::Command::ExternalVisitIn(
            url.to_owned(),
            container,
        )));
        Task::batch([shown, task.map(move |message| Event::App(id, message))])
    }

    fn raise_from(&mut self, source: window::Id, target: window::Id) -> Task<Event> {
        match self.activation.request(source, Instant::now()) {
            Ok((_, response)) => response.map(move |response| {
                Event::WebApp(WebAppEvent::Raise(
                    target,
                    Arc::new(Mutex::new(Some(response))),
                ))
            }),
            Err(_) => window::gain_focus(target),
        }
    }

    /// Passes settings changed in one window on to the app's other windows.
    fn share_web_app_changes(&mut self) {
        let changed: Vec<WebApp> = self
            .apps
            .values_mut()
            .filter_map(|app| app.browser.web_app.as_mut())
            .filter_map(|window| std::mem::take(&mut window.changed).then(|| window.app.clone()))
            .collect();
        for app in changed {
            for window in self.apps.values_mut().filter(|window| {
                window
                    .browser
                    .web_app
                    .as_ref()
                    .is_some_and(|window| window.app.id == app.id && window.app != app)
            }) {
                window.take_web_app_change(&app);
            }
        }
    }

    fn show_badges(&mut self) {
        let mut wanted: BTreeMap<String, BadgeState> = BTreeMap::new();
        for window in self
            .apps
            .values()
            .filter_map(|app| app.browser.web_app.as_ref())
            .filter(|window| window.root)
        {
            let state = wanted.entry(window.app.launcher_id()).or_default();
            if window.badge > 0 {
                state.count = Some(state.count.unwrap_or(0) + window.badge);
            } else if window.badge < 0 {
                state.urgent = true;
            }
        }
        for (launcher, state) in &wanted {
            if let Some(badge) = self.badges.get_mut(launcher) {
                badge.set(*state);
            } else if *state != BadgeState::default() {
                let mut badge = LauncherBadge::new(launcher);
                badge.set(*state);
                self.badges.insert(launcher.clone(), badge);
            }
        }
        // Dropping a badge clears it.
        self.badges
            .retain(|launcher, _| wanted.contains_key(launcher));
    }

    /// Closes the windows of web apps in a container that is going away.
    pub(super) fn close_web_apps_in(&mut self, container: u64) -> Task<Event> {
        self.close_web_apps(|window| window.container == Some(container))
    }

    fn close_web_apps(&mut self, which: impl Fn(&web_apps_ui::AppWindow) -> bool) -> Task<Event> {
        let windows: Vec<_> = self
            .apps
            .iter()
            .filter(|(_, app)| app.browser.web_app.as_deref().is_some_and(&which))
            .map(|(id, _)| *id)
            .collect();
        Task::batch(windows.into_iter().map(|id| self.handle(Event::Close(id))))
    }

    fn remove_web_app(&mut self, id: String, delete: Option<String>) -> Task<Event> {
        if self.removals.iter().any(|removal| removal.id == id) {
            return Task::none();
        }
        let apps = match web_apps::load() {
            Ok(apps) => apps,
            Err(error) => return self.removal_failed(error),
        };
        let mut removal = Removal {
            id: id.clone(),
            name: String::new(),
            site: String::new(),
            origin: String::new(),
            container: None,
            scope: None,
            host: None,
        };
        if let Some(app) = apps.iter().find(|app| app.id == id) {
            removal.name.clone_from(&app.name);
            removal.site = app.site();
            removal.origin = app.origin();
            removal.container = app.container;
            if let Some(agreed) = delete {
                let named = |browser: &crate::browser::Browser| {
                    let containers = &browser.saved.containers;
                    let container = containers.iter().find(|c| Some(c.id) == app.container);
                    container.map(|container| container.name.clone())
                };
                let open = self.apps.values().find(|app| !app.browser.private);
                let container = match open {
                    Some(app) => named(&app.browser),
                    // Reads the tabs of the saved session as well.
                    None => named(&self.bare().0.browser),
                };
                let mut used = web_apps_ui::kept_containers();
                used.extend(
                    self.apps
                        .values()
                        .filter(|app| !app.browser.private && app.browser.web_app.is_none())
                        .flat_map(|app| {
                            app.browser
                                .saved
                                .tabs
                                .iter()
                                .filter_map(|tab| tab.container)
                        }),
                );
                let scope = web_apps::scope(app, &apps, &used);
                if web_apps::agreed(app, &scope, container.as_deref()) != agreed {
                    return self.removal_failed(web_apps::CHANGED.into());
                }
                removal.scope = Some(scope);
            }
        }
        let clears = matches!(removal.scope, Some(Scope::Domain(_) | Scope::Container(_)));
        // Before the last window closes, so that the program stays.
        self.removals.push(removal);
        let closed = self.close_web_apps(|window| window.app.id == id);
        let next = if clears {
            Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(crate::startup::renderer_probe::wait).await;
                },
                move |()| Event::WebApp(WebAppEvent::Clear(id)),
            )
        } else {
            self.uninstall(id)
        };
        Task::batch([closed, next])
    }

    fn uninstall(&self, id: String) -> Task<Event> {
        let storage = self
            .removals
            .iter()
            .find(|removal| removal.id == id)
            .and_then(|removal| match removal.scope {
                Some(Scope::Container(container)) => Some(crate::profiles::storage_name(container)),
                _ => None,
            });
        let launcher = web_apps::launcher_id(&id);
        Task::perform(
            async move {
                if let Some(storage) = storage {
                    crate::webview_native::remove_profile_storage(storage).await?;
                }
                launcher::uninstall(&launcher).await
            },
            move |result| Event::WebApp(WebAppEvent::Removed(id, result)),
        )
    }

    fn clear(&mut self, id: String) -> Task<Event> {
        let Some(index) = self.removals.iter().position(|removal| removal.id == id) else {
            return Task::none();
        };
        let container = self.removals[index].container;
        let (mut app, _) = self.bare();
        if !container.is_none_or(|id| app.browser.saved.containers.iter().any(|c| c.id == id)) {
            // The container is gone, and what the app saved with it.
            return self.uninstall(id);
        }
        if matches!(self.removals[index].scope, Some(Scope::Container(_))) {
            for window in self.apps.values_mut().filter(|app| !app.browser.private) {
                window.clear_page_copies(container);
            }
        }
        let (job, receiver) = crate::native_jobs::Job::new();
        let started = app.profile_for_container(container).and_then(|profile| {
            let mut host = WebViewService::new();
            host.profile = profile;
            host.open_native();
            host.hide_view();
            let action = match self.removals[index].scope {
                Some(Scope::Container(_)) => BrowserAction::ClearDataJob {
                    data: enzui_webkit::page::WebsiteData::ALL,
                    since: None,
                    job,
                },
                _ => BrowserAction::RemoveSite {
                    domain: self.removals[index].site.clone(),
                    origin: self.removals[index].origin.clone(),
                    job,
                },
            };
            let (Some(native), Some(view)) = (&host.native, host.live_view) else {
                return Err(host
                    .native_error
                    .take()
                    .unwrap_or_else(|| "The web engine did not start.".into()));
            };
            native.browse(&host.router, view, action)?;
            Ok(host)
        });
        match started {
            Ok(host) => {
                self.removals[index].host = Some(RefCell::new(host));
                Task::perform(crate::native_jobs::receive(receiver), move |result| {
                    Event::WebApp(WebAppEvent::Cleared(id, result.map(|_| ())))
                })
            }
            Err(error) => self.web_app_event(WebAppEvent::Cleared(id, Err(error))),
        }
    }

    /// Lets the engine work for a removal while no window does.
    pub(super) fn pump_removals(&self) {
        if self.removals.is_empty() {
            return;
        }
        crate::webview_native::pump_main_thread();
        for host in self
            .removals
            .iter()
            .filter_map(|removal| removal.host.as_ref())
        {
            host.borrow_mut().ingest_native();
        }
    }

    pub(super) fn web_app_event(&mut self, event: WebAppEvent) -> Task<Event> {
        match event {
            WebAppEvent::Raise(target, response) => {
                let response = response
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take();
                let context = response
                    .and_then(|response| self.activation.finish(response, Instant::now()).ok());
                crate::instance::raise(target, context)
            }
            WebAppEvent::Clear(id) => self.clear(id),
            WebAppEvent::Cleared(id, result) => {
                if let Some(removal) = self.removals.iter_mut().find(|removal| removal.id == id) {
                    removal.host = None;
                }
                match result {
                    Ok(()) => self.uninstall(id),
                    Err(error) => self.web_app_event(WebAppEvent::Removed(id, Err(error))),
                }
            }
            WebAppEvent::Removed(id, result) => self.removed(&id, result),
        }
    }

    fn removed(&mut self, id: &str, result: Result<(), String>) -> Task<Event> {
        let Some(index) = self.removals.iter().position(|removal| removal.id == id) else {
            return Task::none();
        };
        let removal = self.removals.remove(index);
        let result = result.and_then(|()| {
            web_apps::edit(|apps| {
                apps.retain(|app| app.id != id);
                Ok(())
            })
        });
        if let Err(error) = result {
            let name = if removal.name.is_empty() {
                "The web app"
            } else {
                &removal.name
            };
            return self.removal_failed(format!("{name} could not be removed: {error}"));
        }
        let mut closed = Task::none();
        if let Some(Scope::Container(container)) = removal.scope {
            closed = self.close_web_apps_in(container);
            if let Some(app) = self.apps.values_mut().find(|app| !app.browser.private) {
                app.forget_container(container);
                self.sync_preferences();
            } else {
                self.bare().0.forget_container(container);
            }
        }
        if let Some(id) = self.normal_window()
            && let Some(app) = self.apps.get_mut(&id)
            && !removal.name.is_empty()
        {
            app.browser
                .toasts
                .done(format!("{} was removed.", removal.name));
        }
        Task::batch([closed, self.leave()])
    }

    fn removal_failed(&mut self, error: String) -> Task<Event> {
        if let Some(app) = self
            .normal_window()
            .or_else(|| self.apps.keys().next().copied())
            .and_then(|id| self.apps.get_mut(&id))
        {
            app.browser.toasts.error("web-app", error);
        } else {
            *FAILURE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error);
        }
        self.leave()
    }

    fn leave(&self) -> Task<Event> {
        if self.finished() {
            iced::exit()
        } else {
            Task::none()
        }
    }
}
