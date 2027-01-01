//! Websites as apps: the question that installs one, and what the window of an
//! installed one shows and allows.

use super::*;
use crate::site_permissions::Choice;
use crate::web_apps::{self, WebApp, manifest};
use enzui_theme::text_scale::ui_px;
use enzui_widgets::button::{ButtonKind, ButtonSize, enz_button};
use enzui_widgets::preferences_row::enz_preferences_row;
use iced::widget::{Space, column, container, row, text};

/// The page area of a new app window, in CSS pixels.
pub(crate) const PAGE: (u32, u32) = (1180, 760);
const ICON_ROW: f32 = 4.0;

#[derive(Debug, Clone)]
pub(crate) enum WebAppCommand {
    LauncherAvailable(bool),
    /// Asks how to install the page on show. Only a control of the browser
    /// sends this, never a page.
    Install,
    Name(String),
    Place(usize),
    Confirm,
    OpenNormally,
    Installed(
        Box<WebApp>,
        Option<crate::profiles::Container>,
        Result<bool, String>,
    ),
    /// Another window of this app, in a container or in none.
    OpenIn(Option<u64>),
    /// The place in the list of containers it opens in from now on.
    Default(usize),
    Extension(String, bool),
    /// Back to the app's first page.
    Home,
    RemoveAsk(String),
    RemoveData(bool),
    RemoveConfirm,
}

fn w(command: WebAppCommand) -> Message {
    c(Command::WebApp(command))
}

/// What a window asks the others for.
pub(crate) enum Out {
    Open {
        app: Box<WebApp>,
        container: Option<u64>,
        url: Option<String>,
    },
    /// A tab in a normal window.
    Visit {
        url: String,
        container: Option<u64>,
    },
    Remove {
        id: String,
        delete: Option<String>,
    },
}

/// The web app a window belongs to. While it does, `Saved` holds the app's own
/// permissions and extensions; the browser's are kept here.
pub(crate) struct AppWindow {
    pub(crate) app: WebApp,
    pub(crate) container: Option<u64>,
    /// Not a window its page opened, such as a sign-in.
    pub(crate) root: bool,
    pub(crate) badge: i64,
    /// The app's settings changed here, and its other windows have the old.
    pub(crate) changed: bool,
    shared_permissions: Vec<Choice>,
    shared_extensions: crate::extensions::Registry,
}

/// The normal windows of the session. Every window saves the whole session
/// from here, and those without a tab strip leave these tabs as they are.
#[derive(Default)]
struct KeptTabs {
    windows: Vec<KeptWindow>,
    downloads: Vec<crate::downloads::Archive>,
    /// What each window without a tab strip has downloaded.
    borrowed: std::collections::BTreeMap<u64, Vec<crate::downloads::Archive>>,
}
#[derive(Clone)]
struct KeptWindow {
    /// The window that shows the tabs; `None` when they wait to be opened.
    shown: Option<u64>,
    /// The person closed it as the last one; it waits only until another
    /// normal window takes its place.
    closed: bool,
    saved: SavedWindow,
    /// What only this window has downloaded.
    downloads: Vec<crate::downloads::Archive>,
}
impl KeptWindow {
    fn blank(&self) -> bool {
        self.saved.groups.is_empty()
            && self
                .saved
                .tabs
                .iter()
                .all(|tab| tab.url.is_empty() && !tab.pinned && tab.container.is_none())
    }
}
static KEPT: std::sync::Mutex<Option<KeptTabs>> = std::sync::Mutex::new(None);

fn kept() -> std::sync::MutexGuard<'static, Option<KeptTabs>> {
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn window_of(saved: &Saved) -> SavedWindow {
    SavedWindow {
        tabs: saved.tabs.clone(),
        active: saved.active,
        groups: saved.groups.clone(),
        tab_order: saved.tab_order.clone(),
        delegated_tabs: saved.delegated_tabs.clone(),
    }
}

/// Leaves out windows with nothing but new tabs, unless there is no other.
fn worth_keeping(windows: &mut Vec<KeptWindow>) {
    if windows.iter().all(KeptWindow::blank) {
        windows.truncate(1);
    } else {
        windows.retain(|window| !window.blank());
    }
}

impl KeptTabs {
    fn read(saved: &Saved) -> Self {
        Self {
            windows: std::iter::once(window_of(saved))
                .chain(saved.windows.iter().cloned())
                .map(|saved| KeptWindow {
                    shown: None,
                    closed: false,
                    saved,
                    downloads: Vec::new(),
                })
                .collect(),
            downloads: saved.downloads.clone(),
            borrowed: Default::default(),
        }
    }

    fn note(&mut self, window: u64, saved: &Saved, downloads: Vec<crate::downloads::Archive>) {
        self.downloads.clone_from(&saved.downloads);
        let next = KeptWindow {
            shown: Some(window),
            closed: false,
            saved: window_of(saved),
            downloads,
        };
        match self.windows.iter_mut().find(|w| w.shown == Some(window)) {
            Some(known) => *known = next,
            None => self.windows.push(next),
        }
    }

    fn write(&self, saved: &mut Saved) {
        let mut windows = self.windows.clone();
        worth_keeping(&mut windows);
        let mut windows = windows.into_iter().map(|window| window.saved);
        let first = windows.next().unwrap_or_default();
        saved.windows = windows.collect();
        saved.tabs = first.tabs;
        saved.active = first.active;
        saved.groups = first.groups;
        saved.tab_order = first.tab_order;
        saved.delegated_tabs = first.delegated_tabs;
        let own = || {
            self.windows
                .iter()
                .map(|window| &window.downloads)
                .chain(self.borrowed.values())
                .flatten()
        };
        saved.downloads.clone_from(&self.downloads);
        saved
            .downloads
            .retain(|listed| !own().any(|download| download.supersedes(listed)));
        for download in own() {
            if !saved.downloads.contains(download) {
                saved.downloads.push(download.clone());
            }
        }
    }

    /// Gives the next tabs that wait to be opened to `window`.
    fn claim(&mut self, window: u64) -> Option<SavedWindow> {
        if self.windows.iter().all(|window| window.shown.is_none()) {
            worth_keeping(&mut self.windows);
        }
        let waiting = self.windows.iter_mut().find(|w| w.shown.is_none())?;
        waiting.shown = Some(window);
        Some(waiting.saved.clone())
    }

