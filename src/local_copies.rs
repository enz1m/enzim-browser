//! Private copies of documents another app handed over.
//!
//! The document portal lends such a file only for the current login session,
//! so a tab restored later reads the copy. Each copy has a folder of its own:
//! a page opened from one has no neighbouring files to ask for.

use rustix::fs::{Mode, OFlags};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs::File,
    io::{Error, Read, Result},
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::SystemTime,
};

const LARGEST: u64 = 100 * 1024 * 1024;
pub(crate) const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

static COPY_LOCK: Mutex<()> = Mutex::new(());
static PROTECTED_FOLDERS: LazyLock<Mutex<HashMap<PathBuf, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
pub(crate) struct BatchGuard {
    folders: Vec<PathBuf>,
}

impl Drop for BatchGuard {
    fn drop(&mut self) {
        let mut protected = PROTECTED_FOLDERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for folder in &self.folders {
            if let Some(count) = protected.get_mut(folder) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    protected.remove(folder);
                }
            }
        }
    }
}

pub(crate) fn protect_batch(root: &Path, paths: &[PathBuf]) -> BatchGuard {
    let folders: Vec<PathBuf> = paths.iter().map(|path| folder(root, path)).collect();
    let mut protected = PROTECTED_FOLDERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for dir in &folders {
        *protected.entry(dir.clone()).or_insert(0) += 1;
    }
    BatchGuard { folders }
}

fn add_protected_folders(used: &mut HashSet<PathBuf>) {
    let protected = PROTECTED_FOLDERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    used.extend(protected.keys().cloned());
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum KeepError {
    NoSpace,
    TooLarge,
    Other(String),
}

impl std::fmt::Display for KeepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSpace => f.write_str("No room left for saved local document copies."),
            Self::TooLarge => f.write_str("The document is too large to keep."),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl From<Error> for KeepError {
    fn from(error: Error) -> Self {
        Self::Other(error.to_string())
    }
}

pub(crate) fn root() -> PathBuf {
    #[cfg(test)]
    let data = crate::browser::state_path().with_file_name("data");
    #[cfg(not(test))]
    let data = crate::browser_profile::paths().data.clone();
    // Opened tabs name their files by the resolved path.
    data.canonicalize().unwrap_or(data).join("local-documents")
}

/// Whether `url` names a document that may have a kept copy.
pub(crate) fn may_be_kept(url: &str) -> bool {
    crate::desktop_files::file_path(url).is_some_and(|path| lent(&path) || path.starts_with(root()))
}

/// Whether `path` is a file the document portal lends to this app.
/// Rejects relative paths and any `.` or `..` components.
pub(crate) fn lent(path: &Path) -> bool {
    let mut components = path.components();
    if components.next() != Some(Component::RootDir) {
        return false;
    }
    let mut normal = Vec::new();
    for component in components {
        match component {
            Component::Normal(part) => normal.push(part.to_str()),
            _ => return false,
        }
    }
    matches!(
        normal.as_slice(),
        [Some("run"), Some("flatpak"), Some("doc"), ..]
            | [Some("run"), Some("user"), Some(_), Some("doc"), ..]
    )
}

/// Opens `path` safely without following symlinks or blocking on FIFOs/devices,
/// then verifies via `fstat` on the open descriptor that it is a regular file.
pub(crate) fn open_regular_file(path: &Path) -> Result<File> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(Error::other("Not a regular file."));
    }
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(Error::from)?;
    let file = File::from(fd);
    // The kernel's SMB client fills what a file gained since its folder was
    // listed with zeros, unless its name is looked up after opening it.
    let _ = std::fs::symlink_metadata(path);
    if !file.metadata()?.is_file() {
        return Err(Error::other("Not a regular file."));
    }
    Ok(file)
}

fn normalize_portal_path(path: &Path) -> Cow<'_, Path> {
    let mut components = path.components();
    if components.next() != Some(Component::RootDir) {
        return Cow::Borrowed(path);
    }
    let parts: Vec<_> = components.collect();
    if let [
        Component::Normal(run),
        Component::Normal(user),
        Component::Normal(_uid),
        Component::Normal(doc),
        rest @ ..,
    ] = parts.as_slice()
        && *run == "run"
        && *user == "user"
        && *doc == "doc"
        && !rest.is_empty()
        && rest.iter().all(|c| matches!(c, Component::Normal(_)))
    {
        let mut normalized = PathBuf::from("/run/flatpak/doc");
        for part in rest {
            normalized.push(part.as_os_str());
        }
        return Cow::Owned(normalized);
    }
    Cow::Borrowed(path)
}

fn folder(root: &Path, path: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let normalized = normalize_portal_path(path);
    root.join(format!(
        "{:x}",
        Sha256::digest(normalized.as_os_str().as_bytes())
    ))
}

fn private_dir(path: &Path) -> Result<()> {
    enzui_security::secure_dir::ensure_private_dir(path)
        .map(drop)
        .map_err(|_| Error::other("The document folder is unsafe or unavailable."))
}

