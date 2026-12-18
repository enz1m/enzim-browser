//! The phone's page-menu entries (Desktop site, Add to Home screen) and its copy notice.

use super::*;

impl App {
    /// The menu's "Desktop site" check: only on a phone, for a web page.
    pub(crate) fn desktop_site_state(&self) -> Option<bool> {
        let active = self.browser.saved.active;
        let url = &self.browser.saved.tabs[active].url;
        (enzui_widgets::phone::is_phone()
            && self.browser.library.is_none()
            && crate::privacy::Privacy::origin(url).is_some())
        .then(|| self.effective_privacy(active).value_for("desktop", url))
    }
    /// Ask the shell to put the page on show on the Home screen (Command::AddToHome; a private
    /// window's sites stay out of the launcher, checked by the caller)
    pub(crate) fn add_to_home(&mut self) {
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let (title, url) = (tab.title.clone(), tab.url.clone());
        let icon = self.browser.favicons.saved_file(&url);
        // the shell (root) answers on this bus and asks the person before adding
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let sent = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "dev.enzim.Shell1",
                "--object-path",
                "/dev/enzim/Shell1",
                "--method",
                "dev.enzim.Shell1.Web.AddToHome",
            ])
            .arg(quote(&title))
            .arg(quote(&url))
            .arg(quote(
                &icon.map(|p| p.display().to_string()).unwrap_or_default(),
            ))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if sent {
            self.browser.toasts.done("Confirm in your notifications");
        } else {
            self.browser
                .toasts
                .error("home", "The Home screen did not answer.");
        }
    }
    /// The page's address to the phone's share sheet: the browser's own bus can't reach the
    /// shell's, its link socket can (`share-text <address>`, answered `ok`)
    pub(crate) fn share_page(&mut self) {
        use std::io::{BufRead, Write};
        let url = self.browser.saved.tabs[self.browser.saved.active].url.clone();
        let sent = (|| -> std::io::Result<bool> {
            let mut s = std::os::unix::net::UnixStream::connect("/tmp/enzimos-open-link.sock")?;
            s.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
            writeln!(s, "share-text {}", url.replace(['\n', '\r'], ""))?;
            let mut reply = String::new();
            std::io::BufReader::new(s).read_line(&mut reply)?;
            Ok(reply.trim() == "ok")
        })()
        .unwrap_or(false);
        if !sent {
            self.browser.toasts.error("share", "Sharing isn't available.");
        }
    }
    /// A phone says what a copy did (Android: "Copied to clipboard"); a desktop needs no word
    pub(crate) fn phone_copied(&mut self) {
        if enzui_widgets::phone::is_phone() {
            self.browser.toasts.done("Copied");
        }
    }
}
