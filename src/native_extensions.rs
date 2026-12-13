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
            let task = match self
                .session
                .remove_website_data(&WebsiteDataSelection::ExactOrigin(origin), cache)
            {
                Ok(task) => task,
                Err(_) => {
                    job.complete(Err("Exact-origin cache removal unavailable.".into()));
                    return;
                }
            };
            self.native_operations.push(Box::new(move |_|{
                if job.closed(){task.cancel();return true}
                let Some(result)=task.take_result() else{return false};
                job.complete(result.map(|()|Payload::Json(serde_json::json!({"notice":"Only this origin’s cache was cleared."}))).map_err(|_|"Cache clear failed.".to_string()));true
            }));
        } else {
            let task = match self.session.website_data_inventory(cache) {
                Ok(task) => task,
                Err(_) => {
                    job.complete(Err("Cache inventory unavailable.".into()));
                    return;
                }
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
                        .map_err(|_| "Cache inventory unavailable.".to_string()),
                );
                true
            }));
        }
    }

    fn set_extensions(&mut self, next: Option<Arc<crate::extensions::Plan>>) -> Result<(), String> {
        let next = next.filter(|_| self.profile == WebProfile::shared());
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
    use super::*;
    use crate::extensions::{Manifest, Registry};
    use enzui_webkit::page::{ScriptFrames, ScriptTiming, ScriptWorld};

    #[test]
    fn extension_toolbar_only_change_skips_native_reinstallation_but_still_tracks_owners() {
        use crate::extensions::tools::{Edit, Grant, Rule};
        let mut registry = Registry::default();
        registry
            .add(Manifest::parse(crate::extensions::tools::DEV_FIXTURES[9]).unwrap())
            .unwrap();
        registry
            .change(&registry.revision().to_owned(), "night-palette", Some(true))
            .unwrap();
        assert!(same_document_hooks(None, Some(registry.plan())));
        assert!(
            registry
                .plan()
                .tools
                .contains_key("enzim-toolbar-night-palette")
        );
        let before = registry.plan().clone();
        let rule = Grant {
            origin: "https://site.example".into(),
            enabled: true,
            rule: Rule::Night("dynamic".into()),
        };
        registry
            .edit(
                &registry.revision().to_owned(),
                "night-palette",
                Edit::Save(rule),
            )
            .unwrap();
        let applied = registry.plan().clone();
        assert!(!same_document_hooks(Some(&before), Some(&applied)));
        registry
            .edit(
                &registry.revision().to_owned(),
                "night-palette",
                Edit::Remove(0),
            )
            .unwrap();
        assert!(!same_document_hooks(Some(&applied), Some(registry.plan())));
        assert!(same_document_hooks(Some(&before), Some(registry.plan())));
        assert!(!same_document_hooks(Some(policy().plan()), None));
    }
    fn policy() -> Registry {
        let mut registry = Registry::default();
        for src in [
            include_str!("../examples/extensions/wrap-code.json"),
            include_str!("../examples/extensions/quiet-wiki.json"),
        ] {
            let m = Manifest::parse(src.as_bytes()).expect("valid");
            let id = m.id.clone();
            registry.add(m).expect("install");
            registry
                .change(&registry.revision().to_owned(), &id, Some(true))
                .expect("enable");
        }
        registry
    }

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
        registry
            .change(&registry.revision().to_owned(), "page-recipes", Some(true))
            .unwrap();
        for name in ["iana-reading", "iana-type"] {
            let path = format!("examples/extensions/{name}.user.js");
            let text = Recipe::import(std::path::Path::new(&path), site).unwrap();
            let grant = Grant {
                origin: site.into(),
                enabled: true,
                rule: Rule::Recipe(Recipe::parse(&text, site).unwrap()),
            };
            registry
                .edit(
                    &registry.revision().to_owned(),
                    "page-recipes",
                    Edit::Save(grant),
                )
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
        registry
            .edit(
                &registry.revision().to_owned(),
                "page-recipes",
                Edit::Toggle(0),
            )
            .unwrap();
        assert_eq!(registry.plan().startup.len(), 1);
        assert_eq!(
            registry.plan().startup[0].script.timing,
            ScriptTiming::DocumentEnd
        );
        registry
            .change(&registry.revision().to_owned(), "page-recipes", None)
            .unwrap();
        assert!(registry.plan().startup.is_empty());
    }
    #[test]
    fn extension_site_startup_uses_isolated_exact_end_of_document_scope() {
        use crate::extensions::tools::{Edit, Grant, Rule};
        let mut registry = Registry::default();
        registry
            .add(
                Manifest::parse(include_bytes!(
                    "../dev-extensions/packages/night-palette.enzim.json"
                ))
                .unwrap(),
            )
            .unwrap();
        registry
            .change(&registry.revision().to_owned(), "night-palette", Some(true))
            .unwrap();
        assert!(registry.plan().startup.is_empty());
        let grant = Grant {
            origin: "https://example.org".into(),
            enabled: true,
            rule: Rule::Night("warm".into()),
        };
        registry
            .edit(
                &registry.revision().to_owned(),
                "night-palette",
                Edit::Save(grant),
            )
            .unwrap();
        let script = &registry.plan().startup[0];
        assert_eq!(script.matches, ["https://example.org/*"]);
        assert_eq!(script.script.frames, ScriptFrames::TopFrame);
        assert_eq!(script.script.timing, ScriptTiming::DocumentEnd);
        assert_eq!(
            script.script.world,
            ScriptWorld::Isolated("enzim-toolbar-night-palette".into())
        );
        assert!(script.script.source.contains(r#""mode":"warm""#));
        registry
            .change(&registry.revision().to_owned(), "night-palette", None)
            .unwrap();
        assert!(registry.plan().startup.is_empty());
    }
    #[test]
    fn styles_and_mute_stay_in_top_frame_and_in_scope() {
        let registry = policy();
        let injections = &registry.plan().injections;
        let style = extension_style(&injections[0]).expect("CSS");
        assert_eq!(style.frames, ScriptFrames::TopFrame);
        assert_eq!(
            style.matches,
            [
                "https://developer.mozilla.org/*",
                "https://doc.rust-lang.org/*"
            ]
        );
        assert!(style.excludes.is_empty());
        assert!(extension_script(&injections[0]).is_none());
        assert!(extension_style(&injections[1]).is_none());
        let script = extension_script(&injections[1]).expect("isolated action");
        assert_eq!(script.matches, ["https://en.wikipedia.org/*"]);
        assert_eq!(script.script.frames, ScriptFrames::TopFrame);
        assert_eq!(script.script.timing, ScriptTiming::DocumentEnd);
        assert_eq!(
            script.script.world,
            ScriptWorld::Isolated("enzim-extension-quiet-wiki".into())
        );
        assert_eq!(script.script.source, include_str!("extensions/mute.js"));
    }

    #[test]
    fn one_extra_list_coexists_with_shields_and_survives_shields_off() {
        let registry = policy();
        let shields = vec![Arc::new(crate::filters::Source::Borrowed("[]"))];
        let network = registry.plan().network.as_ref().expect("network");
        let only = with_extension_filters(Vec::new(), Some(registry.plan()));
        assert_eq!(only.len(), 1);
        assert!(Arc::ptr_eq(&only[0], network));
        let both = with_extension_filters(shields.clone(), Some(registry.plan()));
        assert_eq!(both.len(), 2);
        assert!(Arc::ptr_eq(&both[0], &shields[0]));
        assert!(Arc::ptr_eq(&both[1], network));
        assert_eq!(with_extension_filters(shields.clone(), None), shields);
    }
}

#[test]
fn extension_cache_counts_only_and_never_reveals_other_origins() {
    let record = enzui_webkit::site_data::WebsiteDataRecord {
        group_name: "other.example".into(),
        types: 0,
        size_bytes: 4096,
        origins: Some(vec!["https://other.example".into()]),
    };
    let s = cache_report(&[record], "https://here.example");
    assert!(s.contains("4 KiB") && s.contains("No exact origin") && !s.contains("other"));
}
