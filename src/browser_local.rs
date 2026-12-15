use super::*;
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct LocalSite {
    pub(crate) container: u64,
    pub(crate) origin: String,
}
pub(super) fn origin(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let origin = url.origin().ascii_serialization();
    enzui_webkit::local_origins::LocalOriginAllowlist::default()
        .allow_origin(&origin)
        .ok()?;
    Some(origin)
}
/// A local destination allowed for a container: `(private window, container, origin)`.
pub(crate) type Claim = (bool, Option<u64>, String);

impl App {
    pub(super) fn open_local_site(&mut self) -> Task<Message> {
        let Some(target) = self.refused_local_address() else {
            return Task::none();
        };
        let Some(origin) = origin(&target) else {
            return Task::none();
        };
        if std::mem::take(&mut self.browser.local_dont_ask) && names_local_network(&target) {
            self.set_local_without_asking(true);
        }
        self.open_granted(origin, target)
    }

    fn open_granted(&mut self, origin: String, target: String) -> Task<Message> {
        let container = self.browser.saved.tabs[self.browser.saved.active].container;
        self.webview.borrow_mut().discard_local_refusal();
        self.grant_local(container, origin);
        self.browser.address_suggestions_open = false;
        self.address = target;
        self.update(Message::BrowserGo)
    }

    pub(super) fn set_local_without_asking(&mut self, value: bool) {
        self.browser.saved.local_without_asking = value;
        self.browser.save();
    }

    /// The local address the page on show was refused, when the error is
    /// one: a refused link or redirect names its own target.
    pub(super) fn refused_local_address(&self) -> Option<String> {
        let webview = self.webview.borrow();
        // The Browser's own navigation, refused before it started: a
        // restored tab, or a reload after the grant ended.
        let own = match &webview.native_worker_error {
            Some(crate::webview_native::NativeWorkerError::LocalRefused { url }) => {
                return Some(url.clone());
            }
            Some(crate::webview_native::NativeWorkerError::Command { detail, .. }) => detail,
            Some(_) => return None,
            None => webview.native_error.as_deref()?,
        };
        // A back or forward step's refusal does not name its entry, and the
        // address bar shows the page the tab is leaving.
        (own.contains("destination REFUSED")
            && !webview.history_step
            && !self.address_dirty
            && (names_local_network(&self.address)
                || (webview.host_navigation && own.contains("destination-not-public"))))
        .then(|| self.address.clone())
    }

    /// What started the selected tab's navigation, as far as opening a local
    /// address without asking goes.
    fn local_initiator(&self) -> LocalInitiator {
        let key = self.browser.saved.tabs[self.browser.saved.active].key;
        if self.browser.saved.delegated_tabs.contains(&key) {
            return LocalInitiator::Delegated;
        }
        if let Some(opener) = self.browser.popup_openers.get(&key) {
            // A window whose opener has closed is treated as the opener's.
            return self
                .browser
                .saved
                .tabs
                .iter()
                .find(|tab| tab.key == *opener)
                .map_or(LocalInitiator::Delegated, |tab| {
                    LocalInitiator::Page(Some(tab.url.clone()))
                });
        }
        let webview = self.webview.borrow();
        if !webview.host_navigation {
            return LocalInitiator::Page(webview.location.clone());
        }
        // The Browser's own load counts only while the address bar shows the
        // local address it went to: a public address that redirects to the
        // local network, or a page still on show behind an unfinished load,
        // is the website's doing.
        if !self.address_dirty && names_local_network(&self.address) {
            LocalInitiator::Browser
        } else {
            LocalInitiator::Page(Some(self.address.clone()))
        }
    }

    /// Opens a refused local address straight away when the person's setting
    /// allows it for this navigation. A destination that is already allowed
    /// and still fails is a real failure and stays on show.
    pub(crate) fn open_local_without_asking(&mut self) -> Task<Message> {
        if !self.browser.saved.local_without_asking {
            return Task::none();
        }
        let Some(target) = self.refused_local_address() else {
            return Task::none();
        };
        let Some(origin) = network_origin(&target) else {
            return Task::none();
        };
        let container = self.browser.saved.tabs[self.browser.saved.active].container;
        if self.local_origins(container).contains(&origin) {
            return Task::none();
        }
        if !opens_without_asking(true, &target, &self.local_initiator()) {
            return Task::none();
        }
        self.open_granted(origin, target)
    }

    /// Opens a refused address on this computer (`localhost`, `127.0.0.0/8`,
    /// `[::1]`) in the tab, once, when a page on the internet or another app
    /// sent the tab there. Apps that sign in through the Browser wait there
    /// for the sign-in's answer (RFC 8252). The grant ends as soon as that
    /// page has loaded: other pages of the container can reach the address
    /// only meanwhile, and never from their own frames or scripts.
    pub(crate) fn open_loopback_navigation(&mut self) -> Task<Message> {
        // A grant covers every page of the container, so a window a page
        // opened asks: its opener could otherwise grant itself the address.
        let key = self.browser.saved.tabs[self.browser.saved.active].key;
        if self.popup_window || self.browser.popup_openers.contains_key(&key) {
            return Task::none();
        }
        let Some(target) = self.refused_local_address() else {
            return Task::none();
        };
        let Some(origin) = loopback_origin(&target) else {
            return Task::none();
        };
        let container = self.browser.saved.tabs[self.browser.saved.active].container;
        if self.local_origins(container).contains(&origin) {
            return Task::none();
        }
        let from = {
            let webview = self.webview.borrow();
            if webview.host_navigation {
                // Back, forward or a reload goes to an address this tab
                // already showed; opening it again asks first.
                if webview.history_navigation {
                    return Task::none();
                }
                Some(self.address.clone())
            } else {
                webview.location.clone()
            }
        };
        // Only the step from the internet or another app to this computer
        // opens by itself; one local service sending the tab to another asks.
        if from
            .as_deref()
            .and_then(network_origin)
            .is_some_and(|from| from != origin)
        {
            return Task::none();
        }
        let task = self.open_granted(origin.clone(), target);
        let key = self.browser.saved.tabs[self.browser.saved.active].key;
        self.webview.borrow_mut().sign_in_answer =
            Some(crate::webview::SignInAnswer::Pending(origin.clone()));
        self.browser.loopback_answers.push((key, container, origin));
        task
    }

