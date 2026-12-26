//! Fixed, browser-implemented tool capabilities. No file contains executable
//! code, URLs to fetch on startup, or pre-approved persistent site grants.
use super::*;
#[path = "recipe_file.rs"]
mod recipe_file;
use serde_json::{Value, json};

#[cfg(test)]
pub(crate) const DEV_FIXTURES: [&[u8]; 10] = [
    include_bytes!("../../dev-extensions/packages/youtube-tools.enzim.json"),
    include_bytes!("../../dev-extensions/packages/segment-skip.enzim.json"),
    include_bytes!("../../dev-extensions/packages/image-lookup.enzim.json"),
    include_bytes!("../../dev-extensions/packages/banner-choices.enzim.json"),
    include_bytes!("../../dev-extensions/packages/tab-gain.enzim.json"),
    include_bytes!("../../dev-extensions/packages/archive-lens.enzim.json"),
    include_bytes!("../../dev-extensions/packages/cache-sweep.enzim.json"),
    include_bytes!("../../dev-extensions/packages/page-recipes.enzim.json"),
    include_bytes!("../../dev-extensions/packages/media-saver.enzim.json"),
    include_bytes!("../../dev-extensions/packages/night-palette.enzim.json"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Tool {
    Playback,
    Segments,
    Images,
    Consent,
    Gain,
    Archive,
    Cache,
    Recipes,
    Media,
    Night,
    Panel,
}

impl Tool {
    // Strip queries and fragments before a link enters an archive command.
    pub(crate) fn context_resource(self, value: &str) -> Option<String> {
        match self {
            Self::Archive if value.len() <= 8192 => services::public_page(value),
            Self::Media if services::direct(value, true) => Some(value.into()),
            Self::Images if services::direct(value, false) => Some(value.into()),
            _ => None,
        }
    }
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Playback => {
                "Add controls to the player. Turning on estimates for a site sends each video's ID to Return YouTube Dislike."
            }
            Self::Segments => {
                "Show Skip or auto-skip. Turning on SponsorBlock for a site sends a video hash prefix on each video. Reviewed public submissions use a profile contributor ID."
            }
            Self::Images => {
                "Review public URLs or crop a local photo. Save sanitized pixels, then select that file on a chosen provider."
            }
            Self::Consent => {
                "Act on recognized cookie banners only when you choose. Optional automatic action on one site."
            }
            Self::Panel => {
                "Adjust package-defined display controls. Preview first, then optionally save for this exact site. No scripts from the author or network access."
            }
            Self::Gain => "Adjust media in this document with optional Web Audio amplification.",
            Self::Archive => {
                "Send the address without query or fragment to a chosen archive on request."
            }
            Self::Cache => {
                "Clear memory and disk cache in the shared profile only after confirmation, or bypass cache on reload."
            }
            Self::Recipes => {
                "Import local, declarative display rules for one approved site. No JavaScript or network."
            }
            Self::Media => {
                "Review authorized direct files. Optional local VOD assembly and WAV conversion request public same-origin media without credentials."
            }
            Self::Night => {
                "Adjust pages with dark styles and filters. Optional automatic theme on one site."
            }
        }
    }
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Playback => "play",
            Self::Segments => "skip-forward",
            Self::Images => "image",
            Self::Consent => "shield-check",
            Self::Gain => "volume-2",
            Self::Archive => "history",
            Self::Cache => "eraser",
            Self::Recipes => "code",
            Self::Media => "download",
            Self::Night => "moon",
            Self::Panel => "sliders-horizontal",
        }
    }
    pub(crate) fn youtube(self) -> bool {
        matches!(self, Self::Playback | Self::Segments)
    }
    fn validate(self, m: &Manifest) -> bool {
        if !m.permissions.contains(&Permission::ToolbarAction)
            || m.permissions
                .iter()
                .any(|p| !matches!(p, Permission::ToolbarAction | Permission::ContextMenus))
            || !m.page.is_empty()
            || !m.block.is_empty()
            || m.password_picker
        {
            return false;
        }
        if self.youtube() {
            !m.host_permissions.is_empty()
                && m.host_permissions.iter().all(|pattern| {
                    matches!(
                        match_host(pattern),
                        Some("youtube.com" | "www.youtube.com" | "m.youtube.com")
                    )
                })
        } else {
            // A restricted origin list describes the *active document*, not endpoints.
            // Profile cache and the tab mixer can affect more than that document.
            !matches!(self, Self::Gain | Self::Cache) || m.host_permissions.is_empty()
        }
    }
}
impl Manifest {
    pub(super) fn validate_action(&self) -> Result<(), String> {
        if self.toolbar_action.map_or_else(
            || self.permissions.contains(&Permission::ToolbarAction),
            |tool| !tool.validate(self),
        ) {
            Err("Toolbar tools require toolbarAction and their site scope. Only contextMenus may be added.".into())
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recipe {
    pub(crate) name: String,
    #[serde(rename = "match")]
    pub(crate) pattern: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) include: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) idle: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) early: bool,
    pub(crate) steps: Vec<Step>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Step {
    Hide(String),
    Highlight(String),
    Widen(String),
    Enlarge(String),
    Wrap(String),
    Center(String),
    Space(String),
    Underline(String),
    Mono(String),
    Bold(String),
    Italic(String),
    Justify(String),
    Expand(String),
    Normal(String),
}
impl Step {
    pub(super) fn valid_target(s: &str) -> bool {
        if matches!(
            s,
            "main"
                | "article"
                | "aside"
                | "pre"
                | "code"
                | "p"
                | "nav"
                | "footer"
                | "header"
                | "blockquote"
                | "figure"
                | "section"
                | "h1"
                | "h2"
                | "h3"
        ) {
            return true;
        }
        (2..=64).contains(&s.len())
            && s.starts_with(['.', '#'])
            && s.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic)
            && s.get(1..).is_some_and(|s| {
                s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preset {
    pub(crate) name: String,
    pub(crate) steps: Vec<Step>,
}
impl Preset {
    pub(crate) fn recipe(&self, origin: &str) -> Recipe {
        Recipe {
            name: self.name.clone(),
            pattern: format!("{origin}/*"),
            exclude: Vec::new(),
            include: Vec::new(),
            early: false,
            idle: false,
            steps: self.steps.clone(),
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.recipe("https://example.test")
            .valid("https://example.test")
    }
}
impl Recipe {
    pub(crate) fn parse(text: &str, origin: &str) -> Result<Self, String> {
        let recipe: Self = serde_json::from_str(text).map_err(
            |_| "Use a local recipe with name, match and steps. JavaScript is not supported.",
        )?;
        if !recipe.valid(origin) {
            return Err(
                "Use this exact site and 1–12 simple tag, .class or #id display rules.".into(),
            );
        }
        Ok(recipe)
    }
    fn valid(&self, origin: &str) -> bool {
        let scope = |s: &str| {
            s.strip_prefix(origin).is_some_and(|path| {
                let path = path.strip_suffix('*').unwrap_or(path);
                path.starts_with('/')
                    && path.len() <= 160
                    && !path.contains("//")
                    && path
                        .split('/')
                        .all(|segment| !matches!(segment, "." | ".."))
                    && path
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b))
            })
        };
        if !scope(&self.pattern)
            || (self.early && self.idle)
            || self.include.len() > 7
            || self
                .include
                .iter()
                .enumerate()
                .any(|(i, p)| !scope(p) || p == &self.pattern || self.include[..i].contains(p))
            || self.exclude.len() > 8
            || !self.exclude.iter().all(|s| scope(s))
            || !(1..=40).contains(&self.name.len())
            || self.name.trim() != self.name
            || !self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" ._-".contains(&c))
            || !(1..=12).contains(&self.steps.len())
        {
            return false;
        }
        self.steps.iter().all(|step| {
            let (Step::Hide(s)
            | Step::Highlight(s)
            | Step::Widen(s)
            | Step::Enlarge(s)
            | Step::Wrap(s)
            | Step::Center(s)
            | Step::Space(s)
            | Step::Underline(s)
            | Step::Bold(s)
            | Step::Italic(s)
            | Step::Justify(s)
            | Step::Expand(s)
            | Step::Normal(s)
            | Step::Mono(s)) = step;
            Step::valid_target(s)
        })
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Rule {
    Inline(Inline),
    Panel(Vec<panel::Setting>),
    Night(String),
    Reading(String, u8),
    Level(u8),
    Categories([u8; 7]),
    Tone([u8; 4]),
    Hours([u8; 2]),
    Consent(String),
    Playback(String),
    Recipe(Recipe),
}
// Only the user's browser can save one of these per-site decisions.
// They are never inferred from old category settings or package data.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Inline {
    Player,
    Dislikes,
    Ask,
    Auto,
}
impl Rule {
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Inline(what) => match what {
                Inline::Player => "Player tools · local",
                Inline::Dislikes => "Return YouTube Dislike · video ID lookup",
                Inline::Ask => "SponsorBlock · hash lookup, show Skip",
                Inline::Auto => "SponsorBlock · hash lookup, auto-skip",
            }
            .into(),
            Self::Panel(values) => format!("{} display controls", values.len()),
            Self::Recipe(r) => r.name.clone(),
            Self::Categories(_) => "Segment categories".to_owned(),
            Self::Level(n) => format!("Volume · {n}%"),
            Self::Hours([start, end]) => format!("Dark · {start:02}:00–{end:02}:00"),
            Self::Tone([b, c, s, f]) => {
                format!("Custom · {b}% light, {c}% contrast, {s}% sepia, {f}% text")
            }
            Self::Reading(name, n) => format!("{name} · {n}% text"),
            Self::Playback(name) | Self::Night(name) | Self::Consent(name) => name.clone(),
        }
    }
    pub(crate) fn valid(&self, tool: Tool, origin: &str) -> bool {
        match (self, tool) {
            (Self::Inline(Inline::Player | Inline::Dislikes), Tool::Playback)
            | (Self::Inline(Inline::Ask | Inline::Auto), Tool::Segments) => matches!(
                origin,
                "https://www.youtube.com" | "https://youtube.com" | "https://m.youtube.com"
            ),
            (Self::Panel(values), Tool::Panel) => {
                (1..=6).contains(&values.len()) && values.iter().all(panel::Setting::valid)
            }
            (Self::Hours([start, end]), Tool::Night) => *start < 24 && *end < 24 && start != end,
            (Self::Tone([brightness, contrast, sepia, text]), Tool::Night) => {
                (55..=125).contains(brightness)
                    && (70..=150).contains(contrast)
                    && *sepia <= 90
                    && (90..=160).contains(text)
            }
            (Self::Categories(modes), Tool::Segments) => modes.iter().all(|v| *v <= 3),
            (Self::Level(n), Tool::Gain) => *n <= 100,
            (Self::Consent(x), Tool::Consent) => matches!(x.as_str(), "accept" | "reject"),
            (Self::Reading(mode, size), Tool::Night) => {
                matches!(mode.as_str(), "ink" | "warm" | "paper")
                    && (80..=140).contains(size)
                    && size % 5 == 0
            }
            (Self::Night(x), Tool::Night) => matches!(
                x.as_str(),
                "ink"
                    | "warm"
                    | "gray"
                    | "paper"
                    | "dim"
                    | "contrast"
                    | "invert"
                    | "system"
                    | "dynamic"
                    | "auto"
                    | "evening"
                    | "late"
            ),
            (Self::Playback(x), Tool::Playback) => {
                x.strip_prefix("speed")
                    .and_then(|s| s.parse::<u16>().ok())
                    .is_some_and(|n| {
                        (25..=400).contains(&n) && n % 5 == 0 && format!("speed{n}") == *x
                    })
                    || matches!(
                        x.as_str(),
                        "focus"
                            | "theater"
                            | "keys"
                            | "shorts"
                            | "comments"
                            | "related"
                            | "readable"
                            | "progress"
                            | "speedButton"
                            | "annotations"
                    )
            }
            (Self::Recipe(r), Tool::Recipes) => r.valid(origin),
            _ => false,
        }
    }
    fn same_slot(&self, other: &Rule) -> bool {
        match (self, other) {
            (Self::Inline(a), Self::Inline(b)) => {
                a == b
                    || (matches!(a, Inline::Ask | Inline::Auto)
                        && matches!(b, Inline::Ask | Inline::Auto))
            }
            (Self::Inline(_), _) | (_, Self::Inline(_)) => false,
            (Self::Recipe(a), Self::Recipe(b)) => a.name == b.name,
            (Self::Playback(a), Self::Playback(b)) => {
                (a.starts_with("speed") && b.starts_with("speed")) || a == b
            }
            _ => true,
        }
    }
    pub(crate) fn operation(&self) -> Value {
        match self {
            Self::Panel(values) => json!({"op":"panel","settings":values}),
            Self::Hours(hours) => json!({"op":"night","mode":"schedule","hours":hours}),
            Self::Tone(tone) => json!({"op":"night","mode":"custom","tone":tone}),
            Self::Categories(_) | Self::Inline(_) => Value::Null,
            Self::Level(level) => json!({"op":"level","percent":level}),
            Self::Reading(mode, size) => json!({"op":"night","mode":mode,"size":size}),
            Self::Night(mode) => json!({"op":"night","mode":mode}),
            Self::Consent(mode) => json!({"op":"consent","mode":mode}),
            Self::Playback(mode) => json!({"op":"playback","mode":mode}),
            Self::Recipe(rule) => json!({"op":"recipe","recipe":rule}),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Grant {
    pub(crate) origin: String,
    pub(crate) enabled: bool,
    pub(crate) rule: Rule,
}
#[derive(Clone, Debug)]
pub(crate) enum Edit {
    Save(Grant),
    Toggle(usize),
    Remove(usize),
}
impl Entry {
    pub(super) fn validate_grants(&self) -> Result<(), String> {
        if !self.enabled && self.grants.iter().any(|g| g.enabled) {
            return Err("Disabled extensions cannot authorize site rules.".into());
        }
        if self.grants.len() > 16 {
            return Err("Remove a site rule first. Each extension allows 16 saved rules.".into());
        }
        for (i, g) in self.grants.iter().enumerate() {
            if web_origin(&g.origin).as_ref() != Some(&g.origin)
                || !self.manifest.matches_site(&g.origin)
                || matches!(&g.rule, Rule::Panel(values) if !self.manifest.accepts_settings(values))
                || !self
                    .manifest
                    .toolbar_action
                    .is_some_and(|t| g.rule.valid(t, &g.origin))
                || self.grants[..i]
                    .iter()
                    .any(|old| g.origin == old.origin && g.rule.same_slot(&old.rule))
            {
                return Err("Invalid or conflicting site rule.".into());
            }
        }
        Ok(())
    }
}
impl Registry {
    /// Saves "show segments" on every approved video host of a segment tool,
    /// after the user agreed to the lookups in the install review.
    pub(crate) fn grant_lookups(&mut self, id: &str) -> Result<(), String> {
        let mut entries = self.entries.as_ref().clone();
        let entry = entries
            .iter_mut()
            .find(|e| e.manifest.id == id && e.enabled)
            .ok_or("Extension no longer installed.")?;
        if entry.manifest.toolbar_action != Some(Tool::Segments) {
            return Ok(());
        }
        let rule = Rule::Inline(Inline::Ask);
        let origins: Vec<String> = entry
            .manifest
            .host_permissions
            .iter()
            .filter_map(|pattern| match_host(pattern))
            .map(|host| format!("https://{host}"))
            .filter(|origin| rule.valid(Tool::Segments, origin))
            .collect();
        for origin in origins {
            if !entry
                .grants
                .iter()
                .any(|g| g.origin == origin && g.rule.same_slot(&rule))
            {
                entry.grants.push(Grant {
                    origin,
                    enabled: true,
                    rule: rule.clone(),
                });
            }
        }
        entry.validate_grants()?;
        *self = Self::validated(entries)?;
        Ok(())
    }
    pub(crate) fn edit(&mut self, revision: &str, id: &str, edit: Edit) -> Result<(), String> {
        if revision != self.revision() {
            return Err("The extension changed. Try again.".into());
        }
        let mut entries = self.entries.as_ref().clone();
        let entry = entries
            .iter_mut()
            .find(|e| e.manifest.id == id)
            .ok_or("Extension no longer installed.")?;
        let grants = &mut entry.grants;
        match edit {
            Edit::Save(g) if entry.enabled => {
                grants.retain(|old| old.origin != g.origin || !old.rule.same_slot(&g.rule));
                grants.push(g);
            }
            Edit::Toggle(i) if entry.enabled && i < grants.len() => {
                grants[i].enabled = !grants[i].enabled;
            }
            Edit::Remove(i) if i < grants.len() => {
                grants.remove(i);
            }
            _ => return Err("Site rule unavailable.".into()),
        }
        // Only this owner's grants are mutable here. Validate the complete
        // changed set before changing the registry, even for toggles.
        entry.validate_grants()?;
        let plan = self.plan.with_site_edit(&entries, id);
        *self = Self::snapshot(entries, Arc::new(plan))?;
        Ok(())
    }
}
pub(crate) fn world(owner: &str) -> String {
    format!("enzim-toolbar-{owner}")
}
// Only serialized, validated data crosses into the isolated top-frame world.
// Gestures require the exact URL. Saved rules check the origin in both WebKit and script.
pub(crate) fn script(origin: &str, href: Option<&str>, operations: &[Value]) -> String {
    // Only browser-owned, operation-specific sections enter a page world.
    // Index their offsets once. No user data, URLs or package state are cached.
    struct Sections {
        header: &'static str,
        chunks: Vec<(&'static str, u64)>,
        names: std::collections::BTreeMap<&'static str, u64>,
    }
    static SECTIONS: std::sync::LazyLock<Sections> = std::sync::LazyLock::new(|| {
        let mut parts = include_str!("action.js").split("\n    // @for ");
        let header = parts.next().expect("embedded action script");
        let mut names = std::collections::BTreeMap::new();
        let chunks = parts
            .map(|part| {
                let (labels, code) = part.split_once('\n').expect("action section labels");
                let mask = labels
                    .split_whitespace()
                    .map(|name| {
                        let bit = 1u64
                            .checked_shl(names.len() as u32)
                            .expect("too many static action types");
                        *names.entry(name).or_insert(bit)
                    })
                    .fold(0, |a, b| a | b);
                (code, mask)
            })
            .collect();
        Sections {
            header,
            chunks,
            names,
        }
    });
    let sections = &*SECTIONS;
    let mut mask = sections.names["*"];
    for op in operations {
        if let Some(name) = op["op"].as_str() {
            mask |= sections.names.get(name).copied().unwrap_or_default();
            if name == "consent" && href.is_some() {
                mask |= sections.names["consent.once"];
            }
        }
    }
    let bytes = sections
        .chunks
        .iter()
        .filter(|(_, bits)| bits & mask != 0)
        .map(|(code, _)| code.len() + 1)
        .sum::<usize>();
    let reserve = origin.len() + href.map_or(0, str::len) + operations.len() * 96;
    let mut source = String::with_capacity(bytes + sections.header.len() + reserve + 64);
    source.push('(');
    source.push_str(sections.header);
    for &(code, bits) in &sections.chunks {
        if bits & mask != 0 {
            source.push('\n');
            source.push_str(code);
        }
    }
    source.push_str(")(");
    // Keep the data representation deterministic and byte-compatible.
    #[derive(serde::Serialize)]
    struct Request<'a> {
        href: Option<&'a str>,
        operations: &'a [Value],
        origin: &'a str,
    }
    source.push_str(
        &serde_json::to_string(&Request {
            href,
            operations,
            origin,
        })
        .expect("serialize action request"),
    );
    // The transfer capability never enters a startup script, generic page
    // action, recipe or content matcher. Only one reviewed gesture gets it.
    if href.is_some()
        && operations.len() == 1
        && matches!(
            operations[0]["op"].as_str(),
            Some("transfer" | "transferStatus" | "cancelTransfer")
        )
    {
        source.push_str(",(");
        source.push_str(include_str!("media.js"));
        source.push(')');
    }
    source.push(')');
    source
}
// Owned once per plan, borrowed by each page registration. No native
// session, FFI object or document state is shared between views.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Binding {
    pub(crate) matches: [String; 1],
    pub(crate) script: enzui_webkit::page::UserScript,
}
impl Binding {
    pub(super) fn new(owner: &str, pattern: String, source: String, early: bool) -> Self {
        use enzui_webkit::page::{ScriptFrames, ScriptTiming, ScriptWorld, UserScript};
        Self {
            matches: [pattern],
            script: UserScript {
                source,
                timing: if early {
                    ScriptTiming::DocumentStart
                } else {
                    ScriptTiming::DocumentEnd
                },
                frames: ScriptFrames::TopFrame,
                world: ScriptWorld::Isolated(owner.into()),
            },
        }
    }
}
pub(crate) fn startup(grants: &[Grant]) -> Vec<(String, String, bool)> {
    let sites: BTreeSet<_> = grants
        .iter()
        .filter(|g| g.enabled && !matches!(g.rule, Rule::Categories(_) | Rule::Inline(_)))
        .map(|g| g.origin.as_str())
        .collect();
    let mut result = Vec::new();
    for origin in sites {
        // Document-start styles must never move consent or audio jobs earlier.
        for early in [true, false] {
            let operations: Vec<_> = grants
                .iter()
                .filter(|g| {
                    g.enabled
                        && g.origin == origin
                        && !matches!(g.rule, Rule::Categories(_) | Rule::Inline(_))
                        && matches!(&g.rule, Rule::Recipe(r) if r.early) == early
                })
                .map(|g| g.rule.operation())
                .collect();
            if !operations.is_empty() {
                result.push((
                    format!("{origin}/*"),
                    script(origin, None, &operations),
                    early,
                ));
            }
        }
    }
    result
}
