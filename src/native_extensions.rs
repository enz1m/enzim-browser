fn with_extension_filters(
    mut filters: Vec<Arc<crate::filters::Source>>,
    plan: Option<&crate::extensions::Plan>,
) -> Vec<Arc<crate::filters::Source>> {
    if let Some(network) = plan.and_then(|plan| plan.network.as_ref()) {
        filters.push(Arc::clone(network));
    }
    filters
}

fn extension_script(injection: &crate::extensions::Injection) -> Option<DocumentScript> {
    use enzui_webkit::page::{ScriptFrames, ScriptTiming, ScriptWorld, UserScript};
    let world = injection.mute_world.clone()?;
    Some(DocumentScript {
        script: UserScript {
            source: include_str!("extensions/mute.js").into(),
            timing: ScriptTiming::DocumentEnd,
            frames: ScriptFrames::TopFrame,
            world: ScriptWorld::Isolated(world),
        },
        matches: injection.matches.clone(),
    })
}

// A toolbar-only change should not wipe and reinstall every native
// document hook, including unrelated protections and page styles.
fn same_document_hooks(
    old: Option<&crate::extensions::Plan>,
    new: Option<&crate::extensions::Plan>,
) -> bool {
    let empty = crate::extensions::Plan::default();
    let old = old.unwrap_or(&empty);
    let new = new.unwrap_or(&empty);
    old.injections == new.injections && old.startup == new.startup
}

fn extension_style(
    injection: &crate::extensions::Injection,
) -> Option<enzui_webkit::page::ContentStyle> {
    use enzui_webkit::page::{ContentStyle, ScriptFrames};
    (!injection.css.is_empty()).then(|| ContentStyle {
        source: injection.css.clone(),
        matches: injection.matches.clone(),
        excludes: Vec::new(),
        frames: ScriptFrames::TopFrame,
    })
}

fn cache_report(rows: &[enzui_webkit::site_data::WebsiteDataRecord], origin: &str) -> String {
    let bytes = rows
        .iter()
        .fold(0u64, |sum, r| sum.saturating_add(r.size_bytes));
    let found = rows.iter().any(|r| {
        r.origins
            .as_ref()
            .is_some_and(|values| values.iter().any(|s| s == origin))
    });
    format!(
        "Profile estimate: {} KiB in {} groups. {} Memory sizes may be unavailable.",
        bytes / 1024,
        rows.len(),
        if found {
            "Current origin found."
        } else {
            "No exact origin reported."
        }
    )
}
impl Worker {
    fn remove_site(&mut self, site: String, origin: String, job: crate::native_jobs::Job) {
        use enzui_webkit::page::WebsiteData;
        use enzui_webkit::site_data::{SiteDataError, WebsiteDataSelection};
        let start = || -> Result<_, SiteDataError> {
            let mut tasks = Vec::new();
            let mut cookies = None;
            if crate::web_apps::grouped(&site) {
                tasks.push(self.session.remove_website_data(
                    &WebsiteDataSelection::NativeGroup(site.clone()),
                    WebsiteData::ALL,
                )?);
            }
            // The engine may keep data of a bare host outside any group.
            if !crate::web_apps::registered(&site) {
                tasks.push(self.session.remove_website_data(
                    &WebsiteDataSelection::ExactOrigin(origin),
                    WebsiteData::CACHE.union(WebsiteData::STORAGE),
                )?);
                cookies = Some(self.session.cookie_inventory()?);
            }
            Ok((tasks, cookies))
        };
        let (mut tasks, mut cookies) = match start() {
            Ok(started) => started,
            Err(error) => {
                job.complete(Err(error.to_string()));
                return;
            }
        };
        let mut keys = Vec::new();
        let mut failed = None;
        self.native_operations.push(Box::new(move |worker| {
            tasks.retain(|task| match task.take_result() {
                None => true,
                // The site kept nothing.
                Some(Ok(()) | Err(SiteDataError::NotFound)) => false,
                Some(Err(error)) => {
                    failed.get_or_insert(error);
                    false
                }
            });
            if !tasks.is_empty() {
                return false;
            }
            if let Some(task) = &cookies {
                let Some(result) = task.take_result() else {
                    return false;
                };
                cookies = None;
                match result {
                    Ok(found) => {
                        let host = site.trim_matches(['[', ']']);
                        keys.extend(found.into_iter().map(|cookie| cookie.key).filter(|key| {
                            key.domain.trim_matches(['.', '[', ']']).eq_ignore_ascii_case(host)
                        }));
                    }
                    Err(error) => {
                        failed.get_or_insert(error);
                    }
                }
            }
            if let Some(key) = keys.pop() {
                match worker.session.delete_cookie(&key) {
                    Ok(task) => tasks.push(task),
                    Err(error) => {
                        failed.get_or_insert(error);
                    }
                }
                return false;
            }
            job.complete(failed.take().map_or_else(
                || Ok(crate::native_jobs::Payload::Json(serde_json::Value::Null)),
                |error| {
                    Err(format!(
                        "Some of what {site} saved could not be deleted ({error})."
                    ))
                },
            ));
            true
        }));
    }

