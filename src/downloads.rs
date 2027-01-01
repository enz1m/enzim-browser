use enzui_core::download::{Download, DownloadId, Phase};
use enzui_webkit::page::{PageEvent, PageRequestId};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The folder the person chose for downloads; `None` for the default.
static FOLDER: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

pub(crate) fn set_folder(folder: Option<PathBuf>) {
    *FOLDER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = folder;
}

/// Where downloads are saved: the folder the person chose, or their
/// desktop's downloads folder.
pub(crate) fn folder() -> PathBuf {
    FOLDER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_else(default_folder)
}

fn default_folder() -> PathBuf {
    if std::env::var_os("ENZIM_QA").is_some() {
        return std::env::var_os("XDG_DATA_HOME")
            .map_or_else(
                || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("work/overnight/qa/data"),
                PathBuf::from,
            )
            .join("enzim-browser/qa-downloads");
    }
    static DEFAULT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DEFAULT
        .get_or_init(|| {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(".config"));
            let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
            download_dir(&home, &dirs)
        })
        .clone()
}

/// The `XDG_DOWNLOAD_DIR` that `user_dirs` (the text of `user-dirs.dirs`)
/// names, or `Downloads` in `home`. A folder set to `home` itself is the
/// specification's way of turning it off.
pub(crate) fn download_dir(home: &std::path::Path, user_dirs: &str) -> PathBuf {
    user_dirs
        .lines()
        .filter_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
        .filter_map(|value| value.trim().strip_prefix('"')?.strip_suffix('"'))
        .filter_map(|value| {
            if let Some(rest) = value.strip_prefix("$HOME") {
                (rest.is_empty() || rest.starts_with('/'))
                    .then(|| home.join(rest.trim_start_matches('/')))
            } else {
                value.starts_with('/').then(|| PathBuf::from(value))
            }
        })
        .next_back()
        .filter(|path| path.as_path() != home && !path.as_os_str().is_empty())
        .unwrap_or_else(|| home.join("Downloads"))
}

/// Where a whole download goes without asking: [`folder`] when files written
/// there last, otherwise the default folder when that does. `None` means only
/// a place the person chooses through the desktop's file chooser lasts.
pub(crate) fn destination() -> Option<PathBuf> {
    let confined = confined();
    first_lasting(folder(), default_folder(), |folder| {
        lasting(folder, confined)
    })
}

/// Whether the browser runs in a Flatpak sandbox.
pub(crate) fn confined() -> bool {
    enzui_core::portal::sandbox::SandboxEvidence::from_host().flatpak_info
}

fn first_lasting(
    chosen: PathBuf,
    default: PathBuf,
    lasting: impl Fn(&std::path::Path) -> bool,
) -> Option<PathBuf> {
    [chosen, default].into_iter().find(|folder| lasting(folder))
}

/// Whether files written in `folder` outlast the browser. Inside a Flatpak
/// sandbox a path outside the granted filesystems is on the sandbox's own
/// tmpfs, which goes when the browser closes.
pub(crate) fn lasting(folder: &std::path::Path, confined: bool) -> bool {
    const TMPFS_MAGIC: i64 = 0x0102_1994;
    if !confined {
        return true;
    }
    folder
        .ancestors()
        .find_map(|at| rustix::fs::statfs(at).ok())
        .is_some_and(|stat| stat.f_type != TMPFS_MAGIC)
}

/// The private folder the engine writes downloads into. A download leaves it
/// for the downloads folder once whole; a PDF shown in a tab never does.
#[cfg(test)]
pub(crate) fn incoming() -> PathBuf {
    crate::browser::state_path().with_file_name("incoming-downloads")
}
#[cfg(not(test))]
pub(crate) fn incoming() -> PathBuf {
    crate::browser_profile::paths()
        .cache
        .join("incoming-downloads")
}

/// Whole downloads of an earlier run that never reached their place.
static UNSAVED: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();

/// Notes which files in the incoming folder an earlier run finished but could
/// not save, before [`prepare_incoming`] empties it. Returns whether this was
/// the first call: a later window shares its downloads with a running one.
pub(crate) fn note_unsaved(archive: &[Archive]) -> bool {
    UNSAVED.set(unsaved(archive, &incoming())).is_ok()
}

fn unsaved(archive: &[Archive], incoming: &std::path::Path) -> Vec<PathBuf> {
    archive
        .iter()
        .filter(|saved| saved.stopped.is_none() && saved.path.parent() == Some(incoming))
        .map(|saved| saved.path.clone())
        .collect()
}

/// Creates the incoming folder for the owner alone. What an earlier run left
/// there is removed once: shown PDFs and downloads cut short, which may be a
/// private window's, are not kept. A listed download that could not be saved
/// may be the only copy, so it stays. While the list is unknown, all do.
pub(crate) fn prepare_incoming(folder: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
    static EMPTIED: std::sync::Once = std::sync::Once::new();
    if let Some(unsaved) = UNSAVED.get() {
        EMPTIED.call_once(|| empty_incoming(folder, unsaved));
    }
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
}

