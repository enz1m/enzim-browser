//! A small window for one sign-in, asked for by another program with
//! `--sign-in-window URL`.
//!
//! It is a process of its own. No profile is opened, read or written: storage
//! is ephemeral, and the few files the browser needs lie in a private
//! temporary directory that is removed at the end. The caller gets an exit
//! status and nothing else. While its end of our standard input is open, the
//! window stays; closing it closes the window.

use crate::browser::{
    Command, Panel, actions::ActionCommand, appearance_ui::AppearanceCommand,
    credentials_ui::CredentialCommand, shields::ShieldCommand,
};
use crate::webview_scratch::SecureScratch;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

pub(crate) const ARGUMENT: &str = "--sign-in-window";
/// The exit status after the person closed the window.
const CLOSED_BY_PERSON: i32 = 10;
const LONGEST_ADDRESS: usize = 8192;

static ADDRESS: OnceLock<String> = OnceLock::new();
static STORAGE: Mutex<Option<SecureScratch>> = Mutex::new(None);
static CLOSED_BY_CALLER: AtomicBool = AtomicBool::new(false);

/// The address asked for: `None` without the argument, an error when anything
/// but one acceptable address follows it.
pub(crate) fn requested(args: &[String]) -> Option<Result<String, String>> {
    if !args.iter().skip(1).any(|arg| arg == ARGUMENT) {
        return None;
    }
    Some(match args {
        [_, argument, address] if argument == ARGUMENT => accepted(address).ok_or_else(|| {
            format!("{ARGUMENT} takes one https address, or an http address on this computer.")
        }),
        _ => Err(format!("{ARGUMENT} takes one address and no other option.")),
    })
}

/// `address` when a sign-in may start there: an https site, or a page a
/// program on this computer serves for its own sign-in.
fn accepted(address: &str) -> Option<String> {
    if address.len() > LONGEST_ADDRESS || address.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(address).ok()?;
    let reachable = match url.scheme() {
        "https" => url.host_str().is_some(),
        "http" => crate::browser::local::loopback_origin(address).is_some(),
        _ => false,
    };
    (reachable && url.username().is_empty() && url.password().is_none()).then(|| url.into())
}

/// Opens the temporary directory that takes the place of a profile.
pub(crate) fn prepare(address: String) -> Result<std::path::PathBuf, String> {
    let runtime = enzui_core::runtime_dir::runtime_dir()
        .map_err(|error| format!("No private directory for the window: {error}"))?;
    let scratch = SecureScratch::open_under_root(&runtime, "sign-in-window")?;
    let path = scratch.path().to_path_buf();
    *STORAGE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(scratch);
    ADDRESS
        .set(address)
        .map_err(|_| "A sign-in window is already open.".to_owned())?;
    Ok(path)
}

/// The address this process was started for.
pub(crate) fn address() -> Option<&'static str> {
    ADDRESS.get().map(String::as_str)
}

/// Removes what the window stored. `Some` is the status to exit with.
pub(crate) fn finish() -> Option<i32> {
    address()?;
    drop(
        STORAGE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take(),
    );
    Some(if CLOSED_BY_CALLER.load(Ordering::Relaxed) {
        0
    } else {
        CLOSED_BY_PERSON
    })
}

/// Yields once the caller closed its end of our standard input. Started from
/// a terminal or without a pipe, it never does.
pub(crate) fn caller_done() -> impl iced::futures::Stream<Item = ()> {
    use iced::futures::StreamExt as _;
    use rustix::fs::FileType;
    let (send, receive) = iced::futures::channel::oneshot::channel();
    let piped = rustix::fs::fstat(std::io::stdin()).is_ok_and(|stat| {
        matches!(
            FileType::from_raw_mode(stat.st_mode),
            FileType::Fifo | FileType::Socket
        )
    });
    if piped {
        let _ = std::thread::Builder::new()
            .name("sign-in-caller".into())
            .spawn(move || {
                let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
                CLOSED_BY_CALLER.store(true, Ordering::Relaxed);
                let _ = send.send(());
            });
    }
    iced::futures::stream::once(receive).filter_map(|done| std::future::ready(done.ok()))
}

