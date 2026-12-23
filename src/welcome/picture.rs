//! The small picture of the browser: where the tabs are, the colours, the
//! search engine and the Assistant as they are chosen. It is a picture, so
//! its text does not grow with the text size.

use super::{Message, State, tr};
use crate::browser::Layout;
use enzui_core::semantics::{Role, Semantics};
use enzui_theme::{EnzTheme, Palette, WeightRung};
use enzui_widgets::enz_text::enz_text;
use enzui_widgets::surface::enz_surface;
use iced::widget::{Space, column, container, row};
use iced::{Alignment, Color, Element, Length};

const HEIGHT: f32 = 240.0;
const TEXT: f32 = 8.0;
/// The tabs of the picture, each with the colour of its website.
const TABS: [(&str, Color); 4] = [
    ("browser-welcome-news", Color::from_rgb8(0xe6, 0x6a, 0x2c)),
    (
        "browser-welcome-recipes",
        Color::from_rgb8(0x3b, 0x82, 0xd6),
    ),
    (
        "browser-welcome-weather",
        Color::from_rgb8(0x2f, 0x9e, 0x6b),
    ),
    ("browser-welcome-travel", Color::from_rgb8(0xb0, 0x4a, 0xc0)),
];

impl State {
    pub(super) fn picture<'a>(&self, theme: &EnzTheme) -> Element<'a, Message> {
        let p = &theme.palette;
        let now = &self.now;
        let icon = |name: &str, size: f32, ink: Color| {
            enzui_widgets::icon::enz_icon(name)
                .size(size)
                .tint(ink)
                .into_element()
        };
        let muted = p.text_muted;
        let mut arguments = enzui_core::localization::Arguments::new();
        arguments.set("engine", self.engine_name().to_owned());
        let search = crate::i18n::localizer().text_with("browser-welcome-search-with", &arguments);
        let address = enz_surface(
            row![icon("search", 8.0, muted), label(search, muted)]
                .spacing(4)
                .align_y(Alignment::Center)
                .height(Length::Fill),
        )
        .fill(p.field)
        .border_color(p.border)
        .border_width(1.0)
        .radius(5.0)
        .padding([0, 5])
        .width(Length::Fill)
        .height(15)
        .into_element();
        let mut bar = row![
            icon("arrow-left", 9.0, muted),
            icon("arrow-right", 9.0, muted),
            icon("rotate-cw", 9.0, muted),
            container(address).padding([0, 6]).width(Length::Fill),
        ];
        if now.assistant {
            bar = bar.push(icon("ai.assistant", 10.0, p.text));
        }
        let bar = bar
            .push(icon("download", 9.0, muted))
            .push(icon("ellipsis-vertical", 9.0, muted))
            .push(icon("x", 9.0, muted))
            .spacing(5)
            .height(26)
            .align_y(Alignment::Center);

        let mut parts = vec![page(p)];
        let assistant_right = match now.layout {
            Layout::Top => self.assistant_right,
            Layout::Sidebar | Layout::Icons => !now.right,
        };
        if now.assistant {
            parts.insert(usize::from(assistant_right), assistant(p));
        }
        let top = match now.layout {
            Layout::Top => Some(row(tabs(p, true)).spacing(3).height(19)),
            Layout::Sidebar | Layout::Icons => {
                let named = now.layout == Layout::Sidebar;
                let strip = column(tabs(p, named))
                    .spacing(2)
                    .width(if named { 92 } else { 20 });
                let place = if now.right { parts.len() } else { 0 };
                parts.insert(place, strip.into());
                None
            }
        };
        let content = column![bar]
            .push(top)
            .push(row(parts).spacing(6).height(Length::Fill));
        let picture = enz_surface(content)
            .fill(p.background)
            .border_color(p.border_strong)
            .border_width(1.0)
            .radius(10.0)
            .padding(iced::Padding {
                top: 0.0,
                right: 6.0,
                bottom: 6.0,
                left: 6.0,
            })
            .width(Length::Fill)
            .height(HEIGHT)
            .into_element();
        enzui_widgets::semantics_container::SemanticsContainer::leaf(
            picture,
            Semantics::new(Role::Image).label(tr("browser-welcome-preview")),
        )
        .into()
    }
}
fn label<'a>(text: impl Into<String>, ink: Color) -> Element<'a, Message> {
    enz_text(text)
        .size_px(TEXT)
        .color(ink)
        .single_line_elided()
        .into_element()
}
fn block<'a>(
    width: impl Into<Length>,
    height: impl Into<Length>,
    radius: f32,
    fill: Color,
) -> Element<'a, Message> {
    enz_surface(Space::new())
        .fill(fill)
        .radius(radius)
        .width(width)
        .height(height)
        .into_element()
}
fn tabs<'a>(p: &Palette, named: bool) -> Vec<Element<'a, Message>> {
    TABS.iter()
        .enumerate()
        .map(|(index, (name, colour))| {
            let site = block(8, 8, 2.5, *colour);
            let content = if named {
                row![site, label(tr(name), p.text)]
            } else {
                row![site]
            };
            let content = content.spacing(5).align_y(Alignment::Center);
            let content = container(content).height(Length::Fill);
            let content = if named {
                content.align_y(Alignment::Center)
            } else {
                content.center(Length::Fill)
            };
            enz_surface(content)
                .fill(if index == 0 {
                    p.surface_selected
                } else {
                    Color::TRANSPARENT
                })
                .radius(4.0)
                .padding([0, if named { 5 } else { 0 }])
                .width(Length::Fill)
                .height(if named { 15 } else { 18 })
                .into_element()
        })
        .collect()
}
fn page<'a>(p: &Palette) -> Element<'a, Message> {
    let ink = p.border;
    let text = |percent: u16, height: f32, ink: Color| {
        row![
            block(Length::FillPortion(percent), height, height / 2.0, ink),
            Space::new().width(Length::FillPortion((100 - percent).max(1))),
        ]
    };
    let picture = || block(Length::Fill, 62, 5.0, p.surface_alt);
    enz_surface(
        column![
            text(44, 7.0, p.text_muted),
            Space::new().height(4),
            text(92, 4.0, ink),
            text(99, 4.0, ink),
            text(84, 4.0, ink),
            Space::new().height(1),
            row![picture(), picture()].spacing(8),
            Space::new().height(1),
            text(96, 4.0, ink),
            text(99, 4.0, ink),
            text(72, 4.0, ink),
        ]
        .spacing(6),
    )
    .fill(p.surface)
    .border_color(p.border)
    .border_width(1.0)
    .radius(7.0)
    .padding([12, 12])
    .width(Length::Fill)
    .height(Length::Fill)
    .into_element()
}
fn assistant<'a>(p: &Palette) -> Element<'a, Message> {
    let title = row![
        enzui_widgets::icon::enz_icon("ai.assistant")
            .size(9.0)
            .tint(p.accent)
            .into_element(),
        enz_text(tr("browser-assistant"))
            .size_px(TEXT)
            .weight_rung(WeightRung::Semibold)
            .color(p.text)
            .single_line_elided(),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let message = enz_surface(
        container(label(tr("browser-welcome-ask"), p.text_muted)).center_y(Length::Fill),
    )
    .fill(p.field)
    .border_color(p.border)
    .border_width(1.0)
    .radius(6.0)
    .padding([0, 6])
    .width(Length::Fill)
    .height(20)
    .into_element();
    column![title, Space::new().height(Length::Fill), message]
        .padding([2, 0])
        .width(104)
        .height(Length::Fill)
        .into()
}
