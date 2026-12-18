//! Only a signed catalogue can name a download. Page input selects one exact entry.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(all(feature = "store-preview", not(debug_assertions)))]
compile_error!("Preview store trust requires a debug build.");

pub(crate) const DAY: u64 = 86400;
pub(crate) const SITE: &str = if cfg!(feature = "store-preview") {
    "https://browser.enzim.dev/preview/"
} else {
    "https://browser.enzim.dev/"
};

#[cfg(feature = "store-preview")]
const ROOT: &str = "iZR0zNA59HXCWKGEdKty4OMXjdIslIlt+g9ShK9ntd0=";
#[cfg(not(feature = "store-preview"))]
const ROOT: &str = "PTf2cAlUCTilOQMK63YCTG03bn4absohY3pZMf+n9Dg=";

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Clock {
    pub(crate) issued: u64,
    pub(crate) next: u64,
    #[serde(default)]
    pub(crate) pending: Vec<Request>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) publisher: String,
    account: u64,
    owner: u64,
    repository: u64,
    pub(crate) network: Vec<String>,
    preview: bool,
    pub(crate) revoked: bool,
}
impl Source {
    pub(crate) fn allowed(&self) -> bool {
        !self.revoked && self.preview == cfg!(feature = "store-preview")
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) id: String,
    pub(crate) version: String,
}
fn valid(id: &str, version: &str) -> bool {
    (1..=48).contains(&id.len())
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && version.len() <= 20
        && version
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}
impl Request {
    pub(crate) fn parse(uri: &str) -> Option<Self> {
        let (id, version) = uri
            .strip_prefix("enzim-extension://install?id=")?
            .split_once("&version=")?;
        valid(id, version).then(|| Self {
            id: id.into(),
            version: version.into(),
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    expires: u64,
    key: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    record: Record,
    certificate: String,
    signature: String,
}
#[derive(Deserialize)]
struct Catalog {
    format: u32,
    issued: u64,
    expires: u64,
    extensions: Vec<Listing>,
}
#[derive(Deserialize)]
struct Listing {
    id: String,
    name: String,
    version: String,
    publisher: String,
    account: u64,
    owner: u64,
    repository: u64,
    permissions: Vec<Permission>,
    sites: Vec<String>,
    action: tools::Tool,
    network: Vec<String>,
    path: String,
    size: usize,
    sha256: String,
    revoked: bool,
}

#[allow(
    unsafe_code,
    reason = "The pinned SDK provides Ed25519 verification through OpenSSL EVP."
)]
fn signed(key: &str, sig: &str, bytes: &[u8]) -> bool {
    use openssl_sys as ssl;
    use std::ptr::{null, null_mut};
    let (Ok(key), Ok(sig)) = (STANDARD.decode(key), STANDARD.decode(sig)) else {
        return false;
    };
    if key.len() != 32 || sig.len() != 64 {
        return false;
    }
    ssl::init();
    // SAFETY: OpenSSL copies the fixed-size key. The input slices remain live for
    // the one-shot verification. Both owned handles are freed after their last use.
    unsafe {
        let pkey = ssl::EVP_PKEY_new_raw_public_key(
            ssl::EVP_PKEY_ED25519,
            null_mut(),
            key.as_ptr(),
            key.len(),
        );
        if pkey.is_null() {
            return false;
        }
        let ctx = ssl::EVP_MD_CTX_new();
        let ok = !ctx.is_null()
            && ssl::EVP_DigestVerifyInit(ctx, null_mut(), null(), null_mut(), pkey) == 1
            && ssl::EVP_DigestVerify(ctx, sig.as_ptr(), sig.len(), bytes.as_ptr(), bytes.len())
                == 1;
        ssl::EVP_MD_CTX_free(ctx);
        ssl::EVP_PKEY_free(pkey);
        ok
    }
}

fn verify(
    root: &str,
    body: &[u8],
    signature: &[u8],
    now: u64,
    floor: u64,
) -> Result<Catalog, String> {
    let envelope: Envelope =
        serde_json::from_slice(signature).map_err(|_| "Invalid store signature record.")?;
    let rec = envelope.record;
    let encoded = serde_json::to_vec(&rec).map_err(|_| "Invalid store key.")?;
    if !signed(root, &envelope.certificate, &encoded)
        || !signed(&rec.key, &envelope.signature, body)
    {
        return Err("Store signature verification failed.".into());
    }
    let cat: Catalog = serde_json::from_slice(body).map_err(|_| "Invalid store catalogue.")?;
    if cat.format != 1
        || cat.issued < floor
        || cat.issued > now
        || now >= cat.expires
        || cat.expires > rec.expires
        || cat.expires - cat.issued > DAY
        || rec.expires - cat.issued > 90 * DAY
    {
        return Err("The store catalogue is stale or outside its validity period.".into());
    }
    let mut seen = BTreeSet::new();
    for e in &cat.extensions {
        if !valid(&e.id, &e.version)
            || !seen.insert(&e.id)
            || e.sha256.len() != 64
            || !e
                .sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || e.path != format!("{}/{}/{}.enzx", e.id, e.version, e.sha256)
            || e.size > MAX_BYTES + 124
            || e.publisher.is_empty()
            || e.publisher.len() > 100
            || !e
                .publisher
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("Invalid store listing.".into());
        }
    }
    Ok(cat)
}

