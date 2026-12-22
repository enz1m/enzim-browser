//! Secondary controls are separate native sheets. Only actions on the current
//! sheet exist at dispatch time. Leaving a sheet always drops confirmation.
use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{Space, container, row};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Sheet {
    #[default]
    Home,
    More,
    Categories,
    Saved,
    Once,
    PanelReview,
    Layout,
    Defaults,
    Manual,
    Mixer,
    Levels,
    Profile,
    Editor,
    Gallery,
    Palette,
    Schedule,
    Transfer,
    ChooseDate,
    Ranges,
    LinkHistory,
    ReviewArchive,
}
impl Sheet {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Home => "Back",
            Self::More => "More",
            Self::Categories => "Category rules",
            Self::Saved => "Saved on this site",
            Self::Once => "One-time choice",
            Self::PanelReview => "Review display settings",
            Self::Layout => "Page layout",
            Self::Defaults => "Site defaults",
            Self::Manual => "Manual ranges",
            Self::Mixer => "Playing tabs",
            Self::Levels => "Levels and shortcuts",
            Self::Profile => "Regular profile",
            Self::Editor => "Edit display rules",
            Self::Gallery => "All themes",
            Self::Palette => "Custom palette",
            Self::Schedule => "Daily schedule",
            Self::Transfer => "Media preparation",
            Self::ChooseDate => "Choose a snapshot",
            Self::Ranges => "Review segments",
            Self::LinkHistory => "Link history",
            Self::ReviewArchive => "Archive options",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Home => "chevron-left",
            Self::More => "ellipsis",
            Self::Categories => "sliders-horizontal",
            Self::Saved => "bookmark",
            Self::Once => "eye",
            Self::PanelReview => "eye",
            Self::Layout => "layers",
            Self::Defaults => "settings",
            Self::Manual => "plus",
            Self::Mixer => "music",
            Self::Levels => "volume-2",
            Self::Profile => "eraser",
            Self::Editor => "code",
            Self::Gallery => "layers",
            Self::Palette => "sliders-horizontal",
            Self::Schedule => "clock",
            Self::Transfer => "history",
            Self::ChooseDate => "calendar",
            Self::Ranges => "list",
            Self::LinkHistory => "history",
            Self::ReviewArchive => "globe",
        }
    }
}
pub(super) fn link(id: &str, label: impl Into<String>, sheet: Sheet) -> Row {
    button(format!("go-{id}"), label, Action::Visit(sheet))
}
pub(super) fn destination<'a>(
    target: &Target,
    id: String,
    label: String,
    next: Sheet,
) -> Element<'a, Message> {
    let cmd = c(gesture(target, Gesture::Tool(Input::Choose(id.clone()))));
    let tag = Id::from(format!("extension-action-{id}"));
    if next == Sheet::Home {
        return enz_button(label.clone(), cmd)
            .icon(next.icon())
            .aria_label(format!("Back from {label}"))
            .kind(ButtonKind::Quiet)
            .id(tag)
            .size(ButtonSize::Md)
            .into_element();
    }
    enzui_widgets::menu_row::enz_menu_row(label, cmd)
        .mnemonic(false)
        .icon(next.icon())
        .submenu_indicator(true)
        .id(tag)
        .into_element()
}
pub(super) fn knob<'a>(
    target: &Target,
    i: usize,
    label: String,
    v: Setting,
) -> Element<'a, Message> {
    let Some((min, max, _, unit)) = v.binding.effect.scale() else {
        return Space::new().into();
    };
    let t = target.clone();
    enzui_widgets::slider::enz_slider(
        f32::from(min)..=f32::from(max),
        f32::from(v.value),
        move |n| c(gesture(&t, Gesture::Tool(Input::Set(i, n.round() as u16)))),
    )
    .id(Id::from(format!("extension-knob-{i}")))
    .label(&label)
    .step(1.)
    .step_marks(false)
    .show_value(true)
    .value_format(move |n| format!("{}{unit}", n.round() as u16))
    .into_element()
}

