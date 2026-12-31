//! The line that says which site sees the screen, with the button that ends
//! it. It sits above the page in every view of the window and names the sharing
//! tab's site whichever tab is open. A fullscreen page keeps the whole screen,
//! as it is often what is being shown: there the line comes when the pointer
//! touches the top edge.

use super::*;
use enzui_theme::text_scale::ui_px;
use enzui_webkit::web::ViewId;
use enzui_widgets::button::{ButtonKind, ButtonSize, enz_button};
use iced::widget::{Space, column, container, mouse_area, rich_text, row, span, stack};
use std::collections::BTreeMap;

/// How near the top edge of a fullscreen page the pointer brings the line, and
/// how far below it the pointer sends the line away, unless it is on the line.
const EDGE: f32 = 2.0;
const AWAY: f32 = 120.0;

#[derive(Default)]
pub(crate) struct Sharing {
    /// The tabs whose pages see the screen, each with the view that does and its
    /// site. A tab can get another view, whose page did not ask.
    tabs: BTreeMap<u64, (ViewId, String)>,
    /// The site last allowed to see the screen in a tab.
    allowed: BTreeMap<u64, String>,
    /// The line is on show over a fullscreen page.
    peeking: bool,
    /// The pointer is on that line.
    hovered: bool,
}

impl Sharing {
    pub(super) fn allowed(&mut self, tab: u64, site: String) {
        self.allowed.insert(tab, site);
    }
    pub(super) fn start(&mut self, tab: u64, page: (ViewId, String)) {
        self.tabs.insert(tab, page);
    }
    pub(super) fn end(&mut self, tab: u64) -> Option<(ViewId, String)> {
        self.tabs.remove(&tab)
    }
    pub(super) fn tab_closed(&mut self, tab: u64) {
        self.tabs.remove(&tab);
        self.allowed.remove(&tab);
    }
    pub(super) fn replace_key(&mut self, old: u64, new: u64) {
        if let Some(page) = self.tabs.remove(&old) {
            self.tabs.insert(new, page);
        }
        if let Some(site) = self.allowed.remove(&old) {
            self.allowed.insert(new, site);
        }
    }
}

impl App {
    /// A tab's page started or stopped seeing the screen.
    pub(super) fn tab_captures(&mut self, key: u64, capturing: bool) {
        if !capturing {
            self.browser.sharing.end(key);
        } else if let Some(index) = self.browser.saved.tabs.iter().position(|t| t.key == key)
            && let Some(view) = self.tab_view(index)
        {
            let site = self.browser.sharing.allowed.get(&key).cloned();
            let site = site.unwrap_or_else(|| site_of(&self.browser.saved.tabs[index].url));
            self.browser.sharing.start(key, (view, site));
        }
        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
    }
    pub(super) fn stop_sharing(&mut self, key: u64) {
        let index = self.browser.saved.tabs.iter().position(|t| t.key == key);
        // The line goes when the engine says that the page sees nothing more.
        if !index.is_some_and(|index| self.tab_action(index, BrowserAction::StopDisplayCapture)) {
            self.browser.sharing.end(key);
        }
    }
    pub(super) fn sharing_pointer(&mut self, point: iced::Point) {
        let sharing = &mut self.browser.sharing;
        let peeking = !sharing.tabs.is_empty()
            && self.browser.fullscreen.on()
            && (point.y <= if sharing.peeking { AWAY } else { EDGE }
                || sharing.peeking && sharing.hovered);
        sharing.hovered &= peeking;
        if sharing.peeking != peeking {
            sharing.peeking = peeking;
            self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
        }
    }
    pub(super) fn sharing_hovered(&mut self, hovered: bool) {
        self.browser.sharing.hovered = hovered;
        self.sharing_pointer(self.browser.pointer);
    }
    /// The view that shows the tab's page now.
    fn tab_view(&self, index: usize) -> Option<ViewId> {
        if index == self.browser.saved.active {
            self.webview.borrow().live_view
        } else {
            self.browser
                .sleeping
                .get(index)?
                .as_ref()?
                .host
                .borrow()
                .live_view
        }
    }
    /// The page with the lines above it, or over a fullscreen page. The page
    /// keeps its place in the tree, so a line that comes or goes leaves it be.
    pub(super) fn with_sharing_lines<'a>(
        &'a self,
        page: Element<'a, Message>,
        fullscreen: bool,
    ) -> Element<'a, Message> {
        let nothing = || Space::new().height(0).into();
        let (above, over) = if fullscreen {
            let lines = self.browser.sharing.peeking.then(|| self.sharing_lines());
            let lines = lines.flatten().map(|lines| {
                let lines = mouse_area(lines)
                    .on_enter(c(Command::SharingHovered(true)))
                    .on_exit(c(Command::SharingHovered(false)));
                iced::widget::opaque(lines)
            });
            (None, lines)
        } else {
            (self.sharing_lines(), None)
        };
        stack![
            column![
                above.unwrap_or_else(nothing),
                container(page).height(Length::Fill)
            ],
            over.unwrap_or_else(nothing),
        ]
        .into()
    }
    /// One line for every tab that shares, or nothing.
    fn sharing_lines(&self) -> Option<Element<'_, Message>> {
        let browser = &self.browser;
        let mut lines = browser
            .saved
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| {
                let (view, site) = browser.sharing.tabs.get(&tab.key)?;
                (self.tab_view(index) == Some(*view)).then_some((tab.key, site))
            })
            .map(|(tab, site)| sharing_line(tab, site))
            .peekable();
        lines.peek()?;
        Some(
            container(column(lines).spacing(6))
                .padding([8, 14])
                .width(Length::Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(palette(theme).surface_elevated.into()),
                    ..Default::default()
                })
                .into(),
        )
    }
}

