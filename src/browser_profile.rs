use crate::instance::Instance;
use enzui_core::activation::ApplicationIntent;
use enzui_core::state_authority::{CustodySnapshot, StateAuthority};
use enzui_theme::text_scale::ui_px;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::OnceLock};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) id: String,
    pub(crate) name: String,
}
impl Default for Entry {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Default".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Paths {
    pub(crate) config: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) cache: PathBuf,
}
impl Paths {
    fn from_roots(
        config: PathBuf,
        data: PathBuf,
        cache: PathBuf,
        id: &str,
    ) -> Result<Self, String> {
        if !valid_id(id) {
            return Err("Invalid profile identity.".into());
        }
        let scope = |base: PathBuf| {
            let root = base.join("enzim-browser");
            if id == "default" {
                root
            } else {
                root.join("profiles").join(id)
            }
        };
        Ok(Self {
            config: scope(config),
            data: scope(data),
            cache: scope(cache),
        })
    }
    fn for_entry(entry: &Entry) -> Result<Self, String> {
        Self::from_roots(
            home("XDG_CONFIG_HOME", ".config"),
            home("XDG_DATA_HOME", ".local/share"),
            home("XDG_CACHE_HOME", ".cache"),
            &entry.id,
        )
    }
}

/// The configuration directory all profiles share.
#[cfg(not(test))]
pub(crate) fn config_root() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("enzim-browser")
}
pub(crate) fn config_of(id: &str) -> Result<PathBuf, String> {
    Paths::for_entry(&Entry {
        id: id.into(),
        name: String::new(),
    })
    .map(|paths| paths.config)
}

fn home(variable: &str, fallback: &str) -> PathBuf {
    std::env::var_os(variable).map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback),
        PathBuf::from,
    )
}
fn valid_id(id: &str) -> bool {
    id == "default"
        || (id.len() == 32
            && id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
}
struct Active {
    entry: Entry,
    paths: Paths,
    session: crate::session_save::Session,
    lock: Option<std::fs::File>,
}
static ACTIVE: OnceLock<Active> = OnceLock::new();
static CHOOSER: OnceLock<bool> = OnceLock::new();
static INSTANCE: std::sync::Mutex<Option<Instance>> = std::sync::Mutex::new(None);
pub(crate) fn take_instance() -> Option<Instance> {
    INSTANCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

fn selected() -> &'static Active {
    ACTIVE.get_or_init(|| Active {
        entry: Entry::default(),
        paths: Paths {
            config: home("XDG_CONFIG_HOME", ".config").join("enzim-browser"),
            data: home("XDG_DATA_HOME", ".local/share").join("enzim-browser"),
            cache: home("XDG_CACHE_HOME", ".cache").join("enzim-browser"),
        },
        session: Default::default(),
        lock: None,
    })
}
pub(crate) fn session() -> &'static crate::session_save::Session {
    &selected().session
}
/// Whether this process holds the profile's lock, so that no other one is
/// using its files.
pub(crate) fn owned() -> bool {
    selected().lock.is_some()
}
pub(crate) fn finish_session_saves() {
    if let Some(active) = ACTIVE.get() {
        active.session.finish();
        crate::startup::restored();
    }
}

pub(crate) fn paths() -> &'static Paths {
    &selected().paths
}
pub(crate) fn id() -> &'static str {
    &selected().entry.id
}
pub(crate) fn primary_profile() -> bool {
    selected().entry.id == "default"
}
pub(crate) fn name() -> &'static str {
    &selected().entry.name
}
pub(crate) fn chooser_requested() -> bool {
    CHOOSER.get().copied().unwrap_or(false)
}

fn profile_lock(paths: &Paths) -> Result<std::fs::File, String> {
    use rustix::fs::{FlockOperation, Mode, OFlags};
    enzui_security::secure_dir::ensure_private_dir(&paths.data)
        .map_err(|_| "The profile data directory is unsafe or unavailable.".to_owned())?;
    let fd = rustix::fs::open(
        paths.data.join("profile.lock"),
        OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "Could not open this profile's lock safely.".to_owned())?;
    let stat =
        rustix::fs::fstat(&fd).map_err(|_| "Could not verify this profile's lock.".to_owned())?;
    if stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_nlink != 1
        || stat.st_mode & 0o077 != 0
        || rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::RegularFile
    {
        return Err("This profile's lock has unsafe ownership or permissions.".into());
    }
    rustix::fs::flock(&fd, FlockOperation::NonBlockingLockExclusive).map_err(|_| {
        "This profile is already open. Use its existing window or choose another profile."
            .to_owned()
    })?;
    Ok(fd.into())
}
fn remember_active(entry: &Entry) {
    if let Err(error) = Registry::load().and_then(|mut registry| registry.remember(entry)) {
        eprintln!("Could not remember the active browser profile: {error}");
    }
}
pub(crate) fn activate(entry: Entry) -> Result<bool, String> {
    if ACTIVE.get().is_some() {
        return Err("A browser profile is already active in this process.".into());
    }
    let paths = Paths::for_entry(&entry)?;
    use sha2::{Digest, Sha256};
    let identity = format!(
        "dev.enzim.Browser.Profile.p{:x}",
        Sha256::digest(paths.data.as_os_str().as_encoded_bytes())
    );
    let args = std::env::args().collect::<Vec<_>>();
    // A web app opens its own profile, which stays apart from the last used.
    let remember = crate::web_apps::requested(&args).is_none();
    let Some(instance) = Instance::start(&identity, &launch_intent(&args)) else {
        if remember {
            remember_active(&entry);
        }
        return Ok(true);
    };
    let lock = profile_lock(&paths)?;
    if entry.id != "default"
        && !Registry::load()?
            .entries
            .iter()
            .any(|item| item.id == entry.id)
    {
        return Err(crate::i18n::tr("browser-profile-changed").into());
    }
    crate::session_save::remove_stale_stages(&paths.config);
    if remember {
        remember_active(&entry);
    }
    ACTIVE
        .set(Active {
            entry,
            paths,
            session: Default::default(),
            lock: Some(lock),
        })
        .map_err(|_| "A profile was already selected.".to_owned())?;
    *INSTANCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(instance);
    Ok(false)
}