    /// The last normal window stays, to open again with the browser.
    fn closed(&mut self, window: u64, last: bool) {
        self.borrowed.remove(&window);
        if last {
            for kept in &mut self.windows {
                if kept.shown == Some(window) {
                    kept.shown = None;
                    kept.closed = true;
                    kept.downloads.clear();
                }
            }
        } else {
            self.windows.retain(|kept| kept.shown != Some(window));
        }
    }
}

/// Notes the tabs read from disk, unless a normal window already did.
pub(super) fn note_first_tabs(saved: &Saved) {
    kept().get_or_insert_with(|| KeptTabs::read(saved));
}

/// Adds the windows of `saved` to those that wait to be opened.
#[cfg(test)]
pub(crate) fn add_waiting(saved: &Saved) {
    kept()
        .get_or_insert_with(KeptTabs::default)
        .windows
        .extend(KeptTabs::read(saved).windows);
}

pub(crate) fn note_tabs(window: u64, saved: &Saved, downloads: Vec<crate::downloads::Archive>) {
    kept()
        .get_or_insert_with(KeptTabs::default)
        .note(window, saved, downloads);
}

pub(super) fn note_borrowed(window: u64, downloads: Vec<crate::downloads::Archive>) {
    kept()
        .get_or_insert_with(KeptTabs::default)
        .borrowed
        .insert(window, downloads);
}

pub(super) fn restore_tabs(saved: &mut Saved) {
    kept().get_or_insert_with(KeptTabs::default).write(saved);
}

/// The next window of the saved session that is not open, now shown by `window`.
pub(crate) fn claim_window(window: u64) -> Option<SavedWindow> {
    kept().as_mut()?.claim(window)
}

pub(crate) fn windows_waiting() -> bool {
    kept()
        .iter()
        .any(|kept| kept.windows.iter().any(|window| window.shown.is_none()))
}

/// Gives up waiting windows with nothing to show, now that another one is open.
pub(crate) fn forget_blank_windows() {
    if let Some(kept) = kept().as_mut() {
        kept.windows
            .retain(|window| window.shown.is_some() || !window.blank());
    }
}

/// Gives up the windows of the saved session that were not opened.
pub(crate) fn forget_waiting_windows() {
    if let Some(kept) = kept().as_mut() {
        kept.windows.retain(|window| window.shown.is_some());
    }
}

/// Gives up the last normal window the person closed, now that another one
/// is open.
pub(crate) fn forget_closed_window() {
    if let Some(kept) = kept().as_mut() {
        kept.windows
            .retain(|window| window.shown.is_some() || !window.closed);
    }
}

pub(crate) fn window_closed(window: u64, last: bool) {
    if let Some(kept) = kept().as_mut() {
        kept.closed(window, last);
    }
}

/// Lists downloads of an app's window with those of the last normal window.
pub(crate) fn keep_downloads(downloads: Vec<crate::downloads::Archive>) {
    kept()
        .get_or_insert_with(KeptTabs::default)
        .downloads
        .extend(downloads);
}

/// The containers the tabs of the session are in.
pub(crate) fn kept_containers() -> std::collections::BTreeSet<u64> {
    kept()
        .iter()
        .flat_map(|kept| &kept.windows)
        .flat_map(|window| window.saved.tabs.iter().filter_map(|tab| tab.container))
        .collect()
}

/// The local files the tabs of the session may need again.
pub(crate) fn kept_local_copy_urls() -> Vec<String> {
    kept()
        .iter()
        .flat_map(|kept| &kept.windows)
        .flat_map(|window| window.saved.tabs.iter().flat_map(TabInfo::local_copy_urls))
        .cloned()
        .collect()
}

impl Browser {
    pub(crate) fn become_web_app(&mut self, app: WebApp, container: Option<u64>, root: bool) {
        self.borrows_session = true;
        self.web_app = Some(Box::new(AppWindow {
            app,
            container,
            root,
            badge: 0,
            changed: false,
            shared_permissions: Vec::new(),
            shared_extensions: Default::default(),
        }));
        self.overlay_web_app();
    }

    /// Takes over what the list of apps says now, before the overlay.
    pub(crate) fn reread_web_app(&mut self) {
        if let Some(window) = &mut self.web_app
            && let Some(app) = web_apps::listed()
                .iter()
                .find(|app| app.id == window.app.id)
        {
            window.app = app.clone();
        }
    }

    /// Takes the browser's permissions and extensions out of `saved`, where
    /// they were just put, and puts the app's own there.
    pub(crate) fn overlay_web_app(&mut self) {
        let Some(window) = &mut self.web_app else {
            return;
        };
        let own = self
            .saved
            .extensions
            .for_web_app(&window.app.extensions, &window.app.origin());
        window.shared_extensions = std::mem::replace(&mut self.saved.extensions, own);
        window.shared_permissions = std::mem::replace(
            &mut self.saved.site_permissions,
            window.app.permissions.clone(),
        );
    }

    /// The settings all windows share, without what only this app has.
    pub(crate) fn shared_saved(&self) -> std::borrow::Cow<'_, Saved> {
        let Some(window) = &self.web_app else {
            return std::borrow::Cow::Borrowed(&self.saved);
        };
        let mut saved = self.saved.clone();
        saved.extensions.clone_from(&window.shared_extensions);
        saved
            .site_permissions
            .clone_from(&window.shared_permissions);
        std::borrow::Cow::Owned(saved)
    }

    /// Takes over settings of the app that changed in the list of apps.
    pub(crate) fn web_app_changed(&mut self, app: &WebApp) {
        let Some(window) = &mut self.web_app else {
            return;
        };
        self.saved.extensions.clone_from(&window.shared_extensions);
        self.saved
            .site_permissions
            .clone_from(&window.shared_permissions);
        window.app = app.clone();
        self.overlay_web_app();
    }

    pub(super) fn save_web_app_permissions(&mut self) {
        let Some(window) = &mut self.web_app else {
            return;
        };
        if window.app.permissions == self.saved.site_permissions {
            return;
        }
        let permissions = self.saved.site_permissions.clone();
        match web_apps::update(&window.app.id, |app| {
            app.permissions.clone_from(&permissions);
        }) {
            Ok(app) => {
                window.app = app;
                window.changed = true;
            }
            Err(error) => self.toasts.error("web-app", error),
        }
    }
}

