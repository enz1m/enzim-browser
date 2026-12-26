//! Welcome, shown on a profile's first run: one page with a picture of the
//! browser that follows the choices beside and below it.
//!
//! The choices stay in [`State`] until Start browsing. The colours are shown
//! at once on Welcome itself and saved with the rest.

use crate::{
    App, Message,
    appearance::Colours,
    browser::{Command as BrowserCommand, Layout, c, icon_px},
    credentials,
    i18n::tr,
};
use enzui_core::focus::Traversal;
use enzui_core::modal::DismissCause;
use enzui_core::semantics::{Role, Semantics, Toggle};
use enzui_theme::{EnzTheme, EnzThemeMode, WeightRung, text_scale::ui_px};
use enzui_widgets::enz_text::{TextTone, enz_text};
use enzui_widgets::modal_host::{ModalFocusLifecycle, ModalHostEvent};
use enzui_widgets::preferences_row::{PreferencesRowTokens, enz_preferences_row};
use enzui_widgets::surface::{SurfaceTone, enz_surface};
use iced::{
    Alignment, Element, Length, Padding, Subscription, Task,
    advanced::widget::Id,
    widget::{Space, column, container, row},
};

mod picture;

/// Choices shown as a list, by their password index: the vault, the system
/// keyring, Bitwarden and none.
const PASSWORDS: [usize; 4] = [1, 2, 3, 0];
const SCHEMES: usize = crate::appearance::SCHEMES.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Details {
    Protection,
    Passwords,
}