// The operator writes one stored member with no extras or comments. Match
// both headers and the directory exactly, without extracting paths to disk.
fn portable(data: &[u8]) -> Option<&[u8]> {
    let len = data.len().checked_sub(124)?;
    if len > MAX_BYTES {
        return None;
    }
    let raw = &data[43..43 + len];
    let mut entry = vec![20, 0, 0, 0, 0, 0, 0, 0, 33, 0];
    entry.extend(crc32fast::hash(raw).to_le_bytes());
    entry.extend((len as u32).to_le_bytes().repeat(2));
    entry.extend([13, 0, 0, 0]);
    let mut expected = b"PK\x03\x04".to_vec();
    expected.extend(&entry);
    expected.extend(b"manifest.json");
    expected.extend(raw);
    expected.extend(b"PK\x01\x02\x14\x03");
    expected.extend(entry);
    expected.extend([0, 0, 0, 0, 0, 0, 0, 0, 128, 1, 0, 0, 0, 0]);
    expected.extend(b"manifest.jsonPK\x05\x06\0\0\0\0\x01\0\x01\0\x3b\0\0\0");
    expected.extend(((43 + len) as u32).to_le_bytes());
    expected.extend([0, 0]);
    (expected == data).then_some(raw)
}

#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub(crate) manifest: Arc<Manifest>,
    pub(crate) source: Source,
    pub(crate) issued: u64,
    pub(crate) expires: u64,
}
impl Listing {
    fn same_owner(&self, s: &Source) -> bool {
        (self.account, self.owner, self.repository) == (s.account, s.owner, s.repository)
            && s.preview == cfg!(feature = "store-preview")
    }
    fn package(&self, data: &[u8], catalog: &Catalog) -> Result<Package, String> {
        if self.revoked
            || data.len() != self.size
            || format!("{:x}", Sha256::digest(data)) != self.sha256
        {
            return Err("Store package withdrawn or checksum mismatch.".into());
        }
        let m = Manifest::parse_in(portable(data).ok_or("Unsupported store archive.")?, None)?;
        use tools::Tool::*;
        let network: &[&str] = match self.action {
            Playback => &["returnyoutubedislikeapi.com"],
            Segments => &["sponsor.ajay.app"],
            Archive => &["archive.org", "web.archive.org", "archive.today"],
            Images => &[
                "lens.google.com",
                "www.bing.com",
                "tineye.com",
                "yandex.com",
            ],
            Media => &["user-selected media URL"],
            Panel => return Err("Unsupported store action.".into()),
            _ => &[],
        };
        if m.id != self.id
            || m.version != self.version
            || m.name != self.name
            || m.permissions != self.permissions
            || m.host_permissions != self.sites
            || m.toolbar_action != Some(self.action)
            || self.network != network
        {
            return Err("Store permissions differ from the package.".into());
        }
        Ok(Package {
            manifest: Arc::new(m),
            issued: catalog.issued,
            expires: catalog.expires,
            source: Source {
                account: self.account,
                owner: self.owner,
                repository: self.repository,
                publisher: self.publisher.clone(),
                network: self.network.clone(),
                revoked: false,
                preview: cfg!(feature = "store-preview"),
            },
        })
    }
}