#[derive(Serialize, Deserialize)]
struct Document {
    version: u8,
    profiles: Vec<Entry>,
    #[serde(default)]
    last_profile: Option<String>,
}
pub(crate) struct Registry {
    path: PathBuf,
    authority: Option<StateAuthority>,
    pub(crate) entries: Vec<Entry>,
    last_profile: Option<String>,
}
impl Registry {
    pub(crate) fn load() -> Result<Self, String> {
        Self::at(home("XDG_CONFIG_HOME", ".config").join("enzim-browser/profiles.json"))
    }
    fn at(path: PathBuf) -> Result<Self, String> {
        let mut entries = vec![Entry::default()];
        let mut custody = None;
        let mut last_profile = None;
        match StateAuthority::open_existing(&path) {
            Ok(authority) => {
                let CustodySnapshot::Current {
                    bytes,
                    overflow: false,
                    ..
                } = authority
                    .read_bounded(64 * 1024)
                    .map_err(|_| "Could not read browser profiles.".to_owned())?
                else {
                    return Err("Browser profile metadata is unavailable or too large.".into());
                };
                let document: Document = serde_json::from_slice(&bytes)
                    .map_err(|_| "Browser profile metadata is damaged.".to_owned())?;
                if document.version != 1 || document.profiles.len() > 64 {
                    return Err("Unsupported browser profile metadata.".into());
                }
                last_profile = document.last_profile;
                for entry in document.profiles {
                    if entry.id == "default"
                        || !valid_id(&entry.id)
                        || !valid_name(&entry.name)
                        || entries.iter().any(|other| {
                            other.id == entry.id
                                || other.name.to_lowercase() == entry.name.to_lowercase()
                        })
                    {
                        return Err(
                            "Browser profile metadata contains an invalid or duplicate profile."
                                .into(),
                        );
                    }
                    entries.push(entry);
                }
                custody = Some(authority);
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && std::fs::symlink_metadata(&path)
                        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {}
            Err(_) => {
                return Err(
                    "Browser profile metadata has unsafe permissions or is unavailable.".into(),
                );
            }
        }
        Ok(Self {
            path,
            authority: custody,
            last_profile: last_profile.filter(|id| entries.iter().any(|entry| &entry.id == id)),
            entries,
        })
    }
    fn last_used(&self) -> Entry {
        self.last_profile
            .as_deref()
            .and_then(|id| self.find(id))
            .unwrap_or_default()
    }
    fn remember(&mut self, entry: &Entry) -> Result<(), String> {
        let current = Self::at(self.path.clone())?;
        let entry = current.find(&entry.id).ok_or("Profile no longer exists.")?;
        if current.last_profile.as_deref() == Some(&entry.id) {
            return Ok(());
        }
        let parent = self.path.parent().ok_or("Invalid profile metadata path.")?;
        enzui_security::secure_dir::ensure_private_dir(parent)
            .map_err(|_| "Could not open browser profile settings safely.".to_owned())?;
        let mut authority = match current.authority {
            Some(authority) => authority,
            None => StateAuthority::create_new(&self.path)
                .map_err(|_| "Could not create browser profile metadata.".to_owned())?,
        };
        let bytes = serde_json::to_vec(&Document {
            version: 1,
            profiles: current.entries.iter().skip(1).cloned().collect(),
            last_profile: Some(entry.id.clone()),
        })
        .map_err(|_| "Could not encode browser profiles.".to_owned())?;
        authority
            .publish(&bytes)
            .map_err(|_| "Profiles changed while remembering the active profile.".to_owned())?;
        self.last_profile = Some(entry.id);
        self.entries = current.entries;
        Ok(())
    }
    pub(crate) fn find(&self, value: &str) -> Option<Entry> {
        self.entries
            .iter()
            .find(|entry| entry.id == value || entry.name.to_lowercase() == value.to_lowercase())
            .cloned()
    }
    fn change(&mut self, expected: &Entry, rename: Option<&str>) -> Result<(), String> {
        use enzui_security::secure_dir::RetainedDir;
        let mut current = Self::at(self.path.clone())?;
        let index = current
            .entries
            .iter()
            .position(|entry| entry == expected && entry.id != "default")
            .ok_or_else(|| crate::i18n::tr("browser-profile-changed").to_owned())?;
        let mut roots = Vec::new();
        let mut lock = None;
        let id = std::ffi::OsStr::new(&expected.id);
        if let Some(name) = rename {
            let name = name.trim();
            if !valid_name(name)
                || current.entries.iter().any(|entry| {
                    entry.id != expected.id
                        && (entry.name.to_lowercase() == name.to_lowercase() || entry.id == name)
                })
            {
                return Err(crate::i18n::tr("browser-profile-invalid").into());
            }
            name.clone_into(&mut current.entries[index].name);
        } else {
            let paths = Paths::for_entry(expected)?;
            lock = Some(profile_lock(&paths)?);
            for path in [&paths.config, &paths.cache, &paths.data] {
                let open = || {
                    let parent = RetainedDir::open(path.parent().expect("profile parent"))?;
                    let child = parent.open_subroot(id)?;
                    Ok::<_, std::io::Error>((parent, child))
                };
                match open() {
                    Ok((parent, child)) => {
                        if !roots
                            .iter()
                            .any(|(_, identity)| *identity == child.identity())
                        {
                            roots.push((parent, child.identity()));
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound && path != &paths.data => {}
                    Err(_) => return Err(crate::i18n::tr("browser-profile-unavailable").into()),
                }
            }
            current.entries.remove(index);
            if current.last_profile.as_deref() == Some(&expected.id) {
                current.last_profile = None;
            }
        }
        let bytes = serde_json::to_vec(&Document {
            version: 1,
            profiles: current.entries.iter().skip(1).cloned().collect(),
            last_profile: current.last_profile.clone(),
        })
        .map_err(|_| "Could not encode browser profiles.".to_owned())?;
        current
            .authority
            .as_mut()
            .ok_or("Profile metadata is unavailable.")?
            .publish(&bytes)
            .map_err(|_| crate::i18n::tr("browser-profile-changed").to_owned())?;
        *self = current;
        let mut complete = true;
        for (parent, identity) in roots {
            complete &= parent
                .remove_tree_if_identity(id, identity)
                .unwrap_or(false);
        }
        drop(lock);
        if !complete {
            return Err(crate::i18n::tr("browser-profile-incomplete").into());
        }
        Ok(())
    }

    pub(crate) fn create(&mut self, name: &str) -> Result<Entry, String> {
        let name = name.trim();
        if !valid_name(name) {
            return Err("Choose a profile name between 1 and 60 characters.".into());
        }
        let mut current = Self::at(self.path.clone())?;
        if current.entries.len() >= 65 {
            return Err("Up to 64 additional browser profiles are supported.".into());
        }
        if current.find(name).is_some() {
            return Err("A profile already uses that name.".into());
        }
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes)
            .map_err(|_| "Could not create a profile identity.".to_owned())?;
        let id: String = bytes
            .into_iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let entry = Entry {
            id,
            name: name.into(),
        };
        let parent = self.path.parent().ok_or("Invalid profile metadata path.")?;
        enzui_security::secure_dir::ensure_private_dir(parent)
            .map_err(|_| "Could not open browser profile settings safely.".to_owned())?;
        let mut authority = match current.authority.take() {
            Some(authority) => authority,
            None => StateAuthority::create_new(&self.path).map_err(|_| {
                "Could not create profile metadata; reopen the chooser and try again.".to_owned()
            })?,
        };
        let last_profile = current.last_profile;
        let mut entries = current.entries;
        entries.push(entry.clone());
        let bytes = serde_json::to_vec(&Document {
            version: 1,
            profiles: entries.iter().skip(1).cloned().collect(),
            last_profile: last_profile.clone(),
        })
        .map_err(|_| "Could not encode browser profiles.".to_owned())?;
        authority.publish(&bytes).map_err(|_| {
            "Profiles changed while saving. Reopen the chooser and try again.".to_owned()
        })?;
        self.entries = entries;
        self.last_profile = last_profile;
        Ok(entry)
    }
}
fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= 60
        && !value.chars().any(char::is_control)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForwardedLaunch {
    pub(crate) url: Option<String>,
    pub(crate) private: bool,
    pub(crate) new_window: bool,
    pub(crate) web_app: Option<crate::web_apps::Request>,
}
pub(crate) fn launch_url(args: &[String]) -> Option<&str> {
    let valid = |value: &&str| {
        !value.is_empty()
            && value.len() <= 4096
            && !value.starts_with('-')
            && !value.chars().any(char::is_control)
    };
    if let Some(index) = args.iter().position(|arg| arg == "--browser")
        && let Some(value) = args.get(index + 1).map(String::as_str).filter(valid)
    {
        return Some(value);
    }
    let mut index = 1;
    while let Some(value) = args.get(index) {
        if matches!(value.as_str(), "-P" | "--profile" | "--create-profile") {
            index += 2;
            continue;
        }
        if valid(&value.as_str())
            && url::Url::parse(value).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
            })
        {
            return Some(value);
        }
        index += 1;
    }
    None
}
pub(crate) fn launch_urls(args: &[String]) -> Vec<String> {
    let first = launch_url(args);
    let mut urls = Vec::new();
    let mut index = 1;
    while let Some(value) = args.get(index) {
        if matches!(value.as_str(), "-P" | "--profile" | "--create-profile") {
            index += 2;
            continue;
        }
        if value.len() <= 4096 && !value.chars().any(char::is_control) && !value.starts_with('-') {
            let path = std::path::Path::new(value);
            let target = if path.is_absolute() {
                crate::desktop_files::file_uri(path)
            } else if url::Url::parse(value).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https")
                    || (url.scheme() == "file" && url.to_file_path().is_ok())
            }) || crate::browser::settings_search::Section::from_url(value).is_some()
            {
                Some(value.clone())
            } else if path.is_file() || value.starts_with("./") || value.starts_with("../") {
                std::env::current_dir()
                    .ok()
                    .and_then(|root| crate::desktop_files::file_uri(&root.join(path)))
            } else if first == Some(value.as_str()) {
                Some(value.clone())
            } else {
                None
            };
            if let Some(target) = target
                && !urls.contains(&target)
            {
                urls.push(target);
            }
        }
        index += 1;
    }
    urls
}

