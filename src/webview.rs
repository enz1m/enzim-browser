//! Native page state, input routing and frame publication.

use enzui_core::media::{BoundedFrameSink, Delivery, Generation as MediaGeneration, Rgba8Frame};
use enzui_webkit::ime_bridge::{ImeEffect, ImeTransition, NativeImeReport, WebViewIme};
use enzui_webkit::visibility::{ViewLifecycle, ViewVisibility};
use enzui_webkit::web::Traversal;
use enzui_webkit::web::focus::{FocusHandoff, HandoffOutcome, TabReply};
use enzui_webkit::web::frame::{FramePlan, FrameSeq};
use enzui_webkit::web::ime::{
    CaretRect, IME_TEXT_REDACTION, ImeClose, PageInput, Preedit, PublishedIme, Purpose,
    ToolkitImeEvent, diagnostic_ime_event,
};
use enzui_webkit::web::policy::{NavContext, PermissionKind, PolicyUrl, RequestKind, WebPolicy};
use enzui_webkit::web::profile::WebProfile;
use enzui_webkit::web::view_id::{Generation, ViewId, ViewRouter};
use enzui_webview::convert;

use enzui_webkit::mode::{self, BackendMode, ModeError, ResolvedBackend};
use enzui_webkit::page_a11y::{AccessibleSource, PageA11y, PageNodeAddress, PageNodeKey, atspi};
use enzui_webkit::page_action::{PageActionDispatch, PageActionDispatchOutcome};
use enzui_webkit::page_delivery::{PageA11yDelivery, PageActionRoute, PageDelivery, PublishedPage};
use enzui_webkit::protocol::{EngineCommand, EngineEvent};
use enzui_webkit::session::{PolicySession, SessionResolve};

#[derive(Debug)]
pub(crate) struct CannedAtspiNode {
    role: u32,
    name: String,
    children: Vec<CannedAtspiNode>,
    address: Option<PageNodeAddress>,
    actions: Vec<String>,
}

impl CannedAtspiNode {
    fn leaf(role: u32, name: &str) -> Self {
        Self {
            role,
            name: name.to_owned(),
            children: Vec::new(),
            // Every node the walk produces has an address; whether it is
            // *operable* is decided by its actions, below.
            address: Some(PageNodeAddress::new(
                ":1.196",
                format!("/org/a11y/atspi/accessible/{}", name.replace(' ', "-")),
            )),
            actions: Vec::new(),
        }
    }
    // A control that reports a real machine-readable AT-SPI action.
    fn actionable(role: u32, name: &str, action: &str) -> Self {
        let mut node = Self::leaf(role, name);
        node.actions.push(action.to_owned());
        node
    }
}

impl AccessibleSource for CannedAtspiNode {
    fn atspi_role(&self) -> u32 {
        self.role
    }
    fn accessible_name(&self) -> &str {
        &self.name
    }
    fn accessible_children(&self) -> &[Self] {
        &self.children
    }
    fn accessible_address(&self) -> Option<PageNodeAddress> {
        self.address.clone()
    }
    fn accessible_actions(&self) -> &[String] {
        &self.actions
    }
}

fn demo_page() -> CannedAtspiNode {
    let mut root = CannedAtspiNode::leaf(atspi::DOCUMENT_WEB, "Probe Demo Page");
    root.children = vec![
        CannedAtspiNode::leaf(atspi::HEADING, "Demo Page Heading"),
        CannedAtspiNode::actionable(atspi::PUSH_BUTTON, "Demo Page Button", "click"),
        CannedAtspiNode::actionable(atspi::LINK, "Demo Page Link", "jump"),
        CannedAtspiNode::leaf(atspi::ENTRY, "Demo Page Field"),
    ];
    root
}

// Pre-attestation status: neither empty nor a pass, so a never-asked route
// never reads as asked-and-satisfied.
pub(crate) const NEVER_CHECKED: &str = "not checked yet";

#[derive(Debug)]
pub(crate) enum SignInAnswer {
    Pending(String),
    Current,
    Previous,
}

/// Why a back or forward step was refused; see [`WebViewService::history_refusal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryRefusal {
    /// The entry is a sign-in answer that has already been sent.
    SignInExpired,
    /// Another entry on this computer or the local network.
    Local,
    /// An entry the destination policy refused for another reason.
    Other,
}

#[derive(Debug)]
#[allow(
    dead_code,
    reason = "Diagnostic protocol state is retained for native qualification."
)]
pub(crate) struct WebViewService {
    pub(crate) tls: Option<String>,
    pub(crate) page_background: Option<iced::Color>,
    pub(crate) page_events: Vec<enzui_webkit::page::PageEvent>,
    // The view router managing live/stale generations.
    pub(crate) router: ViewRouter,
    pub(crate) live_view: Option<ViewId>,
    pub(crate) paste_epoch: u64,
    // URL equality cannot distinguish two documents loaded at the same address.
    pub(crate) extension_epoch: u64,
    // Starts strict (default-deny).
    pub(crate) policy: WebPolicy,
    pub(crate) focus: FocusHandoff,
    pub(crate) frame_plan: Option<FramePlan>,
    pub(crate) next_seq: u64,
    pub(crate) profile: WebProfile,
    pub(crate) loading: bool,
    /// How far the load on show has come, 0 to 1, as the engine estimates.
    pub(crate) load_progress: f32,
    /// The secure page on show took in something over plain HTTP.
    pub(crate) mixed_content: bool,
    pub(crate) initial_paint: crate::page_loading::InitialPaint,
    // The newest 256 diagnostics, limited to 2048 UTF-8 bytes per line.
    pub(crate) log: crate::diagnostic_log::DiagnosticLog,
    // The last policy decision result, for display.
    pub(crate) last_decision: Option<String>,
    // The last focus outcome, for display.
    pub(crate) last_focus_outcome: Option<String>,
    // The last frame verdict, for display.
    pub(crate) last_frame_verdict: Option<String>,

    pub(crate) backend: Result<ResolvedBackend, ModeError>,
    // The view-scoped session granting Camera: requests would be allowed live —
    // which is what makes the `ViewGone` case load-bearing.
    pub(crate) session: PolicySession,
    // Last engine-mediated policy outcome, for display; `None` until an engine
    // flow runs.
    pub(crate) last_engine_outcome: Option<String>,
    // Last app-to-engine command, for display: proves the direction is exercised.
    pub(crate) last_engine_command: Option<String>,

    // -- The ACTUAL presented surface --
    //
    // Bounded CPU-RGBA sink of the real decoded buffers; the widget borrows
    // `displayed`, so discarded stale frames never reach the screen.
    pub(crate) sink: BoundedFrameSink,
    // Sink generation, lockstepped with the view generation on recreate; a
    // distinct type from `web::Generation`, tracked explicitly.
    pub(crate) sink_generation: MediaGeneration,
    // View lifecycle: hidden views go quiescent, closing releases buffers;
    // drives whether the route presents a live surface.
    pub(crate) lifecycle: ViewLifecycle,
    pub(crate) scale_factor: f32,
    // Last forwarded input event, for display: proves real-geometry driving.
    pub(crate) last_input: Option<String>,
    pub(crate) page_delivery: PageA11yDelivery,
    // What the last page-a11y delivery attempt did, for the route to render.
    pub(crate) last_page_delivery: Option<String>,
    // Last routed AT action, for display: proves activation reached a specific
    // object rather than being dropped.
    pub(crate) last_page_action: Option<String>,
    // Generation-owned page IME: owning `ViewId`, caret, composition. The widget
    // translates through real bounds/clip; stale claims reach neither.
    pub(crate) page_ime: WebViewIme,
    // Live native page (`wpe` build, opened route): pump, reports, snapshots and
    // effects turn this service from typed model into real page adopter.
    pub(crate) native: Option<crate::webview_native::NativePage>,
    pub(crate) preferred_dark: Option<bool>,
    pub(crate) preferred_system_font: Option<String>,
    pub(crate) zoom_percent: i32,
    /// The site this view's zoom was last set for.
    pub(crate) zoom_site: Option<String>,
    /// The window a page opened that this tab's view is to be made around,
    /// by the number its opener's worker keeps it under.
    pub(crate) adopt: Option<u64>,
    // Most recent valid integer allocation from the real view; retained pageless
    // so session open/recreate can size WPE before first load.
    pub(crate) native_viewport: Option<enzui_webkit::ViewportSize>,
    // Secure per-process scratch rooting the profile store (leased clone); timed-out
    // detached jobs and crash residue retained — see [`crate::webview_scratch`]..
    pub(crate) native_scratch: Option<std::sync::Arc<crate::webview_scratch::SecureScratch>>,
    // No-native-page reason, verbatim on screen: failures must not read as
    // unloaded pages.
    pub(crate) native_error: Option<String>,
    // Typed refusal from the synchronous native bootstrap-dispatch seam.
    pub(crate) native_open_error: Option<crate::webview_native::NativeOpenError>,
    // Most recent worker failure, typed: rendered as `native_error`, while gates
    // inspect this — timeouts never read as missing updates.
    pub(crate) native_worker_error: Option<crate::webview_native::NativeWorkerError>,
    // Cached sandbox verdict, never attested inside `view`; explicit refreshes,
    // timestamped so stale verdicts read as stale.
    pub(crate) sandbox_status: String,
    // How many times [`WebViewService::refresh_sandbox`] has run. `0` means
    // the status line is showing "never checked", not a pass.
    pub(crate) sandbox_checks: u32,
    // Document title, including the diagnostic fixture's focus reports.
    pub(crate) dom_report: Option<String>,
    // The address of the document on show, not of a pending load.
    pub(crate) location: Option<String>,
    /// The Browser, not the page, started the load under way: set by its
    /// own navigations and by a new view, cleared when a document commits.
    pub(crate) host_navigation: bool,
    /// The Browser's load under way goes back, forward or reloads, rather
    /// than to an address someone chose or a page asked for.
    pub(crate) history_navigation: bool,
    /// The Browser's load under way goes back or forward: its target is an
    /// entry of the tab's history, which the address bar does not show.
    pub(crate) history_step: bool,
    pub(crate) sign_in_answer: Option<SignInAnswer>,
    /// Names the latest failure, so a refused local destination is acted
    /// on once, as it arrives, and never again on a later update.
    pub(crate) failure_serial: u64,
    // Native titles can follow Finished; bind refreshes to the exact inserted visit.
    pub(crate) history_visit: Option<crate::history::RecordedVisit>,
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    // Last `apply_ime_effect` result, truthfully: `Ok` or the typed refusal.
    pub(crate) last_effect_result: Option<String>,
    pub(crate) last_clipboard: Option<enzui_webkit::ClipboardOutcome>,
    pub(crate) pending_copy: Option<crate::webview_native::SelectionText>,
    // Native WPE focus observed on the most recent worker update.
    pub(crate) native_view_focused: Option<bool>,
    // Tick counter, so snapshots are throttled below the frame rate.
    pub(crate) native_ticks: u64,
    pub(crate) native_visual_revision: u64,
    native_metadata: Option<std::sync::Arc<crate::webview_native::NativeMetadata>>,
    pub(crate) last_ime_effect: Option<ImeEffect>,
    // What the last page-IME transition did, for the route to render.
    pub(crate) last_ime: Option<String>,
    pub(crate) page_cursor: Option<String>,
    snapshot_scale: Option<(MediaGeneration, u64, f32)>,
    pub(crate) gpu_frame: Option<enzui_webview::gpu::GpuFrame>,
    pub(crate) gpu_source: Option<enzui_webview::gpu::GpuFrameSource>,
    /// New GPU frames are kept from the screen (the source keeps showing the one it has):
    /// a pinch's scaled picture stays until the page has drawn itself at the new zoom
    pub(crate) hold_frames: bool,
    /// GPU frames received so far
    pub(crate) frames_in: u64,
    // Frames offered while HIDDEN: the quiescence counter. Correct routes hold it
    // at 0; non-zero is a wakeup that should not have happened.
    pub(crate) hidden_offer_attempts: u64,
}