#[derive(Clone, Debug)]
pub(crate) enum Command {
    Layout(usize),
    Right(bool),
    Mode(usize),
    Scheme(Option<usize>),
    /// An arrow key on the colours: chooses the next one and moves to it.
    StepScheme(bool),
    Engine(usize),
    Protection(usize),
    Toggle(&'static str, bool),
    Passwords(usize),
    StepPasswords(bool),
    Details(Details),
    Dialog(ModalHostEvent),
    Focus(Traversal),
    Finish,
    Skip,
    Completed(Result<(), String>),
}

#[derive(Clone, Debug, PartialEq)]
struct Choices {
    layout: Layout,
    right: bool,
    mode: Option<EnzThemeMode>,
    colours: Colours,
    engine: String,
    privacy: crate::privacy::Privacy,
    notifications: bool,
    passwords: usize,
    desktop_unlock: bool,
    assistant: bool,
}

pub(crate) struct State {
    pub(crate) has_launch_urls: bool,
    /// The choices the page opened with.
    start: Choices,
    now: Choices,
    /// The search engines of the profile, by id and name.
    engines: Vec<(String, String)>,
    share_available: bool,
    /// A password store was set up before Welcome.
    existing: bool,
    /// The profile was used or changed before: Welcome offers to keep it.
    set_up: bool,
    /// The side of the Assistant while the tabs are on top.
    assistant_right: bool,
    dialog: Option<(Details, ModalFocusLifecycle)>,
    keep: bool,
    busy: bool,
    notice: String,
}
impl State {
    pub(crate) fn new(
        saved: &crate::browser::Saved,
        settings: &credentials::Settings,
        look: (Option<EnzThemeMode>, Colours),
    ) -> Self {
        let configured = !cfg!(test) && credentials::config::path().try_exists().unwrap_or(true);
        let existing = settings.enabled
            || settings.setup_provider.is_some()
            || !settings.accounts.is_empty()
            || settings.provider != "enzim.builtin"
            || configured;
        let choices = |saved: &crate::browser::Saved, (mode, colours)| Choices {
            layout: saved.layout,
            right: saved.right,
            mode,
            colours,
            engine: saved.search.active().id,
            privacy: saved.privacy.clone(),
            notifications: saved.notifications == crate::website_notifications::Policy::Ask,
            passwords: 1,
            desktop_unlock: settings.desktop_unlock,
            assistant: saved.assistant.enabled,
        };
        let mut start = choices(saved, look);
        // The profile was not used just because the Assistant is on, as it was
        // by itself in earlier versions; because of the look, which all
        // profiles share; or because of a tab, which a link opens before
        // Welcome is finished.
        let new = Choices {
            assistant: start.assistant,
            ..choices(&crate::browser::Saved::new_profile(), look)
        };
        let used = !saved.bookmarks.is_empty() || !saved.history.is_empty() || start != new;
        start.passwords = if configured && !settings.enabled {
            0
        } else if let Some(kind) = settings.setup_provider {
            3 + credentials::accounts::Kind::ALL
                .iter()
                .position(|entry| *entry == kind)
                .unwrap_or(0)
        } else if settings.enabled || settings.web_logins {
            if settings.storage == credentials::accounts::Storage::System {
                2
            } else {
                1
            }
        } else {
            usize::from(!used)
        };
        Self {
            has_launch_urls: false,
            now: start.clone(),
            start,
            engines: saved
                .search
                .engines()
                .into_iter()
                .map(|engine| (engine.id, engine.name))
                .collect(),
            share_available: settings.web_logins,
            existing,
            set_up: existing || used,
            assistant_right: saved.assistant.right,
            dialog: None,
            keep: false,
            busy: false,
            notice: String::new(),
        }
    }
    fn settings(&self, old: &credentials::Settings) -> credentials::Settings {
        let mut settings = old.clone();
        settings.desktop_unlock = self.now.desktop_unlock;
        let passwords = self.now.passwords;
        if self.existing && passwords == self.start.passwords {
            return settings;
        }
        settings.enabled = passwords > 0;
        settings.provider = "enzim.builtin".into();
        settings.storage = if passwords == 2 {
            credentials::accounts::Storage::System
        } else {
            credentials::accounts::Storage::Browser
        };
        if self.share_available {
            settings.web_logins = passwords == 2;
            settings.system_store = settings.web_logins;
            settings.browser_store = passwords != 2;
        } else {
            settings.system_store |= passwords == 2;
        }
        settings.setup_provider = passwords
            .checked_sub(3)
            .and_then(|index| credentials::accounts::Kind::ALL.get(index).copied());
        settings.preferred_source.clear();
        settings.save_to.clear();
        if let Some(kind) = settings.setup_provider
            && let Some(account) = settings
                .accounts
                .iter()
                .find(|account| account.enabled && account.kind == kind)
        {
            settings.preferred_source.clone_from(&account.id);
            settings.save_to.clone_from(&account.id);
            settings.setup_provider = None;
        }
        settings
    }
    fn apply_preferences(&self, saved: &mut crate::browser::Saved) {
        saved.welcome_version = Some(1);
        if self.keep {
            return;
        }
        let now = &self.now;
        saved.layout = now.layout;
        saved.right = now.right;
        saved.search.selected.clone_from(&now.engine);
        saved.privacy = now.privacy.clone();
        saved.assistant.enabled = now.assistant;
        saved.notifications = if now.notifications {
            crate::website_notifications::Policy::Ask
        } else {
            crate::website_notifications::Policy::Block
        };
    }
    fn engine_name(&self) -> &str {
        self.engines
            .iter()
            .find(|(id, _)| *id == self.now.engine)
            .map_or("", |(_, name)| name)
    }
    fn password_choice(&self, index: usize) -> (&'static str, &'static str, &'static str) {
        match index {
            1 => (
                "compass",
                tr("browser-welcome-browser-only"),
                tr("browser-welcome-browser-only-note"),
            ),
            2 if self.share_available => (
                "monitor",
                tr("browser-welcome-passwords"),
                tr("browser-welcome-shared-note"),
            ),
            2 => (
                "monitor",
                tr("browser-welcome-system-keyring"),
                tr("browser-welcome-system-keyring-note"),
            ),
            3 => ("vault", "Bitwarden", tr("browser-welcome-bitwarden-note")),
            _ => (
                "circle-off",
                tr("browser-welcome-not-now"),
                tr("browser-welcome-not-now-note"),
            ),
        }
    }

