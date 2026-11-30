//! The phone's toolbar: the address bar on top, the rest of the toolbar at the bottom.

use super::*;
use iced::widget::{column, container, row};

impl App {
    // a phone's bar is too narrow for the URL beside five touch-size tools: they
    // fold behind one button, into a row under the bar
    pub(crate) fn phone_site_tools_button(&self) -> Element<'_, Message> {
        enzui_widgets::toolbar_icon::enz_toolbar_icon(
            if self.browser.phone_site_tools {
                "chevron-up"
            } else {
                "ellipsis"
            },
            c(Command::PhoneSiteTools),
        )
        .aria_label("Page tools")
        .into_element()
    }
    /// The phone's top bar (the address, with the page tools under it when they are out) and
    /// its bottom bar
    pub(crate) fn phone_toolbar<'a>(
        &'a self,
        address: Element<'a, Message>,
        site_tools: &impl Fn() -> Vec<Element<'a, Message>>,
        switcher: Element<'a, Message>,
        navigation: iced::widget::Row<'a, Message>,
        downloads: Element<'a, Message>,
        menu: Element<'a, Message>,
    ) -> (Element<'a, Message>, Element<'a, Message>) {
        let address: Element<'_, Message> = if self.browser.phone_site_tools {
            column![
                address,
                site_tools()
                    .into_iter()
                    .fold(row![], |tools, tool| tools.push(phone_slot(tool)))
                    .align_y(iced::Alignment::Center)
            ]
            .spacing(2)
            .into()
        } else {
            address
        };
        let bar: Element<'a, Message> = row![
            phone_slot(switcher),
            container(navigation.spacing(24))
                .width(Length::FillPortion(3))
                .align_x(iced::Alignment::Center),
            phone_slot(downloads),
            phone_slot(menu),
        ]
        .align_y(iced::Alignment::Center)
        .into();
        // a sideways swipe along the address bar goes to the next or previous tab (the
        // bottom edge's sideways swipe is the system's app switch)
        (
            crate::phone_swipe::swipe_bar(address, |next| c(Command::SwipeTab(next))),
            bar,
        )
    }
}

/// One place of the phone's bottom bar: an equal share of its width, a touch target high.
pub(crate) fn phone_slot(item: Element<'_, Message>) -> Element<'_, Message> {
    iced::widget::container(item)
        .width(Length::Fill)
        .height(enzui_widgets::phone::TOUCH)
        .align_x(iced::Alignment::Center)
        .align_y(iced::Alignment::Center)
        .into()
}

/// The bottom bar's place: it steps aside for the keyboard, like phone navigation bars
pub(crate) fn bottom_bar(bar: Element<'_, Message>) -> Option<container::Container<'_, Message>> {
    (!enzui_widgets::phone::keyboard_up()).then(|| {
        container(bar).padding(iced::Padding {
            top: 2.0,
            right: 6.0,
            bottom: enzui_widgets::phone::GESTURE_INSET,
            left: 6.0,
        })
    })
}