fn empty_incoming(folder: &std::path::Path, keep: &[PathBuf]) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if !keep.contains(&file.path()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// A path in `folder` for `name` that names no file yet.
pub(crate) fn free_path(folder: &std::path::Path, name: &str) -> PathBuf {
    let name = std::path::Path::new(name);
    let stem = name.file_stem().map_or_else(
        || "Download".into(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let extension = name
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    (0..)
        .map(|n| {
            folder.join(if n == 0 {
                format!("{stem}{extension}")
            } else {
                format!("{stem} ({n}){extension}")
            })
        })
        .find(|path| std::fs::symlink_metadata(path).is_err())
        .unwrap_or_else(|| folder.join(name))
}

/// Whether `path` is there, or cannot be checked.
fn may_exist(path: &std::path::Path) -> bool {
    path.try_exists().unwrap_or(true)
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Archive {
    pub(crate) path: PathBuf,
    pub(crate) bytes: u64,
    pub(crate) source: String,
    #[serde(default)]
    pub(crate) date: i64,
    /// Where to fetch a download from that was stopped before it was whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stopped: Option<String>,
    /// The address of the listed stopped download this one is another try of.
    #[serde(skip)]
    pub(crate) retries: Option<String>,
}
impl Archive {
    /// Whether this is a later state of `listed`: another try of it, or the
    /// same file after it was moved.
    pub(crate) fn supersedes(&self, listed: &Self) -> bool {
        let retried = self.retries.is_some() && self.retries == listed.stopped;
        let moved = || {
            self.stopped.is_none()
                && listed.stopped.is_none()
                && self.source == listed.source
                && self.bytes == listed.bytes
                && self.path != listed.path
                && !may_exist(&listed.path)
                && may_exist(&self.path)
        };
        self.date == listed.date && (retried || moved())
    }
}
/// Where a download is kept once it is whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Place {
    /// Where it stays: where the engine wrote it until it is placed.
    #[default]
    Folder,
    /// Into the downloads folder under a free name, once whole.
    ToFolder,
    /// The person is being asked.
    Asking,
    /// Where the person said.
    Chosen(PathBuf),
    /// On its way there.
    Moving,
}
pub(crate) struct Entry {
    pub(crate) place: Place,
    /// A PDF for a tab, kept privately and removed when no tab shows it.
    pub(crate) viewed: bool,
    /// Its PDF was opened in a tab.
    pub(crate) shown: bool,
    /// The person asked to save it, rather than a page to show it.
    pub(crate) requested: bool,
    /// Whether the question of its place was settled, asked or not.
    pub(crate) placed: bool,
    /// The person asked to move a download that is already in its place;
    /// closing the question leaves it there.
    pub(crate) resave: bool,
    pub(crate) model: Download,
    pub(crate) owner: Option<enzui_webkit::web::ViewId>,
    pub(crate) native: Option<PageRequestId>,
    pub(crate) url: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) source: String,
    pub(crate) date: i64,
    pub(crate) error: String,
    pub(crate) pending: bool,
    pub(crate) open_when_finished: bool,
    auto_opened: bool,
    /// It came with the saved list, which the other windows loaded too.
    pub(crate) listed: bool,
    retries: Option<String>,
    pub(crate) control: u64,
    pub(crate) retrying: bool,
    pub(crate) partial: Option<enzui_webkit::page::PartialDownload>,
    pub(crate) response: Option<enzui_webkit::page::DownloadResponse>,
    pub(crate) range_decision: Option<enzui_core::download::RangeDecision>,
    pub(crate) resume_requested: bool,
    pub(crate) assembly: Option<(enzui_webkit::page::PartialDownload, Option<PathBuf>)>,
    inspected: std::cell::RefCell<Option<(PathBuf, bool)>>,
}
/// Whether a saved file can run as a program without a telling extension:
/// an ELF image, a `#!` script or a file with an execute bit.
fn runnable_content(path: &std::path::Path) -> bool {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    if file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    {
        return true;
    }
    let mut magic = [0u8; 4];
    let mut read = 0;
    while read < magic.len() {
        match file.read(&mut magic[read..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => read += n,
        }
    }
    magic[..read].starts_with(b"\x7fELF") || magic[..read].starts_with(b"#!")
}
pub(crate) fn validator(
    response: &enzui_webkit::page::DownloadResponse,
) -> Option<enzui_core::download::Validator> {
    use enzui_core::download::Validator;
    response
        .etag
        .as_deref()
        .and_then(Validator::strong_etag)
        .or_else(|| {
            response
                .modified
                .as_deref()
                .and_then(Validator::last_modified)
        })
}
impl Entry {
    fn archive(&self) -> Option<Archive> {
        let complete = self.model.phase == Phase::Complete;
        let stopped = self.active() || self.owner.is_none();
        if !(complete || stopped && self.network_source()) {
            return None;
        }
        Some(Archive {
            path: if complete {
                self.path.clone()?
            } else {
                self.name.clone().into()
            },
            bytes: self.model.received,
            source: self.source.clone(),
            date: self.date,
            stopped: (!complete).then(|| self.url.clone()),
            retries: self.retries.clone(),
        })
    }
    /// Whether its whole file waits in the `incoming` folder for a place.
    fn unsaved_in(&self, incoming: &std::path::Path) -> bool {
        self.model.phase == Phase::Complete
            && !self.viewed
            && self
                .path
                .as_deref()
                .is_some_and(|path| path.parent() == Some(incoming) && may_exist(path))
    }
    pub(crate) fn can_run_code(&self) -> bool {
        self.runnable_name() || self.runnable_file()
    }
    // A finished file is inspected once per path; the view asks every frame.
    fn runnable_file(&self) -> bool {
        let Some(path) = self
            .path
            .as_ref()
            .filter(|_| self.model.phase == Phase::Complete)
        else {
            return false;
        };
        let mut inspected = self.inspected.borrow_mut();
        match inspected.as_ref() {
            Some((known, runs)) if known == path => *runs,
            _ => {
                let runs = runnable_content(path);
                *inspected = Some((path.clone(), runs));
                runs
            }
        }
    }
    fn runnable_name(&self) -> bool {
        [Some(std::path::Path::new(&self.name)), self.path.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(std::path::Path::extension)
            .any(|ext| {
                [
                    "appimage", "bin", "run", "elf", "out", "desktop", "sh", "bash", "zsh", "fish",
                    "csh", "ksh", "command", "py", "pyw", "pl", "rb", "lua", "js", "mjs", "cjs",
                    "jar", "flatpak", "deb", "rpm", "exe", "msi", "com", "bat", "cmd", "ps1",
                    "vbs", "scr", "hta", "app", "pkg",
                ]
                .iter()
                .any(|suffix| ext.eq_ignore_ascii_case(suffix))
            })
    }

    pub(crate) fn is_pdf(&self) -> bool {
        self.path.as_ref().is_some_and(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        }) || self.name.to_ascii_lowercase().ends_with(".pdf")
    }
    pub(crate) fn network_source(&self) -> bool {
        url::Url::parse(&self.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
    }
    pub(crate) fn active(&self) -> bool {
        !self.model.phase.is_terminal()
    }
}
#[derive(Default)]
pub(crate) struct Store {
    pub(crate) entries: Vec<Entry>,
    next: u64,
    pub(crate) cancel_native: Vec<(enzui_webkit::web::ViewId, PageRequestId)>,
    /// Addresses the person chose to save, until their download starts.
    pub(crate) saving: Vec<String>,
}
impl Store {
    pub(crate) fn ready_to_open(&mut self) -> Vec<u64> {
        self.entries
            .iter_mut()
            .filter_map(|entry| {
                if entry.can_run_code() {
                    entry.open_when_finished = false;
                    return None;
                }
                if entry.model.phase != Phase::Complete
                    || entry.path.is_none()
                    // Not before it is where it stays.
                    || entry.place != Place::Folder
                    || entry.auto_opened
                    || (!entry.open_when_finished && !entry.viewed)
                {
                    return None;
                }
                entry.auto_opened = true;
                entry.open_when_finished = false;
                Some(entry.model.id.0)
            })
            .collect()
    }
    pub(crate) fn from_archive(archive: &[Archive]) -> Self {
        let incoming = incoming();
        let mut store = Self::default();
        let old = archive.len().saturating_sub(100);
        for (index, saved) in archive.iter().enumerate() {
            // A file that never reached its place is only found through the list.
            if index >= old
                || saved.stopped.is_none()
                    && saved.path.parent() == Some(incoming.as_path())
                    && may_exist(&saved.path)
            {
                store.restore(saved);
                if let Some(entry) = store.entries.last_mut() {
                    entry.listed = true;
                }
            }
        }
        store
    }
    /// Takes over the downloads of a window that closes.
    pub(crate) fn adopt(&mut self, downloads: &[Archive]) {
        for saved in downloads {
            self.entries.retain(|entry| {
                !(entry.listed
                    && entry.model.phase == Phase::Cancelled
                    && saved.retries.as_ref() == Some(&entry.url)
                    && saved.date == entry.date
                    || entry.archive().is_some_and(|old| saved.supersedes(&old)))
            });
            let known = saved.stopped.is_none()
                && self.entries.iter().any(|entry| {
                    entry.model.phase == Phase::Complete
                        && (entry.path.as_ref() == Some(&saved.path)
                            || entry.archive().is_some_and(|own| own.supersedes(saved)))
                });
            if !known {
                self.restore(saved);
            }
        }
    }
    /// Sends the whole downloads still in the `incoming` folder to the
    /// downloads folder again.
    pub(crate) fn save_unsaved(&mut self, incoming: &std::path::Path) {
        for entry in &mut self.entries {
            if entry.unsaved_in(incoming) {
                entry.place = Place::ToFolder;
            }
        }
    }
    pub(crate) fn restore(&mut self, saved: &Archive) {
        if let Some(url) = &saved.stopped {
            let mut entry = self.fresh(None, url.clone());
            entry.name = file_name(&saved.path);
            entry.source.clone_from(&saved.source);
            entry.error = "Stopped when the browser closed.".into();
            entry.model.finish(entry.model.attempt, Phase::Cancelled);
            self.entries.push(entry);
            self.trim();
        } else {
            self.completed(saved.path.clone(), saved.bytes, saved.source.clone());
        }
        if let Some(entry) = self.entries.last_mut() {
            entry.date = saved.date;
            entry.retries.clone_from(&saved.retries);
        }
    }
    /// The downloads that closing the window would cut short.
    pub(crate) fn running(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.active() && entry.model.phase != Phase::Paused && !entry.viewed)
            .count()
    }
    pub(crate) fn archive(&self) -> Vec<Archive> {
        self.archive_where(|_| true)
    }
    /// The downloads only this window has.
    pub(crate) fn own_archive(&self) -> Vec<Archive> {
        self.archive_where(|entry| !entry.listed)
    }
    fn archive_where(&self, keep: impl Fn(&Entry) -> bool) -> Vec<Archive> {
        self.entries
            .iter()
            .filter(|e| !e.viewed && keep(e))
            .filter_map(Entry::archive)
            .collect()
    }
    pub(crate) fn completed(&mut self, path: PathBuf, bytes: u64, source: String) {
        let mut entry = self.fresh(None, String::new());
        entry.name = file_name(&path);
        entry.path = Some(path);
        entry.source = source;
        entry.model.progress(entry.model.attempt, bytes);
        entry.model.set_total(entry.model.attempt, Some(bytes));
        entry.model.finish(entry.model.attempt, Phase::Complete);
        entry.auto_opened = true;
        self.entries.push(entry);
        self.trim();
    }
    fn claim_saving(&mut self, url: &str) -> bool {
        let at = self.saving.iter().position(|saving| saving == url);
        at.map(|at| self.saving.remove(at)).is_some()
    }
    fn fresh(&mut self, owner: Option<enzui_webkit::web::ViewId>, url: String) -> Entry {
        self.next = self.next.wrapping_add(1).max(1);
        Entry {
            place: Place::Folder,
            viewed: false,
            shown: false,
            requested: false,
            placed: false,
            resave: false,
            model: Download::queued(DownloadId(self.next)),
            owner,
            native: None,
            source: source_label(&url),
            date: chrono::Utc::now().timestamp(),
            url,
            path: None,
            name: "Download".into(),
            error: String::new(),
            pending: false,
            open_when_finished: false,
            auto_opened: false,
            listed: false,
            retries: None,
            control: 0,
            retrying: false,
            partial: None,
            response: None,
            range_decision: None,
            resume_requested: false,
            assembly: None,
            inspected: std::cell::RefCell::default(),
        }
    }
    /// Settles, once for each download that has a file, whether the person
    /// is asked where it goes. A download that failed is not worth asking
    /// about, and a PDF shown in the browser (`shown_pdfs`) is read, not
    /// kept.
    pub(crate) fn note_places(&mut self, ask: bool, shown_pdfs: bool) {
        for entry in &mut self.entries {
            if entry.placed || entry.owner.is_none() || entry.path.is_none() {
                continue;
            }
            entry.placed = true;
            if !entry.active() && entry.model.phase != Phase::Complete {
                continue;
            }
            if shown_pdfs && entry.is_pdf() && !entry.requested {
                entry.viewed = true;
            } else if ask {
                entry.place = Place::Asking;
            } else {
                entry.place = Place::ToFolder;
            }
        }
    }
    /// Whether a download waits for [`Self::note_places`] to settle its place.
    pub(crate) fn has_unplaced(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| !entry.placed && entry.owner.is_some() && entry.path.is_some())
    }
    /// Takes the shown PDFs no tab shows any more, for their files to be removed.
    pub(crate) fn unviewed(&mut self, showing: impl Fn(&std::path::Path) -> bool) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        self.entries.retain(|entry| {
            let unused = entry.viewed
                && entry.shown
                && entry.path.as_deref().is_some_and(|path| !showing(path));
            if unused {
                gone.extend(entry.path.clone());
            }
            !unused
        });
        gone
    }
    /// Asks again where the whole download `id` goes, when it rests in its
    /// place; returns whether it will be asked about.
    pub(crate) fn ask_again(&mut self, id: u64) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| {
            entry.model.id.0 == id
                && entry.model.phase == Phase::Complete
                && entry.place == Place::Folder
                && entry.path.is_some()
                && !entry.viewed
        }) else {
            return false;
        };
        entry.place = Place::Asking;
        entry.resave = true;
        true
    }
    /// The download the person is asked about next, and the name it has.
    pub(crate) fn next_ask(&self) -> Option<(u64, String)> {
        self.entries
            .iter()
            .find(|entry| entry.place == Place::Asking)
            .map(|entry| (entry.model.id.0, entry.name.clone()))
    }
    /// The whole downloads that have a place to go to, as (id, from, to,
    /// whether a file at `to` is replaced); each is handed out once.
    pub(crate) fn ready_to_move(&mut self) -> Vec<(u64, PathBuf, PathBuf, bool)> {
        self.entries
            .iter_mut()
            .filter_map(|entry| {
                if entry.model.phase != Phase::Complete || entry.pending {
                    return None;
                }
                let from = entry.path.clone()?;
                let moved = match &entry.place {
                    Place::Chosen(to) => (entry.model.id.0, from, to.clone(), true),
                    Place::ToFolder => {
                        let folder = destination().unwrap_or_else(folder);
                        (
                            entry.model.id.0,
                            from,
                            free_path(&folder, &entry.name),
                            false,
                        )
                    }
                    _ => return None,
                };
                entry.place = Place::Moving;
                Some(moved)
            })
            .collect()
    }
    fn trim(&mut self) {
        while self.entries.len() > 200 {
            let incoming = incoming();
            let Some(at) = self
                .entries
                .iter()
                .position(|e| !e.active() && !e.unsaved_in(&incoming))
            else {
                break;
            };
            self.entries.remove(at);
        }
    }
    pub(crate) fn owns_active(&self, owner: enzui_webkit::web::ViewId) -> bool {
        self.entries
            .iter()
            .any(|e| e.owner == Some(owner) && (e.active() || e.partial.is_some()))
    }
    pub(crate) fn accept(&mut self, owner: enzui_webkit::web::ViewId, event: &PageEvent) -> bool {
        match event {
            PageEvent::DownloadRequested { id, url } => {
                if self
                    .entries
                    .iter()
                    .any(|e| e.owner == Some(owner) && e.native == Some(*id))
                {
                    return false;
                }
                let retry = self.entries.iter().position(|e| {
                    e.owner.is_none_or(|known| known == owner)
                        && e.retrying
                        && e.url == url.as_str()
                });
                let mut entry = match retry {
                    Some(at) => Entry {
                        owner: Some(owner),
                        ..self.entries.remove(at)
                    },
                    None => self.fresh(Some(owner), url.as_str().into()),
                };
                if std::mem::take(&mut entry.listed) {
                    // The list the other windows loaded still has it as stopped.
                    entry.retries = Some(entry.url.clone());
                }
                entry.requested |= self.claim_saving(url.as_str());
                entry.native = Some(*id);
                entry.model.phase = Phase::Queued;
                entry.pending = false;
                entry.retrying = false;
                entry.name = url::Url::parse(url.as_str())
                    .ok()
                    .and_then(|u| {
                        u.path_segments()
                            .and_then(|mut parts| parts.next_back())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "Starting download…".into());
                self.entries.push(entry);
                self.trim();
                true
            }
            PageEvent::DownloadStarted { id, url, path, .. } => {
                let existing = self
                    .entries
                    .iter()
                    .position(|e| e.owner == Some(owner) && e.native == Some(*id));
                let mut entry = match existing {
                    Some(at) => {
                        if !self.entries[at].active() {
                            return false;
                        }
                        self.entries.remove(at)
                    }
                    None => self.fresh(Some(owner), url.as_str().into()),
                };
                entry.requested |= self.claim_saving(url.as_str());
                entry.native = Some(*id);
                entry.name = file_name(path);
                entry.path = Some(path.clone());
                entry.model.phase = Phase::Active;
                entry.pending = false;
                entry.retrying = false;
                self.entries.push(entry);
                self.trim();
                existing.is_none()
            }
            PageEvent::DownloadResponse { id, response } => {
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.owner == Some(owner) && e.native == Some(*id) && e.active())
                {
                    e.response = Some(response.clone());
                    if let Some(partial) = e.partial.as_ref().filter(|_| e.resume_requested) {
                        use enzui_core::download::{
                            ContentCoding, RangeDecision, RangeRequestPlan, RangeResponse,
                            Validator,
                        };
                        let validator = partial
                            .response
                            .etag
                            .as_deref()
                            .and_then(Validator::strong_etag)
                            .or_else(|| {
                                partial
                                    .response
                                    .modified
                                    .as_deref()
                                    .and_then(Validator::last_modified)
                            });
                        let response_validator = response
                            .etag
                            .as_deref()
                            .and_then(Validator::parse_etag)
                            .or_else(|| {
                                response
                                    .modified
                                    .as_deref()
                                    .and_then(Validator::last_modified)
                            });
                        let plan = validator
                            .and_then(|v| RangeRequestPlan::conditional(partial.received, v));
                        if let Some(plan) = plan {
                            e.model.set_total(e.model.attempt, partial.response.length);
                            let result = e.model.handle_range_response(
                                e.model.attempt,
                                &plan,
                                &ContentCoding::Identity,
                                &RangeResponse {
                                    status: response.status as u16,
                                    content_range: response.range.as_deref(),
                                    response_validator: response_validator.as_ref(),
                                    content_length: response.length,
                                    content_encoding: response.coding.as_deref(),
                                },
                            );
                            if matches!(result, Some(RangeDecision::RestartWithBody { .. })) {
                                e.partial = None;
                                e.resume_requested = false;
                            } else if !matches!(result, Some(RangeDecision::Resume { .. })) {
                                self.cancel_native.push((owner, *id));
                                e.error="The server could not safely resume this file. Retry to start over.".into();
                                e.model.finish(e.model.attempt, Phase::Failed);
                                e.partial = None;
                                e.resume_requested = false;
                            }
                            e.range_decision = result;
                        } else {
                            self.cancel_native.push((owner, *id));
                            e.error = "The retained download has no valid range identity".into();
                            e.model.finish(e.model.attempt, Phase::Failed);
                            e.partial = None;
                            e.resume_requested = false;
                        }
                    } else if response.status >= 400 || response.status == 206 {
                        self.cancel_native.push((owner, *id));
                        e.error = if response.status == 206 {
                            "This partial response no longer matches a resumable download. Retry to start over.".into()
                        } else {
                            format!("Server returned HTTP {}", response.status)
                        };
                        e.model.finish(e.model.attempt, Phase::Failed);
                    }
                }
                false
            }
            PageEvent::DownloadPaused { id, partial }
            | PageEvent::DownloadInterrupted { id, partial, .. } => {
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.owner == Some(owner) && e.native == Some(*id) && e.active())
                {
                    e.model.progress(e.model.attempt, partial.received);
                    e.model.set_total(e.model.attempt, partial.response.length);
                    if validator(&partial.response).is_none() {
                        e.error="The server did not supply a safe resume validator. Retry to start over.".into();
                        e.model.finish(e.model.attempt, Phase::Failed);
                        e.pending = false;
                        return false;
                    }
                    e.partial = Some(partial.clone());
                    if partial.response.length == Some(partial.received) {
                        e.assembly = Some((partial.clone(), None));
                        e.model.phase = Phase::Active;
                        e.pending = true;
                        return false;
                    }
                    e.pending = false;
                    e.resume_requested = false;
                    if let PageEvent::DownloadInterrupted { message, .. } = event {
                        e.model.finish(e.model.attempt, Phase::Failed);
                        e.error.clone_from(message);
                    } else {
                        e.model.pause();
                    }
                }
                false
            }
            PageEvent::DownloadProgress {
                id,
                received,
                expected,
            } => {
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.owner == Some(owner) && e.native == Some(*id) && e.active())
                {
                    let offset = e
                        .partial
                        .as_ref()
                        .filter(|_| e.resume_requested)
                        .map_or(0, |p| p.received);
                    if offset == 0 {
                        e.model.set_total(e.model.attempt, *expected);
                    }
                    e.model
                        .progress(e.model.attempt, offset.saturating_add(*received));
                }
                false
            }
            PageEvent::DownloadFinished { id, path } => {
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.owner == Some(owner) && e.native == Some(*id) && e.active())
                {
                    e.path = Some(path.clone());
                    if let Some(partial) = e.partial.as_ref().filter(|_| e.resume_requested) {
                        let received = e.model.received.saturating_sub(partial.received);
                        let valid = e
                            .range_decision
                            .as_ref()
                            .and_then(enzui_core::download::RangeDecision::expected_body)
                            .is_some_and(|expected| expected.check(received).is_ok());
                        if valid {
                            e.assembly = Some((partial.clone(), Some(path.clone())));
                            e.pending = true;
                        } else {
                            e.model.finish(e.model.attempt, Phase::Failed);
                            e.error="The resumed response body was incomplete or had an invalid length.".into();
                        }
                        return false;
                    }
                    if e.model.total().is_some_and(|n| e.model.received != n) {
                        e.error =
                            "The server sent an incomplete response body. Retry to start over."
                                .into();
                        e.model.finish(e.model.attempt, Phase::Failed);
                    } else {
                        e.model.finish(e.model.attempt, Phase::Complete);
                    }
                    e.pending = false;
                }
                false
            }
            PageEvent::DownloadFailed {
                id,
                message,
                cancelled,
            } => {
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.owner == Some(owner) && e.native == Some(*id) && e.active())
                {
                    e.error.clone_from(message);
                    e.model.finish(
                        e.model.attempt,
                        if *cancelled {
                            Phase::Cancelled
                        } else {
                            Phase::Failed
                        },
                    );
                    e.pending = false;
                }
                false
            }
            PageEvent::DownloadDeclined { url } => {
                let mut entry = self.fresh(Some(owner), url.as_str().into());
                entry.error =
                    "The page could not start this download. Try again or use another download link."
                        .into();
                entry.model.finish_blocked(entry.model.attempt);
                self.entries.push(entry);
                self.trim();
                true
            }
            _ => false,
        }
    }
}
pub(crate) fn is_event(event: &PageEvent) -> bool {
    matches!(
        event,
        PageEvent::DownloadRequested { .. }
            | PageEvent::DownloadStarted { .. }
            | PageEvent::DownloadResponse { .. }
            | PageEvent::DownloadPaused { .. }
            | PageEvent::DownloadInterrupted { .. }
            | PageEvent::DownloadProgress { .. }
            | PageEvent::DownloadFinished { .. }
            | PageEvent::DownloadFailed { .. }
            | PageEvent::DownloadDeclined { .. }
    )
}
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map_or_else(|| "Download".into(), |n| n.to_string_lossy().into_owned())
}
fn source_label(value: &str) -> String {
    let value = value.strip_prefix("blob:").unwrap_or(value);
    url::Url::parse(value)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| "This browser".into())
}
pub(crate) fn bytes(value: u64) -> String {
    if value < 1024 {
        format!("{value} B")
    } else if value < 1024 * 1024 {
        format!("{:.0} KB", value as f64 / 1024.)
    } else if value < 1024 * 1024 * 1024 {
        format!("{:.1} MB", value as f64 / (1024. * 1024.))
    } else {
        format!("{:.1} GB", value as f64 / (1024. * 1024. * 1024.))
    }
}