/// The question that installs the page on show as an app.
pub(crate) struct Install {
    address: String,
    name: String,
    named: bool,
    /// The site has an icon the browser already shows.
    known: bool,
    start_url: String,
    icon: String,
    picture: Option<iced::widget::image::Handle>,
    parts: String,
    place: usize,
    busy: bool,
    error: String,
    declined: bool,
}

/// The question that removes an app.
pub(crate) struct Removal {
    id: String,
    name: String,
    sentence: String,
    /// What the sentence stands for.
    agreed: String,
    delete: bool,
}

/// An app has no user-created tabs or internal Browser pages.
fn allows(command: &Command) -> bool {
    use Command as C;
    match command {
        C::New
        | C::NewWindow
        | C::NewPrivateWindow
        | C::Cycle(_)
        | C::ToggleTabs
        | C::Immersive(_)
        | C::DropTabs(_)
        | C::DropVisibleTabs(..)
        | C::TopTabsMenu
        | C::StartGo
        | C::Layout(_)
        | C::Right(_)
        | C::Bookmark
        | C::Bookmarks(_)
        | C::Reopen
        | C::Duplicate(_)
        | C::Pin(_)
        | C::Close(_)
        | C::AskClose(_)
        | C::Group(_)
        | C::NewGroup
        | C::AssignGroup(..)
        | C::CloseGroup(_)
        | C::RemoveGroup(_)
        | C::Ungroup(_)
        | C::ChooseProfile
        | C::Import(_)
        | C::Settings(_)
        | C::Container(_)
        | C::FilesDropped(_)
        | C::TabContext(..)
        | C::ChromeContext(_)
        | C::GroupContext(..) => false,
        C::Extension(command) => {
            matches!(command, extensions_ui::ExtensionCommand::Refreshed(_))
        }
        C::Action(command) => !matches!(
            command,
            ActionCommand::SelectNth(_)
                | ActionCommand::MoveToWindow(_)
                | ActionCommand::CloseOthers(_)
                | ActionCommand::CloseAfter(_)
                | ActionCommand::ViewSource
                | ActionCommand::Reader
        ),
        C::Panel(panel) => !matches!(
            panel,
            Panel::New
                | Panel::Settings
                | Panel::History
                | Panel::Bookmarks
                | Panel::BookmarkEdit
                | Panel::Extensions
                | Panel::Shields
                | Panel::Theme
                | Panel::Cookies
                | Panel::Group(_)
        ),
        _ => true,
    }
}

/// The entries of a page's menu that make sense without tabs.
pub(super) fn keep_app_entries(
    items: &mut Vec<enzui_widgets::context_menu_host::ContextMenuItem<Command>>,
) {
    use enzui_widgets::context_menu_host::ContextMenuItem as I;
    items.retain_mut(|item| match item {
        I::Command { command, label, .. } => {
            if matches!(command, Command::Visit(_)) {
                *label = label.replace("in new tab", "in Browser");
            }
            allows(command) && !matches!(command, Command::Action(ActionCommand::OpenWindow(..)))
        }
        _ => true,
    });
}

const DESKTOP_REFUSED: &str = "Your desktop couldn’t add this app. Updating your system may help.";

async fn add(app: WebApp) -> Result<bool, String> {
    if web_apps::launcher::install(&app)
        .await
        .map_err(|reason| {
            eprintln!("Web app installation failed: {reason}");
            DESKTOP_REFUSED.to_owned()
        })?
        .is_none()
    {
        return Ok(false);
    }
    let listed = web_apps::edit(|apps| {
        apps.push(app.clone());
        Ok(())
    });
    if let Err(error) = listed {
        let _ = web_apps::launcher::uninstall(&app.launcher_id()).await;
        return Err(error);
    }
    Ok(true)
}

impl App {
    /// Answers a command that an app's window handles in its own way, or not
    /// at all.
    pub(super) fn web_app_gate(&mut self, command: &Command) -> Option<Task<Message>> {
        let container = self.browser.web_app.as_ref()?.container;
        match command {
            Command::CloseActive if self.browser.saved.tabs.len() == 1 => {
                Some(Task::done(c(Command::Exit)))
            }
            Command::CloseActive if self.browser.saved.active == 0 => Some(Task::none()),
            Command::Close(0) | Command::AskClose(0) => Some(Task::none()),
            Command::Cycle(_)
            | Command::Close(_)
            | Command::AskClose(_)
            | Command::TabContext(..)
            | Command::Action(ActionCommand::SelectNth(_))
                if self.browser.saved.tabs.len() > 1 =>
            {
                None
            }
            Command::Visit(url) | Command::Action(ActionCommand::OpenWindow(url, _)) => {
                self.browser.panel = Panel::None;
                if web_apps::site(url).is_some() {
                    self.web_app_out.push(Out::Visit {
                        url: url.clone(),
                        container,
                    });
                }
                Some(Task::none())
            }
            command => (!allows(command)).then(Task::none),
        }
    }

    /// An ordinary link has no opener. The app can open its own site in a new
    /// window, while a link to another site belongs in the normal
    /// browser.
    pub(super) fn opens_outside(&mut self, url: &str) -> bool {
        let Some(window) = &self.browser.web_app else {
            return false;
        };
        let container = window.container;
        match url::Url::parse(url)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
        {
            Some(address) if address.origin().ascii_serialization() == window.app.origin() => {
                self.web_app_out.push(Out::Open {
                    app: Box::new(window.app.clone()),
                    container,
                    url: Some(url.to_owned()),
                });
            }
            Some(_) => self.web_app_out.push(Out::Visit {
                url: url.to_owned(),
                container,
            }),
            None => {}
        }
        true
    }

    pub(super) fn away_from_app(&self) -> Option<String> {
        let window = self.browser.web_app.as_ref()?;
        let address = self.popup_site_address();
        (address != window.app.origin()).then_some(address)
    }

    /// Whether the page on show can become an app.
    pub(super) fn installable(&self) -> bool {
        self.browser.launcher_available
            && !self.browser.private
            && !self.popup_window
            && self.browser.library.is_none()
            && self.browser.pdf.is_none()
            && web_apps::host(&self.browser.saved.tabs[self.browser.saved.active].url).is_some()
    }

