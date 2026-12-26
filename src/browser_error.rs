use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{column, container, row, text};

impl App {
    pub(super) fn navigation_error_view(&self, error: &str) -> Element<'_, Message> {
        if let Some(reason) = crate::startup::renderer_probe::failure() {
            let palette = &self.look().palette;
            let body = column![
                glyph("shield-alert", 38.),
                text(crate::i18n::tr("browser-webkit-could-not-start"))
                    .size(ui_px(28.0))
                    .font(enzui_theme::text_defaults::font(
                        enzui_theme::FontRole::Ui,
                        enzui_theme::WeightRung::Semibold,
                    )),
                text(reason).size(ui_px(14.0)).color(palette.text_muted),
                text(crate::i18n::tr(
                    "browser-restart-browser-to-run-the-renderer-check-again"
                ))
                .size(ui_px(14.0))
                .color(palette.text_muted),
            ]
            .spacing(16)
            .width(Length::Fill);
            return self.error_page(body.into());
        }
        match self.webview.borrow().native_worker_error.clone() {
            Some(crate::webview_native::NativeWorkerError::Renderer { memory }) => {
                return self.page_stopped_view(memory);
            }
            Some(crate::webview_native::NativeWorkerError::Certificate { host }) => {
                return self.certificate_view(host);
            }
            _ => {}
        }
        let status = match self.webview.borrow().native_worker_error {
            Some(crate::webview_native::NativeWorkerError::Http { status }) => Some(status),
            _ => None,
        };
        let unresolved = match self.webview.borrow().native_worker_error {
            Some(crate::webview_native::NativeWorkerError::Unresolved { offline }) => Some(offline),
            _ => None,
        };
        let not_allowed = match &self.webview.borrow().native_worker_error {
            Some(crate::webview_native::NativeWorkerError::DestinationRefused { url, why }) => {
                Some(refusal_text(&host_of(url), *why))
            }
            _ => None,
        };
        let history = self.webview.borrow().history_refusal();
        let local_target = self
            .refused_local_address()
            .and_then(|url| local::origin(&url).map(|origin| (url, origin)));
        let (title, detail) = match status {
            None if unresolved == Some(true) => (
                "No internet connection",
                "Connect to Wi-Fi or mobile data, then try again.",
            ),
            None if unresolved.is_some() => (
                "Can’t find this site",
                "The site’s address couldn’t be resolved. Check the spelling and your internet connection, then try again.",
            ),
            Some(403) => (
                "Access denied",
                "This website refused the request. It may need you to sign in, or it may not be ready yet.",
            ),
            Some(404 | 410) => (
                "Page not found",
                "This address does not have a page. Check the link or try again later.",
            ),
            Some(429) => (
                "Too many requests",
                "This website needs a little time before accepting another request. Try again shortly.",
            ),
            Some(500..=599) => (
                "The website is having trouble",
                "The server could not complete the request. Try again in a moment.",
            ),
            Some(_) => (
                "The request could not be completed",
                "This website rejected the request. Check the address or try again later.",
            ),
            None => match history {
                Some(crate::webview::HistoryRefusal::SignInExpired) => (
                    "This sign-in page has expired",
                    "The app that asked you to sign in has already received this answer. If it still needs you, start signing in again from the app.",
                ),
                Some(crate::webview::HistoryRefusal::Local) => (
                    "This page could not be opened",
                    "The page you went to in this tab's history is on this computer or your local network, and this tab no longer allows it. Open its address again to allow it.",
                ),
                Some(crate::webview::HistoryRefusal::Other) => (
                    "This page could not be opened",
                    "Browser no longer opens the page you went to in this tab's history.",
                ),
                None if error.starts_with(crate::desktop_files::OPEN_FAILED) => (
                    crate::i18n::tr("browser-file-could-not-be-opened"),
                    crate::i18n::tr("browser-file-could-not-be-opened-detail"),
                ),
                None => (
                    "This page could not be opened",
                    "Check the address and your connection, then try again.",
                ),
            },
        };
        let p = &self.look().palette;
        let mut body =
            column![
            glyph(
                if status.is_some() {
                    "circle-alert"
                } else {
                    "globe-off"
                },
                38.
            ),
            text(title).size(ui_px(28.0)).font(enzui_theme::text_defaults::font(
                enzui_theme::FontRole::Ui,
                enzui_theme::WeightRung::Semibold
            )),
            text(if let Some(refused) = not_allowed {
                refused
            } else if let Some((_, origin)) = &local_target {
                format!(
                    "{origin} is on your local network. Browser opens it only when you allow it."
                )
            } else {
                detail.to_owned()
            })
            .size(ui_px(14.0))
            .color(p.text_muted),
        ]
            .spacing(16)
            .width(Length::Fill);
        if let Some((address, command)) = self.extension_recovery() {
            body = body
                .push(
                    text(format!(
                        "Look for a copy on the Internet Archive? This sends only {address}"
                    ))
                    .size(ui_px(13.0)),
                )
                .push(action("Find archived copy", "history", command));
        }
        if let Some(status) = status {
            body = body.push(
                text(format!("HTTP {status}"))
                    .size(ui_px(12.0))
                    .color(p.text_muted),
            );
        }
        // After a refused back or forward step the tab still holds the page
        // in the address bar; the step itself cannot be tried again.
        let retry = if history.is_some() {
            enzui_widgets::button::enz_button(
                crate::i18n::tr("browser-return-to-page"),
                Message::BrowserReload,
            )
            .icon("arrow-right")
        } else {
            enzui_widgets::button::enz_button(
                crate::i18n::tr("browser-try-again"),
                Message::BrowserGo,
            )
            .icon("rotate-cw")
        };
        body = body.push(
            row![
                retry
                    .kind(enzui_widgets::button::ButtonKind::Accent)
                    .into_element(),
                action("Details", "info", Command::Panel(Panel::Security)),
            ]
            .spacing(10),
        );
        if let Some((target, _)) = local_target {
            let mut open = column![
                action("Open address", "arrow-right", Command::OpenLocal),
                text(crate::i18n::tr(
                    "browser-allows-this-destination-in-this-container-while"
                ))
                .size(ui_px(12.0))
                .color(p.text_muted),
            ]
            .spacing(8);
            // Only an address that names a local device by itself; a public
            // name that resolved to the local network is asked every time.
            if local::names_local_network(&target) {
                open = open.push(
                    enzui_widgets::checkbox::enz_checkbox(
                        self.browser.local_dont_ask,
                        "Don't ask again for local network addresses",
                        |value| c(Command::LocalDontAsk(value)),
                    )
                    .size(enzui_widgets::checkbox::CheckboxSize::Sm)
                    .into_element(),
                );
            }
            body = body.push(open);
        } else if status.is_none()
            && history.is_none()
            && (error.contains("Cleartext") || error.contains("cleartext"))
        {
            body = body.push(
                text(crate::i18n::tr(
                    "browser-this-address-uses-http-try-its-https-address-if",
                ))
                .size(ui_px(13.0))
                .color(p.text_muted),
            );
        }
        self.error_page(body.into())
    }
    /// The site's certificate failed validation. Continuing is offered for
    /// this host alone and said to be unsafe: it is what a person needs for
    /// a device on their own network, and what an attacker hopes for.
    fn certificate_view(&self, host: String) -> Element<'_, Message> {
        let p = &self.look().palette;
        let body = column![
            glyph("shield-alert", 38.),
            text(crate::i18n::tr("browser-this-connection-is-not-private")).size(ui_px(28.0)).font(
                enzui_theme::text_defaults::font(
                    enzui_theme::FontRole::Ui,
                    enzui_theme::WeightRung::Semibold
                )
            ),
            text(format!(
                "The certificate of {host} could not be verified, so nothing proves this is really that site. Someone on the network could be reading or changing what you see."
            ))
            .size(ui_px(14.0))
            .color(p.text_muted),
            row![
                enzui_widgets::button::enz_button(crate::i18n::tr("browser-try-again"), Message::BrowserGo)
                    .icon("rotate-cw")
                    .kind(enzui_widgets::button::ButtonKind::Accent)
                    .into_element(),
                action("Details", "info", Command::Panel(Panel::Security)),
            ]
            .spacing(10),
        ]
        .spacing(16)
        .width(Length::Fill);
        // No password belongs on a site that cannot prove who it is.
        let body = if self.browser.temporary_sign_in {
            body
        } else {
            body.push(
                column![
                    action(
                        format!("Continue to {host} (unsafe)"),
                        "arrow-right",
                        Command::TrustCertificate
                    ),
                    text(crate::i18n::tr(
                        "browser-only-for-a-site-or-device-you-know-such-as-one-o"
                    ))
                    .size(ui_px(12.0))
                    .color(p.text_muted),
                ]
                .spacing(8),
            )
        };
        self.error_page(body.into())
    }
    /// The page's own process ended. Nothing of the page is left to show;
    /// a reload starts a fresh process on the same address.
    fn page_stopped_view(&self, memory: bool) -> Element<'_, Message> {
        let p = &self.look().palette;
        let body = column![
            glyph("circle-alert", 38.),
            text(crate::i18n::tr("browser-this-page-stopped-working"))
                .size(ui_px(28.0))
                .font(enzui_theme::text_defaults::font(
                    enzui_theme::FontRole::Ui,
                    enzui_theme::WeightRung::Semibold
                )),
            text(if memory {
                "It was using too much memory and was closed. Reload to open it again."
            } else {
                "Something went wrong while showing it. Reload to open it again."
            })
            .size(ui_px(14.0))
            .color(p.text_muted),
            row![
                enzui_widgets::button::enz_button(
                    crate::i18n::tr("browser-reload"),
                    Message::BrowserReload
                )
                .icon("rotate-cw")
                .kind(enzui_widgets::button::ButtonKind::Accent)
                .into_element()
            ],
        ]
        .spacing(16)
        .width(Length::Fill);
        self.error_page(body.into())
    }
    /// An error's page: in the middle of the page area, and in a low window
    /// from its top with the rest in reach by scrolling.
    fn error_page<'a>(&self, body: Element<'a, Message>) -> Element<'a, Message> {
        let body = container(body).width((self.content_width() - 48.).clamp(180., 480.));
        if self.browser.viewport.height < 620. {
            enzui_widgets::scroll_view::enz_scrollable(
                container(body).padding(24).center_x(Length::Fill),
            )
            .height(Length::Fill)
            .into()
        } else {
            container(body).padding(24).center(Length::Fill).into()
        }
    }
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_owned())
}

// What the error page says about an address the destination policy refused.
fn refusal_text(host: &str, why: crate::webview_native::Refusal) -> String {
    use crate::webview_native::Refusal;
    match why {
        Refusal::Local => format!(
            "Browser does not open {host}: websites may not send you to this address, because it can lead to this computer or your local network."
        ),
        Refusal::NotFound => {
            format!(
                "Browser could not find {host}. Check the address and your internet connection."
            )
        }
        Refusal::Cleartext => {
            format!(
                "Browser does not open {host} because it does not use a secure (HTTPS) connection."
            )
        }
        Refusal::Credentials => {
            "Browser does not open addresses that contain a user name or password.".to_owned()
        }
        Refusal::Scheme => "Browser does not open this kind of address from a website.".to_owned(),
        Refusal::Redirects => {
            format!("{host} sent this tab to other addresses too many times in a row.")
        }
        Refusal::Other => format!("Browser did not open {host}."),
    }
}
