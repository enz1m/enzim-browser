#![cfg(feature = "wpe")]

use enzui_webkit::ffi::runtime::HeadlessDisplay;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Mode {
    software: bool,
    marker: Option<PathBuf>,
}

thread_local! {
    static MODE: RefCell<Option<Mode>> = const { RefCell::new(None) };
}

pub(crate) fn configure(display: &HeadlessDisplay) -> bool {
    MODE.with(|slot| {
        let mut mode = slot.borrow_mut();
        let mode = mode.get_or_insert_with(|| {
            let marker = display.gpu_render_node().and_then(|node| marker(&node));
            let remembered = marker.as_ref().is_some_and(|path| {
                fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
            });
            let software = if remembered {
                display.use_software_compositing();
                true
            } else {
                !display.prefer_gpu_process_compositing()
            };
            if software {
                eprintln!("WebKit GPU compositing unavailable. Using software rendering.");
            }
            Mode { software, marker }
        });
        mode.software
    })
}

pub(crate) fn fallback(display: &HeadlessDisplay, reason: &str) {
    display.use_software_compositing();
    MODE.with(|slot| {
        let mut mode = slot.borrow_mut();
        if let Some(mode) = mode.as_mut().filter(|mode| !mode.software) {
            mode.software = true;
            if let Some(path) = &mode.marker {
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path);
            }
            eprintln!("WebKit GPU compositing stopped ({reason}). Restarting in software mode.");
        }
    });
}

fn marker(node: &Path) -> Option<PathBuf> {
    let device = Path::new("/sys/class/drm")
        .join(node.file_name()?)
        .join("device");
    let mut hash = Sha256::new();
    hash.update(env!("CARGO_PKG_VERSION"));
    hash.update(
        fs::canonicalize(&device)
            .ok()?
            .as_os_str()
            .as_encoded_bytes(),
    );
    hash.update(
        fs::read_link(device.join("driver"))
            .ok()?
            .as_os_str()
            .as_encoded_bytes(),
    );
    hash.update(fs::read("/proc/sys/kernel/osrelease").ok()?);
    // (a Vulkan driver of its own may run under Zink: one driver's failure says nothing of another's)
    for name in ["ENZ_GPU_DRIVER", "VK_ICD_FILENAMES"] {
        if let Some(value) = std::env::var_os(name) {
            hash.update(value.as_encoded_bytes());
        }
    }
    if let Ok(flatpak) = fs::read_to_string("/.flatpak-info") {
        // Includes the exact Platform and graphics extension commits.
        for line in flatpak.lines().filter(|line| {
            line.starts_with("runtime-commit=") || line.starts_with("runtime-extensions=")
        }) {
            hash.update(line);
        }
    } else {
        // The native runtime uses the system EGL/GBM libraries.
        for library in ["/usr/lib/libgbm.so.1", "/usr/lib/libEGL_mesa.so.0"] {
            if let Ok(metadata) = fs::metadata(library) {
                hash.update(metadata.ino().to_le_bytes());
                hash.update(metadata.mtime().to_le_bytes());
                hash.update(metadata.mtime_nsec().to_le_bytes());
            }
        }
    }
    let cache = crate::browser_profile::paths().cache.join("graphics");
    let cache = enzui_security::secure_dir::ensure_private_dir(&cache).ok()?;
    Some(cache.join(format!("{:x}.software", hash.finalize())))
}

#[derive(Default)]
pub(crate) struct FirstFrame {
    baseline: Option<u64>,
    deadline: Option<Instant>,
}

impl FirstFrame {
    pub(crate) fn start(&mut self, frames: u64) {
        self.baseline = Some(frames);
        self.deadline = None;
    }

    pub(crate) fn commit(&mut self, now: Instant) {
        if self.baseline.is_some() {
            self.deadline = Some(now + Duration::from_secs(4));
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(crate) fn waiting(&self) -> bool {
        self.baseline.is_some()
    }

    pub(crate) fn observe(&mut self, frames: u64, now: Instant) -> bool {
        if self.baseline.is_some_and(|baseline| baseline != frames) {
            self.clear();
        }
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.clear();
            return true;
        }
        false
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_frame_retries_once_after_commit_with_a_bounded_wait() {
        let now = Instant::now();
        let mut watch = FirstFrame::default();
        watch.start(4);
        assert!(!watch.observe(4, now + Duration::from_secs(60)));
        watch.commit(now);
        assert!(!watch.observe(4, now + Duration::from_secs(3)));
        assert!(watch.observe(4, now + Duration::from_secs(4)));
        assert!(!watch.observe(4, now + Duration::from_secs(5)));
    }

    #[test]
    fn an_acknowledged_frame_disarms_the_watch() {
        let now = Instant::now();
        let mut watch = FirstFrame::default();
        watch.start(4);
        watch.commit(now);
        assert!(!watch.observe(5, now + Duration::from_secs(8)));
        assert!(watch.deadline().is_none());
    }
}