    /// Ends the grant of each sign-in answer that opened without asking, once
    /// its page has loaded, failed, or its tab has gone elsewhere.
    pub(crate) fn end_loopback_answer(&mut self) {
        if self.browser.loopback_answers.is_empty() {
            return;
        }
        let answers = std::mem::take(&mut self.browser.loopback_answers);
        let (settled, open): (Vec<_>, Vec<_>) = answers
            .into_iter()
            .partition(|(key, _, origin)| self.loopback_answer_settled(*key, origin));
        self.browser.loopback_answers = open;
        if settled.is_empty() {
            return;
        }
        for (_, container, origin) in settled {
            // Another tab's answer from the same service still needs it.
            if !self
                .browser
                .loopback_answers
                .iter()
                .any(|(_, c, o)| (c, o) == (&container, &origin))
            {
                self.browser
                    .local_grants
                    .retain(|grant| *grant != (container, origin.clone()));
            }
        }
        self.sync_local_origins();
    }

    fn loopback_answer_settled(&self, key: u64, origin: &str) -> bool {
        let Some(index) = self
            .browser
            .saved
            .tabs
            .iter()
            .position(|tab| tab.key == key)
        else {
            return true;
        };
        let (host, address) = if index == self.browser.saved.active {
            (Some(&self.webview), self.address.as_str())
        } else {
            (
                self.browser
                    .sleeping
                    .get(index)
                    .and_then(Option::as_ref)
                    .map(|tab| &tab.host),
                self.browser.saved.tabs[index].url.as_str(),
            )
        };
        let shows = |address: &str| network_origin(address).as_deref() == Some(origin);
        host.is_none_or(|host| {
            let host = host.borrow();
            !host.loading && (host.location.as_deref().is_some_and(shows) || !shows(address))
        })
    }

    pub(super) fn grant_local(&mut self, container: Option<u64>, origin: String) {
        if !self
            .browser
            .local_grants
            .iter()
            .any(|grant| *grant == (container, origin.clone()))
        {
            self.browser.local_grants.push((container, origin));
        }
    }

    /// A tab for an address another app or an agent chose.
    pub(super) fn delegated_new_tab(&mut self, url: String, container: Option<u64>) {
        let before: std::collections::BTreeSet<u64> =
            self.browser.saved.tabs.iter().map(|tab| tab.key).collect();
        self.new_tab_in_container(url, container);
        let opened: Vec<u64> = self
            .browser
            .saved
            .tabs
            .iter()
            .map(|tab| tab.key)
            .filter(|key| !before.contains(key))
            .collect();
        self.browser.saved.delegated_tabs.extend(opened);
    }

    /// Allows the local destination of `address` for the selected tab's container;
    /// only for an address the person chose, never one a page or agent opened.
    pub(super) fn grant_chosen_local(&mut self, address: &str) {
        let key = self.browser.saved.tabs[self.browser.saved.active].key;
        self.browser.saved.delegated_tabs.remove(&key);
        if let Some(origin) = network_origin(address) {
            self.grant_local(
                self.browser.saved.tabs[self.browser.saved.active].container,
                origin,
            );
        }
    }

    /// Drops grants no tab of this window shows any more, then lists what
    /// this window allows: its grants and the origins of its local documents.
    pub(crate) fn local_claims(&mut self) -> Vec<Claim> {
        let tabs = &self.browser.saved.tabs;
        self.browser
            .saved
            .delegated_tabs
            .retain(|key| tabs.iter().any(|tab| tab.key == *key));
        let sign_in = self.assistant.sign_in_return.as_deref();
        // A page that failed to load, such as one behind a certificate
        // warning, leaves the tab on its last document while the address bar
        // still shows the address the grant is for.
        let active = (
            tabs[self.browser.saved.active].container,
            network_origin(&self.address),
        );
        self.browser.local_grants.retain(|(container, origin)| {
            Some(origin.as_str()) == sign_in
                || (active.0 == *container
                    && active
                        .1
                        .as_deref()
                        .is_some_and(|shown| grant_covers(origin, shown)))
                || tabs.iter().any(|tab| {
                    tab.container == *container
                        && network_origin(&tab.url)
                            .is_some_and(|shown| grant_covers(origin, &shown))
                })
        });
        let private = self.browser.private;
        let mut claims: Vec<Claim> = self
            .browser
            .local_grants
            .iter()
            .map(|(container, origin)| (private, *container, origin.clone()))
            .collect();
        for tab in tabs {
            for origin in self.local_files.origins_of(&tab.url) {
                claims.push((private, tab.container, origin));
            }
        }
        claims.sort();
        claims.dedup();
        claims
    }

    /// Every origin `container` may reach locally, from all windows.
    pub(crate) fn local_origins(&mut self, container: Option<u64>) -> Vec<String> {
        let private = self.browser.private;
        let mut origins: Vec<String> = self
            .local_claims()
            .into_iter()
            .chain(self.browser.local_elsewhere.iter().cloned())
            .filter(|(p, c, _)| *p == private && *c == container)
            .map(|(.., origin)| origin)
            .chain(
                self.browser
                    .saved
                    .local_sites
                    .iter()
                    .filter(|site| Some(site.container) == container)
                    .map(|site| site.origin.clone()),
            )
            .collect();
        let companions: Vec<String> = origins
            .iter()
            .filter_map(|origin| https_companion(origin))
            .collect();
        origins.extend(companions);
        origins.sort();
        origins.dedup();
        origins
    }

