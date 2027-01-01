//! Websites installed as apps: what is kept about each, the launcher's text,
//! and what removing one deletes. One file serves every profile, because a
//! launcher names only the web app.
use base64::Engine as _;
use enzui_core::state_authority::{CustodySnapshot, StateAuthority};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) mod launcher;
pub(crate) mod manifest;

const ARGUMENT: &str = "--web-app=";
const REMOVE: &str = "--remove=";
const SCOPE: &str = "--scope=";
/// Said when a deletion would no longer be the one that was agreed to.
pub(crate) const CHANGED: &str =
    "What this would delete has changed, so nothing was removed. Try again.";
const MAX_APPS: usize = 64;
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WebApp {
    pub(crate) id: String,
    /// The browser profile it belongs to.
    pub(crate) profile: String,
    pub(crate) name: String,
    pub(crate) start_url: String,
    /// The container it opens in.
    pub(crate) container: Option<u64>,
    /// The container made for it, until anything else uses that container.
    #[serde(default)]
    pub(crate) own_container: Option<u64>,
    /// Where its windows were opened so far; `None` is outside containers.
    #[serde(default)]
    pub(crate) opened_in: BTreeSet<Option<u64>>,
    /// The extensions switched on in it.
    #[serde(default)]
    pub(crate) extensions: Vec<String>,
    /// What its sites may use. Kept apart from the choices of normal tabs.
    #[serde(default)]
    pub(crate) permissions: Vec<crate::site_permissions::Choice>,
    /// A PNG, in base64.
    pub(crate) icon: String,
}

impl WebApp {
    pub(crate) fn host(&self) -> String {
        host(&self.start_url).unwrap_or_default()
    }
    /// The domain whose sign-in the app uses, and which a deletion clears.
    pub(crate) fn site(&self) -> String {
        site(&self.start_url).unwrap_or_default()
    }
    /// The scheme, host and port it starts at.
    pub(crate) fn origin(&self) -> String {
        web_url(&self.start_url)
            .map(|url| url.origin().ascii_serialization())
            .unwrap_or_default()
    }
    fn uses(&self, container: Option<u64>) -> bool {
        self.container == container || self.opened_in.contains(&container)
    }
    pub(crate) fn launcher_id(&self) -> String {
        launcher_id(&self.id)
    }
    pub(crate) fn icon_bytes(&self) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(&self.icon)
            .unwrap_or_default()
    }
    pub(crate) fn desktop_entry(&self, command: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nComment=Web app from {host}\nExec={command} {ARGUMENT}{id}\nStartupWMClass={launcher}\nStartupNotify=true\nTerminal=false\nCategories=Network;\nX-Enzim-WebApp={id}\nX-Enzim-WebApp-Owner={owner}\nX-Enzim-WebApp-Site={host}\nX-Enzim-WebApp-Data-Site={site}\n",
            host = self.host(),
            id = self.id,
            launcher = self.launcher_id(),
            owner = crate::desktop::APP_ID,
            site = self.site(),
        )
    }
}

pub(crate) fn launcher_id(id: &str) -> String {
    format!("{}.WebApp.{id}", crate::desktop::APP_ID)
}

fn web_url(address: &str) -> Option<url::Url> {
    url::Url::parse(address)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
}

pub(crate) fn host(address: &str) -> Option<String> {
    web_url(address)?.host_str().map(str::to_owned)
}

/// The registered domain of `address`, or its host where there is none, such
/// as an IP address. The engine groups website data the same way.
pub(crate) fn site(address: &str) -> Option<String> {
    let url = web_url(address)?;
    match url.host()? {
        url::Host::Domain(domain) => {
            Some(psl::domain_str(domain).map_or_else(|| domain.to_owned(), str::to_owned))
        }
        host => Some(host.to_string()),
    }
}

/// Whether `site` is a registered domain rather than a bare host.
pub(crate) fn registered(site: &str) -> bool {
    site.parse::<std::net::Ipv4Addr>().is_err()
        && !site.starts_with('[')
        && psl::domain_str(site).is_some()
}

