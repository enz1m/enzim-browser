use crate::browser::{Saved, TabInfo, next_tab_key};
use serde::{Deserialize, Serialize};

pub(crate) mod renderer_probe;

#[cfg(target_os = "linux")]
pub(crate) fn prepare_descriptor_table() {
    if std::env::var_os("ENZIM_PREPARE_FD_TABLE").is_some_and(|value| value == "1") {
        // Growing a shared Linux descriptor table waits for an RCU grace period.
        drop(rustix::io::fcntl_dupfd_cloexec(std::io::stderr(), 511));
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    #[default]
    Restore,
    Empty,
    Page,
}

pub(crate) fn apply(saved: &mut Saved, private: bool) {
    if private || saved.startup == Mode::Restore {
        return;
    }
    let url = if saved.startup == Mode::Page {
        page_url(&saved.startup_page).unwrap_or_default()
    } else {
        String::new()
    };
    saved.tabs = vec![TabInfo {
        key: next_tab_key(),
        favicon: None,
        page_copy: None,
        title: if url.is_empty() {
            "New tab".into()
        } else {
            url.clone()
        },
        url,
        pinned: false,
        group: None,
        container: None,
    }];
    saved.active = 0;
    saved.groups.clear();
    saved.tab_order.clear();
}

pub(crate) fn open_launch(saved: &mut Saved, url: &str) {
    // a phone opening a page its restored session already has (a Home-screen shortcut) shows that
    // tab rather than adding the same page again
    if enzui_widgets::phone::is_phone()
        && let Some(index) = saved
            .tabs
            .iter()
            .position(|tab| tab.url.trim_end_matches('/') == url.trim_end_matches('/'))
    {
        saved.active = index;
        return;
    }
    let tab = TabInfo {
        key: next_tab_key(),
        favicon: None,
        page_copy: None,
        url: url.into(),
        title: url.into(),
        pinned: false,
        group: None,
        container: None,
    };
    if saved.tabs.len() == 1 && saved.tabs[0].url.is_empty() && saved.tabs[0].container.is_none() {
        saved.tabs[0] = tab;
        saved.active = 0;
    } else {
        saved.active = saved.tabs.len();
        saved.tabs.push(tab);
    }
}

pub(crate) fn page_url(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }
    let candidate = if input.contains("://") {
        input.to_owned()
    } else {
        let local = format!("http://{input}");
        if crate::browser::local::network_origin(&local).is_some() {
            local
        } else {
            format!("https://{input}")
        }
    };
    let url = url::Url::parse(&candidate).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_launch_preserves_restored_tabs_and_uses_the_default_container() {
        let mut saved = Saved::default();
        saved.tabs.push(TabInfo {
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            url: "https://work.example".into(),
            title: "Work".into(),
            pinned: true,
            group: None,
            container: Some(7),
        });
        let key = saved.tabs[0].key;
        open_launch(&mut saved, "https://launch.example");
        assert_eq!(saved.tabs.len(), 2);
        assert_eq!(saved.tabs[0].url, "https://work.example");
        assert_eq!(saved.tabs[0].key, key);
        assert_eq!(saved.tabs[0].container, Some(7));
        assert!(saved.tabs[0].pinned);
        assert_eq!(saved.active, 1);
        assert_eq!(saved.tabs[1].url, "https://launch.example");
        assert!(saved.tabs[1].container.is_none());
        assert!(!saved.tabs[1].pinned);
        assert!(saved.tabs[1].group.is_none());
        let mut empty = Saved::default();
        open_launch(&mut empty, "https://launch.example");
        assert_eq!(empty.tabs.len(), 1);
        assert_eq!(empty.tabs[0].url, "https://launch.example");
    }
    #[test]
    fn startup_modes_preserve_sessions_or_replace_only_the_tab_strip() {
        let mut saved = Saved::default();
        saved.tabs.push(TabInfo {
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            url: "https://example.org/work".into(),
            title: "Work".into(),
            pinned: true,
            group: Some(0),
            container: Some(1),
        });
        saved.groups.push(crate::browser::Group {
            name: "Research".into(),
            color: 2,
        });
        let original = saved.clone();
        apply(&mut saved, false);
        assert_eq!(saved.tabs[0].url, original.tabs[0].url);
        assert!(saved.tabs[0].pinned);
        assert_eq!(saved.tabs[0].container, Some(1));
        assert_eq!(saved.groups.len(), 1);
        saved.startup = Mode::Page;
        saved.startup_page = "example.net/welcome?first=1".into();
        let encoded = serde_json::to_vec(&saved).expect("serialize preferences");
        let mut restored: Saved = serde_json::from_slice(&encoded).expect("restore preferences");
        apply(&mut restored, false);
        assert_eq!(restored.tabs.len(), 1);
        assert_eq!(restored.active, 0);
        assert_eq!(restored.tabs[0].url, "https://example.net/welcome?first=1");
        assert!(restored.tabs[0].container.is_none());
        assert!(!restored.tabs[0].pinned);
        assert!(restored.groups.is_empty());
        assert_eq!(restored.containers.len(), original.containers.len());
        assert_eq!(restored.search.selected, original.search.selected);
        restored.startup = Mode::Empty;
        apply(&mut restored, false);
        assert_eq!(restored.tabs.len(), 1);
        assert!(restored.tabs[0].url.is_empty());
        let mut private = saved.clone();
        apply(&mut private, true);
        assert_eq!(private.tabs[0].url, original.tabs[0].url);
        assert_eq!(
            serde_json::from_str::<Saved>("{}")
                .expect("legacy preferences")
                .startup,
            Mode::Restore
        );
        assert_eq!(
            page_url("localhost:8080/welcome").as_deref(),
            Some("http://localhost:8080/welcome")
        );
        assert_eq!(
            page_url("192.168.50.1:32400/web").as_deref(),
            Some("http://192.168.50.1:32400/web")
        );
        for bad in [
            "",
            "not a website",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user:secret@example.com",
        ] {
            assert!(page_url(bad).is_none(), "refuse {bad}");
        }
    }
}

