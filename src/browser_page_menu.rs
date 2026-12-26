//! The menu of a right-click in a page. It holds what can be done with the
//! thing under the pointer and nothing else: a link's entries on a link, an
//! image's on an image, the editing entries in a text field, copying and
//! searching on selected text. What concerns the page as a whole is offered
//! only where the click was on nothing in particular. Going back, forward
//! and reloading have their buttons, and finding in the page its place in
//! the browser's menu.

use super::*;
use enzui_webkit::page::ContextTarget;
use enzui_widgets::context_menu_host::ContextMenuItem as I;

fn action(command: ActionCommand) -> Command {
    Command::Action(command)
}

/// The groups of entries for `target`, most particular first. A private
/// window (`private`) does not write to the person's word list.
fn groups(target: &ContextTarget, private: bool) -> Vec<Vec<I<Command>>> {
    let mut groups = Vec::new();
    if let Some(guesses) = &target.spelling {
        groups.push(
            spelling::menu_entries(guesses, !private)
                .into_iter()
                .map(|(label, fix)| match fix {
                    Some(fix) => I::command(
                        Command::Spelling(spelling::SpellingCommand::Fix(fix)),
                        label,
                    ),
                    None => I::command(Command::Dismiss, label).enabled(false),
                })
                .collect(),
        );
    }
    if let Some(link) = &target.link {
        let url = link.as_str().to_owned();
        groups.push(vec![
            I::command(Command::Visit(url.clone()), "Open link in new tab"),
            I::command(
                action(ActionCommand::OpenWindow(url.clone(), false)),
                "Open link in new window",
            ),
            I::command(
                action(ActionCommand::OpenWindow(url.clone(), true)),
                "Open link in private window",
            ),
            I::command(
                action(ActionCommand::Save(url.clone())),
                "Save link as file",
            ),
            I::command(Command::CopyText(url), "Copy link address"),
        ]);
    }
    for (source, name) in [(&target.image, "image"), (&target.media, "media")] {
        let Some(source) = source else { continue };
        let url = source.as_str().to_owned();
        groups.push(vec![
            I::command(
                Command::Visit(url.clone()),
                format!("Open {name} in new tab"),
            ),
            I::command(
                action(ActionCommand::Save(url.clone())),
                format!("Save {name}"),
            ),
            I::command(Command::CopyText(url), format!("Copy {name} address")),
        ]);
    }
    if target.editable {
        let mut editing = Vec::new();
        if target.selection {
            editing.push(I::command(action(ActionCommand::Cut), "Cut"));
            editing.push(I::command(Command::CopySelection, "Copy"));
        }
        editing.push(I::command(Command::Paste, "Paste"));
        editing.push(I::command(Command::Edit("selectAll"), "Select all"));
        groups.push(editing);
        groups.push(vec![
            I::command(Command::Edit("undo"), "Undo"),
            I::command(Command::Edit("redo"), "Redo"),
        ]);
    } else if target.selection {
        let mut selection = vec![
            I::command(Command::CopySelection, "Copy"),
            I::command(action(ActionCommand::SearchSelection), "Search for selection"),
        ];
        // a finger cannot drag a selection wider: it can take the whole page
        if enzui_widgets::phone::is_phone() {
            // … or grow it a step at a time, as a phone's selection handles would
            selection.push(I::command(Command::GrowSelection("sentence"), "Select sentence"));
            selection.push(I::command(Command::GrowSelection("paragraph"), "Select paragraph"));
            selection.push(I::command(Command::Edit("selectAll"), "Select all"));
        }
        groups.push(selection);
    }
    if groups.is_empty() {
        groups.push(vec![
            I::command(Command::Bookmark, "Bookmark page"),
            I::command(
                Command::Export(crate::browser::export::ExportCommand::Open),
                "Save page as…",
            ),
            I::command(Command::Print, "Print…"),
        ]);
        groups.push(vec![
            I::command(action(ActionCommand::Translate), "Translate page"),
            I::command(action(ActionCommand::Reader), "Open reader view"),
        ]);
        groups.push(vec![
            I::command(action(ActionCommand::ViewSource), "View page source"),
            I::command(
                Command::Inspect(InspectCommand::Pick),
                "Inspect an element…",
            ),
        ]);
    }
    groups
}

/// The menu for `target`: its groups with a divider between them.
pub(crate) fn page_menu(target: &ContextTarget, private: bool) -> Vec<I<Command>> {
    let mut items = Vec::new();
    for group in groups(target, private) {
        if !items.is_empty() {
            items.push(I::separator());
        }
        items.extend(group);
    }
    items
}

/// Leaves the entries a temporary sign-in window answers.
pub(crate) fn keep_sign_in_entries(items: &mut Vec<I<Command>>) {
    items.retain(|item| match item {
        I::Command { command, .. } => crate::sign_in_window::allows(command),
        _ => true,
    });
    // Dividers of groups that lost their entries.
    let mut divided = true;
    items.retain(|item| {
        let divider = matches!(item, I::Separator);
        let doubled = divider && divided;
        divided = divider;
        !doubled
    });
    if divided {
        items.pop();
    }
}

impl App {
    /// Whether `point` (in the window) is on a website on show: not on the
    /// bars, and not on a page of the browser's own, a PDF or an error. A
    /// website answers a right-click itself, with the menu above or with
    /// one of the site's own making.
    pub(crate) fn over_website(&self, point: iced::Point) -> bool {
        matches!(
            self.browser.input.bounds,
            Some((crate::browser_input::Surface::Web(_), bounds)) if bounds.contains(point)
        ) && self.browser.library.is_none()
            && self.browser.pdf.is_none()
            && self.webview.borrow().native_error.is_none()
            && InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                .is_none()
    }
}
