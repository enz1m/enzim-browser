//! Websites installed as apps: what is kept about each and the launcher's
//! text. One file serves every profile, because a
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

/// What a start of this program asks of a web app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Open(String),
}

impl Request {
    pub(crate) fn id(&self) -> &str {
        let Self::Open(id) = self;
        id
    }
    /// The text a running browser gets.
    pub(crate) fn action(&self) -> &str {
        "open"
    }
    pub(crate) fn from_action(id: &str, action: &str) -> Option<Self> {
        (action == "open" && valid_id(id)).then(|| Self::Open(id.to_owned()))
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

/// The web app request in `args`: `None` without one, an error when anything
/// else is asked with it.
pub(crate) fn requested(args: &[String]) -> Option<Result<Request, String>> {
    let args = args.get(1..)?;
    if !args.iter().any(|arg| arg.starts_with(ARGUMENT)) {
        return None;
    }
    let request = match args {
        [app] => app
            .strip_prefix(ARGUMENT)
            .and_then(|id| Request::from_action(id, "open")),
        _ => None,
    };
    Some(request.ok_or_else(|| format!("{ARGUMENT}ID takes no other option.")))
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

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
        assert_eq!(ask(&["https://example.org/"]), None);
        assert_eq!(ask(&[&app]), Some(Ok(Request::Open(id.into()))));
        for bad in [
            &["--web-app=../x"] as &[&str],
            &[&app, "--unknown"],
            &[&app, "https://example.org/"],
        ] {
            assert!(ask(bad).is_some_and(|result| result.is_err()), "{bad:?}");
        }
    }
}
