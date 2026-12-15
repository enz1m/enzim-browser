//! Browser-owned context dispatch. A match can open a reviewed native tool,
//! never a package callback. Selection text stays in the page.
use super::{
    Manifest, Permission, Registry, match_host, services, tools::Tool, unique, web_origin,
};
use enzui_webkit::page::ContextTarget;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Image,
    Media,
    Link,
    Page,
    Selection,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    title: String,
    context: Kind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sites: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    target_sites: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    extensions: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) label: String,
    pub(crate) tool: Tool,
    pub(crate) resource: String,
}
impl Registration {
    fn valid(&self, m: &Manifest) -> bool {
        let origins = |values: &[String]| {
            values.len() <= 8 && unique(values) && values.iter().all(|v| match_host(v).is_some())
        };
        !self.title.is_empty()
            && self.title.len() <= 36
            && self.title.trim() == self.title
            && self
                .title
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" .+-".contains(&b))
            && origins(&self.sites)
            && self
                .sites
                .iter()
                .all(|s| m.matches_site(s.trim_end_matches("/*")))
            && origins(&self.target_sites)
            && self.extensions.len() <= 12
            && unique(&self.extensions)
            && self.extensions.iter().all(|x| {
                (1..=8).contains(&x.len())
                    && x.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
            && (!matches!(self.context, Kind::Page | Kind::Selection)
                || (self.target_sites.is_empty() && self.extensions.is_empty()))
    }
    fn matches(&self, site: &str, source: Option<&str>) -> bool {
        let permits = |values: &[String], origin: &str| {
            values.is_empty() || values.iter().any(|x| x.strip_suffix("/*") == Some(origin))
        };
        if !permits(&self.sites, site) {
            return false;
        }
        let Some(source) = source else {
            return self.target_sites.is_empty() && self.extensions.is_empty();
        };
        let Some(origin) = web_origin(source) else {
            return false;
        };
        if !permits(&self.target_sites, &origin) {
            return false;
        }
        self.extensions.is_empty()
            || url::Url::parse(source).is_ok_and(|url| {
                url.path()
                    .rsplit('/')
                    .next()
                    .and_then(|p| p.rsplit_once('.'))
                    .is_some_and(|(_, suffix)| {
                        self.extensions
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case(suffix))
                    })
            })
    }
}
impl Manifest {
    pub(super) fn validate_menus(&self) -> Result<(), String> {
        if self.permissions.contains(&Permission::ContextMenus) == self.context_menus.is_empty()
            || self.context_menus.len() > 4
            || self.context_menus.iter().enumerate().any(|(i, item)| {
                self.toolbar_action.is_none()
                    || !item.valid(self)
                    || self.context_menus[..i]
                        .iter()
                        .any(|old| old.title == item.title)
            })
        {
            return Err("Declare contextMenus with 1–4 distinct native tool shortcuts and bounded HTTPS targets.".into());
        }
        Ok(())
    }
    pub(super) fn menu_review(&self) -> Vec<String> {
        if self.context_menus.is_empty() {
            return match self.toolbar_action {
                Some(Tool::Images) => {
                    vec!["Image menu: review an image URL before choosing a provider.".into()]
                }
                Some(Tool::Media) => {
                    vec!["Media menu: review a supported file or VOD link before saving.".into()]
                }
                Some(Tool::Archive) => {
                    vec!["Link menu: review history without query or fragment.".into()]
                }
                _ => vec![],
            };
        }
        self.context_menus
            .iter()
            .map(|m| {
                let mut s = format!(
                    "Right-click {:?} → {}. Opens this tool only.",
                    m.context, m.title
                );
                if !m.sites.is_empty() {
                    write!(s, " Pages: {}.", m.sites.join(", ")).expect("menu review");
                }
                if !m.target_sites.is_empty() {
                    write!(s, " Targets: {}.", m.target_sites.join(", ")).expect("menu review");
                }
                if !m.extensions.is_empty() {
                    write!(s, " File types: {}.", m.extensions.join(", ")).expect("menu review");
                }
                if m.context == Kind::Selection {
                    s.push_str(" No selected text is read.");
                }
                s
            })
            .collect()
    }
    pub(super) fn contributes_menu(&self) -> bool {
        !self.context_menus.is_empty()
            || matches!(
                self.toolbar_action,
                Some(Tool::Images | Tool::Archive | Tool::Media)
            )
    }