fn launch_intent(args: &[String]) -> ApplicationIntent {
    if let Some(Ok(request)) = crate::web_apps::requested(args) {
        return ApplicationIntent::Open(vec![format!(
            "enzim://launch?web_app={}&action={}",
            request.id(),
            request.action()
        )]);
    }
    let private = args.iter().any(|arg| arg == "--private-window");
    let new_window = private || args.iter().any(|arg| arg == "--new-window");
    let urls = launch_urls(args);
    if !new_window && urls.is_empty() {
        return ApplicationIntent::Activate;
    }
    let make = |url: Option<&str>| {
        let mut message = url::Url::parse("enzim://launch").expect("static launch URI");
        if private {
            message.query_pairs_mut().append_pair("private", "1");
        }
        if new_window {
            message.query_pairs_mut().append_pair("new_window", "1");
        }
        if let Some(url) = url {
            message.query_pairs_mut().append_pair("url", url);
        }
        message.to_string()
    };
    ApplicationIntent::Open(if urls.is_empty() {
        vec![make(None)]
    } else {
        urls.into_iter()
            .take(64)
            .map(|url| make(Some(&url)))
            .collect()
    })
}

pub(crate) fn forwarded(intent: ApplicationIntent) -> Vec<ForwardedLaunch> {
    match intent {
        ApplicationIntent::Activate => Vec::new(),
        ApplicationIntent::ActivateAction { name } => match name.as_str() {
            "new-window" => vec![ForwardedLaunch {
                url: None,
                private: false,
                new_window: true,
                web_app: None,
            }],
            "new-private-window" => vec![ForwardedLaunch {
                url: None,
                private: true,
                new_window: true,
                web_app: None,
            }],
            _ => Vec::new(),
        },
        ApplicationIntent::Open(uris) => {
            uris.into_iter()
                .filter_map(|uri| {
                    if uri.len() > 16 * 1024 || uri.chars().any(char::is_control) {
                        return None;
                    }
                    let parsed = url::Url::parse(&uri).ok()?;
                    if parsed.scheme() == "enzim" && parsed.host_str() == Some("launch") {
                        let fields: std::collections::BTreeMap<_, _> =
                            parsed.query_pairs().into_owned().collect();
                        let url = fields.get("url").cloned().filter(|url| !url.is_empty());
                        if url.as_ref().is_some_and(|url| {
                            url.len() > 4096 || url.chars().any(char::is_control)
                        }) {
                            return None;
                        }
                        let private = fields.get("private").is_some_and(|value| value == "1");
                        let web_app = match fields.get("web_app") {
                            Some(id) => Some(crate::web_apps::Request::from_action(
                                id,
                                fields.get("action")?,
                            )?),
                            None => None,
                        };
                        Some(ForwardedLaunch {
                            web_app,
                            url,
                            private,
                            new_window: private
                                || fields.get("new_window").is_some_and(|value| value == "1"),
                        })
                    } else if matches!(parsed.scheme(), "http" | "https") {
                        Some(ForwardedLaunch {
                            url: Some(uri),
                            private: false,
                            new_window: false,
                            web_app: None,
                        })
                    } else {
                        None
                    }
                })
                .collect()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    Default,
    Choose,
    Open(String),
    Create(String),
}
fn parse_request(args: &[String]) -> Result<Request, String> {
    let mut requested = None;
    let mut create = None;
    let mut chooser = false;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "-P" | "--profile" => {
                if args
                    .get(index + 1)
                    .is_some_and(|value| !value.starts_with('-'))
                {
                    index += 1;
                    requested = Some(args[index].clone());
                } else {
                    chooser = true;
                }
            }
            "--create-profile" => {
                index += 1;
                create = Some(
                    args.get(index)
                        .filter(|value| !value.starts_with('-'))
                        .cloned()
                        .ok_or("A profile name is required after --create-profile.")?,
                );
            }
            value if value.starts_with("--profile=") => {
                requested = value.strip_prefix("--profile=").map(str::to_owned);
            }
            _ => {}
        }
        index += 1;
    }
    if (chooser && (requested.is_some() || create.is_some()))
        || (requested.is_some() && create.is_some())
    {
        return Err("Choose either a profile name or the profile chooser.".into());
    }
    Ok(if chooser {
        Request::Choose
    } else if let Some(name) = create {
        Request::Create(name)
    } else if let Some(name) = requested {
        Request::Open(name)
    } else {
        Request::Default
    })
}
/// A stand-in for a profile in `root`, for a window that keeps nothing. No
/// saved profile is read, locked or remembered as the last used.
fn activate_temporary(root: &std::path::Path) -> Result<(), String> {
    ACTIVE
        .set(Active {
            entry: Entry {
                id: "temporary".into(),
                name: "Default".into(),
            },
            paths: Paths {
                config: root.join("config"),
                data: root.join("data"),
                cache: root.join("cache"),
            },
            session: Default::default(),
            lock: None,
        })
        .map_err(|_| "A profile was already selected.".to_owned())
}