    fn install_places(&self) -> Vec<String> {
        std::iter::once("No container".to_owned())
            .chain(
                self.browser
                    .saved
                    .containers
                    .iter()
                    .map(|entry| entry.name.clone()),
            )
            .collect()
    }

    fn place_of(&self, container: Option<u64>) -> usize {
        self.browser
            .saved
            .containers
            .iter()
            .position(|entry| Some(entry.id) == container)
            .map_or(0, |index| index + 1)
    }

    fn container_at(&self, place: usize) -> Option<u64> {
        self.browser
            .saved
            .containers
            .get(place.checked_sub(1)?)
            .map(|entry| entry.id)
    }

    fn install_question(&mut self) -> Task<Message> {
        if !self.installable() {
            return Task::none();
        }
        let tab = self.browser.saved.tabs[self.browser.saved.active].clone();
        let favicon = tab
            .favicon
            .clone()
            .or_else(|| self.browser.favicons.get(&tab.url));
        let icon = manifest::plain_icon(favicon.as_ref());
        self.browser.web_app_install = Some(Install {
            name: manifest::tidy_name(&tab.title),
            named: false,
            known: favicon.is_some(),
            start_url: tab.url.clone(),
            picture: manifest::handle(&icon),
            icon,
            parts: String::new(),
            place: self.place_of(tab.container),
            address: tab.url,
            busy: false,
            error: String::new(),
            declined: false,
        });
        self.browser.panel = Panel::WebAppInstall;
        self.suspend_webpage_keyboard();
        self.submit_browser_action(BrowserAction::IsolatedScript(manifest::SOURCE.into()));
        focus_and_select("web-app-name")
    }

    /// The page's answer to [`manifest::SOURCE`]. It fills in a question the
    /// person opened and never opens one.
    pub(super) fn install_offer(&mut self, json: &str) {
        let address = self.browser.saved.tabs[self.browser.saved.active]
            .url
            .clone();
        let Some(install) = &mut self.browser.web_app_install else {
            return;
        };
        if install.busy || install.address != address {
            return;
        }
        let Some(offer) = manifest::read(&address, &mut install.parts, json) else {
            return;
        };
        if !install.named && !offer.name.is_empty() {
            install.name = offer.name;
        }
        install.start_url = offer.start_url;
        if let Some(icon) = offer.icon.filter(|_| !(offer.drawn && install.known)) {
            install.picture = manifest::handle(&icon);
            install.icon = icon;
        }
        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
    }

    fn install_confirmed(&mut self) -> Task<Message> {
        let place = self.browser.web_app_install.as_ref().map(|i| i.place);
        let existing = place.and_then(|place| self.container_at(place));
        let color = self.browser.saved.containers.len();
        let new_place = self.browser.saved.containers.len() + 1;
        let Some(install) = &mut self.browser.web_app_install else {
            return Task::none();
        };
        if install.busy {
            return Task::none();
        }
        install.declined = false;
        let name = manifest::tidy_name(&install.name);
        if name.is_empty() {
            install.error = "Give the app a name.".into();
            return focus("web-app-name");
        }
        let made = if install.place == new_place {
            match crate::profiles::Container::create(&name, color) {
                Ok(mut container) => {
                    container.icon = crate::profiles::ICONS[0].0.into();
                    Some(container)
                }
                Err(error) => {
                    install.error = error;
                    return Task::none();
                }
            }
        } else {
            None
        };
        let id = match web_apps::new_id() {
            Ok(id) => id,
            Err(error) => {
                install.error = error;
                return Task::none();
            }
        };
        let own = made.as_ref().map(|container| container.id);
        let app = WebApp {
            id,
            profile: crate::browser_profile::id().into(),
            name,
            start_url: install.start_url.clone(),
            container: own.or(existing),
            own_container: own,
            opened_in: Default::default(),
            extensions: Vec::new(),
            permissions: Vec::new(),
            icon: install.icon.clone(),
        };
        install.busy = true;
        install.error.clear();
        Task::perform(add(app.clone()), move |result| {
            w(WebAppCommand::Installed(Box::new(app), made, result))
        })
    }

    fn installed(
        &mut self,
        app: Box<WebApp>,
        made: Option<crate::profiles::Container>,
        result: Result<bool, String>,
    ) {
        match result {
            Ok(true) => {}
            Ok(false) => {
                if let Some(install) = &mut self.browser.web_app_install {
                    install.busy = false;
                }
                return;
            }
            Err(error) => {
                if let Some(install) = &mut self.browser.web_app_install {
                    install.busy = false;
                    install.declined = error == DESKTOP_REFUSED;
                    install.error = error;
                } else {
                    self.browser.toasts.error("web-app", error);
                }
                return;
            }
        }
        self.browser.web_app_install = None;
        if self.browser.panel == Panel::WebAppInstall {
            self.browser.panel = Panel::None;
        }
        if let Some(container) = made {
            self.browser.container_routes.insert(
                container.id,
                crate::container_privacy::route(&container.privacy),
            );
            self.browser.saved.containers.push(container);
        } else if let Some(container) = app.container {
            web_apps::share_containers(&[container].into(), Some(&app.id));
        }
        self.browser.save();
        let container = app.container;
        self.web_app_out.push(Out::Open {
            app,
            container,
            url: None,
        });
    }

    pub(crate) fn check_launcher() -> Task<Message> {
        Task::perform(web_apps::launcher::available(), |available| {
            w(WebAppCommand::LauncherAvailable(available))
        })
    }