pub(crate) fn assemble_download(
    partial: &enzui_webkit::page::PartialDownload,
    path: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, String> {
    use enzui_security::tempstage::{
        TempStage, link_new_by_identity, remove_if_path_names_file, verify_path_names_file,
    };
    use std::io::{Read, Write};
    use std::os::unix::fs::FileExt;
    let mut part = path
        .map(std::fs::File::open)
        .transpose()
        .map_err(|e| e.to_string())?;
    let part_size = part
        .as_ref()
        .map(|f| f.metadata().map(|m| m.len()))
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);
    if let (Some(path), Some(file)) = (path, &part) {
        verify_path_names_file(file, path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("The resumed body is not a regular file".into());
        }
    }
    let finished = partial
        .received
        .checked_add(part_size)
        .ok_or("Download size overflow")?;
    if partial.response.length.is_some_and(|n| n != finished) {
        return Err("The assembled file has an invalid length".into());
    }
    let mut stage = TempStage::create_document(&partial.path).map_err(|e| e.to_string())?;
    let mut offset = 0;
    let mut buffer = vec![0u8; 64 * 1024];
    while offset < partial.received {
        let wanted = (partial.received - offset).min(buffer.len() as u64) as usize;
        let read = partial
            .file()
            .read_at(&mut buffer[..wanted], offset)
            .map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("The retained download prefix is incomplete".into());
        }
        stage
            .file_mut()
            .write_all(&buffer[..read])
            .map_err(|e| e.to_string())?;
        offset += read as u64;
    }
    let copied = if let Some(part) = &mut part {
        std::io::copy(
            &mut std::io::Read::by_ref(part).take(part_size),
            stage.file_mut(),
        )
        .map_err(|e| e.to_string())?
    } else {
        0
    };
    if copied != part_size {
        return Err("The resumed body changed while finishing".into());
    }
    stage.file_mut().sync_all().map_err(|e| e.to_string())?;
    let parent = partial.path.parent().ok_or("No download directory")?;
    let stem = partial
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let ext = partial
        .path
        .extension()
        .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    for attempt in 0..100 {
        let dest = if attempt == 0 {
            partial.path.clone()
        } else {
            parent.join(format!("{stem} ({}){ext}", attempt + 1))
        };
        match link_new_by_identity(stage.file_mut(), &dest) {
            Ok(()) => {
                std::fs::File::open(parent)
                    .and_then(|directory| directory.sync_all())
                    .map_err(|e| e.to_string())?;
                verify_path_names_file(stage.file_mut(), &dest).map_err(|e| e.to_string())?;
                if let (Some(path), Some(part)) = (path, &part) {
                    remove_if_path_names_file(path, part).map_err(|e| e.to_string())?;
                }
                return Ok(dest);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("No free filename for the completed download".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_place_outlasts_a_full_list() {
        let incoming = incoming();
        std::fs::create_dir_all(&incoming).expect("incoming folder");
        let only_copy = incoming.join("only-copy.zip");
        std::fs::write(&only_copy, b"whole").expect("file");
        let mut closing = Store::default();
        closing.completed(only_copy.clone(), 5, "example.com".into());
        for index in 0..250 {
            closing.completed(format!("/downloads/{index}").into(), 5, String::new());
        }
        let mut open = Store::default();
        for _ in 0..2 {
            open.adopt(&closing.own_archive());
        }
        assert_eq!(open.entries.len(), 200);
        let restarted = Store::from_archive(&open.archive());
        assert_eq!(restarted.entries.len(), 101);
        assert_eq!(restarted.entries[0].path, Some(only_copy));
        std::fs::remove_dir_all(&incoming).expect("cleanup");
    }

    #[test]
    fn a_moved_download_keeps_its_new_place_when_either_window_closes() {
        let folder = tempfile::tempdir().expect("folder");
        let (old, new) = (
            folder.path().join("disc.iso"),
            folder.path().join("new.iso"),
        );
        let mut before = Store::default();
        before.completed(old, 5, "example.com".into());
        let mut moved = Store::from_archive(&before.archive());
        moved.entries[0].path = Some(new.clone());
        std::fs::write(&new, b"whole").expect("file");

        let mut open = Store::from_archive(&before.archive());
        open.adopt(&moved.archive());
        moved.adopt(&before.archive());
        for store in [open, moved] {
            let paths: Vec<_> = store.archive().into_iter().map(|d| d.path).collect();
            assert_eq!(paths, std::slice::from_ref(&new));
        }
    }

    #[test]
    fn a_download_cut_short_is_listed_again_and_can_be_retried() {
        let url = enzui_webkit::web::PolicyUrl::new("https://example.com/disc.iso");
        let mut router = enzui_webkit::web::ViewRouter::new();
        let mut before = Store::default();
        let request = |id| PageEvent::DownloadRequested {
            id: PageRequestId::new(id),
            url: url.clone(),
        };
        before.accept(router.create(1), &request(1));
        assert_eq!(before.running(), 1);

        let saved = serde_json::to_string(&before.archive()).expect("archive");
        let mut after = Store::from_archive(&serde_json::from_str::<Vec<_>>(&saved).expect("read"));
        assert_eq!(after.running(), 0);
        assert_eq!(after.entries[0].name, "disc.iso");
        assert_eq!(after.entries[0].model.phase, Phase::Cancelled);
        assert_eq!(after.archive().len(), 1, "still listed the time after");

        after.entries[0].model.retry();
        after.entries[0].retrying = true;
        after.accept(router.create(2), &request(2));
        assert_eq!(after.entries.len(), 1);
        assert_eq!(after.running(), 1);
    }

    #[test]
    fn a_whole_download_that_could_not_be_saved_outlives_a_restart() {
        let incoming = std::env::temp_dir().join(format!("enzim-unsaved-{}", std::process::id()));
        std::fs::create_dir_all(&incoming).expect("folder");
        let whole = incoming.join("whole.zip");
        std::fs::write(&whole, b"whole").expect("whole");
        std::fs::write(incoming.join("cut.zip"), b"cu").expect("cut short");
        let mut before = Store::default();
        before.completed(whole.clone(), 5, "example.com".into());
        before.completed("/downloads/saved.zip".into(), 5, "example.com".into());
        let archive = before.archive();

        empty_incoming(&incoming, &unsaved(&archive, &incoming));
        assert!(whole.is_file());
        assert!(!incoming.join("cut.zip").exists());

        let mut after = Store::from_archive(&archive);
        after.save_unsaved(&incoming);
        let moves = after.ready_to_move();
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].1, whole);
        std::fs::remove_dir_all(&incoming).expect("cleanup");
    }

    #[test]
    fn downloads_match_native_identity_with_owner_and_terminal_progress_cannot_reopen_files() {
        let mut store = Store::default();
        let id = PageRequestId::new(7);
        let mut router = enzui_webkit::web::ViewRouter::new();
        let first = router.create(11);
        let second = router.recreate(11);
        let request = PageEvent::DownloadRequested {
            id,
            url: enzui_webkit::web::PolicyUrl::new("https://example.com/file.pdf"),
        };
        assert!(store.accept(first, &request));
        assert!(store.accept(second, &request));
        assert_eq!(store.entries.len(), 2);
        store.accept(
            first,
            &PageEvent::DownloadStarted {
                id,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/file.pdf"),
                suggested_name: "file.pdf".into(),
                path: "/tmp/file.pdf".into(),
            },
        );
        store.accept(
            first,
            &PageEvent::DownloadProgress {
                id,
                received: 512,
                expected: Some(1024),
            },
        );
        assert_eq!(store.entries[1].model.percent(), Some(50));
        assert_eq!(store.entries[0].model.received, 0);
        store.accept(
            first,
            &PageEvent::DownloadFailed {
                id,
                message: "Cancelled".into(),
                cancelled: true,
            },
        );
        store.accept(
            first,
            &PageEvent::DownloadProgress {
                id,
                received: 1024,
                expected: Some(1024),
            },
        );
        store.accept(
            first,
            &PageEvent::DownloadStarted {
                id,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/file.pdf"),
                suggested_name: "late.pdf".into(),
                path: "/tmp/late.pdf".into(),
            },
        );
        assert_eq!(store.entries[1].model.phase, Phase::Cancelled);
        assert_eq!(store.entries[1].model.received, 512);
        assert!(store.owns_active(second));
        assert!(!store.owns_active(first));
        store.accept(
            second,
            &PageEvent::DownloadStarted {
                id,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/file.pdf"),
                suggested_name: "file.pdf".into(),
                path: "/tmp/other.pdf".into(),
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadProgress {
                id,
                received: 1536,
                expected: None,
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadFinished {
                id,
                path: "/tmp/other.pdf".into(),
            },
        );
        let denied = PageRequestId::new(8);
        store.accept(
            second,
            &PageEvent::DownloadRequested {
                id: denied,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/denied"),
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadResponse {
                id: denied,
                response: enzui_webkit::page::DownloadResponse {
                    url: enzui_webkit::web::PolicyUrl::new("https://example.com/denied"),
                    status: 403,
                    length: Some(99),
                    ranges: false,
                    etag: None,
                    modified: None,
                    range: None,
                    coding: None,
                },
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadStarted {
                id: denied,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/denied"),
                suggested_name: "error.html".into(),
                path: "/tmp/error.html".into(),
            },
        );
        assert_eq!(store.entries.last().unwrap().model.phase, Phase::Failed);
        assert_eq!(store.cancel_native, [(second, denied)]);
        let short = PageRequestId::new(9);
        store.accept(
            second,
            &PageEvent::DownloadRequested {
                id: short,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/short"),
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadProgress {
                id: short,
                received: 50,
                expected: Some(100),
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadFinished {
                id: short,
                path: "/tmp/short".into(),
            },
        );
        assert_eq!(store.entries.last().unwrap().model.phase, Phase::Failed);
        assert_eq!(store.entries.last().unwrap().model.received, 50);
        let stale = PageRequestId::new(10);
        store.accept(
            second,
            &PageEvent::DownloadRequested {
                id: stale,
                url: enzui_webkit::web::PolicyUrl::new("https://example.com/late-range"),
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadResponse {
                id: stale,
                response: enzui_webkit::page::DownloadResponse {
                    url: enzui_webkit::web::PolicyUrl::new("https://example.com/late-range"),
                    status: 206,
                    length: Some(50),
                    ranges: true,
                    etag: Some("\"v1\"".into()),
                    modified: None,
                    range: Some("bytes 50-99/100".into()),
                    coding: None,
                },
            },
        );
        store.accept(
            second,
            &PageEvent::DownloadFinished {
                id: stale,
                path: "/tmp/late-range".into(),
            },
        );
        assert_eq!(store.entries.last().unwrap().model.phase, Phase::Failed);
        let restored = Store::from_archive(&store.archive());
        assert_eq!(restored.entries.len(), 1);
        assert_eq!(restored.entries[0].model.received, 1536);
        assert_eq!(restored.entries[0].model.phase, Phase::Complete);
    }
}

#[cfg(test)]
mod opening_tests {
    use super::*;
    #[test]
    fn executable_downloads_stay_closed_even_if_opening_was_queued() {
        let mut store = Store::default();
        for name in [
            "setup.sh",
            "Launcher.DESKTOP",
            "Demo.AppImage",
            "install.run",
            "setup.py",
        ] {
            store.completed(PathBuf::from(name), 12, "example.test".into());
        }
        store.completed(PathBuf::from("setup.sh.txt"), 12, "example.test".into());

        let (ordinary, executable) = store.entries.split_last_mut().expect("downloads");
        assert!(!ordinary.can_run_code());
        ordinary.open_when_finished = true;
        ordinary.auto_opened = false;
        let ordinary_id = ordinary.model.id.0;
        for entry in executable {
            assert!(entry.can_run_code(), "{}", entry.name);
            entry.open_when_finished = true;
            entry.auto_opened = false;
        }
        assert_eq!(store.ready_to_open(), vec![ordinary_id]);
        assert!(store.entries.iter().all(|entry| !entry.open_when_finished));

        let restored = Store::from_archive(&store.archive());
        assert_eq!(
            restored
                .entries
                .iter()
                .filter(|entry| entry.can_run_code())
                .count(),
            5
        );
    }

    #[test]
    fn extensionless_programs_are_recognised_by_content_or_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("enzim-runnable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8], mode: u32| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let mut store = Store::default();
        for (path, runs) in [
            (write("tool", b"\x7fELF\x02\x01\x01", 0o644), true),
            (write("install", b"#!/bin/sh\necho hi\n", 0o644), true),
            (write("launcher", b"plain bytes", 0o755), true),
            (write("notes", b"#  heading\n", 0o644), false),
            (write("empty", b"", 0o644), false),
        ] {
            store.completed(path, 12, "example.test".into());
            assert_eq!(store.entries.last().unwrap().can_run_code(), runs);
        }

        let mut active = store.fresh(None, "https://example.test/tool".into());
        active.name = "tool".into();
        active.path = Some(dir.join("tool"));
        active.open_when_finished = true;
        assert!(!active.can_run_code(), "partial bytes are not judged");
        active.model.finish(active.model.attempt, Phase::Complete);
        active.place = Place::Folder;
        store.entries.push(active);
        assert!(store.ready_to_open().is_empty());
        assert!(store.entries.last().unwrap().can_run_code());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_sandbox_tmpfs_folder_does_not_last_and_the_default_takes_its_place() {
        let kept = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(lasting(kept, true));
        assert!(
            lasting(Path::new("/dev/shm/enzim-browser-missing/Downloads"), false),
            "outside a sandbox any folder is trusted"
        );
        if rustix::fs::statfs("/dev/shm").is_ok_and(|stat| stat.f_type == 0x0102_1994) {
            assert!(!lasting(
                Path::new("/dev/shm/enzim-browser-missing/Downloads"),
                true
            ));
        }
        let gone = |folder: &Path| !folder.starts_with("/tmpfs");
        assert_eq!(
            first_lasting("/tmpfs/Downloads".into(), "/home/me/Downloads".into(), gone),
            Some("/home/me/Downloads".into())
        );
        assert_eq!(
            first_lasting("/home/me/Chosen".into(), "/home/me/Downloads".into(), gone),
            Some("/home/me/Chosen".into())
        );
        assert_eq!(
            first_lasting("/tmpfs/Chosen".into(), "/tmpfs/Downloads".into(), gone),
            None
        );
    }
}
