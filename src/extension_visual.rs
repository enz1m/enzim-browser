//! Native presentation of typed, revalidated actions. No new dispatch path.
use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{Space, container, row, text};

pub(super) fn tag<'a>(name: impl Into<String>, risk: bool) -> Element<'a, Message> {
    container(surface::strong(name, 12.))
        .padding([4, 9])
        .style(move |t| {
            let p = palette(t);
            iced::widget::container::Style {
                background: Some(if risk { p.danger_soft } else { p.accent_soft }.into()),
                text_color: Some(if risk { p.tone_error_fg } else { p.text }),
                border: iced::border::rounded(8.),
                ..Default::default()
            }
        })
        .into()
}

pub(super) fn detail<'a>(
    symbol: &'static str,
    title: impl Into<String>,
    label: impl Into<String>,
    risk: bool,
) -> Element<'a, Message> {
    row![
        glyph(symbol, 17.),
        text(title.into())
            .size(ui_px(13.0))
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        tag(label, risk)
    ]
    .spacing(9)
    .align_y(iced::Alignment::Center)
    .padding([3, 2])
    .into()
}

pub(super) fn toggle<'a>(
    t: &Target,
    id: String,
    name: String,
    caption: String,
    icon: &'static str,
    on: bool,
) -> Element<'a, Message> {
    let target = t.clone();
    let button = enzui_widgets::switch::switch(on, {
        let key = id.clone();
        move |_| c(gesture(&target, Gesture::Tool(Input::Choose(key.clone()))))
    })
    .label(name.clone())
    .description(caption.clone())
    .id(Id::from(format!("extension-action-{id}")));
    let mut label = iced::widget::column![surface::strong(name, 14.)]
        .spacing(2)
        .width(Length::Fill);
    if !caption.is_empty() {
        label = label.push(surface::muted(caption));
    }
    row![glyph(icon, 18.), label, button]
        .spacing(10)
        .padding([5, 3])
        .align_y(iced::Alignment::Center)
        .into()
}

pub(super) fn resource<'a>(source: String, media: bool) -> Element<'a, Message> {
    // Do not request a thumbnail. Show only derived, already-reviewed metadata.
    let parsed = url::Url::parse(&source).ok();
    let name = parsed
        .as_ref()
        .and_then(|u| u.path_segments()?.next_back())
        .filter(|n| !n.is_empty())
        .unwrap_or("File");
    let kind = name
        .rsplit_once('.')
        .map(|a| a.1)
        .filter(|x| x.len() <= 5 && x.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map_or_else(
            || {
                if media {
                    "Media".into()
                } else {
                    "Image".into()
                }
            },
            str::to_ascii_uppercase,
        );
    let icon = container(glyph(if media { "play" } else { "image" }, 24.))
        .center_x(52)
        .center_y(48)
        .style(|t| iced::widget::container::Style {
            background: Some(palette(t).accent_soft.into()),
            border: iced::border::rounded(11.),
            ..Default::default()
        });
    let heading = text(name.to_owned())
        .size(ui_px(15.0))
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        })
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::End)
        .width(Length::Fill);
    let site = parsed
        .as_ref()
        .and_then(url::Url::host_str)
        .unwrap_or("HTTPS");
    let group = iced::widget::column![heading, surface::muted(format!("{kind} · {site}"))]
        .width(Length::Fill)
        .spacing(3);
    iced::widget::column![
        row![icon, group]
            .align_y(iced::Alignment::Center)
            .spacing(11),
        surface::muted(source)
    ]
    .spacing(7)
    .padding([5, 2])
    .into()
}