// Production dispatch port: authorizes through the same generation-owned
// delivery the native port uses — one composition, not two paths.
#[derive(Debug, Default)]
struct RoutedActionPort;

impl PageActionDispatch for RoutedActionPort {
    fn dispatch_page_action(
        &mut self,
        router: &ViewRouter,
        live: ViewId,
        delivery: &PageA11yDelivery,
        key: &PageNodeKey,
    ) -> PageActionDispatchOutcome {
        match delivery.route_action(router, live, key) {
            PageActionRoute::Routed { view, .. } => PageActionDispatchOutcome::Dispatched {
                view,
                key: key.clone(),
            },
            PageActionRoute::NoPublishedPage => PageActionDispatchOutcome::Refused {
                reason: format!("{key}: no page published; nothing activated"),
            },
            PageActionRoute::StaleView { published, live } => PageActionDispatchOutcome::Refused {
                reason: format!(
                    "{key}: REFUSED stale page (published generation {}, live {})",
                    published.0, live.0
                ),
            },
            PageActionRoute::ViewNotLive { slot, asked, live } => {
                PageActionDispatchOutcome::Refused {
                    reason: format!(
                        "{key}: REFUSED, view slot {slot} generation {} is not live (live: {:?})",
                        asked.0,
                        live.map(|g| g.0)
                    ),
                }
            }
            PageActionRoute::UnknownNode { key } => PageActionDispatchOutcome::Refused {
                reason: format!("{key}: no such node in the live page"),
            },
            PageActionRoute::NotActionable { key } => PageActionDispatchOutcome::Refused {
                reason: format!("{key}: node is not actionable"),
            },
        }
    }
}

impl Default for WebViewService {
    fn default() -> Self {
        Self::new()
    }
}

impl WebViewService {
    /// Marks a new failure on show; see [`Self::failure_serial`].
    pub(crate) fn note_failure(&mut self) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.failure_serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Forgets a local destination the page was refused, once it has been
    /// opened or the tab has gone elsewhere, so it is never acted on twice.
    pub(crate) fn discard_local_refusal(&mut self) {
        let refused = match &self.native_worker_error {
            Some(crate::webview_native::NativeWorkerError::LocalRefused { .. }) => true,
            Some(crate::webview_native::NativeWorkerError::Command { detail, .. }) => {
                detail.contains("destination REFUSED")
            }
            Some(_) => false,
            None => self
                .native_error
                .as_deref()
                .is_some_and(|error| error.contains("destination REFUSED")),
        };
        if refused {
            self.native_worker_error = None;
            self.native_error = None;
        }
    }

    /// A back or forward step the destination policy refused, and why. The
    /// refusal does not name the entry, and the address bar still shows the
    /// page the tab was leaving.
    pub(crate) fn history_refusal(&self) -> Option<HistoryRefusal> {
        if !self.history_step {
            return None;
        }
        let detail = match &self.native_worker_error {
            Some(crate::webview_native::NativeWorkerError::Command { detail, .. }) => {
                detail.as_str()
            }
            Some(_) => return None,
            None => self.native_error.as_deref()?,
        };
        if !detail.contains("destination REFUSED") {
            return None;
        }
        // An address on this computer is refused for plain HTTP once no
        // grant allows it, or for its address when it uses HTTPS.
        let local = detail.contains("destination-not-public");
        let this_computer = detail.contains("Loopback") || detail.contains("cleartext-refused");
        Some(
            if matches!(self.sign_in_answer, Some(SignInAnswer::Previous)) && this_computer {
                HistoryRefusal::SignInExpired
            } else if local {
                HistoryRefusal::Local
            } else {
                HistoryRefusal::Other
            },
        )
    }

    /// The tab's title while its page shows a refused address: the page
    /// behind it, and so its title, is still the one the tab came from.
    pub(crate) fn refusal_title(&self, address: &str) -> Option<String> {
        // Only while the error page shows: a later load clears the page's
        // error but can leave the refusal that caused it behind.
        self.native_error.as_ref()?;
        let host = |url: &str| {
            url::Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_else(|| url.to_owned())
        };
        match &self.native_worker_error {
            Some(
                crate::webview_native::NativeWorkerError::LocalRefused { url }
                | crate::webview_native::NativeWorkerError::DestinationRefused { url, .. },
            ) => return Some(host(url)),
            Some(crate::webview_native::NativeWorkerError::Command { .. }) | None => {}
            Some(_) => return None,
        }
        match self.history_refusal() {
            Some(HistoryRefusal::SignInExpired) => return Some("Sign-in page expired".to_owned()),
            Some(HistoryRefusal::Local | HistoryRefusal::Other) => {
                return Some("Page not opened".to_owned());
            }
            None => {}
        }
        // The Browser's own load refused before it started names its
        // address in the address bar.
        let detail = match &self.native_worker_error {
            Some(crate::webview_native::NativeWorkerError::Command { detail, .. }) => {
                detail.as_str()
            }
            _ => self.native_error.as_deref()?,
        };
        (detail.contains("destination REFUSED")
            && !self.history_step
            && crate::browser::local::names_local_network(address))
        .then(|| host(address))
    }

    /// Whether the page's process ended under it. The page is gone but its
    /// tab still stands for it: the title it had stays.
    pub(crate) fn page_stopped(&self) -> bool {
        self.native_error.is_some()
            && matches!(
                self.native_worker_error,
                Some(crate::webview_native::NativeWorkerError::Renderer { .. })
            )
    }
}