    pub(super) fn web_app_command(&mut self, command: WebAppCommand) -> Task<Message> {
        match command {
            WebAppCommand::LauncherAvailable(available) => {
                self.browser.launcher_available = available;
                self.refresh_library_menu();
            }
            WebAppCommand::Install => return self.install_question(),
            WebAppCommand::Name(name) => {
                if let Some(install) = &mut self.browser.web_app_install {
                    install.name = name.chars().take(manifest::NAME).collect();
                    install.named = true;
                    install.error.clear();
                }
            }
            WebAppCommand::Place(place) => {
                if let Some(install) = &mut self.browser.web_app_install {
                    install.place = place;
                }
            }
            WebAppCommand::OpenNormally => {
                if let Some(install) = &self.browser.web_app_install
                    && install.declined
                    && !install.busy
                {
                    let tab = &self.browser.saved.tabs[self.browser.saved.active];
                    if install.address == tab.url {
                        self.new_window =
                            Some((false, Some(install.address.clone()), tab.container));
                    }
                    return self.browser_command(Command::Dismiss);
                }
            }
            WebAppCommand::Confirm => return self.install_confirmed(),
            WebAppCommand::Installed(app, made, result) => self.installed(app, made, result),
            WebAppCommand::OpenIn(container) => {
                self.browser.panel = Panel::None;
                if let Some(window) = &self.browser.web_app {
                    self.web_app_out.push(Out::Open {
                        app: Box::new(window.app.clone()),
                        container,
                        url: None,
                    });
                }
            }
            WebAppCommand::Default(place) => {
                let container = self.container_at(place);
                self.change_web_app(|app| app.container = container);
                if let (Some(id), Some(window)) = (container, &self.browser.web_app) {
                    web_apps::share_containers(&[id].into(), Some(&window.app.id));
                }
            }
            WebAppCommand::Extension(id, on) => {
                self.change_web_app(|app| {
                    app.extensions.retain(|other| *other != id);
                    if on {
                        app.extensions.push(id.clone());
                    }
                });
            }
            WebAppCommand::Home => {
                if let Some(window) = &self.browser.web_app {
                    self.address.clone_from(&window.app.start_url);
                    // Leaving a local app gave up its address.
                    if let Some(origin) = local::network_origin(&self.address) {
                        self.grant_local(window.container, origin);
                    }
                    return self.update(Message::BrowserGo);
                }
            }
            WebAppCommand::RemoveAsk(id) => match self.removal_question(&id) {
                Ok(question) => {
                    self.browser.web_app_removal = Some(question);
                    self.browser.panel = Panel::WebAppRemove;
                }
                Err(error) => self.browser.toasts.error("web-app", error),
            },
            WebAppCommand::RemoveData(delete) => {
                if let Some(question) = &mut self.browser.web_app_removal {
                    question.delete = delete;
                }
            }
            WebAppCommand::RemoveConfirm => {
                if let Some(question) = self.browser.web_app_removal.take() {
                    self.web_app_out.push(Out::Remove {
                        id: question.id,
                        delete: question.delete.then_some(question.agreed),
                    });
                }
                self.browser.panel = Panel::None;
            }
        }
        Task::none()
    }

    fn change_web_app(&mut self, change: impl FnMut(&mut WebApp)) {
        let Some(window) = &self.browser.web_app else {
            return;
        };
        match web_apps::update(&window.app.id, change) {
            Ok(app) => {
                self.take_web_app_change(&app);
                if let Some(window) = &mut self.browser.web_app {
                    window.changed = true;
                }
            }
            Err(error) => self.browser.toasts.error("web-app", error),
        }
    }

    /// Applies the app's settings from the list to this window's page.
    pub(crate) fn take_web_app_change(&mut self, app: &WebApp) {
        let Some(window) = &self.browser.web_app else {
            return;
        };
        let extensions = window.app.extensions != app.extensions;
        let permissions = window.app.permissions != app.permissions;
        let container = window.container;
        self.browser.web_app_changed(app);
        if extensions {
            self.refresh_extensions();
        }
        if permissions {
            self.apply_container_permissions(container);
        }
    }

    fn removal_question(&self, id: &str) -> Result<Removal, String> {
        let apps = web_apps::load()?;
        let app = apps
            .iter()
            .find(|app| app.id == id)
            .ok_or("This web app is no longer installed.")?;
        let mut tabs = kept_containers();
        tabs.extend(
            self.browser
                .saved
                .tabs
                .iter()
                .filter_map(|tab| tab.container),
        );
        let scope = web_apps::scope(app, &apps, &tabs);
        let container = self.container_name(app.container);
        Ok(Removal {
            id: app.id.clone(),
            name: app.name.clone(),
            sentence: web_apps::sentence(app, &scope, container),
            agreed: web_apps::agreed(app, &scope, container),
            delete: false,
        })
    }

    fn container_name(&self, id: Option<u64>) -> Option<&str> {
        self.browser
            .saved
            .containers
            .iter()
            .find(|entry| Some(entry.id) == id)
            .map(|entry| entry.name.as_str())
    }

