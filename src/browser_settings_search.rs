//! Settings search. Every setting carries the words people use for it, so a
//! query such as "google" finds the search engine and "dark" finds the theme.
//! Matching tolerates prefixes, substrings and small typos.
use super::*;
use iced::widget::{Id, column, container, row, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Appearance,
    Protection,
    Privacy,
    Notifications,
    Passwords,
    Extensions,
    Assistant,
    Profiles,
    Import,
    SiteData,
    Browsing,
    Memory,
    Documents,
    About,
}

impl Section {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Protection => "Privacy",
            Self::Privacy => "Privacy and website compatibility",
            Self::Notifications => "Notifications",
            Self::Passwords => "Passwords",
            Self::Extensions => "Extensions",
            Self::Assistant => "Assistant",
            Self::Profiles => "Browser profiles",
            Self::Import => "Bring your data",
            Self::SiteData => "Website data",
            Self::Browsing => "Browsing",
            Self::Memory => "Memory",
            Self::Documents => "Documents & privacy",
            Self::About => "About",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Protection => "protection",
            Self::Privacy => "privacy",
            Self::Notifications => "notifications",
            Self::Passwords => "passwords",
            Self::Extensions => "extensions",
            Self::Assistant => "assistant",
            Self::Profiles => "profiles",
            Self::Import => "import",
            Self::SiteData => "site-data",
            Self::Browsing => "browsing",
            Self::Memory => "memory",
            Self::Documents => "documents",
            Self::About => "about",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Appearance => "palette",
            Self::Protection | Self::Privacy => "shield-check",
            Self::Notifications => "bell",
            Self::Passwords => "key-round",
            Self::Extensions => "puzzle",
            Self::Assistant => "sparkles",
            Self::Profiles => "users-round",
            Self::Import => "download",
            Self::SiteData => "cookie",
            Self::Browsing => "globe",
            Self::Memory => "memory-stick",
            Self::Documents => "file-text",
            Self::About => "info",
        }
    }
    const ALL: [Self; 14] = [
        Self::Appearance,
        Self::Protection,
        Self::Privacy,
        Self::Notifications,
        Self::Passwords,
        Self::Extensions,
        Self::Assistant,
        Self::Profiles,
        Self::Import,
        Self::SiteData,
        Self::Browsing,
        Self::Memory,
        Self::Documents,
        Self::About,
    ];
    /// The section an `enzim://settings/<key>` address opens at.
    pub(crate) fn from_url(url: &str) -> Option<Self> {
        let key = url.strip_prefix("enzim://settings/")?.trim_end_matches('/');
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
    pub(crate) fn anchor(self) -> Id {
        Id::from(format!("settings-section-{}", self.key()))
    }
}

/// The icon of the row a result points to, so the two can be matched by eye.
fn row_icon(section: Section, title: &str) -> &'static str {
    match title {
        "Tab layout" => "panels-top-left",
        "Sidebar position" => "panel-left-right-dashed",
        "Block ads" => "megaphone",
        "Block trackers" => "scan-eye",
        "Allow third-party cookies" | "Cookies and site data" => "cookie",
        "Clean tracking parameters" => "link",
        "JavaScript" => "code",
        "WebGL" => "box",
        "Camera, microphone and WebRTC" => "video",
        "Encrypted media (ClearKey)" => "key-round",
        "Autoplay with sound" => "volume-2",
        "Search engine" => "search",
        "Search suggestions" => "message-circle",
        "Middle-button autoscroll" => "move-vertical",
        "On startup" => "power",
        "Save downloads to" => "folder-down",
        "Ask where to save each download" => "folder-search",
        "Check spelling" => "spell-check",
        "Bookmarks bar" => "bookmark",
        "Browsing history" => "history",
        "Open local network addresses without asking" => "house-wifi",
        "Site permissions" => "shield",
        _ => section.icon(),
    }
}

struct Setting {
    section: Section,
    title: &'static str,
    keywords: &'static [&'static str],
}