    fn extension_cache(&mut self, origin: String, clear: bool, job: crate::native_jobs::Job) {
        use crate::native_jobs::Payload;
        use enzui_webkit::{page::WebsiteData, site_data::WebsiteDataSelection};
        let cache = WebsiteData::CACHE;
        if self.profile != WebProfile::shared()
            || self.session.is_loading()
            || self
                .session
                .current_uri()
                .ok()
                .flatten()
                .as_deref()
                .and_then(crate::extensions::web_origin)
                .as_ref()
                != Some(&origin)
        {
            job.complete(Err("The tab changed.".into()));
            return;
        }
        if clear {
            if self
                .session
                .site_data_capabilities()
                .exact_website_data_removal_types
                & cache.bits()
                != cache.bits()
            {
                job.complete(Err(
                    "The runtime does not support origin-only cache clearing.".into(),
                ));
                return;
            }
            let Ok(task) = self
                .session
                .remove_website_data(&WebsiteDataSelection::ExactOrigin(origin), cache)
            else {
                job.complete(Err("Exact-origin cache removal unavailable.".into()));
                return;
            };
            self.native_operations.push(Box::new(move |_|{
                if job.closed(){task.cancel();return true}
                let Some(result)=task.take_result() else{return false};
                job.complete(result.map(|()|Payload::Json(serde_json::json!({"notice":"Only this origin’s cache was cleared."}))).map_err(|_|"Cache clear failed.".to_owned()));true
            }));
        } else {
            let Ok(task) = self.session.website_data_inventory(cache) else {
                job.complete(Err("Cache inventory unavailable.".into()));
                return;
            };
            self.native_operations.push(Box::new(move |_| {
                if job.closed() {
                    task.cancel();
                    return true;
                }
                let Some(result) = task.take_result() else {
                    return false;
                };
                job.complete(
                    result
                        .map(|rows| {
                            Payload::Json(serde_json::json!({"notice":cache_report(&rows,&origin)}))
                        })
                        .map_err(|_| "Cache inventory unavailable.".to_owned()),
                );
                true
            }));
        }
    }

    fn set_extensions(&mut self, next: Option<Arc<crate::extensions::Plan>>) -> Result<(), String> {
        let next = next.filter(|plan| plan.applies_to(&self.profile));
        match (&self.extensions, &next) {
            (None, None) => return Ok(()),
            (Some(old), Some(new)) if Arc::ptr_eq(old, new) => return Ok(()),
            _ => {}
        }
        // Styles outlive individual documents. Unlike scripts, they are not
        // removed by a browser script refresh. Keep exactly one set per view.
        if let Some(old) = &self.extensions {
            for (world, grants) in &old.tools {
                if next.as_ref().and_then(|n| n.tools.get(world)) != Some(grants) {
                    let _ = self.session.evaluate_script(
                        "globalThis.__enzimTool?.dispose(); undefined",
                        &enzui_webkit::page::ScriptWorld::Isolated(world.clone()),
                    );
                }
            }
        }
        // Revoke one-shot worlds above even when no persistent hook changed.
        if same_document_hooks(self.extensions.as_deref(), next.as_deref()) {
            self.extensions = next;
            return Ok(());
        }
        self.extensions = None;
        for old in self.extension_styles.drain(..) {
            self.session.remove_content_injection(old);
        }
        if let Some(plan) = &next {
            for style in plan.injections.iter().filter_map(extension_style) {
                match self.session.add_content_style(&style) {
                    Ok(id) => self.extension_styles.push(id),
                    Err(error) => {
                        for id in self.extension_styles.drain(..) {
                            self.session.remove_content_injection(id);
                        }
                        self.refresh_document_scripts(None);
                        return Err(format!("Extension style refused: {error}"));
                    }
                }
            }
        }
        self.extensions = next;
        let address = self.session.current_uri().ok().flatten();
        if let Err(error) = self.try_refresh_document_scripts(address.as_deref()) {
            self.extensions = None;
            for id in self.extension_styles.drain(..) {
                self.session.remove_content_injection(id);
            }
            self.refresh_document_scripts(address.as_deref());
            return Err(error);
        }
        Ok(())
    }

