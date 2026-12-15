//! Exact-host, foreground video grants. No JS bridge, extension-provided
//! endpoint, authenticated request, background crawler or persistent cache.
use super::*;
use crate::extensions::{
    services::{self, Report},
    tools::{self, Inline, Rule, Tool},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Document {
    revision: String,
    tab: u64,
    document: u64,
    view: Option<enzui_webkit::web::view_id::ViewId>,
    url: String,
    origin: String,
    video: String,
}
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Fetched(u64, Tool, Result<Report, String>),
    Installed(u64, Inline, bool),
}
#[derive(Clone, Debug)]
struct Grant {
    owner: String,
    mode: Inline,
    categories: [u8; 7],
}
impl Grant {
    fn tool(&self) -> Tool {
        match self.mode {
            Inline::Player | Inline::Dislikes => Tool::Playback,
            _ => Tool::Segments,
        }
    }
    fn operation(&self, report: Option<&Report>) -> Option<Value> {
        match (self.mode, report) {
            (Inline::Player, None) => Some(json!({"op":"playback","mode":"playerTools"})),
            (Inline::Dislikes, Some(Report::Rating { likes, dislikes })) => {
                Some(json!({"op":"rating","likes":likes,"dislikes":dislikes}))
            }
            (Inline::Ask | Inline::Auto, Some(Report::Segments(values))) => {
                let mut groups: [Vec<_>; 4] = Default::default();
                for s in values {
                    let Some(i) = services::CATEGORIES.iter().position(|k| *k == s.category) else {
                        continue;
                    };
                    let mut mode = self.categories[i] as usize;
                    if mode == 2 && self.mode == Inline::Ask {
                        mode = 1;
                    }
                    if let Some(group) = groups.get_mut(mode) {
                        group.push(s);
                    }
                }
                Some(popup::actions_ui::player_ranges(
                    &groups[2], &groups[1], &groups[3],
                ))
            }
            _ => None,
        }
    }
}
#[derive(Clone)]
struct Cached {
    site: String,
    video: String,
    tool: Tool,
    expires: Instant,
    result: Result<Report, String>,
}
#[derive(Default)]
pub(crate) struct Session {
    document: Option<Document>,
    grants: Vec<Grant>,
    pending: Vec<Tool>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    last: VecDeque<Cached>,
    status: Vec<(Inline, &'static str)>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl Session {
    pub(in crate::browser) fn invalidate(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.document = None;
        self.grants.clear();
        self.pending.clear();
        self.status.clear();
        self.generation = self.generation.wrapping_add(1);
    }
    pub(super) fn prune(&mut self, registry: &Registry) {
        self.last.retain(|v| {
            v.expires > Instant::now()
                && registry.entries().iter().any(|e| {
                    e.enabled
                        && e.manifest.toolbar_action == Some(v.tool)
                        && e.grants.iter().any(|g| {
                            g.enabled
                                && g.origin == v.site
                                && matches!(
                                    g.rule,
                                    Rule::Inline(Inline::Ask | Inline::Auto | Inline::Dislikes)
                                )
                        })
                })
        });
    }
    fn record(&mut self, mode: Inline, text: &'static str) {
        self.status.retain(|(m, _)| *m != mode);
        self.status.push((mode, text));
    }
    pub(super) fn status(&self, owner: &str, address: &str) -> Option<&'static str> {
        if self.document.as_ref()?.url != address {
            return None;
        }
        self.status
            .iter()
            .rev()
            .find(|(mode, _)| {
                self.grants
                    .iter()
                    .any(|g| g.owner == owner && g.mode == *mode)
            })
            .map(|(_, text)| *text)
    }
    pub(super) fn ranges(&self, owner: &str, address: &str) -> Option<&[services::Segment]> {
        let d = self.document.as_ref()?;
        if d.url != address
            || !self
                .grants
                .iter()
                .any(|g| g.owner == owner && g.tool() == Tool::Segments)
        {
            return None;
        }
        let cached = self.lookup(d, Tool::Segments)?;
        match &cached.result {
            Ok(Report::Segments(ranges)) => Some(ranges),
            _ => None,
        }
    }
    fn lookup(&self, d: &Document, tool: Tool) -> Option<&Cached> {
        self.last.iter().rev().find(|r| {
            r.tool == tool && r.video == d.video && r.site == d.origin && r.expires > Instant::now()
        })
    }
    fn begin(&mut self, document: Document, registry: &Registry) -> Vec<Work> {
        self.invalidate();
        self.prune(registry);
        let mut work = vec![];
        self.cancel = Default::default();
        for entry in registry
            .entries()
            .iter()
            .filter(|e| e.enabled && e.manifest.matches_site(&document.origin))
        {
            let rules = || {
                entry
                    .grants
                    .iter()
                    .filter(|g| g.enabled && g.origin == document.origin)
            };
            let categories = rules()
                .find_map(|g| {
                    if let Rule::Categories(c) = g.rule {
                        Some(c)
                    } else {
                        None
                    }
                })
                .unwrap_or([2, 1, 1, 1, 1, 1, 1]);
            for g in rules() {
                let Rule::Inline(mode) = g.rule else { continue };
                let grant = Grant {
                    owner: entry.manifest.id.clone(),
                    mode,
                    categories,
                };
                let tool = grant.tool();
                // One controller per function: multiple packages cannot attach
                // competing clocks or send duplicate requests for the same ID.
                if self.grants.iter().any(|current| {
                    current.tool() == tool
                        && (current.mode == Inline::Player) == (mode == Inline::Player)
                }) {
                    continue;
                }
                self.grants.push(grant.clone());
                if mode == Inline::Player {
                    work.push(Work::Install(grant, None));
                    continue;
                }
                if let Some(result) = self.lookup(&document, tool).map(|r| r.result.clone()) {
                    match result {
                        Ok(r) => work.push(Work::Install(grant, Some(r))),
                        Err(_) => self.record(mode, "No current record. No changes applied."),
                    }
                } else {
                    self.pending.push(tool);
                    self.record(mode, "Checking this video…");
                    work.push(Work::Lookup(
                        tool,
                        document.video.clone(),
                        Arc::clone(&self.cancel),
                    ));
                }
            }
        }
        self.document = Some(document);
        work
    }
    fn fetched(
        &mut self,
        generation: u64,
        tool: Tool,
        result: Result<Report, String>,
    ) -> Option<Work> {
        if generation != self.generation || self.cancel.load(Ordering::Acquire) {
            return None;
        }
        let pos = self.pending.iter().position(|t| *t == tool)?;
        self.pending.remove(pos);
        let document = self.document.as_ref()?;
        let grant = self
            .grants
            .iter()
            .find(|g| g.mode != Inline::Player && g.tool() == tool)?
            .clone();
        if result
            .as_ref()
            .is_ok_and(|r| grant.operation(Some(r)).is_none())
        {
            return None;
        }
        let ttl = if result.is_ok() { 300 } else { 20 };
        self.last.push_back(Cached {
            tool,
            site: document.origin.clone(),
            video: document.video.clone(),
            expires: Instant::now() + Duration::from_secs(ttl),
            result: result.clone(),
        });
        while self.last.len() > 24 {
            self.last.pop_front();
        }
        match result {
            Ok(r) => Some(Work::Install(grant, Some(r))),
            Err(_) => {
                self.record(grant.mode, "No current record. No changes applied.");
                None
            }
        }
    }
}
enum Work {
    Lookup(Tool, String, Arc<AtomicBool>),
    Install(Grant, Option<Report>),
}
impl App {
    fn video_document(&self) -> Option<Document> {
        if !self.browser_mode
            || self.browser.private
            || self.popup_window
            || self.browser.pdf.is_some()
            || self.browser.library.is_some()
        {
            return None;
        }
        let tab = self.browser.saved.tabs.get(self.browser.saved.active)?;
        let host = self.webview.borrow();
        if ![
            "https://www.youtube.com/",
            "https://m.youtube.com/",
            "https://youtube.com/",
        ]
        .iter()
        .any(|s| tab.url.starts_with(s))
            || tab.container.is_some()
            || tab.url.len() > 8192
            || !host.is_visible()
            || host.native_error.is_some()
            || host.loading
            || host.mixed_content
            || host.profile != enzui_webkit::web::WebProfile::shared()
            || !crate::webview_native::certificate_verified(host.tls.as_deref())
            || host.location.as_deref() != Some(&tab.url)
        {
            return None;
        }
        let origin = crate::extensions::web_origin(&tab.url)?;
        let video = services::video_id(&tab.url)?;
        Some(Document {
            revision: self.browser.saved.extensions.revision().into(),
            tab: tab.key,
            document: host.extension_epoch,
            view: host.live_view,
            url: tab.url.clone(),
            origin,
            video,
        })
    }
    pub(in crate::browser) fn sync_video_tools(&mut self) {
        if !self.browser.saved.extensions.plan().inline_video {
            let session = &mut self.browser.video_tools;
            if session.document.is_some() {
                session.invalidate();
            }
            session.last.clear();
            return;
        }
        // Fast path: no URL parsing, copying, rebuild or network per frame.
        let session = &self.browser.video_tools;
        let registry = &self.browser.saved.extensions;
        let Some(tab) = self.browser.saved.tabs.get(self.browser.saved.active) else {
            self.browser.video_tools.invalidate();
            return;
        };
        {
            let host = self.webview.borrow();
            if let Some(d) = &session.document
                && d.revision == registry.revision()
                && d.tab == tab.key
                && d.document == host.extension_epoch
                && d.view == host.live_view
                && d.url == tab.url
                && host.location.as_ref() == Some(&d.url)
                && self.browser_mode
                && !self.browser.private
                && !self.popup_window
                && tab.container.is_none()
                && self.browser.library.is_none()
                && self.browser.pdf.is_none()
                && host.is_visible()
                && host.native_error.is_none()
                && !host.loading
                && !host.mixed_content
                && host.profile == enzui_webkit::web::WebProfile::shared()
                && crate::webview_native::certificate_verified(host.tls.as_deref())
            {
                return;
            }
        }
        let Some(document) = self.video_document() else {
            if self.browser.video_tools.document.is_some() {
                self.browser.video_tools.invalidate();
            }

            return;
        };
        let work = self.browser.video_tools.begin(document, registry);
        for item in work {
            let task = self.video_work(item);
            self.pending_tasks.push(task);
        }
    }
    fn video_work(&mut self, work: Work) -> Task<Message> {
        let generation = self.browser.video_tools.generation;
        match work {
            Work::Lookup(tool, id, cancel) => {
                Task::perform(
                    async move {
                        // Debounce transient URL changes before crossing the network.
                        tokio::time::sleep(Duration::from_millis(650)).await;
                        if cancel.load(Ordering::Acquire) {
                            return Err("Cancelled".into());
                        }
                        tokio::task::spawn_blocking(move || {
                            #[cfg(not(test))]
                            {
                                services::lookup_video(tool, &id, &cancel)
                            }
                            #[cfg(test)]
                            {
                                let _ = (tool, id, cancel);
                                Err("Test transport disabled".into())
                            }
                        })
                        .await
                        .map_err(|_| "Lookup interrupted.".to_owned())?
                    },
                    move |r| message(ExtensionCommand::Video(Event::Fetched(generation, tool, r))),
                )
            }
            Work::Install(grant, report) => {
                let Some(document) = self.video_document() else {
                    return Task::none();
                };
                if self.browser.video_tools.document.as_ref() != Some(&document) {
                    return Task::none();
                }
                let Some(op) = grant.operation(report.as_ref()) else {
                    return Task::none();
                };
                let source = tools::script(&document.origin, Some(&document.url), &[op]);
                let (job, rx) = crate::native_jobs::Job::new();
                self.submit_browser_action(BrowserAction::Evaluate {
                    source,
                    world: enzui_webkit::page::ScriptWorld::Isolated(tools::world(&grant.owner)),
                    job,
                });
                Task::perform(crate::native_jobs::receive(rx), move |result| {
                    message(ExtensionCommand::Video(Event::Installed(
                        generation,
                        grant.mode,
                        matches!(result, Ok(crate::native_jobs::Payload::Json(_))),
                    )))
                })
            }
        }
    }
    pub(super) fn video_event(&mut self, event: Event) -> Task<Message> {
        if self.browser.video_tools.document.is_none()
            || self.browser.video_tools.document != self.video_document()
        {
            return Task::none();
        }
        let session = &mut self.browser.video_tools;
        match event {
            Event::Fetched(gen_id, tool, result) => {
                if let Some(work) = session.fetched(gen_id, tool, result) {
                    return self.video_work(work);
                }
            }
            Event::Installed(gen_id, mode, ok) if gen_id == session.generation => {
                session.status.retain(|(m, _)| *m != mode);
                if !ok {
                    session.record(mode, "Player unavailable. Reload to try again.");
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::tools::Edit;
    const SITE: &str = "https://www.youtube.com";
    const ID: &str = "abc_123-X9Z";
    fn reg() -> Registry {
        let mut r = Registry::default();
        for bytes in tools::DEV_FIXTURES.into_iter().take(2) {
            let m = Manifest::parse(bytes).unwrap();
            let id = m.id.clone();
            r.add(m).unwrap();
            let revision = r.revision().to_owned();
            r.change(&revision, &id, Some(true)).unwrap();
        }
        r
    }
    fn save(r: &mut Registry, rule: Rule) {
        let key = if matches!(rule, Rule::Inline(Inline::Player | Inline::Dislikes)) {
            "youtube-tools"
        } else {
            "segment-skip"
        };
        let revision = r.revision().to_owned();
        r.edit(
            &revision,
            key,
            Edit::Save(tools::Grant {
                origin: SITE.into(),
                enabled: true,
                rule,
            }),
        )
        .unwrap();
    }
    fn doc(r: &Registry, video: &str) -> Document {
        Document {
            tab: 1,
            view: None,
            document: 10,
            revision: r.revision().into(),
            video: video.into(),
            origin: SITE.into(),
            url: format!("{SITE}/watch?v={video}&list=private-field#fragment"),
        }
    }
    fn mock(tool: Tool, d: &Document) -> Report {
        services::lookup_using(tool,&d.url,|url|{
            assert!(!url.contains("private-field")&&!url.contains('#'));
            if tool==Tool::Segments {
                assert!(!url.contains(&d.video));
                let prefix=url.strip_prefix("https://sponsor.ajay.app/api/skipSegments/").unwrap().split('?').next().unwrap();
                assert!(prefix.len()==4&&prefix.bytes().all(|b|b.is_ascii_hexdigit()));
                Ok(serde_json::to_vec(&json!([{"videoID":d.video,"segments":[{"actionType":"skip","category":"sponsor","segment":[3,9],"videoDuration":100},{"actionType":"skip","category":"intro","segment":[23,31]}]}])).unwrap())
            }else{
                assert_eq!(url,format!("https://returnyoutubedislikeapi.com/votes?videoId={}",d.video));
                Ok(serde_json::to_vec(&json!({"id":d.video,"likes":800,"dislikes":41})).unwrap())
            }
        }).unwrap()
    }
    fn op(w: Work) -> Value {
        let Work::Install(grant, report) = w else {
            panic!()
        };
        grant.operation(report.as_ref()).unwrap()
    }
    #[test]
    fn install_category_and_local_player_never_authorize_lookup() {
        let mut r = reg();
        let mut s = Session::default();
        assert!(s.begin(doc(&r, ID), &r).is_empty());
        save(&mut r, Rule::Categories([2, 1, 1, 1, 1, 1, 1]));
        assert!(s.begin(doc(&r, ID), &r).is_empty());
        assert!(!r.plan().inline_video);
        save(&mut r, Rule::Inline(Inline::Player));
        let mut w = s.begin(doc(&r, ID), &r);
        assert!(r.plan().inline_video);
        assert_eq!(w.len(), 1);
        assert_eq!(
            op(w.pop().unwrap()),
            json!({"op":"playback","mode":"playerTools"})
        );
        assert!(s.pending.is_empty() && r.plan().startup.is_empty());
        assert!(!Rule::Inline(Inline::Ask).valid(Tool::Playback, SITE));
        assert!(
            !Rule::Inline(Inline::Dislikes)
                .valid(Tool::Playback, "https://www.youtube.com.example.org")
        );
        assert!(!Rule::Inline(Inline::Auto).valid(Tool::Segments, "https://example.org"));
        assert!(services::lookup_video(Tool::Playback, ID, &AtomicBool::new(true)).is_err());
        assert!(services::lookup_video(Tool::Playback, "bad", &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn explicit_choices_survive_reload_deduplicate_and_replay_only_approved_data() {
        let mut r = reg();
        for mode in [Inline::Player, Inline::Dislikes, Inline::Ask] {
            save(&mut r, Rule::Inline(mode));
        }
        let mut r: Registry = serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
        let mut s = Session::default();
        let d = doc(&r, ID);
        let work = s.begin(d.clone(), &r);
        assert_eq!(work.len(), 3);
        assert_eq!(s.pending.len(), 2);
        for w in work {
            if let Work::Lookup(tool, video, cancel) = w {
                assert_eq!(video, ID);
                assert!(!cancel.load(Ordering::Acquire));
                let report = mock(tool, &d);
                let operation = op(s.fetched(s.generation, tool, Ok(report.clone())).unwrap());
                assert!(s.fetched(s.generation, tool, Ok(report)).is_none());
                if tool == Tool::Segments {
                    assert_eq!(operation["ranges"], json!([]));
                    assert_eq!(operation["marks"], json!([[3., 9.], [23., 31.]]));
                } else {
                    assert_eq!(operation["dislikes"], 41);
                }
            }
        }
        assert_eq!(s.ranges("segment-skip", &d.url).unwrap().len(), 2);
        assert!(s.ranges("youtube-tools", &d.url).is_none());
        assert!(
            s.ranges("segment-skip", "https://www.youtube.com/")
                .is_none()
        );
        save(&mut r, Rule::Inline(Inline::Auto));
        let replay = s
            .begin(doc(&r, ID), &r)
            .into_iter()
            .map(op)
            .collect::<Vec<_>>();
        assert_eq!(replay.len(), 3);
        let auto = replay.iter().find(|row| row["op"] == "segments").unwrap();
        assert_eq!(auto["ranges"], json!([[3., 9.]]));
        assert_eq!(auto["marks"], json!([[23., 31.]]));
        assert_eq!(s.last.len(), 2);
        let mut mobile = doc(&r, ID);
        mobile.origin = "https://m.youtube.com".into();
        mobile.url = mobile.url.replace("www.", "m.");
        assert!(s.begin(mobile, &r).is_empty());
    }
    #[test]
    fn navigation_disable_revocation_and_negative_cache_reject_late_replies() {
        let mut r = reg();
        save(&mut r, Rule::Inline(Inline::Dislikes));
        let mut s = Session::default();
        let d = doc(&r, ID);
        let Work::Lookup(tool, _, cancel) = s.begin(d.clone(), &r).pop().unwrap() else {
            panic!()
        };
        let stale = s.generation;
        let next = doc(&r, "XXXXXXXXXXX");
        assert_eq!(s.begin(next.clone(), &r).len(), 1);
        assert!(cancel.load(Ordering::Acquire));
        assert!(s.fetched(stale, tool, Ok(mock(tool, &d))).is_none());
        assert!(s.last.is_empty());
        assert!(
            s.fetched(s.generation, tool, Err("offline".into()))
                .is_none()
        );
        assert!(s.begin(next.clone(), &r).is_empty());
        assert!(
            s.status("youtube-tools", &next.url)
                .unwrap()
                .contains("No current record")
        );
        s.last[0].expires = Instant::now();
        assert_eq!(s.begin(next.clone(), &r).len(), 1);
        let old = s.generation;
        let cancel = Arc::clone(&s.cancel);
        let revision = r.revision().to_owned();
        r.change(&revision, "youtube-tools", Some(false)).unwrap();
        assert!(s.begin(doc(&r, ID), &r).is_empty());
        assert!(cancel.load(Ordering::Acquire));
        assert!(s.fetched(old, tool, Ok(mock(tool, &next))).is_none() && s.last.is_empty());
        let revision = r.revision().to_owned();
        r.change(&revision, "youtube-tools", Some(true)).unwrap();
        assert!(s.begin(doc(&r, ID), &r).is_empty());
        assert!(!r.plan().inline_video);
    }
    #[test]
    fn foreground_document_permits_only_current_tls_shared_exact_host() {
        let mut a = browser_tests::app();
        a.browser_mode = true;
        a.browser.saved.extensions = reg();
        save(&mut a.browser.saved.extensions, Rule::Inline(Inline::Ask));
        let d = doc(&a.browser.saved.extensions, ID);
        a.browser.saved.tabs[0].url = d.url.clone();
        a.webview.borrow_mut().location = Some(d.url.clone());
        a.webview.borrow_mut().tls = Some(crate::webview_native::CERTIFICATE_VERIFIED.into());
        assert_eq!(a.video_document().unwrap().video, ID);
        a.sync_video_tools();
        let generation = a.browser.video_tools.generation;
        assert_eq!(a.browser.video_tools.pending, vec![Tool::Segments]);
        a.sync_video_tools();
        assert_eq!(generation, a.browser.video_tools.generation);
        a.webview.borrow_mut().mixed_content = true;
        assert!(a.video_document().is_none());
        a.sync_video_tools();
        assert!(a.browser.video_tools.cancel.load(Ordering::Acquire));
        a.webview.borrow_mut().mixed_content = false;
        a.browser.private = true;
        assert!(a.video_document().is_none());
        a.browser.private = false;
        a.browser.saved.tabs[0].container = Some(1);
        assert!(a.video_document().is_none());
        a.browser.saved.tabs[0].container = None;
        a.webview.borrow_mut().location = None;
        assert!(a.video_document().is_none());
        a.webview.borrow_mut().location = Some(d.url);
        a.webview.borrow_mut().tls = None;
        assert!(a.video_document().is_none());
    }
}