impl WebViewService {
    // Create a fresh service with a view in slot 0 and a strict policy.
    #[must_use]
    pub(crate) fn new() -> Self {
        let mut router = ViewRouter::new();
        static NEXT_SLOT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let view = router.create(NEXT_SLOT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let profile = WebProfile::shared();
        let frame_plan = FramePlan::new(view.generation());

        let backend = mode::resolve(BackendMode::Native);

        // The engine's session grants Camera: allowed live, turned `ViewGone` by the
        // view-scoped guard after a crash-recreate.
        let mut session = PolicySession::new(WebPolicy::strict().grant(PermissionKind::Camera));
        session.open_view(view);

        // First page snapshot delivered here — it borrows `router`, so it cannot
        // live in the struct literal.
        let mut page_delivery = PageA11yDelivery::new();
        page_delivery.offer(&router, view, PageA11y::from_source(&demo_page()));

        let mut log = crate::diagnostic_log::DiagnosticLog::default();
        log.push("Service created with view in slot 0".to_owned());
        log.push(format!(
            "Backend mode resolve(Native) → {}",
            match &backend {
                Ok(b) => format!("Ok({:?})", b.mode()),
                Err(e) => format!("Err({e:?})"),
            }
        ));

        WebViewService {
            tls: None,
            page_background: None,
            page_events: Vec::new(),
            router,
            live_view: Some(view),
            paste_epoch: 0,
            extension_epoch: 0,
            policy: WebPolicy::strict(),
            focus: FocusHandoff::new(),
            frame_plan: Some(frame_plan),
            next_seq: 1,
            profile,
            loading: false,
            load_progress: 0.0,
            mixed_content: false,
            initial_paint: Default::default(),
            log,
            last_decision: None,
            last_focus_outcome: None,
            last_frame_verdict: None,
            backend,
            session,
            last_engine_outcome: None,
            last_engine_command: None,
            page_delivery,
            last_page_delivery: None,
            last_page_action: None,
            sink: BoundedFrameSink::new(MediaGeneration::FIRST),
            sink_generation: MediaGeneration::FIRST,
            lifecycle: ViewLifecycle::new(),
            scale_factor: 2.0,
            last_input: None,
            page_ime: WebViewIme::new(),
            native: None,
            preferred_dark: None,
            preferred_system_font: None,
            zoom_percent: 100,
            zoom_site: None,
            adopt: None,
            native_viewport: None,
            native_scratch: None,
            native_view_focused: None,
            native_ticks: 0,
            native_visual_revision: 0,
            native_metadata: None,
            native_error: None,
            native_open_error: None,
            native_worker_error: None,
            sandbox_status: NEVER_CHECKED.to_owned(),
            sandbox_checks: 0,
            dom_report: None,
            location: None,
            host_navigation: true,
            history_navigation: false,
            history_step: false,
            sign_in_answer: None,
            failure_serial: 0,
            history_visit: None,
            can_go_back: false,
            can_go_forward: false,
            last_effect_result: None,
            last_clipboard: None,
            pending_copy: None,
            last_ime_effect: None,
            last_ime: None,
            page_cursor: None,
            snapshot_scale: None,
            gpu_frame: None,
            gpu_source: None,
            hold_frames: false,
            frames_in: 0,
            hidden_offer_attempts: 0,
        }
    }

    pub(crate) const FRAME_W: u32 = 64;
    // See [`FRAME_W`](Self::FRAME_W).
    pub(crate) const FRAME_H: u32 = 48;

    fn demo_frame(&self, seq: u64) -> Rgba8Frame {
        let (w, h) = (Self::FRAME_W, Self::FRAME_H);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                // A gradient that shifts with seq, so consecutive frames differ.
                let r = ((x * 255 / w) as u8).wrapping_add(seq as u8);
                let g = (y * 255 / h) as u8;
                let b = 0x80u8;
                pixels.extend_from_slice(&[r, g, b, 0xFF]);
            }
        }
        Rgba8Frame::new(
            self.sink_generation,
            enzui_core::frame_plan::FrameSeq(seq),
            w,
            h,
            pixels,
        )
        .expect("a fixed-geometry demo frame is always valid")
    }

    // Navigate to an HTTPS URL — should be allowed by the strict policy.
    pub(crate) fn navigate_https(&mut self) {
        let url = "https://example.com/page";
        let id = self.policy.open(RequestKind::Navigation(NavContext {
            url: PolicyUrl::new(url),
            user_initiated: true,
        }));
        let outcome = self.policy.resolve(id);
        let msg = format!("Navigate {url}: {outcome:?}");
        self.log.push(msg.clone());
        self.last_decision = Some(msg);
    }

    // Navigate to a novel unknown scheme — MUST be denied by the allow-list.
    pub(crate) fn navigate_bad_scheme(&mut self) {
        let url = "weirdproto://payload/evil";
        let id = self.policy.open(RequestKind::Navigation(NavContext {
            url: PolicyUrl::new(url),
            user_initiated: true,
        }));
        let outcome = self.policy.resolve(id);
        let msg = format!("Navigate {url}: {outcome:?}");
        self.log.push(msg.clone());
        self.last_decision = Some(msg);
    }

    // Request an unknown permission — MUST be denied.
    pub(crate) fn request_unknown_permission(&mut self) {
        let id = self
            .policy
            .open(RequestKind::Permission(PermissionKind::Unknown(9999)));
        let outcome = self.policy.resolve(id);
        let msg = format!("Unknown permission: {outcome:?}");
        self.log.push(msg.clone());
        self.last_decision = Some(msg);
    }

    // Gain focus with a page focusable.
    pub(crate) fn focus_gained(&mut self) {
        let outcome = self.focus.focus_gained(true);
        let msg = format!(
            "Focus gained → {outcome:?}, key_target={:?}",
            self.focus.key_target()
        );
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    // Forward a Tab to the page (the Tab protocol).
    pub(crate) fn forward_tab(&mut self) {
        let outcome = self.focus.tab(Traversal::Next);
        let msg = format!("Tab → {outcome:?}");
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    // Page answers "Consumed" to a Tab — focus stays.
    pub(crate) fn page_consumed_tab(&mut self) {
        let generation = self.focus.generation();
        let outcome = self.focus.page_tab_reply(generation, TabReply::Consumed);
        let msg = format!("Page consumed Tab → {outcome:?}");
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    // Page answers "Exhausted" — focus leaves the widget.
    pub(crate) fn page_exhausted_tab(&mut self) {
        let generation = self.focus.generation();
        let outcome = self.focus.page_tab_reply(generation, TabReply::Exhausted);
        let msg = format!("Page exhausted Tab → {outcome:?}");
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    // Deliver a stale Tab reply (from the PREVIOUS generation) — must be
    // discarded.
    pub(crate) fn deliver_stale_tab_reply(&mut self) {
        // Use generation 0 which is always stale after any event.
        let outcome = self
            .focus
            .page_tab_reply(Generation::FIRST, TabReply::Consumed);
        let msg = format!("Stale Tab reply (generation 0) → {outcome:?}");
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    pub(crate) fn focus_lost(&mut self) {
        let outcome = self.focus.focus_lost();
        let msg = format!(
            "Focus lost → {outcome:?}, preedit={:?}",
            self.focus.preedit_owner()
        );
        self.log.push(msg.clone());
        self.last_focus_outcome = Some(msg);
    }

    // Offer a frame at the current generation.
    pub(crate) fn offer_frame(&mut self) {
        // Hidden views request no frames: count and refuse instead of decoding
        // pixels nobody sees.
        if !self.lifecycle.frame_request().is_request() {
            self.hidden_offer_attempts += 1;
            let msg = format!(
                "Offer frame SUPPRESSED (view {:?}); hidden_offer_attempts={}",
                self.lifecycle.visibility(),
                self.hidden_offer_attempts
            );
            self.log.push(msg.clone());
            self.last_frame_verdict = Some(msg);
            return;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        let frame = self.demo_frame(seq);
        let delivery = self.sink.deliver(frame);
        self.lifecycle.acquire_buffer();
        // Dual-report consistency: diagnostics read plan and sink, which must agree.
        if let Some(ref mut plan) = self.frame_plan {
            let generation = plan.generation();
            plan.offer(FrameSeq(seq), generation);
        }
        let msg = format!(
            "Offer frame seq={seq} → {delivery:?}, sink_retained={} ({} bytes)",
            self.sink.retained_buffers(),
            self.sink.retained_bytes()
        );
        self.log.push(msg.clone());
        self.last_frame_verdict = Some(msg);
    }

    // Present the in-flight frame (mark displayed) in the real sink.
    pub(crate) fn present_frame(&mut self) {
        let displayed_seq = self.sink.present().map(|f| f.seq().0);
        if let Some(ref mut plan) = self.frame_plan {
            plan.present();
        }
        let msg = format!(
            "Present → displayed_seq={displayed_seq:?}, sink_retained={} ({} bytes)",
            self.sink.retained_buffers(),
            self.sink.retained_bytes()
        );
        self.log.push(msg.clone());
        self.last_frame_verdict = Some(msg);
    }

    // Offer a frame at a stale generation — must be discarded by the sink and
    // never become the displayed frame the widget presents.
    pub(crate) fn offer_stale_frame(&mut self) {
        let seq = self.next_seq;
        self.next_seq += 1;
        // A frame carrying the FIRST generation, which is stale after a recreate.
        let (w, h) = (Self::FRAME_W, Self::FRAME_H);
        let stale = Rgba8Frame::new(
            MediaGeneration::FIRST,
            enzui_core::frame_plan::FrameSeq(seq),
            w,
            h,
            vec![0u8; (w * h * 4) as usize],
        )
        .expect("fixed-geometry stale frame is valid");
        let delivery = self.sink.deliver(stale);
        if let Some(ref mut plan) = self.frame_plan {
            plan.offer(FrameSeq(seq), Generation::FIRST);
        }
        let msg = format!("Stale frame (generation 0) seq={seq} → {delivery:?}");
        self.log.push(msg.clone());
        self.last_frame_verdict = Some(msg);
    }

    // Recreate the view (simulate crash recovery).
    pub(crate) fn recreate_view(&mut self) {
        self.initial_paint = Default::default();
        let was_closed = self.lifecycle.is_shut_down();
        let new_view = self.router.recreate(0);
        // The old view's generation is now stale.
        if let Some(old) = self.live_view {
            self.log.push(format!(
                "Recreated view: old generation={}, new generation={}",
                old.generation().0,
                new_view.generation().0
            ));
        }
        self.live_view = Some(new_view);
        self.discard_gpu_frame();
        // Closed-then-recreated reopens visibly; ordinary crashes preserve the
        // old hidden/visible state.
        if was_closed {
            self.lifecycle = ViewLifecycle::new();
        }

        // Generation-bound native page: focus out, drop, and rebind a replacement
        // — never dispatch into the old session under the fresh id.
        if let Some(old_native) = self.native.take() {
            match old_native.recreate(&self.router, new_view, self.native_viewport) {
                Ok(page) => {
                    self.native = Some(page);
                    self.native_error = None;
                }
                Err(error) => {
                    self.native_error = Some(format!(
                        "native page recreation for generation {} failed: {error}",
                        new_view.generation().0
                    ));
                }
            }
        }
        self.frame_plan = Some(FramePlan::new(new_view.generation()));
        // Advance the sink: crashed-generation buffers freed, displayed kept
        // against flashing; late FIRST-generation frames now discard.
        if was_closed {
            debug_assert_eq!(
                self.sink.retained_buffers(),
                0,
                "closed views retain no queued frames"
            );
            debug_assert_eq!(
                self.sink.generation(),
                self.sink_generation,
                "sink and source generations must agree"
            );
        } else {
            self.sink_generation = self.sink_generation.next();
            self.sink.replace_source(self.sink_generation);
        }
        // Fresh generation restarts focus and IME — first of two guards against
        // a dead page's composition outliving its view.
        self.focus = FocusHandoff::new();
        let closed = self.page_ime.close(&mut self.focus, ImeClose::Crash);
        self.last_ime_effect = None;
        self.last_ime = Some(format!("closed={closed} (crash recovery)"));
        // Teach the session the new generation: the old generation's late requests
        // now resolve to `ViewGone` and cannot authorise the recreated view.
        self.session.open_view(new_view);
        // Drop the crashed tree so nothing publishes pre-walk: first of two guards;
        // deleting this only delays unpublishing, never leaks dead controls.
        if self.page_delivery.invalidate(new_view.slot()) {
            self.log
                .push("Page a11y tree invalidated (crashed generation)".to_owned());
        }
        self.last_page_delivery = Some(format!(
            "page a11y cleared on recreate to generation {}",
            new_view.generation().0
        ));
    }

    // The page focused a text field whose caret is at `(x, y)` in logical view
    // pixels. `secure` marks a password field.
    pub(crate) fn page_focus_input(&mut self, x: f32, y: f32, secure: bool) {
        let Some(view) = self.live_view else {
            self.last_ime = Some("no live view: nothing to focus".to_owned());
            return;
        };
        // Real page open: focusing means clicking the field — the caret comes from
        // WebKit's own notification, never a host-announced rectangle.
        if self.native.is_some() {
            let css_y = if secure {
                crate::webview_native::PASSWORD_TOP
            } else {
                crate::webview_native::TEXT_TOP
            } + crate::webview_native::FIELD_HEIGHT / 2.0;
            self.native_click(200.0, css_y);
            return;
        }
        // Same native report shape and bridge as the wpe build: raw WebKit purpose
        // value, no second model.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "demo caret coordinates, well inside i32"
        )]
        let report = NativeImeReport {
            focused: true,
            // Logical extents: device extents divided by the 2x scale would shrink
            // the caret twice under the translation-only contract.
            caret: Some((x as i32, y as i32, 1, 18)),
            purpose: if secure {
                enzui_webkit::web::ime::WEBKIT_INPUT_PURPOSE_PASSWORD
            } else {
                0
            },
        };
        let transition = self
            .page_ime
            .apply_report(&self.router, view, &mut self.focus, &report);
        let purpose = enzui_webkit::web::purpose_from_webkit(report.purpose);
        self.last_ime = Some(format!("{transition:?} ({purpose:?})"));
        self.log.push(format!(
            "page IME: focus at ({x}, {y}) purpose={purpose:?} -> {transition:?}"
        ));
    }

    // Page composing `text`: with a real page open this round-trips as the system
    // IME event through the one route, generation-checked.
    pub(crate) fn page_preedit(&mut self, text: &str) {
        if self.native.is_some() {
            let event = ToolkitImeEvent::Preedit(text.to_owned(), Some(0..text.len()));
            self.route_toolkit_ime(&event);
            return;
        }
        let Some(view) = self.live_view else {
            self.last_ime = Some("no live view: nothing to compose".to_owned());
            return;
        };
        let preedit = Preedit {
            content: text.to_owned(),
            selection: Some(0..text.len()),
        };
        let outcome = self
            .page_ime
            .set_preedit(&self.router, view, &mut self.focus, preedit);
        self.last_ime = Some(format!("preedit {IME_TEXT_REDACTION} -> {outcome:?}"));
    }

    // Composition finished; `text` goes into the page — natively as iced's own
    // `Commit` event through the one route.
    pub(crate) fn page_commit(&mut self, text: &str) {
        if self.native.is_some() {
            self.route_toolkit_ime(&ToolkitImeEvent::Commit(text.to_owned()));
            return;
        }
        let Some(view) = self.live_view else {
            self.last_ime = Some("no live view: nothing to commit".to_owned());
            return;
        };
        let outcome = self
            .page_ime
            .commit(&self.router, view, &mut self.focus, text);
        self.last_ime = Some(format!("commit {IME_TEXT_REDACTION} -> {outcome:?}"));
    }

    // Close the page IME for `why` (focus loss, blur, hide, crash).
    pub(crate) fn page_close_ime(&mut self, why: ImeClose) {
        let was_open = self.page_ime.close(&mut self.focus, why);
        self.last_ime = Some(format!("closed={was_open} ({why:?})"));
    }

    // The real page, behind this route.

    // Re-read the WebProcess sandbox verdict: the one sandbox-I/O place, called
    // from messages and page-open — never from `view`.
    pub(crate) fn refresh_sandbox(&mut self) {
        self.sandbox_status = match enzui_webkit::sandbox::preflight() {
            Ok(()) => enzui_webkit::sandbox::attest_current_process().summary(),
            Err(refusal) => format!("start refused: {refusal}"),
        };
        self.sandbox_checks += 1;
    }

    /// Drops a page whose worker has stopped, so the next navigation opens a
    /// fresh one instead of failing on a closed command queue. Returns
    /// whether a page was dropped.
    pub(crate) fn reap_finished_native(&mut self) -> bool {
        if !self
            .native
            .as_ref()
            .is_some_and(crate::webview_native::NativePage::finished)
        {
            return false;
        }
        self.native = None;
        self.native_scratch = None;
        self.log
            .push("native page worker stopped; opening a new page".to_owned());
        true
    }

    pub(crate) fn open_native(&mut self) {
        self.open_native_with_retention(true);
    }

    pub(crate) fn open_reserved_native(&mut self) {
        self.open_native_with_retention(false);
    }

    fn open_native_with_retention(&mut self, retain_profile: bool) {
        #[cfg(feature = "benchmark")]
        crate::webview_native::trace_navigation("open-native");
        let Some(view) = self.live_view else {
            self.native_error = Some("no live view to bind a native page to".to_owned());
            return;
        };
        self.native_open_error = None;
        self.native_worker_error = None;
        // Fail closed before constructing anything native: no page in an
        // unconfined WebProcess. App-level refusal so the route can say why.
        if let Err(refusal) = enzui_webkit::sandbox::preflight() {
            let why = refusal.to_string();
            self.log.push(format!("native page refused: {why}"));
            self.native_error = Some(why);
            self.sandbox_status = format!("start refused: {refusal}");
            self.sandbox_checks += 1;
            return;
        }
        // No shared temp dir on a shipping path: the profile scratch must be a
        // 0700 per-uid exclusive directory — see `crate::webview_scratch`.
        let scratch = match crate::webview_scratch::SecureScratch::open_for_native_webview() {
            Ok(s) => s,
            Err(e) => {
                self.native = None;
                self.native_scratch = None;
                self.native_error = Some(e.clone());
                self.log.push(format!("native page refused: {e}"));
                self.refresh_sandbox();
                return;
            }
        };
        // Surface XDG refusals even when WPE construction fails: the fallback
        // stays a verified owner-only directory, with the reason logged.
        if let Some(note) = scratch.refusal_note() {
            self.log.push(note);
        }
        let scratch = std::sync::Arc::new(scratch);
        let scratch_note = scratch.path().to_owned();
        let open = if retain_profile {
            crate::webview_native::NativePage::open_with_profile
        } else {
            crate::webview_native::NativePage::open_reserved_with_profile
        };
        let opened = match self.adopt.take() {
            Some(popup) => crate::webview_native::NativePage::open_adopted_with_profile(
                &self.router,
                view,
                std::sync::Arc::clone(&scratch),
                (self.native_viewport, self.sink_generation),
                self.profile.clone(),
                popup,
            ),
            None => open(
                &self.router,
                view,
                std::sync::Arc::clone(&scratch),
                self.native_viewport,
                self.sink_generation,
                self.profile.clone(),
            ),
        };
        match opened {
            Ok(page) => {
                self.native = Some(page);
                self.preferred_dark = None;
                self.preferred_system_font = None;
                self.native_scratch = Some(scratch);
                self.native_error = None;
                self.native_open_error = None;
                self.native_worker_error = None;
                self.log.push(format!(
                    "native WPE page opened (real WebSession bound, profile \
                         scratch {})",
                    // Name the 0700 per-uid profile leaf: the security property is
                    // otherwise invisible, and close must remove it.
                    scratch_note.display()
                ));
                // Never focus/click here: only the widget's real FocusGained/press path
                // may activate native ownership; opening never pumps or snapshots.
                self.refresh_sandbox();
            }
            Err(e) => {
                self.native = None;
                // Unwound constructor state: drop the scratch rather than retaining an
                // owner for a never-opened page.
                self.native_scratch = None;
                self.native_error = Some(e.to_string());
                self.native_open_error = Some(e.clone());
                self.log.push(format!("native page refused: {e}"));
                self.refresh_sandbox();
            }
        }
    }

    // Forward a measured viewport to the matching native page: retained pre-open,
    // refused-stale at both queue boundaries, committed only on success.
    pub(crate) fn resize_native(&mut self, view: ViewId, size: enzui_webkit::ViewportSize) {
        if self.live_view != Some(view) || !self.router.accepts(view) {
            self.log.push(format!(
                "stale native viewport refused: slot {}/gen {}",
                view.slot(),
                view.generation().0
            ));
            return;
        }
        if self.native_viewport == Some(size) {
            return;
        }
        let Some(page) = &self.native else {
            // Retain-before-open: no worker yet, so caching drops nothing;
            // `open_native`/`recreate` hand it back before first load.
            self.native_viewport = Some(size);
            return;
        };
        match page.resize(&self.router, view, size) {
            Ok(()) => {
                self.native_viewport = Some(size);
            }
            Err(error) => {
                self.native_error = Some(error.clone());
                self.log
                    .push(format!("native viewport not queued: {error}"));
            }
        }
    }

    pub(crate) fn navigation_error(&self) -> Option<&str> {
        crate::startup::renderer_probe::failure().or(self.native_error.as_deref())
    }

    pub(crate) fn apply_native_metadata(
        &mut self,
        metadata: std::sync::Arc<crate::webview_native::NativeMetadata>,
    ) -> bool {
        if self
            .native_metadata
            .as_ref()
            .is_some_and(|current| std::sync::Arc::ptr_eq(current, &metadata))
        {
            return false;
        }
        self.page_cursor.clone_from(&metadata.cursor);
        self.page_ime.set_cursor(self.page_cursor.as_deref());
        self.dom_report.clone_from(&metadata.dom_report);
        // A refused history step carries no URL, so only infer a callback for
        // the immediately preceding document. Never retain the answer's code.
        if self.location != metadata.committed_location
            && let Some(url) = metadata.committed_location.as_deref()
            && let Some(answer) = self.sign_in_answer.take()
        {
            self.sign_in_answer = match answer {
                SignInAnswer::Pending(origin)
                    if crate::browser::local::loopback_origin(url).as_ref() == Some(&origin) =>
                {
                    Some(SignInAnswer::Current)
                }
                SignInAnswer::Current => Some(SignInAnswer::Previous),
                _ => None,
            };
        }
        self.location.clone_from(&metadata.committed_location);
        self.can_go_back = metadata.can_go_back;
        self.can_go_forward = metadata.can_go_forward;
        self.native_metadata = Some(metadata);
        true
    }

    // A slow software readback is not a network refusal or a renderer
    // termination. Never replace those errors, or clear them on a new frame.
    fn report_snapshot_failure(&mut self, detail: String) {
        self.log.push(format!("native snapshot failed: {detail}"));
        if self.native_open_error.is_none()
            && self.native_worker_error.is_none()
            && self.native_error.is_none()
        {
            self.native_error = Some(detail.clone());
            self.native_worker_error = Some(crate::webview_native::NativeWorkerError::Command {
                operation: "snapshot",
                detail,
            });
        }
    }

    fn accepted_snapshot(&mut self) {
        if let Some(crate::webview_native::NativeWorkerError::Command {
            operation: "snapshot",
            detail,
        }) = &self.native_worker_error
            && self.native_open_error.is_none()
            && self.native_error.as_ref() == Some(detail)
            && !detail.contains("destination REFUSED")
        {
            self.native_error = None;
            self.native_worker_error = None;
        }
    }

    // Apply coalesced native updates and return any requested host traversal.
    pub(crate) fn ingest_native(&mut self) -> Option<enzui_core::focus::Traversal> {
        let view = self.live_view?;
        let Some(page) = &self.native else {
            return None;
        };
        let updates = page.take_updates();
        let first_publication = self.native_ticks == 0 && !updates.is_empty();
        let mut traversal = None;
        for update in updates {
            self.native_ticks += 1;
            if update.view != view || !self.router.accepts(update.view) {
                self.log.push(format!(
                    "stale native notification refused: {:?}",
                    update.view
                ));
                continue;
            }
            let mut visual_changed = false;
            let refused_now = update.error.is_some();
            if let Some(error) = update.error {
                visual_changed = true;
                self.note_failure();
                self.loading = false;
                self.native_error = Some(error.to_string());
                self.native_worker_error = Some(error.clone());
                self.log.push(format!("native worker failed: {error}"));
                crate::credentials::credential_trace(format_args!("page failed: {error}"));
            }
            visual_changed |= !update.page_events.is_empty();
            for event in &update.page_events {
                if let enzui_webkit::page::PageEvent::Load(stage) = event {
                    self.initial_paint.load(*stage);
                }
                match event {
                    enzui_webkit::page::PageEvent::Load(enzui_webkit::page::LoadStage::Started) => {
                        self.load_progress = 0.0;
                        self.mixed_content = false;
                    }
                    enzui_webkit::page::PageEvent::Progress(progress) => {
                        self.load_progress = (*progress as f32).clamp(0.0, 1.0);
                    }
                    enzui_webkit::page::PageEvent::InsecureContent(_) => {
                        self.mixed_content = true;
                    }
                    _ => {}
                }
                match event {
                    enzui_webkit::page::PageEvent::ScriptMessage { handler, json }
                        if handler == "enzimBackground" =>
                    {
                        let expected = update
                            .metadata
                            .as_ref()
                            .and_then(|metadata| metadata.location.as_deref())
                            .or(self.location.as_deref());
                        if let Some(color) = crate::viewport_background::parse(expected, json) {
                            visual_changed |= self.page_background != Some(color);
                            self.page_background = Some(color);
                        }
                    }
                    enzui_webkit::page::PageEvent::Load(enzui_webkit::page::LoadStage::Started) => {
                        self.cancel_pending_paste();
                        self.extension_epoch = self.extension_epoch.wrapping_add(1);
                        self.loading = true;
                        self.history_visit = None;
                    }
                    enzui_webkit::page::PageEvent::Load(
                        enzui_webkit::page::LoadStage::Committed,
                    ) => {
                        self.extension_epoch = self.extension_epoch.wrapping_add(1);
                        self.host_navigation = false;
                        self.history_step = false;
                        // A new document leaves an earlier refusal behind.
                        if !refused_now {
                            self.discard_local_refusal();
                        }
                    }
                    enzui_webkit::page::PageEvent::Load(
                        enzui_webkit::page::LoadStage::Finished,
                    )
                    | enzui_webkit::page::PageEvent::LoadFailed { .. } => self.loading = false,
                    // Back or forward within one document (a fragment, a
                    // page's own history entry) changes the address and
                    // loads nothing: the engine counts its progress up and
                    // is done, and no load event ends the wait that going
                    // back began.
                    enzui_webkit::page::PageEvent::UriChanged(_)
                    | enzui_webkit::page::PageEvent::Progress(_)
                        if update
                            .metadata
                            .as_ref()
                            .is_some_and(|metadata| !metadata.loading) =>
                    {
                        self.loading = false;
                    }
                    _ => {}
                }
            }
            self.page_events.extend(update.page_events);
            if let Some(report) = update.report {
                let transition =
                    self.page_ime
                        .apply_report(&self.router, view, &mut self.focus, &report);
                if transition != ImeTransition::Unchanged {
                    visual_changed = true;
                    self.last_ime = Some(format!("{transition:?} (real WPE report)"));
                    self.log
                        .push(format!("native IME report -> {transition:?}"));
                }
            }
            if let Some(outcome) = update.clipboard {
                visual_changed = true;
                self.log.push(format!("native clipboard -> {outcome:?}"));
                self.last_clipboard = Some(outcome);
            }
            if let Some(selection) = update.selection {
                visual_changed = true;
                self.pending_copy = Some(selection);
            }
            if let Some(metadata) = update.metadata {
                self.tls.clone_from(&metadata.tls);
                visual_changed |= self.apply_native_metadata(metadata);
            }
            visual_changed |= self.native_view_focused != update.view_focused;
            self.native_view_focused = update.view_focused;
            if let Some((query, reply)) = update.tab_reply {
                visual_changed = true;
                let outcome = self.focus.page_tab_reply(query, reply);
                self.last_focus_outcome = Some(format!("DOM Tab {reply:?} -> {outcome:?}"));
                if let HandoffOutcome::LeavesWidget { direction } = outcome {
                    // Only a live view + live query may blur native WPE; the worker only
                    // reports — blurring there let stale replies unfocus a focused widget.
                    if let Some(page) = &self.native {
                        page.focus_out(view);
                    }
                    traversal = Some(direction);
                }
            }
            if let Some(frame) = update.gpu_frame
                && self.is_visible()
                && frame.view() == view
            {
                visual_changed |= self.initial_paint.frame_received();
                self.frames_in += 1;
                if crate::webview_native::live_gpu_source_enabled() && self.hold_frames && self.gpu_source.is_some() {
                    // kept back, but acknowledged at once (WPE draws the next frame only after
                    // that; the buffer stays leased while the frame is kept)
                    frame.discard();
                } else if crate::webview_native::live_gpu_source_enabled() {
                    visual_changed |= self.gpu_source.is_none()
                        || self.gpu_frame.as_ref().is_none_or(|old| {
                            old.size() != frame.size() || old.pixel_scale() != frame.pixel_scale()
                        });
                    let source = self
                        .gpu_source
                        .get_or_insert_with(|| enzui_webview::gpu::GpuFrameSource::new(view));
                    if !source.publish(&frame, &self.router) {
                        visual_changed = true;
                    }
                } else {
                    self.detach_gpu_source();
                    visual_changed = true;
                }
                if let Some(previous) = self.gpu_frame.replace(frame) {
                    previous.discard();
                }
            }
            if let Some(frame) = update.frame {
                visual_changed = true;
                self.discard_gpu_frame();
                match frame {
                    Ok(snapshot) => {
                        let seq = snapshot.frame.seq().0;
                        let generation = snapshot.frame.generation();
                        match self.sink.deliver(snapshot.frame) {
                            Delivery::Retained | Delivery::RetainedFreeingOlder { .. } => {
                                self.accepted_snapshot();
                                self.snapshot_scale = Some((generation, seq, snapshot.pixel_scale));
                                self.initial_paint.frame_received();
                                self.lifecycle.acquire_buffer();
                                if let Some(ref mut plan) = self.frame_plan {
                                    plan.present();
                                }
                                let _ = self.sink.present();
                                self.log
                                    .push(format!("native snapshot seq={seq} presented"));
                            }
                            other => self
                                .log
                                .push(format!("native snapshot seq={seq} refused: {other:?}")),
                        }
                    }
                    Err(error) => self.report_snapshot_failure(error),
                }
            }
            if visual_changed {
                self.native_visual_revision = self.native_visual_revision.wrapping_add(1);
            }
        }
        if first_publication {
            self.refresh_sandbox();
        }
        traversal.map(convert::core_traversal)
    }

    /// Show the newest frame again after `hold_frames`
    pub(crate) fn release_frames(&mut self) {
        if !std::mem::take(&mut self.hold_frames) {
            return;
        }
        if let (Some(source), Some(frame)) = (&self.gpu_source, &self.gpu_frame) {
            let _ = source.publish(frame, &self.router);
        }
    }

    pub(crate) fn detach_gpu_source(&mut self) {
        if let Some(source) = self.gpu_source.take() {
            source.clear();
        }
    }

    fn discard_gpu_frame(&mut self) {
        if let Some(frame) = self.gpu_frame.take() {
            frame.discard();
        }
        self.detach_gpu_source();
    }

    pub(crate) fn discard_refused_gpu_frame(&mut self) -> bool {
        if self.gpu_frame.as_ref().is_some_and(|frame| {
            matches!(frame.status(), enzui_webview::gpu::GpuStatus::Refused(_))
        }) {
            self.discard_gpu_frame();
            true
        } else {
            false
        }
    }

    // Click into the real page at CSS `(x, y)` so the DOM focuses a field.
    pub(crate) fn native_click(&mut self, x: f32, y: f32) {
        self.log
            .push(format!("native click requested at CSS ({x}, {y})"));
        let Some(view) = self.live_view else { return };
        if let Some(page) = &self.native {
            page.click(&self.router, view, x, y);
            self.log.push(format!(
                "native click at CSS ({x}, {y}) queued on WPE worker"
            ));
        } else {
            self.last_ime = Some("no native page: click has nowhere to go".to_owned());
        }
    }

    // Copy the real page's selection to the HOST clipboard. The reaching
    // button IS the host gesture, so nothing page-driven can ride this path.
    pub(crate) fn native_copy(&mut self) {
        let Some(view) = self.live_view else {
            self.last_clipboard = None;
            self.log
                .push("no live view: clipboard copy has nothing to copy from".to_owned());
            return;
        };
        match &self.native {
            Some(page) => {
                if let Err(e) =
                    page.copy_to_host(&self.router, view, enzui_webkit::HostGesture::Present)
                {
                    self.log.push(format!("clipboard copy not queued: {e}"));
                }
            }
            None => self
                .log
                .push("no native page: clipboard copy has nowhere to go".to_owned()),
        }
    }

    pub(crate) fn cancel_pending_paste(&mut self) {
        self.paste_epoch = self.paste_epoch.wrapping_add(1);
    }

    pub(crate) fn native_paste(&mut self, text: &str) {
        self.cancel_pending_paste();
        let Some(view) = self.live_view else {
            self.last_clipboard = None;
            self.log
                .push("no live view: clipboard paste has nowhere to land".to_owned());
            return;
        };
        match &self.native {
            Some(page) => {
                if let Err(e) = page.paste_from_host(
                    &self.router,
                    view,
                    enzui_webkit::HostGesture::Present,
                    text,
                ) {
                    self.log.push(format!("clipboard paste not queued: {e}"));
                }
            }
            None => self
                .log
                .push("no native page: clipboard paste has nowhere to go".to_owned()),
        }
    }

    // Move the pointer inside the real page, which is what makes it request a
    // cursor shape.
    pub(crate) fn native_hover(&mut self, x: f32, y: f32) {
        let Some(view) = self.live_view else { return };
        if let Some(page) = &self.native {
            page.hover(view, x, y);
        }
    }

    pub(crate) fn route_toolkit_ime(&mut self, event: &ToolkitImeEvent) {
        let Some(view) = self.live_view else {
            self.last_ime = Some("no live view: the window's IME event is refused".to_owned());
            self.last_ime_effect = Some(ImeEffect::Ignored);
            return;
        };
        let effect = self.page_ime.route_event(&self.router, view, event);
        // Non-`Ignored` only: ignored events are refusals and must not reach WebKit.
        if !matches!(effect, ImeEffect::Ignored) {
            self.last_effect_result = Some(match &self.native {
                Some(page) => match page.apply(&self.router, view, &effect) {
                    Ok(()) => "queued on the native worker".to_owned(),
                    Err(e) => format!("REFUSED by the session: {e}"),
                },
                None => match &self.native_error {
                    Some(e) => format!("not performed ({e})"),
                    None => "not performed (no native page opened)".to_owned(),
                },
            });
        }
        self.page_ime.settle(&mut self.focus, &effect);
        self.last_ime = Some(match &effect {
            ImeEffect::Ignored => format!(
                "{:?} refused (page owns no IME)",
                diagnostic_ime_event(event)
            ),
            other => format!("{:?} -> {other:?}", diagnostic_ime_event(event)),
        });
        self.last_ime_effect = Some(effect);
    }

    // Stale caret claim from a superseded generation: refused, IME stays shut.
    pub(crate) fn page_stale_ime_claim(&mut self) {
        let Some(live) = self.live_view else {
            return;
        };
        // FIRST generation of the slot: what an in-flight crashed-process caret
        // callback carries.
        let stale = ViewId::new(live.slot());
        if stale.generation() == live.generation() {
            self.last_ime =
                Some("no superseded generation yet — recreate the view first".to_owned());
            return;
        }
        let caret = CaretRect::new(9999.0, 9999.0, 2.0, 36.0).expect("finite");
        let outcome =
            self.page_ime
                .claim(&self.router, stale, PageInput::new(caret, Purpose::Normal));
        self.last_ime = Some(format!(
            "STALE claim (generation {}) -> {outcome:?}",
            stale.generation().0
        ));
        self.log.push(format!(
            "page IME: stale claim from generation {} -> {outcome:?}",
            stale.generation().0
        ));
    }

    // Router-checked IME witness for the widget; `None` when nothing may
    // publish (closed, stale, foreign, no live view).
    #[must_use]
    pub(crate) fn published_ime(&self) -> Option<PublishedIme> {
        self.page_ime.published(&self.router, self.live_view?)
    }

    // The page requested `name` as its cursor (`None` clears it).
    pub(crate) fn set_page_cursor(&mut self, name: Option<&str>) {
        self.page_cursor = name.map(str::to_owned);
    }

    // Live page-a11y delivery and routed AT actions: the engine hands results
    // tagged by producing view; one entry accepts, one performs.

    // Page tree for the live view, or `None`: read through the delivery's
    // router-against generation check, so superseded snapshots never publish.
    #[must_use]
    pub(crate) fn page_a11y(&self) -> Option<&PageA11y> {
        self.page_delivery.published(&self.router, self.live_view?)
    }

    // Router-checked snapshot as the unforgeable `PublishedPage` witness — the
    // only tree shape the widget accepts, so no bypass is publishable.
    #[must_use]
    pub(crate) fn published_page(&self) -> Option<PublishedPage> {
        self.page_delivery
            .published_page(&self.router, self.live_view?)
    }

    // Freshly walked page tree for `view` — the generation the walk started on,
    // possibly no longer live by finish: the whole point.
    pub(crate) fn deliver_page_a11y(&mut self, view: ViewId) {
        let page = PageA11y::from_source(&demo_page());
        let outcome = self.page_delivery.offer(&self.router, view, page);
        let msg = match &outcome {
            PageDelivery::Accepted { view, nodes } => format!(
                "page a11y accepted: {nodes} nodes for generation {}",
                view.generation().0
            ),
            PageDelivery::RejectedStale { offered, live } => format!(
                "page a11y REJECTED stale: offered generation {}, live {}",
                offered.0, live.0
            ),
            PageDelivery::RejectedNoLiveView { slot } => {
                format!("page a11y REJECTED: slot {slot} has no live view")
            }
        };
        self.log.push(msg.clone());
        self.last_page_delivery = Some(msg);
    }

    // Previous-generation tree arriving post-recreate: the stale-delivery button
    // reproduces the real outliving-walk race, not just a unit assertion.
    pub(crate) fn deliver_stale_page_a11y(&mut self) {
        let Some(live) = self.live_view else {
            self.last_page_delivery = Some("no live view".to_owned());
            return;
        };
        // One generation behind live: what a crashed-process in-flight walk carries.
        let stale = ViewId::new(live.slot());
        if stale.generation() == live.generation() {
            // No older generation to forge: say so instead of delivering a LIVE tree
            // mislabelled stale.
            self.last_page_delivery =
                Some("no superseded generation yet — recreate the view first".to_owned());
            return;
        }
        self.deliver_page_a11y(stale);
    }

    pub(crate) fn activate_page_node(&mut self, key: &PageNodeKey) {
        let Some(live) = self.live_view else {
            self.last_page_action = Some("no live view".to_owned());
            return;
        };
        // Dispatch through the port — the trait the native session implements —
        // not a direct log format. Only `Dispatched` yields an activated line.
        let mut port = RoutedActionPort;
        let outcome = port.dispatch_page_action(&self.router, live, &self.page_delivery, key);
        let msg = match outcome {
            PageActionDispatchOutcome::Dispatched { view, key } => {
                // Log detail from the same delivery the port authorized against.
                match self.page_delivery.route_action(&self.router, view, &key) {
                    PageActionRoute::Routed { view, target } => format!(
                        "activated {key}: {}#{} on {} (generation {})",
                        target.action().name(),
                        target.action().index(),
                        target.address().path,
                        view.generation().0
                    ),
                    _ => format!("activated {key} (generation {})", view.generation().0),
                }
            }
            PageActionDispatchOutcome::Refused { reason } => reason,
        };
        self.log.push(msg.clone());
        self.last_page_action = Some(msg);
    }

    pub(crate) fn activate_page_node_at_path(&mut self, path: &str) {
        // Published-vs-position are distinct facts; post-crash the first fails
        // first. Reporting them apart keeps gone-page distinct from bad-position.
        let (published, key) = match self.page_a11y() {
            Some(page) => (true, page.key_at_path(path)),
            None => (false, None),
        };
        match key {
            Some(key) => self.activate_page_node(&key),
            None => {
                let msg = if published {
                    format!("{path}: no such node in the live page")
                } else {
                    format!("{path}: no page published; nothing activated")
                };
                self.log.push(msg.clone());
                self.last_page_action = Some(msg);
            }
        }
    }

    // Production activation for a runtime-resolved widget `id` — page controls have
    // no tree element, so only the recipe owner names the node; foreign ids return `false`.
    pub(crate) fn activate_published_node(&mut self, id: &iced::advanced::widget::Id) -> bool {
        let Some(live) = self.live_view else {
            return false;
        };
        // Resolve against the *published* tree (router-checked), then drop the
        // borrow before mutating the log.
        let key = match self.page_a11y() {
            Some(page) => enzui_webview::page_node_key_for_id(page, live, id),
            None => None,
        };
        match key {
            Some(key) => {
                self.activate_page_node(&key);
                true
            }
            None => false,
        }
    }

    // Camera request on the live view, resolved through the session and answered
    // `ResolvePolicy`: granted-Camera allows — the positive engine-path control.
    pub(crate) fn engine_request_camera_live(&mut self) {
        let Some(view) = self.live_view else {
            self.last_engine_outcome = Some("Engine camera request: no live view".to_owned());
            return;
        };
        // (1) App opens the engine's would-be request, minting the view-scoped
        // correlation id.
        let id = self
            .session
            .open(view, RequestKind::Permission(PermissionKind::Camera));
        let event = EngineEvent::PolicyRequest {
            request: id,
            kind: RequestKind::Permission(PermissionKind::Camera),
        };
        self.log.push(format!("← Engine event: {event:?}"));
        // (3) The app resolves it through the session.
        let outcome = self.session.resolve(id);
        // (4) App answers with a typed command carrying the decision — only when
        // one was reached.
        self.answer_engine(id, outcome);
    }

    // Decisive correlation case: camera requested live, view goes away
    // mid-request — the late reply resolves `ViewGone` undecided, though granted.
    pub(crate) fn engine_request_camera_view_gone(&mut self) {
        let Some(view) = self.live_view else {
            self.last_engine_outcome = Some("Engine camera request: no live view".to_owned());
            return;
        };
        // (1) The engine raises the request on the CURRENT (soon-to-crash) view.
        let id = self
            .session
            .open(view, RequestKind::Permission(PermissionKind::Camera));
        let event = EngineEvent::PolicyRequest {
            request: id,
            kind: RequestKind::Permission(PermissionKind::Camera),
        };
        self.log
            .push(format!("← Engine event (pre-crash): {event:?}"));
        // (2) Crash-recreate: real router mint advancing the generation, updating
        // the session's live view.
        self.recreate_view();
        // (3) Dead view's late reply: superseded generation rejects as ViewGone —
        // undecided despite the granted permission.
        let outcome = self.session.resolve(id);
        self.answer_engine(id, outcome);
    }

    // Answer a resolved engine request: `ResolvePolicy` only on a reached
    // decision — `ViewGone`/`Unknown` authorise nothing and send nothing.
    fn answer_engine(&mut self, id: enzui_webkit::session::ViewRequestId, outcome: SessionResolve) {
        match outcome {
            SessionResolve::Decided { decision, .. } => {
                let cmd = EngineCommand::ResolvePolicy {
                    request: id,
                    decision,
                };
                let msg = format!("→ Engine command: {cmd:?}");
                self.log.push(msg.clone());
                self.last_engine_command = Some(msg);
                self.last_engine_outcome = Some(format!("Engine policy → Decided: {decision:?}"));
            }
            SessionResolve::ViewGone { .. } => {
                // The view went away: NO command is sent, NO decision leaks.
                let msg = "Engine policy → ViewGone (no decision, no command sent)".to_owned();
                self.log.push(msg.clone());
                self.last_engine_outcome = Some(msg);
            }
            SessionResolve::Unknown { .. } => {
                let msg = "Engine policy → Unknown (correlation failed)".to_owned();
                self.log.push(msg.clone());
                self.last_engine_outcome = Some(msg);
            }
        }
    }

    // Visibility, shutdown, input: the surface the route renders.

    #[must_use]
    pub(crate) fn displayed_frame(&self) -> Option<&Rgba8Frame> {
        self.sink.displayed()
    }

    pub(crate) fn frame_pixel_scale(&self, frame: &Rgba8Frame) -> f32 {
        self.snapshot_scale
            .filter(|(generation, seq, _)| {
                *generation == frame.generation() && *seq == frame.seq().0
            })
            .map_or(1.0, |(_, _, scale)| scale)
    }

    // Whether the view is currently visible (drives whether the route presents
    // a live surface at all).
    #[must_use]
    pub(crate) fn is_visible(&self) -> bool {
        !self.lifecycle.is_shut_down() && self.lifecycle.visibility() == ViewVisibility::Visible
    }

    // Hide the view: it goes quiescent (requests no frames).
    pub(crate) fn hide_view(&mut self) {
        self.extension_epoch = self.extension_epoch.wrapping_add(1);
        self.cancel_pending_paste();
        self.discard_gpu_frame();
        if let (Some(page), Some(view)) = (&self.native, self.live_view) {
            page.set_visibility(&self.router, view, false);
        }
        self.lifecycle.set_visibility(ViewVisibility::Hidden);
        if let (Some(native), Some(view)) = (&self.native, self.live_view) {
            native.focus_out(view);
        }
        self.log
            .push("View hidden — quiescent, no frame requests".to_owned());
    }

    // Show the view: frame requests resume.
    pub(crate) fn show_view(&mut self) {
        if let (Some(page), Some(view)) = (&self.native, self.live_view) {
            page.set_visibility(&self.router, view, true);
        }
        self.lifecycle.set_visibility(ViewVisibility::Visible);
        self.log
            .push("View shown — frame requests resume".to_owned());
    }

    // Close the view, revoking every authority: routing invalidates first, then
    // the page drop; sink replaced wholesale to free all buffers alike.
    pub(crate) fn close_view(&mut self) {
        self.initial_paint = Default::default();
        let closing = self.live_view.take();
        let mut dropped_policy = 0;
        let mut dropped_a11y = false;
        if let Some(view) = closing {
            let destroyed = self.router.destroy(view.slot());
            debug_assert_eq!(
                destroyed,
                Some(view),
                "closed native view must be the routed generation"
            );
            dropped_policy = self.session.close_view(view);
            dropped_a11y = self.page_delivery.invalidate(view.slot());
        }
        // No view wrapper at route level: replacing the policy is its invalidate
        // operation, consuming unresolved correlation ids.
        self.policy = WebPolicy::strict();

        let ime_closed = self.page_ime.close(&mut self.focus, ImeClose::Destroyed);
        self.focus = FocusHandoff::new();
        self.page_cursor = None;
        self.discard_gpu_frame();
        self.last_input = None;
        self.last_focus_outcome = None;
        self.last_ime_effect = None;
        self.last_ime = Some(format!("closed={ime_closed} (view destroyed)"));

        let released = self.lifecycle.shut_down();

        let _ = self.native.take();
        drop(self.native_scratch.take());
        self.native_viewport = None;
        self.native_view_focused = None;
        self.native_error = None;
        self.native_open_error = None;
        self.native_worker_error = None;
        self.native_ticks = 0;
        self.native_metadata = None;
        self.dom_report = None;
        self.last_effect_result = None;
        self.last_clipboard = None;
        NEVER_CHECKED.clone_into(&mut self.sandbox_status);
        self.sandbox_checks = 0;

        self.frame_plan = None;
        // Only a destroyed live generation prepares the next sink generation:
        // repeated close must not move the sink ahead of the tombstone.
        if closing.is_some() {
            self.sink_generation = self.sink_generation.next();
        }
        // Wholesale replacement drops every buffer, displayed included.
        self.sink = BoundedFrameSink::new(self.sink_generation);
        let msg = format!(
            "View closed — released {released} lifecycle buffers; policy_dropped={dropped_policy}; \
             a11y_dropped={dropped_a11y}; sink_retained={}",
            self.sink.retained_buffers()
        );
        self.last_frame_verdict = Some(msg.clone());
        self.log.push(msg);
    }

    // Forward a pointer press at window-logical `(x, y)` through the widget's
    // scaled/clipped path, built with the rendered visibility and scale.
    pub(crate) fn forward_pointer_press(&mut self, bounds: (f32, f32, f32, f32), x: f32, y: f32) {
        use enzui_webkit::input::PointerButton;
        use enzui_webview::{PointerPhase, enz_web_view};
        let frame = self.sink.displayed();
        let wv = enz_web_view::<crate::message::Message>(
            self.effective_view(),
            frame,
            self.is_visible(),
        )
        .scale_factor(self.scale_factor);
        let ev = wv.pointer_event(bounds, x, y, PointerPhase::Pressed(PointerButton::Primary));
        let msg = match &ev {
            Some(e) => format!("Pointer press ({x},{y}) → {e:?}"),
            None => format!("Pointer press ({x},{y}) → dropped (out of bounds or hidden)"),
        };
        self.log.push(msg.clone());
        self.last_input = Some(msg);
    }

    pub(crate) fn route_widget_input(
        &mut self,
        event: &enzui_webkit::input::InputEvent,
    ) -> Option<enzui_core::focus::Traversal> {
        let live = self.live_view;
        if live != Some(event.view()) || !self.router.accepts(event.view()) {
            self.last_input = Some(format!("stale widget input refused: {event:?}"));
            return None;
        }
        if !self.is_visible() && !event.is_terminal() {
            self.last_input = Some(format!("hidden widget input refused: {event:?}"));
            return None;
        }
        self.last_input = Some(format!("widget input → {event:?}"));
        if matches!(
            event,
            enzui_webkit::input::InputEvent::FocusLost { .. }
                | enzui_webkit::input::InputEvent::PointerPressed { .. }
                | enzui_webkit::input::InputEvent::KeyPressed { .. }
        ) {
            self.cancel_pending_paste();
        }

        if let enzui_webkit::input::InputEvent::KeyPressed {
            key: enzui_webkit::input::KeyCode::Character(key),
            modifiers,
            ..
        } = event
            && modifiers.contains(enzui_webkit::input::Modifiers::CTRL)
            && !modifiers.contains(enzui_webkit::input::Modifiers::ALT)
            && key.eq_ignore_ascii_case("c")
        {
            self.native_copy();
            return None;
        }
        match event {
            enzui_webkit::input::InputEvent::FocusGained { .. } => {
                let outcome = self.focus.focus_gained(true);
                self.last_focus_outcome = Some(format!("toolkit focus -> {outcome:?}"));
            }
            enzui_webkit::input::InputEvent::FocusLost { .. } => {
                let outcome = self.focus.focus_lost();
                self.last_focus_outcome = Some(format!("toolkit blur -> {outcome:?}"));
            }
            enzui_webkit::input::InputEvent::KeyPressed { .. } => {
                let _ = self.focus.key();
            }
            _ => {}
        }

        let forwarded = self
            .native
            .as_ref()
            .is_some_and(|page| page.forward_input(&self.router, event));

        if !forwarded && self.native.is_some() {
            self.last_input = Some(format!("native binding refused widget input: {event:?}"));
        }
        None
    }

    // Surface-renders view id: live view, else the sink's generation-bearing
    // fallback so the input path keeps a target.
    #[must_use]
    fn effective_view(&self) -> ViewId {
        self.live_view.unwrap_or_else(|| {
            // No live view: a stable id keeps the input path targeted.
            ViewId::new(0)
        })
    }

    // Profile isolation check: does this profile share storage with another
    // named persistent profile?
    pub(crate) fn check_profile_isolation(&mut self) -> bool {
        let other = WebProfile::persistent("other-profile");
        let shares = self.profile.shares_storage(&other);
        self.log.push(format!(
            "Profile isolation: shared with 'other-profile'? {shares}"
        ));
        shares
    }

    // Switch to a named persistent profile.
    #[allow(
        dead_code,
        reason = "Diagnostic protocol state is retained for native qualification."
    )]
    pub(crate) fn switch_to_persistent_profile(&mut self, name: &str) {
        self.profile = WebProfile::persistent(name);
        self.log
            .push(format!("Switched to persistent profile '{name}'"));
    }

    // Switch to an ephemeral profile.
    pub(crate) fn switch_to_ephemeral(&mut self) {
        self.profile = WebProfile::ephemeral();
        self.log.push("Switched to ephemeral profile".to_owned());
    }

    // Whether the current live view is accepted by the router.
    #[allow(
        dead_code,
        reason = "Diagnostic protocol state is retained for native qualification."
    )]
    pub(crate) fn live_view_accepted(&self) -> bool {
        self.live_view.is_some_and(|v| self.router.accepts(v))
    }

    // Short state summary for display.
    pub(crate) fn status_line(&self) -> String {
        let view_status = match self.live_view {
            Some(v) => format!(
                "slot={} generation={} accepted={}",
                v.slot(),
                v.generation().0,
                self.router.accepts(v)
            ),
            None => "no live view".to_owned(),
        };
        let focus_status = format!(
            "focused={} key_target={:?} preedit={:?}",
            self.focus.is_focused(),
            self.focus.key_target(),
            self.focus.preedit_owner()
        );
        let frame_status = match &self.frame_plan {
            Some(p) => format!("retained={}", p.retained()),
            None => "no frame plan".to_owned(),
        };
        let profile_status = if self.profile.persists() {
            "persistent"
        } else {
            "ephemeral"
        };
        let backend_status = match &self.backend {
            Ok(b) => format!("{:?}", b.mode()),
            Err(e) => format!("Err({e:?})"),
        };
        // Verdict read from cache: attesting scans the process table, so per-frame
        // `view` calls would put blocking I/O on the UI thread.
        let sandbox_status = format!("{} (checks={})", self.sandbox_status, self.sandbox_checks);
        format!(
            "View: {view_status} | Focus: {focus_status} | \
             Frames: {frame_status} | Profile: {profile_status} | \
             Outstanding policy: {} | Backend(Native): {backend_status} | \
             Sandbox: {sandbox_status}",
            self.policy.outstanding_count()
        )
    }
}