fn used_folders<'a>(root: &Path, urls: impl Iterator<Item = &'a str>) -> HashSet<PathBuf> {
    urls.filter_map(crate::desktop_files::file_path)
        .map(|path| match path.parent() {
            Some(parent) if parent.starts_with(root) => parent.to_path_buf(),
            _ => folder(root, &path),
        })
        .collect()
}

fn dir_usage(path: &Path) -> (u64, SystemTime) {
    let mut bytes = 0u64;
    let mut newest = std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    bytes = bytes.saturating_add(meta.len());
                }
                if let Ok(mtime) = meta.modified()
                    && mtime > newest
                {
                    newest = mtime;
                }
            }
        }
    }
    (bytes, newest)
}

/// Copies `path` for later sessions and returns where the copy is, enforcing the
/// total `MAX_TOTAL_BYTES` budget across `root`.
pub(crate) fn keep(
    root: &Path,
    path: &Path,
    active_urls: &[String],
) -> std::result::Result<PathBuf, KeepError> {
    keep_with_budget(root, path, active_urls, MAX_TOTAL_BYTES)
}

pub(crate) fn keep_with_budget(
    root: &Path,
    path: &Path,
    active_urls: &[String],
    max_total_bytes: u64,
) -> std::result::Result<PathBuf, KeepError> {
    let _guard = COPY_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = path
        .file_name()
        .ok_or_else(|| KeepError::Other("No file name.".into()))?;
    let source = open_regular_file(path)?;
    let source_len = source.metadata()?.len();
    if source_len > LARGEST {
        return Err(KeepError::TooLarge);
    }
    if source_len > max_total_bytes {
        return Err(KeepError::NoSpace);
    }

    let target_folder = folder(root, path);
    private_dir(root)?;

    // Account for existing copies and evict oldest unused folders if over budget.
    let mut used = used_folders(root, active_urls.iter().map(String::as_str));
    used.insert(target_folder.clone());
    add_protected_folders(&mut used);
    let mut current_total = 0u64;
    let mut evictable: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path == target_folder {
                continue;
            }
            if entry.file_type().is_ok_and(|k| k.is_dir()) {
                let (bytes, mtime) = dir_usage(&entry_path);
                current_total = current_total.saturating_add(bytes);
                if !used.contains(&entry_path) {
                    evictable.push((entry_path, bytes, mtime));
                }
            }
        }
    }
    if current_total.saturating_add(source_len) > max_total_bytes
        && !crate::browser_profile::session().held()
    {
        evictable.sort_by_key(|(_, _, mtime)| *mtime);
        for (evict_path, bytes, _) in evictable {
            if current_total.saturating_add(source_len) <= max_total_bytes {
                break;
            }
            if std::fs::remove_dir_all(&evict_path).is_ok() {
                current_total = current_total.saturating_sub(bytes);
            }
        }
    }
    if current_total.saturating_add(source_len) > max_total_bytes {
        return Err(KeepError::NoSpace);
    }

    private_dir(&target_folder)?;
    // A name of its own, so that it never matches the document's.
    let partial = root.join(format!(
        "{}.{}.partial",
        target_folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        crate::browser::next_tab_key()
    ));
    let copied: std::result::Result<PathBuf, KeepError> = (|| {
        let mut target = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)?;
        let written = std::io::copy(&mut source.take(LARGEST + 1), &mut target)?;
        if written > LARGEST {
            return Err(KeepError::TooLarge);
        }
        if current_total.saturating_add(written) > max_total_bytes {
            return Err(KeepError::NoSpace);
        }
        target.sync_all()?;
        let kept = target_folder.join(name);
        std::fs::rename(&partial, &kept)?;
        Ok(kept)
    })();
    if copied.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    copied
}

pub(crate) fn find(root: &Path, path: &Path) -> Option<PathBuf> {
    let kept = folder(root, path).join(path.file_name()?);
    kept.is_file().then_some(kept)
}