const fn s(section: Section, title: &'static str, keywords: &'static [&'static str]) -> Setting {
    Setting {
        section,
        title,
        keywords,
    }
}

use Section as S;
// Keywords are the words people type, not the label: brand names, synonyms,
// the British and American spellings, and the problem the setting solves.
#[rustfmt::skip]
const SETTINGS: &[Setting] = &[
    s(S::Appearance, "Tab layout", &["tabs", "vertical tabs", "sidebar", "top bar", "icons", "tab bar", "layout"]),
    s(S::Appearance, "Sidebar position", &["left", "right", "side", "move sidebar"]),
    s(S::Appearance, "Colours, frame and sizes", &["theme", "dark", "dark mode", "light", "light mode", "night", "color", "colour", "accent", "appearance", "look", "font size", "text size", "zoom", "corners", "transparency", "glass"]),
    s(S::Protection, "Protection level", &["ad blocker", "adblock", "block ads", "trackers", "shields", "strict", "balanced", "blocking", "ublock"]),
    s(S::Privacy, "Block ads", &["adblock", "ad blocker", "advertisements", "ads", "ublock"]),
    s(S::Privacy, "Block trackers", &["tracking", "trackers", "analytics", "fingerprinting"]),
    s(S::Privacy, "Tracking prevention", &["itp", "cross site", "storage", "tracking"]),
    s(S::Privacy, "Allow third-party cookies", &["cookies", "third party", "cross site cookies", "site data", "privacy"]),
    s(S::Privacy, "Clean tracking parameters", &["utm", "fbclid", "gclid", "links", "url", "tracking"]),
    s(S::Privacy, "JavaScript", &["scripts", "js", "disable javascript"]),
    s(S::Privacy, "WebGL", &["3d", "graphics", "gpu", "games"]),
    s(S::Privacy, "Camera, microphone and WebRTC", &["webcam", "mic", "video call", "calls", "webrtc", "media devices"]),
    s(S::Privacy, "Encrypted media (ClearKey)", &["drm", "widevine", "playready", "netflix", "spotify", "eme", "protected content"]),
    s(S::Privacy, "Autoplay with sound", &["autoplay", "video", "audio", "sound", "media", "mute"]),
    s(S::Privacy, "User agent", &["user agent", "ua", "identity", "compatibility", "mobile site", "desktop site", "spoof", "pretend"]),
    s(S::Notifications, "Website notifications", &["notifications", "alerts", "push", "popups", "do not disturb", "bell"]),
    s(S::Passwords, "Passwords and authenticators", &["password", "passwords", "logins", "login", "credentials", "autofill", "authenticator", "2fa", "otp", "totp", "passkeys", "keyring", "vault", "bitwarden", "1password", "keepass", "sign in"]),
    s(S::Extensions, "Extension store", &["extensions", "add ons", "addons", "plugins", "store", "tools", "install"]),
    s(S::Extensions, "Local extensions", &["extension file", "package", "install", "sideload", "json"]),
    s(S::Extensions, "Installed extensions", &["extensions", "add ons", "addons", "plugins", "manage", "enable", "disable", "remove", "turn on", "turn off", "tools"]),
    s(S::Assistant, "Assistant", &["ai", "chat", "llm", "copilot", "model", "chatbot", "artificial intelligence"]),
    s(S::Assistant, "Prefer system AI", &["ai", "local model", "on device"]),
    s(S::Assistant, "System prompt", &["ai", "instructions", "prompt"]),
    s(S::Assistant, "Assistant memory", &["ai", "remember", "memory"]),
    s(S::Assistant, "Access to pages", &["ai", "page content", "read page"]),
    s(S::Assistant, "Link previews", &["ai", "summaries", "hover"]),
    s(S::Assistant, "Use other apps", &["ai", "apps", "tools"]),
    s(S::Assistant, "Panel position", &["ai", "assistant panel", "left", "right"]),
    s(S::Profiles, "Browser profiles", &["profile", "profiles", "accounts", "users", "people", "switch profile", "separate", "work", "personal"]),
    s(S::Import, "Import browser data", &["import", "firefox", "chrome", "chromium", "brave", "zen", "edge", "vivaldi", "migrate", "transfer", "bookmarks", "move"]),
    s(S::SiteData, "Cookies and site data", &["cookies", "site data", "storage", "cache", "clear data", "local storage", "delete cookies", "logged out", "privacy"]),
    s(S::Browsing, "Search engine", &["google", "bing", "duckduckgo", "ddg", "startpage", "ecosia", "brave search", "kagi", "qwant", "yahoo", "default search", "search provider", "address bar"]),
    s(S::Browsing, "Search suggestions", &["autocomplete", "suggest", "address bar", "omnibox", "predictions"]),
    s(S::Browsing, "Middle-button autoscroll", &["scroll", "mouse", "wheel click", "autoscroll"]),
    s(S::Browsing, "On startup", &["startup", "launch", "restore", "session", "reopen tabs", "homepage", "home page", "new tab", "continue where"]),
    s(S::Browsing, "Save downloads to", &["downloads", "download folder", "download location", "directory", "folder"]),
    s(S::Browsing, "Ask where to save each download", &["save as", "ask", "download location", "downloads"]),
    s(S::Browsing, "Check spelling", &["spelling", "spellcheck", "spell check", "dictionary", "language", "typos", "grammar"]),
    s(S::Browsing, "Bookmarks bar", &["bookmarks", "favorites", "favourites", "toolbar"]),
    s(S::Memory, "Background tabs", &["memory", "ram", "performance", "speed", "tab sleeping", "sleeping tabs", "discard", "unload", "battery", "slow"]),
    s(S::Documents, "Preview PDFs automatically", &["pdf", "documents", "viewer", "reader", "open pdf"]),
    s(S::Documents, "Browsing history", &["history", "clear history", "delete history", "visited", "forget"]),
    s(S::Documents, "Open local network addresses without asking", &["lan", "local network", "nas", "router", "192 168", "intranet", "local"]),
    s(S::About, "About", &["version", "license", "source code", "website"]),
    s(S::Documents, "Site permissions", &["permissions", "location", "camera", "microphone", "notifications", "allow", "block", "sites"]),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) section: Section,
    pub(crate) title: String,
    /// Byte ranges of `title` that the query matched.
    pub(crate) marks: Vec<std::ops::Range<usize>>,
    /// The keyword that matched when the title itself did not.
    pub(crate) via: Option<&'static str>,
    score: u32,
}