#[cfg(test)]
mod extension_snapshot_tests {
    use super::*;

    #[test]
    fn extension_frame_recovery_cannot_hide_a_worker_or_certificate_failure() {
        use crate::webview_native::NativeWorkerError as Error;
        let mut service = WebViewService::new();
        service.report_snapshot_failure("snapshot: no pixels yet".into());
        assert_eq!(
            service.native_error.as_deref(),
            Some("snapshot: no pixels yet")
        );
        service.accepted_snapshot();
        assert!(service.native_error.is_none() && service.native_worker_error.is_none());
        for error in [
            Error::Certificate {
                host: "invalid.example".into(),
            },
            Error::Renderer { memory: false },
            Error::LocalRefused {
                url: "https://local.invalid/".into(),
            },
            Error::Http { status: 403 },
            Error::Command {
                operation: "navigate",
                detail: "refused".into(),
            },
        ] {
            let text = error.to_string();
            service.native_error = Some(text.clone());
            service.native_worker_error = Some(error.clone());
            service.report_snapshot_failure("snapshot: secondary error".into());
            service.accepted_snapshot();
            assert_eq!(service.native_error.as_ref(), Some(&text));
            assert_eq!(
                service.native_worker_error.as_ref().unwrap().to_string(),
                text
            );
        }
    }
}
