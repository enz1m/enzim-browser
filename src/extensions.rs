//! Data-only, opt-in extensions. Only the validated snapshot is persisted. A
//! manifest never provides JS, CSS, native regexes, or a path to load later.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeSet, io::Read, path::Path, sync::Arc};

pub(crate) mod appearance;
mod icon;
pub(crate) mod menu;
pub(crate) mod panel;
pub(crate) mod services;
pub(crate) mod store;
pub(crate) mod tools;

const MAX_BYTES: usize = 16 * 1024;
const MAX_EXTENSIONS: usize = 16;
const MAX_HOSTS: usize = 8;
const MAX_RULES: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Permission {
    Page,
    DeclarativeNetRequest,
    PasswordPicker,
    ToolbarAction,
    ContextMenus,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Page {
    WrapCode,
    UnderlineLinks,
    RelaxSpacing,
    ReduceMotion,
    MuteAutoplay,
}

impl Page {
    fn description(&self) -> &'static str {
        match self {
            Self::WrapCode => "Wrap code",
            Self::UnderlineLinks => "Underline links",
            Self::RelaxSpacing => "Increase line spacing",
            Self::ReduceMotion => "Reduce animations",
            Self::MuteAutoplay => "Mute autoplay at page load",
        }
    }

    fn css(&self) -> &'static str {
        match self {
            Self::WrapCode => {
                "pre, pre code { white-space: pre-wrap !important; overflow-wrap: anywhere !important; }\n"
            }
            Self::UnderlineLinks => "a[href] { text-decoration-line: underline !important; }\n",
            Self::RelaxSpacing => "article p, main p { line-height: 1.8 !important; }\n",
            Self::ReduceMotion => {
                "*, *::before, *::after { animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; transition-duration: 0.01ms !important; scroll-behavior: auto !important; }\n"
            }
            Self::MuteAutoplay => "",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Resource {
    Image,
    Media,
    Font,
    Script,
    StyleSheet,
}

impl Resource {
    fn label(&self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Media => "media",
            Self::Font => "font",
            Self::Script => "script",
            Self::StyleSheet => "style-sheet",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    request_host: String,
    resource_types: Vec<Resource>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    enzim_manifest_version: u32,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    permissions: Vec<Permission>,
    host_permissions: Vec<String>,
    #[serde(default)]
    page: Vec<Page>,
    #[serde(default)]
    block: Vec<Block>,
    #[serde(default)]
    password_picker: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) toolbar_action: Option<tools::Tool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<icon::Icon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) popup_style: Option<appearance::Appearance>,
    #[serde(skip)]
    artwork: Option<enzui_widgets::icon::IconSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) commands: Vec<tools::Preset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) panel: Vec<panel::Control>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) context_menus: Vec<menu::Registration>,
}