/// Lower-case words with their byte spans in `s`.
fn words(s: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        match (ch.is_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(at)) => {
                out.push((at, s.get(at..i).unwrap_or_default().to_lowercase()));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Optimal string alignment distance, bounded to short words.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Exact,
    Prefix,
    Inside(usize),
    Typo,
}

/// How well one query term matches one word, and how.
fn term_match(term: &str, word: &str) -> Option<(u32, Kind)> {
    let len = term.chars().count();
    if word == term {
        return Some((100, Kind::Exact));
    }
    if word.starts_with(term) {
        let rest = word.chars().count().saturating_sub(len).min(10);
        return Some((85 - rest as u32, Kind::Prefix));
    }
    if len >= 3
        && let Some(at) = word.find(term)
    {
        return Some((55, Kind::Inside(at)));
    }
    if len >= 4 {
        let allowed = if len >= 7 { 2 } else { 1 };
        let whole = distance(term, word);
        // A typo in a word that is still being typed: "serch" for "search".
        let head: String = word.chars().take(len).collect();
        let partial = if word.chars().count() > len {
            distance(term, &head)
        } else {
            usize::MAX
        };
        let best = whole.min(partial);
        if best <= allowed {
            let penalty = 10 * best as u32 + if whole <= partial { 0 } else { 5 };
            return Some((50 - penalty, Kind::Typo));
        }
    }
    None
}

type Found<'w> = (u32, Kind, &'w (usize, String));

fn best_in<'w>(term: &str, list: &'w [(usize, String)]) -> Option<Found<'w>> {
    list.iter()
        .filter_map(|w| term_match(term, &w.1).map(|(score, kind)| (score, kind, w)))
        .max_by_key(|(score, _, _)| *score)
}