fn site_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_owned())
}

/// The words before and after the site's name.
fn words_around_site() -> (String, String) {
    const SITE: &str = "\u{fffc}";
    let mut arguments = enzui_core::localization::Arguments::new();
    arguments.set("site", SITE);
    let words = crate::i18n::localizer()
        .text_with("browser-sharing-with", &arguments)
        .replace(['\u{2068}', '\u{2069}'], "");
    let (before, after) = words.split_once(SITE).unwrap_or((&words, ""));
    (before.to_owned(), after.to_owned())
}

fn sharing_line(tab: u64, site: &str) -> Element<'_, Message> {
    let (before, after) = words_around_site();
    // A long name wraps: its end is what tells one site from another.
    let words = rich_text![
        span(before),
        span(site).font(enzui_theme::text_defaults::font(
            enzui_theme::FontRole::Ui,
            enzui_theme::WeightRung::Semibold,
        )),
        span(after),
    ]
    .on_link_click(iced::never)
    .size(ui_px(13.0))
    .width(Length::Fill)
    .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    row![
        enzui_widgets::icon::enz_icon("monitor")
            .size(icon_px(16.0))
            .tint_theme_tone(enzui_widgets::icon::IconTone::Accent)
            .into_element(),
        words,
        enz_button(
            crate::i18n::tr("browser-sharing-stop"),
            c(Command::StopSharing(tab)),
        )
        .aria_label(crate::i18n::tr("browser-sharing-stop-label"))
        .kind(ButtonKind::Secondary)
        .size(ButtonSize::Sm)
        .into_element(),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sharing_app() -> App {
        let mut app = crate::browser::browser_tests::app();
        let key = app.browser.saved.tabs[0].key;
        app.browser.sharing.allowed(key, "meet.example".into());
        app.tab_captures(key, true);
        assert!(app.sharing_lines().is_some());
        app
    }
    #[test]
    fn a_page_that_takes_the_place_of_a_sharing_one_has_no_line() {
        let mut app = sharing_app();
        app.show_internal_page(crate::browser::InternalPage::New);
        assert!(app.sharing_lines().is_none());

        let mut app = sharing_app();
        let _ = app.browser_command(Command::Close(0));
        assert!(app.sharing_lines().is_none());
        assert!(app.browser.sharing.tabs.is_empty() && app.browser.sharing.allowed.is_empty());
    }
    #[test]
    fn the_line_over_a_fullscreen_page_stays_under_the_pointer() {
        let mut app = sharing_app();
        app.browser.fullscreen.window = true;
        app.sharing_pointer(iced::Point::new(400.0, 0.0));
        app.sharing_hovered(true);
        app.sharing_pointer(iced::Point::new(400.0, AWAY * 3.0));
        assert!(app.browser.sharing.peeking);
        app.browser.pointer = iced::Point::new(400.0, AWAY * 3.0);
        app.sharing_hovered(false);
        assert!(!app.browser.sharing.peeking);
    }
}