    fn question_frame<'a>(&self, body: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        container(dialog_body(body, 20.0))
            .width((self.browser.viewport.width - 32.0).min(ui_px(420.0)))
            .style(|theme| {
                let p = palette(theme);
                container::Style {
                    background: Some(p.surface_elevated.into()),
                    border: iced::Border {
                        color: p.border,
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    pub(super) fn web_app_install_dialog(&self) -> Option<Element<'_, Message>> {
        let install = self.browser.web_app_install.as_ref()?;
        let muted = self.look().palette.text_muted;
        let picture: Element<'_, Message> = match &install.picture {
            Some(picture) => iced::widget::image(picture.clone())
                .width(64)
                .height(64)
                .into(),
            None => container(glyph("globe", 32.)).center(64).into(),
        };
        let mut places = self.install_places();
        let new_container = manifest::tidy_name(&install.name);
        places.push(if new_container.is_empty() {
            "New container".into()
        } else {
            format!("New container “{new_container}”")
        });
        let place = install.place.min(places.len() - 1);
        let hint = if place == places.len() - 1 {
            "The app gets its own cookies and sign-ins. You sign in again there."
        } else if place == 0 {
            "Shares cookies and sign-ins with normal tabs outside containers."
        } else {
            "Shares cookies and sign-ins with this container."
        };
        let mut body = column![
            text("Install as an app").size(ui_px(16.0)),
            row![
                picture,
                column![
                    enzui_widgets::text_field::enz_text_field(
                        "",
                        "App name",
                        &install.name,
                        |name| w(WebAppCommand::Name(name)),
                    )
                    .aria_label("App name")
                    .id(iced::advanced::widget::Id::new("web-app-name"))
                    .on_submit(w(WebAppCommand::Confirm))
                    .into_element(),
                    text(web_apps::host(&install.start_url).unwrap_or_default())
                        .size(ui_px(12.0))
                        .color(muted)
                        .wrapping(iced::widget::text::Wrapping::Glyph),
                ]
                .spacing(6)
                .width(Length::Fill),
            ]
            .spacing(14)
            .align_y(iced::Alignment::Center),
            column![
                text("Container").size(ui_px(13.0)),
                enzui_widgets::combo_box::enz_combo_box(
                    "",
                    places.clone(),
                    Some(places[place].clone()),
                    |_| w(WebAppCommand::Place(0)),
                )
                .id_prefix("web-app-container")
                .aria_label("Container")
                .selected_index(Some(place))
                .on_select_index(|index| w(WebAppCommand::Place(index)))
                .into_element(),
                text(hint).size(ui_px(12.0)).color(muted),
            ]
            .spacing(6),
        ]
        .spacing(18);
        if !install.error.is_empty() {
            body = body.push(text(install.error.clone()).size(ui_px(13.0)));
        }
        if install.declined {
            body = body.push(
                enz_button("Open in a normal window", w(WebAppCommand::OpenNormally))
                    .kind(ButtonKind::Quiet)
                    .size(ButtonSize::Md)
                    .into_element(),
            );
        }
        let body = body.push(
            row![
                Space::new().width(Length::Fill),
                enz_button("Cancel", c(Command::Dismiss))
                    .kind(ButtonKind::Quiet)
                    .size(ButtonSize::Md)
                    .into_element(),
                enz_button(
                    if install.busy {
                        "Installing…"
                    } else {
                        "Install"
                    },
                    w(WebAppCommand::Confirm)
                )
                .kind(ButtonKind::Accent)
                .size(ButtonSize::Md)
                .enabled(!install.busy)
                .into_element(),
            ]
            .spacing(8),
        );
        Some(self.question_frame(body))
    }

    pub(super) fn web_app_remove_dialog(&self) -> Option<Element<'_, Message>> {
        let question = self.browser.web_app_removal.as_ref()?;
        Some(
            self.question_frame(
                column![
                    text(format!("Remove {}?", question.name)).size(ui_px(16.0)),
                    column![
                        enz_preferences_row("Keep app data")
                            .radio(!question.delete, w(WebAppCommand::RemoveData(false)))
                            .into_element(),
                        enz_preferences_row("Delete app data")
                            .subtitle(question.sentence.clone())
                            .subtitle_wrap(true)
                            .radio(question.delete, w(WebAppCommand::RemoveData(true)))
                            .into_element(),
                    ]
                    .spacing(4),
                    row![
                        Space::new().width(Length::Fill),
                        enz_button("Cancel", c(Command::Dismiss))
                            .kind(ButtonKind::Quiet)
                            .size(ButtonSize::Md)
                            .into_element(),
                        enzui_widgets::keyboard_capture::keyboard_precapture(
                            enz_button("Remove", w(WebAppCommand::RemoveConfirm))
                                .kind(ButtonKind::Destructive)
                                .size(ButtonSize::Md)
                                .into_element(),
                            // Enter never deletes, not even on the button.
                            |key, _| {
                                *key == iced::keyboard::Key::Named(
                                    iced::keyboard::key::Named::Enter,
                                )
                            },
                        ),
                    ]
                    .spacing(8),
                ]
                .spacing(18),
            ),
        )
    }

    /// The apps of this profile, for the Settings page.
    pub(super) fn web_app_settings(&self) -> Element<'_, Message> {
        let mut rows = column![];
        let mut any = false;
        for app in web_apps::listed()
            .iter()
            .filter(|app| app.profile == crate::browser_profile::id())
        {
            any = true;
            let place = self
                .container_name(app.container)
                .map_or_else(|| app.host(), |name| format!("{} · {name}", app.host()));
            let remove = enz_button("Remove…", w(WebAppCommand::RemoveAsk(app.id.clone())))
                .kind(ButtonKind::Quiet)
                .size(ButtonSize::Md)
                .into_element();
            rows = rows.push(
                enz_preferences_row(app.name.clone())
                    .icon("app-window")
                    .subtitle(place)
                    .suffix(remove)
                    .into_element(),
            );
        }
        if !self.browser.launcher_available {
            rows = rows.push(
                enz_preferences_row("Web app installation unavailable")
                    .icon("app-window")
                    .subtitle("This desktop does not provide a launcher portal for web apps.")
                    .into_element(),
            );
        } else if !any {
            rows = rows.push(
                enz_preferences_row("Install a site as an app")
                    .icon("app-window")
                    .subtitle("Use the install button in the address bar, or the menu.")
                    .into_element(),
            );
        }
        section(
            settings_search::Section::WebApps.title(),
            self.settings_row(settings_search::Section::WebApps, "Web apps", rows.into()),
        )
    }