/// Whether the engine can name everything `site` keeps. It leaves out hosts
/// without a dot, whose storage is found only by its exact address.
pub(crate) fn grouped(site: &str) -> bool {
    registered(site) || site == "localhost" || site.parse::<std::net::Ipv4Addr>().is_ok()
}

/// What a start of this program asks of a web app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Open(String),
    Remove {
        id: String,
        /// The [`agreed`] value the person said yes to. Data stays without.
        delete: Option<String>,
    },
    /// Print what deleting would delete.
    Ask(String),
}

impl Request {
    pub(crate) fn id(&self) -> &str {
        match self {
            Self::Open(id) | Self::Remove { id, .. } | Self::Ask(id) => id,
        }
    }
    /// The text a running browser gets.
    pub(crate) fn action(&self) -> &str {
        match self {
            Self::Remove {
                delete: Some(agreed),
                ..
            } => agreed,
            Self::Remove { delete: None, .. } => "keep",
            Self::Open(_) | Self::Ask(_) => "open",
        }
    }
    pub(crate) fn from_action(id: &str, action: &str) -> Option<Self> {
        let id = valid_id(id).then(|| id.to_owned())?;
        match action {
            "open" => Some(Self::Open(id)),
            "keep" => Some(Self::Remove { id, delete: None }),
            agreed => valid_agreed(agreed).then(|| Self::Remove {
                id,
                delete: Some(agreed.to_owned()),
            }),
        }
    }
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix('w').is_some_and(|digits| {
        digits.len() == 16
            && digits
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

fn valid_agreed(value: &str) -> bool {
    value.split_once('-').is_some_and(|(kind, digits)| {
        matches!(kind, "domain" | "container" | "settings")
            && digits.len() == 32
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

/// The web app request in `args`: `None` without one, an error when anything
/// else is asked with it.
pub(crate) fn requested(args: &[String]) -> Option<Result<Request, String>> {
    let args = args.get(1..)?;
    if !args.iter().any(|arg| {
        [ARGUMENT, REMOVE, SCOPE]
            .iter()
            .any(|own| arg.starts_with(own))
    }) {
        return None;
    }
    let request = match args {
        [app] => app
            .strip_prefix(ARGUMENT)
            .and_then(|id| Request::from_action(id, "open")),
        [app, remove] => {
            app.strip_prefix(ARGUMENT)
                .and_then(|id| match remove.strip_prefix(REMOVE)? {
                    "ask" => valid_id(id).then(|| Request::Ask(id.to_owned())),
                    "keep" => Request::from_action(id, "keep"),
                    _ => None,
                })
        }
        [app, remove, scope] if remove.strip_prefix(REMOVE) == Some("delete") => app
            .strip_prefix(ARGUMENT)
            .zip(scope.strip_prefix(SCOPE))
            .filter(|(_, scope)| valid_agreed(scope))
            .and_then(|(id, scope)| Request::from_action(id, scope)),
        _ => None,
    };
    Some(request.ok_or_else(|| {
        format!(
            "{ARGUMENT}ID takes no other option than {REMOVE}ask, {REMOVE}keep or {REMOVE}delete {SCOPE}VALUE, with the value of {REMOVE}ask."
        )
    }))
}

#[derive(Default, Serialize, Deserialize)]
struct Document {
    version: u8,
    apps: Vec<WebApp>,
}

fn path() -> PathBuf {
    #[cfg(test)]
    return std::env::temp_dir().join(format!(
        "enzim-web-apps-{}/web-apps.json",
        std::process::id()
    ));
    #[cfg(not(test))]
    crate::browser_profile::config_root().join("web-apps.json")
}

fn read(path: &Path) -> Result<(Option<StateAuthority>, Vec<WebApp>), String> {
    let authority = match StateAuthority::open_existing(path) {
        Ok(authority) => authority,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((None, Vec::new()));
        }
        Err(_) => {
            return Err("The list of web apps has unsafe permissions or is unavailable.".into());
        }
    };
    let Ok(CustodySnapshot::Current {
        bytes,
        overflow: false,
        ..
    }) = authority.read_bounded(MAX_BYTES)
    else {
        return Err("The list of web apps cannot be read.".into());
    };
    let document: Document = serde_json::from_slice(&bytes)
        .map_err(|_| "The list of web apps is damaged.".to_owned())?;
    if document.version != 1 {
        return Err("The list of web apps comes from a newer version.".into());
    }
    let mut apps = document.apps;
    apps.retain(|app| valid_id(&app.id) && host(&app.start_url).is_some());
    Ok((Some(authority), apps))
}

pub(crate) fn load() -> Result<Vec<WebApp>, String> {
    read(&path()).map(|(_, apps)| apps)
}

pub(crate) fn find(id: &str) -> Result<Option<WebApp>, String> {
    Ok(load()?.into_iter().find(|app| app.id == id))
}

/// Changes the list as it is on disk now. A change another profile's browser
/// makes in the same moment is read again rather than lost.
pub(crate) fn edit<T>(
    mut change: impl FnMut(&mut Vec<WebApp>) -> Result<T, String>,
) -> Result<T, String> {
    let path = path();
    for _ in 0..5 {
        let (authority, mut apps) = read(&path)?;
        let before = apps.clone();
        let result = change(&mut apps)?;
        if apps == before {
            return Ok(result);
        }
        if apps.len() > MAX_APPS {
            return Err(format!("Up to {MAX_APPS} web apps can be installed."));
        }
        let mut authority = match authority {
            Some(authority) => authority,
            None => {
                let parent = path.parent().ok_or("The list of web apps has no folder.")?;
                enzui_security::secure_dir::ensure_private_dir(parent)
                    .map_err(|_| "The list of web apps cannot be saved safely.".to_owned())?;
                match StateAuthority::create_new(&path) {
                    Ok(authority) => authority,
                    Err(_) => continue,
                }
            }
        };
        let bytes = serde_json::to_vec(&Document { version: 1, apps })
            .map_err(|_| "The list of web apps cannot be saved.".to_owned())?;
        if authority.publish(&bytes).is_ok() {
            *known() = None;
            return Ok(result);
        }
    }
    Err("The list of web apps could not be saved.".into())
}

pub(crate) fn update(id: &str, mut change: impl FnMut(&mut WebApp)) -> Result<WebApp, String> {
    edit(|apps| {
        let app = apps
            .iter_mut()
            .find(|app| app.id == id)
            .ok_or("This web app is no longer installed.")?;
        change(app);
        Ok(app.clone())
    })
}

pub(crate) fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|_| "Could not make an ID for the app.".to_owned())?;
    Ok(format!("w{:016x}", u64::from_le_bytes(bytes)))
}

/// The list as last read or changed by this browser.
static KNOWN: Mutex<Option<Arc<Vec<WebApp>>>> = Mutex::new(None);

fn known() -> std::sync::MutexGuard<'static, Option<Arc<Vec<WebApp>>>> {
    KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The list without reading it again: only this browser changes the apps of
/// its profile.
pub(crate) fn listed() -> Arc<Vec<WebApp>> {
    Arc::clone(known().get_or_insert_with(|| Arc::new(load().unwrap_or_default())))
}

/// Notes that something else than the app they were made for uses these
/// containers. From then on a removal never deletes them.
pub(crate) fn share_containers(used: &BTreeSet<u64>, except: Option<&str>) {
    let taken = |app: &WebApp| {
        except != Some(app.id.as_str()) && app.own_container.is_some_and(|own| used.contains(&own))
    };
    if !listed().iter().any(taken) {
        return;
    }
    let _ = edit(|apps| {
        for app in apps {
            if taken(app) {
                app.own_container = None;
            }
        }
        Ok(())
    });
}

/// Forgets a container that is deleted: its apps open outside containers.
pub(crate) fn forget_container(id: u64) {
    let profile = crate::browser_profile::id();
    let _ = edit(|apps| {
        for app in apps.iter_mut().filter(|app| app.profile == profile) {
            if app.container == Some(id) {
                app.container = None;
            }
            if app.own_container == Some(id) {
                app.own_container = None;
            }
            app.opened_in.remove(&Some(id));
            app.permissions
                .retain(|choice| choice.container != Some(id));
        }
        Ok(())
    });
}

/// What `delete` deletes besides the app itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The app's domain, in its container. These other apps are signed out too.
    Domain(Vec<String>),
    /// The container made for the app, with everything in it.
    Container(u64),
    /// Nothing: this other app has the same sign-in.
    Settings(String),
}

/// `tab_containers` are the containers normal tabs are in.
pub(crate) fn scope(app: &WebApp, apps: &[WebApp], tab_containers: &BTreeSet<u64>) -> Scope {
    let others: Vec<_> = apps
        .iter()
        .filter(|other| {
            other.id != app.id && other.profile == app.profile && other.uses(app.container)
        })
        .collect();
    let same_site = || others.iter().filter(|other| other.site() == app.site());
    if let Some(other) = same_site().find(|other| other.container == app.container) {
        return Scope::Settings(other.name.clone());
    }
    match app.container {
        Some(id)
            if app.own_container == Some(id)
                && others.is_empty()
                && !tab_containers.contains(&id) =>
        {
            Scope::Container(id)
        }
        _ => Scope::Domain(same_site().map(|other| other.name.clone()).collect()),
    }
}

pub(crate) fn sentence(app: &WebApp, scope: &Scope, container: Option<&str>) -> String {
    match scope {
        Scope::Domain(others) => {
            let place = container.map_or_else(
                || "outside containers".to_owned(),
                |name| format!("in the container {name}"),
            );
            let site = app.site();
            let what = if grouped(&site) {
                "it".to_owned()
            } else {
                app.origin()
            };
            let also = match others.as_slice() {
                [] => String::new(),
                [other] => format!("the web app {other} and "),
                others => format!("the web apps {} and ", others.join(", ")),
            };
            let tabs = if container.is_some() {
                "in that container"
            } else {
                "outside containers"
            };
            format!(
                "Signs you out of {site} {place} and deletes what {what} saved there. This also applies to {also}normal Browser tabs {tabs}."
            )
        }
        Scope::Container(_) => "Deletes this app's sign-ins and everything it saved.".into(),
        Scope::Settings(other) => format!(
            "Deletes only this app's settings. {other} uses the same sign-in, so that stays."
        ),
    }
}

impl Scope {
    fn kind(&self) -> &'static str {
        match self {
            Self::Domain(_) => "domain",
            Self::Container(_) => "container",
            Self::Settings(_) => "settings",
        }
    }
}

/// Stands for exactly what deleting `app` deletes and says it deletes.
pub(crate) fn agreed(app: &WebApp, scope: &Scope, container: Option<&str>) -> String {
    use sha2::Digest as _;
    let parts = (
        &app.id,
        &app.profile,
        app.container,
        app.site(),
        sentence(app, scope, container),
    );
    let digest = sha2::Sha256::digest(serde_json::to_vec(&parts).unwrap_or_default());
    digest
        .iter()
        .take(16)
        .fold(format!("{}-", scope.kind()), |text, byte| {
            text + &format!("{byte:02x}")
        })
}

/// The parts of a profile's saved session a removal looks at.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SavedSession {
    tabs: Vec<SavedTab>,
    windows: Vec<SavedWindow>,
    containers: Vec<SavedContainer>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct SavedWindow {
    tabs: Vec<SavedTab>,
}
#[derive(Deserialize)]
struct SavedTab {
    #[serde(default)]
    container: Option<u64>,
}
#[derive(Deserialize)]
struct SavedContainer {
    id: u64,
    name: String,
}

/// The answer to `--remove=ask`, read from what is saved.
pub(crate) fn ask(id: &str) -> Result<String, String> {
    question(id).map(|answer| answer.to_string())
}

/// Why `request` cannot be done: the sentence, and the answer to its caller.
pub(crate) fn refusal(request: &Request) -> Option<(String, String)> {
    let Request::Remove {
        id,
        delete: Some(agreed),
    } = request
    else {
        return None;
    };
    let (error, message) = match question(id) {
        Ok(answer) if answer["scope"] == agreed.as_str() => return None,
        Ok(_) => ("scope-changed", CHANGED.to_owned()),
        Err(message) => ("not-available", message),
    };
    let answer = serde_json::json!({ "version": 1, "id": id, "error": error, "message": &message });
    Some((message, answer.to_string()))
}

fn question(id: &str) -> Result<serde_json::Value, String> {
    let apps = load()?;
    let app = apps
        .iter()
        .find(|app| app.id == id)
        .ok_or("This web app is not installed.")?;
    let session: SavedSession =
        std::fs::read(crate::browser_profile::config_of(&app.profile)?.join("session.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
    let tabs = session
        .tabs
        .iter()
        .chain(session.windows.iter().flat_map(|window| &window.tabs))
        .filter_map(|tab| tab.container)
        .collect();
    let scope = scope(app, &apps, &tabs);
    let container = session
        .containers
        .iter()
        .find(|container| Some(container.id) == app.container)
        .map(|container| container.name.as_str());
    Ok(serde_json::json!({
        "version": 1,
        "id": app.id,
        "name": app.name,
        "container": container.unwrap_or_default(),
        "deletes": scope.kind(),
        "scope": agreed(app, &scope, container),
        "domain": app.site(),
        "sentence": sentence(app, &scope, container),
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn app(id: &str, start_url: &str, container: Option<u64>) -> WebApp {
        WebApp {
            id: id.into(),
            profile: "default".into(),
            name: id.into(),
            start_url: start_url.into(),
            container,
            own_container: None,
            opened_in: BTreeSet::new(),
            extensions: Vec::new(),
            permissions: Vec::new(),
            icon: String::new(),
        }
    }

    #[test]
    fn deleting_never_reaches_what_something_else_uses() {
        let none = BTreeSet::new();
        let mut mail = app("mail", "https://mail.example.co.uk/a", Some(1));
        let chat = app("chat", "https://chat.example.co.uk/", Some(1));
        let news = app("news", "https://news.example.org/", Some(1));
        assert_eq!(mail.site(), "example.co.uk");
        let domain = || Scope::Domain(Vec::new());
        assert_eq!(scope(&mail, &[mail.clone()], &none), domain());

        mail.own_container = Some(1);
        assert_eq!(scope(&mail, &[mail.clone()], &none), Scope::Container(1));
        assert_eq!(
            scope(&mail, &[mail.clone()], &BTreeSet::from([1])),
            domain(),
            "a normal tab is in the container"
        );
        assert_eq!(scope(&mail, &[mail.clone(), news], &none), domain());
        assert_eq!(
            scope(&mail, &[mail.clone(), chat], &none),
            Scope::Settings("chat".into())
        );
        let mut visitor = app("visitor", "https://www.example.co.uk/", None);
        visitor.opened_in = BTreeSet::from([None, Some(1)]);
        let visited = scope(&mail, &[mail.clone(), visitor], &none);
        assert_eq!(visited, Scope::Domain(vec!["visitor".into()]));
        assert!(sentence(&mail, &visited, Some("Work")).contains("the web app visitor and"));
        mail.container = Some(2);
        assert_eq!(
            scope(&mail, &[mail.clone()], &none),
            domain(),
            "the app moved to a container it does not own"
        );
    }

    #[test]
    fn a_launcher_asks_for_exactly_one_thing() {
        let ask = |args: &[&str]| {
            requested(
                &std::iter::once("enzim-browser")
                    .chain(args.iter().copied())
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        let id = "w0123456789abcdef";
        let app = format!("--web-app={id}");
        let agreed = format!("domain-{}", "0a".repeat(16));
        let scope = format!("--scope={agreed}");
        assert_eq!(ask(&["https://example.org/"]), None);
        assert_eq!(ask(&[&app]), Some(Ok(Request::Open(id.into()))));
        assert_eq!(
            ask(&[&app, "--remove=delete", &scope]),
            Some(Ok(Request::Remove {
                id: id.into(),
                delete: Some(agreed)
            }))
        );
        assert_eq!(
            ask(&[&app, "--remove=ask"]),
            Some(Ok(Request::Ask(id.into())))
        );
        for bad in [
            &["--web-app=../x"] as &[&str],
            &["--remove=delete"],
            &[&app, "--remove=all"],
            &[&app, "--remove=delete"],
            &[&app, "--remove=delete", "--scope=keep"],
            &[&app, "--remove=keep", &scope],
            &[&app, "--remove=delete", "https://example.org/"],
        ] {
            assert!(ask(bad).is_some_and(|result| result.is_err()), "{bad:?}");
        }
    }
}