fn unique<T: Ord>(values: &[T]) -> bool {
    values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

// Keep WebKit patterns, URL parsing and the native regex compiler on the
// same ASCII DNS grammar. Reject wildcards, credentials and alternate IP forms.
fn valid_host(host: &str) -> bool {
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
        && matches!(url::Host::parse(host), Ok(url::Host::Domain(domain)) if domain == host)
        && ![".localhost", ".local", ".lan", ".internal", ".home.arpa"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

fn match_host(pattern: &str) -> Option<&str> {
    pattern
        .strip_prefix("https://")?
        .strip_suffix("/*")
        .filter(|h| valid_host(h))
}

pub(crate) fn web_origin(address: &str) -> Option<String> {
    let url = url::Url::parse(address).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && valid_host(url.host_str()?))
    .then(|| url.origin().ascii_serialization())
}

impl Manifest {
    pub(crate) fn matches_site(&self, origin: &str) -> bool {
        (self.toolbar_action.is_some() && self.host_permissions.is_empty())
            || self
                .host_permissions
                .iter()
                .any(|pattern| pattern.strip_suffix("/*") == Some(origin))
    }
    pub(crate) fn read(path: &Path) -> Result<Self, String> {
        let dir = icon::package_dir(path)?;
        let f = icon::file_at(
            &dir,
            path.file_name().ok_or("Choose a local package file.")?,
        )?;
        let bytes = Self::bounded(f, MAX_BYTES)?;
        Self::parse_in(&bytes, Some(&dir))
    }
    pub(super) fn read_document(path: &Path) -> Result<Vec<u8>, String> {
        use rustix::fs::{Mode, OFlags};
        let fd = rustix::fs::open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(|_| "Cannot open the selected extension file.".to_owned())?;
        Self::bounded(fd.into(), MAX_BYTES)
    }
    fn bounded(file: std::fs::File, limit: usize) -> Result<Vec<u8>, String> {
        let info = file
            .metadata()
            .map_err(|_| "Cannot inspect the extension file.")?;
        if !info.is_file() || info.len() > limit as u64 {
            return Err(format!("Choose a regular file up to {} KiB.", limit / 1024));
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read the extension file.")?;
        if bytes.len() > limit {
            return Err(format!("Extension content exceeds {} KiB.", limit / 1024));
        }
        Ok(bytes)
    }

    #[cfg(test)]
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, String> {
        Self::parse_in(bytes, None)
    }
    fn parse_in(bytes: &[u8], dir: Option<&std::fs::File>) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Extension files must be at most 16 KiB.".into());
        }
        let mut manifest: Self = serde_json::from_slice(bytes).map_err(|e| {
            format!(
                "Invalid enzim extension at line {}, column {}.",
                e.line(),
                e.column()
            )
        })?;
        manifest.prepare_art(dir)?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), String> {
        if self.enzim_manifest_version != 1
            || !(1..=48).contains(&self.id.len())
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || !self.id.starts_with(|c: char| c.is_ascii_lowercase())
            || !(1..=48).contains(&self.name.len())
            || self.name.trim() != self.name
            || !self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" ._+-".contains(&c))
            || self.version.len() > 20
            || !self
                .version
                .split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("Invalid manifest version, extension ID, name or version.".into());
        }
        self.validate_menus()?;
        self.validate_action()?;
        if self.popup_style.is_some() && self.toolbar_action.is_none() {
            return Err("A native popup style needs a reviewed toolbar action.".into());
        }
        self.validate_panel()?;
        if self.commands.len() > 8
            || (!self.commands.is_empty() && self.toolbar_action != Some(tools::Tool::Recipes))
            || self
                .commands
                .iter()
                .enumerate()
                .any(|(i, c)| !c.valid() || self.commands[..i].iter().any(|a| a.name == c.name))
        {
            return Err(
                "Use up to eight distinct local display commands with recipes only.".into(),
            );
        }
        if (self.toolbar_action.is_none() && self.host_permissions.is_empty())
            || self.host_permissions.len() > MAX_HOSTS
            || !unique(&self.host_permissions)
            || self
                .host_permissions
                .iter()
                .any(|pattern| match_host(pattern).is_none())
        {
            return Err(
                "Declare 1–8 distinct HTTPS site patterns, such as https://example.org/*.".into(),
            );
        }
        if self.block.len() > MAX_RULES
            || self.block.iter().any(|block| {
                !valid_host(&block.request_host)
                    || block.resource_types.is_empty()
                    || !unique(&block.resource_types)
            })
        {
            return Err(
                "Use up to eight block rules with exact request hosts and distinct resource types."
                    .into(),
            );
        }
        if self.permissions.is_empty()
            || !unique(&self.permissions)
            || !unique(&self.page)
            || self.permissions.contains(&Permission::Page) == self.page.is_empty()
            || self
                .permissions
                .contains(&Permission::DeclarativeNetRequest)
                == self.block.is_empty()
            || self.permissions.contains(&Permission::PasswordPicker) != self.password_picker
        {
            return Err(
                "Declare exactly the permissions used by this extension, without duplicates."
                    .into(),
            );
        }
        Ok(())
    }

    // Build the review from actual policy, not from claims in the file.
    pub(crate) fn review(&self) -> Vec<String> {
        let mut lines = vec![];
        if let Some(tool) = self.toolbar_action {
            lines.push(tool.description().to_owned());
            if self.host_permissions.is_empty() {
                lines.push(
                    "Regular HTTPS tabs only. No site has automatic access by default.".into(),
                );
            }
        }
        if !self.host_permissions.is_empty() {
            let scope = if self.toolbar_action.is_some() {
                "Eligible pages"
            } else {
                "Sites"
            };
            lines.push(format!("{scope}: {}", self.host_permissions.join(", ")));
        }
        if !self.page.is_empty() {
            lines.push(
                self.page
                    .iter()
                    .map(Page::description)
                    .collect::<Vec<_>>()
                    .join(" · "),
            );
        }
        for rule in &self.block {
            let types: Vec<_> = rule.resource_types.iter().map(Resource::label).collect();
            lines.push(format!(
                "Block {} from https://{}",
                types.join(", "),
                rule.request_host
            ));
        }
        if self.password_picker {
            lines.push(
                "Add a right-click shortcut to the browser’s login picker. No password access."
                    .into(),
            );
        }
        lines.extend(self.menu_review());
        for preset in &self.commands {
            lines.push(format!(
                "Manual display command: {} · {} rules",
                preset.name,
                preset.steps.len()
            ));
        }
        for knob in &self.panel {
            lines.push(format!(
                "{}: {} on {}",
                knob.label,
                knob.binding.effect.label(),
                knob.binding.selector
            ));
        }
        if let Some(style) = self.popup_style {
            lines.push(style.review());
        }
        lines.push(self.icon_review().to_owned());
        lines
    }
    pub(crate) fn digest(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).expect("serializable manifest"))
        )
    }
    fn newer_than(&self, older: &Self) -> bool {
        let version = |s: &str| {
            let mut numbers = s
                .split('.')
                .map(|x| x.parse::<u128>().unwrap_or(0))
                .collect::<Vec<_>>();
            while numbers.last() == Some(&0) {
                numbers.pop();
            }
            numbers
        };
        version(&self.version) > version(&older.version)
    }
    fn same_authority(&self, old: &Self) -> bool {
        self.id == old.id
            && self.toolbar_action == old.toolbar_action
            && self.same_panel_scope(old)
            && self.host_permissions == old.host_permissions
            && self.permissions == old.permissions
            && self.context_menus == old.context_menus
            && self.page == old.page
            && self.block == old.block
            && self.password_picker == old.password_picker
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) store: Option<store::Source>,
    pub(crate) manifest: Manifest,
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) pinned: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) grants: Vec<tools::Grant>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(transparent)]
pub(crate) struct Registry {
    entries: Arc<Vec<Entry>>,
    #[serde(skip)]
    plan: Arc<Plan>,
    #[serde(skip)]
    revision: Arc<str>,
}

