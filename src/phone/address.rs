//! The address as a phone's narrow bar shows it.

use super::*;

impl App {
    /// The address as the bar shows it. On a phone an address the user isn't editing drops its
    /// `https://` and `www.` (Chrome / Firefox for Android: the padlock already says HTTPS, and the
    /// narrow bar then shows the site and more of the path). Typing replaces it, and an unedited
    /// address still goes by the page's full URL (`address_dirty`).
    pub(crate) fn address_shown(&self) -> std::borrow::Cow<'_, str> {
        if !enzui_widgets::phone::is_phone() || self.address_dirty {
            return self.address.as_str().into();
        }
        if let Some(view) = generated_page(&self.address) {
            return view.into();
        }
        phone_address(&self.address).into()
    }
}

/// A page the browser wrote itself (reader view, page source) names what it is and whose, not
/// its file in the runtime folder: `Reader view · en.wikipedia.org`.
pub(crate) fn generated_page(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let (folder, name) = rest.rsplit_once('/')?;
    if !folder.ends_with("/enzim-browser/source") {
        return None;
    }
    let (kind, rest) = if let Some(rest) = name.strip_prefix("reading-") {
        ("Reader view", rest.strip_suffix(".html")?)
    } else if let Some(rest) = name.strip_prefix("source-of-") {
        ("Page source", rest.strip_suffix(".txt")?)
    } else {
        return None;
    };
    let (host, number) = rest.rsplit_once('-')?;
    number.parse::<u64>().ok()?;
    Some(format!("{kind} · {host}"))
}

fn phone_address(url: &str) -> &str {
    let Some(rest) = url.strip_prefix("https://") else {
        return url;
    };
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    // a bare site shows without its trailing slash
    let rest = rest
        .strip_suffix('/')
        .filter(|r| !r.contains('/'))
        .unwrap_or(rest);
    if rest.is_empty() { url } else { rest }
}

#[cfg(test)]
mod phone_address_tests {
    #[test]
    fn https_sites_show_without_scheme() {
        use super::phone_address as p;
        assert_eq!(
            p("https://en.wikipedia.org/wiki/Budapest"),
            "en.wikipedia.org/wiki/Budapest"
        );
        assert_eq!(p("https://www.youtube.com/"), "youtube.com");
        assert_eq!(p("https://example.com/a/"), "example.com/a/");
        assert_eq!(p("http://example.com/"), "http://example.com/");
        assert_eq!(p("about:blank"), "about:blank");
        assert_eq!(p("https://"), "https://");
    }

    #[test]
    fn generated_pages_name_their_site() {
        use super::generated_page as g;
        assert_eq!(
            g("file:///tmp/enzimweb-runtime/enzim-browser/source/reading-en.wikipedia.org-165.html")
                .as_deref(),
            Some("Reader view · en.wikipedia.org")
        );
        assert_eq!(
            g("file:///run/user/0/enzim-browser/source/source-of-example.com-3.txt").as_deref(),
            Some("Page source · example.com")
        );
        assert_eq!(g("file:///home/me/reading-notes-1.html"), None);
        assert_eq!(g("https://example.com/"), None);
    }
}