    fn hit_on_origin(&self, site: &str, target: &ContextTarget) -> Option<Hit> {
        if target.editable || !self.contributes_menu() || !self.matches_site(site) {
            return None;
        }
        let tool = self.toolbar_action?;
        let source = |kind| -> Option<Option<&str>> {
            match kind {
                Kind::Image => target.image.as_ref().map(|u| Some(u.as_str())),
                Kind::Media => target.media.as_ref().map(|u| Some(u.as_str())),
                Kind::Link => target.link.as_ref().map(|u| Some(u.as_str())),
                Kind::Selection if target.selection => Some(None),
                Kind::Page
                    if !target.selection
                        && target.image.is_none()
                        && target.media.is_none()
                        && target.link.is_none() =>
                {
                    Some(None)
                }
                _ => None,
            }
        };
        let build = |kind, fallback: &str, rule: Option<&Registration>| {
            let value = source(kind)?;
            // Explicit registrations validate resource origin in matches().
            // Keep the equivalent check for legacy, unregistered shortcuts.
            if value.is_some_and(|v| v.len() > 8192)
                || match rule {
                    Some(r) => !r.matches(site, value),
                    None => value.is_some_and(|v| web_origin(v).is_none()),
                }
            {
                return None;
            }
            let resource = match (tool, kind, value) {
                (Tool::Archive, Kind::Link, Some(v)) => services::public_page(v)?,
                (Tool::Images, Kind::Image, Some(v)) => tool.context_resource(v)?,
                (Tool::Media, Kind::Media | Kind::Link, Some(v)) => media(v, site)?,
                _ => String::new(),
            };
            Some(Hit {
                tool,
                label: rule.map_or_else(
                    || fallback.to_owned(),
                    |r| format!("{} · {}", r.title, self.name),
                ),
                resource,
            })
        };
        if !self.context_menus.is_empty() {
            return self
                .context_menus
                .iter()
                .find_map(|r| build(r.context, "", Some(r)));
        }
        // Compatibility defaults for already reviewed toolbar capabilities.
        match tool {
            Tool::Images => build(Kind::Image, "Reverse image search…", None),
            Tool::Archive => build(Kind::Link, "Check link history…", None),
            Tool::Media => build(Kind::Media, "Review media file…", None)
                .or_else(|| build(Kind::Link, "Review media link…", None)),
            _ => None,
        }
    }
}
impl Registry {
    // Resolve the document origin once per gesture, not once per package.
    // No target or URL survives the normal one-shot menu lifecycle.
    pub(crate) fn context_hits<'a>(
        &'a self,
        address: &str,
        target: &'a ContextTarget,
    ) -> impl Iterator<Item = (&'a String, Hit)> + 'a {
        let site = if !target.editable && self.plan().context_tools && address.len() <= 8192 {
            web_origin(address)
        } else {
            None
        };
        site.into_iter().flat_map(move |site| {
            self.entries()
                .iter()
                .filter(|e| e.enabled)
                .filter_map(move |e| {
                    Some((&e.manifest.id, e.manifest.hit_on_origin(&site, target)?))
                })
        })
    }
}
fn media(value: &str, site: &str) -> Option<String> {
    (services::direct(value, true)
        || (value.to_ascii_lowercase().ends_with(".m3u8")
            && services::direct(value, false)
            && web_origin(value).as_deref() == Some(site)))
    .then(|| value.to_owned())
}
pub(crate) fn resource_allowed(tool: Tool, resource: &str, site: &str) -> bool {
    resource.is_empty()
        || if tool == Tool::Media {
            media(resource, site).is_some()
        } else {
            tool.context_resource(resource).as_deref() == Some(resource)
        }
}

// A click is valid only for the last native menu. It is consumed once.
#[derive(Default)]
pub(crate) struct Offered {
    serial: u64,
    allowed: Vec<(String, Tool, String)>,
}
impl Offered {
    pub(crate) fn begin(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.allowed.clear();
    }
    pub(crate) fn add(&mut self, owner: &str, hit: &Hit) -> u64 {
        self.allowed
            .push((owner.into(), hit.tool, hit.resource.clone()));
        self.serial
    }
    pub(crate) fn claim(&mut self, serial: u64, owner: &str, tool: Tool, value: &str) -> bool {
        if self.serial != serial {
            return false;
        }
        let allowed = self
            .allowed
            .iter()
            .any(|(id, t, v)| id == owner && *t == tool && v == value);
        self.begin();
        allowed
    }
}
