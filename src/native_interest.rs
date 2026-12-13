#![cfg(feature = "wpe")]

use enzui_core::native_loop::Interest;
use enzui_webkit::ffi::NativeInterest;
use std::time::{Duration, Instant};

use enzui_webview::gpu::GpuStatus;

#[derive(Default)]
pub(crate) struct BackgroundMemory {
    hidden: bool,
    due: Option<Instant>,
}

impl BackgroundMemory {
    pub(crate) fn visibility(&mut self, visible: bool, now: Instant) {
        let hidden = !visible;
        if self.hidden != hidden {
            self.hidden = hidden;
            self.due = self.hidden.then_some(now + Duration::from_secs(60));
        }
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.due
    }

    pub(crate) fn take_due(&mut self, now: Instant, busy: bool) -> bool {
        if !self.hidden || self.due.is_none_or(|due| now < due) {
            return false;
        }
        self.due = Some(now + Duration::from_secs(if busy { 60 } else { 120 }));
        !busy
    }
}

// The headless presenter still completes compositor frames after GPU import is
// unavailable. Those completions must refresh the retained software image too.
pub(crate) fn snapshot_pending(
    visible: bool,
    gpu: bool,
    sampled: Option<u64>,
    acknowledged: u64,
) -> bool {
    visible && !gpu && sampled != Some(acknowledged)
}

pub(crate) fn import_pending(status: &GpuStatus) -> bool {
    matches!(status, GpuStatus::Pending | GpuStatus::Writing)
}

pub(crate) fn publication_deadline(
    deferred: Option<Instant>,
    pending: bool,
    frame_ready: bool,
    now: Instant,
) -> Option<Instant> {
    if frame_ready {
        return Some(now);
    }
    #[cfg(feature = "benchmark")]
    {
        static EAGER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *EAGER.get_or_init(|| {
            std::env::var_os("ENZUI_BENCH_EAGER_PUBLICATION").is_some_and(|value| value == "1")
        }) {
            return if pending { Some(now) } else { deferred };
        }
    }
    deferred.or_else(|| pending.then_some(now))
}

/// When a page task needs the owner thread: its publication (held back only by
/// an input batch, see [`publication_deadline`]) or its own timers (favicons,
/// clipboard polling, download checks), whichever is first. A timer is a wake
/// of its own: it must not hold back a page event that is waiting, such as a
/// window asking to close.
pub(crate) fn worker_deadline(
    input_due: Option<Instant>,
    timers: Option<Instant>,
    pending: bool,
    frame_ready: bool,
    now: Instant,
) -> Option<Instant> {
    publication_deadline(input_due, pending, frame_ready, now)
        .into_iter()
        .chain(timers)
        .min()
}

pub(crate) fn gpu_import_deadline(
    status: Option<GpuStatus>,
    negotiating_until: Option<Instant>,
    visible: bool,
    now: Instant,
) -> Option<Instant> {
    if !visible {
        None
    } else if status.as_ref().is_some_and(import_pending) {
        Some(negotiating_until.unwrap_or(now + Duration::from_millis(50)))
    } else if status == Some(GpuStatus::Imported) {
        None
    } else {
        negotiating_until
    }
}

pub(crate) fn compose(
    native: NativeInterest,
    input_due: Option<Instant>,
    import_due: Option<Instant>,
    now: Instant,
) -> Interest {
    let mut interest = Interest::new();
    for (fd, events) in native.descriptors {
        interest = interest.descriptor(fd, events);
    }
    if let Some(timeout) = native.timeout {
        interest = interest.deadline(now + timeout);
    }
    if let Some(due) = input_due {
        interest = interest.deadline(due);
    }
    if let Some(due) = import_due {
        // Renderer import status can change without a native descriptor event.
        let poll_due = now + Duration::from_millis(50);
        let due = if due <= now {
            poll_due
        } else {
            due.min(poll_due)
        };
        interest = interest.deadline(due);
    }
    interest
}
