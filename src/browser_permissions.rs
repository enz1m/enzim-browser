use super::*;
use enzui_theme::text_scale::ui_px;
use enzui_webkit::{
    page::PageRequestId,
    site_permissions::{PermissionOrigin, SitePermissionRequest},
    web::policy::PermissionKind,
};
use iced::widget::{column, text};
#[derive(Clone, Debug)]
pub(crate) enum PermissionCommand {
    Answer(PageRequestId, bool),
    LocationDisabled(bool),
    /// Whether the desktop's dialog names the site of this request.
    DialogNames(PageRequestId, bool),
    Remember(bool),
    Choice(&'static str, usize),
    /// Turns a saved choice into an allow or a block.
    Change(crate::site_permissions::Choice, bool),
    Reset(crate::site_permissions::Choice),
    /// Opens the list of sites with saved choices.
    Manage,
    /// Shows or hides what one site of the list may use.
    Site(String),
    /// Opens a choice's menu in the list, or closes the open one.
    Menu(Option<usize>),
    /// Drops every choice of a site of the list.
    Forget(String),
}
async fn location_disabled() -> bool {
    let read = async {
        let bus = zbus::Connection::session().await.ok()?;
        let settings = zbus::Proxy::new(
            &bus,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await
        .ok()?;
        let value: zbus::zvariant::OwnedValue = settings
            .call("ReadOne", &("org.gnome.system.location", "enabled"))
            .await
            .ok()?;
        bool::try_from(value).ok()
    };
    matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), read).await,
        Ok(Some(false))
    )
}
/// Whether the desktop's dialog is the only question `request` needs: the page
/// in front asks to see the screen, and the engine names its site to the dialog.
pub(super) fn left_to_dialog(request: &SitePermissionRequest, focused: bool) -> bool {
    let permission = &request.permission;
    focused
        && permission.kind == PermissionKind::ScreenCapture
        && permission.requesting_origin == permission.top_origin
        && request.display_site.is_some()
}
/// The dialog names a site only for the Browser's own sandbox.
pub(super) fn vouched_for() -> bool {
    std::env::var_os("FLATPAK_ID").is_some_and(|id| id == "dev.enzim.Browser")
}
/// The portal that is running owns this name when its dialog names sites.
async fn dialog_names_sites() -> bool {
    let read = async {
        let bus = zbus::Connection::session().await.ok()?;
        zbus::fdo::DBusProxy::new(&bus)
            .await
            .ok()?
            .name_has_owner("dev.enzim.ScreenShare1".try_into().ok()?)
            .await
            .ok()
    };
    matches!(
        tokio::time::timeout(std::time::Duration::from_secs(2), read).await,
        Ok(Some(true))
    )
}

