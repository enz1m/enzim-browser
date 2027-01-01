use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use crate::browser::Saved;
use tokio::sync::watch;

pub(crate) struct Session {
    /// The file holds data nobody could read or move; it is never written.
    held: AtomicBool,
    /// An unreadable file was moved aside, so the profile is not a new one.
    moved_aside: AtomicBool,
    /// What was read from disk, until this process saves: each restored
    /// window asks for it.
    decoded: Mutex<Option<Arc<Saved>>>,
    writer: Mutex<Option<Writer>>,
    errors: watch::Sender<Option<String>>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            held: AtomicBool::new(false),
            moved_aside: AtomicBool::new(false),
            decoded: Mutex::default(),
            writer: Mutex::default(),
            errors: watch::Sender::new(None),
        }
    }
}

/// What a profile's session file had to say.
#[derive(Default)]
pub(crate) struct Loaded {
    pub(crate) saved: Option<Saved>,
    /// The profile was used before, readable or not.
    pub(crate) existed: bool,
    /// What the person has to know about a file that could not be read.
    pub(crate) notice: Option<String>,
    /// The file could not be read and is still there.
    pub(crate) unknown: bool,
}

impl Loaded {
    fn known(saved: Option<Saved>) -> Self {
        Self {
            saved,
            existed: true,
            ..Self::default()
        }
    }

    fn unknown(notice: Option<String>) -> Self {
        Self {
            existed: true,
            notice,
            unknown: true,
            ..Self::default()
        }
    }
}

impl Session {
    /// The latest session, pending or on disk. A file that cannot be read is
    /// moved aside before anything may replace it, together with the files in
    /// `listed` folders that only it knows about. `owner` says whether this
    /// process holds the profile; another one leaves everything alone.
    pub(crate) fn load(&self, path: &Path, listed: &[PathBuf], owner: bool) -> Loaded {
        let error = match self.read(path) {
            Ok(Some(saved)) => return Loaded::known(Some(saved)),
            Ok(None) => {
                return Loaded {
                    existed: self.moved_aside.load(Ordering::Relaxed),
                    ..Loaded::default()
                };
            }
            Err(error) => error,
        };
        eprintln!("Browser session could not be read: {error}");
        if !owner || self.held.load(Ordering::Relaxed) {
            self.held.store(true, Ordering::Relaxed);
            return Loaded::unknown(None);
        }
        match move_aside(path, listed) {
            Ok(kept) => {
                self.moved_aside.store(true, Ordering::Relaxed);
                Loaded {
                    notice: Some(format!(
                        "Your saved tabs, bookmarks and settings could not be read, so the \
                         Browser started without them. The old file was kept as {}.",
                        kept.display()
                    )),
                    ..Loaded::known(None)
                }
            }
            Err(error) => {
                eprintln!("Browser session could not be moved aside: {error}");
                self.held.store(true, Ordering::Relaxed);
                Loaded::unknown(Some(format!(
                    "Your saved tabs, bookmarks and settings could not be read. To protect \
                     them, nothing new is saved. Check the file {} and start the Browser again.",
                    path.display()
                )))
            }
        }
    }

    /// The latest session for a private window, which changes nothing.
    pub(crate) fn peek(&self, path: &Path) -> Loaded {
        match self.read(path) {
            Ok(saved) => Loaded {
                existed: saved.is_some() || self.moved_aside.load(Ordering::Relaxed),
                saved,
                ..Loaded::default()
            },
            Err(_) => Loaded::unknown(None),
        }
    }

