use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

// The SDK provisions this private directory and derives identity from the exact source.
pub(crate) fn seed(cache: &Path, identity: &str, json: &str) -> std::io::Result<()> {
    let Some(bytecode) = crate::filters::native_bytecode(json) else {
        return Ok(());
    };
    let target = cache.join(format!("ContentRuleList-{identity}"));
    if target.try_exists()? {
        return Ok(());
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temporary = cache.join(format!(
        ".bundled-filter-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = file
        .write_all(bytecode)
        .and_then(|()| match fs::hard_link(&temporary, &target) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error),
        });
    let _ = fs::remove_file(temporary);
    // Every reader now uses the copy on disk. The embedded pages that were just read
    // would otherwise stay resident for the whole session: about 20 MiB per rule set.
    let _ = enzui_webkit::ffi::runtime::release_resident_pages(bytecode);
    result
}
