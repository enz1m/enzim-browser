//! The only wire format shared by Passwords and the default Browser profile.
use enzui_core::state_authority::{StateAuthority, StateIdentity};
use oo7::{
    Secret,
    dbus::{Collection, Service},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
const LABEL: &str = "enzim · shared website logins";
const LIMIT: usize = 512 * 1024;
const UNAVAILABLE: &str = "Shared logins need an unlocked oo7 Login collection and encrypted access. No fallback was used.";
const INVALID: &str = "Unexpected website-login document. No automatic repair was attempted.";
pub(crate) const STALE: &str = "Shared logins changed. Reopen Passwords before continuing.";
const BUSY: &str = "Shared logins are busy or unavailable. Reopen to verify the saved version.";
pub(crate) type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub(crate) struct Login {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) origin: String,
    pub(crate) username: String,
    pub(crate) password: String,
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| BUSY)?;
    Ok(bytes)
}
impl Login {
    pub(crate) fn check(&self) -> Result<()> {
        let plain = |s: &str, max| {
            s.len()<=max&&!s.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}'))
        };
        if self.id.len() != 32
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return Err(INVALID);
        }
        if self.title.trim().is_empty()
            || !plain(&self.title, 96)
            || !plain(&self.username, 160)
            || self.password.is_empty()
            || self.password.len() > 4096
            || self.password.chars().any(char::is_control)
        {
            return Err(
                "Use a website title, account and single-line password (title 96 bytes, account 160, password 4096).",
            );
        }
        let u = url::Url::parse(&self.origin).map_err(|_| INVALID)?;
        if self.origin.len() > 1024
            || u.scheme() != "https"
            || u.host_str().is_none()
            || u.origin().ascii_serialization() != self.origin
        {
            return Err("Shared logins require an exact HTTPS origin.");
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    version: u8,
    rows: Vec<Login>,
}
impl Book {
    fn decode(input: Option<&[u8]>) -> Result<Self> {
        let Some(data) = input else {
            return Ok(Self {
                version: 1,
                rows: vec![],
            });
        };
        if data.len() > LIMIT {
            return Err(INVALID);
        }
        let book: Self = serde_json::from_slice(data).map_err(|_| INVALID)?;
        book.validate()?;
        Ok(book)
    }
    fn validate(&self) -> Result<()> {
        if self.version != 1 || self.rows.len() > 500 {
            return Err(INVALID);
        }
        for (i, r) in self.rows.iter().enumerate() {
            r.check()?;
            if self.rows[..i]
                .iter()
                .any(|q| q.id == r.id || (q.origin == r.origin && q.username == r.username))
            {
                return Err(
                    "The same website and account already exist in Passwords. Edit that login instead.",
                );
            }
        }
        Ok(())
    }
    fn apply(&mut self, change: Change) -> Result<Zeroizing<Vec<u8>>> {
        match change {
            Change::Read => return Err(INVALID),
            Change::Remove(id) => {
                let i = self.rows.iter().position(|r| r.id == id).ok_or(STALE)?;
                self.rows.remove(i);
            }
            Change::Write(mut row) => {
                let index = if row.id.is_empty() {
                    None
                } else {
                    Some(self.rows.iter().position(|r| r.id == row.id).ok_or(STALE)?)
                };
                // Rotate the reference on every edit. An old editor can never recreate a deleted login.
                row.id = data_encoding::HEXLOWER.encode(&random::<16>()?);
                if let Some(i) = index {
                    self.rows[i] = row
                } else {
                    self.rows.push(row)
                }
            }
        }
        self.validate()?;
        let bytes = Zeroizing::new(serde_json::to_vec(self).map_err(|_| INVALID)?);
        if bytes.len() > LIMIT {
            return Err("Shared website logins exceed 512 KiB.");
        }
        Ok(bytes)
    }
}
pub(crate) enum Change {
    Read,
    Write(Login),
    Remove(String),
}
pub(crate) struct Snapshot {
    pub(crate) rows: Vec<Login>,
    pub(crate) version: StateIdentity,
}
#[derive(Clone)]
pub(crate) struct Scope {
    root: PathBuf,
    profile: String,
    #[cfg(test)]
    fixture: Option<std::sync::Arc<Fixture>>,
}
#[cfg(test)]
struct Fixture {
    _dir: tempfile::TempDir,
    secret: Secret,
}
fn base(name: &str, suffix: &str) -> Option<PathBuf> {
    let path = match std::env::var_os(name) {
        Some(s) if !s.is_empty() => PathBuf::from(s),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(suffix),
    };
    path.is_absolute().then_some(path)
}
fn os(id: &str) -> bool {
    id.lines()
        .any(|s| matches!(s.trim(), "ID=enzimos" | "ID=\"enzimos\"" | "ID='enzimos'"))
}
impl Scope {
    fn at(data: &Path, config: &Path) -> Self {
        let mut h = Sha256::new();
        h.update(b"org.enzimos.WebLogins.v1\0default\0");
        h.update(data.as_os_str().as_encoded_bytes());
        h.update([0]);
        h.update(config.as_os_str().as_encoded_bytes());
        let profile = data_encoding::HEXLOWER.encode(&h.finalize());
        Self {
            root: data.join("org.enzimos.WebLogins").join(&profile),
            profile,
            #[cfg(test)]
            fixture: None,
        }
    }
    fn sandbox(host: &str, runtime: &Path) -> Option<Self> {
        if !os(host) || !runtime.is_absolute() {
            return None;
        }
        // Flatpak gives each app different data and configuration roots.
        let root = runtime.join("enzimos-web-logins");
        Some(Self::at(&root, &root))
    }
    pub(crate) fn current() -> Option<Self> {
        if Path::new("/.flatpak-info").exists() {
            return Self::sandbox(
                &fs::read_to_string("/run/host/os-release").ok()?,
                Path::new(&std::env::var_os("XDG_RUNTIME_DIR")?),
            );
        }
        if !os(&fs::read_to_string("/etc/os-release").ok()?) {
            return None;
        }
        Some(Self::at(
            &base("XDG_DATA_HOME", ".local/share")?,
            &base("XDG_CONFIG_HOME", ".config")?,
        ))
    }
    pub(crate) fn marker(&self) -> PathBuf {
        self.root.join("generation")
    }
    pub(crate) fn valid(&self, stamp: StateIdentity) -> bool {
        StateAuthority::open_existing(&self.marker()).is_ok_and(|f| f.identity() == Some(stamp))
    }
    fn lock(&self) -> Result<(File, StateAuthority)> {
        let private = |m: &fs::Metadata| {
            m.uid() == rustix::process::geteuid().as_raw() && m.mode() & 0o077 == 0
        };
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.root)
            .map_err(|_| BUSY)?;
        for dir in [self.root.parent().ok_or(BUSY)?, &self.root] {
            if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && private(&m)) {
                return Err(BUSY);
            }
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(self.root.join("transaction"))
            .map_err(|_| BUSY)?;
        if !file
            .metadata()
            .is_ok_and(|m| m.is_file() && private(&m) && m.nlink() == 1)
        {
            return Err(BUSY);
        }
        file.try_lock().map_err(|_| BUSY)?;
        let mut marker = StateAuthority::open_or_create(&self.marker()).map_err(|_| BUSY)?;
        if marker.identity().is_none() {
            marker.publish(&random::<32>()?).map_err(|_| BUSY)?;
        }
        Ok((file, marker))
    }
    fn attrs(&self) -> [(&str, &str); 3] {
        [
            ("application", "org.enzimos.WebLogins"),
            ("schema", "website-only-v1"),
            ("profile", self.profile.as_str()),
        ]
    }
    fn owned(&self, label: &str, attrs: &std::collections::HashMap<String, String>) -> bool {
        let mime = attrs.get(oo7::CONTENT_TYPE_ATTRIBUTE);
        label == LABEL
            && attrs.len() == 3 + usize::from(mime.is_some())
            && mime.is_none_or(|v| v == "application/octet-stream")
            && self
                .attrs()
                .iter()
                .all(|(k, v)| attrs.get(*k).map(String::as_str) == Some(*v))
    }
    pub(crate) async fn transact(
        &self,
        change: Change,
        expected: Option<StateIdentity>,
        allowed: impl Fn() -> bool,
    ) -> Result<Snapshot> {
        tokio::time::timeout(
            std::time::Duration::from_secs(12),
            self.access(change, expected, allowed),
        )
        .await
        .map_err(|_| BUSY)?
    }
    async fn access(
        &self,
        change: Change,
        expected: Option<StateIdentity>,
        allowed: impl Fn() -> bool,
    ) -> Result<Snapshot> {
        let (_guard, mut marker) = self.lock()?;
        let version = marker.identity().ok_or(BUSY)?;
        if (!matches!(change, Change::Read) && expected.is_none())
            || expected.is_some_and(|s| s != version)
            || !allowed()
        {
            return Err(STALE);
        }
        let backend = self.backend().await?;
        let (item, bytes) = backend.read(self).await?;
        let mut book = Book::decode(bytes.as_ref().map(|s| s.as_bytes()))?;
        if !allowed() || !self.valid(version) {
            return Err(STALE);
        }
        if !matches!(change, Change::Read) {
            let raw = book.apply(change)?;
            // Invalidate outstanding browser leases before publishing the secret.
            marker.publish(&random::<32>()?).map_err(|_| STALE)?;
            if !allowed() {
                return Err(STALE);
            }
            backend.write(self, item, &raw).await?;
            let (_, saved) = backend.read(self).await?;
            if !saved.is_some_and(|b| b.as_bytes() == raw.as_slice()) {
                return Err(BUSY);
            }
        }
        let version = marker.identity().ok_or(BUSY)?;
        if !allowed() || !self.valid(version) {
            return Err(STALE);
        }
        Ok(Snapshot {
            rows: book.rows,
            version,
        })
    }
    async fn backend(&self) -> Result<Backend> {
        #[cfg(test)]
        if let Some(f) = &self.fixture {
            let ring =
                oo7::file::UnlockedKeyring::open_at(f._dir.path(), "login", Some(f.secret.clone()))
                    .await
                    .map_err(|_| UNAVAILABLE)?;
            return Ok(Backend::File(ring));
        }
        let svc = Service::encrypted().await.map_err(|_| UNAVAILABLE)?;
        let c = svc
            .with_alias("default")
            .await
            .map_err(|_| UNAVAILABLE)?
            .ok_or(UNAVAILABLE)?;
        if c.path().as_str() != "/org/freedesktop/secrets/collection/login"
            || c.is_locked().await.map_err(|_| UNAVAILABLE)?
        {
            return Err(UNAVAILABLE);
        }
        Ok(Backend::Service(c))
    }
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn unavailable_test_scope(root: &Path) -> Self {
        Self::at(root, root)
    }
    #[cfg(test)]
    pub(crate) fn synthetic() -> Self {
        let dir = tempfile::tempdir().expect("private QA");
        let mut scope = Self::at(dir.path(), dir.path());
        scope.fixture = Some(std::sync::Arc::new(Fixture {
            _dir: dir,
            secret: Secret::random().expect("test key"),
        }));
        scope
    }
}
enum Backend {
    Service(Collection),
    #[cfg(test)]
    File(oo7::file::UnlockedKeyring),
}
impl Backend {
    async fn read(&self, scope: &Scope) -> Result<(Option<oo7::dbus::Item>, Option<Secret>)> {
        match self {
            Self::Service(c) => {
                let mut matches = c
                    .search_items(&scope.attrs())
                    .await
                    .map_err(|_| UNAVAILABLE)?;
                if matches.len() > 1 {
                    return Err(INVALID);
                }
                let Some(item) = matches.pop() else {
                    return Ok((None, None));
                };
                if item.is_locked().await.map_err(|_| UNAVAILABLE)? {
                    return Err(UNAVAILABLE);
                }
                if !scope.owned(
                    &item.label().await.map_err(|_| UNAVAILABLE)?,
                    &item.attributes().await.map_err(|_| UNAVAILABLE)?,
                ) {
                    return Err(INVALID);
                }
                let bytes = item.secret().await.map_err(|_| UNAVAILABLE)?;
                Ok((Some(item), Some(bytes)))
            }
            #[cfg(test)]
            Self::File(ring) => {
                let mut hits = ring
                    .search_items(&scope.attrs())
                    .await
                    .map_err(|_| UNAVAILABLE)?;
                if hits.len() > 1 {
                    return Err(INVALID);
                }
                let Some(hit) = hits.pop() else {
                    return Ok((None, None));
                };
                if !scope.owned(hit.label(), hit.attributes()) {
                    return Err(INVALID);
                }
                Ok((None, Some(hit.secret())))
            }
        }
    }
    async fn write(
        &self,
        scope: &Scope,
        item: Option<oo7::dbus::Item>,
        bytes: &[u8],
    ) -> Result<()> {
        let blob = Secret::blob(bytes);
        match self {
            Self::Service(c) => {
                if let Some(item) = item {
                    item.set_secret(blob).await.map_err(|_| BUSY)?
                } else {
                    c.create_item(LABEL, &scope.attrs(), blob, false, None)
                        .await
                        .map_err(|_| BUSY)?;
                }
            }
            #[cfg(test)]
            Self::File(ring) => {
                ring.create_item(LABEL, &scope.attrs(), blob, true)
                    .await
                    .map_err(|_| BUSY)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn login() -> Login {
        Login {
            id: "1".repeat(32),
            title: "Field Journal".into(),
            origin: "https://journal.example.org".into(),
            username: "reader".into(),
            password: "synthetic example".into(),
        }
    }
    #[test]
    fn sandbox_requires_enzimos_and_an_absolute_runtime() {
        let runtime = tempfile::tempdir().unwrap();
        assert!(Scope::sandbox("ID=other", runtime.path()).is_none());
        assert!(Scope::sandbox("ID=enzimos", Path::new("relative")).is_none());
        let a = Scope::sandbox("ID=enzimos", runtime.path()).unwrap();
        let b = Scope::sandbox("ID=enzimos", runtime.path()).unwrap();
        assert_eq!(a.attrs(), b.attrs());
        assert!(
            a.marker()
                .starts_with(runtime.path().join("enzimos-web-logins"))
        );
        let guard = a.lock().unwrap();
        assert!(b.lock().is_err());
        drop(guard);
        assert!(b.lock().is_ok());
    }
    #[test]
    fn exact_profile_and_bounded_website_only_schema() {
        assert!(os("ID=enzimos") && !os("ID=other\nID_LIKE=enzimos"));
        let a = Scope::synthetic();
        assert_ne!(
            a.profile,
            Scope::at(&a.root, &a.root.join("alternate")).profile
        );
        let mut attrs =
            std::collections::HashMap::from(a.attrs().map(|(k, v)| (k.to_owned(), v.to_owned())));
        assert!(a.owned(LABEL, &attrs));
        attrs.insert("unexpected".into(), "test".into());
        assert!(!a.owned(LABEL, &attrs));
        let mut row = login();
        assert!(row.check().is_ok());
        for origin in [
            "http://example.org",
            "https://example.org/",
            "https://a@example.org",
            "https://example.org:443",
            "https://example.org/path",
            "https://example.org?query",
            "file:///local",
        ] {
            row.origin = origin.into();
            assert!(row.check().is_err());
        }
        let mut row = serde_json::to_value(login()).unwrap();
        row["otp"] = serde_json::json!("disallowed");
        let raw = serde_json::to_vec(&serde_json::json!({"version":1,"rows":[row]})).unwrap();
        assert!(Book::decode(Some(&raw)).is_err());
        assert!(Book::decode(Some(&vec![0; LIMIT + 1])).is_err());
    }
    #[test]
    fn isolated_concurrent_writers_revoke_old_refs_and_preserve_new_values() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let a = Scope::synthetic();
                let b = a.clone();
                let read = || a.transact(Change::Read, None, || true);
                let before = read().await.unwrap();
                let mut data = login();
                data.id.clear();
                assert!(
                    b.transact(Change::Write(data.clone()), None, || true)
                        .await
                        .is_err()
                );
                let lock = a.lock().unwrap();
                assert!(b.lock().is_err());
                drop(lock);
                let first = a
                    .transact(Change::Write(data.clone()), Some(before.version), || true)
                    .await
                    .unwrap();
                assert!(!b.valid(before.version));
                assert!(b.valid(first.version));
                assert!(
                    b.transact(Change::Write(data.clone()), Some(first.version), || true)
                        .await
                        .is_err()
                );
                let mut edit = first.rows[0].clone();
                edit.username = "revised".into();
                let second = b
                    .transact(Change::Write(edit), Some(first.version), || true)
                    .await
                    .unwrap();
                let stale = first.rows[0].clone();
                assert!(
                    a.transact(Change::Write(stale.clone()), Some(first.version), || true)
                        .await
                        .is_err()
                );
                assert!(
                    a.transact(Change::Write(stale), Some(second.version), || true)
                        .await
                        .is_err()
                );
                let ticks = std::cell::Cell::new(0);
                assert!(
                    a.transact(
                        Change::Remove(second.rows[0].id.clone()),
                        Some(second.version),
                        || {
                            ticks.set(ticks.get() + 1);
                            ticks.get() < 3
                        }
                    )
                    .await
                    .is_err()
                );
                let current = read().await.unwrap();
                assert!(current.rows.len() == 1 && current.rows[0].username == "revised");
                let gone = b
                    .transact(
                        Change::Remove(current.rows[0].id.clone()),
                        Some(current.version),
                        || true,
                    )
                    .await
                    .unwrap();
                assert!(gone.rows.is_empty());
                assert!(
                    a.transact(
                        Change::Write(current.rows[0].clone()),
                        Some(gone.version),
                        || true
                    )
                    .await
                    .is_err()
                );
                assert!(read().await.unwrap().rows.is_empty());
            });
    }
}
