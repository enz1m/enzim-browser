//! The phone's tab switcher: a grid of cards, each a picture of its page under its title and
//! close button, the way phone browsers show tabs (Chrome's and Safari's grids). It takes the
//! page's place; a tap opens a tab, the cross closes it, a long press offers its menu (pin,
//! move, group, close others …). Pictures are taken when the switcher opens (the page on show)
//! and kept in the cache (`tab-pictures/<key>.jpg`, not for private windows), so they outlast a
//! restart; a tab never pictured shows its icon instead.

use super::*;
use enzui_widgets::pressable::{PressableStyle, enz_pressable};
use iced::widget::{Space, column, container, row, text};

/// A card's picture height, in logical pixels (the picture is 4:5, cropped from the top).
const PICTURE_HEIGHT: f32 = 196.0;
/// The switcher's scroll view.
const GRID_ID: &str = "phone-tab-grid";
/// A card's whole height: its title bar, its picture and its border.
const CARD_HEIGHT: f32 = 42.0 + PICTURE_HEIGHT + 4.0;

impl App {
    /// The tabs in the order the tab list shows them: pinned first, then the strip, a group's
    /// tabs where the group stands.
    pub(super) fn phone_tab_order(&self) -> Vec<usize> {
        let tabs = &self.browser.saved.tabs;
        let mut order: Vec<usize> = (0..tabs.len()).filter(|&i| tabs[i].pinned).collect();
        for entry in self.browser.strip_order() {
            match entry {
                TabStripEntry::Tab(key) => {
                    if let Some(i) = tabs.iter().position(|t| t.key == key) {
                        order.push(i);
                    }
                }
                TabStripEntry::Group(g) => order.extend(
                    (0..tabs.len()).filter(|&i| !tabs[i].pinned && tabs[i].group == Some(g)),
                ),
            }
        }
        // anything the strip does not name still shows (never lose a tab from view)
        for i in 0..tabs.len() {
            if !order.contains(&i) {
                order.push(i);
            }
        }
        order
    }