    pub(crate) fn view<'a>(&'a self, theme: &'a EnzTheme) -> Element<'a, Message> {
        iced::widget::responsive(move |size| {
            let dialog = self.dialog.as_ref().map(|(details, _)| match details {
                Details::Protection => self.protection_dialog(theme, size),
                Details::Passwords => self.passwords_dialog(size),
            });
            let mut host = enzui_widgets::modal_host::enz_modal_host(
                self.page(theme, size.width),
                dialog,
                |event| message(Command::Dialog(event)),
            );
            if let Some((details, focus)) = &self.dialog {
                host = host.scoped_to(focus).label(match details {
                    Details::Protection => tr("browser-welcome-protection"),
                    Details::Passwords => tr("browser-welcome-passwords"),
                });
            }
            host.into_element()
        })
        .into()
    }
    fn page<'a>(&'a self, theme: &'a EnzTheme, width: f32) -> Element<'a, Message> {
        let side = if width < 540.0 { 20.0 } else { 40.0 };
        // (a phone app fills the screen and is closed from the system: no window controls, as the
        // browser's main window)
        let controls: Element<'a, Message> = if enzui_widgets::phone::is_phone() {
            Space::new().width(0).into()
        } else {
            enzui_widgets::window_controls::enz_window_controls(c(BrowserCommand::Exit))
                .show_minimize(true, c(BrowserCommand::Minimize))
                .show_maximize(true, c(BrowserCommand::Maximize), false)
                .into_element()
        };
        let header = row![
            enzui_widgets::icon::enz_icon("compass")
                .size(icon_px(18.0))
                .tint(theme.palette.accent)
                .into_element(),
            enz_text("enzim Browser").size_px(ui_px(14.0)),
            Space::new().width(Length::Fill),
            controls,
        ]
        .align_y(Alignment::Center)
        .spacing(10)
        .padding(12);
        let heading = column![
            enz_text(tr("browser-welcome-title"))
                .size_px(ui_px(24.0))
                .weight_rung(WeightRung::Bold)
                .wrap(true)
                .heading(enzui_core::semantics::HeadingLevel::Page),
            enz_text(if self.set_up {
                tr("browser-welcome-set-up")
            } else {
                tr("browser-welcome-ready")
            })
            .size_px(ui_px(13.0))
            .tone(TextTone::Muted)
            .wrap(true),
        ]
        .spacing(4);
        let choices = ui_px(276.0);
        let arm = enzui_widgets::reflow_pair::PairArm {
            spacing: 20.0,
            leading_width: Length::Fill,
            ..Default::default()
        };
        // Beside the choices the picture keeps room for its tabs and page.
        let look = enzui_widgets::reflow_pair::reflow_pair(
            self.picture(theme),
            container(self.look_choices(theme)).width(if width - 2.0 * side < choices + 280.0 {
                Length::Fill
            } else {
                Length::Fixed(choices)
            }),
            choices + 280.0,
            arm,
            arm,
        );
        let body = column![heading, look, self.rows(theme)].spacing(16);
        // Beside the actions, so that it shows however far the page is scrolled.
        let notice = (!self.notice.is_empty()).then(|| {
            container(
                enz_text(self.notice.clone())
                    .size_px(ui_px(13.0))
                    .tone(TextTone::Danger)
                    .wrap(true),
            )
            .padding(Padding {
                top: 10.0,
                right: side,
                bottom: 0.0,
                left: side,
            })
        });
        let actions = row![
            enzui_widgets::button::enz_button(
                if self.set_up {
                    tr("browser-welcome-keep")
                } else {
                    tr("browser-welcome-use-defaults")
                },
                message(Command::Skip),
            )
            .kind(enzui_widgets::button::ButtonKind::Quiet)
            .size(enzui_widgets::button::ButtonSize::Lg)
            .enabled(!self.busy)
            .into_element(),
            Space::new().width(Length::Fill),
            enzui_widgets::button::enz_button(
                if self.busy {
                    tr("browser-welcome-saving")
                } else {
                    tr("browser-welcome-start")
                },
                message(Command::Finish),
            )
            .kind(enzui_widgets::button::ButtonKind::Accent)
            .size(enzui_widgets::button::ButtonSize::Lg)
            .enabled(!self.busy)
            .into_element(),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([15, 20]);
        column![
            enzui_widgets::titlebar_drag_region::titlebar_drag_region(header)
                .on_gesture(|command| c(BrowserCommand::Window(command))),
            enzui_widgets::scroll_view::enz_scrollable(container(body).padding(Padding {
                top: 4.0,
                right: side,
                bottom: 4.0,
                left: side,
            }))
            .id(iced::widget::Id::new("welcome-content"))
            .height(Length::Fill),
        ]
        .push(notice)
        .push(actions)
        .height(Length::Fill)
        .into()
    }
    /// Where the tabs are, light or dark, and the colour.
    fn look_choices<'a>(&self, theme: &EnzTheme) -> Element<'a, Message> {
        use enzui_widgets::inline_view_switcher::InlineSwitcherPage as Page;
        let labelled = |label: &'static str, control: Element<'a, Message>| {
            column![
                enz_text(label)
                    .size_px(ui_px(12.0))
                    .weight_rung(WeightRung::Medium)
                    .tone(TextTone::Muted),
                control
            ]
            .spacing(7)
        };
        let now = &self.now;
        let mut choices = column![labelled(
            tr("browser-welcome-tabs"),
            pills(
                "welcome-tabs",
                tr("browser-welcome-tabs"),
                vec![
                    Page::new("top", tr("browser-welcome-top")).with_icon("panel-top"),
                    Page::new("sidebar", tr("browser-welcome-sidebar")).with_icon("panel-left"),
                    Page::new("icons", tr("browser-welcome-icons")).with_icon("panel-left-close"),
                ],
                match now.layout {
                    Layout::Top => 0,
                    Layout::Sidebar => 1,
                    Layout::Icons => 2,
                },
                Command::Layout,
            ),
        )]
        .spacing(13);
        if now.layout != Layout::Top {
            choices = choices.push(labelled(
                tr("browser-welcome-side"),
                pills(
                    "welcome-side",
                    tr("browser-welcome-side"),
                    vec![
                        Page::new("left", tr("browser-welcome-left")).with_icon("panel-left"),
                        Page::new("right", tr("browser-welcome-right")).with_icon("panel-right"),
                    ],
                    usize::from(now.right),
                    |index| Command::Right(index == 1),
                ),
            ));
        }
        choices = choices.push(labelled(
            tr("browser-welcome-mode"),
            pills(
                "welcome-mode",
                tr("browser-welcome-mode"),
                vec![
                    Page::new("system", tr("browser-welcome-auto")).with_icon("sun-moon"),
                    Page::new("light", tr("browser-welcome-light")).with_icon("sun"),
                    Page::new("dark", tr("browser-welcome-dark")).with_icon("moon"),
                ],
                match now.mode {
                    None => 0,
                    Some(EnzThemeMode::Light) => 1,
                    Some(EnzThemeMode::Dark) => 2,
                },
                Command::Mode,
            ),
        ));
        let swatches = crate::browser::appearance_ui::scheme_swatches(
            theme,
            now.colours,
            Some(theme.palette.text_muted),
            2.0,
            "welcome-color",
            [
                tr("browser-welcome-desktop-colors"),
                tr("browser-welcome-blue"),
                tr("browser-welcome-teal"),
                tr("browser-welcome-green"),
                tr("browser-welcome-amber"),
                tr("browser-welcome-orange"),
                tr("browser-welcome-rose"),
                tr("browser-welcome-violet"),
            ],
            |scheme| message(Command::Scheme(scheme)),
        );
        choices
            .push(labelled(
                tr("browser-welcome-color"),
                group(
                    tr("browser-welcome-color"),
                    Role::Group,
                    swatches,
                    Command::StepScheme,
                ),
            ))
            .into()
    }
    fn rows(&self, theme: &EnzTheme) -> Element<'_, Message> {
        let edge = theme.palette.border;
        let combo = |id: &'static str,
                     label: &'static str,
                     options: Vec<String>,
                     selected: Option<usize>,
                     choose: fn(usize) -> Command| {
            let shown = selected.and_then(|index| options.get(index).cloned());
            enzui_widgets::combo_box::enz_combo_box("", options, shown, move |_| message(choose(0)))
                .selected_index(selected)
                .on_select_index(move |index| message(choose(index)))
                .id_prefix(id)
                .aria_label(label)
                .width(ui_px(170.0))
        };
        let details = |which: Details, label: &'static str| {
            enzui_widgets::button::enz_button(
                tr("browser-welcome-details"),
                message(Command::Details(which)),
            )
            .kind(enzui_widgets::button::ButtonKind::Secondary)
            .aria_label(label)
            .id(details_id(which))
            .into_element()
        };
        let engine = enz_preferences_row(tr("browser-welcome-search"))
            .icon("search")
            .control(combo(
                "welcome-engine",
                tr("browser-welcome-search"),
                self.engines.iter().map(|(_, name)| name.clone()).collect(),
                self.engines
                    .iter()
                    .position(|(id, _)| *id == self.now.engine),
                Command::Engine,
            ))
            .tokens(row_tokens());
        let protection = enz_preferences_row(tr("browser-welcome-protection-level"))
            .icon("shield")
            .subtitle(tr("browser-welcome-protection-note"))
            .suffix(details(
                Details::Protection,
                tr("browser-welcome-protection-details"),
            ))
            .control(combo(
                "welcome-protection",
                tr("browser-welcome-protection-level"),
                protection_levels().map(str::to_owned).to_vec(),
                Some(self.now.privacy.blocking.min(2)),
                Command::Protection,
            ))
            .tokens(row_tokens());
        let passwords = enz_preferences_row(tr("browser-welcome-passwords"))
            .icon("key-round")
            .subtitle(self.password_choice(self.now.passwords).2)
            .suffix(details(
                Details::Passwords,
                tr("browser-welcome-passwords-details"),
            ))
            .control(
                combo(
                    "welcome-passwords-list",
                    tr("browser-welcome-passwords"),
                    PASSWORDS
                        .map(|index| self.password_choice(index).1.to_owned())
                        .to_vec(),
                    PASSWORDS
                        .iter()
                        .position(|index| *index == self.now.passwords),
                    |index| Command::Passwords(PASSWORDS[index.min(3)]),
                )
                .separator_before(3),
            )
            .tokens(row_tokens());
        let assistant = enz_preferences_row(tr("browser-assistant"))
            .icon("ai.assistant")
            .subtitle(format!(
                "{}\n{}",
                tr("browser-welcome-assistant-note"),
                if self.now.assistant {
                    tr("browser-welcome-assistant-on")
                } else {
                    tr("browser-welcome-assistant-off")
                }
            ))
            .switch(self.now.assistant, |on| {
                message(Command::Toggle("assistant", on))
            })
            .switch_hover(false)
            .tokens(row_tokens());
        enz_surface(column![
            engine.into_element(),
            line(16.0, edge),
            protection.into_element(),
            line(16.0, edge),
            passwords.into_element(),
            line(16.0, edge),
            assistant.into_element(),
        ])
        .tone(SurfaceTone::Surface)
        .border_color(edge)
        .border_width(1.0)
        .radius(12.0)
        .padding([4, 0])
        .fill_width()
        .into_element()
    }
    fn protection_dialog(&self, theme: &EnzTheme, size: iced::Size) -> Element<'_, Message> {
        use enzui_widgets::inline_view_switcher::InlineSwitcherPage as Page;
        let privacy = &self.now.privacy;
        let tokens = dialog_tokens();
        let levels = pills(
            "welcome-level",
            tr("browser-welcome-protection-level"),
            protection_levels()
                .into_iter()
                .map(|level| Page::new(level, level))
                .collect(),
            privacy.blocking.min(2),
            Command::Protection,
        );
        let mut rows = column![
            enz_preferences_row(tr("browser-welcome-level"))
                .subtitle(tr("browser-welcome-strict-note"))
                .control(levels)
                .accessory_width(ui_px(220.0))
                .tokens(tokens)
                .into_element(),
            line(0.0, theme.palette.border),
        ];
        for (key, title, on) in [
            ("ads", "browser-welcome-block-ads", privacy.value("ads")),
            (
                "trackers",
                "browser-welcome-block-trackers",
                privacy.value("trackers"),
            ),
            (
                "cookies",
                "browser-welcome-block-cookies",
                !privacy.third_party_cookies,
            ),
            ("links", "browser-welcome-clean-links", privacy.clean_links),
            (
                "notifications",
                "browser-welcome-notifications",
                self.now.notifications,
            ),
        ] {
            rows = rows.push(
                enz_preferences_row(tr(title))
                    .switch(on, move |on| message(Command::Toggle(key, on)))
                    .switch_hover(false)
                    .tokens(tokens)
                    .into_element(),
            );
        }
        dialog(tr("browser-welcome-protection"), rows.into(), size)
    }
    fn passwords_dialog(&self, size: iced::Size) -> Element<'_, Message> {
        let mut cards = column![].spacing(8);
        for index in PASSWORDS {
            let (icon, title, note) = self.password_choice(index);
            let selected = index == self.now.passwords;
            let mark =
                enzui_widgets::icon::enz_icon(if selected { "circle-check" } else { "circle" })
                    .size(icon_px(16.0))
                    .tint_theme_tone(if selected {
                        enzui_widgets::icon::IconTone::Accent
                    } else {
                        enzui_widgets::icon::IconTone::Muted
                    });
            let label = column![
                enz_text(title).size_px(ui_px(13.0)).wrap(true),
                enz_text(note)
                    .size_px(ui_px(11.5))
                    .tone(TextTone::Muted)
                    .wrap(true),
            ]
            .spacing(2)
            .width(Length::Fill);
            cards = cards.push(
                enzui_widgets::pressable::enz_pressable(
                    row![
                        enzui_widgets::icon::enz_icon(icon).size(icon_px(18.0)),
                        label,
                        mark
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .into(),
                    message(Command::Passwords(index)),
                )
                .style(enzui_widgets::pressable::PressableStyle::Card)
                .selected(selected)
                .radius(10.0)
                .padding([10, 16])
                .id(password_id(index))
                .semantics(
                    Semantics::new(Role::RadioButton)
                        .label(title)
                        .description(note)
                        .toggled(if selected {
                            Toggle::True
                        } else {
                            Toggle::False
                        })
                        .selected(selected),
                )
                .into_element(),
            );
        }
        let mut content = column![group(
            tr("browser-welcome-passwords"),
            Role::RadioGroup,
            cards,
            Command::StepPasswords,
        )]
        .spacing(8);
        if self.now.passwords == 1 {
            content = content.push(
                enz_preferences_row(tr("browser-welcome-unlock"))
                    .subtitle(tr("browser-welcome-unlock-note"))
                    .switch(self.now.desktop_unlock, |on| {
                        message(Command::Toggle("desktop", on))
                    })
                    .switch_hover(false)
                    .tokens(dialog_tokens())
                    .into_element(),
            );
        }
        dialog(tr("browser-welcome-passwords"), content.into(), size)
    }
}

