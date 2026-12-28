use super::*;
use std::fs::File;
use std::sync::Arc;

#[path = "browser_print/portal.rs"]
pub(crate) mod portal;

#[derive(Debug, Clone)]
pub(crate) enum PrintCommand {
    Open,
    Exported(String, String, Result<Arc<Vec<u8>>, String>),
    Sent(String, Result<bool, portal::Failure>),
}

pub(super) fn document_key(tab: &TabInfo) -> String {
    format!("print:{}:{}", tab.key, tab.url)
}

fn submit(
    key: String,
    title: String,
    document: impl FnOnce() -> std::io::Result<File> + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let file = tokio::task::spawn_blocking(document)
                .await
                .map_err(|error| portal::Failure::Failed(error.to_string()))?
                .map_err(|error| portal::Failure::Failed(error.to_string()))?;
            portal::print(&title, &file).await
        },
        move |result| c(Command::PrintJob(PrintCommand::Sent(key, result))),
    )
}

impl App {
    pub(crate) fn can_print_page(&self) -> bool {
        self.browser.pdf.is_some() || self.webview.borrow().native.is_some()
    }

    pub(super) fn print_command(&mut self, command: PrintCommand) -> Task<Message> {
        use PrintCommand::*;
        match command {
            Open => {
                if self.browser.print_pending {
                    return Task::none();
                }
                self.browser.panel = Panel::None;
                if !self.can_print_page() {
                    self.browser.toasts.print_hint();
                    return Task::none();
                }
                self.browser.print_pending = true;
                let tab = &self.browser.saved.tabs[self.browser.saved.active];
                let key = document_key(tab);
                let title = tab.title.clone();
                let title = if title.trim().is_empty() {
                    "Print".into()
                } else {
                    title
                };
                if let Some(pdf) = &self.browser.pdf {
                    let path = pdf.path.clone();
                    return submit(key, title, move || File::open(path));
                }
                let (job, receiver) = crate::native_jobs::Job::new();
                self.submit_browser_action(BrowserAction::ExportPdf {
                    settings: enzui_webkit::printing::PdfPrintSettings::default(),
                    job,
                });
                return Task::perform(crate::native_jobs::receive(receiver), move |result| {
                    let document = result.and_then(|payload| match payload {
                        crate::native_jobs::Payload::Pdf(document) => {
                            Ok(Arc::new(document.into_bytes()))
                        }
                        _ => Err("The page could not be prepared for printing.".into()),
                    });
                    c(Command::PrintJob(Exported(key, title, document)))
                });
            }
            Exported(key, title, Ok(bytes)) => {
                return submit(key, title, move || portal::pdf_file(&bytes));
            }
            Exported(key, _, Err(error)) | Sent(key, Err(portal::Failure::Failed(error))) => {
                self.browser.print_pending = false;
                self.browser
                    .toasts
                    .error(&key, format!("Could not print: {error}"));
            }
            Sent(key, Err(portal::Failure::Refused(reason))) => {
                self.browser.print_pending = false;
                self.browser.toasts.error(
                    &key,
                    reason.map_or_else(
                        || "Could not print. Check the printer in Settings.".to_owned(),
                        |reason| format!("Could not print: {reason}"),
                    ),
                );
            }
            Sent(key, Err(portal::Failure::Unavailable)) => {
                self.browser.print_pending = false;
                self.browser.toasts.error(
                    &key,
                    if self.browser.pdf.is_some() {
                        "Printing is not available on this desktop."
                    } else {
                        "Printing is not available on this desktop. To keep a copy, use Save page as… and choose PDF."
                    },
                );
            }
            Sent(key, Ok(printed)) => {
                self.browser.print_pending = false;
                if printed {
                    self.browser
                        .toasts
                        .done_for(&key, crate::i18n::tr("browser-print-completed"));
                }
            }
        }
        Task::none()
    }
}
