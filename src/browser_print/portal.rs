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

pub(super) async fn print(title: &str, file: &File) -> Result<bool, String> {
    let connection = Connection::session()
        .await
        .map_err(|error| error.to_string())?;
    let sender = connection
        .unique_name()
        .ok_or("The session bus has no unique name.")?;
    let sender = sender.as_str().trim_start_matches(':').replace('.', "_");
    let token = "enzim_browser_print";
    let path = format!("{PATH}/request/{sender}/{token}");
    let request = Proxy::new(&connection, DESKTOP, path.as_str(), REQUEST)
        .await
        .map_err(|error| error.to_string())?;
    let mut responses = request
        .receive_signal("Response")
        .await
        .map_err(|error| error.to_string())?;

    // A PDF is already laid out. A tokenless Print lets the backend apply its dialog settings.
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        ("supported_output_file_formats", Value::from(vec!["pdf"])),
    ]);
    let portal = Proxy::new(&connection, DESKTOP, PATH, PRINT)
        .await
        .map_err(|error| error.to_string())?;
    let handle: OwnedObjectPath = portal
        .call("Print", &("", title, Fd::from(file), options))
        .await
        .map_err(|error| error.to_string())?;
    if handle.as_str() != path {
        return Err("The print portal returned an unexpected request handle.".into());
    }
    let response = responses
        .next()
        .await
        .ok_or("The print portal disconnected.")?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = response
        .body()
        .deserialize()
        .map_err(|error| error.to_string())?;
    match code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(results
            .get("error")
            .and_then(|value| <&str>::try_from(value).ok())
            .unwrap_or("The print portal could not print the document.")
            .to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use zbus::message::Header;
    use zbus::zvariant::OwnedFd;

    struct PrintPortal;

    #[zbus::interface(name = "org.freedesktop.portal.Print")]
    impl PrintPortal {
        async fn print(
            &self,
            #[zbus(connection)] connection: &Connection,
            #[zbus(header)] header: Header<'_>,
            parent: &str,
            title: &str,
            document: OwnedFd,
            options: HashMap<String, OwnedValue>,
        ) -> zbus::fdo::Result<OwnedObjectPath> {
            assert!(parent.is_empty());
            assert!(!options.contains_key("token"));
            let formats = options["supported_output_file_formats"]
                .try_clone()
                .unwrap();
            assert_eq!(Vec::<String>::try_from(formats).unwrap(), ["pdf"]);

            let fd = std::os::fd::OwnedFd::from(document);
            assert_eq!(
                rustix::fs::fcntl_getfl(&fd).unwrap() & rustix::fs::OFlags::ACCMODE,
                rustix::fs::OFlags::RDONLY
            );
            let mut file = File::from(fd);
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, b"%PDF-1.7\n");
            let sender = header.sender().unwrap();
            let component = sender.as_str().trim_start_matches(':').replace('.', "_");
            let token = <&str>::try_from(&options["handle_token"]).unwrap();
            let path =
                OwnedObjectPath::try_from(format!("{PATH}/request/{component}/{token}")).unwrap();
            let code = match title {
                "Accept" => 0u32,
                "Cancel" => 1,
                "Refuse" => 2,
                _ => panic!("unexpected print title"),
            };
            let mut results = HashMap::new();
            if code == 2 {
                results.insert("error", Value::from("No printer is available."));
            }
            connection
                .emit_signal(Some(sender.as_str()), &path, REQUEST, "Response", &(code, results))
                .await?;
            Ok(path)
        }
    }

    #[tokio::test]
    #[ignore = "requires a private session bus on which to serve the desktop portal"]
    async fn print_portal_receives_pdf_and_reports_outcomes() {
        assert!(std::env::var_os("TS_ROOT").is_some());
        let _fixture = zbus::connection::Builder::session()
            .unwrap()
            .name(DESKTOP)
            .unwrap()
            .serve_at(PATH, PrintPortal)
            .unwrap()
            .build()
            .await
            .unwrap();

        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            for (title, expected) in [
                ("Accept", Ok(true)),
                ("Cancel", Ok(false)),
                ("Refuse", Err("No printer is available.".into())),
            ] {
                let file = pdf_file(b"%PDF-1.7\n").unwrap();
                assert_eq!(print(title, &file).await, expected);
            }
        })
        .await
        .expect("print portal did not respond");
    }
}