/// A titled dialog with Done, whose content scrolls when the window is low.
fn dialog<'a>(
    title: &'static str,
    content: Element<'a, Message>,
    window: iced::Size,
) -> Element<'a, Message> {
    let done = row![
        Space::new().width(Length::Fill),
        enzui_widgets::button::enz_button(
            tr("browser-done"),
            message(Command::Dialog(ModalHostEvent::Dismissed(
                DismissCause::CloseButton
            )))
        )
        .kind(enzui_widgets::button::ButtonKind::Accent)
        .size(enzui_widgets::button::ButtonSize::Lg)
        .into_element()
    ];
    let body = enzui_widgets::capped_dialog_body::enz_capped_dialog_body(
        vec![
            enz_text(title)
                .size_px(ui_px(18.0))
                .weight_rung(WeightRung::Semibold)
                .heading(enzui_core::semantics::HeadingLevel::Section)
                .into_element(),
        ],
        enzui_widgets::scroll_view::enz_scrollable(content),
        vec![done.into()],
        10.0,
        (window.height - 72.0).max(120.0),
    );
    enzui_widgets::modal_surface::enz_modal_surface(body.into_element())
        .padding(20.0)
        .width(Length::Fixed((window.width - 32.0).min(ui_px(460.0))))
        .into_element()
}
fn row_tokens() -> PreferencesRowTokens {
    PreferencesRowTokens {
        row_height: ui_px(52.0),
        row_height_with_subtitle: ui_px(52.0),
        padding_x: 16.0,
        gap: 12.0,
        icon_slot: ui_px(18.0),
        subtitle_size: ui_px(11.5),
        ..Default::default()
    }
}
fn dialog_tokens() -> PreferencesRowTokens {
    PreferencesRowTokens {
        row_height: ui_px(40.0),
        padding_x: 0.0,
        ..row_tokens()
    }
}
fn line<'a>(inset: f32, color: iced::Color) -> Element<'a, Message> {
    container(
        enzui_widgets::divider::enz_divider()
            .color(color)
            .into_element(),
    )
    .padding([0.0, inset])
    .into()
}
fn pills<'a>(
    id: &'static str,
    label: &'static str,
    pages: Vec<enzui_widgets::inline_view_switcher::InlineSwitcherPage>,
    selected: usize,
    choose: fn(usize) -> Command,
) -> Element<'a, Message> {
    enzui_widgets::inline_view_switcher::enz_inline_view_switcher(pages, selected, move |index| {
        message(choose(index))
    })
    .policy(crate::browser::appearance_ui::PILLS)
    .label_size(12.0)
    .tab_id_prefix(id)
    .aria_label(label)
    .stretch(true)
    .into_element()
}
/// Named controls of one choice, stepped through with the arrow keys.
fn group<'a>(
    label: &'static str,
    role: Role,
    content: impl Into<Element<'a, Message>>,
    step: fn(bool) -> Command,
) -> Element<'a, Message> {
    use iced::keyboard::{Key, key::Named};
    let content = enzui_widgets::keyboard_capture::keyboard_capture(content, move |key, held| {
        if !held.is_empty() {
            return None;
        }
        match key {
            Key::Named(Named::ArrowRight | Named::ArrowDown) => Some(message(step(true))),
            Key::Named(Named::ArrowLeft | Named::ArrowUp) => Some(message(step(false))),
            _ => None,
        }
    });
    enzui_widgets::semantics_container::SemanticsContainer::new(
        content,
        Semantics::new(role).label(label),
    )
    .into()
}
fn protection_levels() -> [&'static str; 3] {
    [
        tr("browser-welcome-off"),
        tr("browser-welcome-balanced"),
        tr("browser-welcome-strict"),
    ]
}
fn details_id(details: Details) -> Id {
    Id::new(match details {
        Details::Protection => "welcome-protection-details",
        Details::Passwords => "welcome-passwords-details",
    })
}
fn password_id(index: usize) -> Id {
    Id::from(format!("welcome-password-{index}"))
}
/// The place one step on from `at` among `count`, round the end.
fn stepped(at: usize, forward: bool, count: usize) -> usize {
    (at + if forward { 1 } else { count - 1 }) % count
}
fn message(command: Command) -> Message {
    c(BrowserCommand::Welcome(command))
}