pub(super) fn spotlight<'a>(
    icon: &'static str,
    value: String,
    caption: String,
) -> Element<'a, Message> {
    let art = container(glyph(icon, 22.))
        .center_x(42)
        .center_y(42)
        .style(|theme| {
            let p = palette(theme);
            iced::widget::container::Style {
                background: Some(p.accent_soft.into()),
                text_color: Some(p.text),
                border: iced::border::rounded(21.),
                ..Default::default()
            }
        });
    let group = iced::widget::column![surface::strong(value, 20.), surface::muted(caption)]
        .width(Length::Fill)
        .spacing(3);
    container(
        row![art, group]
            .spacing(12)
            .align_y(iced::Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 2])
    .into()
}
// Literal sample colors mirror the Ink, Warm and Daylight documents, not
// the browser chrome. Names and native controls stay in the user's theme.
pub(super) fn swatches<'a>(target: &Target, selected: Option<String>) -> Element<'a, Message> {
    let mut group = row![].spacing(5);
    for (key, bg, fg) in [
        ("ink", 0x14171c, 0xdce3eb),
        ("warm", 0x211b18, 0xf0dfc7),
        ("paper", 0xf3eddd, 0x262318),
    ] {
        let active = selected.as_deref() == Some(key);
        let color =
            |rgb: u32| iced::Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
        let (bg, fg) = (color(bg), color(fg));
        group = group.push(
            iced::widget::mouse_area(
                container(surface::strong("Aa", 23.))
                    .center_x(Length::Fill)
                    .center_y(52)
                    .style(move |theme| iced::widget::container::Style {
                        background: Some(bg.into()),
                        text_color: Some(fg),
                        border: iced::border::rounded(12.)
                            .color(if active {
                                palette(theme).accent
                            } else {
                                palette(theme).text_muted.scale_alpha(0.35)
                            })
                            .width(if active { 3. } else { 1. }),
                        ..Default::default()
                    }),
            )
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(c(gesture(target, Gesture::Tool(Input::Choose(key.into()))))),
        );
    }
    group.into()
}

// One native slider. The midpoint is unity, not 300%: leave half
// of the track for ordinary listening and keep keyboard steps predictable.
pub(super) fn level_from_position(n: f32) -> u16 {
    let n = n.round().clamp(0., 200.) as u16;
    if n <= 100 { n } else { 100 + 5 * (n - 100) }
}

pub(super) fn volume<'a>(
    target: &Target,
    level: u16,
    muted: bool,
    staged: bool,
    pending: bool,
) -> Element<'a, Message> {
    let over = level > 100;
    let number = iced::widget::text(format!("{level}%"))
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..iced::Font::default()
        })
        .size(ui_px(38.0))
        .style(move |theme| {
            let p = palette(theme);
            iced::widget::text::Style {
                color: Some(if muted {
                    p.text_muted
                } else if over {
                    p.tone_warning_fg
                } else {
                    p.text
                }),
            }
        });
    let mode = if muted {
        "Muted"
    } else if pending {
        "Applying…"
    } else if over && staged {
        "Boost preview"
    } else if over {
        "Boost on"
    } else if staged {
        "Preview"
    } else {
        "This tab"
    };
    let head = row![
        container(number).width(Length::Fill),
        visual::tag(mode, over && !muted)
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center);
    let key = |id: &'static str, label: &'static str, icon: &'static str, kind| {
        enz_button(
            label,
            c(gesture(target, Gesture::Tool(Input::Choose(id.into())))),
        )
        .icon(icon)
        .enabled(!pending)
        .aria_label(label)
        .id(Id::from(format!("extension-action-{id}")))
        .kind(kind)
        .size(ButtonSize::Md)
        .into_element()
    };
    let footer = row![
        key(
            "mute",
            if muted { "Unmute" } else { "Mute" },
            if muted { "volume-2" } else { "volume-x" },
            ButtonKind::Quiet
        ),
        Space::new().width(Length::Fill),
        key(
            "reset-gain",
            "Reset to 100%",
            "rotate-ccw",
            ButtonKind::Secondary
        )
    ]
    .align_y(iced::Alignment::Center);
    let pos = if over {
        100. + f32::from(level - 100) / 5.
    } else {
        f32::from(level)
    };
    let t = target.clone();
    let slider = enzui_widgets::slider::enz_slider(0.0..=200.0, pos, move |n| {
        c(gesture(
            &t,
            Gesture::Tool(Input::Adjust(Adjust::Volume, level_from_position(n))),
        ))
    })
    .on_release(c(gesture(target, Gesture::Tool(Input::ReleaseLevel))))
    .id(Id::new("extension-slider-gain"))
    .step(1.)
    .step_marks(false)
    .track_height(8.)
    .thumb_width(18.)
    .thumb_height(18.)
    .hover_preview(true)
    .enabled(!pending)
    .aria_label("Tab volume. 100% is normal. Boost needs confirmation.")
    .show_value(false)
    .value_format(|n| format!("{}%", level_from_position(n)))
    .into_element();
    let scale = row![
        container(surface::muted("0")).width(Length::Fill),
        container(surface::muted("100% · Normal")).center_x(Length::Fill),
        container(surface::muted("600%"))
            .width(Length::Fill)
            .align_x(iced::Alignment::End)
    ];
    container(
        iced::widget::column![
            head,
            visual::level_trace(pos, muted),
            slider,
            scale,
            iced::widget::rule::horizontal(1),
            footer
        ]
        .spacing(3),
    )
    .padding([2, 3])
    .width(Length::Fill)
    .into()
}