pub(crate) fn configure(args: &[String]) -> Result<bool, String> {
    if let Some(address) = crate::sign_in_window::requested(args) {
        activate_temporary(&crate::sign_in_window::prepare(address?)?)?;
        return Ok(false);
    }
    if let Some(request) = crate::web_apps::requested(args) {
        let registry = Registry::load()?;
        let entry = match crate::web_apps::find(request?.id())? {
            Some(app) => registry
                .find(&app.profile)
                .ok_or("The browser profile of this web app no longer exists.")?,
            None => registry.last_used(),
        };
        return activate(entry);
    }
    let request = parse_request(args)?;
    let chooser = request == Request::Choose;
    CHOOSER
        .set(chooser)
        .map_err(|_| "Profile arguments were already applied.".to_owned())?;
    let entry = match request {
        Request::Choose => return Ok(false),
        Request::Default => Registry::load()?.last_used(),
        Request::Create(name) => Registry::load()?.create(&name)?,
        Request::Open(name) => Registry::load()?
            .find(&name)
            .ok_or("Profile not found. Use -P to choose or create one.")?,
    };
    activate(entry)
}

pub(crate) fn open_chooser() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|_| "Could not locate the browser executable.".to_owned())?;
    std::process::Command::new(executable)
        .arg("-P")
        .spawn()
        .map(|_| ())
        .map_err(|_| "Could not open the browser profile chooser.".into())
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Name(String),
    Select(String),
    Create,
    Menu(String, enzui_widgets::menu_button::MenuButtonEvent),
    Rename(String),
    Keep,
    ApplyRename,
    ConfirmDelete,
    Theme(Box<enzui_core::theme_file::integration::ThemeEvent>),
    Window(enzui_widgets::title_bar_gesture::WindowCommand),
}
pub(crate) struct Chooser {
    pub(crate) window: iced::window::Id,
    pub(crate) theme: enzui_core::theme_file::integration::ThemeIntegration,
    registry: Option<Registry>,
    name: String,
    menu: enzui_core::menu_model::MenuState,
    idle: enzui_core::menu_model::MenuState,
    actions: enzui_core::menu_model::MenuModel,
    open_for: String,
    renaming: Option<(Entry, String)>,
    deleting: Option<Entry>,
    pub(crate) notice: String,
}
fn menu_model() -> enzui_core::menu_model::MenuModel {
    use enzui_core::menu_model::{MenuEntryModel, MenuModel};
    MenuModel::new(vec![
        MenuEntryModel::command("rename", crate::i18n::tr("browser-profile-rename-menu"))
            .icon("pencil"),
        MenuEntryModel::command("delete", crate::i18n::tr("browser-profile-delete-menu"))
            .icon("trash-2"),
    ])
}
impl Chooser {
    pub(crate) fn new(window: iced::window::Id) -> (Self, iced::Task<Event>) {
        let (theme, task) = enzui_core::theme_file::integration::ThemeIntegration::boot();
        let (registry, notice) = match Registry::load() {
            Ok(registry) => (Some(registry), String::new()),
            Err(error) => (None, error),
        };
        (
            Self {
                window,
                theme,
                registry,
                name: String::new(),
                menu: Default::default(),
                idle: Default::default(),
                actions: menu_model(),
                open_for: String::new(),
                renaming: None,
                deleting: None,
                notice,
            },
            task.map(|event| Event::Theme(Box::new(event))),
        )
    }
    pub(crate) fn update(&mut self, event: Event) -> Result<Option<Entry>, String> {
        if (self.renaming.is_some() || self.deleting.is_some())
            && matches!(
                event,
                Event::Name(_) | Event::Create | Event::Select(_) | Event::Menu(..)
            )
        {
            return Ok(None);
        }
        match event {
            Event::Name(name) => {
                if name.chars().count() <= 60 && !name.chars().any(char::is_control) {
                    self.name = name;
                }
            }
            Event::Select(id) => {
                return self
                    .registry
                    .as_ref()
                    .and_then(|registry| registry.find(&id))
                    .map(Some)
                    .ok_or_else(|| "Profile not found.".into());
            }
            Event::Create => {
                return self
                    .registry
                    .as_mut()
                    .ok_or("Profile metadata is unavailable.")?
                    .create(&self.name)
                    .map(Some);
            }
            Event::Menu(id, event) => {
                if self.open_for != id {
                    self.menu = Default::default();
                    self.open_for.clone_from(&id);
                }

                let chosen = enzui_widgets::menu_button::apply_event(
                    &mut self.actions,
                    &mut self.menu,
                    &event,
                );
                let entry = self.registry.as_ref().and_then(|registry| {
                    registry
                        .entries
                        .iter()
                        .find(|entry| entry.id == id)
                        .cloned()
                });
                if let (Some(chosen), Some(entry)) = (chosen, entry)
                    && entry.id != "default"
                {
                    self.notice.clear();
                    if chosen.as_str() == "rename" {
                        self.renaming = Some((entry.clone(), entry.name));
                    } else if chosen.as_str() == "delete" {
                        self.deleting = Some(entry);
                    }
                }
            }
            Event::Rename(name) => {
                if let Some(renaming) = &mut self.renaming {
                    renaming.1 = name;
                }
            }
            Event::ApplyRename => {
                if let Some((entry, name)) = &self.renaming
                    && let Some(registry) = &mut self.registry
                {
                    registry.change(entry, Some(name))?;
                    self.renaming = None;
                    self.notice.clear();
                }
            }
            Event::ConfirmDelete => {
                if let Some(entry) = self.deleting.take()
                    && let Some(registry) = &mut self.registry
                {
                    registry.change(&entry, None)?;
                    self.notice.clear();
                }
            }
            Event::Keep => {
                self.notice.clear();
                self.renaming = None;
                self.deleting = None;
            }
            Event::Theme(_) | Event::Window(_) => {}
        }
        Ok(None)
    }
    fn content(&self, width: f32) -> iced::Element<'_, Event> {
        use iced::{
            Length,
            widget::{column, container, text},
        };
        let palette = &self.theme.theme().palette;
        let mut profiles = column![].spacing(4);
        if let Some(registry) = &self.registry {
            for entry in &registry.entries {
                if entry.id != "default" {
                    let id = entry.id.clone();
                    let state = if self.open_for == id {
                        &self.menu
                    } else {
                        &self.idle
                    };
                    profiles = profiles.push(
                        enzui_widgets::preferences_row::enz_preferences_row(entry.name.clone())
                            .icon("user-round")
                            .subtitle("Separate tabs, history, passwords and site data")
                            .control(
                                iced::widget::row![
                                    enzui_widgets::button::enz_button(
                                        "Open",
                                        Event::Select(entry.id.clone())
                                    )
                                    .kind(enzui_widgets::button::ButtonKind::Quiet)
                                    .into_element(),
                                    enzui_widgets::menu_button::enz_kebab_menu_button(
                                        &self.actions,
                                        state,
                                        move |event| Event::Menu(id.clone(), event),
                                    )
                                    .aria_label(format!(
                                        "{} · {}",
                                        crate::i18n::tr("browser-profile-actions"),
                                        entry.name
                                    ))
                                    .into_element(),
                                ]
                                .align_y(iced::Alignment::Center),
                            )
                            .into_element(),
                    );
                    continue;
                }
                profiles = profiles.push(
                    enzui_widgets::preferences_row::enz_preferences_row(entry.name.clone())
                        .icon("user-round")
                        .subtitle("Your original browser profile")
                        .action("Open", Event::Select(entry.id.clone()))
                        .into_element(),
                );
            }
        }
        let mut body = column![
            enzui_widgets::icon::enz_icon("users-round")
                .size(crate::browser::icon_px(36.0))
                .tint(palette.accent)
                .into_element(),
            column![
                text(crate::i18n::tr(
                    "browser-a-space-for-every-part-of-your-day"
                ))
                .size(ui_px(28.0))
                .font(enzui_theme::text_defaults::font(
                    enzui_theme::FontRole::Ui,
                    enzui_theme::WeightRung::Semibold
                )),
                text(crate::i18n::tr(
                    "browser-choose-a-browser-profile-or-make-a-fresh-start"
                ))
                .size(ui_px(14.0))
                .color(palette.text_muted)
            ]
            .spacing(8),
            enzui_widgets::preferences_group::enz_preferences_group(profiles)
                .title(crate::i18n::tr("browser-your-profiles"))
                .bordered(true)
                .into_element(),
        ]
        .spacing(24)
        .width(Length::Fill);
        if !self.notice.is_empty() {
            body = body.push(
                text(&self.notice)
                    .size(ui_px(13.0))
                    .color(palette.text_muted),
            );
        }
        let create = column![
            text(crate::i18n::tr("browser-create-a-profile")).size(ui_px(16.0)),
            enzui_widgets::text_field::enz_text_field("", "Profile name", &self.name, Event::Name)
                .id(iced::advanced::widget::Id::new("profile-name"))
                .submit_action("Create and open", Event::Create)
                .submit_action_enabled(self.registry.is_some() && valid_name(self.name.trim()))
                .into_element()
        ]
        .spacing(10);
        let page: iced::Element<'_, Event> = enzui_widgets::scroll_view::enz_scrollable(
            container(container(body).width((width - 48.).clamp(180., 580.)))
                .padding(iced::Padding {
                    top: 24.,
                    right: 24.,
                    bottom: 32.,
                    left: 24.,
                })
                .center_x(Length::Fill),
        )
        .height(Length::Fill)
        .into();
        column![
            page,
            container(container(create).width((width - 48.).clamp(180., 580.)))
                .padding([16, 24])
                .center_x(Length::Fill),
        ]
        .height(Length::Fill)
        .into()
    }
    pub(crate) fn view(&self) -> iced::Element<'_, Event> {
        enzui_widgets::app_shell::enz_app_shell(move || {
            let controls = enzui_widgets::window_controls::enz_window_controls(Event::Window(
                enzui_widgets::title_bar_gesture::WindowCommand::Close,
            ))
            .show_minimize(
                true,
                Event::Window(enzui_widgets::title_bar_gesture::WindowCommand::Minimize),
            )
            .show_maximize(
                true,
                Event::Window(enzui_widgets::title_bar_gesture::WindowCommand::ToggleMaximize),
                false,
            )
            .into_element();
            let header: iced::Element<'_, Event> = iced::widget::row![
                enzui_widgets::icon::enz_icon("compass")
                    .size(crate::browser::icon_px(18.0))
                    .tint(self.theme.theme().palette.accent)
                    .into_element(),
                iced::widget::text("enzim Browser").size(ui_px(14.0)),
                iced::widget::Space::new().width(iced::Length::Fill),
                controls
            ]
            .align_y(iced::Alignment::Center)
            .spacing(10)
            .padding([6, 12])
            .into();
            iced::widget::column![
                enzui_widgets::titlebar_drag_region::titlebar_drag_region(header)
                    .on_gesture(Event::Window),
                iced::widget::responsive(move |size| {
                    let page = self.content(size.width);
                    if self.deleting.is_none() && self.renaming.is_none() {
                        return page;
                    }
                    use enzui_widgets::{
                        dialog_actions::dialog_action, task_dialog::enz_task_dialog,
                    };
                    let dialog = if let Some(entry) = &self.deleting {
                        enz_task_dialog(format!(
                            "{} “{}”?",
                            crate::i18n::tr("browser-profile-delete"),
                            entry.name
                        ))
                        .width(420.0)
                        .content(
                            iced::widget::text(crate::i18n::tr("browser-profile-erase"))
                                .size(ui_px(14.0)),
                        )
                        .action(dialog_action(
                            crate::i18n::tr("browser-cancel"),
                            Event::Keep,
                        ))
                        .action(
                            dialog_action(
                                crate::i18n::tr("browser-profile-confirm"),
                                Event::ConfirmDelete,
                            )
                            .kind(enzui_widgets::button::ButtonKind::Destructive),
                        )
                        .into_surface()
                    } else {
                        let name = self.renaming.as_ref().map_or("", |(_, name)| name.as_str());
                        enz_task_dialog(crate::i18n::tr("browser-profile-rename"))
                            .width(420.0)
                            .content(
                                iced::widget::column![
                                    enzui_widgets::text_field::enz_text_field(
                                        crate::i18n::tr("browser-name"),
                                        "",
                                        name,
                                        Event::Rename
                                    )
                                    .on_submit(Event::ApplyRename)
                                    .into_element(),
                                    iced::widget::text(&self.notice).size(ui_px(13.0))
                                ]
                                .spacing(4),
                            )
                            .action(dialog_action(
                                crate::i18n::tr("browser-cancel"),
                                Event::Keep,
                            ))
                            .action(
                                dialog_action(
                                    crate::i18n::tr("browser-profile-save"),
                                    Event::ApplyRename,
                                )
                                .kind(enzui_widgets::button::ButtonKind::Accent),
                            )
                            .into_surface()
                    };
                    let layer = iced::widget::stack![
                        enzui_widgets::keyboard_capture::keyboard_precapture(
                            page,
                            |key, _| !matches!(
                                key,
                                iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                            )
                        ),
                        iced::widget::opaque(
                            iced::widget::container(dialog)
                                .center(iced::Length::Fill)
                                .style(|_| iced::widget::container::Style {
                                    background: Some(iced::Color::from_rgba8(0, 0, 0, 0.35).into()),
                                    ..Default::default()
                                })
                        )
                    ];
                    let deleting = self.deleting.is_some();
                    enzui_widgets::keyboard_capture::keyboard_capture_unscoped(
                        enzui_widgets::keyboard_capture::keyboard_precapture(
                            layer,
                            move |key, _| {
                                deleting
                                    && matches!(
                                        key,
                                        iced::keyboard::Key::Named(
                                            iced::keyboard::key::Named::Enter
                                        )
                                    )
                            },
                        ),
                        |key, _| {
                            matches!(
                                key,
                                iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
                            )
                            .then_some(Event::Keep)
                        },
                    )
                })
            ]
            .height(iced::Length::Fill)
            .into()
        })
        .layout(enzui_widgets::app_shell::ShellLayout::ContentOnly)
        .tokens(
            enzui_widgets::app_shell::ShellTokens::flat_page()
                .radius(self.theme.theme().window_radius)
                .show_close(false),
        )
        .on_window_gesture(Event::Window)
        .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn browser_profiles_lock_refuses_two_owners_and_releases_on_close() {
        let scratch = crate::credentials::tests::Scratch::new();
        let root = scratch
            .path()
            .parent()
            .expect("fixture directory")
            .join("profile");
        let paths = Paths {
            config: root.clone(),
            data: root.clone(),
            cache: root,
        };
        let owner = profile_lock(&paths).expect("first owner");
        assert!(
            profile_lock(&paths).is_err(),
            "two owners cannot write one profile"
        );
        drop(owner);
        drop(profile_lock(&paths).expect("reopened after release"));
    }
    #[test]
    fn browser_profiles_parse_explicit_names_and_preserve_private_forwarding() {
        let args = |values: &[&str]| {
            std::iter::once("enzim-browser".to_owned())
                .chain(values.iter().map(|value| (*value).to_owned()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            parse_request(&args(&["-P"])).expect("chooser"),
            Request::Choose
        );
        assert_eq!(
            parse_request(&args(&["-P", "Business"])).expect("named"),
            Request::Open("Business".into())
        );
        assert_eq!(
            parse_request(&args(&["--profile=Personal"])).expect("named"),
            Request::Open("Personal".into())
        );
        assert!(parse_request(&args(&["--create-profile", "--private-window"])).is_err());
        assert!(
            parse_request(&args(&[
                "--profile",
                "Personal",
                "--create-profile",
                "Business"
            ]))
            .is_err()
        );
        let intents = forwarded(launch_intent(&args(&[
            "--profile",
            "Business",
            "--private-window",
            "--browser",
            "https://example.org/a?one=1&two=2",
        ])));
        assert_eq!(
            intents,
            vec![ForwardedLaunch {
                url: Some("https://example.org/a?one=1&two=2".into()),
                private: true,
                new_window: true,
                web_app: None,
            }]
        );
        assert!(
            forwarded(ApplicationIntent::Open(vec![
                "javascript:alert(1)".into(),
                "file:///etc/passwd".into()
            ]))
            .is_empty()
        );
        assert!(
            forwarded(ApplicationIntent::Open(vec![
                "enzim://launch?url=bad%0Avalue".into()
            ]))
            .is_empty()
        );
    }
    #[test]
    fn browser_profiles_keep_legacy_paths_and_isolate_all_storage_roots() {
        let roots = || {
            (
                PathBuf::from("/fixture/config"),
                PathBuf::from("/fixture/data"),
                PathBuf::from("/fixture/cache"),
            )
        };
        let (a, b, c) = roots();
        let default = Paths::from_roots(a, b, c, "default").expect("default");
        assert_eq!(default.config, Path::new("/fixture/config/enzim-browser"));
        let (a, b, c) = roots();
        let work = Paths::from_roots(a, b, c, "0123456789abcdef0123456789abcdef").expect("work");
        for (left, right) in [
            (&default.config, &work.config),
            (&default.data, &work.data),
            (&default.cache, &work.cache),
        ] {
            assert_ne!(left, right);
            assert!(right.ends_with("profiles/0123456789abcdef0123456789abcdef"));
        }
        for id in [
            "",
            "../default",
            "DEFAULT",
            "/tmp/profile",
            "0123456789abcdef0123456789abcdeg",
        ] {
            let (a, b, c) = roots();
            assert!(Paths::from_roots(a, b, c, id).is_err());
        }
        assert!(!valid_name("Business\nInjected"));
    }
    #[test]
    fn profile_changes_preserve_identity_and_reject_stale_deletion() {
        let scratch = crate::credentials::tests::Scratch::new();
        let path = scratch.path().with_file_name("profiles.json");
        let mut registry = Registry::at(path.clone()).expect("registry");
        let entry = registry.create("Work").expect("create");
        registry.change(&entry, Some("Travel")).expect("rename");
        assert!(registry.change(&entry, None).is_err());
        assert!(registry.change(&Entry::default(), None).is_err());
        let renamed = Registry::at(path)
            .expect("reload")
            .find("Travel")
            .expect("renamed");
        assert_eq!(renamed.id, entry.id);
        registry.change(&renamed, None).expect("delete");
        assert!(registry.find(&entry.id).is_none());
    }

    #[test]
    fn browser_profiles_registry_persists_distinct_names_and_refuses_substitution() {
        let scratch = crate::credentials::tests::Scratch::new();
        let path = scratch.path().with_file_name("profiles.json");
        let mut registry = Registry::at(path.clone()).expect("initial registry");
        let a = registry.create("Personal").expect("personal");
        let b = registry.create("Business").expect("business");
        assert_ne!(a.id, b.id);
        assert!(valid_id(&a.id));
        assert!(registry.create("personal").is_err());
        let reopened = Registry::at(path.clone()).expect("reopen");
        assert_eq!(reopened.find("Business"), Some(b));
        assert_eq!(reopened.find(&a.id), Some(a));
        assert_eq!(reopened.entries.len(), 3);
        std::fs::remove_file(&path).expect("remove fixture metadata");
        std::os::unix::fs::symlink(scratch.path(), &path).expect("substitute link");
        assert!(Registry::at(path).is_err());
    }
}