    fn container_choices(&self) -> Element<'_, Message> {
        let Some(window) = &self.browser.web_app else {
            return Space::new().into();
        };
        let mut rows = column![].spacing(2);
        let none = std::iter::once((None, "No container".to_owned(), None));
        let entries = self
            .browser
            .saved
            .containers
            .iter()
            .map(|entry| (Some(entry.id), entry.name.clone(), Some(entry)));
        for (id, name, entry) in none.chain(entries) {
            let here = window.container == id;
            let mark = entry.map_or_else(
                || glyph("circle-dashed", 16.),
                |entry| self.container_mark(entry, 16.),
            );
            rows = rows.push(
                enzui_widgets::focus_button::focus_button(
                    row![
                        container(mark).width(20),
                        text(name.clone())
                            .size(ui_px(13.0))
                            .width(Length::Fill)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .ellipsis(iced::widget::text::Ellipsis::End),
                        text(if here { "This window" } else { "" })
                            .size(ui_px(12.0))
                            .color(self.look().palette.text_muted),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                    w(WebAppCommand::OpenIn(id)),
                )
                .width(Length::Fill)
                .height(ui_px(34.0))
                .padding([0, 8])
                .semantics(
                    enzui_core::semantics::Semantics::new(enzui_core::semantics::Role::Button)
                        .label(format!("Open a new window: {name}")),
                )
                .style_focus(|theme, status| {
                    let p = palette(theme);
                    iced::widget::button::Style {
                        background: matches!(
                            status,
                            enzui_widgets::focus_button::FocusStatus::Hovered
                                | enzui_widgets::focus_button::FocusStatus::Pressed
                        )
                        .then(|| p.surface_hover.into()),
                        text_color: p.text,
                        border: iced::Border {
                            radius: 8.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
            );
        }
        let places = self.install_places();
        let place = self.place_of(window.app.container);
        column![
            heading(
                "container",
                "Container",
                "Opens another window of this app in the container you pick."
            ),
            rows,
            enzui_widgets::divider::enz_divider().into_element(),
            row![
                text("Open in by default")
                    .size(ui_px(13.0))
                    .width(Length::Fill),
                enzui_widgets::combo_box::enz_combo_box(
                    "",
                    places.clone(),
                    Some(places[place].clone()),
                    |_| w(WebAppCommand::Default(0)),
                )
                .id_prefix("web-app-default-container")
                .aria_label("Open in by default")
                .selected_index(Some(place))
                .on_select_index(|index| w(WebAppCommand::Default(index)))
                .width(ui_px(150.0))
                .into_element(),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(10)
        .into()
    }

    fn extension_choices(&self) -> Element<'_, Message> {
        let Some(window) = &self.browser.web_app else {
            return Space::new().into();
        };
        let mut body = column![heading(
            "puzzle",
            "Extensions",
            "Off in an app until you turn them on here."
        )]
        .spacing(10);
        let entries = window.shared_extensions.entries();
        if entries.is_empty() {
            return body
                .push(text("No extensions are installed in Browser.").size(ui_px(13.0)))
                .into();
        }
        let mut rows = column![].spacing(2);
        for entry in entries {
            let id = entry.manifest.id.clone();
            let row = enz_preferences_row(entry.manifest.name.clone())
                .icon("puzzle")
                .tokens(popup_row_tokens());
            rows = rows.push(if entry.enabled {
                row.switch(window.app.extensions.contains(&id), move |on| {
                    w(WebAppCommand::Extension(id.clone(), on))
                })
                .into_element()
            } else {
                row.subtitle("Turned off in Browser")
                    .enabled(false)
                    .into_element()
            });
        }
        body = body.push(rows);
        body.into()
    }

    pub(super) fn web_app_panel(&self, panel: Panel) -> Element<'_, Message> {
        if panel == Panel::WebAppContainer {
            self.container_choices()
        } else {
            self.extension_choices()
        }
    }

    fn app_popup<'a>(
        &'a self,
        button: enzui_widgets::toolbar_icon::EnzToolbarIcon<'a, Message>,
        label: &'static str,
        panels: &[Panel],
        width: f32,
    ) -> Element<'a, Message> {
        let open = self.browser.panel;
        let question = open == Panel::PermissionQuestion;
        let content = panels.contains(&open).then(|| {
            if question {
                self.permission_question()
            } else {
                Some(self.panel_body(open))
            }
        });
        let content = content.flatten();
        let shown = content.is_some();
        enzui_widgets::popover::enz_popover(
            button
                .aria_label(label)
                .tooltip(if shown { "" } else { label })
                .active(shown)
                .expanded(shown)
                .into_element(),
            content,
            || c(Command::Dismiss),
        )
        .width((self.browser.viewport.width - 24.0).min(ui_px(width)))
        .padding(if question { 16.0 } else { 0.0 })
        .alignment(enzui_core::placement::Alignment::Start)
        .label(label)
        .scope(if question {
            iced::advanced::widget::Id::new(permissions::QUESTION)
        } else {
            iced::advanced::widget::Id::from(format!("web-app-{label}"))
        })
        .into_element()
    }

    fn separate_app_tabs(&self) -> bool {
        self.browser.saved.tabs.len() > 1
            && (self.browser.viewport.width < 540. || self.away_from_app().is_some())
    }

    /// The height of an app window's title bar.
    pub(super) fn web_app_bar_height(&self) -> f32 {
        (enzui_widgets::window_controls::default_control_size() + 8.0).max(36.0)
            + if self.separate_app_tabs() { 34. } else { 0. }
    }

    pub(super) fn web_app_bar(&self) -> Element<'_, Message> {
        let Some(window) = &self.browser.web_app else {
            return Space::new().into();
        };
        let tool = |icon: &str, panel| {
            enzui_widgets::toolbar_icon::enz_toolbar_icon(icon, c(Command::Panel(panel)))
        };
        let entry = self
            .browser
            .saved
            .containers
            .iter()
            .find(|entry| Some(entry.id) == window.container);
        let mut container_icon = tool(
            entry.map_or("container", crate::profiles::Container::icon_name),
            Panel::WebAppContainer,
        );
        if let Some(entry) = entry {
            let mut tokens =
                enzui_widgets::toolbar_icon::ToolbarIconTokens::from_palette(&self.look().palette);
            let ink = group_ink(entry.color, self.look().palette.is_dark());
            tokens.icon_color = ink;
            tokens.hover_color = ink;
            tokens.pressed_color = ink;
            tokens.active_color = ink;
            container_icon = container_icon.tokens(tokens);
        }
        let tools = row![
            self.app_popup(
                container_icon,
                "Container",
                &[Panel::WebAppContainer],
                320.0
            ),
            self.app_popup(
                tool("puzzle", Panel::WebAppExtensions),
                "Extensions",
                &[Panel::WebAppExtensions],
                320.0
            ),
            self.app_popup(
                tool("sliders-horizontal", Panel::Permissions),
                "Permissions",
                &[
                    Panel::Permissions,
                    Panel::PermissionQuestion,
                    Panel::Passwords
                ],
                360.0
            ),
            self.app_popup(
                tool("download", Panel::Downloads),
                "Downloads",
                &[Panel::Downloads],
                380.0
            ),
        ]
        .spacing(ICON_ROW)
        .align_y(iced::Alignment::Center);
        let title = |label: String| {
            text(label)
                .size(ui_px(13.0))
                .wrapping(iced::widget::text::Wrapping::None)
        };
        let control = enzui_widgets::window_controls::default_control_size();
        let side = 4.0 * control + 3.0 * ICON_ROW;
        let width = self.browser.viewport.width - 36.;
        let separate = self.separate_app_tabs();
        let middle: Element<'_, Message> = match self.away_from_app() {
            Some(address) => row![
                window.root.then(|| {
                    enzui_widgets::toolbar_icon::enz_toolbar_icon("undo-2", w(WebAppCommand::Home))
                        .aria_label(format!("Back to {}", window.app.name))
                        .tooltip(format!("Back to {}", window.app.name))
                        .into_element()
                }),
                self.pop("Site information", Panel::Security),
                // The end of a host is what tells one site from another.
                title(address).ellipsis(iced::widget::text::Ellipsis::Start),
            ]
            .spacing(ICON_ROW)
            .align_y(iced::Alignment::Center)
            .into(),
            None if self.browser.saved.tabs.len() > 1 && !separate => {
                self.web_app_tabs(width - 2. * side)
            }
            None => title(window.app.name.clone())
                .ellipsis(iced::widget::text::Ellipsis::End)
                .into(),
        };
        let controls = enzui_widgets::window_controls::enz_window_controls(c(Command::Exit))
            .show_minimize(true, c(Command::Minimize))
            .show_maximize(true, c(Command::Maximize), false)
            .into_element();
        // Equal room on both sides keeps the name in the middle.
        let narrow = self.browser.viewport.width < 2.0 * side + 160.0;
        let bar = row![
            container(tools).width(if narrow {
                Length::Shrink
            } else {
                Length::Fixed(side)
            }),
            container(middle)
                .width(Length::Fill)
                .padding([0, 8])
                .align_x(if narrow {
                    iced::Alignment::Start
                } else {
                    iced::Alignment::Center
                })
                .clip(true),
            container(controls)
                .width(if narrow {
                    Length::Shrink
                } else {
                    Length::Fixed(side)
                })
                .align_x(iced::Alignment::End),
        ]
        .align_y(iced::Alignment::Center);
        if separate {
            column![bar, self.web_app_tabs(width)]
                .spacing(2)
                .align_x(iced::Alignment::Center)
                .into()
        } else {
            bar.into()
        }
    }
}