    /// Replaces the local destinations of every container with a loaded tab
    /// in this window, so revoked grants stop applying to pages already open.
    pub(crate) fn sync_local_origins(&mut self) {
        let mut done = Vec::new();
        let active = self.browser.saved.active;
        let order = std::iter::once(active)
            .chain((0..self.browser.saved.tabs.len()).filter(|index| *index != active));
        for index in order.collect::<Vec<_>>() {
            let container = self.browser.saved.tabs[index].container;
            if done.contains(&container) {
                continue;
            }
            let origins = self.local_origins(container);
            let host = if index == active {
                &self.webview
            } else if let Some(Some(tab)) = self.browser.sleeping.get(index) {
                &tab.host
            } else {
                continue;
            };
            let service = host.borrow();
            if let (Some(native), Some(view)) = (&service.native, service.live_view)
                && native
                    .browse(&service.router, view, BrowserAction::LocalOrigins(origins))
                    .is_ok()
            {
                done.push(container);
            }
        }
    }
}

/// The HTTPS origin of the same host as a granted HTTP origin. Home servers,
/// routers and printers commonly answer plain HTTP with a redirect to HTTPS
/// on the default port; a grant for the address the person chose covers that
/// step on the same host, and nothing on another host or port.
pub(crate) fn https_companion(origin: &str) -> Option<String> {
    let url = url::Url::parse(origin).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let host = match url.host()? {
        url::Host::Domain(name) => name.to_owned(),
        url::Host::Ipv4(ip) => ip.to_string(),
        url::Host::Ipv6(ip) => format!("[{ip}]"),
    };
    self::origin(&format!("https://{host}/"))
}

/// Whether a grant for origin `grant` covers a page shown at origin `shown`.
pub(crate) fn grant_covers(grant: &str, shown: &str) -> bool {
    grant == shown || https_companion(grant).as_deref() == Some(shown)
}

/// Whether the address names a local-network device by its own text: a
/// private, link-local or unique-local IP literal, or a local name such as
/// `nas.local`, `router.lan` or a single-label host. A public name whose DNS
/// answer is private does not count, so a rebinding name never qualifies.
pub(crate) fn names_local_network(address: &str) -> bool {
    network_origin(address).is_some()
}

/// Where the navigation that reached a local address came from, for opening
/// it without asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalInitiator {
    /// The Browser itself: the address bar, a bookmark, history, a restored
    /// or woken tab, reload, back or forward, or a redirect on the way.
    Browser,
    /// A link, script or form on the page at this address.
    Page(Option<String>),
    /// An agent, or a window a page opened.
    Delegated,
}

/// Whether a refused local destination may open without asking: only with
/// the person's setting on, only for an address that names a local device by
/// its own text, and never when a website on the internet started the
/// navigation or an agent did.
pub(crate) fn opens_without_asking(
    enabled: bool,
    target: &str,
    initiator: &LocalInitiator,
) -> bool {
    if !enabled || !names_local_network(target) {
        return false;
    }
    match initiator {
        LocalInitiator::Browser => true,
        // Only a local page or one of the Browser's own; a `blob:`, `data:`
        // or file document can carry a website's script.
        LocalInitiator::Page(page) => page.as_deref().is_none_or(|page| {
            names_local_network(page)
                || matches!(
                    url::Url::parse(page)
                        .map(|url| url.scheme().to_owned())
                        .as_deref(),
                    Ok("about" | "enzim")
                )
        }),
        LocalInitiator::Delegated => false,
    }
}

pub(crate) fn loopback_origin(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    let loopback = match url.host()? {
        url::Host::Domain(name) => {
            name.eq_ignore_ascii_case("localhost")
                || name.to_ascii_lowercase().ends_with(".localhost")
        }
        url::Host::Ipv4(ip) => ip.is_loopback(),
        url::Host::Ipv6(ip) => ip.is_loopback(),
    };
    loopback.then(|| origin(address)).flatten()
}

pub(crate) fn network_origin(address: &str) -> Option<String> {
    if let Some(origin) = loopback_origin(address) {
        return Some(origin);
    }
    let url = url::Url::parse(address).ok()?;
    let local = match url.host()? {
        url::Host::Domain(name) => {
            let name = name.to_ascii_lowercase();
            !name.contains('.')
                || [
                    ".localhost",
                    ".local",
                    ".lan",
                    ".home",
                    ".home.arpa",
                    ".internal",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        }
        url::Host::Ipv4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        url::Host::Ipv6(ip) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
    };
    local.then(|| origin(address)).flatten()
}

#[cfg(test)]
mod tests {
    #[test]
    fn browser_tests_typed_localhost_stays_http_without_granting_unrelated_destinations() {
        let search = crate::search::Search::default();
        for input in [
            "localhost:3000/path",
            "127.0.0.1:8080",
            "[::1]:9000/",
            "dev.localhost:4321/",
        ] {
            let address = search.resolve(input);
            assert!(address.starts_with("http://"), "{address}");
            assert!(super::loopback_origin(&address).is_some());
        }
        for address in [
            "https://example.com/",
            "http://192.168.50.1:3000/",
            "http://localhost.example.com/",
            "http://user:password@localhost:8080/",
            "file:///tmp/test",
        ] {
            assert!(super::loopback_origin(address).is_none(), "{address}");
        }
        assert_eq!(search.resolve("example.com"), "https://example.com");
    }
}

#[cfg(test)]
mod grant_tests {
    use crate::Message;
    use crate::browser::{Command, browser_tests::app, c};

    #[test]
    fn local_destinations_need_the_persons_choice_and_end_with_the_last_tab_showing_them() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://192.168.50.1:8080/".into();
        let _ = a.update(Message::BrowserGo);
        assert!(
            a.local_origins(None).is_empty(),
            "an address a page or agent opened grants nothing"
        );

        a.address = "192.168.50.1:8080".into();
        let _ = a.update(c(Command::AddressSubmit));
        assert_eq!(
            a.local_origins(None),
            ["http://192.168.50.1:8080", "https://192.168.50.1"]
        );
        assert!(
            a.local_origins(Some(7)).is_empty(),
            "other containers stay closed"
        );

        a.browser.local_elsewhere = vec![
            (false, None, "http://nas.local".into()),
            (true, None, "http://printer.local".into()),
        ];
        assert_eq!(
            a.local_origins(None),
            [
                "http://192.168.50.1:8080",
                "http://nas.local",
                "https://192.168.50.1",
                "https://nas.local"
            ]
        );
        a.browser.local_elsewhere.clear();

        a.address = "https://example.org/".into();
        let _ = a.update(Message::BrowserGo);
        assert!(
            a.local_origins(None).is_empty(),
            "leaving the site ends its grant"
        );
        assert!(a.browser.local_grants.is_empty());
    }
}