fn rank(query: &str, section: Section, title: &str, keywords: &[&'static str]) -> Option<Hit> {
    let terms: Vec<String> = words(query).into_iter().map(|(_, w)| w).collect();
    if terms.is_empty() {
        return None;
    }
    let title_words = words(title);
    let section_words = words(section.title());
    let keyword_words: Vec<(&'static str, Vec<(usize, String)>)> =
        keywords.iter().map(|k| (*k, words(k))).collect();
    let mut score = 0;
    let mut marks = Vec::new();
    let mut via = None;
    for term in &terms {
        // One- and two-letter terms only count at the start of a word.
        let short = term.chars().count() < 3;
        fn accept(short: bool, found: Option<Found<'_>>) -> Option<Found<'_>> {
            found.filter(|(_, kind, _)| !short || matches!(kind, Kind::Exact | Kind::Prefix))
        }
        let in_title = accept(short, best_in(term, &title_words));
        let in_keyword = keyword_words
            .iter()
            .filter_map(|(k, list)| accept(short, best_in(term, list)).map(|(sc, ..)| (sc, *k)))
            .max_by_key(|(sc, _)| *sc);
        let in_section = accept(short, best_in(term, &section_words));
        let title_score = in_title.map(|(sc, ..)| sc + 20);
        let keyword_score = in_keyword.map(|(sc, _)| sc);
        let section_score = in_section.map(|(sc, ..)| sc.saturating_sub(30).max(1));
        let best = title_score.max(keyword_score).max(section_score)?;
        score += best;
        if let Some((_, kind, (at, word))) = in_title
            && title_score == Some(best)
        {
            let len = term.len();
            marks.push(match kind {
                Kind::Prefix => *at..at + len,
                Kind::Inside(offset) => at + offset..at + offset + len,
                Kind::Exact | Kind::Typo => *at..at + word.len(),
            });
        } else if keyword_score == Some(best)
            && via.is_none()
            && let Some((_, k)) = in_keyword
        {
            via = Some(k);
        }
    }
    let phrase = query.trim().to_lowercase();
    if terms.len() > 1
        && (title.to_lowercase().contains(&phrase) || keywords.iter().any(|k| k.contains(&phrase)))
    {
        score += 50;
    }
    marks.sort_by_key(|r| r.start);
    marks.dedup();
    // A title mark can only come from title bytes, so clamp defensively.
    marks.retain(|r| title.get(r.clone()).is_some());
    Some(Hit {
        section,
        title: title.to_owned(),
        marks,
        via,
        score,
    })
}

/// Matching settings, best first. `extra` adds dynamic entries such as the
/// names of installed extensions.
pub(crate) fn search(query: &str, extra: &[(Section, String)], private: bool) -> Vec<Hit> {
    let mut hits: Vec<Hit> = SETTINGS
        .iter()
        .filter(|s| !(private && s.section == Section::Extensions))
        .filter_map(|s| rank(query, s.section, s.title, s.keywords))
        .chain(
            extra
                .iter()
                .filter(|(section, _)| !(private && *section == Section::Extensions))
                .filter_map(|(section, title)| rank(query, *section, title, &[])),
        )
        .collect();
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.score));
    hits
}

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub(crate) query: String,
    revealed: Option<(Section, Option<String>)>,
    generation: u64,
}

impl State {
    #[cfg(test)]
    pub(crate) fn revealed_section(&self) -> Option<Section> {
        self.revealed.as_ref().map(|(section, _)| *section)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum SettingsCommand {
    Query(String),
    Submit,
    Choose(Section, String),
    Reveal(Section),
    Open(Section),
    Fade(u64),
}

const SEARCH_ID: &str = "settings-search";
const RESULTS_SHOWN: usize = 8;

/// Scrolls the Settings page so a section's top edge sits near the top.
fn scroll_to_section(section: Section) -> Task<Message> {
    use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
    use iced::{Rectangle, Size, Vector};
    struct Find {
        page: Id,
        target: Id,
        page_top: Option<f32>,
        target_top: Option<f32>,
        selected: Option<Rectangle>,
        height: f32,
    }
    impl Operation for Find {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
            if id == Some(&Id::new("settings-selected-row")) {
                self.selected.get_or_insert(bounds);
            }
            if id == Some(&self.target) && self.target_top.is_none() {
                self.target_top = Some(bounds.y);
            }
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            bounds: Rectangle,
            _content: Size,
            _translation: Vector,
            _state: &mut dyn Scrollable,
        ) {
            if id == Some(&self.page) {
                self.page_top = Some(bounds.y);
                self.height = bounds.height;
            }
        }
        fn finish(&self) -> Outcome<()> {
            match (self.page_top, self.target_top) {
                (Some(page), Some(target)) => Outcome::Chain(Box::new(
                    iced::advanced::widget::operation::scrollable::scroll_to(
                        self.page.clone(),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: None,
                            y: Some({
                                let top = self
                                    .selected
                                    .filter(|row| row.y + row.height - target + 56. > self.height)
                                    .map_or(target, |row| row.y);
                                (top - page - 28.0).max(0.0)
                            }),
                        },
                        iced::widget::operation::Animation::Instant,
                    ),
                )),
                _ => Outcome::None,
            }
        }
    }
    iced::advanced::widget::operate(Find {
        page: Id::new("library-document-scroll"),
        target: section.anchor(),
        page_top: None,
        target_top: None,
        selected: None,
        height: 0.,
    })
    .discard()
}

