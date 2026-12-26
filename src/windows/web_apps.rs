//! Windows of web apps: opening and raising them, and what they ask of the
//! normal windows.
use super::{Event, Windows, copy_preferences, open_with, preferences};
use crate::browser::web_apps_ui::{self, Out};
use crate::web_apps::{self, Request, WebApp, launcher};
use crate::{App, Message};
use enzui_core::activation::{ActivationContext, ActivationResponse};
use iced::{Task, window};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Debug)]
pub(crate) enum WebAppEvent {
    /// A token of the window that was clicked, for the one to bring forward.
    Raise(window::Id, Arc<Mutex<Option<ActivationResponse>>>),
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
        self.apps.is_empty() && self.retiring_notifications == 0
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
        (
            id,
            Task::batch([opened, task.map(move |message| Event::App(id, message))]),
        )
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
        let Request::Open(id) = request;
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
            })
            .collect();
        self.share_web_app_changes();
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
        }
    }
}
