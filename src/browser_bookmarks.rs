//! Keeping bookmarks in order: a name and a folder for each, and a file of
//! them all that other browsers read.

use super::*;
use crate::i18n::tr;
use enzui_theme::text_scale::ui_px;
use iced::widget::{Space, column, row, text};
use std::collections::{BTreeMap, BTreeSet};

/// The chooser's tag for the file bookmarks are exported to.
pub(super) const EXPORT_TAG: u64 = u64::MAX - 7;

#[derive(Debug, Clone)]
pub(crate) enum BookmarkCommand {
    /// Open the editor on the bookmark of this address.
    Edit(String),
    Title(String),
    Folder(Vec<String>),
    Select(Option<Vec<String>>),
    Move(String, Vec<String>),
    StartFolder(bool),
    FolderName(String),
    FinishFolder,
    CancelFolder,
    DeleteFolder,
    Save,
    /// Ask where to write the bookmarks file.
    Export,
    Exported(Result<std::path::PathBuf, String>),
    /// Remove the bookmark being edited.
    Remove,
    /// Show or hide the bookmarks bar.
    Bar,
    /// Open the list of a folder on the bar, or close the one open.
    BarFolder(Option<String>),
    /// Open a bookmark chosen from a list of the bar.
    BarVisit(String),
}

/// A bookmark being edited: which one, and what is typed for it.
#[derive(Debug, Clone, Default)]
pub(crate) struct BookmarkEdit {
    url: String,
    title: String,
    folder: Vec<String>,
    new: bool,
}

impl Saved {
    pub(super) fn bookmark_paths(&self) -> BTreeSet<Vec<String>> {
        let mut paths = BTreeSet::new();
        for path in self.folders.iter().chain(self.bookmark_folders.values()) {
            for depth in (1..=path.len()).rev() {
                if !paths.insert(path[..depth].to_vec()) {
                    break;
                }
            }
        }
        paths
    }

    pub(super) fn file_bookmark(&mut self, url: String, folder: Vec<String>) {
        if let Some(previous) = self.bookmark_folders.remove(&url) {
            self.folders.insert(previous);
        }
        if !folder.is_empty() {
            self.bookmark_folders.insert(url, folder);
        }
    }