    fn refresh_extensions(
        &mut self,
        next: Option<Arc<crate::extensions::Plan>>,
        job: crate::native_jobs::Job,
    ) {
        let network_changed = self.extensions.as_ref().and_then(|p| p.network.as_ref())
            != next.as_ref().and_then(|p| p.network.as_ref());
        if let Err(error) = self.set_extensions(next) {
            job.complete(Err(error));
            return;
        }
        if !network_changed {
            job.complete(Ok(crate::native_jobs::Payload::Json(
                serde_json::Value::Null,
            )));
            return;
        }
        // A preferences change must not supersede a navigation waiting
        // for its protections. The next navigation always sends a fresh plan.
        let generation = self.filter_generation.get();
        self.native_operations.push(Box::new(move |worker| {
            if worker.filter_generation.get() != generation {
                job.complete(Ok(crate::native_jobs::Payload::Json(
                    serde_json::Value::Null,
                )));
                return true;
            }
            if worker
                .filter_job
                .as_ref()
                .is_some_and(|prior| !prior.closed())
            {
                return false;
            }
            let (mode, filters) = worker.active_filters.clone();
            worker.configure_filters(mode, filters, job.clone());
            true
        }));
    }
}

#[cfg(test)]
mod extension_native_tests {
    
    use crate::extensions::{Manifest, Registry};
    use enzui_webkit::page::{ScriptFrames, ScriptTiming, ScriptWorld};

    #[test]
    fn extension_early_and_end_rules_are_isolated_and_revocable() {
        use crate::extensions::tools::{Edit, Grant, Recipe, Rule};
        let mut registry = Registry::default();
        let site = "https://www.iana.org";
        registry
            .add(
                Manifest::parse(include_bytes!(
                    "../dev-extensions/packages/page-recipes.enzim.json"
                ))
                .unwrap(),
            )
            .unwrap();
        let revision = registry.revision().to_owned();
        registry
            .change(&revision, "page-recipes", Some(true))
            .unwrap();
        for name in ["iana-reading", "iana-type"] {
            let path = format!("examples/extensions/{name}.user.js");
            let text = Recipe::import(std::path::Path::new(&path), site).unwrap();
            let grant = Grant {
                origin: site.into(),
                enabled: true,
                rule: Rule::Recipe(Recipe::parse(&text, site).unwrap()),
            };
            let revision = registry.revision().to_owned();
            registry
                .edit(&revision, "page-recipes", Edit::Save(grant))
                .unwrap();
        }
        let restored: Registry =
            serde_json::from_slice(&serde_json::to_vec(&registry).unwrap()).unwrap();
        assert_eq!(restored.plan().startup.len(), 2);
        for (binding, timing) in restored
            .plan()
            .startup
            .iter()
            .zip([ScriptTiming::DocumentStart, ScriptTiming::DocumentEnd])
        {
            let code = binding;
            assert_eq!(code.script.timing, timing);
            assert_eq!(code.matches, ["https://www.iana.org/*"]);
            assert_eq!(code.script.frames, ScriptFrames::TopFrame);
            assert_eq!(
                code.script.world,
                ScriptWorld::Isolated("enzim-toolbar-page-recipes".into())
            );
            assert!(!code.script.source.contains("GM_addStyle"));
            assert_eq!(
                code.script.source.contains("IANA reading mode"),
                timing == ScriptTiming::DocumentStart
            );
            assert_eq!(
                code.script.source.contains("IANA typography"),
                timing == ScriptTiming::DocumentEnd
            );
        }
        let revision = registry.revision().to_owned();
        registry
            .edit(&revision, "page-recipes", Edit::Toggle(0))
            .unwrap();
        assert_eq!(registry.plan().startup.len(), 1);
        assert_eq!(
            registry.plan().startup[0].script.timing,
            ScriptTiming::DocumentEnd
        );
        let revision = registry.revision().to_owned();
        registry.change(&revision, "page-recipes", None).unwrap();
        assert!(registry.plan().startup.is_empty());
    }
}

