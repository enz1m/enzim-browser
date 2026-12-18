use iced::futures::StreamExt;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const PRINT: &str = "org.freedesktop.portal.Print";
const REQUEST: &str = "org.freedesktop.portal.Request";

pub(super) fn pdf_file(bytes: &[u8]) -> io::Result<File> {
    let fd = rustix::fs::memfd_create("enzim-browser-print", rustix::fs::MemfdFlags::CLOEXEC)?;
    let mut file = File::from(fd);
    file.write_all(bytes)?;
    File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Why a document did not reach the printer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// No Print portal answers on this desktop.
    Unavailable,
    /// The portal declined, with its reason when it gave one.
    Refused(Option<String>),
    Failed(String),
}

impl From<zbus::Error> for Failure {
    fn from(error: zbus::Error) -> Self {
        match &error {
            zbus::Error::InputOutput(_) | zbus::Error::Address(_) => Self::Unavailable,
            zbus::Error::MethodError(name, ..)
                if matches!(
                    name.as_str(),
                    "org.freedesktop.DBus.Error.ServiceUnknown"
                        | "org.freedesktop.DBus.Error.NameHasNoOwner"
                        | "org.freedesktop.DBus.Error.UnknownMethod"
                        | "org.freedesktop.DBus.Error.UnknownInterface"
                        | "org.freedesktop.DBus.Error.UnknownObject"
                ) || name.starts_with("org.freedesktop.DBus.Error.Spawn.") =>
            {
                Self::Unavailable
            }
            _ => Self::Failed(error.to_string()),
        }
    }
}

pub(super) async fn print(title: &str, file: &File) -> Result<bool, Failure> {
    let connection = Connection::session().await?;
    let sender = connection.unique_name().ok_or(Failure::Unavailable)?;
    let sender = sender.as_str().trim_start_matches(':').replace('.', "_");
    let token = "enzim_browser_print";
    let path = format!("{PATH}/request/{sender}/{token}");
    let request = Proxy::new(&connection, DESKTOP, path.as_str(), REQUEST).await?;
    let mut responses = request.receive_signal("Response").await?;

    // A PDF is already laid out. A tokenless Print lets the backend apply its dialog settings.
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        ("supported_output_file_formats", Value::from(vec!["pdf"])),
    ]);
    let portal = Proxy::new(&connection, DESKTOP, PATH, PRINT).await?;
    let handle: OwnedObjectPath = portal
        .call("Print", &("", title, Fd::from(file), options))
        .await?;
    if handle.as_str() != path {
        return Err(Failure::Failed(
            "The print dialog gave an unexpected answer.".into(),
        ));
    }
    let response = responses
        .next()
        .await
        .ok_or_else(|| Failure::Failed("The print dialog stopped responding.".into()))?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = response.body().deserialize()?;
    match code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(Failure::Refused(
            results
                .get("error")
                .and_then(|value| <&str>::try_from(value).ok())
                .map(str::trim)
                .filter(|reason| !reason.is_empty())
                .map(str::to_owned),
        )),
    }
}
