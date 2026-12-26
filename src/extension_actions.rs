//! Declarative, browser-drawn menus. A gesture names a current choice; it never
//! supplies an arbitrary URL, cache type, operation, service or script.
use super::*;
#[path = "extension_photo.rs"]
mod photo;
use crate::extensions::panel::Setting;
use iced::widget::column;
#[path = "extension_deck.rs"]
mod deck;
#[path = "extension_visual.rs"]
mod visual;
use deck::{Sheet, link};
#[cfg(test)]
#[path = "extension_actions_tests.rs"]
mod tests;
use crate::extensions::{
    Entry,
    services::{self, Segment},
    tools::{self, Edit, Grant, Inline, Recipe, Rule, Tool},
};
use serde_json::{Value, json};

#[derive(Default, Clone, Debug)]
pub(crate) struct State {
    sheet: Sheet,
    values: Option<Vec<Setting>>,
    year: Option<u16>,
    provider: Option<&'static str>,
    reading_size: Option<u8>,
    pending: bool,
    invalid: bool,
    applied_level: Option<u16>,
    level_read: bool,
    preview_theme: Option<Rule>,
    hours: Option<[u8; 2]>,
    status: String,
    draft: String,
    items: Vec<String>,
    variants: Option<(String, Vec<String>)>,
    selected: Option<usize>,
    segments: Vec<Segment>,
    confirm: bool,
    age: Option<u64>,
    site_clear: bool,
    reload_site: bool,
    modes: Option<[u8; 7]>,
    duration: Option<f64>,
    category: usize,
    photo: Option<Arc<photo::Photo>>,
    saved_crop: bool,
    photo_chooser: Option<bool>,
}
#[derive(Clone, Debug)]
pub(crate) enum Input {
    Choose(String),
    Adjust(Adjust, u16),
    ReleaseLevel,
    ReadLevel(Option<u16>),
    Set(usize, u16),
    Edit(String),
    Result(Result<Answer, String>),
}
#[derive(Clone, Debug)]
pub(crate) enum Answer {
    Page(Value),
    Cleared,
    SiteClearedReload,
    Import(String),
    Image(Arc<photo::Photo>),
    SavedCrop,
}
#[derive(Debug)]
enum Action {
    Visit(Sheet),
    Select(usize, u16),
    Choices,
    Provider(&'static str),
    Square,
    Page(Value),
    Choose(usize),
    Review(String),
    Age(u64),
    Open(String),
    Download(String),
    ToggleMute,
    SiteConfirm,
    Modes([u8; 7]),
    ReloadChoice(bool),
    NextCategory,
    Cancel,
    Publish(services::Contribution),
    SiteCache(bool),
    ClearSiteReload,
    Sound(u64, bool),
    Reload,
    Confirm,
    Clear,
    Draft(String),
    Import,
    PhotoPicker(bool),
    Crop([u32; 4]),
    DiscardImage,
    Export(String),
    Change(Edit),
    Error(String),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Adjust {
    Volume,
    Light,
    Contrast,
    Warmth,
    Font,
    ReadingSize,
    Start,
    End,
    Year,
}
impl Adjust {
    fn spec(self) -> (&'static str, &'static str, u16, u16, u16) {
        match self {
            Self::Year => (
                "Capture year",
                "year",
                1996,
                chrono::Datelike::year(&chrono::Utc::now()) as u16,
                1,
            ),
            Self::Volume => ("Output level", "gain", 0, 600, 1),
            Self::Light => ("Brightness", "brightness", 55, 125, 1),
            Self::Contrast => ("Contrast", "contrast", 70, 150, 1),
            Self::Warmth => ("Sepia", "warmth", 0, 90, 1),
            Self::ReadingSize => ("Text size", "reading-size", 80, 140, 5),
            Self::Font => ("Text size", "font", 90, 160, 1),
            Self::Start => ("From", "start", 0, 23, 1),
            Self::End => ("Until", "end", 0, 23, 1),
        }
    }
    fn text(self, n: u16) -> String {
        match self {
            Self::Year => n.to_string(),
            Self::Start | Self::End => format!("{n:02}:00"),
            _ => format!("{n}%"),
        }
    }
    fn view<'a>(self, target: &Target, value: u16) -> Element<'a, Message> {
        let target = target.clone();
        let (name, id, min, max, step) = self.spec();
        let bar = enzui_widgets::slider::enz_slider(
            f32::from(min)..=f32::from(max),
            f32::from(value),
            move |n| {
                c(gesture(
                    &target,
                    Gesture::Tool(Input::Adjust(self, n.round() as u16)),
                ))
            },
        )
        .step(f32::from(step))
        .step_marks(false)
        .label(name)
        .show_value(true)
        .value_format(move |n| self.text(n.round() as u16))
        .id(Id::from(format!("extension-slider-{id}")));
        bar.into_element()
    }
}
fn tone_values(s: &str) -> Option<[u8; 4]> {
    s.split(',')
        .map(|n| n.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()
}
fn section(label: &'static str) -> Row {
    Row::Section(label)
}
fn warn(s: impl Into<String>) -> Row {
    Row::Status(s.into(), surface::Tone::Warning)
}
fn problem(s: impl Into<String>) -> Row {
    Row::Status(s.into(), surface::Tone::Error)
}

fn visual_action<'a>(
    target: &Target,
    tool: Tool,
    id: String,
    label: String,
    action: Action,
) -> Element<'a, Message> {
    let switch = match id.as_str() {
        "ratings-service" => Some((
            "Dislike count".to_owned(),
            if matches!(action, Action::Change(Edit::Toggle(_))) {
                "Beside the Like count"
            } else {
                "Shares video IDs with Return YouTube Dislike"
            }
            .to_owned(),
            "eye",
        )),
        "player-mode" => Some((
            "Seek & loop tools".to_owned(),
            "Inside the player".to_owned(),
            "repeat",
        )),
        "quick-related" => Some(("Hide suggestions".to_owned(), String::new(), "eye-off")),
        "reload-choice" => Some((
            "Reload after clearing".to_owned(),
            String::new(),
            "refresh-cw",
        )),
        "pause-choice" | "resume-choice" => Some((
            label.clone(),
            "On this site only".to_owned(),
            "shield-check",
        )),
        _ if id.starts_with("pause-recipe-") => {
            Some((label.clone(), "Saved display rule".to_owned(), "code"))
        }
        _ => None,
    };
    if let Some((title, detail, icon)) = switch {
        let enabled = if id == "reload-choice" {
            matches!(action, Action::ReloadChoice(true))
        } else {
            matches!(action, Action::Change(Edit::Toggle(_))) && !id.starts_with("resume-")
        };
        return visual::toggle(target, id, title, detail, icon, enabled);
    }
    if id.starts_with("resume-recipe-") {
        return visual::toggle(
            target,
            id,
            label,
            "Paused on this site".into(),
            "code",
            false,
        );
    }
    if let Action::Visit(dest) = action {
        if matches!(dest, Sheet::Defaults) {
            return enz_button(
                label,
                c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
            )
            .kind(ButtonKind::Accent)
            .size(ButtonSize::Lg)
            .width(Length::Fill)
            .id(Id::from(format!("extension-action-{id}")))
            .into_element();
        }
        return deck::destination(target, id, label, dest);
    }
    if let Action::Modes(_) = action
        && let Some((name, mode)) = label.split_once(" · ")
    {
        let icon = match mode {
            "Mark" => "flag",
            "Skip" => "skip-forward",
            "Mute" => "volume-x",
            _ => "minus",
        };
        return enzui_widgets::menu_row::enz_menu_row(
            name.to_owned(),
            c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
        )
        .mnemonic(false)
        .icon(icon)
        .trailing(mode.to_owned())
        .id(Id::from(format!("extension-action-{id}")))
        .into_element();
    }
    if let Action::Select(_, next) = action {
        return visual::toggle(
            target,
            id,
            label,
            "".into(),
            "sliders-horizontal",
            next == 0,
        );
    }
    if id.starts_with("template-") || id.starts_with("pick-") {
        return enzui_widgets::menu_row::enz_menu_row(
            label,
            c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
        )
        .mnemonic(false)
        .icon(if tool == Tool::Media {
            "play"
        } else if tool == Tool::Images {
            "image"
        } else {
            "file-text"
        })
        .submenu_indicator(true)
        .id(Id::from(format!("extension-action-{id}")))
        .into_element();
    }
    let symbol = match &action {
        Action::Open(_) if id == "find-image" => "search",
        Action::Open(_) => "external-link",
        Action::Download(_) => "download",
        Action::Import | Action::PhotoPicker(false) => "folder-open",
        Action::PhotoPicker(true) => "download",
        Action::Change(Edit::Save(_)) if id == "player-mode" => "repeat",
        Action::Change(Edit::Save(_)) if id == "ratings-service" => "thumbs-down",
        Action::Change(Edit::Save(_)) if id == "ask-service" => "play",
        Action::Change(Edit::Save(_)) if id == "auto-service" => "skip-forward",
        Action::Change(Edit::Save(_)) => "bookmark",
        Action::Change(Edit::Remove(_)) => "trash-2",
        Action::Change(Edit::Toggle(_)) => "pause",
        Action::SiteConfirm => "eraser",
        Action::Export(_) => "copy",
        Action::Draft(_) => "file-text",
        Action::Error(_) => "circle-alert",
        Action::SiteCache(false) => "chart-no-axes-column",
        Action::Reload => "refresh-cw",
        _ => match id.as_str() {
            "inspect-banner" => "scan",
            "position" => "skip-forward",
            "square" => "crop",
            "earlier" => "rewind",
            "later" => "fast-forward",
            "abStart" | "abEnd" => "flag",
            "loop" => "repeat",
            "frame" => "step-forward",
            "pip" => "picture-in-picture-2",
            "captions" | "readable" => "captions",
            "quality" => "settings",
            "autoplay" => "play",
            "keys" => "keyboard",
            "progress" => "sliders-horizontal",
            "focus" => "focus",
            "reset" | "restore" | "undo" => "rotate-ccw",
            "mute" => "volume-x",
            "discover" => "search",
            "calendar" | "dated" | "link-calendar" => "calendar",
            "today" => "globe",
            "latest" => "clock",
            "accept" | "save-accept" => "check",
            "reject" | "save-reject" => "shield-check",
            "cancel" | "stop" | "cancel-transfer" | "discard" | "cancel-post" => "x",
            "hour" | "day" | "week" => "clock",
            "center" | "crop" => "crop",
            "publish" | "review-post" => "send",
            "badge" => "thumbs-down",
            "manual" => "skip-forward",
            _ => tool.icon(),
        },
    };
    let kind = match &action {
        Action::Clear | Action::SiteCache(true) | Action::ClearSiteReload | Action::Publish(_) => {
            ButtonKind::Destructive
        }
        Action::Change(Edit::Remove(_)) => ButtonKind::QuietDestructive,
        _ if matches!(id.as_str(), "save-public" | "accept" | "save-accept") => {
            ButtonKind::DestructiveOutlined
        }
        Action::Download(_) | Action::Import | Action::PhotoPicker(true) => ButtonKind::Accent,
        _ if matches!(
            id.as_str(),
            "find-image" | "remember-theme" | "current-year" | "try-size" | "site"
        ) =>
        {
            ButtonKind::Accent
        }
        _ if matches!(
            id.as_str(),
            "discover"
                | "ask-service"
                | "player-mode"
                | "link-calendar"
                | "panel-preview"
                | "go-defaults"
                | "exact-level"
                | "manual"
                | "preview"
                | "preferred"
                | "custom"
                | "transfer"
                | "review"
                | "calendar"
                | "crop"
        ) =>
        {
            ButtonKind::Accent
        }
        Action::Change(Edit::Save(_))
        | Action::PhotoPicker(false)
        | Action::ReloadChoice(_)
        | Action::SiteCache(false) => ButtonKind::Secondary,
        _ if id.starts_with("search-")
            || id.starts_with("quality-")
            || matches!(
                id.as_str(),
                "mute" | "reject" | "prepare" | "date" | "review" | "choices"
            ) =>
        {
            ButtonKind::Secondary
        }
        _ => ButtonKind::Quiet,
    };
    let disabled = matches!(action, Action::Error(_));
    let mut button = enz_button(
        label.clone(),
        c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
    )
    .icon(symbol)
    .aria_label(label.clone())
    .tooltip(label)
    .id(Id::from(format!("extension-action-{id}")))
    .enabled(!disabled)
    .kind(kind)
    .size(ButtonSize::Lg);
    if !matches!(kind, ButtonKind::Quiet | ButtonKind::QuietDestructive) {
        button = button.width(Length::Fill);
    }
    button.into_element()
}
fn grid(id: &str) -> Option<(&'static str, usize)> {
    if id.starts_with("provider-") {
        Some(("Search provider", 4))
    } else if matches!(id, "cancel" | "purge-site" | "purge-reload" | "clear") {
        Some(("Confirmation", 2))
    } else if matches!(id, "import" | "go-editor") {
        Some(("Rule", 2))
    } else if matches!(id, "mute" | "reset-gain") {
        Some(("Volume", 2))
    } else if matches!(id, "reject" | "accept") {
        Some(("One-time choice", 2))
    } else if matches!(
        id,
        "first"
            | "latest"
            | "yesterday"
            | "month-ago"
            | "year-ago"
            | "prev-month"
            | "next-month"
            | "undo"
            | "stop-skip"
    ) {
        Some(("Action", 2))
    } else if id.starts_with("gain-") && id != "gain-keys" {
        Some(("Volume", 3))
    } else if id.starts_with("level-") {
        Some(("Remember volume", 3))
    } else if matches!(id, "ink" | "warm" | "paper") {
        Some(("Preview", 3))
    } else if matches!(
        id,
        "auto" | "gray" | "contrast" | "dim" | "invert" | "system" | "dynamic" | "off"
    ) {
        Some(("Theme", 2))
    } else if matches!(
        id,
        "earlier"
            | "later"
            | "abStart"
            | "abEnd"
            | "center"
            | "square"
            | "restore"
            | "frame"
            | "prevFrame"
            | "quarter-hour"
            | "four-weeks"
            | "hour"
            | "day"
            | "week"
            | "progress-check"
            | "cancel-transfer"
    ) {
        Some(("Action", 2))
    } else {
        None
    }
}

#[derive(Debug)]
enum Row {
    Slider(Adjust, u16),
    Knob(usize, String, Setting),
    Spotlight(&'static str, String, String),
    Swatches(Option<String>),
    Scope(String, String),
    Metadata(&'static str, String, String, bool),
    Resource(String, bool),
    Timeline(Vec<Segment>, [u8; 7], bool),
    Divider,
    Section(&'static str),
    Status(String, surface::Tone),
    Note(String),
    Field(&'static str),
    Preview(iced::widget::image::Handle),
    Button(String, String, Action),
}
fn spotlight(icon: &'static str, value: impl Into<String>, caption: impl Into<String>) -> Row {
    Row::Spotlight(icon, value.into(), caption.into())
}
fn panel_values(entry: &Entry, origin: &str, state: &State) -> Vec<Setting> {
    if let Some(values) = &state.values {
        return values.clone();
    }
    for g in &entry.grants {
        if g.origin == origin
            && let Rule::Panel(values) = &g.rule
        {
            return values.clone();
        }
    }
    entry
        .manifest
        .panel
        .iter()
        .map(crate::extensions::panel::Control::initial)
        .collect()
}
fn note(s: impl Into<String>) -> Row {
    Row::Note(s.into())
}
fn button(id: impl Into<String>, label: impl Into<String>, action: Action) -> Row {
    Row::Button(id.into(), label.into(), action)
}
fn page(id: &str, label: &str, op: Value) -> Row {
    button(id, label, Action::Page(op))
}
fn save(id: &str, label: &str, origin: &str, rule: Rule) -> Row {
    button(
        id,
        label,
        Action::Change(Edit::Save(Grant {
            origin: origin.into(),
            enabled: true,
            rule,
        })),
    )
}

pub(in crate::browser::extensions_ui) fn player_ranges(
    skip: &[&Segment],
    mark: &[&Segment],
    mute: &[&Segment],
) -> Value {
    let times = |rows: &[&Segment]| rows.iter().map(|s| s.range).collect::<Vec<_>>();
    let tags = |rows: &[&Segment]| rows.iter().map(|s| s.category.clone()).collect::<Vec<_>>();
    let durations = |rows: &[&Segment]| rows.iter().map(|s| s.duration).collect::<Vec<_>>();
    json!({
        "op":"segments","ranges":times(skip),"marks":times(mark),"mutes":times(mute),
        "tags":{"skip":tags(skip),"mark":tags(mark),"mute":tags(mute)},
        "durations":{"skip":durations(skip),"mark":durations(mark),"mute":durations(mute)}
    })
}

// Build secondary choices only when their surface is open. Both drawing and
// dispatch go through this same bounded list; the menu does not grant access.
fn more_actions(tool: Tool, entry: &Entry, origin: &str, address: &str, state: &State) -> Vec<Row> {
    let mut rows = vec![];
    let saved = entry.grants.iter().filter(|g| g.origin == origin).count();
    match tool {
        Tool::Playback => rows.push(link("layout", "Page and captions", Sheet::Layout)),
        Tool::Segments => {
            rows.push(button(
                "preferences",
                "Edit category rules",
                Action::Visit(Sheet::Categories),
            ));
            if !state.segments.is_empty() {
                rows.push(link("ranges", "Review individual ranges", Sheet::Ranges));
            }
            rows.push(link("manual", "Manual ranges and sharing", Sheet::Manual));
            if let Some(i) = entry.grants.iter().position(|g| {
                g.enabled
                    && g.origin == origin
                    && matches!(g.rule, Rule::Inline(Inline::Ask | Inline::Auto))
            }) {
                rows.push(button(
                    "service-off",
                    "Turn off SponsorBlock",
                    Action::Change(Edit::Toggle(i)),
                ));
            }
        }
        Tool::Images | Tool::Media => {
            let media = tool == Tool::Media;
            if let Some(url) = state.selected.and_then(|i| state.items.get(i)) {
                rows.push(button(
                    "copy-url",
                    "Copy file address",
                    Action::Export(url.clone()),
                ));
                rows.push(button(
                    "choices",
                    if state.items.len() > 1 {
                        "Back to files"
                    } else {
                        "Choose another file"
                    },
                    Action::Choices,
                ));
            }
            if media {
                rows.push(link("transfer", "Transfer status", Sheet::Transfer));
            } else {
                rows.push(button(
                    "photo",
                    "Choose a local photo",
                    Action::PhotoPicker(false),
                ));
                rows.push(Row::Field("Paste a public HTTPS image URL"));
                if !state.draft.is_empty() {
                    if services::direct(&state.draft, false) {
                        rows.push(button(
                            "review",
                            "Review this address",
                            Action::Review(state.draft.clone()),
                        ));
                    } else {
                        rows.push(problem(
                            "Use a public HTTPS URL without query, fragment or credentials.",
                        ));
                    }
                }
            }
        }
        Tool::Consent => {
            rows.push(page(
                "inspect-banner",
                "Inspect banner",
                json!({"op":"consent","mode":"inspect"}),
            ));
            rows.push(link("once", "Choose once…", Sheet::Once));
            if state.status.starts_with("Watching for") || saved > 0 {
                rows.push(page(
                    "stop",
                    "Stop waiting this visit",
                    json!({"op":"consent","mode":"stop"}),
                ));
            }
        }
        Tool::Gain => {
            rows.push(link("levels", "Levels and shortcuts", Sheet::Levels));
            rows.push(link("mixer", "Playing tabs", Sheet::Mixer));
        }
        Tool::Archive => {
            if let Some(url) = services::public_page(address) {
                let year = state.year.unwrap_or_else(|| Adjust::Year.spec().3);
                rows.push(note(format!("Internet Archive receives: {url}")));
                rows.push(link("date", "Find by date or URL", Sheet::ChooseDate));
                rows.push(button(
                    "browse-year",
                    format!("Edit 1 Jan {year}…"),
                    Action::Draft(format!("{year}-01-01")),
                ));
                rows.push(button(
                    "calendar",
                    "Wayback calendar",
                    Action::Open(format!("https://web.archive.org/web/*/{url}")),
                ));
                rows.push(button(
                    "first",
                    "Earliest",
                    Action::Open(format!("https://web.archive.org/web/00000000000000/{url}")),
                ));
                rows.push(button(
                    "latest",
                    "Latest",
                    Action::Open(format!("https://web.archive.org/web/{url}")),
                ));
                rows.push(link(
                    "archive",
                    "Other archives and saving",
                    Sheet::ReviewArchive,
                ));
            }
        }
        Tool::Cache => {
            rows.push(button("fresh", "Reload without cache", Action::Reload));
            rows.push(button(
                "report",
                "Inspect cache use",
                Action::SiteCache(false),
            ));
            rows.push(link("profile", "All sites and time range", Sheet::Profile));
        }
        Tool::Recipes => rows.push(page("reset", "Remove page changes", json!({"op":"reset"}))),
        Tool::Night => {
            rows.push(page(
                "off",
                "Restore this page",
                json!({"op":"night","mode":"off"}),
            ));
            rows.push(link("themes", "All themes", Sheet::Gallery));
            rows.push(link("palette", "Adjust colors and text", Sheet::Palette));
            rows.push(link("schedule", "Daily schedule", Sheet::Schedule));
        }
        Tool::Panel => {}
    }
    if saved > 0 {
        rows.push(link("rules", format!("Saved here · {saved}"), Sheet::Saved));
    }
    rows
}

fn controls(
    tool: Tool,
    entry: &Entry,
    origin: &str,
    address: &str,
    state: &State,
    muted: bool,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let compact_volume = tool == Tool::Gain && state.sheet == Sheet::Home;
    if !state.status.is_empty() && !compact_volume {
        rows.push(Row::Status(
            state.status.clone(),
            if state.pending {
                surface::Tone::Neutral
            } else if state.invalid {
                surface::Tone::Error
            } else {
                surface::Tone::Info
            },
        ));
    }
    if state.pending && !compact_volume {
        return rows;
    }
    let view = state.sheet;
    let home = view == Sheet::Home;
    let saved = entry.grants.iter().filter(|g| g.origin == origin).count();
    if state.heading().is_some() {
        rows.push(link("back", view.name(), Sheet::Home));
    }
    if view == Sheet::More {
        rows.extend(more_actions(tool, entry, origin, address, state));
        return rows;
    }
    if home
        && !state.confirm
        && matches!(
            tool,
            Tool::Playback
                | Tool::Consent
                | Tool::Recipes
                | Tool::Cache
                | Tool::Night
                | Tool::Panel
        )
    {
        let enabled = entry
            .grants
            .iter()
            .filter(|g| g.origin == origin && g.enabled)
            .count();
        let badge = match tool {
            Tool::Cache => "All ages".into(),
            Tool::Consent if enabled == 0 && saved > 0 => "Paused".into(),
            Tool::Consent if enabled == 0 => "Manual".into(),
            Tool::Consent => "Active".into(),
            Tool::Night if state.preview_theme.is_some() => "Preview".into(),
            _ if enabled == 0 => "This site".into(),
            _ => format!("{enabled} active"),
        };
        rows.push(Row::Scope(
            origin.trim_start_matches("https://").to_owned(),
            badge,
        ));
    }
    if view != Sheet::Saved {
        let active = |mode: Inline| {
            entry
                .grants
                .iter()
                .position(|g| g.enabled && g.origin == origin && g.rule == Rule::Inline(mode))
        };
        let setting = |id: &str, enable: &str, disable: &str, mode: Inline| {
            if let Some(i) = active(mode) {
                button(id, disable, Action::Change(Edit::Toggle(i)))
            } else {
                save(id, enable, origin, Rule::Inline(mode))
            }
        };
        match tool {
            Tool::Panel => {
                let values = panel_values(entry, origin, state);
                if home {
                    for (i, (knob, setting)) in
                        entry.manifest.panel.iter().zip(values.iter()).enumerate()
                    {
                        if knob.binding.effect.scale().is_some() {
                            rows.push(Row::Knob(i, knob.label.clone(), setting.clone()));
                        } else {
                            rows.push(button(
                                format!("panel-switch-{i}"),
                                knob.label.clone(),
                                Action::Select(i, 1 - setting.value),
                            ));
                        }
                    }
                    rows.push(link("review-panel", "Review changes", Sheet::PanelReview));
                    rows.push(page("reset", "Reset page", json!({"op":"reset"})));
                } else if view == Sheet::PanelReview {
                    rows.push(note(
                        values
                            .iter()
                            .map(Setting::summary)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ));
                    let rule = Rule::Panel(values);
                    rows.push(page(
                        "panel-preview",
                        "Apply on this page",
                        rule.operation(),
                    ));
                    rows.push(save("panel-save", "Save for this site", origin, rule));
                }
            }
            Tool::Playback => {
                if home {
                    rows.push(setting(
                        "ratings-service",
                        "Show dislike counts",
                        "Turn off dislike counts",
                        Inline::Dislikes,
                    ));
                    rows.push(Row::Divider);
                    rows.push(setting(
                        "player-mode",
                        "Seek & loop tools",
                        "Remove player tools",
                        Inline::Player,
                    ));
                    rows.push(Row::Divider);
                    let hide = Rule::Playback("related".into());
                    if let Some(i) = entry
                        .grants
                        .iter()
                        .position(|g| g.origin == origin && g.enabled && g.rule == hide)
                    {
                        rows.push(button(
                            "quick-related",
                            "Show suggestions",
                            Action::Change(Edit::Toggle(i)),
                        ));
                    } else {
                        rows.push(save("quick-related", "Hide suggestions", origin, hide));
                    }
                }
                if view == Sheet::Layout {
                    rows.push(section("On this page"));
                    for (id, label) in [
                        ("focus", "Toggle focused view"),
                        ("cinema", "Dim surroundings"),
                        ("related", "Toggle suggestions"),
                        ("mirror", "Mirror main video"),
                        ("theater", "Toggle wide player"),
                        ("readable", "Larger, clearer captions"),
                        ("quality", "Open quality settings"),
                        ("pip", "Picture in picture"),
                    ] {
                        rows.push(page(id, label, json!({"op":"playback","mode":id})));
                    }
                    rows.push(section("On every visit"));
                    for (id, label) in [
                        ("focus", "Use focused view"),
                        ("theater", "Use wide player"),
                        ("shorts", "Hide Shorts"),
                        ("comments", "Hide comments"),
                        ("related", "Hide suggestions"),
                        ("keys", "Use player shortcuts"),
                        ("readable", "Use larger captions"),
                        ("annotations", "Hide end cards"),
                        ("progress", "High contrast progress"),
                    ] {
                        let rule = Rule::Playback(id.into());
                        let key = format!("save-{id}");
                        if let Some(i) = entry
                            .grants
                            .iter()
                            .position(|g| g.enabled && g.origin == origin && g.rule == rule)
                        {
                            rows.push(button(
                                key,
                                format!("On · {label}"),
                                Action::Change(Edit::Toggle(i)),
                            ));
                        } else {
                            rows.push(save(&key, label, origin, rule));
                        }
                    }
                    rows.push(note("Alt + Shift: arrows seek or change speed. L loops, T widens, F focuses, C toggles captions. J and K step 1/30 second."));
                }
            }
            Tool::Segments => {
                if view != Sheet::Manual {
                    if home {
                        let ask = active(Inline::Ask);
                        let auto = active(Inline::Auto);
                        if ask.is_some() || auto.is_some() {
                            let text = if auto.is_some() {
                                "Auto-skip on"
                            } else {
                                "Showing segments"
                            };
                            if state.segments.is_empty() {
                                rows.push(spotlight(
                                    "skip-forward",
                                    text,
                                    "SponsorBlock · on this site",
                                ));
                            } else {
                                let modes = entry
                                    .grants
                                    .iter()
                                    .find_map(|g| match g.rule {
                                        Rule::Categories(v) if g.enabled && g.origin == origin => {
                                            Some(v)
                                        }
                                        _ => None,
                                    })
                                    .unwrap_or([2, 1, 1, 1, 1, 1, 1]);
                                rows.push(Row::Timeline(
                                    state.segments.clone(),
                                    modes,
                                    auto.is_some(),
                                ));
                            }
                        }
                        if ask.is_none() && auto.is_none() {
                            rows.push(spotlight(
                                "skip-forward",
                                "Choose how to skip",
                                "Skip and Undo appear on the player.",
                            ));
                            rows.push(note("SponsorBlock receives four hash characters per video, not your account or cookies."));
                        }
                        if ask.is_none() {
                            rows.push(save(
                                "ask-service",
                                if auto.is_some() {
                                    "Switch to manual skip"
                                } else {
                                    "Show Skip in player"
                                },
                                origin,
                                Rule::Inline(Inline::Ask),
                            ));
                        }
                        if auto.is_none() {
                            rows.push(save(
                                "auto-service",
                                if ask.is_some() {
                                    "Switch to auto-skip"
                                } else {
                                    "Auto-skip by category"
                                },
                                origin,
                                Rule::Inline(Inline::Auto),
                            ));
                        }
                        if ask.is_some() || auto.is_some() {
                            rows.push(note("SponsorBlock · Ajay Ramachandran and contributors · CC BY-NC-SA 4.0"));
                        }
                    }
                    let remembered = entry.grants.iter().find_map(|g| match g.rule {
                        Rule::Categories(v) if g.enabled && g.origin == origin => Some(v),
                        _ => None,
                    });
                    let modes = state.modes.or(remembered).unwrap_or([2, 1, 1, 1, 1, 1, 1]);
                    if view == Sheet::Ranges && !state.segments.is_empty() {
                        let ranges_for = |mode: u8| {
                            state
                                .segments
                                .iter()
                                .filter(|s| {
                                    services::CATEGORIES
                                        .iter()
                                        .position(|key| key == &s.category)
                                        .is_some_and(|i| modes[i] == mode)
                                })
                                .collect::<Vec<_>>()
                        };
                        let (skip, mark, mute) = (ranges_for(2), ranges_for(1), ranges_for(3));
                        rows.push(note(format!(
                            "{} skip · {} mark · {} mute",
                            skip.len(),
                            mark.len(),
                            mute.len()
                        )));
                        rows.push(page(
                            "preferred",
                            "Apply in player",
                            player_ranges(&skip, &mark, &mute),
                        ));
                    }
                    if view == Sheet::Categories {
                        rows.push(note(
                                "Tap to change action. In button mode, Skip asks first; Mute still mutes.",
                            ));
                        for (i, key) in services::CATEGORIES.iter().enumerate() {
                            let mut next = modes;
                            next[i] = (modes[i] + 1) % 4;
                            rows.push(button(
                                format!("mode-{key}"),
                                format!(
                                    "{} · {}",
                                    [
                                        "Sponsors",
                                        "Self-promotion",
                                        "Reminders",
                                        "Intro",
                                        "Outro",
                                        "Preview",
                                        "Non-music"
                                    ][i],
                                    ["Ignore", "Mark", "Skip", "Mute"][modes[i] as usize]
                                ),
                                Action::Modes(next),
                            ));
                        }
                        rows.push(save(
                            "save-modes",
                            "Remember categories here",
                            origin,
                            Rule::Categories(modes),
                        ));
                    }
                    if view == Sheet::Ranges && !state.segments.is_empty() {
                        let ranges = state.segments.iter().collect::<Vec<_>>();
                        rows.push(page(
                            "marks",
                            "Show markers without skipping",
                            player_ranges(&[], &ranges, &[]),
                        ));
                        rows.push(page(
                            "all",
                            "Skip all listed categories",
                            player_ranges(&ranges, &[], &[]),
                        ));
                        for category in state
                            .segments
                            .iter()
                            .map(|s| s.category.as_str())
                            .collect::<std::collections::BTreeSet<_>>()
                        {
                            let group: Vec<_> = state
                                .segments
                                .iter()
                                .filter(|s| s.category == category)
                                .collect();
                            rows.push(button(
                                format!("only-{category}"),
                                format!("Only {category} · {}", group.len()),
                                Action::Page(player_ranges(&group, &[], &[])),
                            ));
                        }
                        rows.push(section("Preview · pauses skipping"));
                        for (i, s) in state.segments.iter().enumerate() {
                            rows.push(page(
                                &format!("preview-{i}"),
                                &format!("{} · {:.1}–{:.1} s", s.category, s.range[0], s.range[1]),
                                json!({"op":"segments","mode":"preview","range":s.range,"duration":s.duration}),
                            ));
                        }
                    }
                }
                if view == Sheet::Manual {
                    rows.push(note("Enter seconds or timestamps, separated by commas."));
                    rows.push(Row::Field("15-32, 1:30-1:44.5"));
                    let apply = match services::parse_ranges(&state.draft) {
                        Ok(ranges) => Action::Page(json!({"op":"segments","ranges":ranges})),
                        Err(e) => Action::Error(e),
                    };
                    if let Action::Error(message) = &apply
                        && !state.draft.is_empty()
                    {
                        rows.push(problem(message.clone()));
                    }
                    if let Ok(ranges) = services::parse_ranges(&state.draft) {
                        if let Some(first) = ranges.first() {
                            rows.push(page(
                                "manual-preview",
                                "Preview first range",
                                json!({"op":"segments","mode":"preview","range":first}),
                            ));
                        }
                        rows.push(page(
                            "manual-mark",
                            "Mark without skipping",
                            json!({"op":"segments","ranges":[],"marks":ranges}),
                        ));
                        rows.push(page(
                            "manual-mute",
                            "Mute these ranges",
                            json!({"op":"segments","ranges":[],"mutes":ranges}),
                        ));
                    }
                    rows.push(button("manual", "Skip these ranges", apply));
                    if services::video_id(address).is_some() {
                        rows.push(note(
                    "Contribute one original segment. Verify the range locally before sharing.",
                ));
                        rows.push(page(
                            "inspect",
                            "Read video duration",
                            json!({"op":"duration"}),
                        ));
                        if let Some(duration) = state.duration {
                            rows.push(note(format!(
                                "Duration: {duration:.2} s. Enter one range of at least one second."
                            )));
                            rows.push(button(
                                "category",
                                format!("Category · {}", services::CATEGORIES[state.category]),
                                Action::NextCategory,
                            ));
                            if let Some(item) = services::Contribution::new(
                                address,
                                &state.draft,
                                state.category,
                                duration,
                            ) {
                                if state.confirm {
                                    rows.push(warn(format!("Publish {} · {} · {}–{} seconds (duration {}) on SponsorBlock? Sends this video ID, times, category, client version and a persistent profile contributor ID. Public, moderated and not reversible here. Only submit your original, accurate segment under the current guidelines and CC BY-NC-SA 4.0.",item.video,item.category,item.range[0],item.range[1],duration)));
                                    rows.push(button(
                                        "publish",
                                        "Agree and submit publicly",
                                        Action::Publish(item),
                                    ));
                                    rows.push(button("cancel-post", "Cancel", Action::Cancel));
                                } else {
                                    rows.push(button(
                                        "review-post",
                                        "Review public submission…",
                                        Action::Confirm,
                                    ));
                                }
                            }
                            rows.push(button(
                                "guidelines",
                                "SponsorBlock guidelines",
                                Action::Open("https://wiki.sponsor.ajay.app/w/Guidelines".into()),
                            ));
                        }
                    }
                }
                if view == Sheet::Manual {
                    rows.push(page(
                        "undo",
                        "Undo last skip",
                        json!({"op":"segments","mode":"undo"}),
                    ));
                    rows.push(page(
                        "stop-skip",
                        "Stop skipping",
                        json!({"op":"segments","mode":"stop"}),
                    ));
                }
            }
            Tool::Images | Tool::Media => {
                let media = tool == Tool::Media;
                if !media && let Some(pic) = &state.photo {
                    rows.push(Row::Preview(pic.preview.clone()));
                    rows.push(note(format!("{} × {} px · metadata removed. Crop the original in percentages: left, top, width, height.",pic.size.0,pic.size.1)));
                    rows.push(Row::Field("Example: 10, 0, 80, 100"));
                    if let Some(region) = photo::region(&state.draft) {
                        rows.push(button("crop", "Preview crop", Action::Crop(region)));
                    } else if !state.draft.is_empty() {
                        rows.push(problem("Enter four percentages within the original image."));
                    }
                    rows.push(button(
                        "center",
                        "Center half",
                        Action::Crop([25, 25, 50, 50]),
                    ));
                    rows.push(button("square", "Square crop", Action::Square));
                    rows.push(button("restore", "Restore", Action::Crop([0, 0, 100, 100])));
                    rows.push(button(
                        "export-png",
                        "Save preview as PNG…",
                        Action::PhotoPicker(true),
                    ));
                    if state.saved_crop {
                        rows.push(note("Nothing uploaded. Open a provider, choose Upload, and select the PNG you just saved. The provider will receive those pixels."));
                        for (name, url) in [
                            ("Google Images", "https://images.google.com/"),
                            ("TinEye", "https://tineye.com/"),
                            ("Bing Visual Search", "https://www.bing.com/visualsearch"),
                        ] {
                            rows.push(button(
                                format!("upload-{name}"),
                                format!("Open {name}"),
                                Action::Open(url.into()),
                            ));
                        }
                    }
                    rows.push(button(
                        "discard",
                        "Discard local review",
                        Action::DiscardImage,
                    ));
                    return rows;
                }
                if media && view == Sheet::Transfer {
                    rows.push(note("Check a transfer started in this tab, or stop preparation before a file is created."));
                    rows.push(page(
                        "progress",
                        "Check progress",
                        json!({"op":"transferStatus"}),
                    ));
                    rows.push(page(
                        "cancel-transfer",
                        "Cancel preparation",
                        json!({"op":"cancelTransfer"}),
                    ));
                    return rows;
                }
                if state.selected.is_none() {
                    if !media && state.items.is_empty() && state.status.is_empty() {
                        rows.push(spotlight(
                            "image",
                            "Find an image",
                            "Right-click an image to search for it.",
                        ));
                    }
                    if media && state.items.is_empty() && state.status.is_empty() {
                        rows.push(spotlight(
                            "download",
                            "Find a file",
                            "Right-click a video or audio file to review it.",
                        ));
                    }
                    rows.push(page(
                        "discover",
                        if !state.items.is_empty() {
                            "Scan again"
                        } else {
                            "Scan this tab"
                        },
                        json!({"op":if media{"media"}else{"images"}}),
                    ));
                }
                if let Some(url) = state.selected.and_then(|i| state.items.get(i)) {
                    rows.push(Row::Resource(url.clone(), media));
                    rows.push(Row::Divider);
                    if media {
                        rows.push(note("Only save files you have permission to keep."));
                        if services::direct(url, true) {
                            rows.push(button(
                                "download",
                                "Save file in Downloads",
                                Action::Download(url.clone()),
                            ));
                        }
                        let lower = url.to_ascii_lowercase();
                        let stream = lower.ends_with(".m3u8");
                        if (stream || lower.ends_with(".mp3") || lower.ends_with(".flac"))
                            && services::direct(url, false)
                            && crate::extensions::web_origin(url).as_deref() == Some(origin)
                        {
                            if stream
                                && let Some((source, choices)) = &state.variants
                                && source == url
                            {
                                rows.push(note("Choose one same-origin rendition. Live or encrypted lists are rejected before requesting any parts."));
                                for (i, label) in choices.iter().enumerate() {
                                    rows.push(page(
                                        &format!("quality-{i}"),
                                        &format!("Save {label}"),
                                        json!({"op":"transfer","url":url,"variant":i}),
                                    ));
                                }
                            } else if state.confirm {
                                rows.push(note(if stream {
                                "Requests this list and up to 120 clear TS or fMP4 parts without credentials. Check progress to choose a quality. Limit: 96 MiB, 30 minutes."
                            }else{
                                "Requests this public file without credentials, then converts it locally to 16-bit WAV. MPEG-1 MP3 up to 3 MiB or FLAC up to 8 MiB, 3 minutes maximum."
                            }));
                                rows.push(page(
                                    "transfer",
                                    "I have permission · prepare",
                                    json!({"op":"transfer","url":url}),
                                ));
                                rows.push(button("cancel", "Cancel", Action::Cancel));
                            } else {
                                rows.push(button(
                                    "prepare",
                                    if stream {
                                        "Save finite VOD…"
                                    } else {
                                        "Convert to WAV…"
                                    },
                                    Action::Confirm,
                                ));
                            }
                        }
                    } else {
                        let current = state.provider.unwrap_or("Lens");

                        for engine in ["Lens", "Bing", "TinEye", "Yandex"] {
                            if services::search(engine, url).is_some() {
                                rows.push(button(
                                    format!("provider-{engine}"),
                                    engine,
                                    Action::Provider(engine),
                                ));
                            }
                        }
                        if let Some(url) = services::search(current, url) {
                            rows.push(note(format!(
                                "{} receives the URL above.",
                                if current == "Lens" {
                                    "Google Lens"
                                } else {
                                    current
                                }
                            )));
                            rows.push(button(
                                "find-image",
                                format!("Search with {current}"),
                                Action::Open(url),
                            ));
                        }
                    }
                }
                if state.selected.is_none() {
                    for (i, u) in state.items.iter().enumerate() {
                        let name = u
                            .rsplit('/')
                            .next()
                            .filter(|n| !n.is_empty())
                            .unwrap_or("file");
                        rows.push(button(
                            format!("pick-{i}"),
                            format!("{} · {}", i + 1, name.chars().take(22).collect::<String>()),
                            Action::Choose(i),
                        ));
                    }
                }
            }
            Tool::Consent => {
                if home {
                    let preference =
                        entry
                            .grants
                            .iter()
                            .enumerate()
                            .find_map(|(i, g)| match &g.rule {
                                Rule::Consent(mode) if g.origin == origin => {
                                    Some((i, mode, g.enabled))
                                }
                                _ => None,
                            });
                    if let Some((i, mode, enabled)) = preference {
                        rows.push(button(
                            if enabled {
                                "pause-choice"
                            } else {
                                "resume-choice"
                            },
                            if mode == "accept" {
                                "Accept automatically"
                            } else {
                                "Reject automatically"
                            },
                            Action::Change(Edit::Toggle(i)),
                        ));
                        if mode == "accept" {
                            rows.push(note(if enabled {
                                "Allows optional cookies. Pausing won’t undo past consent."
                            } else {
                                "Resuming allows optional cookies and tracking on future visits."
                            }));
                        }
                    } else {
                        rows.push(note("Choose once for recognized banners on this site."));
                    }
                    rows.push(link(
                        "defaults",
                        if preference.is_some() {
                            "Review site rule"
                        } else {
                            "Set up automatic choice"
                        },
                        Sheet::Defaults,
                    ));
                } else if view == Sheet::Once {
                    rows.push(warn(format!(
                        "Only on {origin}. Accept can allow tracking."
                    )));
                    rows.push(page(
                        "reject",
                        "Reject once",
                        json!({"op":"consent","mode":"reject"}),
                    ));
                    rows.push(page(
                        "accept",
                        "Accept once",
                        json!({"op":"consent","mode":"accept"}),
                    ));
                    if state.status.starts_with("Watching for") || saved > 0 {
                        rows.push(page(
                            "stop",
                            "Stop waiting this visit",
                            json!({"op":"consent","mode":"stop"}),
                        ));
                    }
                } else if view == Sheet::Defaults {
                    rows.push(warn(format!("Only on {origin}. Auto-accept may allow optional cookies, tracking and personalized ads on future visits.")));
                    rows.push(note("Clicks once when both choices are visible. Pause here anytime. A pause cannot undo past consent."));
                    rows.push(save(
                        "save-accept",
                        "Enable auto-accept",
                        origin,
                        Rule::Consent("accept".into()),
                    ));
                    rows.push(save(
                        "save-reject",
                        "Enable auto-reject",
                        origin,
                        Rule::Consent("reject".into()),
                    ));
                }
            }
            Tool::Gain => {
                let level = state.draft.trim().parse::<u16>().ok().filter(|n| *n <= 600);
                if home || view == Sheet::Levels {
                    if home {
                        let level = level.or(state.applied_level).unwrap_or(100);
                        rows.push(Row::Slider(Adjust::Volume, level));
                        if state.pending {
                            return rows;
                        }
                        if !state.status.is_empty() {
                            rows.push(if state.invalid {
                                problem(&state.status)
                            } else {
                                note(&state.status)
                            });
                        }
                    } else {
                        rows.push(Row::Field("Exact percentage · 0 to 600"));
                    }
                    if let Some(n) = level {
                        if n > 100 {
                            rows.push(warn("Hearing risk. Start low."));
                        }
                        rows.push(page(
                            "exact-level",
                            &if n > 100 {
                                format!("Enable {n}% boost")
                            } else {
                                format!("Set {n}%")
                            },
                            json!({"op":"gain","percent":n}),
                        ));
                        if !home && n <= 100 {
                            rows.push(save(
                                "remember-level",
                                &format!("On visits: {n}%"),
                                origin,
                                Rule::Level(n as u8),
                            ));
                        }
                    } else if !state.draft.is_empty() {
                        rows.push(problem("Enter a whole number between 0 and 600."));
                    }
                }
                if home {
                    rows.push(button(
                        "mute",
                        if muted { "Unmute tab" } else { "Mute tab" },
                        Action::ToggleMute,
                    ));
                    rows.push(page("reset-gain", "Reset volume", json!({"op":"reset"})));
                }
                if view == Sheet::Levels {
                    rows.push(page(
                        "gain-keys",
                        "Toggle volume shortcuts",
                        json!({"op":"gain","mode":"keys"}),
                    ));
                    rows.push(note(
                        "Alt + Shift and + or − adjust 5 points. Steps never start a boost.",
                    ));
                    rows.push(section("Quick levels"));
                    for percent in [25, 50, 100] {
                        rows.push(button(
                            format!("gain-{percent}"),
                            format!("{percent}%"),
                            Action::Page(json!({"op":"gain","percent":percent})),
                        ));
                    }
                    rows.push(section("Remember on this site"));
                    for level in [0u8, 25, 50, 75, 100] {
                        rows.push(save(
                            &format!("level-{level}"),
                            &format!("{level}%"),
                            origin,
                            Rule::Level(level),
                        ));
                    }
                }
            }
            Tool::Archive => {
                if view == Sheet::LinkHistory {
                    if let Some(link) = services::public_page(&state.draft) {
                        rows.push(note(
                            "Send this link to the Internet Archive without its query or fragment.",
                        ));
                        rows.push(Row::Status(link.clone(), surface::Tone::Info));
                        rows.push(button(
                            "link-calendar",
                            "View link history",
                            Action::Open(format!("https://web.archive.org/web/*/{link}")),
                        ));
                        rows.push(button(
                            "link-latest",
                            "Latest link capture",
                            Action::Open(format!("https://web.archive.org/web/{link}")),
                        ));
                        rows.push(button(
                            "copy-public",
                            "Copy stripped link",
                            Action::Export(link),
                        ));
                    }
                } else if let Some(url) = services::public_page(address) {
                    rows.push(Row::Scope(
                        origin.trim_start_matches("https://").to_owned(),
                        "Wayback".into(),
                    ));
                    rows.push(note(format!("Internet Archive receives: {url}")));
                    if home {
                        let year = state.year.unwrap_or_else(|| Adjust::Year.spec().3);
                        rows.push(Row::Slider(Adjust::Year, year));
                        rows.push(button(
                            "current-year",
                            format!("Find closest to 1 Jan {year}"),
                            Action::Open(format!("https://web.archive.org/web/{year}0101/{url}")),
                        ));
                    } else {
                        rows.push(button(
                            "copy-public",
                            "Copy stripped address",
                            Action::Export(url.clone()),
                        ));
                    }
                    if view == Sheet::ChooseDate {
                        rows.push(Row::Field("YYYY-MM-DD or public HTTPS link"));
                        let today = chrono::Utc::now().date_naive();
                        rows.push(note(
                            "Fill a date (UTC), then review before opening Wayback.",
                        ));
                        for (id, label, day) in [
                            ("yesterday", "Yesterday", today.pred_opt()),
                            (
                                "month-ago",
                                "One month ago",
                                today.checked_sub_months(chrono::Months::new(1)),
                            ),
                            (
                                "year-ago",
                                "One year ago",
                                today.checked_sub_months(chrono::Months::new(12)),
                            ),
                        ] {
                            if let Some(day) = day {
                                rows.push(button(id, label, Action::Draft(day.to_string())));
                            }
                        }
                        if let Some(link) = services::public_page(state.draft.trim()) {
                            rows.push(note(format!("Link, without query or fragment\n{link}")));
                            rows.push(button(
                                "link-calendar",
                                "View link history",
                                Action::Open(format!("https://web.archive.org/web/*/{link}")),
                            ));
                            rows.push(button(
                                "link-latest",
                                "Latest link capture",
                                Action::Open(format!("https://web.archive.org/web/{link}")),
                            ));
                        } else if !state.draft.is_empty() {
                            let date = chrono::NaiveDate::parse_from_str(&state.draft, "%Y-%m-%d")
                                .ok()
                                .filter(|d| d.format("%Y-%m-%d").to_string() == state.draft);
                            if let Some(date) = date {
                                for (id, label, value) in [
                                    (
                                        "prev-month",
                                        "−1 month",
                                        date.checked_sub_months(chrono::Months::new(1)),
                                    ),
                                    (
                                        "next-month",
                                        "+1 month",
                                        date.checked_add_months(chrono::Months::new(1)),
                                    ),
                                ] {
                                    if let Some(day) =
                                        value.filter(|d| d.to_string().len() == 10 && *d <= today)
                                    {
                                        rows.push(button(
                                            id,
                                            label,
                                            Action::Draft(day.to_string()),
                                        ));
                                    }
                                }
                                rows.push(button(
                                    "dated",
                                    "Find closest capture",
                                    Action::Open(format!(
                                        "https://web.archive.org/web/{}/{url}",
                                        date.format("%Y%m%d")
                                    )),
                                ));
                            } else {
                                rows.push(problem("Enter a date in YYYY-MM-DD format."));
                            }
                        }
                    }
                    if view == Sheet::ReviewArchive {
                        rows.push(button(
                            "today",
                            "Archive.today lookup",
                            Action::Open(format!("https://archive.ph/{url}")),
                        ));
                        if state.confirm {
                            rows.push(warn("This asks the Internet Archive to make a public copy. Publishing cannot be undone here."));
                            rows.push(button(
                                "save-public",
                                "Request public capture",
                                Action::Open(format!("https://web.archive.org/save/{url}")),
                            ));
                        } else {
                            rows.push(button("confirm", "Save Page Now…", Action::Confirm));
                        }
                    }
                } else {
                    rows.push(note("This address is too long to send."));
                }
            }
            Tool::Cache => {
                if home && !state.confirm {
                    rows.push(Row::Metadata(
                        "database",
                        "Cache files".into(),
                        "This site".into(),
                        false,
                    ));
                    rows.push(Row::Metadata(
                        "lock",
                        "Cookies & sign-ins".into(),
                        "Keep".into(),
                        false,
                    ));
                    rows.push(Row::Metadata(
                        "history",
                        "History".into(),
                        "Keep".into(),
                        false,
                    ));
                    rows.push(button("site", "Clear site cache…", Action::SiteConfirm));
                }
                if state.confirm && state.site_clear {
                    rows.push(warn(format!(
                        "Clear all cached files for {origin}? Sign-ins, history and other sites stay intact."
                    )));
                    rows.push(button(
                        "reload-choice",
                        "Reload after clearing",
                        Action::ReloadChoice(state.reload_site),
                    ));
                    rows.push(button("cancel", "Cancel", Action::Cancel));
                    if state.reload_site {
                        rows.push(button(
                            "purge-reload",
                            "Clear & reload",
                            Action::ClearSiteReload,
                        ));
                    } else {
                        rows.push(button("purge-site", "Clear cache", Action::SiteCache(true)));
                    }
                } else if state.confirm {
                    rows.push(warn(
                        "This clears cached resources for every site in the regular profile.",
                    ));
                    let label = match state.age {
                        Some(900) => "Clear last 15 minutes",
                        Some(2419200) => "Clear last four weeks",
                        Some(3600) => "Clear last hour",
                        Some(86400) => "Clear last day",
                        Some(604800) => "Clear last week",
                        Some(seconds) => {
                            rows.push(note(format!("Time range: last {} minutes.", seconds / 60)));
                            "Clear selected range"
                        }
                        None => "Confirm clear all cache",
                    };
                    rows.push(note(label));
                    rows.push(button("cancel", "Cancel", Action::Cancel));
                    rows.push(button("clear", "Clear cache", Action::Clear));
                } else if view == Sheet::Profile {
                    rows.push(note(
                        "Choose an age for all sites. You’ll confirm before anything is removed.",
                    ));
                    for (id, label, seconds) in [
                        ("quarter-hour", "15 minutes…", 900),
                        ("hour", "Last hour…", 3600),
                        ("day", "Last day…", 86400),
                        ("week", "Last week…", 604800),
                        ("four-weeks", "Four weeks…", 2419200),
                    ] {
                        rows.push(button(id, label, Action::Age(seconds)));
                    }
                    rows.push(button("confirm", "Clear all ages…", Action::Confirm));
                    rows.push(Row::Field("Custom minutes · 1 to 40320"));
                    if !state.draft.is_empty() {
                        if let Some(minutes) = state
                            .draft
                            .parse::<u64>()
                            .ok()
                            .filter(|n| (1..=40320).contains(n))
                        {
                            rows.push(button(
                                "custom-age",
                                format!("Review last {minutes} min…"),
                                Action::Age(minutes * 60),
                            ));
                        } else {
                            rows.push(problem("Enter 1 to 40320 whole minutes."));
                        }
                    }
                }
            }
            Tool::Recipes => {
                if home {
                    let mut pinned = entry
                        .grants
                        .iter()
                        .enumerate()
                        .filter(|(_, g)| g.origin == origin && matches!(g.rule, Rule::Recipe(_)))
                        .take(3)
                        .peekable();
                    if pinned.peek().is_some() {
                        for (i, g) in pinned {
                            if let Rule::Recipe(recipe) = &g.rule {
                                rows.push(button(
                                    format!(
                                        "{}-recipe-{i}",
                                        if g.enabled { "pause" } else { "resume" }
                                    ),
                                    recipe.name.clone(),
                                    Action::Change(Edit::Toggle(i)),
                                ));
                            }
                        }
                    }
                    // Once a site has rules, keep those switches first. Templates
                    // remain available in the editor, not duplicated in the list.
                }
                if (home && saved == 0 && entry.manifest.commands.len() == 1)
                    || (view == Sheet::Editor && state.draft.is_empty())
                {
                    if !entry.manifest.commands.is_empty() {
                        rows.push(section("Start from a template"));
                    }
                    for (i, preset) in entry.manifest.commands.iter().enumerate() {
                        let recipe = preset.recipe(origin);
                        rows.push(button(
                            format!("template-{i}"),
                            recipe.name.clone(),
                            Action::Draft(serde_json::to_string(&recipe).unwrap_or_default()),
                        ));
                    }
                }
                if home {
                    if saved == 0 && entry.manifest.commands.len() != 1 {
                        rows.push(note(
                            "No saved scripts here. Start with a template or review a file.",
                        ));
                    }
                    rows.push(Row::Divider);
                    rows.push(link(
                        "editor",
                        if state.draft.is_empty() {
                            "New rule"
                        } else {
                            "Resume draft"
                        },
                        Sheet::Editor,
                    ));
                    rows.push(button("import", "Review file…", Action::Import));
                }
                if view == Sheet::Editor {
                    let example = json!({"name":"Focus","match":format!("{origin}/*"),"steps":[{"hide":"aside"},{"wrap":"pre"},{"widen":"article"}]});
                    rows.push(button(
                        "example",
                        "Load editable example",
                        Action::Draft(example.to_string()),
                    ));
                    rows.push(section("Review on this site"));
                    rows.push(note(
                        "Use tags, #ids or .classes. Match paths exactly or end in *.",
                    ));
                    rows.push(Row::Field("Paste JSON for this site"));
                    match Recipe::parse(&state.draft, origin) {
                        Ok(recipe) => {
                            rows.push(note(format!(
                                "{} · {} · {} display rules",
                                recipe.name,
                                recipe.pattern,
                                recipe.steps.len()
                            )));
                            for path in &recipe.include {
                                rows.push(note(format!("Also on {path}")));
                            }
                            for path in &recipe.exclude {
                                rows.push(note(format!("Never on {path}")));
                            }
                            rows.push(note(
                                recipe
                                    .steps
                                    .iter()
                                    .map(|step| match step {
                                        tools::Step::Center(s) => format!("Center {s}"),
                                        tools::Step::Mono(s) => format!("Monospace {s}"),
                                        tools::Step::Bold(s) => format!("Bold {s}"),
                                        tools::Step::Italic(s) => format!("Italic {s}"),
                                        tools::Step::Justify(s) => format!("Justify {s}"),
                                        tools::Step::Expand(s) => format!("Uncap width {s}"),
                                        tools::Step::Normal(s) => format!("Normal wrapping {s}"),
                                        tools::Step::Space(s) => format!("Space {s}"),
                                        tools::Step::Underline(s) => format!("Underline {s}"),
                                        tools::Step::Hide(s) => format!("Hide {s}"),
                                        tools::Step::Wrap(s) => format!("Wrap {s}"),
                                        tools::Step::Widen(s) => format!("Widen {s}"),
                                        tools::Step::Highlight(s) => format!("Highlight {s}"),
                                        tools::Step::Enlarge(s) => format!("Enlarge {s}"),
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                            ));
                            rows.push(note(if recipe.idle {
                                "After load · top frame only"
                            } else if recipe.early {
                                "Document start · top frame only"
                            } else {
                                "Document end · top frame only"
                            }));
                            let rule = Rule::Recipe(recipe.clone());
                            rows.push(page(
                                "locate",
                                "Highlight affected elements",
                                json!({"op":"recipe","locate":true,"recipe":recipe}),
                            ));
                            rows.push(page("preview", "Apply once on this page", rule.operation()));
                            rows.push(save("install", "Save and run on visits", origin, rule));
                            rows.push(section("Edit your draft"));
                            let mut draft = |id: &str, label: &str, r: &Recipe| {
                                if let Ok(value) = serde_json::to_string(r)
                                    && Recipe::parse(&value, origin).is_ok()
                                {
                                    rows.push(button(id, label, Action::Draft(value)));
                                }
                            };
                            if let Ok(url) = url::Url::parse(address) {
                                let path = format!("{origin}{}", url.path());
                                if let Some((folder, _)) = url.path().rsplit_once('/')
                                    && !folder.is_empty()
                                {
                                    let pattern = format!("{origin}{folder}/*");
                                    let mut next = recipe.clone();
                                    if next.pattern != pattern || !next.include.is_empty() {
                                        next.include.clear();
                                        next.pattern = pattern;
                                        draft("only-folder", "Match this folder and below", &next);
                                    }
                                }
                                let mut next = recipe.clone();
                                if next.exclude.contains(&path) {
                                    next.exclude.retain(|p| p != &path);
                                    draft("include-path", "Remove this exclusion", &next);
                                } else if next.pattern != path {
                                    next.exclude.push(path.clone());
                                    draft("exclude-path", "Exclude this path", &next);
                                }
                                let mut next = recipe.clone();
                                next.include.clear();
                                if next.pattern == path && recipe.include.is_empty() {
                                    next.pattern = format!("{origin}/*");
                                    draft("all-paths", "Match this whole site", &next);
                                } else {
                                    next.exclude.retain(|p| p != &path);
                                    next.pattern = path;
                                    draft("only-path", "Match only this path", &next);
                                }
                            }
                            let mut next = recipe.clone();
                            next.early = false;
                            next.idle = !next.idle;
                            draft(
                                "toggle-idle",
                                if next.idle {
                                    "Wait for full load"
                                } else {
                                    "Run at document end"
                                },
                                &next,
                            );
                            if !recipe.early {
                                #[expect(
                                    clippy::redundant_clone,
                                    reason = "subsequent recipe rows borrow the unmodified source"
                                )]
                                let mut start = recipe.clone();
                                start.idle = false;
                                start.early = true;
                                draft("document-start", "Run at document start", &start);
                            }
                            for (id, label, step) in [
                                (
                                    "add-focus",
                                    "Hide sidebars",
                                    tools::Step::Hide("aside".into()),
                                ),
                                ("add-wrap", "Wrap code", tools::Step::Wrap("pre".into())),
                                (
                                    "add-wide",
                                    "Widen articles",
                                    tools::Step::Widen("article".into()),
                                ),
                                (
                                    "add-size",
                                    "Enlarge paragraphs",
                                    tools::Step::Enlarge("p".into()),
                                ),
                                (
                                    "add-space",
                                    "Space paragraphs",
                                    tools::Step::Space("p".into()),
                                ),
                                (
                                    "add-center",
                                    "Center titles",
                                    tools::Step::Center("h1".into()),
                                ),
                                (
                                    "add-underline",
                                    "Underline subheadings",
                                    tools::Step::Underline("h2".into()),
                                ),
                            ] {
                                if !recipe.steps.contains(&step) {
                                    let mut next = recipe.clone();
                                    next.steps.push(step);
                                    draft(id, label, &next);
                                }
                            }
                            let mut shorter = recipe.clone();
                            shorter.steps.pop();
                            draft("remove-step", "Remove last step", &shorter);
                            rows.push(button(
                                "copy-draft",
                                "Copy this draft as JSON",
                                Action::Export(serde_json::to_string(&recipe).unwrap_or_default()),
                            ));
                        }
                        Err(e) => {
                            if !state.draft.is_empty() {
                                rows.push(problem(e));
                            }
                        }
                    }
                }
            }
            Tool::Night => {
                if home {
                    let active = entry
                        .grants
                        .iter()
                        .find(|g| g.enabled && g.origin == origin)
                        .map(|g| &g.rule);
                    let chosen = state
                        .preview_theme
                        .as_ref()
                        .or(active)
                        .and_then(|r| match r {
                            Rule::Night(key) | Rule::Reading(key, _)
                                if matches!(key.as_str(), "ink" | "warm" | "paper") =>
                            {
                                Some(key.clone())
                            }
                            _ => None,
                        });
                    let size = state
                        .reading_size
                        .or(match active {
                            Some(Rule::Reading(_, n)) => Some(*n),
                            _ => None,
                        })
                        .unwrap_or(100);
                    rows.push(Row::Swatches(chosen.clone()));
                    let reading = |id: &str| {
                        if size == 100 {
                            Rule::Night(id.into())
                        } else {
                            Rule::Reading(id.into(), size)
                        }
                    };
                    for (id, label) in [("ink", "Ink"), ("warm", "Warm"), ("paper", "Paper")] {
                        rows.push(page(id, label, reading(id).operation()));
                    }
                    rows.push(Row::Slider(Adjust::ReadingSize, size.into()));
                    if state.reading_size.is_some() {
                        let mode = chosen.as_deref().unwrap_or("ink");
                        let next = reading(mode);
                        if state.preview_theme.as_ref() != Some(&next) {
                            rows.push(page(
                                "try-size",
                                &format!("Preview {mode} at {size}%"),
                                next.operation(),
                            ));
                        }
                    }

                    if let Some(rule) = state.preview_theme.clone()
                        && !rows
                            .iter()
                            .any(|r| matches!(r,Row::Button(id,_,_) if id=="try-size"))
                    {
                        rows.push(save(
                            "remember-theme",
                            "Keep this theme on this site",
                            origin,
                            rule,
                        ));
                    } else if let Some(i) = entry
                        .grants
                        .iter()
                        .position(|g| g.enabled && g.origin == origin)
                    {
                        rows.push(button(
                            "pause-theme",
                            "Pause site theme",
                            Action::Change(Edit::Toggle(i)),
                        ));
                    }
                }
                let styles = [
                    ("ink", "Ink"),
                    ("warm", "Warm sepia"),
                    ("gray", "Grayscale"),
                    ("paper", "Daylight"),
                    ("contrast", "High contrast"),
                    ("dim", "Dim"),
                    ("invert", "Invert"),
                    ("system", "Use system"),
                    ("dynamic", "Dynamic"),
                    ("auto", "Skip dark sites"),
                    ("evening", "18:00–07:00 local time"),
                    ("late", "21:00–07:00 local time"),
                ];
                if view == Sheet::Gallery {
                    rows.push(note(
                        "Preview here. Skip dark sites keeps existing dark backgrounds.",
                    ));
                    if let Some(rule) = state.preview_theme.clone() {
                        rows.push(save(
                            "remember-theme",
                            "Use this theme on future visits",
                            origin,
                            rule,
                        ));
                    }
                    for (id, label) in styles.into_iter().chain([("off", "Off")]) {
                        rows.push(page(id, label, json!({"op":"night","mode":id})));
                    }
                }
                if view == Sheet::Palette {
                    let values =
                        tone_values(&state.draft).filter(|v| Rule::Tone(*v).valid(tool, origin));
                    for (key, n) in [
                        Adjust::Light,
                        Adjust::Contrast,
                        Adjust::Warmth,
                        Adjust::Font,
                    ]
                    .into_iter()
                    .zip(values.unwrap_or([90, 110, 10, 115]))
                    {
                        rows.push(Row::Slider(key, u16::from(n)));
                    }
                    rows.push(Row::Field("90, 110, 10, 115"));
                    if let Some(tone) = values {
                        let rule = Rule::Tone(tone);
                        rows.push(page("custom", "Preview settings", rule.operation()));
                        rows.push(save("save-tone", "Save custom theme", origin, rule));
                    } else if !state.draft.is_empty() {
                        rows.push(problem(
                    "Use percentages: light 55–125, contrast 70–150, sepia 0–90, text 90–160.",
                ));
                    }
                }
                if view == Sheet::Schedule {
                    rows.push(note("Local time · overnight schedules are supported."));
                    let hours = state.hours.unwrap_or([19, 7]);
                    rows.push(Row::Slider(Adjust::Start, hours[0].into()));
                    rows.push(Row::Slider(Adjust::End, hours[1].into()));
                    let rule = Rule::Hours(hours);
                    if rule.valid(tool, origin) {
                        rows.push(page("schedule", "Try this schedule", rule.operation()));
                        rows.push(save("save-schedule", "Save site schedule", origin, rule));
                    } else {
                        rows.push(problem("Choose different start and end times."));
                    }
                }
            }
        }
    }
    if home && tool == Tool::Panel && saved > 0 {
        rows.push(link("rules", format!("Saved here · {saved}"), Sheet::Saved));
    }
    if view == Sheet::Saved {
        for (i, g) in entry
            .grants
            .iter()
            .enumerate()
            .filter(|(_, g)| g.origin == origin)
        {
            rows.push(Row::Status(
                format!(
                    "{} · {}",
                    if g.enabled {
                        "Active here"
                    } else {
                        "Paused here"
                    },
                    g.rule.title()
                ),
                if g.enabled {
                    surface::Tone::Success
                } else {
                    surface::Tone::Neutral
                },
            ));
            if let Rule::Recipe(recipe) = &g.rule {
                rows.push(button(
                    format!("copy-{i}"),
                    "Copy JSON",
                    Action::Export(serde_json::to_string(recipe).unwrap_or_default()),
                ));
                rows.push(button(
                    format!("edit-{i}"),
                    "Edit this recipe",
                    Action::Draft(serde_json::to_string(recipe).unwrap_or_default()),
                ));
            }
            rows.push(button(
                format!("toggle-{i}"),
                if g.enabled {
                    "Pause on this site"
                } else {
                    "Resume on this site"
                },
                Action::Change(Edit::Toggle(i)),
            ));
            rows.push(button(
                format!("forget-{i}"),
                "Forget this rule",
                Action::Change(Edit::Remove(i)),
            ));
        }
    }
    if rows
        .iter()
        .any(|r| matches!(r, Row::Button(_, _, Action::Change(_))))
        && tool != Tool::Consent
        && !(home
            && matches!(
                tool,
                Tool::Playback | Tool::Recipes | Tool::Panel | Tool::Night | Tool::Segments
            ))
    {
        rows.insert(0, note(format!("Site settings · {origin}")));
    }
    rows
}
fn response(target: Target, answer: Result<Answer, String>) -> Message {
    c(gesture(&target, Gesture::Tool(Input::Result(answer))))
}
fn operation(
    owner: &str,
    origin: &str,
    url: &str,
    action: Option<Value>,
    age: Option<u64>,
    job: crate::native_jobs::Job,
) -> BrowserAction {
    match action {
        Some(op) => BrowserAction::Evaluate {
            source: tools::script(origin, Some(url), &[op]),
            world: enzui_webkit::page::ScriptWorld::Isolated(tools::world(owner)),
            job,
        },
        None => BrowserAction::ClearDataJob {
            data: enzui_webkit::page::WebsiteData::CACHE,
            since: age.map(std::time::Duration::from_secs),
            job,
        },
    }
}
impl State {
    pub(super) fn heading(&self) -> Option<&'static str> {
        if !self.pending && self.confirm && self.site_clear {
            Some("Clear site cache?")
        } else {
            (!self.pending && self.sheet != Sheet::Home).then(|| self.sheet.name())
        }
    }
    pub(super) fn escape_choice(&self) -> Option<&'static str> {
        if self.confirm && matches!(self.sheet, Sheet::Home | Sheet::Profile) {
            Some("cancel")
        } else if self.confirm && self.sheet == Sheet::Manual {
            Some("cancel-post")
        } else if self.sheet != Sheet::Home {
            Some("go-back")
        } else {
            None
        }
    }
    pub(super) fn has_menu(&self, tool: Tool) -> bool {
        self.sheet == Sheet::Home
            && !self.pending
            && !self.confirm
            && self.photo.is_none()
            && tool != Tool::Panel
    }
    pub(super) fn is_busy(&self) -> bool {
        self.pending
    }
    pub(super) fn cancel_review(&mut self) {
        self.confirm = false;
        self.site_clear = false;
        self.reload_site = false;
        self.age = None;
    }
    pub(in crate::browser::extensions_ui::popup) fn review_resource(
        &mut self,
        tool: Tool,
        value: String,
    ) {
        if tool == Tool::Archive {
            self.sheet = Sheet::LinkHistory;
            self.draft = value;
            return;
        }
        self.sheet = Sheet::Home;
        self.provider = None;
        self.items = vec![value];
        self.selected = Some(0);
        self.draft.clear();
    }
    fn complete(&mut self, tool: Tool, result: Result<Answer, String>) {
        self.pending = false;
        self.invalid = result.is_err();
        if self.invalid {
            self.preview_theme = None;
        }
        self.status = match result {
            Err(e) => e,
            Ok(Answer::Image(pic)) => {
                self.sheet = Sheet::Home;
                self.photo = Some(pic);
                self.draft.clear();
                self.saved_crop = false;
                "Local preview only. Nothing uploaded.".into()
            }
            Ok(Answer::SavedCrop) => {
                self.saved_crop = true;
                "Saved sanitized PNG.".to_owned()
            }
            Ok(Answer::Import(text)) => {
                self.sheet = Sheet::Editor;
                self.draft = text;
                "Review these display changes. No source code runs or gets saved.".into()
            }
            Ok(Answer::SiteClearedReload) => "Site cache cleared. Reloading…".into(),
            Ok(Answer::Cleared) => "Shared memory and disk cache cleared.".into(),
            Ok(Answer::Page(value)) => {
                if tool == Tool::Gain && value.get("appliedLevel").is_some() {
                    self.applied_level = value["appliedLevel"]
                        .as_u64()
                        .filter(|n| *n <= 600)
                        .map(|n| n as u16);
                    self.draft.clear();
                    if self.applied_level.is_some() || value["notice"] == "Page changes cleared." {
                        return self.status.clear();
                    }
                }
                if tool == Tool::Segments && value.get("duration").is_some() {
                    self.duration = value["duration"]
                        .as_f64()
                        .filter(|v| (1.0..=86400.).contains(v));
                }
                if tool == Tool::Media {
                    self.variants = None;
                    if let (Some(source), Some(labels)) =
                        (value["source"].as_str(), value["variants"].as_array())
                        && services::direct(source, false)
                        && source.to_ascii_lowercase().ends_with(".m3u8")
                        && (1..=12).contains(&labels.len())
                    {
                        let labels = labels
                            .iter()
                            .map(|value| {
                                let s = value.as_str()?;
                                (s.len() <= 40
                                    && s.ends_with(" kbps")
                                    && s.chars()
                                        .all(|c| c.is_ascii_digit() || "x ·kbps".contains(c)))
                                .then_some(s.to_owned())
                            })
                            .collect::<Option<Vec<_>>>();
                        if let Some(labels) = labels {
                            self.variants = Some((source.to_owned(), labels));
                            self.sheet = Sheet::Home;
                            self.items = vec![source.to_owned()];
                            self.selected = Some(0);
                        }
                    }
                }
                if matches!(tool, Tool::Media | Tool::Images) && value.get("urls").is_some() {
                    self.selected = None;
                    self.items = value["urls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|url| {
                            services::direct(url, tool == Tool::Media)
                                || (tool == Tool::Media
                                    && url.to_ascii_lowercase().ends_with(".m3u8")
                                    && services::direct(url, false))
                        })
                        .take(16)
                        .map(str::to_owned)
                        .collect();
                    if self.items.is_empty() {
                        self.status = if tool == Tool::Media {
                            "No direct files in the main page. For an embedded video, right-click it and choose Review media file."
                        } else {
                            "No public images in the main page. Try right-clicking the image itself."
                        }.into();
                        return;
                    }
                }
                value
                    .get("notice")
                    .and_then(Value::as_str)
                    .filter(|s| s.len() <= 256 && !s.chars().any(char::is_control))
                    .unwrap_or("No result. Reload the page and retry.")
                    .to_owned()
            }
        }
    }
}

impl App {
    pub(in crate::browser) fn extension_photo_chosen(
        &mut self,
        epoch: u64,
        paths: Vec<std::path::PathBuf>,
        save: bool,
    ) -> Task<Message> {
        let Some(target) = self.browser.extension_popup.selection.clone() else {
            return Task::none();
        };
        if target.epoch != epoch || !matches!(self.action_rows(&target), Some((_, Tool::Images, _)))
        {
            return Task::none();
        }
        let state = &mut self.browser.extension_popup.tool;
        if state.photo_chooser != Some(save) {
            return Task::none();
        }
        state.photo_chooser = None;
        if paths.len() != 1 {
            state.pending = false;
            state.status = "Selection cancelled.".into();
            return Task::none();
        }
        let snapshot = state.photo.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    if save {
                        snapshot
                            .ok_or_else(|| "Image review expired.".to_owned())?
                            .save(&paths[0])
                            .map(|()| Answer::SavedCrop)
                    } else {
                        photo::Photo::read(&paths[0]).map(Answer::Image)
                    }
                })
                .await
                .map_err(|_| "Local image review interrupted.".to_owned())?
            },
            move |r| response(target, r),
        )
    }
    pub(in crate::browser) fn recipe_file_chosen(
        &mut self,
        epoch: u64,
        paths: Vec<std::path::PathBuf>,
    ) -> Task<Message> {
        let Some(target) = self.browser.extension_popup.selection.clone() else {
            return Task::none();
        };
        if target.epoch != epoch || paths.len() != 1 || self.browser.extension_popup.tool.pending {
            return Task::none();
        }
        let Some((origin, Tool::Recipes, _)) = self.action_rows(&target) else {
            return Task::none();
        };
        self.browser.extension_popup.tool.pending = true;
        self.browser.extension_popup.tool.status = "Reviewing the selected file…".into();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || Recipe::import(&paths[0], &origin))
                    .await
                    .map_err(|_| "Recipe review was interrupted.".to_owned())?
                    .map(Answer::Import)
            },
            move |result| response(target, result),
        )
    }
    fn action_rows(&self, target: &Target) -> Option<(String, Tool, Vec<Row>)> {
        let entry = self.popup_entry(target)?;
        let tool = entry.manifest.toolbar_action?;
        let origin = self.popup_origin(target)?;
        if !entry.manifest.matches_site(&origin) {
            return None;
        }
        let state = &self.browser.extension_popup.tool;
        let mut populated;
        let state = if tool.youtube()
            && !state.pending
            && matches!(state.sheet, Sheet::Home | Sheet::Ranges | Sheet::More)
        {
            let video = &self.browser.video_tools;
            populated = state.clone();
            if let Some(v) = video.ranges(&target.owner, &target.url) {
                populated.segments = v.to_vec();
            }
            if populated.status.is_empty()
                && state.sheet == Sheet::Home
                && let Some(message) = video.status(&target.owner, &target.url)
            {
                populated.status = message.into();
            }
            &populated
        } else {
            state
        };
        let mut rows = controls(
            tool,
            entry,
            &origin,
            &target.url,
            state,
            self.browser.muted.contains(&target.tab),
        );
        if tool == Tool::Gain
            && state.sheet == Sheet::More
            && !self.browser.saved.tabs.iter().any(|t| {
                t.key != target.tab
                    && t.container.is_none()
                    && self.tab_sound(t.key).is_some()
                    && crate::extensions::web_origin(&t.url).is_some()
            })
        {
            rows.retain(|r| !matches!(r,Row::Button(id,_,_) if id=="go-mixer"));
        }
        if tool == Tool::Gain && !state.pending && state.sheet == Sheet::Mixer {
            let mut sounds = Vec::new();
            for tab in self
                .browser
                .saved
                .tabs
                .iter()
                .filter(|t| {
                    t.key != target.tab && t.container.is_none() && self.tab_sound(t.key).is_some()
                })
                .take(24)
            {
                let Some(host) = crate::extensions::web_origin(&tab.url) else {
                    continue;
                };
                let muted = self.browser.muted.contains(&tab.key);
                sounds.push(note(host));
                sounds.push(button(
                    format!("listen-{}", tab.key),
                    "Go to tab",
                    Action::Sound(tab.key, false),
                ));
                sounds.push(button(
                    format!("mute-{}", tab.key),
                    if muted {
                        "Unmute this tab"
                    } else {
                        "Mute this tab"
                    },
                    Action::Sound(tab.key, true),
                ));
            }
            if sounds.is_empty() {
                rows.push(note("No other regular tabs are playing audio."));
            } else {
                rows.push(section("Other tabs with sound"));
                rows.extend(sounds);
            }
        }
        if state.has_menu(tool) {
            rows.push(link("more", "More", Sheet::More));
        }
        Some((origin, tool, rows))
    }
    // One scoped read per explicit opening. No page polling, cache or
    // amplification. A navigation, close or slider move invalidates the reply.
    pub(super) fn read_volume(&mut self, target: Target) -> Task<Message> {
        let Some(entry) = self.popup_entry(&target) else {
            return Task::none();
        };
        if entry.manifest.toolbar_action != Some(Tool::Gain) {
            return Task::none();
        }
        let Some(site) = self.popup_origin(&target) else {
            return Task::none();
        };
        if !entry.manifest.matches_site(&site) {
            return Task::none();
        }
        self.browser.extension_popup.tool.level_read = true;
        let (job, rx) = crate::native_jobs::Job::new();
        self.submit_browser_action(operation(
            &target.owner,
            &site,
            &target.url,
            Some(json!({"op":"readLevel"})),
            None,
            job,
        ));
        Task::perform(crate::native_jobs::receive(rx), move |result| {
            let level = match result {
                Ok(crate::native_jobs::Payload::Json(value)) => value["level"]
                    .as_u64()
                    .filter(|v| *v <= 600)
                    .map(|v| v as u16),
                _ => None,
            };
            c(gesture(&target, Gesture::Tool(Input::ReadLevel(level))))
        })
    }

    pub(super) fn tool_view(
        &self,
        target: &Target,
    ) -> (Element<'_, Message>, Option<Element<'_, Message>>) {
        let menu = self.browser.extension_popup.tool.sheet == Sheet::More;
        let mut rows = column![].spacing(if menu { 2 } else { 6 });
        let Some((_, tool, items)) = self.action_rows(target) else {
            let hint = if self
                .popup_entry(target)
                .is_some_and(|e| e.manifest.toolbar_action.is_some_and(Tool::youtube))
            {
                "Open a YouTube video in a regular, verified tab."
            } else if self.popup_origin(target).is_some() {
                "See extension details for the sites this tool supports."
            } else {
                "Open a verified HTTPS page in a regular tab."
            };
            return (surface::muted(hint), None);
        };
        let mut tail = None;
        let grid = |id: &str| {
            if menu && id != "first" && id != "latest" {
                return None;
            }
            self::grid(id).map(|(name, n)| {
                let width = self.browser.viewport.width;
                (
                    name,
                    if n == 4 && width < 352. || n == 3 && width < 324. && name != "Preview" {
                        2
                    } else if width < 294. {
                        1
                    } else {
                        n
                    },
                )
            })
        };
        // Keep only a non-destructive, reviewed save reachable below a long
        // form. Purges, uploads and all consent actions stay with their review.
        let mut items = items
            .into_iter()
            .filter(|r| {
                !matches!(
                    r,
                    Row::Button(_, _, Action::Visit(Sheet::Home | Sheet::More))
                )
            })
            .filter(|r| {
                !(tool == Tool::Gain
                    && matches!(r,Row::Button(id,_,_) if matches!(id.as_str(),"mute"|"reset-gain")))
            })
            .peekable();
        while items.peek().is_some() {
            if let Some((group, cols)) = items.peek().and_then(|r| match r {
                Row::Button(id, _, _) => grid(id),
                _ => None,
            }) {
                let mut strip = iced::widget::row![].spacing(5);
                for _ in 0..cols {
                    if !matches!(items.peek(),Some(Row::Button(id,_,_)) if grid(id)==Some((group,cols)))
                    {
                        break;
                    }
                    if let Some(Row::Button(id, label, op)) = items.next() {
                        strip = strip.push(
                            enz_button(
                                label.clone(),
                                c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
                            )
                            .kind(if matches!(op,Action::Provider(k) if k==self.browser.extension_popup.tool.provider.unwrap_or("Lens")){
                                ButtonKind::Accent
                            } else if matches!(op, Action::Clear | Action::SiteCache(true) | Action::ClearSiteReload) {
                                ButtonKind::Destructive
                            } else if id == "cancel" || id == "go-editor" {
                                ButtonKind::Quiet
                            } else if id == "import" {
                                ButtonKind::Accent
                            } else if id == "accept" {
                                ButtonKind::DestructiveOutlined
                            } else {
                                ButtonKind::Secondary
                            })
                            .size(if group == "Search provider" {ButtonSize::Md} else {ButtonSize::Lg})
                            .aria_label(format!("{group} {label}"))
                            .width(Length::Fill)
                            .id(Id::from(format!("extension-action-{id}")))
                            .into_element(),
                        );
                    }
                }
                rows = rows.push(strip);
                continue;
            }
            let Some(item) = items.next() else { break };
            rows = match item {
                Row::Spotlight(symbol, value, caption) => {
                    rows.push(deck::spotlight(symbol, value, caption))
                }
                Row::Knob(i, label, v) => rows.push(deck::knob(target, i, label, v)),
                Row::Swatches(selected) => rows.push(deck::swatches(target, selected)),
                Row::Scope(host, badge) => rows.push(visual::detail("globe", host, badge, false)),
                Row::Metadata(icon, title, value, danger) => {
                    rows.push(visual::detail(icon, title, value, danger))
                }
                Row::Resource(s, media) => rows.push(visual::resource(s, media)),
                Row::Timeline(segments, modes, auto) => {
                    rows.push(visual::segments(segments, modes, auto))
                }
                Row::Slider(Adjust::Year, n) => rows.push(visual::year(target, n)),
                Row::Divider => rows.push(iced::widget::rule::horizontal(1)),
                Row::Section(s) => rows.push(surface::section(s)),
                Row::Status(s, tone) => rows.push(surface::note(s, tone)),
                Row::Slider(Adjust::Volume, n) => {
                    let state = &self.browser.extension_popup.tool;
                    rows.push(deck::volume(
                        target,
                        n,
                        self.browser.muted.contains(&target.tab),
                        !state.draft.is_empty(),
                        state.pending,
                    ))
                }
                Row::Slider(key, n) => rows.push(key.view(target, n)),
                Row::Note(s) => rows.push(surface::muted(s)),
                Row::Preview(handle) => rows.push(
                    iced::widget::image(handle)
                        .width(iced::Length::Fill)
                        .height(148)
                        .content_fit(iced::ContentFit::Contain),
                ),
                Row::Field(hint) => {
                    let target = target.clone();
                    rows.push(field(
                        hint,
                        &self.browser.extension_popup.tool.draft,
                        move |s| c(gesture(&target, Gesture::Tool(Input::Edit(s)))),
                        "extension-input",
                    ))
                }
                Row::Button(id, label, action) if menu && !matches!(action, Action::Visit(_)) => {
                    let icon = match &action {
                        Action::PhotoPicker(_) => "folder-open",
                        Action::Reload => "refresh-cw",
                        Action::Open(_) => "external-link",
                        Action::SiteCache(_) => "database",
                        Action::Export(_) => "copy",
                        Action::Draft(_) => "calendar",
                        Action::Choices => "files",
                        Action::Review(_) | Action::Page(_)
                            if id == "inspect-banner" || id == "review" =>
                        {
                            "eye"
                        }
                        Action::Page(_) if matches!(id.as_str(), "reset" | "off") => "rotate-ccw",
                        _ => "pause",
                    };
                    rows.push(
                        enzui_widgets::menu_row::enz_menu_row(
                            label,
                            c(gesture(target, Gesture::Tool(Input::Choose(id.clone())))),
                        )
                        .icon(icon)
                        .mnemonic(false)
                        .id(Id::from(format!("extension-action-{id}")))
                        .into_element(),
                    )
                }
                Row::Button(id, label, action)
                    if self.browser.viewport.height >= 240.
                        && matches!(
                            id.as_str(),
                            "save-modes" | "save-schedule" | "save-tone" | "install" | "panel-save"
                        ) =>
                {
                    tail = Some(visual_action(target, tool, id, label, action));
                    rows
                }
                Row::Button(id, label, action) => {
                    rows.push(visual_action(target, tool, id, label, action))
                }
            };
        }
        if menu
            && !self.browser.extension_popup.tool.pending
            && let Some(entry) = self.popup_entry(target)
        {
            rows = rows
                .push(settings_divider())
                .push(surface::manage(target, entry.pinned));
        }
        (rows.into(), tail)
    }

    pub(super) fn handle_tool(&mut self, target: Target, input: Input) -> Task<Message> {
        let Some((origin, tool, items)) = self.action_rows(&target) else {
            return Task::none();
        };
        let panel = if tool == Tool::Panel {
            self.popup_entry(&target)
                .map(|e| panel_values(e, &origin, &self.browser.extension_popup.tool))
        } else {
            None
        };
        let state = &mut self.browser.extension_popup.tool;
        let key = match input {
            Input::ReadLevel(level) => {
                if tool == Tool::Gain
                    && state.level_read
                    && !state.pending
                    && state.sheet == Sheet::Home
                    && state.draft.is_empty()
                {
                    state.applied_level = level.filter(|v| *v <= 600);
                }
                state.level_read = false;
                return Task::none();
            }
            Input::Set(index, n) => {
                if let Some(mut settings) = panel
                    && items
                        .iter()
                        .any(|r| matches!(r,Row::Knob(i,_,_) if *i==index))
                    && let Some(v) = settings.get_mut(index)
                    && v.binding.effect.accepts(n)
                {
                    v.value = n;
                    state.values = Some(settings);
                    state.status.clear();
                }
                return Task::none();
            }
            Input::Result(result) => {
                if state.pending {
                    let reload =
                        tool == Tool::Cache && matches!(result, Ok(Answer::SiteClearedReload));
                    state.complete(tool, result);
                    if reload {
                        return self.action_command(ActionCommand::HardReload);
                    }
                }
                return Task::none();
            }
            Input::Adjust(key, n) => {
                let (_, _, min, max, step) = key.spec();
                if state.pending
                    || !(min..=max).contains(&n)
                    || (n - min) % step != 0
                    || !items
                        .iter()
                        .any(|r| matches!(r,Row::Slider(k,_) if *k==key))
                {
                    return Task::none();
                }
                state.confirm = false;
                state.invalid = false;
                state.status.clear();
                match key {
                    Adjust::Year => state.year = Some(n),
                    Adjust::ReadingSize => state.reading_size = Some(n as u8),
                    Adjust::Volume => {
                        state.level_read = false;
                        state.draft = n.to_string();
                    }
                    Adjust::Start | Adjust::End => {
                        state.hours.get_or_insert([19, 7])[usize::from(key == Adjust::End)] =
                            n as u8;
                    }
                    Adjust::Light | Adjust::Contrast | Adjust::Warmth | Adjust::Font => {
                        let mut tone = tone_values(&state.draft)
                            .filter(|v| Rule::Tone(*v).valid(tool, &origin))
                            .unwrap_or([90, 110, 10, 115]);
                        let index = match key {
                            Adjust::Light => 0,
                            Adjust::Contrast => 1,
                            Adjust::Warmth => 2,
                            _ => 3,
                        };
                        tone[index] = n as u8;
                        state.draft = tone.map(|v| v.to_string()).join(", ");
                    }
                }
                return Task::none();
            }
            Input::Edit(draft) => {
                if !state.pending
                    && items.iter().any(|r| matches!(r, Row::Field(_)))
                    && draft.len() <= 4096
                    && matches!(
                        tool,
                        Tool::Segments
                            | Tool::Recipes
                            | Tool::Archive
                            | Tool::Images
                            | Tool::Night
                            | Tool::Gain
                            | Tool::Cache
                    )
                {
                    state.confirm = false;
                    state.invalid = false;
                    state.draft = draft;
                    state.status.clear();
                }
                return Task::none();
            }
            // Ordinary volume is applied on release, never above 100%. A
            // boost always needs the separate visible confirmation and warning.
            Input::ReleaseLevel
                if tool == Tool::Gain
                    && state.sheet == Sheet::Home
                    && !state.pending
                    && state.draft.parse::<u16>().is_ok_and(|n| n <= 100) =>
            {
                "exact-level".into()
            }
            Input::ReleaseLevel => return Task::none(),
            Input::Choose(key) => key,
        };
        // Recreate available choices at click time, including the second
        // confirmation for cache eviction and public archiving.
        let Some(action) = items.into_iter().find_map(|r| match r {
            Row::Button(id, _, op) if id == key => Some(op),
            _ => None,
        }) else {
            return Task::none();
        };
        if let Action::ReloadChoice(current) = action {
            state.reload_site = !current;
            return Task::none();
        }
        state.level_read = false;
        state.reload_site = false;
        state.confirm = false;
        state.site_clear = false;
        state.invalid = false;
        state.status.clear();
        match action {
            Action::Visit(next) => {
                let old = state.sheet;
                state.sheet = next;
                state.age = None;
                return surface::start(if next == Sheet::Home && old == Sheet::More {
                    "extension-action-go-more"
                } else if next == Sheet::Home {
                    "extension-back"
                } else {
                    "extension-action-go-back"
                });
            }
            Action::Select(index, n) => {
                if let Some(mut settings) = panel
                    && let Some(v) = settings.get_mut(index)
                    && v.binding.effect.scale().is_none()
                    && v.binding.effect.accepts(n)
                {
                    v.value = n;
                    state.values = Some(settings);
                }
            }
            Action::Provider(engine) => state.provider = Some(engine),
            Action::Choices => {
                state.sheet = Sheet::Home;
                state.provider = None;
                state.selected = None;
                state.variants = None;
                state.draft.clear();
            }
            Action::Modes(modes) => state.modes = Some(modes),
            Action::ReloadChoice(_) => unreachable!(),
            Action::NextCategory => {
                state.category = (state.category + 1) % services::CATEGORIES.len();
            }
            Action::Cancel => {
                if tool == Tool::Cache {
                    state.age = None;
                    return surface::start(if state.sheet == Sheet::Home {
                        "extension-action-site"
                    } else {
                        "extension-action-go-back"
                    });
                }
            }
            Action::Publish(item) => {
                "Submitting to SponsorBlock…".clone_into(&mut state.status);
                state.pending = true;
                state.duration = None;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || item.send())
                            .await
                            .map_err(|_| {
                                "Submission interrupted. Check before retrying.".to_owned()
                            })?
                            .map(|s| Answer::Page(json!({"notice":s})))
                    },
                    move |r| response(target, r),
                );
            }
            Action::SiteConfirm => {
                state.site_clear = true;
                state.confirm = true;
                state.age = None;
                return surface::start("extension-action-cancel");
            }
            operation @ (Action::SiteCache(_) | Action::ClearSiteReload) => {
                let reload = matches!(operation, Action::ClearSiteReload);
                let clear = !matches!(operation, Action::SiteCache(false));
                state.status = if clear {
                    "Clearing this site’s cache…"
                } else {
                    "Checking cache…"
                }
                .into();
                state.pending = true;
                let (job, rx) = crate::native_jobs::Job::new();
                self.submit_browser_action(BrowserAction::ExtensionCache { origin, clear, job });
                return Task::perform(crate::native_jobs::receive(rx), move |result| {
                    response(
                        target.clone(),
                        match result {
                            Ok(crate::native_jobs::Payload::Json(_)) if reload => {
                                Ok(Answer::SiteClearedReload)
                            }
                            Ok(crate::native_jobs::Payload::Json(value)) => Ok(Answer::Page(value)),
                            _ => Err(
                                "Cache operation not completed. No broader scope was requested."
                                    .into(),
                            ),
                        },
                    )
                });
            }
            Action::Sound(key, mute) => {
                if let Some(index) = self
                    .browser
                    .saved
                    .tabs
                    .iter()
                    .position(|t| t.key == key && t.container.is_none())
                {
                    if mute {
                        return self.action_command(ActionCommand::Mute(index));
                    }
                    self.browser.panel = Panel::None;
                    self.browser.extension_popup.reset();
                    self.select_tab(index);
                }
            }
            Action::Error(e) => state.status = e,
            Action::Draft(s) => {
                state.draft = s;
                if tool == Tool::Archive && matches!(state.sheet, Sheet::Home | Sheet::More) {
                    state.sheet = Sheet::ChooseDate;
                    return focus("extension-action-go-back");
                }
                if tool == Tool::Recipes && state.sheet != Sheet::Editor {
                    state.sheet = Sheet::Editor;
                    return focus("extension-action-go-back");
                }
            }
            Action::PhotoPicker(save) => {
                use enzui_core::portal::{backend::PortalOperation, chooser::ChooserOptions};
                let (tag, op, options) = if save {
                    (
                        CROP_TAG,
                        PortalOperation::SaveFile,
                        ChooserOptions::new()
                            .title("Save sanitized image")
                            .current_name("image-search.png"),
                    )
                } else {
                    (
                        PHOTO_TAG,
                        PortalOperation::OpenFile,
                        ChooserOptions::new().title("Review a PNG or JPEG locally"),
                    )
                };
                if self
                    .browser
                    .chooser
                    .start(
                        (tag, enzui_webkit::page::PageRequestId::new(target.epoch)),
                        op,
                        options,
                    )
                    .is_ok()
                {
                    state.pending = true;
                    state.photo_chooser = Some(save);
                    state.status = "Waiting for your file choice…".into();
                } else {
                    state.status = "Cannot open file chooser.".into();
                }
            }
            Action::DiscardImage => {
                state.photo = None;
                state.saved_crop = false;
                state.draft.clear();
            }
            Action::Crop(_) | Action::Square => {
                let Some(pic) = state.photo.clone() else {
                    return Task::none();
                };
                state.pending = true;
                state.status = "Preparing a local preview…".into();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            if let Action::Crop(region) = action {
                                pic.crop(region)
                            } else {
                                pic.square()
                            }
                        })
                        .await
                        .map_err(|_| "Crop interrupted.".to_owned())?
                        .map(Answer::Image)
                    },
                    move |r| response(target, r),
                );
            }
            Action::Import => {
                if self
                    .browser
                    .chooser
                    .start(
                        (
                            RECIPE_TAG,
                            enzui_webkit::page::PageRequestId::new(target.epoch),
                        ),
                        enzui_core::portal::backend::PortalOperation::OpenFile,
                        enzui_core::portal::chooser::ChooserOptions::new()
                            .title("Review a local recipe or style-only .user.js"),
                    )
                    .is_err()
                {
                    state.status = "Cannot open file chooser.".into();
                }
            }
            Action::Export(text) => return self.browser_command(Command::CopyText(text)),
            Action::Choose(index) => {
                state.provider = None;
                state.selected = Some(index);
            }
            Action::Review(url) => state.review_resource(Tool::Images, url),
            Action::Age(seconds) => {
                state.age = Some(seconds);
                state.confirm = true;
                return surface::start("extension-action-cancel");
            }
            Action::Confirm => {
                state.confirm = true;
                state.age = None;
                if tool == Tool::Cache {
                    return surface::start("extension-action-cancel");
                }
            }
            Action::Change(edit) => {
                match self
                    .browser
                    .saved
                    .extensions
                    .edit(&target.revision, &target.owner, edit)
                {
                    Ok(()) => {
                        self.browser.extension_popup.reset();
                        // Only the initiating window may reopen the tool after synchronization.
                        if tool != Tool::Panel {
                            self.browser.extension_popup.reopen =
                                Some(self.popup_target(&target.owner));
                        }
                        self.browser.save();
                        self.browser.toasts.done(if tool.youtube() {
                            "Video settings saved for this site."
                        } else {
                            "Site rules updated. Reload this page to apply."
                        });
                    }
                    Err(error) => state.status = error,
                }
            }
            Action::ToggleMute => {
                return self.action_command(ActionCommand::Mute(self.browser.saved.active));
            }
            Action::Reload => return self.action_command(ActionCommand::HardReload),
            Action::Open(url) => {
                self.browser.extension_popup.reset();
                self.browser.panel = Panel::None;
                self.new_tab(url);
            }
            Action::Download(url) => return self.action_command(ActionCommand::Save(url)),
            Action::Clear | Action::Page(_) => {
                let op = if let Action::Page(op) = action {
                    Some(op)
                } else {
                    None
                };
                if tool == Tool::Night {
                    state.preview_theme = op
                        .as_ref()
                        .and_then(|op| op["mode"].as_str())
                        .map(|name| {
                            if let Some(size) = op
                                .as_ref()
                                .and_then(|v| v["size"].as_u64())
                                .and_then(|n| u8::try_from(n).ok())
                            {
                                Rule::Reading(name.into(), size)
                            } else {
                                Rule::Night(name.into())
                            }
                        })
                        .filter(|r| r.valid(tool, &origin));
                }
                let clear = op.is_none();
                let (job, rx) = crate::native_jobs::Job::new();
                state.pending = true;
                state.status = "Working…".into();
                let age = state.age;
                self.submit_browser_action(operation(
                    &target.owner,
                    &origin,
                    &target.url,
                    op,
                    age,
                    job,
                ));
                return Task::perform(crate::native_jobs::receive(rx), move |result| {
                    let answer = match result {
                        Ok(_) if clear => Ok(Answer::Cleared),
                        Ok(crate::native_jobs::Payload::Json(value)) => Ok(Answer::Page(value)),
                        _ => {
                            Err("The tab could not complete this action. Reload and retry.".into())
                        }
                    };
                    response(target, answer)
                });
            }
        }
        Task::none()
    }
}