fn clock(s: f64) -> String {
    let time = s.max(0.).round() as u32;
    format!("{}:{:02}", time / 60, time % 60)
}
fn band<'a>(parts: u16, hot: bool) -> Element<'a, Message> {
    container(Space::new())
        .width(Length::FillPortion(parts.max(1)))
        .height(8)
        .style(move |t| {
            let p = palette(t);
            iced::widget::container::Style {
                background: Some(if hot { p.accent } else { p.control_border }.into()),
                ..Default::default()
            }
        })
        .into()
}
// Older public segments can omit the media duration. Keep a time axis,
// but never pass its display-only endpoint to the player's seeking logic.
// Only label a full-duration rail if all nonempty duration fields agree.
pub(super) fn timeline_axis(ranges: &[Segment]) -> Option<(f64, bool)> {
    let last = ranges.iter().map(|s| s.range[1]).fold(0., f64::max);
    if !last.is_finite() || last <= 0. {
        return None;
    }
    let mut ds = ranges.iter().filter_map(|s| s.duration);
    if let Some(d) = ds.next()
        && d.is_finite()
        && d >= last
        && ds.all(|other| (d - other).abs() <= 0.5)
    {
        return Some((d, true));
    }
    Some((last, false))
}
pub(super) fn segments<'a>(
    ranges: Vec<Segment>,
    modes: [u8; 7],
    auto: bool,
) -> Element<'a, Message> {
    let n = ranges.len();
    let axis = timeline_axis(&ranges);
    let mut group = iced::widget::column![
        row![
            container(surface::strong(
                format!("{n} segment{}", if n == 1 { "" } else { "s" }),
                18.
            ))
            .width(Length::Fill),
            tag(if auto { "Auto-skip" } else { "Ask first" }, false)
        ]
        .align_y(iced::Alignment::Center),
        surface::muted(if matches!(axis, Some((_, false))) {
            "Through the last marked range"
        } else {
            "On this video"
        })
    ]
    .spacing(5);
    if let Some((d, complete)) = axis {
        let mut ends = 0;
        let mut rail = row![].width(Length::Fill);
        let pos = |v: f64| (10000. * v / d).clamp(0., 10000.).round() as u16;
        let mut sorted: Vec<_> = ranges
            .iter()
            .map(|s| [pos(s.range[0]), pos(s.range[1])])
            .collect();
        sorted.sort_unstable();
        for [a, b] in sorted {
            if a > ends {
                rail = rail.push(band(a - ends, false));
                ends = a;
            }
            if b > ends {
                rail = rail.push(band(b - ends, true));
                ends = b;
            }
        }
        if ends < 10000 {
            rail = rail.push(band(10000 - ends, false));
        }
        group = group.push(rail).push(row![
            container(surface::muted("0:00")).width(Length::Fill),
            surface::muted(if complete {
                clock(d)
            } else {
                format!("Last mark · {}", clock(d))
            })
        ]);
    } else {
        group = group.push(surface::muted(format!(
            "{:.1} seconds marked",
            services::covered_seconds(&ranges)
        )));
    }
    let top = container(group)
        .width(Length::Fill)
        .padding([12, 13])
        .style(|t| iced::widget::container::Style {
            background: Some(palette(t).accent_soft.into()),
            border: iced::border::rounded(14.),
            ..Default::default()
        });
    let mut result = iced::widget::column![top].spacing(6);
    for s in ranges.iter().take(3) {
        let Some(i) = services::CATEGORIES
            .iter()
            .position(|key| *key == s.category)
        else {
            continue;
        };
        let name = [
            "Sponsor",
            "Self-promotion",
            "Reminder",
            "Intro",
            "Outro",
            "Preview",
            "Non-music",
        ][i];
        let mode = match modes[i] {
            1 => "Mark",
            2 if auto => "Skip",
            2 => "Button",
            3 => "Mute",
            _ => "Ignore",
        };
        let lines = iced::widget::column![
            surface::strong(name, 14.),
            surface::muted(format!("{} – {}", clock(s.range[0]), clock(s.range[1])))
        ]
        .spacing(2)
        .width(Length::Fill);
        result = result.push(
            row![glyph("clock", 15.), lines, tag(mode, false)]
                .spacing(10)
                .padding([2, 4])
                .align_y(iced::Alignment::Center),
        );
    }
    result.into()
}

// This is a static representation of the *requested level*, not telemetry,
// an RMS meter or a sample of page audio. It has no timer or subscription.
pub(super) fn level_trace<'a>(position: f32, muted: bool) -> Element<'a, Message> {
    let mut result = row![]
        .align_y(iced::Alignment::Center)
        .spacing(3)
        .height(34)
        .width(Length::Fill);
    let peaks = [
        7., 12., 19., 9., 25., 33., 42., 22., 31., 19., 10., 17., 32., 43., 28., 15., 11., 18.,
        26., 41., 29., 13., 19., 32., 21., 23., 13., 10., 18., 29., 21., 13., 17., 9., 7., 4.,
    ];
    for (i, h) in peaks.iter().enumerate() {
        let lit = !muted && (i as f32 + 0.5) < position / 200. * peaks.len() as f32;
        result = result.push(
            container(Space::new())
                .height(*h * 0.79)
                .width(Length::Fill)
                .style(move |t| {
                    let p = palette(t);
                    let x = if lit {
                        p.accent
                    } else {
                        p.control_border.scale_alpha(0.57)
                    };
                    iced::widget::container::Style {
                        background: Some(x.into()),
                        border: iced::border::rounded(6.),
                        ..Default::default()
                    }
                }),
        );
    }
    result.into()
}
pub(super) fn year<'a>(target: &Target, value: u16) -> Element<'a, Message> {
    let (_, _, min, max, _) = Adjust::Year.spec();
    let t = target.clone();
    let slider = enzui_widgets::slider::enz_slider(
        f32::from(min)..=f32::from(max),
        f32::from(value),
        move |n| {
            c(gesture(
                &t,
                Gesture::Tool(Input::Adjust(Adjust::Year, n.round() as u16)),
            ))
        },
    )
    .id(Id::new("extension-slider-year"))
    .step(1.)
    .step_marks(false)
    .show_value(false)
    .aria_label(crate::i18n::tr("browser-capture-year"))
    .track_height(7.)
    .thumb_width(17.)
    .thumb_height(17.)
    .hover_preview(true)
    .into_element();
    iced::widget::column![
        row![
            container(surface::strong(value.to_string(), 36.)).width(Length::Fill),
            tag("Capture year", false)
        ]
        .align_y(iced::Alignment::Center),
        slider,
        row![
            container(surface::muted(min.to_string())).width(Length::Fill),
            surface::muted(max.to_string())
        ]
    ]
    .spacing(4)
    .padding([2, 3])
    .into()
}
