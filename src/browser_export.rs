use super::*;
use enzui_theme::text_scale::ui_px;
use iced::widget::{Space, column, container, row, text};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) const SAVE_TAG: u64 = u64::MAX - 1;
#[derive(Clone, Debug)]
pub(crate) enum ExportCommand {
    Open,
    Format(usize),
    Paper(usize),
    Backgrounds,
    Landscape,
    Begin,
    Screenshot,
    Ready(u64, Result<crate::native_jobs::Payload, String>),
    Written(Result<PathBuf, String>),
}
#[derive(Default)]
pub(crate) struct ExportState {
    paper: usize,
    backgrounds: bool,
    landscape: bool,
    preparing: Option<(u64, iced::task::Handle)>,
    saving: bool,
    notice: String,
    pending: BTreeMap<u64, Arc<Vec<u8>>>,
    format: usize,
    title: String,
    print_key: String,
}
impl ExportState {
    fn busy(&self) -> bool {
        self.preparing.is_some() || self.saving
    }
}

impl App {
    pub(super) fn export_command(&mut self, command: ExportCommand) -> Task<Message> {
        use ExportCommand::*;
        match command {
            Open => {
                let key = self.browser.saved.tabs[self.browser.saved.active].key;
                if self.browser.pdf.is_some() || self.browser.pdf_requests.contains_key(&key) {
                    return self.pdf_command(crate::browser_pdf::PdfCommand::Save);
                }
                self.browser.panel = Panel::Export;
                if !self.browser.export.busy() {
                    self.browser.export.notice.clear();
                }
            }
            Format(value) => {
                let state = &mut self.browser.export;
                if !state.saving && state.format != value.min(3) {
                    state.preparing = None;
                    state.format = value.min(3);
                    state.notice.clear();
                }
            }
            Paper(value) => {
                if !self.browser.export.busy() {
                    self.browser.export.paper = value;
                }
            }
            Backgrounds => {
                if !self.browser.export.busy() {
                    self.browser.export.backgrounds = !self.browser.export.backgrounds;
                }
            }
            Landscape => {
                if !self.browser.export.busy() {
                    self.browser.export.landscape = !self.browser.export.landscape;
                }
            }
            Begin | Screenshot => {
                if self.browser.export.busy() {
                    return Task::none();
                }
                self.browser.panel = Panel::Export;
                if matches!(command, Screenshot) {
                    self.browser.export.format = 3;
                }
                self.browser.export.title = self.browser.saved.tabs[self.browser.saved.active]
                    .title
                    .clone();
                self.browser.export.print_key =
                    super::print::document_key(&self.browser.saved.tabs[self.browser.saved.active]);
                let format = self.browser.export.format;
                let (job, receiver) = crate::native_jobs::Job::new();
                let id = job.id;
                let state = &mut self.browser.export;
                let (mut width, mut height) = if state.paper == 1 {
                    (612., 792.)
                } else {
                    (595.2756, 841.8898)
                };
                if state.landscape {
                    std::mem::swap(&mut width, &mut height);
                }
                let settings = enzui_webkit::printing::PdfPrintSettings {
                    paper_width: width,
                    paper_height: height,
                    print_backgrounds: state.backgrounds,
                    ..Default::default()
                };
                state.notice = "Preparing page…".into();
                self.submit_browser_action(match format {
                    1 => BrowserAction::ExportHtml { job },
                    2 => BrowserAction::ExportMhtml { job },
                    3 => BrowserAction::ExportScreenshot { job },
                    _ => BrowserAction::ExportPdf { settings, job },
                });
                let (task, handle) =
                    Task::perform(crate::native_jobs::receive(receiver), move |result| {
                        c(Command::Export(Ready(id, result)))
                    })
                    .abortable();
                self.browser.export.preparing = Some((id, handle.abort_on_drop()));
                return task;
            }
            Ready(id, result) => {
                if self.browser.export.preparing.as_ref().map(|(job, _)| *job) != Some(id) {
                    return Task::none();
                }
                self.browser.export.preparing = None;
                self.browser.export.notice.clear();
                let result = result.and_then(|payload| match payload {
                    crate::native_jobs::Payload::Pdf(doc) => Ok(Arc::new(doc.into_bytes())),
                    crate::native_jobs::Payload::Bytes(bytes) => Ok(bytes),
                    crate::native_jobs::Payload::Json(serde_json::Value::String(html))
                        if html.len() <= 64 * 1024 * 1024 =>
                    {
                        Ok(Arc::new(html.into_bytes()))
                    }
                    _ => Err("Unexpected page export result.".into()),
                });
                match result {
                    Ok(document) => {
                        self.browser.export.pending.insert(id, document);
                        let title = &self.browser.export.title;
                        let mut filename: String = title
                            .chars()
                            .map(|ch| {
                                if ch.is_control() || "/\\:*?\"<>|".contains(ch) {
                                    '_'
                                } else {
                                    ch
                                }
                            })
                            .take(100)
                            .collect();
                        while filename.len() > 200 {
                            filename.pop();
                        }
                        // The chooser only needs a hint. A sandbox may have no
                        // write access to Downloads until the user picks a file.
                        let folder = if std::env::var_os("ENZIM_QA").is_some() {
                            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("work/overnight/exports")
                        } else {
                            crate::downloads::folder()
                        };
                        let extension = ["pdf", "html", "mhtml", "png"][self.browser.export.format];
                        match self.browser.chooser.start(
                            (SAVE_TAG, enzui_webkit::page::PageRequestId::new(id)),
                            enzui_core::portal::backend::PortalOperation::SaveFile,
                            enzui_core::portal::chooser::ChooserOptions::new()
                                .title(format!("Save page as {}", extension.to_ascii_uppercase()))
                                .current_folder(folder)
                                .current_name(format!(
                                    "{}.{extension}",
                                    if filename.trim().is_empty() {
                                        "Page"
                                    } else {
                                        filename.trim()
                                    }
                                )),
                        ) {
                            Ok(()) => {
                                self.browser.export.saving = true;
                                self.browser.export.notice =
                                    "Page ready. Choose where to save it in the file chooser."
                                        .into();
                            }
                            Err(e) => {
                                self.browser.export.pending.remove(&id);
                                self.browser
                                    .toasts
                                    .error("export", format!("Could not open Save: {e:?}"));
                            }
                        }
                    }
                    Err(error) => {
                        self.browser.toasts.error(
                            "export",
                            format!("Could not prepare the page for saving. {error}"),
                        );
                    }
                }
            }
            Written(result) => {
                self.browser.export.saving = false;
                match result {
                    Ok(path) => {
                        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                        self.browser
                            .downloads
                            .completed(path.clone(), size, "Saved page".into());
                        let text = format!("Saved {}", path.display());
                        if self.browser.export.format == 0 {
                            self.browser
                                .toasts
                                .done_for(&self.browser.export.print_key, text);
                        } else {
                            self.browser.toasts.done(text);
                        }
                    }
                    Err(error) => {
                        // Back to the export options, to try again.
                        self.browser.panel = Panel::Export;
                        self.browser.export.notice.clear();
                        self.browser
                            .toasts
                            .error("export", format!("Save failed: {error}"));
                    }
                }
            }
        }
        Task::none()
    }
    pub(super) fn export_file_chosen(
        &mut self,
        id: u64,
        outcome: enzui_core::portal::PortalOutcome<enzui_core::portal::op::FileResult>,
    ) -> Task<Message> {
        use enzui_core::portal::PortalOutcome;
        let Some(bytes) = self.browser.export.pending.remove(&id) else {
            return Task::none();
        };
        let destination = match outcome {
            PortalOutcome::Completed(result) => result
                .local_paths()
                .into_iter()
                .next()
                .ok_or("Choose a local file to save the page."),
            PortalOutcome::Cancelled(_) => Err("Save cancelled."),
            PortalOutcome::Denied => Err("Permission to save the page was denied."),
            _ => Err("The file chooser could not select a destination. Try again."),
        };
        let path = match destination {
            Ok(path) => path,
            Err(message) => {
                self.browser.export.saving = false;
                self.browser.panel = Panel::Export;
                self.browser.export.notice = message.into();
                return Task::none();
            }
        };
        self.browser.export.notice.clear();
        if self.browser.panel == Panel::Export {
            self.browser.panel = Panel::None;
        }
        Task::perform(
            async move { write_atomic(&path, &bytes, id).map(|()| path) },
            |result| c(Command::Export(ExportCommand::Written(result))),
        )
    }
    pub(super) fn export_panel(&self) -> Element<'_, Message> {
        let state = &self.browser.export;
        let formats = vec![
            "PDF document".into(),
            "HTML document".into(),
            "MHTML web archive".into(),
            "Full-page PNG".into(),
        ];
        let format = enzui_widgets::combo_box::enz_combo_box(
            "",
            formats.clone(),
            Some(formats[state.format].clone()),
            |_| c(Command::Export(ExportCommand::Format(0))),
        )
        .id_prefix("export-format")
        .aria_label(crate::i18n::tr("browser-save-page-format"))
        .selected_index(Some(state.format))
        .on_select_index(|i| c(Command::Export(ExportCommand::Format(i))))
        .width(Length::Fill)
        .into_element();
        let paper = enzui_widgets::combo_box::enz_combo_box(
            "",
            vec!["A4".into(), "US Letter".into()],
            Some(if state.paper == 1 { "US Letter" } else { "A4" }.into()),
            |_| c(Command::Export(ExportCommand::Paper(0))),
        )
        .id_prefix("export-paper")
        .aria_label(crate::i18n::tr("browser-pdf-paper-size"))
        .selected_index(Some(state.paper))
        .on_select_index(|i| c(Command::Export(ExportCommand::Paper(i))))
        .width(ui_px(150.0))
        .into_element();
        let orientation = action(
            if state.landscape {
                "Landscape"
            } else {
                "Portrait"
            },
            "rotate-cw",
            Command::Export(ExportCommand::Landscape),
        );
        let backgrounds = action(
            if state.backgrounds {
                "Backgrounds: included"
            } else {
                "Backgrounds: omitted"
            },
            "palette",
            Command::Export(ExportCommand::Backgrounds),
        );
        let save = enzui_widgets::button::enz_button(
            if state.preparing.is_some() {
                "Preparing…"
            } else {
                "Save…"
            },
            c(Command::Export(ExportCommand::Begin)),
        )
        .icon("download")
        .kind(enzui_widgets::button::ButtonKind::Accent)
        .enabled(
            !state.busy() && self.webview.borrow().native.is_some() && self.browser.pdf.is_none(),
        )
        .into_element();
        let mut body = column![
            heading("file-down", "Save page", "Keep a local copy"),
            format,
            text(match state.format {
                1 => "Saves the original HTML source. Linked resources are not included.",
                2 => "Archives the document and loaded resources in one file.",
                3 => "Captures the entire document, including content outside the viewport.",
                _ => "Preserves selectable text, links and the page’s print layout.",
            })
            .size(ui_px(13.0))
        ]
        .spacing(10);
        if state.format == 0 {
            body = body
                .push(row![paper, orientation].spacing(8).wrap())
                .push(backgrounds);
        }
        if !state.notice.is_empty() {
            body = body.push(text(state.notice.clone()).size(ui_px(13.0)));
        }
        let body = enzui_widgets::scroll_view::enz_scrollable(body)
            .height(Length::Fit.max((self.popup_max_height() - 72.).max(48.)));
        container(column![body, row![Space::new().width(Length::Fill), save]].spacing(10))
            .padding(12)
            .height(Length::Shrink.max(self.popup_max_height()))
            .into()
    }
}
fn write_atomic(path: &Path, bytes: &[u8], id: u64) -> Result<(), String> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    if !path.is_absolute() {
        return Err("Save destination must be an absolute path.".into());
    }
    let parent = path
        .parent()
        .ok_or("Save destination has no parent folder.")?;
    let temporary = parent.join(format!(".enzim-save-{}-{id}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
#[test]
fn export_reports_a_failed_chooser_and_allows_retry() {
    let mut app = super::browser_tests::app();
    app.browser.export.pending.insert(42, Arc::new(vec![1]));
    app.browser.export.saving = true;
    let _ = app.browser_command(Command::FilesChosen(
        (SAVE_TAG, enzui_webkit::page::PageRequestId::new(42)),
        enzui_core::portal::PortalOutcome::Failed,
    ));
    assert!(app.browser.panel == Panel::Export);
    assert!(app.browser.export.notice.contains("file chooser"));
    assert!(!app.browser.export.busy());
    assert!(app.browser.export.pending.is_empty());
}