fn get(path: &str, limit: usize) -> Result<Vec<u8>, String> {
    crate::startup::renderer_probe::wait().map_err(|_| "Browser startup interrupted.")?;
    let mut easy = curl::easy::Easy::new();
    let mut data = Vec::new();
    let error = |_: curl::Error| "Unable to download verified extension data.";
    easy.url(&format!("{SITE}dl/{path}")).map_err(error)?;
    easy.follow_location(false).map_err(error)?;
    easy.timeout(Duration::from_secs(12)).map_err(error)?;
    easy.connect_timeout(Duration::from_secs(4))
        .map_err(error)?;
    {
        let mut t = easy.transfer();
        t.write_function(|chunk| {
            if chunk.len() > limit - data.len() {
                return Ok(0);
            }
            data.extend(chunk);
            Ok(chunk.len())
        })
        .map_err(error)?;
        t.perform().map_err(error)?;
    }
    if easy.response_code().map_err(error)? != 200 {
        return Err("Store download unavailable.".into());
    }
    Ok(data)
}
#[derive(Debug)]
pub(crate) struct Batch {
    pub(crate) issued: u64,
    pub(crate) expires: u64,
    revoked: Vec<(String, u64, u64, u64)>,
    pub(crate) packages: Vec<Package>,
    pub(crate) error: Option<String>,
}
pub(crate) fn fetch(reg: &Registry, target: Option<&Request>, floor: u64) -> Result<Batch, String> {
    let cat = verify(
        ROOT,
        &get("catalog.json", 4 * 1024 * 1024)?,
        &get("catalog.json.sig", 2048)?,
        now(),
        floor,
    )?;
    let mut batch = Batch {
        issued: cat.issued,
        expires: cat.expires,
        revoked: vec![],
        packages: vec![],
        error: None,
    };
    for e in &cat.extensions {
        if e.revoked {
            batch
                .revoked
                .push((e.id.clone(), e.account, e.owner, e.repository));
            continue;
        }
        if let Some(req) = target {
            if req.id != e.id || req.version != e.version {
                continue;
            }
        } else if !reg.entries().iter().any(|old| {
            old.manifest.id == e.id
                && old.manifest.version != e.version
                && old
                    .store
                    .as_ref()
                    .is_some_and(|s| !s.revoked && e.same_owner(s))
        }) {
            continue;
        }
        match get(&e.path, e.size).and_then(|bytes| e.package(&bytes, &cat)) {
            Ok(p) => batch.packages.push(p),
            Err(err) => batch.error = Some(err),
        }
    }
    if target.is_some() && batch.packages.is_empty() && batch.error.is_none() {
        batch.error = Some("This version is unavailable or has been withdrawn.".into());
    }
    Ok(batch)
}