impl AppWindow {
    pub(crate) fn owns_document(&self, host: &WebViewService) -> bool {
        popups::committed_origin(host).is_some_and(|origin| origin == self.app.origin())
    }

    pub(super) fn badge_message(&mut self, host: &WebViewService, json: &str) {
        if self.root
            && self.owns_document(host)
            && let Ok((origin, count)) = serde_json::from_str::<(String, i64)>(json)
            && origin == self.app.origin()
        {
            self.badge = count.clamp(-1, 99_999);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_normal_window_comes_back_from_one_session_file() {
        let window = |url: &str| {
            let mut saved = browser_tests::app().browser.saved;
            saved.tabs[0].url = url.into();
            saved
        };
        let mut old = serde_json::to_value(window("https://one.example/")).expect("session");
        old.as_object_mut().expect("object").remove("windows");
        let mut kept = KeptTabs::read(&serde_json::from_value(old).expect("old session"));
        assert!(kept.claim(1).is_some() && kept.claim(2).is_none());
        kept.note(2, &window(""), Vec::new());
        kept.note(3, &window("https://two.example/"), Vec::new());
        kept.note(4, &window("https://closed.example/"), Vec::new());
        kept.closed(4, false);

        let mut saved = window("https://saving.example/");
        kept.write(&mut saved);
        let bytes = serde_json::to_vec(&saved).expect("session");
        let mut kept = KeptTabs::read(&serde_json::from_slice(&bytes).expect("new session"));
        let urls: Vec<_> = (1..)
            .map_while(|shown| kept.claim(shown))
            .map(|window| window.tabs[0].url.clone())
            .collect();
        assert_eq!(urls, ["https://one.example/", "https://two.example/"]);
    }

    #[test]
    fn a_retried_download_replaces_the_stopped_one_of_every_window() {
        use crate::downloads::Store;
        use enzui_webkit::page::{PageEvent, PageRequestId};
        let url = enzui_webkit::web::PolicyUrl::new("https://example.com/disc.iso");
        let mut router = enzui_webkit::web::ViewRouter::new();
        let requested = |id| PageEvent::DownloadRequested {
            id: PageRequestId::new(id),
            url: url.clone(),
        };
        let mut before = Store::default();
        before.accept(router.create(1), &requested(1));
        let stopped = before.archive();
        let mut first = Store::from_archive(&stopped);
        let mut second = Store::from_archive(&stopped);
        let view = router.create(2);
        second.entries[0].model.retry();
        second.entries[0].retrying = true;
        second.accept(view, &requested(2));
        let whole = crate::downloads::incoming().join("disc.iso");
        for event in [
            PageEvent::DownloadStarted {
                id: PageRequestId::new(2),
                url: url.clone(),
                path: whole.clone(),
                suggested_name: "disc.iso".into(),
            },
            PageEvent::DownloadFinished {
                id: PageRequestId::new(2),
                path: whole.clone(),
            },
        ] {
            second.accept(view, &event);
        }

        let mut kept = KeptTabs::default();
        let mut saved = Saved::default();
        kept.note(2, &saved, second.own_archive());
        saved.downloads = first.archive();
        kept.note(1, &saved, first.own_archive());
        kept.write(&mut saved);
        let paths = |list: &[crate::downloads::Archive]| {
            list.iter().map(|d| d.path.clone()).collect::<Vec<_>>()
        };
        assert_eq!(paths(&saved.downloads), std::slice::from_ref(&whole));
        first.adopt(&second.own_archive());
        assert_eq!(paths(&first.archive()), [whole]);
    }

    #[test]
    fn unavailable_launcher_hides_install_and_refusal_keeps_the_question() {
        let mut app = browser_tests::app();
        let url = "https://notes.example/";
        app.browser.saved.tabs[0].url = url.into();
        let offered = |app: &App| {
            app.browser
                .menu_model
                .entries()
                .iter()
                .any(|entry| entry.id().as_str() == "web-app")
        };
        assert!(!app.installable() && !offered(&app));
        let _ = app.web_app_command(WebAppCommand::LauncherAvailable(true));
        assert!(app.installable() && offered(&app));
        let _ = app.install_question();
        let _ = app.web_app_command(WebAppCommand::Name("My notes".into()));
        let count = app.browser.saved.containers.len();
        let draft = crate::profiles::Container::create("My notes", count).expect("draft container");
        app.installed(
            Box::new(web_apps::tests::app("notes", url, None)),
            Some(draft),
            Err(DESKTOP_REFUSED.into()),
        );
        assert_eq!(app.browser.saved.containers.len(), count);
        assert_eq!(
            app.browser
                .web_app_install
                .as_ref()
                .expect("installation question")
                .name,
            "My notes"
        );
        let _ = app.web_app_command(WebAppCommand::OpenNormally);
        assert_eq!(app.new_window, Some((false, Some(url.into()), None)));
    }
}