/// Removes every copy no tab in `urls` shows.
pub(crate) fn prune<'a>(root: &Path, urls: impl Iterator<Item = &'a str>) {
    let _guard = COPY_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut used = used_folders(root, urls);
    add_protected_folders(&mut used);
    for entry in entries.flatten() {
        let path = entry.path();
        if used.contains(&path) {
            continue;
        }
        let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

pub(crate) fn prune_async(root: PathBuf, urls: Vec<String>) {
    let _ = std::thread::Builder::new()
        .name("local-document-prune".into())
        .spawn(move || {
            prune(&root, urls.iter().map(String::as_str));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_files::file_uri;

    fn fixture(name: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("enzim-local-copies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("fixture");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("mode");
        base
    }

    #[test]
    fn only_portal_documents_are_lent() {
        assert!(lent(Path::new("/run/flatpak/doc/a1/guide.pdf")));
        assert!(lent(Path::new("/run/user/1000/doc/a1/guide.pdf")));
        assert!(!lent(Path::new("/home/a/Downloads/guide.pdf")));
        assert!(!lent(Path::new("/run/user/1000/guide.pdf")));
        assert!(!lent(Path::new("/home/run/flatpak/doc/guide.pdf")));
        assert!(!lent(Path::new("/run/flatpak/doc/../../etc/passwd")));
        assert!(!lent(Path::new("/run/user/1000/doc/../guide.pdf")));
        assert!(!lent(Path::new("run/flatpak/doc/a1/guide.pdf")));
        assert_eq!(
            folder(
                Path::new("/tmp/root"),
                Path::new("/run/user/1000/doc/a1/guide.pdf")
            ),
            folder(
                Path::new("/tmp/root"),
                Path::new("/run/flatpak/doc/a1/guide.pdf")
            ),
        );
    }

    #[test]
    fn symlinks_fifos_and_directories_are_refused() {
        let base = fixture("unsafe");
        let root = base.join("kept");
        let real = base.join("real.txt");
        std::fs::write(&real, "secret").expect("real");
        let link = base.join("link.txt");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let dir = base.join("subdir");
        std::fs::create_dir(&dir).expect("dir");
        let fifo = base.join("pipe.txt");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            Mode::from_raw_mode(0o600),
            0,
        )
        .expect("fifo");

        assert!(open_regular_file(&link).is_err());
        assert!(open_regular_file(&dir).is_err());
        assert!(open_regular_file(&fifo).is_err());
        assert!(keep(&root, &link, &[]).is_err());
        assert!(keep(&root, &dir, &[]).is_err());
        assert!(keep(&root, &fifo, &[]).is_err());
        assert!(open_regular_file(&real).is_ok());

        std::fs::remove_dir_all(&base).expect("clean up");
    }

    #[test]
    fn total_budget_evicts_oldest_unused_and_returns_no_space_when_full() {
        let base = fixture("budget");
        let root = base.join("kept");
        let [a, b, c] = ["a.txt", "b.txt", "c.txt"].map(|n| base.join(n));
        std::fs::write(&a, vec![b'a'; 60]).expect("a");
        std::fs::write(&b, vec![b'b'; 60]).expect("b");
        std::fs::write(&c, vec![b'c'; 60]).expect("c");

        let kept_a = keep_with_budget(&root, &a, &[], 120).expect("keep a");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let kept_b = keep_with_budget(&root, &b, &[], 120).expect("keep b");
        assert!(kept_a.exists() && kept_b.exists());

        // `b` is active, `a` is unused: keeping `c` evicts `a` to stay within 120 bytes.
        let active_b = vec![file_uri(&kept_b).expect("uri b")];
        let kept_c = keep_with_budget(&root, &c, &active_b, 120).expect("keep c after evicting a");
        assert!(!kept_a.exists(), "oldest unused copy should be evicted");
        assert!(kept_b.exists(), "active copy must stay");
        assert!(kept_c.exists());

        // Both `b` and `c` are active (120 bytes total): keeping `a` again must return NoSpace.
        let active_both = vec![
            file_uri(&kept_b).expect("uri b"),
            file_uri(&kept_c).expect("uri c"),
        ];
        assert_eq!(
            keep_with_budget(&root, &a, &active_both, 120),
            Err(KeepError::NoSpace)
        );

        std::fs::remove_dir_all(&base).expect("clean up");
    }

    #[test]
    fn a_kept_document_outlives_the_original_without_its_neighbours() {
        let base = fixture("keep");
        let (root, lent) = (base.join("kept"), base.join("lent"));
        std::fs::create_dir(&lent).expect("lent");
        let page = lent.join("page.html");
        std::fs::write(&page, "<title>One</title>").expect("page");
        std::fs::write(lent.join("secret.txt"), "secret").expect("neighbour");

        assert_eq!(find(&root, &page), None);
        let kept = keep(&root, &page, &[]).expect("kept");
        std::fs::write(&page, "<title>Two</title>").expect("page");
        assert_eq!(keep(&root, &page, &[]).expect("kept again"), kept);
        std::fs::remove_dir_all(&lent).expect("grant ends");

        assert_eq!(find(&root, &page), Some(kept.clone()));
        assert_eq!(std::fs::read(&kept).expect("copy"), b"<title>Two</title>");
        let beside = std::fs::read_dir(kept.parent().expect("folder")).expect("folder");
        assert_eq!(beside.count(), 1);
        std::fs::remove_dir_all(&base).expect("clean up");
    }

    #[test]
    fn pruning_keeps_only_documents_open_in_tabs() {
        let base = fixture("prune");
        let root = base.join("kept");
        let paths = ["lent.txt", "restored.txt", "closed.txt"].map(|name| base.join(name));
        let kept = paths.clone().map(|path| {
            std::fs::write(&path, "text").expect("document");
            keep(&root, &path, &[]).expect("kept")
        });
        std::fs::write(root.join("left.partial"), "half").expect("partial");
        let urls = [
            file_uri(&paths[0]).expect("uri"),
            file_uri(&kept[1]).expect("uri"),
            "https://example.org/closed.txt".into(),
        ];
        prune(&root, urls.iter().map(String::as_str));
        assert!(kept[0].exists());
        assert!(kept[1].exists());
        assert!(!kept[2].exists());
        assert!(!root.join("left.partial").exists());
        std::fs::remove_dir_all(&base).expect("clean up");
    }
}