    fn read(&self, path: &Path) -> Result<Option<Saved>, String> {
        let known = self.latest().or_else(|| lock(&self.decoded).clone());
        if let Some(known) = known {
            return Ok(Some(known.as_ref().clone()));
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let saved: Saved =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                *lock(&self.decoded) = Some(Arc::new(saved.clone()));
                Ok(Some(saved))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Whether the session is unreadable and still in its place, so that
    /// nobody knows which files it needs.
    pub(crate) fn held(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    pub(crate) fn save(&self, path: &Path, snapshot: Saved) -> io::Result<()> {
        if self.held.load(Ordering::Relaxed) {
            return Ok(());
        }
        *lock(&self.decoded) = None;
        let mut writer = lock(&self.writer);
        if writer.is_none() {
            let path = path.to_owned();
            let errors = self.errors.clone();
            *writer = Some(Writer::spawn(move |snapshot| {
                let result = publish(&path, snapshot);
                if let Err(error) = &result {
                    eprintln!("Browser session: {error}");
                    errors.send_replace(Some(error.to_string()));
                }
                result.is_ok()
            })?);
        }
        let Some(active) = writer.as_ref() else {
            unreachable!("session writer was initialized");
        };
        if active.submit(snapshot) {
            Ok(())
        } else {
            *writer = None;
            Err(io::Error::other("Session writer stopped"))
        }
    }

    pub(crate) fn latest(&self) -> Option<Arc<Saved>> {
        let writer = lock(&self.writer);
        let writer = writer.as_ref()?;
        lock(&writer.mailbox).latest.clone()
    }

    // Called after the event loop returns, when there are no more save producers.
    pub(crate) fn finish(&self) {
        let writer = lock(&self.writer).take();
        drop(writer);
    }

    fn errors(&self) -> watch::Receiver<Option<String>> {
        let mut receiver = self.errors.subscribe();
        receiver.mark_changed();
        receiver
    }
}

#[derive(Default)]
struct Mailbox {
    /// The snapshot being written, or the last one that could not be.
    latest: Option<Arc<Saved>>,
    pending: bool,
}

struct Writer {
    mailbox: Arc<Mutex<Mailbox>>,
    wake: Option<mpsc::SyncSender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Writer {
    fn spawn(mut write: impl FnMut(&Saved) -> bool + Send + 'static) -> io::Result<Self> {
        let (wake, ready) = mpsc::sync_channel(1);
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let worker_mailbox = Arc::clone(&mailbox);
        let worker = thread::Builder::new()
            .name("browser-session-save".into())
            .spawn(move || {
                while ready.recv().is_ok() {
                    let snapshot = {
                        let mut mailbox = lock(&worker_mailbox);
                        if !std::mem::take(&mut mailbox.pending) {
                            continue;
                        }
                        mailbox.latest.clone()
                    };
                    if let Some(snapshot) = snapshot {
                        let written = write(&snapshot);
                        let mut mailbox = lock(&worker_mailbox);
                        if written && !mailbox.pending {
                            mailbox.latest = None;
                        }
                    }
                }
            })?;
        Ok(Self {
            mailbox,
            wake: Some(wake),
            worker: Some(worker),
        })
    }

    fn submit(&self, snapshot: Saved) -> bool {
        let Some(wake) = &self.wake else {
            return false;
        };
        let old = {
            let mut mailbox = lock(&self.mailbox);
            mailbox.pending = true;
            mailbox.latest.replace(Arc::new(snapshot))
        };
        drop(old);
        !matches!(wake.try_send(()), Err(mpsc::TrySendError::Disconnected(())))
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.wake.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Renames the session and the `listed` folders, or none of them. A later
/// start with a new session would remove what is in the folders as unlisted.
fn move_aside(path: &Path, listed: &[PathBuf]) -> io::Result<PathBuf> {
    use rustix::fs::{CWD, RenameFlags};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let now = now.as_millis();
    let rename = |from: &Path, to: &Path| {
        rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)
    };
    let mut moved = Vec::new();
    let result = (|| {
        for folder in listed {
            let mut kept = folder.clone().into_os_string();
            kept.push(format!("-unreadable-{now}"));
            let kept = PathBuf::from(kept);
            match rename(folder, &kept) {
                Ok(()) => moved.push((folder, kept)),
                Err(rustix::io::Errno::NOENT) => {}
                Err(error) => return Err(error),
            }
        }
        let kept = path.with_file_name(format!("session-unreadable-{now}.json"));
        rename(path, &kept)?;
        Ok(kept)
    })();
    if result.is_err() {
        for (folder, kept) in moved {
            let _ = rename(&kept, folder);
        }
    }
    Ok(result?)
}

pub(super) fn publish(path: &Path, snapshot: &Saved) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("The session path has no parent."))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(parent)?;
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    let bytes = serde_json::to_vec_pretty(snapshot)?;
    enzui_core::atomic_state::save_atomic_raw(path, &bytes)
}

/// Removes staged session writes that a crashed instance left beside the
/// session file: `session.json.tmp-<pid>-<seq>-<nanos>` from the atomic
/// writer and `session.<pid>.tmp` from older versions. Call only while holding
/// the profile lock, so no other instance can be writing them. Returns how many
/// were removed.
pub(crate) fn remove_stale_stages(dir: &Path) -> usize {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let uid = rustix::process::getuid().as_raw();
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !stale_stage_name(name) {
            continue;
        }
        let Ok(metadata) = entry.path().symlink_metadata() else {
            continue;
        };
        if metadata.file_type().is_file()
            && metadata.uid() == uid
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn stale_stage_name(name: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if let Some(rest) = name.strip_prefix("session.json.tmp-") {
        let parts: Vec<&str> = rest.split('-').collect();
        return parts.len() == 3 && parts.iter().all(|part| digits(part));
    }
    name.strip_prefix("session.")
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .is_some_and(digits)
}

pub(crate) fn watch_errors() -> impl iced::futures::Stream<Item = String> {
    let receiver = crate::browser_profile::session().errors();
    iced::futures::stream::unfold(receiver, |mut receiver| async move {
        loop {
            receiver.changed().await.ok()?;
            let error = receiver.borrow_and_update().clone();
            if let Some(error) = error {
                return Some((error, receiver));
            }
        }
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn session_writer_coalesces_in_order_and_drains_on_shutdown() {
        let (started, saved) = mpsc::channel();
        let (release, stalled) = mpsc::channel();
        let writer = Writer::spawn(move |snapshot| {
            started.send(snapshot.active).expect("save observer");
            if snapshot.active == 1 {
                stalled
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release first write");
            }
            true
        })
        .expect("start session writer");
        let session = Session {
            writer: Mutex::new(Some(writer)),
            ..Session::default()
        };
        let path = Path::new("session.json");
        let snapshot = |active| Saved {
            active,
            ..Saved::default()
        };
        session
            .save(path, snapshot(1))
            .expect("submit first session");
        assert_eq!(
            saved
                .recv_timeout(Duration::from_secs(5))
                .expect("first write"),
            1
        );
        session
            .save(path, snapshot(2))
            .expect("submit second session");
        session
            .save(path, snapshot(3))
            .expect("submit latest session");
        let latest = session.latest().map(|value| value.active);
        release.send(()).expect("release writer");
        assert_eq!(latest, Some(3));
        session.finish();
        assert_eq!(saved.try_iter().collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn session_writer_publishes_last_snapshot_before_returning() {
        use std::os::unix::fs::PermissionsExt;

        let path = std::env::temp_dir().join(format!(
            "session-save-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos(),
        ));
        std::fs::create_dir(&path).expect("create isolated session directory");
        let file = path.join("session.json");
        let session = Session::default();
        for active in 1..=4 {
            session
                .save(
                    &file,
                    Saved {
                        active,
                        ..Saved::default()
                    },
                )
                .expect("submit session");
        }
        session.finish();

        let payload = std::fs::read(&file).expect("read committed session");
        let saved: Saved = serde_json::from_slice(&payload).expect("valid session");
        assert_eq!(saved.active, 4);
        let mode = std::fs::metadata(&file)
            .expect("session file mode")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_file(file).expect("remove session fixture");
        std::fs::remove_dir(path).expect("remove the session directory");
    }

    #[test]
    fn an_unreadable_session_is_kept_with_its_files_and_told_once() {
        let dir = std::env::temp_dir().join(format!("session-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).expect("create isolated session directory");
        let file = dir.join("session.json");
        let damaged = br#"{"bookmarks": 7}"#;
        std::fs::write(&file, damaged).expect("write fixture");
        let listed = [dir.join("incoming"), dir.join("absent")];
        std::fs::create_dir(&listed[0]).expect("folder");
        std::fs::write(listed[0].join("only-copy.zip"), b"whole").expect("write fixture");
        let session = Session::default();
        assert!(session.peek(&file).unknown && file.exists() && listed[0].exists());
        let first = session.load(&file, &listed, true);
        assert!(first.saved.is_none() && first.existed && first.notice.is_some());
        assert!(!listed[0].exists());
        let second = session.load(&file, &listed, true);
        assert!(second.existed && second.notice.is_none());
        session.save(&file, Saved::default()).expect("save");
        session.finish();
        let mut kept: Vec<_> = std::fs::read_dir(&dir)
            .expect("session directory")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| *path != file)
            .collect();
        kept.sort();
        assert_eq!(kept.len(), 2);
        let copy = std::fs::read(kept[0].join("only-copy.zip")).expect("kept download");
        assert_eq!(copy, b"whole");
        assert_eq!(std::fs::read(&kept[1]).expect("kept session"), damaged);
        std::fs::remove_dir_all(dir).expect("remove the session directory");
    }

    #[test]
    fn a_session_that_could_not_be_written_is_still_the_latest() {
        let dir = std::env::temp_dir().join(format!("session-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).expect("create isolated session directory");
        let file = dir.join("config").join("session.json");
        std::fs::write(dir.join("config"), b"in the way").expect("block the folder");
        let session = Session::default();
        let mut errors = session.errors();
        errors.borrow_and_update();
        let snapshot = Saved {
            active: 7,
            ..Saved::default()
        };
        session.save(&file, snapshot.clone()).expect("submit");
        while !errors.has_changed().expect("writer") {
            thread::yield_now();
        }
        let loaded = session.load(&file, &[], true).saved.expect("latest");
        assert_eq!(loaded.active, 7);
        std::fs::remove_file(dir.join("config")).expect("make room");
        session.save(&file, snapshot).expect("submit again");
        session.finish();
        assert!(file.is_file());
        std::fs::remove_dir_all(dir).expect("remove the session directory");
    }

    #[test]
    fn stale_session_stages_are_removed_and_nothing_else() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!(
            "session-stages-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos(),
        ));
        std::fs::create_dir(&dir).expect("create isolated session directory");
        let stale = [
            "session.json.tmp-4242-3-1764720000000000000",
            "session.4242.tmp",
        ];
        let kept = [
            "session.json",
            "session.json.tmp-4242-3",
            "session.json.tmp-abc-1-2",
            "session.json.lock",
            "session.x.tmp",
            "bookmarks.json.tmp-4242-3-17",
            "other.4242.tmp",
        ];
        for name in stale.iter().chain(&kept) {
            std::fs::write(dir.join(name), b"{}").expect("write fixture");
        }
        let outside = dir.join("outside");
        std::fs::write(&outside, b"keep").expect("write link target");
        symlink(&outside, dir.join("session.json.tmp-1-2-3")).expect("link fixture");
        assert_eq!(remove_stale_stages(&dir), 2);
        for name in stale {
            assert!(!dir.join(name).exists(), "{name}");
        }
        for name in kept {
            assert!(dir.join(name).exists(), "{name}");
        }
        assert!(
            dir.join("session.json.tmp-1-2-3")
                .symlink_metadata()
                .is_ok()
        );
        assert_eq!(std::fs::read(&outside).expect("link target"), b"keep");
        for name in kept.iter().chain(&["outside", "session.json.tmp-1-2-3"]) {
            std::fs::remove_file(dir.join(name)).expect("remove fixture");
        }
        std::fs::remove_dir(dir).expect("remove the session directory");
    }
}
