//! Shared visual language for browser-drawn extension surfaces. Uses the active
//! profile’s contrast-aware palette and native focusable enzUI controls.
use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{column, container, row, text};

#[derive(Debug, Clone, Copy)]
pub(super) enum Tone {
    Neutral,
    Info,
    Warning,
    Error,
    Success,
}

pub(super) fn muted<'a>(s: impl Into<String>) -> Element<'a, Message> {
    text(s.into())
        .size(ui_px(12.0))
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .style(|theme| iced::widget::text::Style {
            color: Some(palette(theme).text_muted),
        })
        .into()
}
pub(super) fn strong<'a>(s: impl Into<String>, size: f32) -> Element<'a, Message> {
    text(s.into())
        .size(size)
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..iced::Font::default()
        })
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .into()
}
pub(super) fn start(id: &'static str) -> Task<Message> {
    Task::batch([
        focus(id),
        iced::widget::operation::snap_to(
            Id::new("extension-scroll"),
            iced::widget::scrollable::RelativeOffset { x: 0., y: 0. },
            iced::widget::operation::Animation::Instant,
        ),
    ])
}
// Only the content can scroll. Reserve space for chrome, not blank space
// beneath the content. The host still owns final anchor/viewport placement.
pub(super) fn frame<'a>(
    head: Element<'a, Message>,
    body: Element<'a, Message>,
    tail: Option<Element<'a, Message>>,
    viewport: f32,
    layout: crate::extensions::appearance::Layout,
) -> Element<'a, Message> {
    use crate::extensions::appearance::Layout;
    let limit = (viewport - 68.).clamp(104., 640.);
    let body_space = limit - 20. - 28. - 1. - 14. - if tail.is_some() { 45. } else { 0. };
    let mut stack = column![
        container(head)
            .height(28)
            .width(Length::Fill)
            .id(Id::new("extension-header"))
            .style(move |t| {
                let p = palette(t);
                let color = match layout {
                    Layout::Essential => None,
                    Layout::Studio => Some(p.surface_alt.into()),
                    Layout::Compact => Some(p.surface_selected.into()),
                    Layout::Tiles => Some(p.accent_soft.into()),
                };
                iced::widget::container::Style {
                    background: color,
                    border: iced::border::rounded(9.),
                    text_color: Some(p.text),
                    ..Default::default()
                }
            }),
        iced::widget::rule::horizontal(1),
        iced::widget::scrollable(container(body).width(Length::Fill).padding(iced::Padding {
            right: 4.,
            ..Default::default()
        }))
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .scroller_min_length(22)
        ))
        .width(Length::Fill)
        .height(Length::Shrink.max(body_space.max(4.)))
        .id(Id::new("extension-scroll"))
    ]
    .spacing(7);
    if let Some(tail) = tail {
        stack = stack.push(iced::widget::rule::horizontal(1)).push(
            container(tail)
                .center_y(30)
                .width(Length::Fill)
                .id(Id::new("extension-footer")),
        );
    }
    container(stack)
        .style(move |t| {
            let p = palette(t);
            let base = match layout {
                Layout::Studio => p.surface,
                Layout::Compact => p.background,
                _ => p.surface_elevated,
            };
            iced::widget::container::Style {
                background: Some(base.into()),
                text_color: Some(p.text),
                border: iced::border::rounded(12.),
                ..Default::default()
            }
        })
        .id(Id::new("extension-frame"))
        .width(Length::Fill)
        .height(Length::Shrink.max(limit))
        .padding([10, 13])
        .into()
}
fn line<'a>(s: String) -> Element<'a, Message> {
    container(
        text(s)
            .size(14.)
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..iced::Font::default()
            })
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    )
    .id(Id::new("extension-title"))
    .width(Length::Fill)
    .into()
}
pub(super) fn title<'a>(enabled: usize) -> Element<'a, Message> {
    row![
        glyph("puzzle", 17.),
        line(if enabled == 0 {
            "Extensions".to_owned()
        } else {
            format!("Extensions · {enabled}")
        }),
        muted("Ctrl + Shift + X")
    ]
    .height(28)
    .align_y(iced::Alignment::Center)
    .spacing(7)
    .into()
}
/// The popup body when no tool is on: what extensions are for and one clear
/// way to get them.
pub(super) fn empty<'a>(title: String, detail: &'a str, installed: bool) -> Element<'a, Message> {
    use enzui_widgets::button::{ButtonKind, ButtonSize, enz_button};
    let badge =
        container(glyph("puzzle", 22.))
            .center(44)
            .style(|theme| iced::widget::container::Style {
                background: Some(palette(theme).accent_soft.into()),
                border: iced::border::rounded(22.),
                ..Default::default()
            });
    let mut body = column![
        badge,
        strong(title, 15.),
        text(detail)
            .size(ui_px(13.0))
            .align_x(iced::alignment::Horizontal::Center)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .style(|theme| iced::widget::text::Style {
                color: Some(palette(theme).text_muted),
            }),
        iced::widget::Space::new().height(4),
        enz_button("Browse extension store", c(super::store_command()))
            .icon("store")
            .kind(ButtonKind::Accent)
            .size(ButtonSize::Lg)
            .width(Length::Fill)
            .id(Id::new("extension-store"))
            .into_element(),
    ]
    .spacing(8)
    .align_x(iced::Alignment::Center)
    .width(Length::Fill);
    if installed {
        body = body.push(
            enz_button("Manage extensions", c(super::manage_command()))
                .icon("settings")
                .kind(ButtonKind::Quiet)
                .size(ButtonSize::Md)
                .width(Length::Fill)
                .id(Id::new("extension-manage"))
                .into_element(),
        );
    }
    container(body)
        .padding(iced::Padding {
            top: 12.,
            bottom: 8.,
            left: 8.,
            right: 8.,
        })
        .width(Length::Fill)
        .into()
}
pub(super) fn section<'a>(s: impl Into<String>) -> Element<'a, Message> {
    container(
        row![strong(s, 13.), iced::widget::rule::horizontal(1)]
            .spacing(12)
            .align_y(iced::Alignment::Center),
    )
    .padding(iced::Padding {
        top: 8.,
        bottom: 2.,
        left: 0.,
        right: 0.,
    })
    .width(Length::Fill)
    .into()
}
pub(super) fn note<'a>(s: impl Into<String>, tone: Tone) -> Element<'a, Message> {
    let icon = match tone {
        Tone::Warning => "shield-alert",
        Tone::Error => "circle-alert",
        Tone::Success => "circle-check",
        Tone::Info => "info",
        Tone::Neutral => "clock",
    };
    let label = text(s.into())
        .size(ui_px(12.0))
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(Length::Fill);
    container(
        row![glyph(icon, 15.), label]
            .spacing(8)
            .align_y(iced::Alignment::Center),
    )
    .padding([9, 10])
    .width(Length::Fill)
    .style(move |theme| {
        let p = palette(theme);
        let (bg, fg) = match tone {
            Tone::Warning => (p.warning_soft, p.tone_warning_fg),
            Tone::Error => (p.danger_soft, p.tone_error_fg),
            Tone::Success => (p.success_soft, p.tone_success_fg),
            Tone::Info => (p.accent_soft, p.text),
            Tone::Neutral => (p.surface_alt, p.text),
        };
        iced::widget::container::Style {
            background: Some(bg.into()),
            text_color: Some(fg),
            border: iced::border::rounded(11.),
            ..Default::default()
        }
    })
    .into()
}
pub(super) fn header<'a>(
    target: &Target,
    entry: &crate::extensions::Entry,
    subtitle: String,
    about: bool,
    sheet: Option<&'static str>,
    more: bool,
) -> Element<'a, Message> {
    let m = &entry.manifest;
    let nav = |icon: &'static str, cmd: Gesture, id: &'static str, label: String, active: bool| {
        enzui_widgets::toolbar_icon::enz_toolbar_icon(icon, c(gesture(target, cmd)))
            .active(active)
            .tooltip(label.clone())
            .aria_label(label)
            .id(Id::new(id))
            .size(28., 15.)
            .into_element()
    };
    let back = if sheet.is_some() {
        nav(
            "chevron-left",
            Gesture::Tool(actions_ui::Input::Choose("go-back".into())),
            "extension-action-go-back",
            format!("Back to {}", m.name),
            false,
        )
    } else {
        nav(
            "chevron-left",
            Gesture::Back,
            "extension-back",
            "Back to all extensions".into(),
            false,
        )
    };
    let heading = match sheet {
        Some("More") => format!("More · {}", m.name),
        Some(name) => name.to_owned(),
        None => m.name.clone(),
    };
    let details = match sheet {
        Some(sheet) => format!("{} · {sheet} · {subtitle} · Details and settings", m.name),
        None => format!("{} · {subtitle} · Details and settings", m.name),
    };
    let mut bar = row![back, m.icon_source().into_element(21.), line(heading)];
    if more {
        bar = bar.push(nav(
            "ellipsis",
            Gesture::Tool(actions_ui::Input::Choose("go-more".into())),
            "extension-action-go-more",
            format!("More · {} · {subtitle}", m.name),
            false,
        ));
    } else if sheet != Some("More") || about {
        if sheet.is_none() && !about {
            bar = bar.push(nav(
                "pin",
                Gesture::Pin,
                "extension-pin",
                if entry.pinned {
                    "Unpin from toolbar"
                } else {
                    "Pin to toolbar"
                }
                .into(),
                entry.pinned,
            ));
        }
        bar = bar.push(nav(
            if about { "x" } else { "info" },
            Gesture::About,
            "extension-about",
            details,
            about,
        ));
    }
    bar.spacing(5)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .into()
}
pub(super) fn manage<'a>(target: &Target, pinned: bool) -> Element<'a, Message> {
    let item = |label: &'static str, icon: &'static str, id: &'static str, cmd: Gesture| {
        enzui_widgets::menu_row::enz_menu_row(label, c(gesture(target, cmd)))
            .mnemonic(false)
            .icon(icon)
            .id(Id::new(id))
            .into_element()
    };
    column![
        item(
            if pinned {
                "Unpin from toolbar"
            } else {
                "Pin to toolbar"
            },
            "pin",
            "extension-pin",
            Gesture::Pin
        ),
        item(
            "Access and permissions",
            "info",
            "extension-about",
            Gesture::About
        )
    ]
    .spacing(2)
    .into()
}
pub(super) fn launcher<'a>(
    name: String,
    symbol: enzui_widgets::icon::IconSource,
    detail: &'static str,
    target: &Target,
) -> Element<'a, Message> {
    enzui_widgets::menu_row::enz_menu_row(name, c(gesture(target, Gesture::Show)))
        .mnemonic(false)
        .icon_source(symbol)
        .trailing(detail)
        .submenu_indicator(true)
        .id(Id::from(format!("extension-open-{}", target.owner)))
        .into_element()
}
