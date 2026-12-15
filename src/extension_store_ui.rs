use super::*;
use iced::Subscription;

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "iced subscription builders receive their data by reference"
)]
fn wake(deadline: &u64) -> impl iced::futures::Stream<Item = ()> + Send + 'static + use<> {
    let delay = deadline.saturating_sub(store::now()).min(store::DAY);
    iced::futures::stream::once(async move {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
    })
}

impl App {
    pub(crate) fn store_subscription(&self) -> Subscription<Message> {
        let saved = &self.browser.saved;
        if !saved
            .extensions
            .entries()
            .iter()
            .any(|e| e.store.as_ref().is_some_and(store::Source::allowed))
        {
            return Subscription::none();
        }
        Subscription::run_with(saved.store_clock.next, wake)
            .map(|()| message(ExtensionCommand::CheckStore))
    }

    pub(super) fn start_store(&mut self, request: Option<store::Request>) -> Task<Message> {
        if self.browser.private || self.popup_window {
            return Task::none();
        }
        if let Some(req) = &request {
            if self.browser.saved.tabs[self.browser.saved.active]
                .container
                .is_some()
            {
                self.browser
                    .toasts
                    .error("extensions", "Use a regular tab to install extensions.");
                return Task::none();
            }
            if self.browser.store_request.is_some() {
                return Task::none();
            }
            self.open_internal_page(InternalPage::Settings);
            self.browser.extension_review = None;
            self.browser.store_request = Some(req.clone());
            self.reset_library_scroll();
        }
        let registry = self.browser.saved.extensions.clone();
        let floor = self.browser.saved.store_clock.issued;
        Task::perform(
            async move {
                let target = request.clone();
                let result = tokio::task::spawn_blocking(move || {
                    store::fetch(&registry, target.as_ref(), floor).map(Arc::new)
                })
                .await
                .unwrap_or_else(|_| Err("Store check interrupted.".into()));
                (request, result)
            },
            |(req, result)| message(ExtensionCommand::Checked(req, result)),
        )
    }

    pub(super) fn finish_store(
        &mut self,
        request: Option<store::Request>,
        result: Result<Arc<store::Batch>, String>,
    ) {
        let manual = request.is_some();
        let show = manual && self.settings_page_is_open() && self.browser.store_request == request;
        if show {
            self.browser.store_request = None;
        }
        let now = store::now();
        let saved = &mut self.browser.saved;
        let clock = &mut saved.store_clock;
        let reg = &mut saved.extensions;
        let result = result.and_then(|batch| {
            if batch.issued < clock.issued || now >= batch.expires {
                Err("Catalogue expired or superseded. Check again.".into())
            } else {
                Ok(batch)
            }
        });
        if !manual {
            clock.next = now
                + if result.as_ref().is_ok_and(|b| b.error.is_none()) {
                    store::DAY
                } else {
                    3600
                };
        }
        let batch = match result {
            Ok(b) => b,
            Err(e) => {
                if show {
                    self.browser.toasts.error("extensions", e);
                }
                if !manual {
                    self.browser.save();
                }
                return;
            }
        };
        clock.issued = batch.issued;
        match reg.revoke(&batch) {
            Ok(true) => {
                self.browser.extension_review = None;
                self.browser
                    .toasts
                    .error("extensions", "A withdrawn store extension was turned off.");
            }
            Ok(false) => {}
            Err(e) => {
                self.browser.toasts.error("extensions", e);
                return;
            }
        }
        if let Some(e) = &batch.error
            && show
        {
            self.browser.toasts.error("extensions", e.clone());
        }
        let mut ask = false;
        for p in &batch.packages {
            let m = &p.manifest;
            let update = match reg.store_update(p) {
                Ok(u) => u,
                Err(e) => {
                    if show {
                        self.browser.toasts.error("extensions", e);
                    }
                    continue;
                }
            };
            if !manual {
                match update {
                    Some(true) => {
                        if let Err(e) = reg.install_store(p, false, clock) {
                            self.browser.toasts.error("extensions", e);
                        } else {
                            clock.pending.retain(|r| r.id != m.id);
                        }
                    }
                    Some(false) => {
                        let req = store::Request {
                            id: m.id.clone(),
                            version: m.version.clone(),
                        };
                        if !clock.pending.contains(&req) {
                            clock.pending.retain(|r| r.id != m.id);
                            clock.pending.push(req);
                            ask = true;
                        }
                    }
                    None => {}
                }
            } else if show {
                let revision = reg.revision().to_owned();
                let replaces = reg
                    .entries()
                    .iter()
                    .find(|e| e.manifest.id == m.id)
                    .map(|old| format!("{} · v{}", old.manifest.name, old.manifest.version));
                self.browser.extension_review = Some(InstallReview {
                    token: format!("store:{}:{}:{}", p.issued, revision, m.digest()),
                    revision,
                    replaces,
                    manifest: Arc::clone(m),
                    package: Some(p.clone()),
                    reset: update == Some(false),
                });
            }
        }
        clock.pending.retain(|r| {
            reg.entries().iter().any(|e| {
                e.manifest.id == r.id && e.store.as_ref().is_some_and(store::Source::allowed)
            })
        });
        if ask {
            self.browser
                .toasts
                .done("Extension permissions changed. Review updates in Settings → Extensions.");
        }
        self.browser.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_review_stays_on_the_settings_page_after_opening_it() {
        let mut app = crate::browser::browser_tests::app();
        let _ = app.browser_command(Command::Panel(Panel::Settings));
        assert!(app.settings_page_is_open());
        let request = store::Request {
            id: "archive-lens".into(),
            version: "1.3".into(),
        };
        let _ = app.start_store(Some(request));
        assert!(app.settings_page_is_open());
        app.browser.store_request = Some(store::Request {
            id: "archive-lens".into(),
            version: "1.3".into(),
        });
        let package = store::tests::archive_package();
        app.finish_store(
            Some(store::Request {
                id: "archive-lens".into(),
                version: "1.3".into(),
            }),
            Ok(Arc::new(store::tests::batch(package))),
        );
        let token = app.browser.extension_review.as_ref().unwrap().token.clone();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Install(token)));
        assert!(app.browser.saved.extensions.entries()[0].store.is_some());
        assert!(!app.browser.saved.extensions.entries()[0].enabled);
        let revision = app.browser.saved.extensions.revision().to_owned();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Change(
            revision,
            "archive-lens".into(),
            Some(true),
        )));
        assert!(app.browser.saved.extensions.entries()[0].enabled);
        let restored: Saved = serde_json::from_slice(
            &serde_json::to_vec(&app.browser.saved).expect("serialize enabled store entry"),
        )
        .expect("restore enabled store entry");
        assert!(restored.extensions.entries()[0].enabled);
    }
}