impl App {
    fn settings_extra(&self) -> Vec<(Section, String)> {
        self.browser
            .saved
            .extensions
            .entries()
            .iter()
            .map(|e| (Section::Extensions, e.manifest.name.clone()))
            .collect()
    }

    pub(crate) fn settings_hits(&self) -> Vec<Hit> {
        search(
            &self.browser.settings_search.query,
            &self.settings_extra(),
            self.browser.private,
        )
    }

    /// Focuses the search field and brings it into view.
    pub(crate) fn focus_settings_search(&mut self) -> Task<Message> {
        self.reset_library_scroll();
        focus(SEARCH_ID)
    }

    /// A printable key pressed on the Settings page while nothing has focus
    /// starts a search with that character.
    pub(crate) fn type_into_settings(&mut self, letter: char) -> Task<Message> {
        // The store review replaces the page; it has no search field.
        if letter.is_control()
            || self.browser.panel != Panel::None
            || self.browser.store_request.is_some()
            || self
                .browser
                .extension_review
                .as_ref()
                .is_some_and(|r| r.package.is_some())
        {
            return Task::none();
        }
        let state = &mut self.browser.settings_search;
        if state.query.len() < 96 {
            state.query.push(letter);
        }
        state.revealed = None;
        self.focus_settings_search()
    }

    fn reveal_section(&mut self, section: Section, title: Option<String>) -> Task<Message> {
        let state = &mut self.browser.settings_search;
        state.query.clear();
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        state.revealed = Some((section, title));
        Task::batch([
            scroll_to_section(section),
            Task::perform(
                async { tokio::time::sleep(std::time::Duration::from_millis(2400)).await },
                move |()| c(Command::Settings(SettingsCommand::Fade(generation))),
            ),
        ])
    }

    pub(crate) fn settings_command(&mut self, command: SettingsCommand) -> Task<Message> {
        match command {
            SettingsCommand::Query(query) => {
                if query.len() <= 96 && !query.chars().any(char::is_control) {
                    self.browser.settings_search.query = query;
                    self.browser.settings_search.revealed = None;
                }
                Task::none()
            }
            SettingsCommand::Choose(section, title) => self.reveal_section(section, Some(title)),
            SettingsCommand::Submit => match self.settings_hits().into_iter().next() {
                Some(hit) => self.reveal_section(hit.section, Some(hit.title)),
                None => Task::none(),
            },
            SettingsCommand::Reveal(section) => {
                if self.settings_page_is_open() {
                    self.reveal_section(section, None)
                } else {
                    Task::none()
                }
            }
            SettingsCommand::Open(section) => {
                if self.popup_window {
                    return Task::none();
                }
                self.open_internal_page(InternalPage::Settings);
                self.reveal_section(section, None)
            }
            SettingsCommand::Fade(generation) => {
                let state = &mut self.browser.settings_search;
                if state.generation == generation {
                    state.revealed = None;
                }
                Task::none()
            }
        }
    }

    /// Clears an active query. Escape in the search field calls this first.
    pub(crate) fn clear_settings_search(&mut self) -> bool {
        if self.settings_page_is_open() && !self.browser.settings_search.query.is_empty() {
            self.browser.settings_search.query.clear();
            return true;
        }
        false
    }

