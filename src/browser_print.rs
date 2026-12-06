use super::*;
use std::fs::File;
use std::sync::Arc;

#[path = "browser_print/portal.rs"]
mod portal;

#[derive(Debug, Clone)]
pub(crate) enum PrintCommand {
    Open,
    Exported(String, Result<Arc<Vec<u8>>, String>),
    Sent(Result<bool, String>),
}

fn submit(
    title: String,
    document: impl FnOnce() -> std::io::Result<File> + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let file = tokio::task::spawn_blocking(document)
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())?;
            portal::print(&title, &file).await
        },
        |result| c(Command::PrintJob(PrintCommand::Sent(result))),
    )
}

impl App {
    pub(super) fn print_command(&mut self, command: PrintCommand) -> Task<Message> {
        use PrintCommand::*;
        match command {
            Open => {
                if self.browser.print_pending {
                    return Task::none();
                }
                self.browser.panel = Panel::None;
                self.browser.print_pending = true;
                let title = self.browser.saved.tabs[self.browser.saved.active]
                    .title
                    .clone();
                let title = if title.trim().is_empty() {
                    "Print".into()
                } else {
                    title
                };
                if let Some(pdf) = &self.browser.pdf {
                    let path = pdf.path.clone();
                    return submit(title, move || File::open(path));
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
                        _ => Err("The page could not be made into a PDF.".into()),
                    });
                    c(Command::PrintJob(Exported(title, document)))
                });
            }
            Exported(title, Ok(bytes)) => return submit(title, move || portal::pdf_file(&bytes)),
            Exported(_, Err(error)) | Sent(Err(error)) => {
                self.browser.print_pending = false;
                self.browser
                    .toasts
                    .error("print", format!("Printing: {error}"));
            }
            Sent(Ok(printed)) => {
                self.browser.print_pending = false;
                if printed {
                    self.browser.toasts.done("Sent to the printer".to_owned());
                }
            }
        }
        Task::none()
    }
}
