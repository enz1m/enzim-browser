use enzui_core::{
    app_data::AppId,
    portal::{
        completion::CompletionSignal,
        dbus_backend::{DbusBackend, PortalIdentity},
        notification::{
            DesktopNotification, DesktopNotificationClient, NotificationAction,
            NotificationActionId, NotificationBackend, NotificationBackendCommand,
            NotificationBackendError, NotificationBackendEvent, NotificationBackendStats,
            NotificationError, NotificationEvent, NotificationIcon, NotificationId,
            NotificationOperationId, NotificationShutdown,
            freedesktop::FreedesktopNotificationBackend,
        },
        sandbox::{SandboxEvidence, is_sandboxed},
    },
};
use enzui_theme::text_scale::ui_px;
use enzui_webkit::{
    page::NotificationRequest,
    web::{ProfileId, ViewId, WebProfile},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Policy {
    #[default]
    Ask,
    #[serde(other)]
    Block,
}
#[derive(Clone, Debug)]
pub(crate) enum Command {
    Policy(usize),
    Wake,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) tab: u64,
    pub(crate) view: ViewId,
    pub(crate) profile: WebProfile,
    pub(crate) native_id: u64,
}
#[derive(Debug)]
pub(crate) enum Relay {
    Click(Target, Option<enzui_core::activation::ActivationContext>),
    Close(Target),
}
/// The web app a notification comes from instead of the browser.
pub(crate) struct Sender {
    launcher: String,
    host: String,
    icon: Vec<u8>,
}
impl Sender {
    pub(crate) fn of(
        window: Option<&crate::browser::web_apps_ui::AppWindow>,
        host: &crate::webview::WebViewService,
        request: &enzui_webkit::page::NotificationRequest,
    ) -> Option<Self> {
        let window = window?;
        let app = &window.app;
        if !window.owns_document(host) || request.origin.as_ref()?.as_str() != app.origin() {
            return None;
        }
        Some(Self {
            launcher: app.launcher_id(),
            host: app.host(),
            icon: app.icon_bytes(),
        })
    }
}
struct Shown {
    id: NotificationId,
    target: Target,
    origin: String,
    tag: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Portal,
    Freedesktop,
}

impl Route {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "the portal sandbox classifier accepts borrowed evidence"
    )]
    fn for_evidence(evidence: &SandboxEvidence) -> Self {
        if is_sandboxed(evidence) {
            Self::Portal
        } else {
            Self::Freedesktop
        }
    }
}

enum Backend {
    Portal(Box<DbusBackend>),
    Freedesktop(FreedesktopNotificationBackend),
    #[cfg(test)]
    Fake(tests::FakeBackend),
}

impl NotificationBackend for Backend {
    fn notification_application_id(&self) -> Option<&AppId> {
        match self {
            Self::Portal(backend) => backend.notification_application_id(),
            Self::Freedesktop(backend) => backend.notification_application_id(),
            #[cfg(test)]
            Self::Fake(backend) => backend.notification_application_id(),
        }
    }

    fn submit_notification(
        &mut self,
        command: NotificationBackendCommand,
    ) -> Result<NotificationOperationId, NotificationBackendError> {
        match self {
            Self::Portal(backend) => backend.submit_notification(command),
            Self::Freedesktop(backend) => backend.submit_notification(command),
            #[cfg(test)]
            Self::Fake(backend) => backend.submit_notification(command),
        }
    }

    fn poll_notification_event(&mut self) -> Option<NotificationBackendEvent> {
        match self {
            Self::Portal(backend) => backend.poll_notification_event(),
            Self::Freedesktop(backend) => backend.poll_notification_event(),
            #[cfg(test)]
            Self::Fake(backend) => backend.poll_notification_event(),
        }
    }

    fn notification_completion_signal(&self) -> Option<CompletionSignal> {
        match self {
            Self::Portal(backend) => backend.notification_completion_signal(),
            Self::Freedesktop(backend) => backend.notification_completion_signal(),
            #[cfg(test)]
            Self::Fake(backend) => backend.notification_completion_signal(),
        }
    }

