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
        let target = self.refused_local_address().unwrap_or_else(|| self.address.clone());
        let Some(origin) = origin(&target) else {
            return Task::none();
        };
        self.open_granted(origin, target)
    }

    fn open_granted(&mut self, origin: String, target: String) -> Task<Message> {
        let container = self.browser.saved.tabs[self.browser.saved.active].container;
        self.grant_local(container, origin);
        self.browser.address_suggestions_open = false;
        self.address = target;
        self.update(Message::BrowserGo)
    }

    /// The local address the page on show was refused, when the error is
    /// one: a refused link or redirect names its own target.
    pub(super) fn refused_local_address(&self) -> Option<String> {
        let webview = self.webview.borrow();
        // The Browser's own navigation, refused before it started: a
        // restored tab, or a reload after the grant ended.
        let own = match &webview.native_worker_error {
            Some(crate::webview_native::NativeWorkerError::LocalRefused { url }) => return Some(url.clone()),
            Some(crate::webview_native::NativeWorkerError::Command { detail, .. }) => detail,
            Some(_) => return None,
            None => webview.native_error.as_deref()?,
        };
        own.contains("destination REFUSED")
            .then(|| self.address.clone())
            .filter(|address| names_local_network(address))
    }

    pub(super) fn grant_local(&mut self, container: Option<u64>, origin: String) {
        if !self.browser.local_grants.iter().any(|grant| *grant == (container, origin.clone())) {
            self.browser.local_grants.push((container, origin));
        }
    }

    /// Allows the local destination of `address` for the selected tab's container;
    /// only for an address the person chose, never one a page or agent opened.
    pub(super) fn grant_chosen_local(&mut self, address: &str) {
        if let Some(origin) = network_origin(address) {
            self.grant_local(self.browser.saved.tabs[self.browser.saved.active].container, origin);
        }
    }

    /// Drops grants no tab of this window shows any more, then lists what
    /// this window allows: its grants and the origins of its local documents.
    pub(crate) fn local_claims(&mut self) -> Vec<Claim> {
        let tabs = &self.browser.saved.tabs;
        let sign_in = self.assistant.sign_in_return.as_deref();
        // A page that failed to load, such as one behind a certificate
        // warning, leaves the tab on its last document while the address bar
        // still shows the address the grant is for.
        let active = (tabs[self.browser.saved.active].container, network_origin(&self.address));
        self.browser.local_grants.retain(|(container, origin)| {
            Some(origin.as_str()) == sign_in
                || (active.0 == *container && active.1.as_deref().is_some_and(|shown| grant_covers(origin, shown)))
                || tabs
                    .iter()
                    .any(|tab| {
                        tab.container == *container
                            && network_origin(&tab.url).is_some_and(|shown| grant_covers(origin, &shown))
                    })
        });
        let private = self.browser.private;
        let mut claims: Vec<Claim> =
            self.browser.local_grants.iter().map(|(container, origin)| (private, *container, origin.clone())).collect();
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
        let companions: Vec<String> = origins.iter().filter_map(|origin| https_companion(origin)).collect();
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
        let order = std::iter::once(active).chain((0..self.browser.saved.tabs.len()).filter(|index| *index != active));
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
                && native.browse(&service.router, view, BrowserAction::LocalOrigins(origins)).is_ok()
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
        assert!(a.local_origins(None).is_empty(), "an address a page or agent opened grants nothing");

        a.address = "192.168.50.1:8080".into();
        let _ = a.update(c(Command::AddressSubmit));
        assert_eq!(a.local_origins(None), ["http://192.168.50.1:8080", "https://192.168.50.1"]);
        assert!(a.local_origins(Some(7)).is_empty(), "other containers stay closed");

        a.browser.local_elsewhere = vec![(false, None, "http://nas.local".into()), (true, None, "http://printer.local".into())];
        assert_eq!(
            a.local_origins(None),
            ["http://192.168.50.1:8080", "http://nas.local", "https://192.168.50.1", "https://nas.local"]
        );
        a.browser.local_elsewhere.clear();

        a.address = "https://example.org/".into();
        let _ = a.update(Message::BrowserGo);
        assert!(a.local_origins(None).is_empty(), "leaving the site ends its grant");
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
    use super::{grant_covers, https_companion, names_local_network};
    use crate::browser::{Command, browser_tests::app, c};
    use crate::webview_native::NativeWorkerError;

    #[test]
    fn a_bare_private_address_opens_over_http_and_public_ones_over_https() {
        let search = crate::search::Search::default();
        assert_eq!(search.resolve("192.168.2.86"), "http://192.168.2.86");
        assert_eq!(search.resolve(" 192.168.2.86/Main "), "http://192.168.2.86/Main");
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
        assert_eq!(https_companion("http://192.168.2.86").as_deref(), Some("https://192.168.2.86"));
        assert_eq!(https_companion("http://tower.local:81").as_deref(), Some("https://tower.local"));
        assert_eq!(https_companion("http://[fd00::2]:8080").as_deref(), Some("https://[fd00::2]"));
        assert_eq!(https_companion("https://192.168.2.86"), None);
        assert!(grant_covers("http://192.168.2.86", "https://192.168.2.86"));
        assert!(!grant_covers("http://192.168.2.86", "https://192.168.2.87"));
        assert!(!grant_covers("http://192.168.2.86", "https://192.168.2.86:8443"));
        assert!(!grant_covers("https://192.168.2.86", "http://192.168.2.86"));
    }

    #[test]
    fn a_typed_local_address_keeps_its_grant_through_a_redirect_to_https() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "192.168.2.86".into();
        let _ = a.update(c(Command::AddressSubmit));
        assert_eq!(a.local_origins(None), ["http://192.168.2.86", "https://192.168.2.86"]);
        // The server answered with a redirect, and the tab now shows its target.
        let active = a.browser.saved.active;
        a.browser.saved.tabs[active].url = "https://192.168.2.86/Main".into();
        assert_eq!(a.local_origins(None), ["http://192.168.2.86", "https://192.168.2.86"]);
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
    fn opening_a_refused_redirect_allows_its_own_target() {
        let mut a = app();
        a.browser_mode = true;
        a.address = "http://192.168.2.86/".into();
        a.webview.borrow_mut().native_worker_error =
            Some(crate::webview_native::NativeWorkerError::LocalRefused { url: "https://192.168.2.86:8443/".into() });
        let _ = a.update(c(Command::OpenLocal));
        assert_eq!(a.browser.local_grants, vec![(None, "https://192.168.2.86:8443".into())]);
        assert_eq!(a.address, "https://192.168.2.86:8443/");
    }
}