    fn phone_tab_icon(&self, i: usize, size: f32) -> Element<'_, Message> {
        let tab = &self.browser.saved.tabs[i];
        let symbol = if self.browser.pdf_requests.contains_key(&tab.key) {
            Some("file-text")
        } else {
            InternalPage::from_url(&tab.url).map(InternalPage::icon)
        };
        if let Some(symbol) = symbol {
            container(glyph(symbol, size)).width(size).height(size).into()
        } else if let Some(handle) = tab
            .favicon
            .clone()
            .or_else(|| self.browser.favicons.get(&tab.url))
        {
            iced::widget::image(handle).width(size).height(size).into()
        } else {
            container(glyph("globe", size)).width(size).height(size).into()
        }
    }

    fn phone_tab_card(&self, i: usize) -> Element<'_, Message> {
        let tab = &self.browser.saved.tabs[i];
        let p = self.look().palette.clone();
        let active = self.browser.library.is_none() && i == self.browser.saved.active;
        let mut title = row![self.phone_tab_icon(i, 16.0)]
            .spacing(8)
            .align_y(iced::Alignment::Center);
        if let Some(g) = tab.group {
            let ink = group_ink(g, p.is_dark());
            title = title.push(
                container(Space::new().width(8).height(8)).style(move |_| container::Style {
                    background: Some(ink.into()),
                    border: iced::Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }
        title = title.push(
            text(if tab.title.is_empty() {
                site_name(&tab.url)
            } else {
                tab.title.clone()
            })
            .size(13)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .width(Length::Fill),
        );
        let corner: Element<'_, Message> = if tab.pinned {
            container(glyph("pin", 14.0))
                .center_x(40)
                .center_y(40)
                .into()
        } else {
            ink_icon(
                "x",
                &format!("Close {}", tab.title),
                c(Command::AskClose(i)),
                40.0,
                16.0,
            )
        };
        let header = row![title, corner]
            .spacing(2)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 12.0,
            })
            .height(42)
            .align_y(iced::Alignment::Center);
        let picture: Element<'_, Message> = match self.browser.thumbnails.get(&tab.key) {
            Some(handle) => iced::widget::image(handle.clone())
                .content_fit(iced::ContentFit::Cover)
                .width(Length::Fill)
                .height(PICTURE_HEIGHT)
                .into(),
            None => container(
                column![
                    self.phone_tab_icon(i, 32.0),
                    text(crate::browser::phone::generated_page(&tab.url).unwrap_or_else(|| site_name(&tab.url)))
                        .size(12)
                        .color(p.text_muted)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .ellipsis(iced::widget::text::Ellipsis::End),
                ]
                .spacing(10)
                .align_x(iced::Alignment::Center),
            )
            .center_x(Length::Fill)
            .center_y(PICTURE_HEIGHT)
            .padding([0, 12])
            .style({
                let ground = p.surface_alt;
                move |_| container::Style {
                    background: Some(ground.into()),
                    ..Default::default()
                }
            })
            .into(),
        };
        let edge = if active { p.accent } else { p.border };
        let card = container(column![header, picture])
            .width(Length::Fill)
            .height(CARD_HEIGHT)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(p.surface_elevated.into()),
                border: iced::Border {
                    radius: 16.0.into(),
                    width: if active { 2.0 } else { 1.0 },
                    color: edge,
                },
                ..Default::default()
            });
        let card = enz_pressable(card.into(), c(Command::Select(i)))
            .style(PressableStyle::Plain)
            .aria_label(tab.title.clone())
            .selected(active)
            .width(Length::Fill)
            .into_element();
        let card = enzui_widgets::context_target::enz_context_target(card, move |point| {
            c(Command::TabContext(i, point))
        })
        .width(Length::Fill)
        .height(CARD_HEIGHT)
        .into_element();
        // a card swiped sideways closes its tab, as phone browsers' cards do (a pinned one stays)
        if tab.pinned {
            card
        } else {
            crate::phone_swipe::swipe_bar(card, move |_| c(Command::AskClose(i)))
        }
    }

    /// The phone's tab switcher, in the page's place.
    pub(super) fn phone_tab_grid(&self) -> Element<'_, Message> {
        let order = self.phone_tab_order();
        let count = order.len();
        let new_tab = enzui_widgets::button::enz_button("New tab".to_owned(), c(Command::New))
            .icon("plus")
            .kind(enzui_widgets::button::ButtonKind::Accent)
            .size(enzui_widgets::button::ButtonSize::Md)
            .into_element();
        let header = row![
            text(if count == 1 {
                "1 tab".to_owned()
            } else {
                format!("{count} tabs")
            })
            .size(17),
            Space::new().width(Length::Fill),
            self.tab_library_actions(false),
            new_tab,
        ]
        .spacing(6)
        .padding([6, 8])
        .align_y(iced::Alignment::Center);
        let mut grid = column![].spacing(10).padding(iced::Padding {
            top: 4.0,
            right: 8.0,
            bottom: 16.0,
            left: 8.0,
        });
        for pair in order.chunks(2) {
            let second: Element<'_, Message> = match pair.get(1) {
                Some(&j) => self.phone_tab_card(j),
                None => Space::new().width(Length::Fill).into(),
            };
            grid = grid.push(row![self.phone_tab_card(pair[0]), second].spacing(10));
        }
        column![
            header,
            enzui_widgets::scroll_view::enz_scrollable(grid)
                .id(iced::widget::Id::new(GRID_ID))
                .height(Length::Fill)
        ]
        .height(Length::Fill)
        .into()
    }

    /// Scroll the switcher to the tab on show, as it opens.
    pub(super) fn reveal_active_tab_card(&self) -> Task<Message> {
        let row = self
            .phone_tab_order()
            .iter()
            .position(|&i| i == self.browser.saved.active)
            .unwrap_or(0)
            / 2;
        iced::widget::operation::scroll_to(
            iced::widget::Id::new(GRID_ID),
            iced::widget::operation::AbsoluteOffset {
                x: None,
                y: Some((row as f32 * (CARD_HEIGHT + 10.0) - 40.0).max(0.0)),
            },
            iced::widget::operation::Animation::Instant,
        )
    }

    /// The tab switcher's button: the number of tabs in a rounded square, as phone browsers
    /// show it.
    pub(super) fn phone_tabs_button(&self) -> Element<'_, Message> {
        let count = self.browser.saved.tabs.len();
        let p = self.look().palette.clone();
        let open = self.browser.tabs_open;
        let badge = container(
            text(if count > 99 { "∞".to_owned() } else { count.to_string() })
                .size(12)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..iced::Font::DEFAULT
                }),
        )
        .center_x(22)
        .center_y(22)
        .style(move |_| container::Style {
            text_color: Some(if open { p.on_accent() } else { p.text }),
            background: open.then(|| p.accent.into()),
            border: iced::Border {
                radius: 6.0.into(),
                width: 1.8,
                color: if open { p.accent } else { p.text },
            },
            ..Default::default()
        });
        enz_pressable(
            container(badge).center_x(48).center_y(48).into(),
            c(Command::ToggleTabs),
        )
        .style(PressableStyle::Plain)
        .aria_label(if open {
            "Hide tabs".to_owned()
        } else {
            format!("Show tabs ({count})")
        })
        .into_element()
    }

    /// Pull to refresh: while letting go would reload the page, a pill at its top says so.
    pub(super) fn pull_refresh_over<'a>(&self, page: Element<'a, Message>) -> Element<'a, Message> {
        if !self.browser.pull_refresh {
            return page;
        }
        let p = self.look().palette.clone();
        let pill = container(
            row![glyph("rotate-cw", 16.0), text("Release to refresh").size(13)]
                .spacing(8)
                .align_y(iced::Alignment::Center),
        )
        .padding([8, 14])
        .style(move |_| container::Style {
            text_color: Some(p.on_accent()),
            background: Some(p.accent.into()),
            border: iced::Border {
                radius: 18.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        iced::widget::stack![
            page,
            container(pill)
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 14.0,
                    ..Default::default()
                })
                .align_x(iced::Alignment::Center)
        ]
        .into()
    }

    /// Ask the page on show for its card picture (the switcher is opening).
    pub(super) fn capture_tab_thumbnail(&mut self) -> Task<Message> {
        if self.browser.library.is_some()
            || InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                .is_some()
            || self.webview.borrow().live_view.is_none()
        {
            return Task::none();
        }
        let key = self.browser.saved.tabs[self.browser.saved.active].key;
        let (job, receiver) = crate::native_jobs::Job::new();
        self.submit_browser_action(BrowserAction::Thumbnail(job));
        Task::perform(crate::native_jobs::receive(receiver), move |reply| {
            c(Command::Thumbnail(
                key,
                match reply {
                    Ok(crate::native_jobs::Payload::Bytes(bytes)) => Some(bytes),
                    _ => None,
                },
            ))
        })
    }

    /// Keep a card picture (width, height, RGBA as `thumbnail_bytes` encodes it).
    pub(super) fn keep_tab_thumbnail(&mut self, key: u64, bytes: &[u8]) {
        let (Some(w), Some(h)) = (
            bytes.get(0..4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes),
            bytes.get(4..8).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes),
        ) else {
            return;
        };
        let pixels = &bytes[8..];
        if w == 0 || h == 0 || pixels.len() != (w * h * 4) as usize {
            return;
        }
        let live: std::collections::HashSet<u64> =
            self.browser.saved.tabs.iter().map(|t| t.key).collect();
        self.browser.thumbnails.retain(|k, _| live.contains(k));
        self.browser.thumbnails.insert(
            key,
            iced::widget::image::Handle::from_rgba(w, h, pixels.to_vec()),
        );
        // kept on disk too (not a private window's), so cards have their pictures after a
        // restart, as phone browsers' tab switchers do
        if !self.browser.private && !cfg!(test) {
            let pixels = pixels.to_vec();
            let _ = std::thread::Builder::new()
                .name("tab-picture".into())
                .spawn(move || store_thumbnail(key, w, h, &pixels, &live));
        }
    }

    /// Read back the cached pictures of tabs that have none yet (the switcher opening).
    pub(super) fn load_tab_thumbnails(&self) -> Task<Message> {
        if self.browser.private || cfg!(test) {
            return Task::none();
        }
        let missing: Vec<u64> = self
            .browser
            .saved
            .tabs
            .iter()
            .map(|t| t.key)
            .filter(|k| !self.browser.thumbnails.contains_key(k))
            .collect();
        if missing.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                missing
                    .into_iter()
                    .filter_map(|key| {
                        let picture = image::open(thumbnail_dir().join(format!("{key}.jpg"))).ok()?;
                        let rgba = picture.to_rgba8();
                        Some((key, rgba.width(), rgba.height(), rgba.into_raw()))
                    })
                    .collect::<Vec<_>>()
            },
            |pictures| c(Command::ThumbnailsLoaded(std::sync::Arc::new(pictures))),
        )
    }
}