    pub(crate) fn settings_search_field(&self) -> Element<'_, Message> {
        let state = &self.browser.settings_search;
        enzui_widgets::search_field::enz_search_field(&state.query, |q| {
            c(Command::Settings(SettingsCommand::Query(q)))
        })
        .placeholder("Search settings")
        .responsive(false)
        .shortcut("Ctrl+F")
        .on_clear(c(Command::Settings(SettingsCommand::Query(String::new()))))
        .on_submit(c(Command::Settings(SettingsCommand::Submit)))
        .id(Id::new(SEARCH_ID))
        .id_prefix("settings-search")
        .into_element()
    }

    /// Whether a section is shown for the current query.
    pub(crate) fn settings_section_visible(&self, hits: &[Hit], section: Section) -> bool {
        self.browser.settings_search.query.trim().is_empty()
            || hits.iter().any(|h| h.section == section)
    }

    pub(crate) fn settings_row<'a>(
        &self,
        section: Section,
        title: &str,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let state = &self.browser.settings_search;
        let selected = state
            .revealed
            .as_ref()
            .is_some_and(|(s, row)| *s == section && row.as_deref() == Some(title));
        let row = container(content)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 3.,
                bottom: 3.,
                right: 4.,
                left: 0.,
            });
        if !selected {
            return row.into();
        }
        row.id(Id::new("settings-selected-row"))
            .style(|theme| iced::widget::container::Style {
                background: Some(palette(theme).accent.scale_alpha(0.18).into()),
                border: iced::border::rounded(8.),
                ..Default::default()
            })
            .into()
    }

    /// Gives a section its scroll anchor, and a ring while a jump reveals it.
    pub(crate) fn settings_anchor<'a>(
        &self,
        section: Section,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let revealed = self
            .browser
            .settings_search
            .revealed
            .as_ref()
            .is_some_and(|(s, _)| *s == section);
        container(content)
            .id(section.anchor())
            // Every section keeps the ring's width, so a reveal moves nothing.
            .padding(2)
            .style(move |theme| {
                let p = palette(theme);
                iced::widget::container::Style {
                    border: if revealed {
                        iced::Border {
                            color: p.focus_ring,
                            width: 2.0,
                            radius: 14.0.into(),
                        }
                    } else {
                        iced::Border {
                            color: iced::Color::TRANSPARENT,
                            width: 2.0,
                            radius: 14.0.into(),
                        }
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    /// The jump list above the filtered sections, or the empty state.
    pub(crate) fn settings_results<'a>(&'a self, hits: &[Hit]) -> Element<'a, Message> {
        let query = self.browser.settings_search.query.trim().to_owned();
        let look = self.look();
        let muted = look.palette.text_muted;
        if hits.is_empty() {
            return container(
                column![
                    glyph("search-x", 28.),
                    text(format!("No settings match “{query}”")).size(16),
                    text("Try another word, such as cookies, search engine or dark mode.")
                        .size(13)
                        .color(muted),
                    enzui_widgets::button::enz_button(
                        "Clear search",
                        c(Command::Settings(SettingsCommand::Query(String::new()))),
                    )
                    .kind(enzui_widgets::button::ButtonKind::Quiet)
                    .id(Id::new("settings-search-clear"))
                    .into_element()
                ]
                .spacing(8)
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding([40, 16])
            .into();
        }
        let accent = look.palette.accent;
        let mut list = column![].spacing(2);
        for hit in hits.iter().take(RESULTS_SHOWN) {
            let mut spans: Vec<iced::advanced::text::Span<'_, ()>> = Vec::new();
            let mut at = 0;
            for mark in &hit.marks {
                if mark.start < at {
                    continue;
                }
                if let Some(plain) = hit.title.get(at..mark.start) {
                    spans.push(iced::widget::span(plain.to_owned()));
                }
                if let Some(found) = hit.title.get(mark.clone()) {
                    spans.push(iced::widget::span(found.to_owned()).color(accent).font(
                        iced::Font {
                            weight: iced::font::Weight::Bold,
                            ..Default::default()
                        },
                    ));
                }
                at = mark.end;
            }
            if let Some(rest) = hit.title.get(at..) {
                spans.push(iced::widget::span(rest.to_owned()));
            }
            let title: Element<'a, Message> = iced::widget::rich_text(spans).size(14).into();
            let detail = match hit.via {
                Some(word) => format!("{} · matches “{word}”", hit.section.title()),
                None => hit.section.title().to_owned(),
            };
            list = list.push(
                enzui_widgets::focus_button::focus_button(
                    row![
                        container(glyph(row_icon(hit.section, &hit.title), 16.)).width(20),
                        column![title, text(detail).size(12).color(muted)].spacing(2),
                        iced::widget::Space::new().width(Length::Fill),
                        glyph("arrow-right", 14.),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                    c(Command::Settings(SettingsCommand::Choose(
                        hit.section,
                        hit.title.clone(),
                    ))),
                )
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 8.,
                    bottom: 8.,
                    left: 14.,
                    right: 10.,
                }),
            );
        }
        let title = match hits.len() {
            1 => "1 matching setting".to_owned(),
            n => format!("{n} matching settings"),
        };
        // Same inset as the anchored sections below it.
        container(
            enzui_widgets::preferences_group::enz_preferences_group(list)
                .title(&title)
                .bordered(true)
                .into_element(),
        )
        .padding(2)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(query: &str) -> Hit {
        search(query, &[], false)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no result for {query}"))
    }

    #[test]
    fn choosing_a_result_marks_only_that_row_until_fade() {
        let mut app = browser_tests::app();
        let _ = app.settings_command(SettingsCommand::Query("search".into()));
        assert!(app.settings_hits().len() > 1);
        assert!(app.browser.settings_search.revealed.is_none());
        let _ = app.settings_command(SettingsCommand::Query("google".into()));
        let _ = app.settings_command(SettingsCommand::Submit);
        let state = &app.browser.settings_search;
        assert_eq!(
            state.revealed,
            Some((Section::Browsing, Some("Search engine".into())))
        );
        let generation = state.generation;
        let _ = app.settings_command(SettingsCommand::Choose(
            Section::Browsing,
            "Bookmarks bar".into(),
        ));
        let _ = app.settings_command(SettingsCommand::Fade(generation));
        let state = &app.browser.settings_search;
        assert_eq!(
            state.revealed,
            Some((Section::Browsing, Some("Bookmarks bar".into())))
        );
        let _ = app.settings_command(SettingsCommand::Fade(state.generation));
        assert!(app.browser.settings_search.revealed.is_none());
    }

    #[test]
    fn brand_and_synonym_words_find_their_settings() {
        for engine in ["google", "bing", "duckduckgo", "Kagi"] {
            let hit = top(engine);
            assert_eq!(hit.title, "Search engine", "{engine}");
            assert_eq!(hit.via, Some(engine_keyword(engine)), "{engine}");
        }
        assert_eq!(top("dark").section, Section::Appearance);
        assert_eq!(top("password").section, Section::Passwords);
        assert_eq!(top("adblock").section, Section::Protection);
        let cookies: Vec<_> = search("cookies", &[], false)
            .into_iter()
            .map(|h| h.title)
            .collect();
        assert!(cookies.contains(&"Allow third-party cookies".to_owned()));
        assert!(cookies.contains(&"Cookies and site data".to_owned()));
    }

    fn engine_keyword(query: &str) -> &'static str {
        match query {
            "google" => "google",
            "bing" => "bing",
            "duckduckgo" => "duckduckgo",
            _ => "kagi",
        }
    }

    #[test]
    fn typos_prefixes_and_substrings_match() {
        assert_eq!(top("serch engin").title, "Search engine");
        assert_eq!(top("pasword").section, Section::Passwords);
        assert!(top("cokies").title.contains("ookies"));
        assert_eq!(top("notif").title, "Website notifications");
        assert_eq!(top("spel").title, "Check spelling");
        assert!(
            search("loads", &[], false)
                .iter()
                .any(|h| h.title == "Save downloads to")
        );
        assert!(search("qqqzzz", &[], false).is_empty());
        // Two letters only match the start of a word.
        assert!(
            search("ab", &[], false)
                .iter()
                .all(|h| h.title != "Tab layout")
        );
    }

    #[test]
    fn marks_cover_the_matched_title_text() {
        let hit = top("sear");
        assert_eq!(hit.title, "Search engine");
        assert_eq!(hit.marks, vec![0..4]);
        let hit = top("third cookies");
        assert_eq!(hit.title, "Allow third-party cookies");
        assert_eq!(
            hit.marks
                .iter()
                .map(|m| hit.title.get(m.clone()).unwrap_or_default())
                .collect::<Vec<_>>(),
            ["third", "cookies"]
        );
    }

    #[test]
    fn installed_extensions_are_searchable_outside_private_windows() {
        let extra = [(Section::Extensions, "SkipSponsor".to_owned())];
        assert_eq!(search("skipsp", &extra, false)[0].title, "SkipSponsor");
        assert!(search("skipsp", &extra, true).is_empty());
        assert!(search("extensions", &[], true).is_empty());
    }

    #[test]
    fn settings_addresses_name_a_section() {
        assert_eq!(
            Section::from_url("enzim://settings/extensions"),
            Some(Section::Extensions)
        );
        assert_eq!(Section::from_url("enzim://settings/nothing"), None);
        assert_eq!(
            InternalPage::from_url("enzim://settings/extensions"),
            Some(InternalPage::Settings)
        );
    }
}