#[cfg(test)]
mod lan_tests {
    #[test]
    fn local_network_addresses_use_http_and_exact_origin_grants() {
        let search = crate::search::Search::default();
        for input in [
            "192.168.50.1:32400/web",
            "10.20.0.2:8000/",
            "172.16.1.3",
            "[fd00::2]:9000/",
            "nas.local:8080/",
        ] {
            let address = search.resolve(input);
            assert!(address.starts_with("http://"), "{address}");
            let grant = super::network_origin(&address).expect("local origin");
            assert_eq!(
                url::Url::parse(&address)
                    .expect("URL")
                    .origin()
                    .ascii_serialization(),
                grant
            );
        }
        assert!(super::network_origin("http://nas/").is_some());
        for address in [
            "https://example.com/",
            "https://8.8.8.8/",
            "http://192.168.50.1.example.com/",
            "http://user:secret@192.168.50.1/",
        ] {
            assert!(super::network_origin(address).is_none(), "{address}");
        }
        assert!(search.resolve("rust").contains("duckduckgo.com"));
    }
}

#[cfg(test)]
mod lan_redirect_tests {
    use super::{
        LocalInitiator, grant_covers, https_companion, names_local_network, opens_without_asking,
    };
    use crate::Message;
    use crate::browser::{Command, browser_tests::app, c};
    use crate::webview_native::NativeWorkerError;

    #[test]
    fn a_bare_private_address_opens_over_http_and_public_ones_over_https() {
        let search = crate::search::Search::default();
        assert_eq!(search.resolve("192.168.2.86"), "http://192.168.2.86");
        assert_eq!(
            search.resolve(" 192.168.2.86/Main "),
            "http://192.168.2.86/Main"
        );
        assert_eq!(search.resolve("tower.local"), "http://tower.local");
        assert_eq!(search.resolve("169.254.10.1"), "http://169.254.10.1");
        assert_eq!(search.resolve("8.8.8.8"), "https://8.8.8.8");
        assert_eq!(search.resolve("nas.example.com"), "https://nas.example.com");
    }

    #[test]
    fn only_addresses_that_name_a_local_device_by_their_text_count_as_local() {
        for address in [
            "http://192.168.2.86/",
            "http://10.0.0.1/",
            "http://172.16.4.2:8080/",
            "http://169.254.1.1/",
            "http://[fd00::2]/",
            "http://[fe80::1]/",
            "http://127.0.0.1:3000/",
            "http://localhost:3000/",
            "http://tower.local/",
            "https://router.lan/",
            "http://printer.home.arpa/",
            "http://nas/",
        ] {
            assert!(names_local_network(address), "{address}");
        }
        for address in [
            "http://8.8.8.8/",
            "https://example.com/",
            // A public name that resolves to a private address: DNS rebinding.
            "https://0123456789abcdef.myunraid.net/",
            "http://192.168.2.86.example.com/",
            "http://user:secret@192.168.2.86/",
            "file:///etc/hosts",
        ] {
            assert!(!names_local_network(address), "{address}");
        }
    }

    #[test]
    fn a_local_grant_covers_the_same_host_over_https_and_nothing_else() {
        assert_eq!(
            https_companion("http://192.168.2.86").as_deref(),
            Some("https://192.168.2.86")
        );
        assert_eq!(
            https_companion("http://tower.local:81").as_deref(),
            Some("https://tower.local")
        );
        assert_eq!(
            https_companion("http://[fd00::2]:8080").as_deref(),
            Some("https://[fd00::2]")
        );
        assert_eq!(https_companion("https://192.168.2.86"), None);
        assert!(grant_covers("http://192.168.2.86", "https://192.168.2.86"));
        assert!(!grant_covers("http://192.168.2.86", "https://192.168.2.87"));
        assert!(!grant_covers(
            "http://192.168.2.86",
            "https://192.168.2.86:8443"
        ));
        assert!(!grant_covers("https://192.168.2.86", "http://192.168.2.86"));
    }