/// The list of sites with saved choices, while it is open.
#[derive(Default)]
pub(crate) struct SiteList {
    /// The site whose choices are shown.
    site: Option<String>,
    menu: Option<usize>,
    /// Choices set back to asking since the list opened. They keep their rows,
    /// so they can be changed again.
    asking: Vec<crate::site_permissions::Choice>,
}
/// What a choice is about, whatever it says.
fn same_subject(a: &crate::site_permissions::Choice, b: &crate::site_permissions::Choice) -> bool {
    (a.container, &a.requesting, &a.top, &a.kind) == (b.container, &b.requesting, &b.top, &b.kind)
}
fn origin_label(origin: &str) -> String {
    PermissionOrigin::parse(origin).map_or_else(|| origin.to_owned(), |origin| site_label(&origin))
}
/// Permission names in one line, such as "Location, camera".
fn names(kinds: &[&str]) -> String {
    let mut line = String::new();
    for (_, label, _) in PERMISSIONS.iter().filter(|(kind, ..)| kinds.contains(kind)) {
        if line.is_empty() {
            line.push_str(label);
        } else {
            line.push_str(", ");
            line.push_str(&label.to_lowercase());
        }
    }
    line
}
/// The question's focus scope.
pub(super) const QUESTION: &str = "browser-permission-question";
/// How often a page may ask again for what was put off, until it is loaded
/// again.
const PUT_OFF_LIMIT: usize = 2;
/// What the open tab's sites wait to be told, one question at a time.
#[derive(Default)]
pub(crate) struct Questions {
    /// The first one is asked; the others follow it.
    waiting: Vec<SitePermissionRequest>,
    /// Requests that need no question if the desktop's dialog names their site.
    checking: Vec<SitePermissionRequest>,
    /// The question asked now, and since when.
    asked: Option<(PageRequestId, std::time::Instant)>,
    remember: bool,
    /// Closed without an answer on this load of the page.
    put_off: Vec<Denial>,
    loading: bool,
}
impl Questions {
    pub(super) fn push(&mut self, request: SitePermissionRequest) {
        self.waiting.push(request);
    }
    pub(super) fn check_dialog(&mut self, request: SitePermissionRequest) -> Task<Message> {
        let id = request.id;
        self.checking.push(request);
        Task::perform(dialog_names_sites(), move |names| {
            c(Command::Permission(PermissionCommand::DialogNames(
                id, names,
            )))
        })
    }
    pub(super) fn cancel(&mut self, id: PageRequestId) {
        self.waiting.retain(|request| request.id != id);
        self.checking.retain(|request| request.id != id);
    }
    /// Takes every waiting question away, unanswered.
    pub(super) fn drain(&mut self) -> Vec<SitePermissionRequest> {
        self.put_off.clear();
        self.waiting.append(&mut self.checking);
        std::mem::take(&mut self.waiting)
    }
    /// Whether the page was told "not now" too often to ask again.
    pub(super) fn quiet(&self, denial: &Denial) -> bool {
        self.put_off.iter().filter(|other| *other == denial).count() >= PUT_OFF_LIMIT
    }
}
/// A site as people know it: its host, and its port when it names one.
fn site_label(origin: &PermissionOrigin) -> String {
    let origin = origin.as_str();
    url::Url::parse(origin)
        .ok()
        .and_then(|url| {
            let host = url.host_str()?.to_owned();
            Some(match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host,
            })
        })
        .unwrap_or_else(|| origin.to_owned())
}
/// The icon and the wording of a question about `kind`.
fn question(kind: PermissionKind) -> (&'static str, &'static str) {
    let (icon, wording) = match kind {
        PermissionKind::Camera => ("camera", "browser-asks-for-camera"),
        PermissionKind::Microphone => ("mic", "browser-asks-for-microphone"),
        PermissionKind::CameraAndMicrophone => ("video", "browser-asks-for-camera-and-microphone"),
        PermissionKind::Geolocation => ("map-pin", "browser-asks-for-location"),
        PermissionKind::Notifications => ("bell", "browser-asks-for-notifications"),
        PermissionKind::MediaKeySystem => ("film", "browser-asks-for-protected-media"),
        PermissionKind::ScreenCapture => ("monitor", "browser-asks-for-screen"),
        _ => ("usb", "browser-asks-for-device"),
    };
    (icon, crate::i18n::tr(wording))
}
/// The permissions a site's choice can be saved for: kind, name and icon.
const PERMISSIONS: [(&str, &str, &str); 4] = [
    ("camera", "Camera", "camera"),
    ("microphone", "Microphone", "mic"),
    ("location", "Location", "map-pin"),
    ("notifications", "Notifications", "bell"),
];
/// One permission with its choice between asking, allowing and blocking.
fn permission_row<'a>(
    (label, icon): (&'a str, &'static str),
    id: String,
    accessible_label: String,
    allowed: Option<bool>,
    command: impl Fn(usize) -> PermissionCommand + 'a,
) -> Element<'a, Message> {
    let command = std::rc::Rc::new(command);
    let ask = std::rc::Rc::clone(&command);
    let index = allowed.map_or(0, |allowed| if allowed { 1 } else { 2 });
    let labels = vec!["Ask".to_owned(), "Allow".into(), "Block".into()];
    let select = enzui_widgets::combo_box::enz_combo_box(
        "",
        labels.clone(),
        Some(labels[index].clone()),
        move |_| c(Command::Permission(ask(0))),
    )
    .id_prefix(id)
    .aria_label(accessible_label)
    .selected_index(Some(index))
    .on_select_index(move |index| c(Command::Permission(command(index))))
    .width(ui_px(110.0))
    .into_element();
    enzui_widgets::preferences_row::enz_preferences_row(label)
        .icon(icon)
        .tokens(popup_row_tokens())
        .control(select)
        .accessory_width(ui_px(110.0))
        .label_min_width(ui_px(100.0))
        .into_element()
}
/// A request refused for the rest of the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Denial {
    container: Option<u64>,
    requesting: String,
    top: String,
    kind: PermissionKind,
}
fn origin_for_denials(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|url| PermissionOrigin::parse(&url.origin().ascii_serialization()))
        .map(|origin| origin.as_str().to_owned())
}
/// The saved choices an answer about `kind` stands for; the other kinds are
/// answered for the session only.
fn remembered_kinds(kind: PermissionKind) -> &'static [&'static str] {
    match kind {
        PermissionKind::Camera => &["camera"],
        PermissionKind::Microphone => &["microphone"],
        PermissionKind::CameraAndMicrophone => &["camera", "microphone"],
        PermissionKind::Geolocation => &["location"],
        PermissionKind::Notifications => &["notifications"],
        _ => &[],
    }
}
impl Denial {
    pub(super) fn new(container: Option<u64>, request: &SitePermissionRequest) -> Self {
        Self {
            container,
            requesting: request.permission.requesting_origin.as_str().to_owned(),
            top: request.permission.top_origin.as_str().to_owned(),
            kind: request.permission.kind,
        }
    }
}
impl App {
    fn denial(&self, request: &SitePermissionRequest) -> Denial {
        Denial::new(
            self.browser.saved.tabs[self.browser.saved.active].container,
            request,
        )
    }
    /// Refuses `request` for the rest of the session.
    fn deny_permission(&mut self, request: &SitePermissionRequest) {
        let denial = self.denial(request);
        if !self.browser.permission_denied.contains(&denial) {
            self.browser.permission_denied.push(denial);
        }
    }
    /// Shows the next question once nothing else holds the window. Runs after
    /// every message, before the next view is drawn.
    pub(crate) fn settle_permission_questions(&mut self) {
        let loading = self.webview.borrow().loading;
        let questions = &mut self.browser.questions;
        if loading && !questions.loading {
            questions.put_off.clear();
        }
        questions.loading = loading;
        let Some(id) = questions.waiting.first().map(|request| request.id) else {
            questions.asked = None;
            if self.browser.panel == Panel::PermissionQuestion {
                self.browser.panel = Panel::None;
            }
            return;
        };
        if matches!(self.browser.panel, Panel::None | Panel::Find)
            && self.browser.library.is_none()
            && !self.browser.address_suggestions_open
            && !self.browser.menu_state.is_open()
        {
            self.browser.panel = Panel::PermissionQuestion;
            self.suspend_webpage_keyboard();
        }
        let questions = &mut self.browser.questions;
        if self.browser.panel != Panel::PermissionQuestion {
            questions.asked = None;
        } else if questions.asked.is_none_or(|(asked, _)| asked != id) {
            questions.asked = Some((id, std::time::Instant::now()));
            questions.remember = false;
        }
    }
    /// Gives the question asked now one answer, together with the same
    /// question asked again behind it.
    fn settle_question(&mut self, allow: bool) -> Option<SitePermissionRequest> {
        let first = self.browser.questions.waiting.first()?.clone();
        let denial = self.denial(&first);
        let (same, others) = std::mem::take(&mut self.browser.questions.waiting)
            .into_iter()
            .partition::<Vec<_>, _>(|request| self.denial(request) == denial);
        self.browser.questions.waiting = others;
        self.browser.questions.asked = None;
        for request in same {
            self.answer_request(&request, allow);
        }
        Some(first)
    }
    fn answer_request(&mut self, request: &SitePermissionRequest, allow: bool) {
        if allow && request.permission.kind == PermissionKind::ScreenCapture {
            let tab = self.browser.saved.tabs[self.browser.saved.active].key;
            let site = site_label(&request.permission.requesting_origin);
            self.browser.sharing.allowed(tab, site);
        }
        self.submit_browser_action(BrowserAction::PermissionAnswer(request.id, allow));
    }
    /// Closes the question without an answer: the page is told no for now, and
    /// nothing is kept.
    pub(super) fn put_off_question(&mut self) {
        if let Some(request) = self.settle_question(false) {
            let denial = self.denial(&request);
            self.browser.questions.put_off.push(denial);
        }
    }
    /// Lets a site of `container` whose choices changed ask again.
    fn forget_denials(&mut self, container: Option<u64>, top: &str) {
        self.browser
            .permission_denied
            .retain(|denial| !(denial.container == container && denial.top == top));
    }
    fn notification_profile_id(
        &self,
        container: Option<u64>,
    ) -> Option<enzui_webkit::web::ProfileId> {
        if self.browser.private {
            return None;
        }
        match container {
            None => Some(enzui_webkit::web::ProfileId::Shared),
            Some(id) => self
                .browser
                .saved
                .containers
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| enzui_webkit::web::ProfileId::Persistent(entry.storage_name())),
        }
    }
    /// Takes away the notifications a site still shows.
    fn revoke_notifications(&mut self, choice: &crate::site_permissions::Choice) {
        if choice.kind == "notifications"
            && let Some(profile) = self.notification_profile_id(choice.container)
        {
            let relays = self
                .browser
                .desktop_notifications
                .revoke_origin(&profile, &choice.requesting);
            self.relay_notifications(relays);
        }
    }
    /// Lets the site ask again.
    fn reset_choice(&mut self, choice: &crate::site_permissions::Choice) {
        self.browser
            .saved
            .site_permissions
            .retain(|saved| saved != choice);
        self.forget_denials(choice.container, &choice.top);
        self.revoke_notifications(choice);
        self.apply_container_permissions(choice.container);
        self.browser.save();
    }
    pub(super) fn permission_command(&mut self, command: PermissionCommand) -> Task<Message> {
        match command {
            PermissionCommand::LocationDisabled(disabled) => {
                if disabled {
                    self.browser.toasts.sticky(
                        "Location is turned off on this computer. Turn it on in Settings › Privacy & Security › Location.",
                    );
                }
            }
            PermissionCommand::DialogNames(id, names) => {
                let checking = &mut self.browser.questions.checking;
                let Some(index) = checking.iter().position(|request| request.id == id) else {
                    return Task::none();
                };
                let request = checking.remove(index);
                let focused = self.webview.borrow().focus.is_focused();
                if names && left_to_dialog(&request, focused) {
                    self.answer_request(&request, true);
                } else {
                    self.browser.questions.push(request);
                }
            }
            PermissionCommand::Reset(choice) => {
                self.reset_choice(&choice);
                if self.browser.panel == Panel::PermissionSettings {
                    self.browser.site_list.menu = None;
                    self.browser.site_list.asking.push(choice);
                }
            }
            PermissionCommand::Change(choice, allowed) => {
                let list = &mut self.browser.site_list;
                list.menu = None;
                list.asking.retain(|asking| !same_subject(asking, &choice));
                let saved = &mut self.browser.saved.site_permissions;
                match saved.iter_mut().find(|saved| same_subject(saved, &choice)) {
                    Some(saved) => saved.allowed = allowed,
                    None => saved.push(crate::site_permissions::Choice {
                        allowed,
                        ..choice.clone()
                    }),
                }
                if !allowed {
                    self.revoke_notifications(&choice);
                }
                self.forget_denials(choice.container, &choice.top);
                self.apply_container_permissions(choice.container);
                self.browser.save();
            }
            PermissionCommand::Manage => {
                self.browser.site_list = SiteList::default();
                return self.browser_command(Command::Panel(Panel::PermissionSettings));
            }
            PermissionCommand::Site(site) => {
                let list = &mut self.browser.site_list;
                list.menu = None;
                list.site = (list.site.as_ref() != Some(&site)).then_some(site);
            }
            PermissionCommand::Menu(menu) => self.browser.site_list.menu = menu,
            PermissionCommand::Forget(site) => {
                for choice in self.browser.saved.site_permissions.clone() {
                    if origin_label(&choice.requesting) == site {
                        self.reset_choice(&choice);
                    }
                }
                let list = &mut self.browser.site_list;
                list.asking
                    .retain(|choice| origin_label(&choice.requesting) != site);
                list.site = None;
                list.menu = None;
            }
            PermissionCommand::Remember(value) => self.browser.questions.remember = value,
            PermissionCommand::Answer(id, allow) => {
                // A press meant for the page, or for the question before this
                // one, answers nothing.
                if !self.browser.questions.asked.is_some_and(|(asked, since)| {
                    asked == id && since.elapsed() >= prompts::READING_TIME
                }) {
                    return Task::none();
                }
                let Some(request) = self.settle_question(allow) else {
                    return Task::none();
                };
                self.browser.panel = Panel::None;
                if !allow {
                    self.deny_permission(&request);
                }
                let kind = request.permission.kind;
                // A site that may show notifications does so long after the
                // page is gone, so that answer is always kept.
                let kinds = remembered_kinds(kind);
                if !kinds.is_empty()
                    && (self.browser.questions.remember || kind == PermissionKind::Notifications)
                {
                    let container = self.browser.saved.tabs[self.browser.saved.active].container;
                    let requesting = request.permission.requesting_origin.as_str().to_owned();
                    let top = request.permission.top_origin.as_str().to_owned();
                    for kind in kinds {
                        self.browser.saved.site_permissions.retain(|choice| {
                            !(choice.container == container
                                && choice.requesting == requesting
                                && choice.top == top
                                && choice.kind == *kind)
                        });
                        self.browser
                            .saved
                            .site_permissions
                            .push(crate::site_permissions::Choice {
                                container,
                                requesting: requesting.clone(),
                                top: top.clone(),
                                kind: (*kind).into(),
                                allowed: allow,
                            });
                    }
                    self.apply_container_permissions(container);
                    self.browser.save();
                }
                if allow && kind == PermissionKind::Geolocation {
                    return Task::perform(location_disabled(), |disabled| {
                        c(Command::Permission(PermissionCommand::LocationDisabled(
                            disabled,
                        )))
                    });
                }
            }
            PermissionCommand::Choice(kind, index) => {
                let tab = &self.browser.saved.tabs[self.browser.saved.active];
                let origin = url::Url::parse(&tab.url)
                    .ok()
                    .and_then(|url| PermissionOrigin::parse(&url.origin().ascii_serialization()))
                    .map(|origin| origin.as_str().to_owned());
                if let Some(origin) = origin {
                    let choices = &mut self.browser.saved.site_permissions;
                    choices.retain(|c| {
                        !(c.container == tab.container
                            && c.requesting == origin
                            && c.top == origin
                            && c.kind == kind)
                    });
                    if index > 0 {
                        choices.push(crate::site_permissions::Choice {
                            container: tab.container,
                            requesting: origin.clone(),
                            top: origin.clone(),
                            kind: kind.into(),
                            allowed: index == 1,
                        });
                    }
                    let container = tab.container;
                    if kind == "notifications"
                        && index != 1
                        && let Some(profile) = self.notification_profile_id(container)
                    {
                        let relays = self
                            .browser
                            .desktop_notifications
                            .revoke_origin(&profile, &origin);
                        self.relay_notifications(relays);
                    }
                    let top =
                        origin_for_denials(&self.browser.saved.tabs[self.browser.saved.active].url);
                    if let Some(top) = top {
                        self.forget_denials(container, &top);
                    }
                    self.apply_container_permissions(container);
                    self.browser.save();
                }
            }
        }
        Task::none()
    }
    pub(super) fn apply_container_permissions(&mut self, container: Option<u64>) {
        let choices = self
            .browser
            .saved
            .site_permissions
            .iter()
            .filter(|choice| choice.container == container)
            .cloned()
            .collect::<Vec<_>>();
        for (index, _) in self
            .browser
            .saved
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.container == container)
        {
            let host = if index == self.browser.saved.active {
                Some(&self.webview)
            } else {
                self.browser
                    .sleeping
                    .get(index)
                    .and_then(Option::as_ref)
                    .map(|tab| &tab.host)
            };
            if let Some(host) = host {
                let host = host.borrow();
                if let (Some(native), Some(view)) = (&host.native, host.live_view) {
                    let _ = native.browse(
                        &host.router,
                        view,
                        BrowserAction::PermissionChoices(choices.clone()),
                    );
                }
            }
        }
    }
    /// The choices the list shows, by site and in the order of the
    /// permissions; the ones set back to asking have no answer.
    fn listed_choices(
        &self,
    ) -> std::collections::BTreeMap<String, Vec<(&crate::site_permissions::Choice, Option<bool>)>>
    {
        let saved = &self.browser.saved.site_permissions;
        let asking = self
            .browser
            .site_list
            .asking
            .iter()
            .filter(|asking| !saved.iter().any(|choice| same_subject(choice, asking)));
        let mut sites = std::collections::BTreeMap::<_, Vec<_>>::new();
        for (choice, allowed) in saved
            .iter()
            .map(|choice| (choice, Some(choice.allowed)))
            .chain(asking.map(|choice| (choice, None)))
        {
            sites
                .entry(origin_label(&choice.requesting))
                .or_default()
                .push((choice, allowed));
        }
        for choices in sites.values_mut() {
            choices.sort_by_key(|(choice, _)| {
                let kind = PERMISSIONS
                    .iter()
                    .position(|(kind, ..)| *kind == choice.kind);
                (
                    choice.container,
                    choice.requesting != choice.top,
                    &choice.top,
                    &choice.requesting,
                    kind,
                )
            });
        }
        sites
    }
    /// Where a saved choice counts when that isn't simply the site itself: in
    /// a container, inside another site, or without a secure connection.
    fn choice_scope(&self, choice: &crate::site_permissions::Choice) -> String {
        let mut parts = Vec::new();
        if let Some(container) = self
            .browser
            .saved
            .containers
            .iter()
            .find(|container| Some(container.id) == choice.container)
        {
            parts.push(container.name.clone());
        }
        if choice.requesting != choice.top {
            parts.push(format!(
                "{} {}",
                crate::i18n::tr("browser-asks-inside-page"),
                origin_label(&choice.top)
            ));
        }
        if choice.requesting.starts_with("http:") {
            parts.push(crate::i18n::tr("browser-permissions-not-secure").to_owned());
        }
        parts.join(" · ")
    }
    pub(super) fn permission_settings_dialog(&self) -> Element<'_, Message> {
        use enzui_widgets::{
            button::{ButtonKind, ButtonSize, enz_button},
            preferences_row::enz_preferences_row,
        };
        let row_tokens = enzui_widgets::preferences_row::PreferencesRowTokens::default();
        let list = &self.browser.site_list;
        let command = |command| c(Command::Permission(command));
        let sites = self.listed_choices();
        let dialog = enzui_widgets::task_dialog::enz_task_dialog(crate::i18n::tr(
            "browser-permissions-title",
        ))
        .width(520.0)
        .on_close(c(Command::Dismiss));
        if sites.is_empty() {
            return dialog
                .subtitle(crate::i18n::tr("browser-permissions-none"))
                .into_surface();
        }
        let rows = sites.into_iter().map(|(site, choices)| {
            let open = list.site.as_ref() == Some(&site);
            let with = |answer| {
                let kinds = choices
                    .iter()
                    .filter(|(_, allowed)| *allowed == Some(answer))
                    .map(|(choice, _)| choice.kind.as_str())
                    .collect::<Vec<_>>();
                names(&kinds)
            };
            let mut summary = [
                (with(true), "browser-permissions-allowed"),
                (with(false), "browser-permissions-blocked"),
            ]
            .into_iter()
            .filter(|(names, _)| !names.is_empty())
            .map(|(names, answer)| format!("{names} {}", crate::i18n::tr(answer)))
            .collect::<Vec<_>>()
            .join(" · ");
            if summary.is_empty() {
                crate::i18n::tr("browser-permissions-asks").clone_into(&mut summary);
            }
            let row = enz_preferences_row(site.clone())
                .icon("globe")
                .subtitle(summary)
                .id_prefix("site-permissions")
                .disclosure(open, command(PermissionCommand::Site(site.clone())))
                .into_element();
            if !open {
                return row;
            }
            let mut body = column![].width(Length::Fill);
            for (index, (choice, allowed)) in choices.into_iter().enumerate() {
                let Some((_, label, icon)) =
                    PERMISSIONS.iter().find(|(kind, ..)| *kind == choice.kind)
                else {
                    continue;
                };
                let change = |allowed| PermissionCommand::Change(choice.clone(), allowed);
                body = body.push(
                    enz_preferences_row(*label)
                        .icon(icon)
                        .subtitle(self.choice_scope(choice))
                        .id(format!("site-permissions-choice-{index}").into())
                        .value_menu(
                            match allowed {
                                None => "Ask",
                                Some(true) => "Allow",
                                Some(false) => "Block",
                            },
                            list.menu == Some(index),
                            command(PermissionCommand::Menu(Some(index))),
                            command(PermissionCommand::Menu(None)),
                            vec![
                                (
                                    "Ask".into(),
                                    command(match allowed {
                                        None => PermissionCommand::Menu(None),
                                        Some(_) => PermissionCommand::Reset(choice.clone()),
                                    }),
                                ),
                                ("Allow".into(), command(change(true))),
                                ("Block".into(), command(change(false))),
                            ],
                        )
                        .into_element(),
                );
            }
            body = body.push(
                iced::widget::container(
                    enz_button(
                        crate::i18n::tr("browser-permissions-forget"),
                        command(PermissionCommand::Forget(site)),
                    )
                    .kind(ButtonKind::Secondary)
                    .size(ButtonSize::Sm)
                    .into_element(),
                )
                .padding([4.0, row_tokens.padding_x]),
            );
            // The choices start where the site's name does.
            let body = iced::widget::container(body).padding(iced::Padding {
                left: row_tokens.icon_slot + row_tokens.gap,
                bottom: 8.0,
                ..iced::Padding::ZERO
            });
            column![row, body].into()
        });
        dialog
            .subtitle(crate::i18n::tr("browser-permissions-about"))
            .content(
                enzui_widgets::row_card::enz_row_section(enzui_widgets::row_card::enz_row_card(
                    rows.enumerate(),
                ))
                .note(crate::i18n::tr("browser-permissions-reload-note"))
                .into_element(),
            )
            .into_surface()
    }
    /// The question a site waits for, under the start of the address.
    pub(super) fn permission_question(&self) -> Option<Element<'_, Message>> {
        use enzui_widgets::{
            button::{ButtonKind, ButtonSize, enz_button},
            checkbox::enz_checkbox,
        };
        use iced::widget::{Space, container, row, text::Wrapping};
        if self.browser.panel != Panel::PermissionQuestion {
            return None;
        }
        let request = self.browser.questions.waiting.first()?;
        let permission = &request.permission;
        let (icon, wording) = question(permission.kind);
        let p = &self.look().palette;
        let accent = p.accent;
        // A long name wraps: its end is what tells one site from another.
        let mut words = column![
            text(site_label(&permission.requesting_origin))
                .size(ui_px(15.0))
                .font(enzui_theme::text_defaults::font(
                    enzui_theme::FontRole::Ui,
                    enzui_theme::WeightRung::Semibold,
                ))
                .wrapping(Wrapping::WordOrGlyph),
            text(wording).size(ui_px(14.0)),
        ]
        .spacing(2)
        .width(Length::Fill);
        if permission.requesting_origin != permission.top_origin {
            words = words.push(
                text(format!(
                    "{} {}",
                    crate::i18n::tr("browser-asks-inside-page"),
                    site_label(&permission.top_origin)
                ))
                .size(ui_px(12.0))
                .wrapping(Wrapping::WordOrGlyph)
                .color(p.text_muted),
            );
        }
        let mut body = column![
            row![
                container(
                    enzui_widgets::icon::enz_icon(icon)
                        .size(icon_px(18.0))
                        .tint_theme_tone(enzui_widgets::icon::IconTone::Accent)
                        .into_element()
                )
                .center(icon_px(36.0))
                .style(move |_| container::Style {
                    background: Some(accent.scale_alpha(0.16).into()),
                    border: iced::border::rounded(18),
                    ..Default::default()
                }),
                words
            ]
            .spacing(12)
        ]
        .spacing(16);
        if permission.kind == PermissionKind::ScreenCapture {
            body = body.push(
                text(crate::i18n::tr("browser-asks-for-screen-note"))
                    .size(ui_px(12.0))
                    .color(p.text_muted),
            );
        }
        if permission.kind != PermissionKind::Notifications
            && !remembered_kinds(permission.kind).is_empty()
        {
            body = body.push(
                enz_checkbox(
                    self.browser.questions.remember,
                    crate::i18n::tr("browser-asks-remember"),
                    |value| c(Command::Permission(PermissionCommand::Remember(value))),
                )
                .into_element(),
            );
        }
        let answer = |label, kind, allow| {
            enz_button(
                crate::i18n::tr(label),
                c(Command::Permission(PermissionCommand::Answer(
                    request.id, allow,
                ))),
            )
            .kind(kind)
            .size(ButtonSize::Md)
            .into_element()
        };
        Some(
            body.push(
                row![
                    Space::new().width(Length::Fill),
                    answer("browser-asks-block", ButtonKind::Secondary, false),
                    answer("browser-asks-allow", ButtonKind::Accent, true),
                ]
                .spacing(8),
            )
            .into(),
        )
    }
    /// The choices saved for other sites shown inside a page of `top`, by site.
    fn embedded_choices(
        &self,
        container: Option<u64>,
        top: Option<&str>,
    ) -> std::collections::BTreeMap<&str, Vec<&crate::site_permissions::Choice>> {
        let mut sites = std::collections::BTreeMap::<_, Vec<_>>::new();
        for choice in &self.browser.saved.site_permissions {
            if choice.container == container
                && Some(choice.top.as_str()) == top
                && choice.requesting != choice.top
            {
                sites
                    .entry(choice.requesting.as_str())
                    .or_default()
                    .push(choice);
            }
        }
        sites
    }
    pub(super) fn site_permissions_panel(&self) -> Element<'_, Message> {
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let mut body = column![heading(
            "sliders-horizontal",
            "Site permissions",
            site_name(&tab.url)
        )]
        .spacing(10);
        let origin = url::Url::parse(&tab.url)
            .ok()
            .and_then(|u| PermissionOrigin::parse(&u.origin().ascii_serialization()))
            .map(|o| o.as_str().to_owned());
        if origin.is_none() {
            return column![
                heading(
                    "sliders-horizontal",
                    "Browser page",
                    "No website permissions"
                ),
                text(crate::i18n::tr(
                    "browser-this-page-is-part-of-the-browser-and-does-not-re"
                ))
                .size(ui_px(13.0))
            ]
            .spacing(10)
            .into();
        }
        let mut rows = column![].spacing(4);
        for (kind, label, icon) in PERMISSIONS {
            let choice = self.browser.saved.site_permissions.iter().find(|c| {
                c.container == tab.container
                    && Some(&c.top) == origin.as_ref()
                    && c.requesting == c.top
                    && c.kind == kind
            });
            rows = rows.push(permission_row(
                (label, icon),
                format!("site-permission-{kind}"),
                format!("{label} permission"),
                choice.map(|choice| choice.allowed),
                move |index| PermissionCommand::Choice(kind, index),
            ));
        }
        body = body.push(rows);
        for (site, choices) in self.embedded_choices(tab.container, origin.as_deref()) {
            let name = PermissionOrigin::parse(site)
                .map_or_else(|| site.to_owned(), |origin| site_label(&origin));
            let mut rows = column![].spacing(4);
            for (kind, label, icon) in PERMISSIONS {
                let Some(choice) = choices.iter().find(|choice| choice.kind == kind) else {
                    continue;
                };
                let saved = (*choice).clone();
                rows = rows.push(permission_row(
                    (label, icon),
                    format!("site-permission-{site}-{kind}"),
                    format!("{label} permission for {name}"),
                    Some(choice.allowed),
                    move |index| match index {
                        0 => PermissionCommand::Reset(saved.clone()),
                        index => PermissionCommand::Change(saved.clone(), index == 1),
                    },
                ));
            }
            body = body
                .push(enzui_widgets::divider::enz_divider().into_element())
                .push(
                    column![
                        text(name)
                            .size(ui_px(14.0))
                            .font(enzui_theme::text_defaults::font(
                                enzui_theme::FontRole::Ui,
                                enzui_theme::WeightRung::Semibold,
                            ))
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        text(crate::i18n::tr("browser-permissions-inside-page"))
                            .size(ui_px(12.0))
                            .color(self.look().palette.text_muted),
                    ]
                    .spacing(2),
                )
                .push(rows);
        }
        body.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_dialog_that_names_the_site_replaces_the_question() {
        let mut app = crate::browser::browser_tests::app();
        app.webview.borrow_mut().focus_gained();
        let top = PermissionOrigin::parse("https://meet.example").expect("origin");
        let request = |id, site: Option<&str>| SitePermissionRequest {
            id: PageRequestId::new(id),
            permission: enzui_webkit::site_permissions::SitePermission {
                requesting_origin: top.clone(),
                top_origin: top.clone(),
                kind: PermissionKind::ScreenCapture,
            },
            display_site: site.map(str::to_owned),
        };
        assert!(left_to_dialog(&request(1, Some("meet.example")), true));
        assert!(!left_to_dialog(&request(1, Some("meet.example")), false));
        assert!(!left_to_dialog(&request(1, None), true));
        let mut embedded = request(1, Some("meet.example"));
        embedded.permission.top_origin =
            PermissionOrigin::parse("https://outer.example").expect("origin");
        assert!(!left_to_dialog(&embedded, true));

        let mut asked_after = |id, cancelled, names| {
            let task = app
                .browser
                .questions
                .check_dialog(request(id, Some("meet.example")));
            drop(task);
            if cancelled {
                app.browser.questions.cancel(PageRequestId::new(id));
            }
            let command = PermissionCommand::DialogNames(PageRequestId::new(id), names);
            let _ = app.permission_command(command);
            app.browser.questions.drain().len()
        };
        assert_eq!(asked_after(2, false, false), 1, "the portal names nobody");
        assert_eq!(asked_after(3, false, true), 0);
        assert_eq!(asked_after(4, true, false), 0, "the page gave up");
    }
    #[test]
    fn a_refused_request_is_not_asked_again_until_the_sites_choices_change() {
        let mut app = crate::browser::browser_tests::app();
        let active = app.browser.saved.active;
        app.browser.saved.tabs[active].url = "https://example.test/".into();
        let request = |id, kind| SitePermissionRequest {
            id: PageRequestId::new(id),
            permission: enzui_webkit::site_permissions::SitePermission {
                requesting_origin: PermissionOrigin::parse("https://example.test").expect("origin"),
                top_origin: PermissionOrigin::parse("https://example.test").expect("origin"),
                kind,
            },
            display_site: None,
        };
        let ask = |app: &mut App, request: &SitePermissionRequest| {
            app.browser.questions.push(request.clone());
            app.settle_permission_questions();
        };
        let answer = |app: &mut App, id, allow| {
            let early = app.permission_command(PermissionCommand::Answer(id, allow));
            drop(early);
            assert!(
                app.browser.questions.asked.is_some(),
                "a press in the first moment answers nothing"
            );
            std::thread::sleep(prompts::READING_TIME);
            let _ = app.permission_command(PermissionCommand::Answer(id, allow));
            app.settle_permission_questions();
        };
        let camera = request(1, PermissionKind::Camera);
        ask(&mut app, &camera);
        let later = request(2, PermissionKind::Geolocation);
        ask(&mut app, &later);
        let _ = app.permission_command(PermissionCommand::Remember(true));
        answer(&mut app, camera.id, false);
        assert!(
            app.browser
                .saved
                .site_permissions
                .iter()
                .any(|choice| choice.kind == "camera" && !choice.allowed),
            "a remembered block is saved"
        );
        assert!(
            app.browser
                .permission_denied
                .contains(&app.denial(&request(3, PermissionKind::Camera)))
        );
        assert_eq!(
            app.browser.questions.asked.map(|(id, _)| id),
            Some(later.id),
            "the second question follows the first"
        );
        assert!(!app.browser.questions.remember);
        let location = app.denial(&later);
        for id in [later.id, PageRequestId::new(4)] {
            assert!(!app.browser.questions.quiet(&location));
            let _ = app.update(c(Command::Dismiss));
            assert!(
                !app.browser.permission_denied.contains(&location),
                "closing the question is not a block"
            );
            if id == later.id {
                ask(&mut app, &request(4, PermissionKind::Geolocation));
            }
        }
        assert!(
            app.browser.questions.quiet(&location),
            "a page that keeps asking is not shown again"
        );
        let allowed = request(5, PermissionKind::Geolocation);
        ask(&mut app, &allowed);
        answer(&mut app, allowed.id, true);
        assert!(
            !app.browser
                .saved
                .site_permissions
                .iter()
                .any(|choice| choice.kind == "location"),
            "an answer is kept only when asked to"
        );
        let _ = app.permission_command(PermissionCommand::Choice("camera", 0));
        assert!(
            app.browser.permission_denied.is_empty(),
            "changing the site's choices lets it ask again"
        );
        assert!(
            !app.browser
                .saved
                .site_permissions
                .iter()
                .any(|choice| choice.kind == "camera")
        );
    }
    #[test]
    fn permission_reset_preserves_other_container_and_embedded_origin_choices() {
        let mut app = crate::browser::browser_tests::app();
        let choice = crate::site_permissions::Choice {
            container: None,
            requesting: "https://example.com".into(),
            top: "https://example.com".into(),
            kind: "camera".into(),
            allowed: true,
        };
        let mut container = choice.clone();
        container.container = Some(42);
        let mut embedded = choice.clone();
        embedded.requesting = "https://embedded.example.com".into();
        app.browser.saved.site_permissions =
            vec![choice.clone(), container.clone(), embedded.clone()];
        let _ = app.permission_command(PermissionCommand::Reset(choice.clone()));
        assert_eq!(
            app.browser.saved.site_permissions,
            vec![container.clone(), embedded.clone()],
            "reset is scoped to one exact remembered choice"
        );
        let _ = app.permission_command(PermissionCommand::Reset(choice));
        assert_eq!(
            app.browser.saved.site_permissions,
            vec![container.clone(), embedded.clone()],
            "replayed reset cannot affect another permission"
        );
        let _ = app.permission_command(PermissionCommand::Change(embedded.clone(), false));
        embedded.allowed = false;
        assert_eq!(
            app.browser.saved.site_permissions,
            vec![container, embedded.clone()]
        );
        let shown = app.embedded_choices(None, Some("https://example.com"));
        assert_eq!(
            shown.into_values().flatten().collect::<Vec<_>>(),
            [&embedded],
            "the page lists what was saved for the sites inside it"
        );
    }
    #[test]
    fn a_listed_site_keeps_a_choice_set_back_to_asking_until_it_is_forgotten() {
        let mut app = crate::browser::browser_tests::app();
        let choice = crate::site_permissions::Choice {
            container: None,
            requesting: "https://example.com:443".into(),
            top: "https://example.com:443".into(),
            kind: "camera".into(),
            allowed: true,
        };
        app.browser.saved.site_permissions = vec![choice.clone()];
        let _ = app.permission_command(PermissionCommand::Manage);
        let _ = app.permission_command(PermissionCommand::Reset(choice.clone()));
        assert!(app.browser.saved.site_permissions.is_empty());
        assert_eq!(app.listed_choices()["example.com"], [(&choice, None)]);
        let _ = app.permission_command(PermissionCommand::Change(choice, false));
        assert_eq!(app.browser.saved.site_permissions.len(), 1);
        assert_eq!(app.listed_choices()["example.com"][0].1, Some(false));
        let _ = app.permission_command(PermissionCommand::Forget("example.com".into()));
        assert!(app.browser.saved.site_permissions.is_empty());
        assert!(app.listed_choices().is_empty());
    }
}