// A damaged or newer extension snapshot must not invalidate an entire
// session (including the user's bookmarks). Revalidate before activation.
impl<'de> Deserialize<'de> for Registry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(serde_json::from_value::<Vec<Entry>>(value)
            .ok()
            .and_then(|mut entries| {
                for e in &mut entries {
                    // A stored package cannot read a local file, even if a snapshot
                    // was damaged. Discard only bad art, never a user's other grants.
                    if e.store.as_ref().is_some_and(|s| !s.allowed()) {
                        e.enabled = false;
                    }
                    if !e.enabled {
                        e.pinned = false;
                        for grant in &mut e.grants {
                            grant.enabled = false;
                        }
                    }
                    if e.manifest.prepare_art(None).is_err() {
                        e.manifest.icon = None;
                        e.manifest.artwork = None;
                    }
                }
                Self::validated(entries).ok()
            })
            .unwrap_or_default())
    }
}

impl Registry {
    fn validated(entries: Vec<Entry>) -> Result<Self, String> {
        if entries.len() > MAX_EXTENSIONS {
            return Err("Remove an extension first. Up to 16 can be installed.".into());
        }
        if entries.iter().filter(|e| e.pinned).count() > 3
            || entries.iter().any(|e| e.pinned && !e.enabled)
        {
            return Err("Up to three enabled extensions can be pinned.".into());
        }
        let mut seen = BTreeSet::new();
        for entry in &entries {
            entry.manifest.validate()?;
            entry.validate_grants()?;
            if !seen.insert(&entry.manifest.id) {
                return Err(
                    "This ID is already installed. Remove it before installing a replacement."
                        .into(),
                );
            }
        }
        if entries.is_empty() {
            return Ok(Self::default());
        }
        let plan = Arc::new(Plan::compile(&entries)?);
        Self::snapshot(entries, plan)
    }