fn thumbnail_dir() -> std::path::PathBuf {
    crate::browser_profile::paths().cache.join("tab-pictures")
}

/// Save a card picture as JPEG (small, quick); pictures of tabs long closed go.
fn store_thumbnail(key: u64, w: u32, h: u32, rgba: &[u8], live: &std::collections::HashSet<u64>) {
    let dir = thumbnail_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let tmp = dir.join(format!(".{key}.jpg.part"));
    let written = std::fs::File::create(&tmp).ok().is_some_and(|file| {
        image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 82)
            .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
            .is_ok()
    });
    if !written || std::fs::rename(&tmp, dir.join(format!("{key}.jpg"))).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            // other windows of the profile keep their pictures here too: only one no window has
            // saved for two days goes
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(2 * 24 * 3600));
            let stale = old
                && name
                    .to_str()
                    .and_then(|n| n.strip_suffix(".jpg"))
                    .and_then(|k| k.parse::<u64>().ok())
                    .is_some_and(|k| !live.contains(&k));
            if stale {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Width of a tab card's picture, in pixels (a phone card is ~170 dp at 2.5x).
const THUMBNAIL_WIDTH: u32 = 420;

/// The page's top as a card picture: at most `THUMBNAIL_WIDTH` wide, 4:5, box-averaged down.
/// Encoded as width and height (u32 little-endian) then RGBA rows.
pub(crate) fn thumbnail_bytes(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let factor = width.div_ceil(THUMBNAIL_WIDTH).max(1);
    let crop = height.min(width * 5 / 4);
    let (out_w, out_h) = ((width / factor).max(1), (crop / factor).max(1));
    let mut out = Vec::with_capacity(8 + (out_w * out_h * 4) as usize);
    out.extend_from_slice(&out_w.to_le_bytes());
    out.extend_from_slice(&out_h.to_le_bytes());
    let stride = width as usize * 4;
    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut sum = [0u32; 4];
            for dy in 0..factor {
                let row = (oy * factor + dy) as usize * stride;
                for dx in 0..factor {
                    let at = row + (ox * factor + dx) as usize * 4;
                    if let Some(px) = rgba.get(at..at + 4) {
                        for c in 0..4 {
                            sum[c] += u32::from(px[c]);
                        }
                    }
                }
            }
            let n = factor * factor;
            out.extend(sum.iter().map(|v| (v / n) as u8));
        }
    }
    out
}
