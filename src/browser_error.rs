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
            Some(crate::webview_native::NativeWorkerError::LoopbackMissing { .. }) => Some(404),
            _ => None,
        };
        let mut https = None;
        let not_allowed = match &self.webview.borrow().native_worker_error {
            Some(crate::webview_native::NativeWorkerError::DestinationRefused { url, why }) => {
                if matches!(why, crate::webview_native::Refusal::Cleartext)
                    && let Some((detail, retry)) = http_destination(url)
                {
                    https = Some(retry);
                    Some(detail)
                } else {
                    Some(refusal_text(&host_of(url), *why))
                }
            }
            _ => None,
        };
        let show_http_hint =
            not_allowed.is_none() && (error.contains("Cleartext") || error.contains("cleartext"));
        let behind = self.webview.borrow().behind();
        let form_failed = self.webview.borrow().form_failed();
        let history = self.webview.borrow().history_refusal();
        let local_target = self
            .refused_local_address()
            .and_then(|url| local::origin(&url).map(|origin| (url, origin)));
        let missing_file = match &self.webview.borrow().native_worker_error {
            Some(crate::webview_native::NativeWorkerError::LoopbackMissing { url }) => self
                .local_files
                .display_uri(url)
                .and_then(|uri| crate::desktop_files::file_path(&uri)),
            _ => None,
        };
        let no_file = missing_file.is_some();
        let status = status.filter(|_| !no_file);
        let file_failed = no_file || error.starts_with(crate::desktop_files::OPEN_FAILED);
        let (title, detail) = match status {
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
                // The document portal hides the files beside the one it lends.
                None if missing_file
                    .as_deref()
                    .is_some_and(crate::local_copies::lent) =>
                {
                    (
                        crate::i18n::tr("browser-file-could-not-be-opened"),
                        crate::i18n::tr("browser-file-beside-the-opened-one-detail"),
                    )
                }
                None if file_failed => (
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
            } else if file_failed
                && let Some(path) = missing_file.or_else(|| {
                    crate::desktop_files::file_path(
                        &self.browser.saved.tabs[self.browser.saved.active].url,
                    )
                })
            {
                format!("{}\n{detail}", path.display())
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
        if form_failed {
            body = body.push(form_note(p.text_muted));
        }
        // After a refused back or forward step the tab still holds the page
        // in the address bar; the step itself cannot be tried again.
        let retry = if behind.is_some() && (no_file || !self.webview.borrow().uncommitted_failure())
        {
            return_button()
        } else if history.is_some() {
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
                (!file_failed && self.browser.web_app.is_none()).then(|| action(
                    "Details",
                    "info",
                    Command::Panel(Panel::Security)
                )),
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
        } else if let Some(url) = https {
            body = body.push(action("Try HTTPS", "arrow-right", Command::Navigate(url)));
        } else if status.is_none() && history.is_none() && show_http_hint {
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
    /// Leaves the error for the page behind it: the page a refused link or a
    /// failed form came from, as the person left it. Nothing is sent again.
    pub(crate) fn return_to_page(&mut self) -> Task<Message> {
        use crate::webview_native::{Behind, BrowserAction};
        let (behind, page, can_go_back) = {
            let webview = self.webview.borrow();
            let page = webview.location.clone();
            (webview.behind(), page, webview.can_go_back)
        };
        let Some(behind) = behind else {
            return Task::none();
        };
        if behind == Behind::FormAnswer && can_go_back {
            self.submit_browser_action(BrowserAction::Back);
            return Task::none();
        }
        let tab = &self.browser.saved.tabs[self.browser.saved.active];
        let page = page.filter(|page| !page.is_empty() && page != "about:blank");
        // A tab or window opened for the request alone has no page of its own.
        if (behind == Behind::FormAnswer || page.is_none())
            && (self.popup_window || self.browser.popup_openers.contains_key(&tab.key))
        {
            return self.popup_close_requested(tab.key);
        }
        self.webview.borrow_mut().uncover_page();
        if let Some(page) = page {
            let page = self.local_files.display_uri(&page).unwrap_or(page);
            self.address.clone_from(&page);
            self.address_dirty = false;
            self.browser.saved.tabs[self.browser.saved.active].url = page;
        }
        Task::none()
    }
    /// The site's certificate failed validation. Continuing is offered for
    /// this host alone and said to be unsafe: it is what a person needs for
    /// a device on their own network, and what an attacker hopes for.
    fn certificate_view(&self, host: String) -> Element<'_, Message> {
        let p = &self.look().palette;
        let form_failed = self.webview.borrow().form_failed();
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
            form_failed.then(|| form_note(p.text_muted)),
            row![
                if form_failed {
                    return_button()
                } else {
                    enzui_widgets::button::enz_button(
                        crate::i18n::tr("browser-try-again"),
                        Message::BrowserGo,
                    )
                    .icon("rotate-cw")
                }
                    .kind(enzui_widgets::button::ButtonKind::Accent)
                    .into_element(),
                self.browser.web_app.is_none().then(|| action("Details", "info", Command::Panel(Panel::Security))),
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

// Back to the page behind the error.
fn return_button() -> enzui_widgets::button::EnzButton<'static, Message> {
    enzui_widgets::button::enz_button(
        crate::i18n::tr("browser-return-to-page"),
        c(Command::ReturnToPage),
    )
    .icon("arrow-left")
}

// What a person does about a form whose answer did not load.
fn form_note<'a>(color: iced::Color) -> Element<'a, Message> {
    text(crate::i18n::tr("browser-form-is-not-sent-again"))
        .size(ui_px(14.0))
        .color(color)
        .into()
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_owned())
}

pub(crate) fn http_destination(address: &str) -> Option<(String, String)> {
    let mut url = url::Url::parse(address).ok()?;
    if url.scheme() != "http" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let target = &url[..url::Position::AfterPath];
    let detail = format!(
        "The site sent you to {target}. Browser blocked that address because it uses HTTP."
    );
    url.set_scheme("https").ok()?;
    Some((detail, url.into()))
}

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
        Refusal::Cleartext => format!("Browser blocked an HTTP address on {host}."),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::webview_native::{Behind, NativeWorkerError};

    #[test]
    fn trying_https_clears_the_previous_cleartext_refusal() {
        let mut app = browser_tests::app();
        app.address = "https://example.org/start".into();
        let target = "http://example.org/help?page=2";
        let why = crate::webview_native::Refusal::Cleartext;
        {
            let mut view = app.webview.borrow_mut();
            view.native_error = Some("refused".into());
            view.native_worker_error = Some(NativeWorkerError::DestinationRefused {
                url: target.into(),
                why,
            });
        }
        let (detail, retry) = http_destination(target).expect("HTTP");
        assert!(detail.contains("http://example.org/help"));
        let _ = app.update(c(Command::Navigate(retry)));
        assert_eq!(app.address, "https://example.org/help?page=2");
        assert!(app.webview.borrow().native_error.is_none());
        assert!(app.webview.borrow().native_worker_error.is_none());
    }

    #[test]
    fn leaving_a_failed_form_uncovers_its_page_and_sends_nothing() {
        for leave in [
            Message::BrowserReload,
            c(Command::ReturnToPage),
            c(Command::TrustCertificate),
        ] {
            let mut app = browser_tests::app();
            app.address = "https://shop.example/order".into();
            {
                let mut webview = app.webview.borrow_mut();
                webview.location = Some("https://shop.example/basket".into());
                webview.native_error = Some("failed".into());
                webview.native_worker_error = Some(NativeWorkerError::Certificate {
                    host: "shop.example".into(),
                });
                webview.behind = Some(Behind::Form);
            }
            let _ = app.update(leave);
            assert!(app.webview.borrow().native_error.is_none());
            assert_eq!(app.address, "https://shop.example/basket");
            assert!(app.pending_navigation.is_none());
        }
    }
}