    // Only for a validated install/restore or a narrowly checked edit. Always
    // bind review gestures to exactly the bytes that will be persisted.
    fn snapshot(entries: Vec<Entry>, plan: Arc<Plan>) -> Result<Self, String> {
        let bytes = serde_json::to_vec(&entries).map_err(|_| "Cannot save this extension.")?;
        Ok(Self {
            entries: Arc::new(entries),
            plan,
            revision: format!("{:x}", Sha256::digest(bytes)).into(),
        })
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub(crate) fn revision(&self) -> &str {
        &self.revision
    }
    pub(crate) fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    /// This list as a web app sees it: of the extensions that are on, only
    /// those switched on in the app.
    pub(crate) fn for_web_app(&self, on: &[String], origin: &str) -> Self {
        let mut entries = self.entries.as_ref().clone();
        for entry in &mut entries {
            // Compile only the intersection. WebKit applies the resulting URL
            // patterns to each document, including the final redirect target.
            entry.enabled &= on.contains(&entry.manifest.id) && entry.manifest.matches_site(origin);
            entry
                .manifest
                .host_permissions
                .retain(|rule| rule.strip_suffix("/*") == Some(origin));
            entry.grants.retain(|grant| grant.origin == origin);
            entry.pinned = false;
        }
        let Ok(mut plan) = Plan::compile(&entries) else {
            return Self::default();
        };
        plan.web_app = true;
        Self::snapshot(entries, Arc::new(plan)).unwrap_or_default()
    }

    pub(crate) fn update_candidate(&self, m: &Manifest) -> Result<Option<&Manifest>, String> {
        let Some(old) = self.entries.iter().find(|e| e.manifest.id == m.id) else {
            return Ok(None);
        };
        if old.store.is_some() {
            return Err("Update store extensions through the store.".into());
        }
        if !m.same_authority(&old.manifest) {
            return Err("Different site scope, permissions or actions. Keep the existing installation or choose a separate ID.".into());
        }
        if !m.newer_than(&old.manifest) {
            return Err("An equal or newer version is installed. No changes were made.".into());
        }
        Ok(Some(&old.manifest))
    }
    pub(crate) fn install(&mut self, revision: &str, m: Manifest) -> Result<(), String> {
        if self.revision() != revision {
            return Err("Extensions changed. Review the file again.".into());
        }
        if self.update_candidate(&m)?.is_none() {
            // The review the user just accepted is the consent: a new
            // extension is installed to be used, so it starts on.
            let mut next = self.entries.as_ref().clone();
            next.push(Entry {
                store: None,
                manifest: m,
                enabled: true,
                pinned: false,
                grants: Vec::new(),
            });
            *self = Self::validated(next)?;
            return Ok(());
        }
        // Same immutable authority. New display commands require their own
        // subsequent clicks; stored user rules are never replaced by a file.
        let mut next = self.entries.as_ref().clone();
        let e = next
            .iter_mut()
            .find(|e| e.manifest.id == m.id)
            .ok_or("Extension missing.")?;
        e.manifest = m;
        *self = Self::validated(next)?;
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn add(&mut self, manifest: Manifest) -> Result<(), String> {
        let mut next = self.entries.as_ref().clone();
        next.push(Entry {
            store: None,
            manifest,
            enabled: false,
            pinned: false,
            grants: Vec::new(),
        });
        *self = Self::validated(next)?;
        Ok(())
    }

    pub(crate) fn pin(&mut self, revision: &str, id: &str) -> Result<(), String> {
        if self.revision() != revision {
            return Err("Reopen the menu to change pins.".into());
        }
        let mut next = self.entries.as_ref().clone();
        let entry = next
            .iter_mut()
            .find(|e| e.enabled && e.manifest.id == id)
            .ok_or("This tool is no longer enabled.")?;
        entry.pinned = !entry.pinned;
        // This edit can only flip one enabled pin. Rebuilding the policy
        // would compile all grants and filters just to discard the result.
        if next.iter().filter(|e| e.pinned).count() > 3 {
            return Err("Up to three enabled extensions can be pinned.".into());
        }
        *self = Self::snapshot(next, Arc::clone(&self.plan))?;
        Ok(())
    }

    // Bind review gestures to the exact snapshot the window displayed.
    pub(crate) fn change(
        &mut self,
        revision: &str,
        id: &str,
        enabled: Option<bool>,
    ) -> Result<(), String> {
        if revision != self.revision() {
            return Err("Extensions changed in another window. Review the current list.".into());
        }
        let mut next = self.entries.as_ref().clone();
        let index = next
            .iter()
            .position(|e| e.manifest.id == id)
            .ok_or("Extension no longer installed.")?;
        if let Some(enabled) = enabled {
            if enabled && next[index].store.as_ref().is_some_and(|s| !s.allowed()) {
                return Err("This store extension is unavailable or withdrawn.".into());
            }
            next[index].enabled = enabled;
            // Re-enabling a tool must never silently resume cookie consent.
            if !enabled {
                next[index].pinned = false;
                for grant in &mut next[index].grants {
                    grant.enabled = false;
                }
            }
        } else {
            next.remove(index);
        }
        *self = Self::validated(next)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Injection {
    pub(crate) matches: Vec<String>,
    pub(crate) css: String,
    pub(crate) mute_world: Option<String>,
}

// Shared by all ordinary tabs until an install, removal or permission change.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// For a web app's windows, whose container may be any.
    web_app: bool,
    pub(crate) inline_video: bool,
    pub(crate) context_tools: bool,
    pub(crate) injections: Vec<Injection>,
    pub(crate) network: Option<Arc<Cow<'static, str>>>,
    picker_origins: BTreeSet<String>,
    pub(crate) tools: std::collections::BTreeMap<String, Vec<tools::Grant>>,
    pub(crate) startup: Vec<Arc<tools::Binding>>,
}

fn https_prefix(host: &str) -> String {
    format!("^https://{}/", host.replace('.', r"\."))
}

impl Plan {
    /// Normal tabs in a container have no extensions; a web app has the ones
    /// switched on in it.
    pub(crate) fn applies_to(&self, profile: &enzui_webkit::web::WebProfile) -> bool {
        self.web_app || *profile == enzui_webkit::web::WebProfile::shared()
    }
    pub(crate) fn has_page_policy(&self) -> bool {
        !self.injections.is_empty() || self.network.is_some() || !self.tools.is_empty()
    }

    // Site-rule edits cannot alter host scopes, enabled owners, page
    // styles or request filters. Preserve registration order across worlds.
    fn with_site_edit(&self, entries: &[Entry], owner: &str) -> Self {
        let mut next = Self {
            injections: self.injections.clone(),
            network: self.network.clone(),
            picker_origins: self.picker_origins.clone(),
            ..Self::default()
        };
        for entry in entries
            .iter()
            .filter(|e| e.enabled && e.manifest.toolbar_action.is_some())
        {
            let previous = (entry.manifest.id != owner).then_some(self);
            next.add_tool(entry, previous);
        }
        next
    }

    fn add_tool(&mut self, entry: &Entry, previous: Option<&Self>) {
        use enzui_webkit::page::ScriptWorld;
        self.context_tools |= entry.manifest.contributes_menu();
        self.inline_video |= entry
            .grants
            .iter()
            .any(|g| g.enabled && matches!(g.rule, tools::Rule::Inline(_)));
        let world = tools::world(&entry.manifest.id);
        if let Some(old) = previous {
            self.startup.extend(old.startup.iter().filter(|rule| {
                matches!(&rule.script.world, ScriptWorld::Isolated(id) if id == &world)
            }).cloned());
        } else {
            for (pattern, source, early) in tools::startup(&entry.grants) {
                self.startup.push(Arc::new(tools::Binding::new(
                    &world, pattern, source, early,
                )));
            }
        }
        self.tools.insert(world, entry.grants.clone());
    }

    fn compile(entries: &[Entry]) -> Result<Self, String> {
        let mut plan = Self::default();
        let mut network = Vec::new();
        for entry in entries.iter().filter(|e| e.enabled) {
            let m = &entry.manifest;
            if m.toolbar_action.is_some() {
                plan.add_tool(entry, None);
            }
            let hosts = m.host_permissions.iter().filter_map(|s| match_host(s));
            if m.password_picker {
                plan.picker_origins
                    .extend(hosts.clone().map(|h| format!("https://{h}")));
            }
            if !m.page.is_empty() {
                plan.injections.push(Injection {
                    matches: m.host_permissions.clone(),
                    css: m.page.iter().map(Page::css).collect(),
                    mute_world: m
                        .page
                        .contains(&Page::MuteAutoplay)
                        .then(|| format!("enzim-extension-{}", m.id)),
                });
            }
            if !m.block.is_empty() {
                let top: Vec<_> = hosts.map(https_prefix).collect();
                for rule in &m.block {
                    network.push(serde_json::json!({
                        "trigger": {
                            "url-filter": https_prefix(&rule.request_host),
                            "if-top-url": top,
                            "resource-type": rule.resource_types
                        },
                        "action": { "type": "block" }
                    }));
                }
            }
        }
        if !network.is_empty() {
            let json =
                serde_json::to_string(&network).map_err(|_| "Cannot encode network rules.")?;
            plan.network = Some(Arc::new(Cow::Owned(json)));
        }
        Ok(plan)
    }

    pub(crate) fn picker_origin(&self, address: &str) -> Option<String> {
        if self.picker_origins.is_empty() {
            return None;
        }
        let url = url::Url::parse(address).ok()?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        let origin = url.origin().ascii_serialization();
        self.picker_origins.contains(&origin).then_some(origin)
    }
}

#[cfg(feature = "wpe")]
mod check;

#[cfg(test)]
mod tests;