    fn notification_stats(&self) -> NotificationBackendStats {
        match self {
            Self::Portal(backend) => backend.notification_stats(),
            Self::Freedesktop(backend) => backend.notification_stats(),
            #[cfg(test)]
            Self::Fake(backend) => backend.notification_stats(),
        }
    }
}

type Client = DesktopNotificationClient<Backend>;
#[derive(Default)]
pub(crate) struct State {
    client: Option<Client>,
    shown: VecDeque<Shown>,
    owner_seen: bool,
    activation: enzui_core::activation::ActivationBroker,
}
impl State {
    fn client(&mut self) -> Result<&mut Client, String> {
        if self.client.is_none() {
            let id = AppId::new("dev.enzim.Browser")
                .map_err(|_| "Invalid desktop notification identity.".to_owned())?;
            let backend = match Route::for_evidence(&SandboxEvidence::from_host()) {
                Route::Portal => Backend::Portal(Box::new(
                    DbusBackend::for_application(id.clone(), PortalIdentity::Sandbox)
                        .map_err(|_| "Desktop notifications are unavailable.".to_owned())?,
                )),
                Route::Freedesktop => Backend::Freedesktop(
                    FreedesktopNotificationBackend::new(id.clone())
                        .map_err(|_| "Desktop notifications are unavailable.".to_owned())?,
                ),
            };
            self.client = Some(DesktopNotificationClient::new(id, backend));
        }
        self.client
            .as_mut()
            .ok_or_else(|| "Desktop notifications are unavailable.".into())
    }
    pub(crate) fn shutdown(&mut self) -> Option<iced::Task<()>> {
        let mut client = self.client.take()?;
        self.shown.clear();
        Some(iced::Task::perform(
            async move {
                let Some(signal) = client.backend().notification_completion_signal() else {
                    return;
                };
                let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
                let mut seen = signal.generation();
                let mut pending = client
                    .begin_shutdown(NotificationShutdown::Withdraw)
                    .into_iter()
                    .filter_map(Result::ok)
                    .map(|receipt| receipt.operation)
                    .collect::<Vec<_>>();
                loop {
                    while let Some(event) = client.poll_event() {
                        match event {
                            NotificationEvent::Operation { receipt, .. } => {
                                pending.retain(|id| *id != receipt.operation);
                            }
                            NotificationEvent::ServiceChanged {
                                available: false, ..
                            } => return,
                            _ => {}
                        }
                    }
                    if pending.is_empty() {
                        return;
                    }
                    match tokio::time::timeout_at(deadline, signal.wait_after(seen)).await {
                        Ok(generation) => seen = generation,
                        Err(_) => return,
                    }
                }
            },
            |()| (),
        ))
    }
    pub(crate) fn subscription(&self) -> iced::Subscription<crate::Message> {
        self.client
            .as_ref()
            .map_or_else(iced::Subscription::none, |client| {
                client.wake_subscription().map(|_| {
                    crate::browser::c(crate::browser::Command::Notifications(Command::Wake))
                })
            })
    }
    fn retire(&mut self, shown: Shown) -> Relay {
        if let Some(client) = &mut self.client {
            let _ = client.withdraw(&shown.id);
        }
        Relay::Close(shown.target)
    }
    pub(crate) fn show(
        &mut self,
        target: Target,
        request: NotificationRequest,
        policy: Policy,
        private: bool,
        sender: Option<Sender>,
    ) -> (Vec<Relay>, Option<String>) {
        let Some(origin) = request
            .origin
            .as_ref()
            .map(|origin| origin.as_str().to_owned())
        else {
            return (vec![Relay::Close(target)], None);
        };
        if policy == Policy::Block || private {
            return (vec![Relay::Close(target)], None);
        }
        let mut relays = Vec::new();
        if let Some(tag) = &request.tag
            && let Some(index) = self.shown.iter().position(|shown| {
                shown.target.profile == target.profile
                    && shown.origin == origin
                    && shown.tag.as_ref() == Some(tag)
            })
            && let Some(old) = self.shown.remove(index)
        {
            relays.push(self.retire(old));
        }
        while self.shown.len() >= 32 {
            if let Some(old) = self.shown.pop_front() {
                relays.push(self.retire(old));
            }
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = notification_id(
            &target.profile,
            &origin,
            serial,
            sender.as_ref().map(|sender| sender.launcher.as_str()),
        );
        let title = bounded(&request.title, 256).replace('\0', "");
        let text = bounded(&request.body, 12 * 1024).replace('\0', "");
        // Under its app's name, a site need not be named again.
        let body = if sender.as_ref().is_some_and(|sender| {
            crate::web_apps::host(&origin).as_deref() == Some(sender.host.as_str())
        }) {
            text
        } else {
            format!("{origin}\n{text}")
        };
        // Only the portal takes a picture as it is.
        let icon = match sender {
            Some(sender)
                if !sender.icon.is_empty()
                    && Route::for_evidence(&SandboxEvidence::from_host()) == Route::Portal =>
            {
                NotificationIcon::Bytes(sender.icon)
            }
            _ => NotificationIcon::Themed(vec!["web-browser-symbolic".into()]),
        };
        let notification = DesktopNotification::new(
            id.clone(),
            if title.is_empty() {
                "Website notification".into()
            } else {
                title
            },
        )
        .body(body)
        .icon(icon)
        .default_action(NotificationAction::new(
            NotificationActionId::new("open").expect("static action id"),
        ));
        let result = self.client().and_then(|client| match client.send(notification) {
            Ok(_) | Err(NotificationError::Deferred) => Ok(()),
            Err(_) => Err(
                "Desktop notification delivery was not accepted. Check your desktop's notification settings.".into()
            ),
        });
        match result {
            Ok(()) => {
                self.shown.push_back(Shown {
                    id,
                    target,
                    origin,
                    tag: request.tag,
                });
                (relays, None)
            }
            Err(error) => {
                relays.push(Relay::Close(target));
                (relays, Some(error))
            }
        }
    }
    pub(crate) fn native_closed(&mut self, view: ViewId, id: u64) {
        if let Some(index) = self
            .shown
            .iter()
            .position(|shown| shown.target.view == view && shown.target.native_id == id)
            && let Some(shown) = self.shown.remove(index)
        {
            self.retire(shown);
        }
    }
    pub(crate) fn drain(&mut self) -> Vec<Relay> {
        let mut relays = Vec::new();
        while let Some(event) = self.client.as_mut().and_then(Client::poll_event) {
            match event {
                NotificationEvent::Action(mut action) => {
                    if let Some(shown) = self.shown.iter().find(|shown| shown.id == action.notification_id)
                        && let Ok(context) = self.activation.admit_notification_invocation(&mut action, Instant::now())
                    {
                        relays.push(Relay::Click(shown.target.clone(), context));
                    }
                }
                NotificationEvent::Closed { notification_id, .. } => {
                    if let Some(index) = self.shown.iter().position(|shown| shown.id == notification_id)
                        && let Some(shown) = self.shown.remove(index)
                    {
                        relays.push(Relay::Close(shown.target));
                    }
                }
                NotificationEvent::ServiceChanged { available, .. } => {
                    if self.owner_seen || !available {
                        relays.extend(self.clear());
                    }
                    self.owner_seen = true;
                }
                NotificationEvent::ActionDeliveryUnavailable => relays.extend(self.clear()),
                NotificationEvent::Operation { receipt, outcome }
                    if matches!(receipt.kind, enzui_core::portal::notification::NotificationReceiptKind::Send(_))
                        && matches!(outcome,
                            enzui_core::portal::notification::NotificationOperationOutcome::Unavailable
                            | enzui_core::portal::notification::NotificationOperationOutcome::Unsupported(_)
                            | enzui_core::portal::notification::NotificationOperationOutcome::Denied
                            | enzui_core::portal::notification::NotificationOperationOutcome::Failed
                        ) =>
                {
                    if let Some(index) = self.shown.iter().position(|shown| shown.id == receipt.notification_id)
                        && let Some(shown) = self.shown.remove(index)
                    {
                        relays.push(self.retire(shown));
                    }
                }
                _ => {}
            }
        }
        relays
    }
    pub(crate) fn clear(&mut self) -> Vec<Relay> {
        let shown = self.shown.drain(..).collect::<Vec<_>>();
        shown.into_iter().map(|shown| self.retire(shown)).collect()
    }
    pub(crate) fn tab_closed(&mut self, tab: u64) {
        let mut index = 0;
        while index < self.shown.len() {
            if self.shown[index].target.tab == tab {
                if let Some(shown) = self.shown.remove(index) {
                    self.retire(shown);
                }
            } else {
                index += 1;
            }
        }
    }
    pub(crate) fn revoke_origin(&mut self, profile: &ProfileId, origin: &str) -> Vec<Relay> {
        let normalized = enzui_webkit::site_permissions::PermissionOrigin::parse(origin);
        let origin = normalized.as_ref().map_or(
            origin,
            enzui_webkit::site_permissions::PermissionOrigin::as_str,
        );
        let mut relays = Vec::new();
        let mut index = 0;
        while index < self.shown.len() {
            if self.shown[index].target.profile.id() == *profile
                && self.shown[index].origin == origin
            {
                if let Some(shown) = self.shown.remove(index) {
                    relays.push(self.retire(shown));
                }
            } else {
                index += 1;
            }
        }
        relays
    }
}
fn site_key(profile: &WebProfile, origin: &str) -> String {
    let mut hasher = Sha256::new();
    match profile.id() {
        ProfileId::Shared => hasher.update(b"shared\0"),
        ProfileId::Persistent(name) => {
            hasher.update(b"persistent\0");
            hasher.update(name.as_bytes());
            hasher.update(b"\0");
        }
        ProfileId::Ephemeral(token) => {
            hasher.update(b"ephemeral\0");
            hasher.update(token.to_le_bytes());
            hasher.update(b"\0");
        }
    }
    hasher.update(origin.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}
fn process_nonce() -> u64 {
    static NONCE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *NONCE.get_or_init(|| {
        let mut bytes = [0u8; 8];
        if getrandom::fill(&mut bytes).is_ok() {
            u64::from_le_bytes(bytes)
        } else {
            u64::from(std::process::id())
        }
    })
}
fn notification_id(
    profile: &WebProfile,
    origin: &str,
    serial: u64,
    launcher: Option<&str>,
) -> NotificationId {
    let site = site_key(profile, origin);
    let nonce = process_nonce();
    let sender = launcher.map(|id| format!("{id}:")).unwrap_or_default();
    NotificationId::new(format!("{sender}website-{site}-{nonce:016x}-{serial}"))
        .expect("bounded native notification id")
}
fn bounded(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default().into()
}

impl crate::App {
    pub(crate) fn notification_command(&mut self, command: Command) -> iced::Task<crate::Message> {
        match command {
            Command::Wake => {
                let relays = self.browser.desktop_notifications.drain();
                self.relay_notifications(relays);
            }
            Command::Policy(index) => {
                if self.browser.private {
                    return iced::Task::none();
                }
                self.browser.saved.notifications = if index == 1 {
                    Policy::Block
                } else {
                    Policy::Ask
                };
                self.apply_notification_policy();
                self.browser.save();
            }
        }
        iced::Task::none()
    }
    pub(crate) fn apply_notification_policy(&mut self) {
        let enabled = !self.browser.private && self.browser.saved.notifications == Policy::Ask;
        for host in std::iter::once(&self.webview)
            .chain(self.browser.sleeping.iter().flatten().map(|tab| &tab.host))
        {
            let host = host.borrow();
            if let (Some(native), Some(view)) = (&host.native, host.live_view) {
                let _ = native.browse(
                    &host.router,
                    view,
                    crate::webview_native::BrowserAction::NotificationsEnabled(enabled),
                );
            }
        }
        if !enabled {
            let relays = self.browser.desktop_notifications.clear();
            self.relay_notifications(relays);
        }
    }
    pub(crate) fn relay_notifications(&mut self, relays: Vec<Relay>) {
        for relay in relays {
            let (target, context, clicked) = match relay {
                Relay::Click(target, context) => (target, context, true),
                Relay::Close(target) => (target, None, false),
            };
            let Some(index) = self
                .browser
                .saved
                .tabs
                .iter()
                .position(|tab| tab.key == target.tab)
            else {
                continue;
            };
            let host = if index == self.browser.saved.active {
                Some(&self.webview)
            } else {
                self.browser
                    .sleeping
                    .get(index)
                    .and_then(Option::as_ref)
                    .map(|tab| &tab.host)
            };
            let valid = if let Some(host) = host {
                let host = host.borrow();
                if host.live_view == Some(target.view)
                    && host.profile == target.profile
                    && let Some(native) = &host.native
                {
                    let action = if clicked {
                        crate::webview_native::BrowserAction::NotificationClick(target.native_id)
                    } else {
                        crate::webview_native::BrowserAction::NotificationClose(target.native_id)
                    };
                    let _ = native.browse(&host.router, target.view, action);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if clicked && valid {
                let task = self.browser_command(crate::browser::Command::Select(index));
                self.pending_tasks.push(task);
                if let Some(window) = self.window_id {
                    let task = if let Some(context) = context {
                        context.activate(window, Instant::now()).map(|_| {
                            crate::browser::c(crate::browser::Command::Notifications(Command::Wake))
                        })
                    } else {
                        iced::window::gain_focus(window)
                    };
                    self.pending_tasks.push(task);
                }
            }
        }
    }
    pub(crate) fn notification_settings(&self) -> iced::Element<'_, crate::Message> {
        let labels = vec!["Ask before allowing".into(), "Never allow".into()];
        let selected = usize::from(self.browser.saved.notifications == Policy::Block);
        let control = enzui_widgets::combo_box::enz_combo_box(
            "",
            labels.clone(),
            Some(labels[selected].clone()),
            |_| crate::browser::c(crate::browser::Command::Notifications(Command::Policy(0))),
        )
        .id_prefix("website-notifications-policy")
        .selected_index(Some(selected))
        .on_select_index(|index| {
            crate::browser::c(crate::browser::Command::Notifications(Command::Policy(
                index,
            )))
        })
        .into_element();
        enzui_widgets::preferences_group::enz_preferences_group(self.settings_row(crate::browser::settings_search::Section::Notifications, "Website notifications", enzui_widgets::preferences_row::enz_preferences_row("Website notifications").icon("bell").subtitle("Let websites ask for desktop notifications, or block every request. Your desktop controls Do Not Disturb.").control(control).accessory_width(ui_px(205.0)).into_element())).title("Notifications").bordered(true).into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use enzui_core::portal::notification::{NotificationBackendAction, NotificationBackendOutcome};
    use enzui_webkit::site_permissions::PermissionOrigin;

    pub(super) struct FakeBackend {
        next_op: u64,
        sent: Vec<NotificationId>,
        withdrawn: Vec<NotificationId>,
        events: VecDeque<NotificationBackendEvent>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                next_op: 0,
                sent: Vec::new(),
                withdrawn: Vec::new(),
                events: VecDeque::from([NotificationBackendEvent::OwnerChanged {
                    generation: 1,
                    available: true,
                }]),
            }
        }

        fn push_click(&mut self, id: &NotificationId) {
            self.events.push_back(NotificationBackendEvent::Action(
                NotificationBackendAction {
                    notification_id: id.as_str().to_owned(),
                    action_id: "open".to_owned(),
                    target: None,
                    activation_token: None,
                    response: None,
                    malformed: false,
                    owner_generation: 1,
                    received_at: Instant::now(),
                },
            ));
        }
    }

    impl NotificationBackend for FakeBackend {
        fn submit_notification(
            &mut self,
            command: NotificationBackendCommand,
        ) -> Result<NotificationOperationId, NotificationBackendError> {
            self.next_op += 1;
            let op = NotificationOperationId::new(self.next_op);
            let outcome = match command {
                NotificationBackendCommand::Send(notice) => {
                    self.sent.push(notice.id().clone());
                    NotificationBackendOutcome::Sent
                }
                NotificationBackendCommand::Withdraw(id) => {
                    self.withdrawn.push(id);
                    NotificationBackendOutcome::Withdrawn
                }
            };
            self.events.push_back(NotificationBackendEvent::Operation {
                operation: op,
                owner_generation: 1,
                outcome,
            });
            Ok(op)
        }

        fn poll_notification_event(&mut self) -> Option<NotificationBackendEvent> {
            self.events.pop_front()
        }
    }

    fn fake_state() -> State {
        let app_id = AppId::new("dev.enzim.Browser").expect("static app id");
        let client = DesktopNotificationClient::new(app_id, Backend::Fake(FakeBackend::new()));
        let mut state = State {
            client: Some(client),
            ..State::default()
        };
        let _ = state.drain();
        state
    }

    fn fake_backend(state: &mut State) -> &mut FakeBackend {
        match state.client.as_mut().expect("client").backend_mut() {
            Backend::Fake(backend) => backend,
            _ => unreachable!("test uses fake backend"),
        }
    }

    fn request(id: u64, origin: &str, title: &str, tag: Option<&str>) -> NotificationRequest {
        NotificationRequest {
            id,
            origin: Some(PermissionOrigin::parse(origin).expect("valid origin")),
            title: title.to_owned(),
            body: "body".to_owned(),
            tag: tag.map(str::to_owned),
        }
    }

    fn target(tab: u64, view: u64, profile: WebProfile, native_id: u64) -> Target {
        Target {
            tab,
            view: ViewId::new(view),
            profile,
            native_id,
        }
    }

    #[test]
    fn tag_replacement_revocation_and_clicks_isolate_sites() {
        let mut state = fake_state();
        let profile = WebProfile::shared();
        let alpha_target = target(1, 1, profile.clone(), 10);
        let beta_target = target(2, 2, profile, 20);
        let (relays, error) = state.show(
            alpha_target.clone(),
            request(10, "https://alpha.example", "Alpha 1", Some("shared-tag")),
            Policy::Ask,
            false,
            None,
        );
        assert!(relays.is_empty() && error.is_none(), "alpha send succeeds");
        let (relays, error) = state.show(
            beta_target.clone(),
            request(20, "https://beta.example", "Beta 1", Some("shared-tag")),
            Policy::Ask,
            false,
            None,
        );
        assert!(
            relays.is_empty() && error.is_none(),
            "same tag on another site must not retire alpha"
        );
        let _ = state.drain();

        let alpha_id = fake_backend(&mut state).sent[0].clone();
        let beta_id = fake_backend(&mut state).sent[1].clone();
        assert_ne!(alpha_id, beta_id, "sites receive distinct notification ids");

        let relays = state.revoke_origin(&ProfileId::Shared, "https://alpha.example");
        assert_eq!(relays.len(), 1, "revoking alpha closes alpha notification");
        assert!(
            matches!(&relays[0], Relay::Close(closed) if *closed == alpha_target),
            "revocation closes only alpha target"
        );
        assert_eq!(
            fake_backend(&mut state).withdrawn,
            vec![alpha_id],
            "withdrawing alpha must not withdraw beta"
        );

        fake_backend(&mut state).push_click(&beta_id);
        let relays = state.drain();
        assert_eq!(relays.len(), 1, "clicking beta still delivers click relay");
        assert!(
            matches!(&relays[0], Relay::Click(clicked, None) if *clicked == beta_target),
            "beta click routes to beta tab"
        );
    }
}