    fn change_folder(&mut self, from: &[String], to: &[String]) {
        let change = |path: &mut Vec<String>| {
            if path.starts_with(from) {
                path.splice(..from.len(), to.iter().cloned());
            }
        };
        self.folders = self
            .bookmark_paths()
            .into_iter()
            .filter_map(|mut path| {
                change(&mut path);
                (!path.is_empty()).then_some(path)
            })
            .collect();
        self.bookmark_folders.retain(|_, path| {
            change(path);
            !path.is_empty()
        });
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The bookmarks under one folder, in the order they were added.
#[derive(Default)]
struct Shelf<'a> {
    bookmarks: Vec<&'a TabInfo>,
    folders: Vec<(String, Shelf<'a>)>,
}

impl<'a> Shelf<'a> {
    fn place(&mut self, path: &[String], bookmark: Option<&'a TabInfo>) {
        let Some((name, rest)) = path.split_first() else {
            self.bookmarks.extend(bookmark);
            return;
        };
        let index = match self.folders.iter().position(|(folder, _)| folder == name) {
            Some(index) => index,
            None => {
                self.folders.push((name.clone(), Shelf::default()));
                self.folders.len() - 1
            }
        };
        self.folders[index].1.place(rest, bookmark);
    }

    fn write(&self, depth: usize, out: &mut String) {
        use std::fmt::Write;
        let indent = "    ".repeat(depth);
        // Writing into a string cannot fail.
        for bookmark in &self.bookmarks {
            let _ = writeln!(
                out,
                "{indent}<DT><A HREF=\"{}\">{}</A>",
                escaped(&bookmark.url),
                escaped(&bookmark.title)
            );
        }
        for (name, shelf) in &self.folders {
            let _ = writeln!(
                out,
                "{indent}<DT><H3>{}</H3>\n{indent}<DL><p>",
                escaped(name)
            );
            shelf.write(depth + 1, out);
            let _ = writeln!(out, "{indent}</DL><p>");
        }
    }
}

/// The bookmarks as the bookmark file every browser imports (the Netscape
/// format), folders within folders.
pub(crate) fn bookmarks_html(
    bookmarks: &[TabInfo],
    folders: &BTreeMap<String, Vec<String>>,
    paths: &BTreeSet<Vec<String>>,
) -> String {
    let mut shelf = Shelf::default();
    for bookmark in bookmarks {
        let path = folders.get(&bookmark.url).map_or(&[][..], Vec::as_slice);
        shelf.place(path, Some(bookmark));
    }
    for path in paths {
        shelf.place(path, None);
    }
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    shelf.write(1, &mut out);
    out.push_str("</DL><p>\n");
    out
}

impl App {
    pub(super) fn bookmark_command(&mut self, command: BookmarkCommand) -> Task<Message> {
        use BookmarkCommand::*;
        match command {
            Edit(url) => {
                let saved = &self.browser.saved;
                let existing = saved.bookmarks.iter().find(|b| b.url == url);
                let Some(bookmark) =
                    existing.or_else(|| saved.tabs.get(saved.active).filter(|tab| tab.url == url))
                else {
                    return Task::none();
                };
                self.browser.bookmark_edit = Some(BookmarkEdit {
                    title: bookmark.title.clone(),
                    folder: if existing.is_some() {
                        saved
                            .bookmark_folders
                            .get(&url)
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        self.browser.bookmark_section.clone().unwrap_or_default()
                    },
                    new: existing.is_none(),
                    url,
                });
                self.browser.panel = Panel::BookmarkEdit;
                return focus("bookmark-title");
            }
            Title(title) => {
                if let Some(edit) = &mut self.browser.bookmark_edit {
                    edit.title = title;
                }
            }
            Folder(folder) => {
                if let Some(edit) = &mut self.browser.bookmark_edit {
                    edit.folder = folder;
                }
            }
            Select(path) => {
                self.browser.bookmark_section = path;
                self.browser.folder_editor = None;
                self.browser.bookmark_query.clear();
            }
            StartFolder(rename) => {
                let name = if rename {
                    self.browser
                        .bookmark_section
                        .as_ref()
                        .and_then(|path| path.last())
                        .cloned()
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                self.browser.folder_editor = Some((rename, name, None));
                return focus("folder-name");
            }
            FolderName(name) => {
                if let Some((_, value, error)) = &mut self.browser.folder_editor {
                    *value = name.chars().take(80).collect();
                    *error = None;
                }
            }
            CancelFolder => self.browser.folder_editor = None,
            FinishFolder | DeleteFolder => {
                let deleting = matches!(command, DeleteFolder);
                let old = self.browser.bookmark_section.clone().unwrap_or_default();
                let mut path = old.clone();
                let saved = &mut self.browser.saved;
                if deleting {
                    if !path.is_empty() {
                        path.pop();
                        saved.change_folder(&old, &path);
                    }
                } else if let Some((rename, name, error)) = &mut self.browser.folder_editor {
                    if *rename {
                        path.pop();
                    }
                    let name = name.trim();
                    if name.is_empty() {
                        *error = Some("browser-enter-folder-name");
                        return Task::none();
                    }
                    path.push(name.to_owned());
                    if path.len() > 64 {
                        return Task::none();
                    }
                    if (!*rename || path != old) && saved.bookmark_paths().contains(&path) {
                        *error = Some("browser-duplicate-folder-name");
                        return Task::none();
                    }
                    if *rename && !old.is_empty() {
                        saved.change_folder(&old, &path);
                    }
                    saved.folders.insert(path.clone());
                }
                self.browser.folder_editor = None;
                self.browser.bookmark_section = Some(path);
                self.browser.bookmark_query.clear();
                self.browser.save();
            }
            Move(url, folder) => {
                let saved = &mut self.browser.saved;
                if saved.bookmarks.iter().any(|b| b.url == url) {
                    saved.file_bookmark(url, folder);
                    self.browser.save();
                }
            }
            Save => {
                let Some(edit) = self.browser.bookmark_edit.take() else {
                    return Task::none();
                };
                self.browser.panel = Panel::None;
                if edit.new
                    && let Some(tab) = self
                        .browser
                        .saved
                        .tabs
                        .iter()
                        .find(|t| t.url == edit.url)
                        .cloned()
                    && !self
                        .browser
                        .saved
                        .bookmarks
                        .iter()
                        .any(|b| b.url == edit.url)
                {
                    self.browser.saved.bookmarks.push(tab);
                }
                let Some(bookmark) = self
                    .browser
                    .saved
                    .bookmarks
                    .iter_mut()
                    .find(|b| b.url == edit.url)
                else {
                    return Task::none();
                };
                let title = edit.title.trim();
                if !title.is_empty() {
                    bookmark.title = title.chars().take(300).collect();
                }
                self.browser.saved.file_bookmark(edit.url, edit.folder);
                if !cfg!(test) {
                    self.browser.save();
                }
            }
            Export => {
                let folder = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
                if let Err(error) = self.browser.chooser.start(
                    (EXPORT_TAG, enzui_webkit::page::PageRequestId::new(0)),
                    enzui_core::portal::backend::PortalOperation::SaveFile,
                    enzui_core::portal::chooser::ChooserOptions::new()
                        .title(crate::i18n::tr("browser-export-bookmarks"))
                        .current_folder(folder)
                        .current_name("bookmarks.html"),
                ) {
                    self.browser
                        .toasts
                        .error("bookmarks", format!("Could not open chooser: {error:?}"));
                }
            }
            Exported(Ok(path)) => self
                .browser
                .toasts
                .done(format!("Bookmarks exported to {}", path.display())),
            Exported(Err(error)) => self.browser.toasts.error("bookmarks", error),
            Remove => {
                let Some(edit) = self.browser.bookmark_edit.take() else {
                    return Task::none();
                };
                self.browser.panel = Panel::None;
                return self.browser_command(Command::RemoveBookmark(edit.url));
            }
            command @ (Bar | BarFolder(_) | BarVisit(_)) => {
                return self.bookmark_bar_command(command);
            }
        }
        Task::none()
    }

    pub(super) fn bookmarks_export_chosen(
        &mut self,
        paths: Vec<std::path::PathBuf>,
    ) -> Task<Message> {
        let Some(path) = paths.into_iter().next() else {
            return Task::none();
        };
        let html = bookmarks_html(
            &self.browser.saved.bookmarks,
            &self.browser.saved.bookmark_folders,
            &self.browser.saved.folders,
        );
        Task::perform(
            async move {
                std::fs::write(&path, html)
                    .map(|()| path)
                    .map_err(|error| format!("Could not write the bookmarks: {error}"))
            },
            |result| c(Command::Bookmarks(BookmarkCommand::Exported(result))),
        )
    }

    pub(super) fn bookmark_layout<'a>(
        &'a self,
        channel: enzui_widgets::drag_drop_host::DragHostChannel,
        body: Element<'a, Message>,
    ) -> Element<'a, Message> {
        use BookmarkCommand::*;
        use enzui_core::drag::{CollectionId, DragOperation, ItemId};
        use enzui_widgets::drag_item_surface::{DragSurfaceItem, enz_drag_item_surface};
        let selected = self.browser.bookmark_section.as_ref();
        let button = |label: &str, icon: &str, command: BookmarkCommand| {
            action(label, icon, Command::Bookmarks(command))
        };
        let mut side = column![if selected.is_none() {
            primary(
                tr("browser-all-bookmarks"),
                "bookmark",
                Command::Bookmarks(Select(None)),
            )
        } else {
            button(tr("browser-all-bookmarks"), "bookmark", Select(None))
        }]
        .spacing(4);
        let paths: Vec<_> = std::iter::once(Vec::new())
            .chain(self.browser.saved.bookmark_paths())
            .collect();
        for (i, path) in paths.iter().enumerate() {
            let name = path
                .last()
                .map_or_else(|| tr("browser-no-folder").to_owned(), Clone::clone);
            let select = Select(Some(path.clone()));
            let entry = if selected == Some(path) {
                primary(&name, "folder-open", Command::Bookmarks(select))
            } else {
                button(&name, "folder", select)
            };
            let target = enz_drag_item_surface(
                &channel,
                row![
                    Space::new().width((path.len().saturating_sub(1).min(5) * 12) as f32),
                    entry
                ]
                .width(Length::Fill),
                CollectionId::new(i.to_string()),
                vec![],
            )
            .items_from_size(move |size| {
                vec![
                    DragSurfaceItem::new(
                        ItemId::new(i.to_string()),
                        iced::Rectangle::with_size(size),
                        name.clone(),
                    )
                    .drag_source(false)
                    .drop_target(true),
                ]
            })
            .accepts_background(false)
            .destination_operations(vec![DragOperation::Move])
            .drop_target_highlight(self.look().palette.accent.scale_alpha(0.16))
            .into_element();
            side = side.push(target);
        }
        if let Some((_, name, error)) = &self.browser.folder_editor {
            let mut field = enzui_widgets::text_field::enz_text_field(
                "",
                tr("browser-folder"),
                name,
                |value| c(Command::Bookmarks(FolderName(value))),
            )
            .id("folder-name".into())
            .on_submit(c(Command::Bookmarks(FinishFolder)));
            if let Some(error) = error {
                field = field.error(tr(error));
            }
            side = side.push(field.into_element()).push(row![
                button(tr("browser-save"), "check", FinishFolder),
                button(tr("browser-cancel"), "x", CancelFolder),
            ]);
        } else {
            side = side.push(button(
                tr("browser-new-folder"),
                "folder-plus",
                StartFolder(false),
            ));
            if selected.is_some_and(|p| !p.is_empty()) {
                side = side
                    .push(button(
                        tr("browser-rename-folder"),
                        "pencil",
                        StartFolder(true),
                    ))
                    .push(button(tr("browser-delete-folder"), "trash-2", DeleteFolder));
            }
        }
        let content: Element<'_, Message> = if self.content_width() < 560.0 {
            column![side, body].spacing(16).into()
        } else {
            row![side.width(204), body].spacing(16).into()
        };
        enzui_widgets::drag_drop_host::enz_drag_drop_host(&channel, content)
            .on_item_drop(move |drop| {
                let request = drop.request;
                let path = request
                    .destination
                    .0
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| paths.get(i));
                match (request.items.first(), path) {
                    (Some(item), Some(path)) => {
                        c(Command::Bookmarks(Move(item.0.clone(), path.clone())))
                    }
                    _ => c(Command::Dismiss),
                }
            })
            .into_element()
    }

    pub(super) fn bookmark_edit_view(&self) -> Option<Element<'_, Message>> {
        let edit = self.browser.bookmark_edit.as_ref()?;
        let command = |command| c(Command::Bookmarks(command));
        let paths: Vec<_> = std::iter::once(Vec::new())
            .chain(self.browser.saved.bookmark_paths())
            .collect();
        let index = paths.iter().position(|p| p == &edit.folder).unwrap_or(0);
        let labels: Vec<String> = paths
            .iter()
            .map(|p| {
                if p.is_empty() {
                    tr("browser-no-folder").into()
                } else {
                    p.join(" / ")
                }
            })
            .collect();
        Some(
            column![
                heading(
                    "bookmark",
                    if edit.new {
                        tr("browser-add-bookmark")
                    } else {
                        "Edit bookmark"
                    },
                    site_name(&edit.url)
                ),
                text(crate::i18n::tr("browser-name")).size(ui_px(12.0)),
                field(
                    tr("browser-name"),
                    &edit.title,
                    move |title| command(BookmarkCommand::Title(title)),
                    "bookmark-title",
                ),
                text(crate::i18n::tr("browser-folder")).size(ui_px(12.0)),
                enzui_widgets::combo_box::enz_combo_box(
                    "",
                    labels.clone(),
                    Some(labels[index].clone()),
                    |_| c(Command::Dismiss)
                )
                .aria_label(tr("browser-folder"))
                .id_prefix("bookmark-folder")
                .selected_index(Some(index))
                .on_select_index(move |i| command(BookmarkCommand::Folder(paths[i].clone())))
                .width(Length::Fill)
                .into_element(),
                row![]
                    .extend((!edit.new).then(|| action(
                        tr("browser-remove"),
                        "trash-2",
                        Command::Bookmarks(BookmarkCommand::Remove)
                    )))
                    .push(Space::new().width(Length::Fill))
                    .push(action(tr("browser-cancel"), "x", Command::Dismiss))
                    .push(primary(
                        tr("browser-save"),
                        "check",
                        Command::Bookmarks(BookmarkCommand::Save)
                    ))
                    .spacing(8),
            ]
            .spacing(8)
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(url: &str, title: &str) -> TabInfo {
        TabInfo {
            local_documents: Vec::new(),
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            url: url.into(),
            title: title.into(),
            pinned: false,
            group: None,
            container: None,
        }
    }

    #[test]
    fn the_exported_file_nests_folders_and_escapes_what_pages_named() {
        let bookmarks = [
            bookmark("https://example.org/?a=1&b=2", "Tom & \"Jerry\" <b>"),
            bookmark("https://docs.example/", "Docs"),
            bookmark("https://deep.example/", "Deep"),
            bookmark("https://docs.example/api", "API"),
        ];
        let folders = BTreeMap::from([
            ("https://docs.example/".to_owned(), vec!["Work".to_owned()]),
            (
                "https://deep.example/".to_owned(),
                vec!["Work".to_owned(), "Later".to_owned()],
            ),
            (
                "https://docs.example/api".to_owned(),
                vec!["Work".to_owned()],
            ),
        ]);
        let html = bookmarks_html(&bookmarks, &folders, &BTreeSet::new());
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n"));
        let body = html.split_once("<DL><p>\n").expect("list").1;
        assert_eq!(
            body,
            "    <DT><A HREF=\"https://example.org/?a=1&amp;b=2\">Tom &amp; &quot;Jerry&quot; &lt;b&gt;</A>\n    <DT><H3>Work</H3>\n    <DL><p>\n        <DT><A HREF=\"https://docs.example/\">Docs</A>\n        <DT><A HREF=\"https://docs.example/api\">API</A>\n        <DT><H3>Later</H3>\n        <DL><p>\n            <DT><A HREF=\"https://deep.example/\">Deep</A>\n        </DL><p>\n    </DL><p>\n</DL><p>\n"
        );
    }
}