impl App {
    /// Tab moves between the controls while Welcome is shown.
    pub(crate) fn welcome_subscription(&self) -> Subscription<Message> {
        use enzui_core::focus_traversal::{TraversalBinding, Traversing, traversal_subscription};
        if self.welcome.is_none() {
            return Subscription::none();
        }
        traversal_subscription::<Message>(TraversalBinding::Tab)
            .with(self.window_id)
            .filter_map(|(target, traversing)| match traversing {
                Traversing::Traverse { direction, window } if target == Some(window) => {
                    Some(message(Command::Focus(direction)))
                }
                _ => None,
            })
    }
    pub(crate) fn welcome_command(&mut self, command: Command) -> Task<Message> {
        let Some(state) = self.welcome.as_mut() else {
            return Task::none();
        };
        if state.busy && !matches!(command, Command::Completed(_) | Command::Focus(_)) {
            return Task::none();
        }
        let mut task = Task::none();
        let look = (state.now.mode, state.now.colours);
        match command {
            Command::Layout(index) => {
                state.now.layout = match index {
                    0 => Layout::Top,
                    1 => Layout::Sidebar,
                    _ => Layout::Icons,
                }
            }
            Command::Right(right) => state.now.right = right,
            Command::Mode(index) => {
                state.now.mode = match index {
                    1 => Some(EnzThemeMode::Light),
                    2 => Some(EnzThemeMode::Dark),
                    _ => None,
                }
            }
            Command::Scheme(scheme) => {
                state.now.colours = scheme.map_or(Colours::Desktop, Colours::Scheme);
            }
            Command::StepScheme(forward) => {
                let at = match state.now.colours {
                    Colours::Scheme(index) => index + 1,
                    Colours::Desktop | Colours::Custom => 0,
                };
                let next = stepped(at, forward, SCHEMES + 1);
                state.now.colours = next
                    .checked_sub(1)
                    .map_or(Colours::Desktop, Colours::Scheme);
                task = iced::widget::operation::focus(crate::browser::appearance_ui::swatch_id(
                    "welcome-color",
                    next,
                ));
            }
            Command::Engine(index) => {
                if let Some((id, _)) = state.engines.get(index) {
                    state.now.engine.clone_from(id);
                }
            }
            Command::Protection(level) => {
                let privacy = &mut state.now.privacy;
                privacy.blocking = level.min(2);
                privacy.ads = level != 0;
                privacy.trackers = level != 0;
            }
            Command::Toggle("desktop", on) => state.now.desktop_unlock = on,
            Command::Toggle("notifications", on) => state.now.notifications = on,
            Command::Toggle("assistant", on) => state.now.assistant = on,
            Command::Toggle("cookies", on) => state.now.privacy.third_party_cookies = !on,
            Command::Toggle(key, on) => state.now.privacy.set_control(key, on),
            Command::Passwords(index) => state.now.passwords = index.min(3),
            Command::StepPasswords(forward) => {
                let at = PASSWORDS
                    .iter()
                    .position(|index| *index == state.now.passwords)
                    .unwrap_or(0);
                state.now.passwords = PASSWORDS[stepped(at, forward, PASSWORDS.len())];
                task = iced::widget::operation::focus(password_id(state.now.passwords));
            }
            Command::Details(details) => {
                let (focus, operation) =
                    ModalFocusLifecycle::open("welcome", Some(details_id(details)));
                state.dialog = Some((details, focus));
                task = iced::advanced::widget::operate(operation);
            }
            Command::Dialog(event) => {
                if let Some((_, focus)) = &state.dialog {
                    let outcome = focus.reduce(event);
                    if outcome.dismissed().is_some() {
                        state.dialog = None;
                    }
                    task = outcome.into_task();
                }
            }
            Command::Focus(direction) => {
                task = self.window_id.map_or_else(Task::none, |window| {
                    enzui_core::app_runtime::window_operation_task(
                        window,
                        enzui_core::focus::traversal_operation(direction),
                    )
                });
            }
            Command::Skip | Command::Finish => {
                if matches!(command, Command::Skip) {
                    state.now = state.start.clone();
                }
                state.keep = state.set_up && matches!(command, Command::Skip);
                state.busy = true;
                state.notice.clear();
                task = self.welcome_save();
            }
            Command::Completed(result) => {
                state.busy = false;
                if let Err(error) = result {
                    state.notice = error;
                    return Task::none();
                }
                return self.welcome_finish();
            }
        }
        if let Some(state) = &self.welcome {
            let chosen = (state.now.mode, state.now.colours);
            if chosen != look {
                let kept = (state.start.mode, state.start.colours);
                self.appearance_try(chosen, kept);
            }
        }
        task
    }
    /// The window closes: a look tried in Welcome ends with it.
    pub(crate) fn welcome_left(&mut self) {
        if let Some(state) = &self.welcome {
            let kept = (state.start.mode, state.start.colours);
            self.appearance_try(kept, kept);
        }
    }
    fn welcome_save(&mut self) -> Task<Message> {
        let Some(state) = &self.welcome else {
            return Task::none();
        };
        let mut saved = self.browser.saved.clone();
        state.apply_preferences(&mut saved);
        let settings = (!state.keep).then(|| state.settings(&self.browser.credentials.settings));
        let look = ((state.now.mode, state.now.colours) != (state.start.mode, state.start.colours))
            .then(|| self.appearance_tried());
        let path = crate::browser::state_path();
        crate::browser::import_page::background(
            "welcome-preferences",
            move || {
                // First: a theme file edited by hand can refuse, and then
                // nothing else may say that the profile is set up.
                if let Some((path, look)) = look {
                    crate::appearance::save(&path?, &look)?;
                }
                if let Some(settings) = settings {
                    credentials::config::save(&credentials::config::path(), &settings)?;
                }
                let parent = path
                    .parent()
                    .ok_or("Invalid browser profile settings path.")?;
                enzui_security::secure_dir::ensure_private_dir(parent)
                    .map_err(|_| "Could not open this profile's settings safely.".to_owned())?;
                let mut authority =
                    enzui_core::state_authority::StateAuthority::open_or_create_tightening(&path)
                        .map_err(|_| "Could not open this profile's settings safely.".to_owned())?;
                let bytes = serde_json::to_vec(&saved)
                    .map_err(|_| "Could not encode welcome preferences.".to_owned())?;
                authority
                    .publish(&bytes)
                    .map_err(|_| "Could not save welcome preferences. Try again.".to_owned())?;
                Ok(())
            },
            |result| message(Command::Completed(result)),
        )
    }
    /// Applies the saved choices to the window and leaves Welcome.
    fn welcome_finish(&mut self) -> Task<Message> {
        let Some(state) = self.welcome.take() else {
            return Task::none();
        };
        state.apply_preferences(&mut self.browser.saved);
        if !state.keep {
            self.browser.credentials.settings = state.settings(&self.browser.credentials.settings);
        }
        if let Ok((settings, Some(identity))) =
            credentials::config::load_authorized(&credentials::config::path())
        {
            self.credential_preferences_changed(&settings, identity);
        }
        let look = self.appearance_kept();
        if state.has_launch_urls {
            let task = self.update(Message::BrowserGo);
            self.browser.save();
            return Task::batch([look, task]);
        }
        let task = self.browser_command(BrowserCommand::Navigate("enzim://newtab".into()));
        Task::batch([look, task])
    }
}

#[cfg(test)]
mod tests {
    use crate::browser::Saved;

    #[test]
    fn the_assistant_is_off_only_on_a_new_profile() {
        let start = |json: &str, exists| {
            let mut saved: Saved = serde_json::from_str(json).unwrap();
            saved.first_run(exists);
            (saved.welcome_version, saved.assistant.enabled)
        };
        assert_eq!(start("{}", false), (Some(0), false));
        // Settings saved before the choice existed, and with it made.
        assert_eq!(start("{}", true), (Some(1), true));
        assert_eq!(start(r#"{"welcome_version":1}"#, true), (Some(1), true));
        assert_eq!(
            start(r#"{"assistant":{"enabled":false}}"#, true),
            (Some(1), false)
        );
    }
}
