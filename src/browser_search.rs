use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{Space, column, container, row, text};

impl App {
    pub(super) fn startup_settings(&self) -> Element<'_, Message> {
        let mode = match self.browser.saved.startup {
            crate::startup::Mode::Restore => 0,
            crate::startup::Mode::Empty => 1,
            crate::startup::Mode::Page => 2,
        };
        let options = vec![
            "Continue where you left off".into(),
            "Open an empty new tab".into(),
            "Open a specific page".into(),
        ];
        let select = enzui_widgets::combo_box::enz_combo_box(
            "",
            options.clone(),
            Some(options[mode].clone()),
            |_| c(Command::Startup(0)),
        )
        .selected_index(Some(mode))
        .on_select_index(|index| c(Command::Startup(index)))
        .aria_label(crate::i18n::tr("browser-on-startup"))
        .id_prefix("settings-startup")
        .width(ui_px(260.0))
        .into_element();
        let mut body = column![
            self.settings_row(
                crate::browser::settings_search::Section::Browsing,
                "On startup",
                enzui_widgets::preferences_row::enz_preferences_row("On startup")
                    .icon("power")
                    .subtitle(crate::i18n::tr(
                        "browser-choose-what-opens-when-the-browser-restarts"
                    ))
                    .control(select)
                    .accessory_width(ui_px(280.0))
                    .into_element()
            )
        ]
        .spacing(8);
        if mode == 2 {
            body = body.push(
                enzui_widgets::text_field::enz_text_field(
                    "Startup page",
                    "https://example.com",
                    &self.browser.saved.startup_page,
                    |value| c(Command::StartupPage(value)),
                )
                .aria_label(crate::i18n::tr("browser-startup-page-address"))
                .into_element(),
            );
            if crate::startup::page_url(&self.browser.saved.startup_page).is_none() {
                body = body.push(
                    text(crate::i18n::tr(
                        "browser-enter-a-valid-website-address-an-empty-new-tab-o",
                    ))
                    .size(ui_px(12.0))
                    .color(palette(&self.theme()).text_muted),
                );
            }
        }
        body.into()
    }

    pub(super) fn search_settings(&self) -> Element<'_, Message> {
        let engines = self.browser.saved.search.engines();
        let index = engines
            .iter()
            .position(|e| e.id == self.browser.saved.search.selected);
        let selected = engines.get(index.unwrap_or(0)).map(|e| e.name.clone());
        let selector = enzui_widgets::combo_box::enz_combo_box(
            "",
            engines.iter().map(|e| e.name.clone()).collect(),
            selected,
            |_| c(Command::SelectEngine(0)),
        )
        .id_prefix("settings-search-engine")
        .aria_label(crate::i18n::tr("browser-default-search-engine"))
        .selected_index(index)
        .on_select_index(|i| c(Command::SelectEngine(i)))
        .width(ui_px(190.0))
        .into_element();
        let mut body = column![
            self.settings_row(
                crate::browser::settings_search::Section::Browsing,
                "Search engine",
                enzui_widgets::preferences_row::enz_preferences_row("Search engine")
                    .icon("search")
                    .control(selector)
                    .accessory_width(ui_px(190.0))
                    .into_element()
            ),
            self.settings_row(
                crate::browser::settings_search::Section::Browsing,
                "Search suggestions",
                enzui_widgets::preferences_row::enz_preferences_row("Search suggestions")
                    .icon("message-circle")
                    .subtitle(crate::i18n::tr(
                        "browser-send-search-text-to-your-search-provider-for-sug"
                    ))
                    .switch(self.browser.saved.search.suggestions, |value| c(
                        Command::SearchSuggestionsEnabled(value)
                    ))
                    .into_element()
            ),
            container(row![
                Space::new().width(Length::Fill),
                enzui_widgets::button::enz_button(
                    crate::i18n::tr("browser-add-custom-engine"),
                    c(Command::ToggleEngineEditor)
                )
                .icon("plus")
                .kind(enzui_widgets::button::ButtonKind::Quiet)
                .width(Length::Shrink)
                .into_element()
            ])
            .padding([0, 12])
        ]
        .spacing(8)
        .width(Length::Fill);
        for engine in &self.browser.saved.search.custom {
            body = body.push(
                container(
                    row![
                        text(engine.name.clone())
                            .size(ui_px(13.0))
                            .width(Length::Fill),
                        ink_icon(
                            "trash-2",
                            "Remove search engine",
                            c(Command::RemoveEngine(engine.id.clone())),
                            28.0,
                            14.0
                        )
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                )
                .padding([0, 12]),
            );
        }
        body.into()
    }
    pub(super) fn search_engine_dialog(&self) -> Element<'_, Message> {
        let mut form = column![
            heading("search", "Add search engine", ""),
            field(
                "Name",
                &self.browser.engine_name,
                |q| c(Command::EngineName(q)),
                "engine-name"
            ),
            field(
                "Search URL with {query} or %s",
                &self.browser.engine_template,
                |q| c(Command::EngineTemplate(q)),
                "engine-template"
            ),
            text("Example: https://example.com/search?q={query}")
                .size(ui_px(12.0))
                .color(palette(&self.theme()).text_muted),
        ]
        .spacing(12);
        if !self.browser.engine_error.is_empty() {
            form = form.push(text(&self.browser.engine_error).size(ui_px(13.0)));
        }
        form = form.push(
            row![
                Space::new().width(Length::Fill),
                action("Cancel", "x", Command::ToggleEngineEditor),
                primary("Add engine", "plus", Command::AddEngine)
            ]
            .spacing(8),
        );
        container(form)
            .padding(20)
            .width((self.browser.viewport.width - 32.).min(480.))
            .style(|theme| {
                let p = palette(theme);
                container::Style {
                    background: Some(p.surface_elevated.into()),
                    border: iced::Border {
                        radius: 14.into(),
                        width: 1.,
                        color: p.border,
                    },
                    ..Default::default()
                }
            })
            .into()
    }
}