#[cfg(target_os = "linux")]
const GST_REGISTRY_MAGIC: &[u8; 4] = b"\xc0\xde\xf0\x0d";

#[cfg(target_os = "linux")]
fn media_cache_seed_marker(registry: &std::path::Path) -> std::path::PathBuf {
    let mut name = registry.as_os_str().to_os_string();
    name.push(".seeded");
    std::path::PathBuf::from(name)
}

#[cfg(target_os = "linux")]
fn prepare_media_cache_at(
    cache: &std::path::Path,
    registry: &std::path::Path,
    base: &std::path::Path,
) -> bool {
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    let _ = fs::DirBuilder::new().mode(0o700).create(cache);
    if !cache.symlink_metadata().is_ok_and(|entry| entry.is_dir()) {
        return false;
    }
    let marker = media_cache_seed_marker(registry);
    if registry.is_file() {
        // Retry the deferred validation scan if a prior launch exited before it completed.
        return marker.is_file();
    }
    // Seed from the prebuilt base registry (hardware plugins invalidated at build time)
    // so the first media page only scans hardware/extension plugins instead of the whole runtime.
    if base.is_absolute()
        && base
            .symlink_metadata()
            .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
        && let Ok(bytes) = fs::read(base)
        && bytes.starts_with(GST_REGISTRY_MAGIC)
    {
        let _ = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&marker);
        let tmp = cache.join(format!(".base-registry-{}", std::process::id()));
        if let Ok(mut file) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
        {
            if file.write_all(&bytes).is_ok() {
                let _ = fs::hard_link(&tmp, registry);
            }
            let _ = fs::remove_file(&tmp);
        }
    }
    true
}

#[cfg(all(target_os = "linux", feature = "wpe"))]
pub(crate) fn prepare_media_cache() -> bool {
    use std::{
        env,
        path::{Path, PathBuf},
    };
    if !Path::new("/.flatpak-info").is_file() || env::var_os("GST_REGISTRY").is_some() {
        return false;
    }
    let Some(root) = env::var_os("XDG_CACHE_HOME").map(PathBuf::from) else {
        return false;
    };
    if !root.is_absolute() || root.canonicalize().as_ref().ok() != Some(&root) {
        return false;
    }
    // WebKit freezes the read-only mounts when the application is configured.
    let cache = root.join("gstreamer-1.0");
    let Some(registry) = env::var_os("GST_REGISTRY_1_0").map(PathBuf::from) else {
        return false;
    };
    if registry.parent() != Some(cache.as_path()) {
        return false;
    }
    let base = env::var_os("ENZIM_BASE_MEDIA_REGISTRY").map_or_else(
        || PathBuf::from("/app/share/enzim-browser/gstreamer-1.0/base.bin"),
        PathBuf::from,
    );
    prepare_media_cache_at(&cache, &registry, &base)
}

#[cfg(all(target_os = "linux", feature = "wpe"))]
pub(crate) fn refresh_media_cache() {
    use std::{env, fs, path::PathBuf};
    let marker = env::var_os("GST_REGISTRY_1_0")
        .map(PathBuf::from)
        .map(|registry| media_cache_seed_marker(&registry));
    // The renderer validates existing registries itself. Only the outer process
    // can persist one for a new runtime or extension set.
    let _ = std::thread::Builder::new()
        .name("media-cache".into())
        .spawn(move || {
            use std::process::{Command, Stdio};
            // Avoid competing with the first page's own synchronous media scan.
            std::thread::sleep(std::time::Duration::from_secs(4));
            let ok = Command::new("/usr/bin/timeout")
                .args(["-k", "1", "10", "/usr/bin/gst-inspect-1.0", "fakesink"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            if ok && let Some(marker) = marker {
                let _ = fs::remove_file(marker);
            }
        });
}

#[cfg(all(test, target_os = "linux"))]
mod media_cache_tests {
    use super::*;
    use std::fs;

    #[test]
    fn seeded_registry_retries_until_validated() {
        let dir =
            std::env::temp_dir().join(format!("enzim-media-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = dir.join("gstreamer-1.0");
        let registry = cache.join("registry.test.bin");
        let base = dir.join("base.bin");
        fs::create_dir_all(&dir).unwrap();
        let mut valid_base = GST_REGISTRY_MAGIC.to_vec();
        valid_base.extend_from_slice(b"1.23.90\0test-payload");
        fs::write(&base, &valid_base).unwrap();

        // First launch seeds registry, writes .seeded marker, and requests deferred scan.
        assert!(prepare_media_cache_at(&cache, &registry, &base));
        assert_eq!(fs::read(&registry).unwrap(), valid_base);
        let marker = media_cache_seed_marker(&registry);
        assert!(marker.is_file());

        // Second launch before deferred scan completed must still schedule the scan.
        assert!(prepare_media_cache_at(&cache, &registry, &base));

        // Once deferred scan succeeds and removes marker, later launches skip it.
        fs::remove_file(&marker).unwrap();
        assert!(!prepare_media_cache_at(&cache, &registry, &base));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_base_magic_is_not_seeded() {
        let dir =
            std::env::temp_dir().join(format!("enzim-media-cache-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cache = dir.join("gstreamer-1.0");
        let registry = cache.join("registry.test.bin");
        let base = dir.join("base.bin");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&base, b"not-a-gst-registry").unwrap();

        assert!(prepare_media_cache_at(&cache, &registry, &base));
        assert!(!registry.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
