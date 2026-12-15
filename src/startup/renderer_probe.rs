use rustix::process::{Pid, WaitOptions, waitpid};
use std::sync::OnceLock;

static PROBE: OnceLock<OnceLock<Result<(), String>>> = OnceLock::new();

pub(crate) fn start() {
    // Older launchers finish the probe before exec. A deferred probe is a child
    // of this process, so only its kernel-reported exit status grants admission.
    let Some(value) = std::env::var_os("ENZIM_WEBKIT_RENDERER_PROBE_PID") else {
        return;
    };
    let result = PROBE.get_or_init(OnceLock::new);
    let pid = value
        .to_str()
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|&pid| pid > 0)
        .and_then(Pid::from_raw);
    let Some(pid) = pid else {
        let _ = result.set(Err("Invalid renderer sandbox probe process ID.".into()));
        return;
    };
    if let Err(error) = std::thread::Builder::new()
        .name("renderer-probe".into())
        .spawn(move || {
            let _ = result.set(probe_status(pid));
            #[cfg(feature = "wpe")]
            enzui_webkit::ffi::wake_native_event_loop();
        })
    {
        let _ = result.set(Err(format!(
            "Could not monitor the renderer sandbox probe: {error}"
        )));
    }
}

fn probe_status(pid: Pid) -> Result<(), String> {
    loop {
        match waitpid(Some(pid), WaitOptions::empty()) {
            Ok(Some((_, status))) if status.exit_status() == Some(0) => return Ok(()),
            Err(rustix::io::Errno::INTR) => continue,
            _ => return Err("Flatpak could not launch an isolated renderer.".into()),
        }
    }
}

#[cfg(feature = "wpe")]
pub(crate) fn finished() -> bool {
    PROBE.get().is_none_or(|result| result.get().is_some())
}

pub(crate) fn wait() -> Result<(), String> {
    PROBE.get().map_or(Ok(()), |result| result.wait().clone())
}

pub(crate) fn failure() -> Option<&'static str> {
    PROBE.get()?.get()?.as_ref().err().map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn only_a_successful_child_exit_grants_admission() {
        for (command, succeeds) in [
            ("exit 0", true),
            ("exit 1", false),
            ("kill -TERM $$", false),
        ] {
            let mut child = Command::new("sh").arg("-c").arg(command).spawn().unwrap();
            let pid = Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
            assert_eq!(probe_status(pid).is_ok(), succeeds);
            assert!(probe_status(pid).is_err());
            assert!(child.wait().is_err(), "child was already reaped");
        }
    }
}
