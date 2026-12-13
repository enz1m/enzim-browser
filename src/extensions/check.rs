//! Exercise the same native compiler and cache used by the browser. The CLI
//! runs this on the process main thread, which WPE 2.55 requires.
use super::{Entry, Manifest, Plan};
use enzui_webkit::ffi::{
    content_filters::{CompiledContentFilter, ContentFilterStore},
    dispatch_pending_native_events,
    native_task::NativeTask,
};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);

fn wait(task: NativeTask<CompiledContentFilter>) -> Result<CompiledContentFilter, String> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        dispatch_pending_native_events().map_err(|e| e.to_string())?;
        if let Some(result) = task.take_result() {
            return result.map_err(|e| e.to_string());
        }
        if Instant::now() >= deadline {
            return Err("WebKit extension filter check timed out.".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl Manifest {
    pub(crate) fn check_network(&self) -> Result<bool, String> {
        let plan = Plan::compile(&[Entry {
            store: None,
            manifest: self.clone(),
            enabled: true,
            pinned: false,
            grants: Vec::new(),
        }])?;
        let Some(network) = plan.network else {
            return Ok(false);
        };
        let scratch = crate::webview_scratch::SecureScratch::open_for_native_webview()?;
        let store = ContentFilterStore::new(scratch.path().join("extension-rules"))
            .map_err(|e| e.to_string())?;
        let identity = ContentFilterStore::identifier_for(&network).map_err(|e| e.to_string())?;
        let built = wait(
            store
                .compile(&network, TIMEOUT)
                .map_err(|e| e.to_string())?,
        )?;
        let loaded = wait(store.load(&identity, TIMEOUT).map_err(|e| e.to_string())?)?;
        if built.identifier() != &identity || loaded.identifier() != &identity {
            return Err("WebKit returned a different extension filter identity.".into());
        }
        Ok(true)
    }
}