/// Whether `command` belongs to signing in. Everything that keeps, opens or
/// sends something outside the window is left out.
pub(crate) fn allows(command: &Command) -> bool {
    use Command as C;
    match command {
        C::Appearance(command) => matches!(
            command,
            AppearanceCommand::AddressHover(_)
                | AppearanceCommand::Backdrop(_)
                | AppearanceCommand::Rounding(_)
        ),
        C::Action(command) => matches!(command, ActionCommand::Cut | ActionCommand::HardReload),
        C::Credential(command) => matches!(
            command,
            CredentialCommand::PasskeyAdvance
                | CredentialCommand::PasskeyUse(_)
                | CredentialCommand::PasskeyCreate
                | CredentialCommand::PasskeyCancel
        ),
        // A page loads once its content rules are ready.
        C::Shields(command) => {
            matches!(
                command,
                ShieldCommand::Prepared(..) | ShieldCommand::Ready(..)
            )
        }
        C::Panel(panel) => matches!(panel, Panel::None | Panel::Security),
        C::Prompt(_)
        | C::Permission(_)
        | C::Notifications(_)
        | C::MaintenancePoll
        | C::Toast(_)
        | C::Window(_)
        | C::FilesChosen(..)
        | C::Context(_)
        | C::Pointer(_)
        | C::Viewport(_)
        | C::Reload
        | C::Stop
        | C::CopyText(_)
        | C::CopySelection
        | C::Paste
        | C::Edit(_)
        | C::AnswerOption(_)
        | C::AnswerDialog(_)
        | C::PromptText(_)
        | C::Modal(_)
        | C::QuestionFocus(_)
        | C::Dismiss
        | C::Escape
        | C::Submit
        | C::CloseUnanswered
        | C::CloseWindow
        | C::Color(_)
        | C::Date(_)
        | C::SoundBeat
        | C::Minimize
        | C::Maximize
        | C::Exit
        | C::Input(_)
        | C::Pdf(_)
        | C::PdfReady(..)
        | C::Zoom(_)
        | C::ZoomTo(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_window_takes_one_safe_address() {
        let request = |args: &[&str]| {
            requested(
                &std::iter::once("enzim-browser")
                    .chain(args.iter().copied())
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        assert!(request(&["https://id.example/"]).is_none());
        for good in [
            "https://id.example/authorize?state=1",
            "http://127.0.0.1:4711/onboarding",
            "http://localhost:4711/onboarding",
        ] {
            assert_eq!(request(&[ARGUMENT, good]), Some(Ok(good.into())));
        }
        for bad in [
            &[ARGUMENT] as &[&str],
            &[ARGUMENT, "http://id.example/"],
            &[ARGUMENT, "http://192.168.1.1/"],
            &[ARGUMENT, "https://id.example@evil.example/"],
            &[ARGUMENT, "file:///etc/passwd"],
            &[ARGUMENT, "enzim://settings"],
            &[ARGUMENT, "https://id.example/", "--profile"],
            &["--profile", "Work", ARGUMENT, "https://id.example/"],
        ] {
            assert!(
                request(bad).is_some_and(|result| result.is_err()),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_sign_in_window_only_signs_in() {
        for command in [
            Command::Navigate("https://other.example/".into()),
            Command::ExternalVisit("https://other.example/".into()),
            Command::New,
            Command::NewWindow,
            Command::Bookmark,
            Command::TrustCertificate,
            Command::Panel(Panel::Settings),
        ] {
            assert!(!allows(&command), "{command:?}");
        }
        assert!(allows(&Command::Reload));
        let load = crate::webview_native::BrowserAction::Navigate("https://id.example/".into());
        assert!(allows(&Command::Shields(ShieldCommand::Ready(
            1,
            load,
            Err(String::new())
        ))));
    }
}