    #[test]
    fn a_typed_local_address_keeps_its_grant_through_a_redirect_to_https() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "192.168.2.86".into();
        let _ = a.update(c(Command::AddressSubmit));
        assert_eq!(
            a.local_origins(None),
            ["http://192.168.2.86", "https://192.168.2.86"]
        );
        // The server answered with a redirect, and the tab now shows its target.
        let active = a.browser.saved.active;
        a.browser.saved.tabs[active].url = "https://192.168.2.86/Main".into();
        assert_eq!(
            a.local_origins(None),
            ["http://192.168.2.86", "https://192.168.2.86"]
        );
        a.address = "https://example.org/".into();
        a.browser.saved.tabs[active].url = "https://example.org/".into();
        assert!(a.local_origins(None).is_empty());
    }

    #[test]
    fn a_grant_outlasts_a_failed_load_while_the_address_bar_shows_it() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://192.168.2.86/".into();
        let _ = a.update(c(Command::AddressSubmit));
        // A certificate warning: the tab is still on the document before it.
        let active = a.browser.saved.active;
        a.browser.saved.tabs[active].url = "about:blank".into();
        assert_eq!(a.local_origins(None), ["https://192.168.2.86"]);
        a.address = "https://example.org/".into();
        assert!(a.local_origins(None).is_empty());
    }

    #[test]
    fn local_addresses_open_without_asking_only_for_the_browser_and_local_pages() {
        let target = "http://192.168.2.86:8080/";
        assert!(!opens_without_asking(
            false,
            target,
            &LocalInitiator::Browser
        ));
        assert!(opens_without_asking(true, target, &LocalInitiator::Browser));
        assert!(opens_without_asking(
            true,
            target,
            &LocalInitiator::Page(None)
        ));
        assert!(opens_without_asking(
            true,
            target,
            &LocalInitiator::Page(Some("http://192.168.2.86/Docker".into()))
        ));
        assert!(opens_without_asking(
            true,
            target,
            &LocalInitiator::Page(Some("about:blank".into()))
        ));
        assert!(!opens_without_asking(
            true,
            target,
            &LocalInitiator::Page(Some("https://example.org/".into()))
        ));
        for page in [
            "blob:https://example.org/0b1c",
            "data:text/html,x",
            "file:///home/a/Downloads/x.html",
        ] {
            assert!(
                !opens_without_asking(true, target, &LocalInitiator::Page(Some(page.into()))),
                "{page}"
            );
        }
        assert!(!opens_without_asking(
            true,
            target,
            &LocalInitiator::Delegated
        ));
        assert!(!opens_without_asking(
            true,
            "https://nas.example.com/",
            &LocalInitiator::Browser
        ));
        assert!(!opens_without_asking(
            true,
            "https://8.8.8.8/",
            &LocalInitiator::Browser
        ));
    }

    #[test]
    fn a_private_dns_answer_needs_an_explicit_choice_for_the_original_address() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://nas.example.org/".into();
        let _ = a.update(Message::BrowserGo);
        a.webview.borrow_mut().native_worker_error = Some(NativeWorkerError::Command {
            operation: "navigation",
            detail: "destination REFUSED before any request: destination-not-public".into(),
        });
        a.browser.saved.local_without_asking = true;
        let _ = a.open_local_without_asking();
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(
            a.refused_local_address().as_deref(),
            Some("https://nas.example.org/")
        );
        let _ = a.update(Message::BrowserAddress("https://other.example.org/".into()));
        let _ = a.update(c(Command::OpenLocal));
        assert!(a.browser.local_grants.is_empty());
    }

    #[test]
    fn opening_a_refused_redirect_allows_its_own_target() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://192.168.2.86/".into();
        a.webview.borrow_mut().native_worker_error = Some(NativeWorkerError::LocalRefused {
            url: "https://192.168.2.86:8443/".into(),
        });
        let _ = a.update(c(Command::OpenLocal));
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "https://192.168.2.86:8443".into())]
        );
        assert_eq!(a.address, "https://192.168.2.86:8443/");
        assert!(
            !a.browser.saved.local_without_asking,
            "the box was not ticked"
        );
    }

    fn refused(a: &mut crate::App, url: &str, host_navigation: bool, location: Option<&str>) {
        let mut webview = a.webview.borrow_mut();
        webview.native_worker_error = Some(NativeWorkerError::LocalRefused { url: url.into() });
        webview.host_navigation = host_navigation;
        webview.location = location.map(Into::into);
        // The page on show is one the window already knew.
        a.last_location.clone_from(&webview.location);
        webview.note_failure();
    }

    #[test]
    fn a_refused_local_redirect_opens_without_asking_once_the_setting_is_on() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://192.168.2.86/".into();
        refused(&mut a, "https://192.168.2.86:8443/", true, None);
        let _ = a.open_local_without_asking();
        assert!(a.local_origins(None).is_empty(), "the setting is off");

        a.browser.saved.local_without_asking = true;
        refused(&mut a, "https://192.168.2.86:8443/", true, None);
        let _ = a.open_local_without_asking();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "https://192.168.2.86:8443".into())]
        );
        assert_eq!(a.address, "https://192.168.2.86:8443/");
    }

    #[test]
    fn a_restored_local_tab_opens_without_asking_once_the_setting_is_on() {
        let mut a = app();
        a.browser_mode = true;
        a.browser.saved.local_without_asking = true;
        a.address = "http://192.168.2.86/".into();
        a.webview.borrow_mut().native_worker_error = Some(NativeWorkerError::Command {
            operation: "navigation",
            detail: "destination REFUSED before any request: destination-not-public".into(),
        });
        let _ = a.open_local_without_asking();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "http://192.168.2.86".into())]
        );
    }

    #[test]
    fn websites_agents_and_rebinding_names_still_ask_with_the_setting_on() {
        for (url, host_navigation, location, delegated) in [
            (
                "http://192.168.1.1/admin",
                false,
                Some("https://example.org/"),
                false,
            ),
            ("http://192.168.1.1/admin", true, None, true),
            ("https://abc.myunraid.net/", true, None, false),
            // A typed public address that redirects to the local network.
            ("http://192.168.1.1/admin", true, None, false),
        ] {
            let mut a = app();
            a.browser_mode = true;
            a.browser.saved.local_without_asking = true;
            a.address = "https://example.org/".into();
            if delegated {
                let key = a.browser.saved.tabs[a.browser.saved.active].key;
                a.browser.saved.delegated_tabs.insert(key);
            }
            refused(&mut a, url, host_navigation, location);
            let _ = a.open_local_without_asking();
            assert!(a.browser.local_grants.is_empty(), "{url}");
        }
        // A window a website opened, after the website's tab closed.
        let mut a = app();
        a.browser_mode = true;
        a.browser.saved.local_without_asking = true;
        a.address = "http://192.168.1.1/".into();
        let key = a.browser.saved.tabs[a.browser.saved.active].key;
        a.browser.popup_openers.insert(key, key + 1000);
        refused(&mut a, "http://192.168.1.1/admin", true, None);
        let _ = a.open_local_without_asking();
        assert!(a.browser.local_grants.is_empty());
        // A link on a page of the local network opens another device on it.
        let mut a = app();
        a.browser_mode = true;
        a.browser.saved.local_without_asking = true;
        refused(
            &mut a,
            "http://192.168.2.86:8123/",
            false,
            Some("https://192.168.2.86/Docker"),
        );
        let _ = a.open_local_without_asking();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "http://192.168.2.86:8123".into())]
        );
    }

    #[test]
    fn a_sign_in_that_answers_on_this_computer_opens_from_a_public_page() {
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc&state=xyz";
        // A redirect from the sign-in page, a script on it, and a tab another app opened.
        for (host_navigation, location, delegated) in [
            (true, None, false),
            (false, Some("https://auth.example.com/authorize"), false),
            (true, None, true),
        ] {
            let mut a = app();
            a.browser_mode = true;
            a.address = "https://auth.example.com/authorize".into();
            if delegated {
                let key = a.browser.saved.tabs[a.browser.saved.active].key;
                a.browser.saved.delegated_tabs.insert(key);
            }
            refused(&mut a, callback, host_navigation, location);
            let _ = a.open_loopback_navigation();
            assert_eq!(
                a.browser.local_grants,
                vec![(None, "http://127.0.0.1:1455".into())]
            );
            assert_eq!(a.address, callback);
            // Allowed and still failing is a real failure: no second attempt.
            refused(&mut a, callback, true, None);
            let _ = a.open_loopback_navigation();
            assert_eq!(a.browser.local_grants.len(), 1);
            // Leaving the page ends the grant.
            a.address = "https://example.org/".into();
            let active = a.browser.saved.active;
            a.browser.saved.tabs[active].url = "https://example.org/".into();
            assert!(a.local_origins(None).is_empty());
        }
        for local in [
            "http://localhost:8976/cb",
            "http://[::1]:9000/cb",
            "http://app.localhost:3000/cb",
        ] {
            let mut a = app();
            a.browser_mode = true;
            a.address = "https://auth.example.com/".into();
            refused(&mut a, local, false, Some("https://auth.example.com/"));
            let _ = a.open_loopback_navigation();
            assert_eq!(a.browser.local_grants.len(), 1, "{local}");
        }
    }

    #[test]
    fn a_sign_in_answer_opens_once_and_the_tab_can_leave_it() {
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        for (host_navigation, location) in [
            (true, None),
            (false, Some("https://auth.example.com/authorize")),
        ] {
            let mut a = app();
            a.browser_mode = true;
            a.address = "https://auth.example.com/authorize".into();
            refused(&mut a, callback, host_navigation, location);
            let _ = a.open_loopback_navigation();
            assert_eq!(a.address, callback);
            assert_eq!(
                a.browser.local_grants,
                vec![(None, "http://127.0.0.1:1455".into())]
            );
            assert!(
                a.refused_local_address().is_none(),
                "the refusal is used up"
            );
            // The person types another address, or goes back.
            a.address = "https://example.org/".into();
            let _ = a.update(Message::BrowserGo);
            assert_eq!(
                a.address, "https://example.org/",
                "the tab is not sent back to the answer"
            );
            assert!(a.browser.local_grants.is_empty());
            // A late report of the first refusal does not send it back either.
            refused(&mut a, callback, true, None);
            a.address = "https://example.net/".into();
            let _ = a.update(Message::BrowserGo);
            assert_eq!(a.address, "https://example.net/");
            assert!(a.browser.local_grants.is_empty());
            let _ = a.update(Message::BrowserBack);
            assert!(a.browser.local_grants.is_empty());
            assert_ne!(a.address, callback);
        }
    }

    #[test]
    fn going_back_or_reloading_to_a_sign_in_answer_asks() {
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        let mut a = app();
        a.browser_mode = true;
        a.address = callback.into();
        refused(&mut a, callback, true, None);
        a.webview.borrow_mut().history_navigation = true;
        let _ = a.open_loopback_navigation();
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(
            a.refused_local_address().as_deref(),
            Some(callback),
            "the prompt still offers it"
        );
    }

    #[test]
    fn one_local_service_sending_the_tab_to_another_asks() {
        // A redirect, and a script on the first service's page.
        for (host_navigation, location) in
            [(true, None), (false, Some("http://127.0.0.1:18455/hop"))]
        {
            let mut a = app();
            a.browser_mode = true;
            a.address = "http://127.0.0.1:18455/hop".into();
            refused(
                &mut a,
                "http://localhost:18455/cb?code=b",
                host_navigation,
                location,
            );
            let _ = a.open_loopback_navigation();
            assert!(a.browser.local_grants.is_empty());
        }
        // Another app opening the service's own address still opens it.
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://localhost:18455/start".into();
        refused(&mut a, "http://localhost:18455/start", true, None);
        let _ = a.open_loopback_navigation();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "http://localhost:18455".into())]
        );
    }

    #[test]
    fn a_refusal_is_judged_once_as_it_arrives() {
        // One local service sent the tab to another: the person is asked.
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://127.0.0.1:18455/hop".into();
        refused(&mut a, "http://localhost:18455/cb?code=b", true, None);
        let _ = a.update(Message::BrowserAddress("http://127.0.0.1:18455/hop".into()));
        assert!(a.browser.local_grants.is_empty());
        // Typing in the address bar meanwhile opens nothing.
        let _ = a.update(Message::BrowserAddress("h".into()));
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(a.address, "h");
        assert_eq!(
            a.refused_local_address().as_deref(),
            Some("http://localhost:18455/cb?code=b")
        );
        // A sign-in answer reached from the internet opens on that update.
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://auth.example.com/authorize".into();
        refused(&mut a, "http://127.0.0.1:1455/cb?code=c", true, None);
        let _ = a.update(Message::BrowserAddress(
            "https://auth.example.com/authorize".into(),
        ));
        assert_eq!(a.address, "http://127.0.0.1:1455/cb?code=c");
    }

    #[test]
    fn a_sign_in_answer_keeps_its_grant_only_until_its_page_has_loaded() {
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://auth.example.com/authorize".into();
        refused(&mut a, callback, true, None);
        let _ = a.open_loopback_navigation();
        let grant = (None, "http://127.0.0.1:1455".to_owned());
        assert_eq!(a.browser.loopback_answers.len(), 1);
        a.webview.borrow_mut().loading = true;
        a.end_loopback_answer();
        assert_eq!(
            a.browser.local_grants,
            vec![grant.clone()],
            "kept while the page loads"
        );
        {
            let mut webview = a.webview.borrow_mut();
            webview.loading = false;
            webview.location = Some(callback.into());
        }
        a.end_loopback_answer();
        assert!(
            a.browser.local_grants.is_empty(),
            "ended once it has loaded"
        );
        assert!(a.browser.loopback_answers.is_empty());
        assert!(a.local_origins(None).is_empty());
        // A grant the person chose is not ended this way.
        let mut a = app();
        a.browser_mode = true;
        a.address = "localhost:1455".into();
        let _ = a.update(c(Command::AddressSubmit));
        a.webview.borrow_mut().loading = false;
        a.end_loopback_answer();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "http://localhost:1455".into())]
        );
    }

    #[test]
    fn a_restored_tab_asks_before_loading_its_sign_in_answer_again() {
        use crate::webview_native::BrowserAction;
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        let mut a = app();
        a.browser_mode = true;
        let key = a.browser.saved.tabs[a.browser.saved.active].key;
        a.browser.restored_addresses.insert(key, callback.into());
        a.address = callback.into();
        a.submit_browser_action(BrowserAction::Navigate(callback.into()));
        assert!(
            a.webview.borrow().history_navigation,
            "the restored tab's load repeats a visit"
        );
        assert!(a.browser.restored_addresses.is_empty());
        refused(&mut a, callback, true, None);
        let _ = a.open_loopback_navigation();
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(
            a.refused_local_address().as_deref(),
            Some(callback),
            "the prompt still offers it"
        );
        // Only its first load: a later one is an ordinary navigation.
        a.submit_browser_action(BrowserAction::Navigate(callback.into()));
        assert!(!a.webview.borrow().history_navigation);
        // Another app opening the same address in a tab of its own still opens.
        let mut a = app();
        a.browser_mode = true;
        a.address = callback.into();
        a.submit_browser_action(BrowserAction::Navigate(callback.into()));
        refused(&mut a, callback, true, None);
        let _ = a.open_loopback_navigation();
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "http://127.0.0.1:1455".into())]
        );
    }

    #[test]
    fn two_sign_in_answers_at_once_each_end_once_loaded() {
        let first = "http://127.0.0.1:1455/auth/callback?code=a";
        let second = "http://127.0.0.1:1456/auth/callback?code=b";
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://auth.example.com/authorize".into();
        refused(&mut a, first, true, None);
        let _ = a.open_loopback_navigation();
        let mut tab = a.browser.saved.tabs[0].clone();
        tab.key = crate::browser::next_tab_key();
        tab.url = String::new();
        a.browser.saved.tabs.push(tab);
        a.browser.sleeping.push(None);
        let _ = a.update(c(Command::Select(1)));
        assert_eq!(a.browser.saved.active, 1);
        a.address = "https://auth.example.org/authorize".into();
        refused(&mut a, second, true, None);
        let _ = a.open_loopback_navigation();
        assert_eq!(a.browser.loopback_answers.len(), 2);
        let both = vec![
            (None, "http://127.0.0.1:1455".to_owned()),
            (None, "http://127.0.0.1:1456".to_owned()),
        ];
        assert_eq!(a.browser.local_grants, both);
        // The second answer loads; the first is still loading in its tab.
        {
            let mut webview = a.webview.borrow_mut();
            webview.loading = false;
            webview.location = Some(second.into());
        }
        a.browser.sleeping[0]
            .as_ref()
            .unwrap()
            .host
            .borrow_mut()
            .loading = true;
        a.end_loopback_answer();
        assert_eq!(a.browser.local_grants, vec![both[0].clone()]);
        assert_eq!(a.browser.loopback_answers.len(), 1);
        {
            let tab = a.browser.sleeping[0].as_ref().unwrap();
            let mut host = tab.host.borrow_mut();
            host.loading = false;
            host.location = Some(first.into());
        }
        a.end_loopback_answer();
        assert!(
            a.browser.local_grants.is_empty(),
            "the first answer's grant ends too"
        );
        assert!(a.browser.loopback_answers.is_empty());
    }

    #[test]
    fn going_back_to_a_used_sign_in_answer_says_it_has_expired() {
        use crate::webview::HistoryRefusal;
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        let fail = |a: &mut crate::App, detail: &str| {
            let error = NativeWorkerError::Command {
                operation: "navigation",
                detail: detail.into(),
            };
            let mut webview = a.webview.borrow_mut();
            webview.native_error = Some(error.to_string());
            webview.native_worker_error = Some(error);
        };
        let refusal = |a: &mut crate::App| {
            fail(
                a,
                "destination REFUSED before any request: destination-not-public (Address { class: Loopback })",
            );
        };
        let commit = |a: &mut crate::App, url: &str| {
            a.webview
                .borrow_mut()
                .apply_native_metadata(std::sync::Arc::new(
                    crate::webview_native::NativeMetadata {
                        committed_location: Some(url.into()),
                        can_go_back: true,
                        ..Default::default()
                    },
                ));
        };
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://auth.example.com/authorize".into();
        refused(&mut a, callback, true, None);
        let _ = a.open_loopback_navigation();
        commit(&mut a, callback);
        a.address = "https://example.org/".into();
        let _ = a.update(Message::BrowserGo);
        commit(&mut a, "https://example.org/");
        let _ = a.update(Message::BrowserBack);
        refusal(&mut a);
        assert_eq!(
            a.webview.borrow().history_refusal(),
            Some(HistoryRefusal::SignInExpired)
        );
        assert!(
            a.refused_local_address().is_none(),
            "the address bar's page is not what was refused"
        );
        // Its plain HTTP address is refused before its address is looked at.
        fail(
            &mut a,
            "destination REFUSED before any request: cleartext-refused (Url(CleartextRefused))",
        );
        assert_eq!(
            a.webview.borrow().history_refusal(),
            Some(HistoryRefusal::SignInExpired)
        );
        assert_eq!(
            a.webview.borrow().refusal_title(&a.address).as_deref(),
            Some("Sign-in page expired")
        );
        commit(&mut a, "http://localhost:8080/project");
        commit(&mut a, "https://example.org/next");
        let _ = a.update(Message::BrowserBack);
        refusal(&mut a);
        assert_eq!(
            a.webview.borrow().history_refusal(),
            Some(HistoryRefusal::Local)
        );
        // A tab that never opened a sign-in answer is told only that the
        // page is on this computer.
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://example.org/".into();
        a.webview.borrow_mut().can_go_back = true;
        let _ = a.update(Message::BrowserBack);
        refusal(&mut a);
        assert_eq!(
            a.webview.borrow().history_refusal(),
            Some(HistoryRefusal::Local)
        );
        // The same refusal of an address the Browser itself was sent to
        // names that address.
        let mut a = app();
        a.browser_mode = true;
        a.address = callback.into();
        let _ = a.update(Message::BrowserGo);
        refusal(&mut a);
        assert_eq!(a.webview.borrow().history_refusal(), None);
        assert_eq!(a.refused_local_address().as_deref(), Some(callback));
        assert_eq!(
            a.webview.borrow().refusal_title(&a.address).as_deref(),
            Some("127.0.0.1")
        );
    }

    #[test]
    fn a_sign_in_callback_in_a_window_a_page_opened_still_asks() {
        let callback = "http://127.0.0.1:1455/auth/callback?code=abc";
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://auth.example.com/".into();
        let key = a.browser.saved.tabs[a.browser.saved.active].key;
        a.browser.popup_openers.insert(key, key + 1000);
        refused(&mut a, callback, true, None);
        let _ = a.open_loopback_navigation();
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(a.refused_local_address().as_deref(), Some(callback));

        let mut a = app();
        a.browser_mode = true;
        a.popup_window = true;
        refused(&mut a, callback, false, Some("https://auth.example.com/"));
        let _ = a.open_loopback_navigation();
        assert!(a.browser.local_grants.is_empty());
    }

    #[test]
    fn other_local_network_addresses_still_ask() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "https://example.org/".into();
        refused(
            &mut a,
            "http://192.168.1.1/admin",
            false,
            Some("https://example.org/"),
        );
        let _ = a.open_loopback_navigation();
        assert!(a.browser.local_grants.is_empty());
        assert_eq!(
            a.refused_local_address().as_deref(),
            Some("http://192.168.1.1/admin")
        );
    }

    #[test]
    fn a_tab_another_app_chose_still_asks_once_restored() {
        let mut a = app();
        a.browser_mode = true;
        a.browser.saved.local_without_asking = true;
        let key = a.browser.saved.tabs[a.browser.saved.active].key;
        a.browser.saved.delegated_tabs.insert(key);
        let saved: crate::browser::Saved =
            serde_json::from_value(serde_json::to_value(&a.browser.saved).expect("session"))
                .expect("session");
        assert!(saved.delegated_tabs.contains(&key));
        a.address = "http://192.168.1.1/".into();
        refused(&mut a, "http://192.168.1.1/admin", true, None);
        let _ = a.open_local_without_asking();
        assert!(a.browser.local_grants.is_empty());
    }

    #[test]
    fn opening_a_refused_address_with_dont_ask_again_turns_the_setting_on() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://192.168.2.86/".into();
        refused(&mut a, "https://192.168.2.86:8443/", true, None);
        let _ = a.update(c(Command::LocalDontAsk(true)));
        let _ = a.update(c(Command::OpenLocal));
        assert!(a.browser.saved.local_without_asking);
        assert!(!a.browser.local_dont_ask);
        assert_eq!(
            a.browser.local_grants,
            vec![(None, "https://192.168.2.86:8443".into())]
        );
        let _ = a.update(c(Command::LocalWithoutAsking(false)));
        assert!(!a.browser.saved.local_without_asking);
    }
}