impl Registry {
    pub(crate) fn revoke(&mut self, batch: &Batch) -> Result<bool, String> {
        let mut next = self.entries.as_ref().clone();
        let mut changed = false;
        for e in &mut next {
            if let Some(s) = &mut e.store
                && !s.revoked
                && s.preview == cfg!(feature = "store-preview")
                && batch.revoked.iter().any(|(id, a, o, r)| {
                    id == &e.manifest.id && (*a, *o, *r) == (s.account, s.owner, s.repository)
                })
            {
                s.revoked = true;
                e.enabled = false;
                e.pinned = false;
                e.grants.clear();
                changed = true;
            }
        }
        if changed {
            *self = Self::validated(next)?;
        }
        Ok(changed)
    }
    pub(crate) fn store_update(&self, p: &Package) -> Result<Option<bool>, String> {
        let Some(old) = self
            .entries()
            .iter()
            .find(|e| e.manifest.id == p.manifest.id)
        else {
            return Ok(None);
        };
        let Some(s) = &old.store else {
            return Err("Remove the unsigned local copy before switching to the store.".into());
        };
        if s.revoked
            || s.preview != p.source.preview
            || (s.account, s.owner, s.repository)
                != (p.source.account, p.source.owner, p.source.repository)
        {
            return Err("Publisher mismatch or withdrawn extension.".into());
        }
        if !p.manifest.newer_than(&old.manifest) {
            return Err("An equal or newer version is installed.".into());
        }
        Ok(Some(
            p.manifest.same_authority(&old.manifest)
                && s.network == p.source.network
                && s.publisher == p.source.publisher,
        ))
    }
    pub(crate) fn install_store(
        &mut self,
        p: &Package,
        reviewed: bool,
        clock: &Clock,
    ) -> Result<(), String> {
        if p.issued < clock.issued || now() >= p.expires || !p.source.allowed() {
            return Err("Check the store again before installing.".into());
        }
        let update = self.store_update(p)?;
        if !reviewed && update != Some(true) {
            return Err("Review the changed permissions first.".into());
        }
        let mut next = self.entries.as_ref().clone();
        if update == Some(true) {
            let old = next
                .iter_mut()
                .find(|e| e.manifest.id == p.manifest.id)
                .ok_or("Extension missing.")?;
            old.manifest = (*p.manifest).clone();
        } else {
            // A reviewed new install starts on. A reviewed change of authority
            // drops the old site rules but keeps the on or off choice.
            let enabled = next
                .iter()
                .find(|e| e.manifest.id == p.manifest.id)
                .is_none_or(|old| old.enabled);
            next.retain(|e| e.manifest.id != p.manifest.id);
            next.push(Entry {
                manifest: (*p.manifest).clone(),
                store: Some(p.source.clone()),
                enabled,
                pinned: false,
                grants: vec![],
            });
        }
        *self = Self::validated(next)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn archive_package() -> Package {
        Package {
            manifest: Arc::new(Manifest::parse(tools::DEV_FIXTURES[5]).expect("store example")),
            issued: 1,
            expires: now() + DAY,
            source: Source {
                account: 1,
                repository: 2,
                owner: 3,
                publisher: "example".into(),
                network: vec![],
                preview: cfg!(feature = "store-preview"),
                revoked: false,
            },
        }
    }

    pub(crate) fn batch(package: Package) -> Batch {
        Batch {
            issued: package.issued,
            expires: package.expires,
            revoked: vec![],
            packages: vec![package],
            error: None,
        }
    }

    #[test]
    fn fresh_store_install_can_be_enabled_and_restored() {
        let package = archive_package();
        let mut registry = Registry::default();
        registry
            .install_store(&package, true, &Clock::default())
            .expect("install reviewed store package");
        assert!(registry.entries()[0].store.is_some());
        assert!(
            registry.entries()[0].enabled,
            "a reviewed install starts on"
        );
        let id = package.manifest.id.clone();
        let revision = registry.revision().to_owned();
        registry
            .change(&revision, &id, None)
            .expect("remove store package");
        registry
            .install_store(&package, true, &Clock::default())
            .expect("reinstall reviewed store package");
        assert!(registry.entries()[0].enabled, "a reinstall starts on");
        let restored: Registry = serde_json::from_slice(
            &serde_json::to_vec(&registry).expect("serialize enabled store package"),
        )
        .expect("restore enabled store package");
        assert!(restored.entries()[0].enabled);
        assert_eq!(registry.revision(), restored.revision());
    }

    #[test]
    fn store_links_select_one_version_only() {
        let link = "enzim-extension://install?id=reading-lamp&version=1.0";
        assert_eq!(Request::parse(link).unwrap().version, "1.0");
        for invalid in [
            format!("{link}&id=other"),
            format!("{link}#x"),
            link.replace("1.0", "1..0"),
            link.replace("reading-lamp", "a%2fb"),
            link.replace("install", "other"),
        ] {
            assert!(Request::parse(&invalid).is_none());
        }
    }

    #[test]
    fn signed_store_record_binds_exact_catalogue_and_time() {
        // Produced by the store operator with disposable signing keys.
        let root = "Cs9oMJtAr2zT0NTra32Idd1gck6M4PS9T62lTz+ixcQ=";
        let body = br#"{"expires":80000,"extensions":[],"format":1,"issued":100}"#;
        let sig=br#"{"certificate":"Zg9C3hsjlOhoQOQn3jx4cjhZ1I+YnOYr/nV70NHr4flKyXyWLD77QzD9iU2aB9OrYPEr+alKjCFmcHvn4QC8Dw==","record":{"expires":80000,"key":"pQ+nybJyZvkus2XUZGKzE4iMHXnKpmqHeAIAlr4f6wg="},"signature":"R9E0Pq69YmT1KEFZLMfszV31OxWZRDrELm/yu/ENAsSwTX0zHO5PRxAMNQalcXBVdKMStTHEtssjcu1teEWZCA=="}"#;
        assert!(verify(root, body, sig, 100, 100).is_ok());
        for (now, floor) in [(99, 0), (80000, 0), (200, 101)] {
            assert!(verify(root, body, sig, now, floor).is_err());
        }
        let mut changed = body.to_vec();
        changed.push(b' ');
        assert!(verify(root, &changed, sig, 200, 0).is_err());
        let mut forged = sig.to_vec();
        forged[16] = b'A';
        assert!(verify(root, body, &forged, 200, 0).is_err());
    }

    #[cfg(feature = "store-preview")]
    #[test]
    fn updates_preserve_only_identical_authority_and_revocation_survives_restart() {
        let m = Manifest::parse(include_bytes!(
            "../../dev-extensions/packages/night-palette.enzim.json"
        ))
        .unwrap();
        let id = m.id.clone();
        let mut p = Package {
            manifest: Arc::new(m),
            issued: 1,
            expires: now() + DAY,
            source: Source {
                account: 1,
                repository: 2,
                owner: 3,
                publisher: "example".into(),
                network: vec![],
                preview: true,
                revoked: false,
            },
        };
        let mut r = Registry::default();
        let clock = Clock::default();
        assert!(r.install_store(&p, false, &clock).is_err());
        r.install_store(&p, true, &clock).unwrap();
        let revision = r.revision().to_owned();
        r.change(&revision, &id, Some(true)).unwrap();
        Arc::make_mut(&mut p.manifest).version = "1.3".into();
        let revision = r.revision().to_owned();
        assert!(r.install(&revision, (*p.manifest).clone()).is_err());
        r.install_store(&p, false, &clock).unwrap();
        assert!(r.entries()[0].enabled);
        Arc::make_mut(&mut p.manifest).version = "1.4".into();
        Arc::make_mut(&mut p.manifest)
            .host_permissions
            .push("https://example.org/*".into());
        assert!(r.install_store(&p, false, &clock).is_err());
        p.source.repository = 4;
        assert!(r.install_store(&p, true, &clock).is_err());
        p.source.repository = 2;
        r.install_store(&p, true, &clock).unwrap();
        assert!(!r.entries()[0].enabled);
        let revision = r.revision().to_owned();
        r.change(&revision, &id, Some(true)).unwrap();
        assert!(
            r.revoke(&Batch {
                issued: 2,
                expires: p.expires,
                revoked: vec![(id.clone(), 1, 3, 2)],
                packages: vec![],
                error: None
            })
            .unwrap()
        );
        let mut restored: Registry =
            serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
        assert!(!restored.entries()[0].enabled);
        let revision = restored.revision().to_owned();
        assert!(restored.change(&revision, &id, Some(true)).is_err());
    }
}
