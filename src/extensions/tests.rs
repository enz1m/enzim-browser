use super::*;
use serde_json::{Value, json};

const WRAP: &[u8] = include_bytes!("../../examples/extensions/wrap-code.json");
const QUIET: &[u8] = include_bytes!("../../examples/extensions/quiet-wiki.json");
const LOGIN: &[u8] = include_bytes!("../../examples/extensions/login-shortcut.json");

fn manifest(bytes: &[u8]) -> Manifest {
    Manifest::parse(bytes).expect("shipped example")
}
fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("example JSON")
}

fn reject(doc: Value) {
    assert!(
        Manifest::parse(&serde_json::to_vec(&doc).expect("encode")).is_err(),
        "unexpected accepted manifest: {doc}"
    );
}

fn enable(registry: &mut Registry, id: &str) {
    let revision = registry.revision().to_owned();
    registry
        .change(&revision, id, Some(true))
        .expect("reviewed and approved");
}

#[test]
fn files_are_bounded_regular_snapshots_not_live_paths() {
    use std::{fs, os::unix::fs::symlink};
    let root = std::env::temp_dir().join(format!(
        "enzim-ext-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    fs::create_dir(&root).expect("private test directory");
    let file = root.join("example.json");
    fs::write(&file, WRAP).expect("fixture");
    let source = Manifest::read(&file).expect("selected file");
    fs::write(&file, LOGIN).expect("replaced fixture");
    assert_eq!(source.id, "wrap-code");
    let link = root.join("link");
    symlink(&file, &link).expect("test link");
    assert!(Manifest::read(&link).is_err());
    assert!(Manifest::read(&root).is_err());
    let mut bytes = WRAP.to_vec();
    bytes.resize(MAX_BYTES, b' ');
    assert!(Manifest::parse(&bytes).is_ok());
    bytes.push(b' ');
    fs::write(&file, &bytes).expect("oversized file");
    assert!(Manifest::parse(&bytes).is_err());
    assert!(Manifest::read(&file).is_err());
    fs::remove_dir_all(&root).expect("remove fixtures");
}

#[test]
fn examples_install_disabled_and_revocation_survives_restart() {
    let mut registry = Registry::default();
    for file in [WRAP, QUIET, LOGIN] {
        let addon = manifest(file);
        assert!(addon.review()[0].starts_with("Sites: https://"));
        registry.add(addon).expect("install");
    }
    assert!(registry.entries().iter().all(|e| !e.enabled));
    assert!(!registry.plan().has_page_policy());
    assert!(
        registry
            .plan()
            .picker_origin("https://github.com")
            .is_none()
    );
    assert!(registry.add(manifest(WRAP)).is_err());
    let before = registry.revision().to_owned();
    enable(&mut registry, "wrap-code");
    assert!(
        registry.change(&before, "quiet-wiki", Some(true)).is_err(),
        "replayed click"
    );
    assert!(registry.plan().network.is_none());
    let copy = registry.clone();
    assert!(Arc::ptr_eq(copy.plan(), registry.plan()));
    let style = &copy.plan().injections[0];
    assert_eq!(style.matches, manifest(WRAP).host_permissions);
    assert!(style.css.contains("white-space: pre-wrap") && style.css.contains("underline"));
    assert!(style.mute_world.is_none());
    enable(&mut registry, "quiet-wiki");
    assert!(!Arc::ptr_eq(copy.plan(), registry.plan()));
    assert_eq!(
        registry.plan().injections[1].mute_world.as_deref(),
        Some("enzim-extension-quiet-wiki")
    );
    enable(&mut registry, "login-shortcut");
    let mut restored: Registry =
        serde_json::from_value(serde_json::to_value(&registry).expect("save")).expect("restore");
    assert_eq!(registry.revision(), restored.revision());
    assert_eq!(registry.plan().network, restored.plan().network);
    let revision = restored.revision().to_owned();
    restored
        .change(&revision, "quiet-wiki", Some(false))
        .expect("disable");
    assert!(restored.plan().network.is_none());
    for id in ["wrap-code", "login-shortcut"] {
        let revision = restored.revision().to_owned();
        restored.change(&revision, id, None).expect("remove");
    }
    let final_state: Registry =
        serde_json::from_value(serde_json::to_value(&restored).expect("save")).expect("restore");
    assert_eq!(final_state.entries().len(), 1);
    assert!(!final_state.plan().has_page_policy());
    assert!(final_state.plan().picker_origins.is_empty());
}

#[test]
fn request_filters_are_anchored_on_both_hosts_and_never_see_payloads() {
    let mut registry = Registry::default();
    registry.add(manifest(QUIET)).expect("install");
    enable(&mut registry, "quiet-wiki");
    let source = registry.plan().network.as_ref().expect("list");
    let list: Value = serde_json::from_str(source).expect("WebKit JSON");
    assert_eq!(
        list,
        json!([{
            "trigger": {
               "url-filter":r"^https://upload\.wikimedia\.org/",
               "if-top-url":[r"^https://en\.wikipedia\.org/"],
               "resource-type":["image","media"]
            },
            "action":{"type":"block"}
        }])
    );
    assert_eq!(
        manifest(QUIET).review()[2],
        "Block image, media from https://upload.wikimedia.org"
    );
}

#[test]
fn picker_requires_matching_https_origin_without_userinfo_or_nondefault_port() {
    let mut registry = Registry::default();
    registry.add(manifest(LOGIN)).expect("install");
    enable(&mut registry, "login-shortcut");
    let plan = registry.plan();
    assert!(
        !plan.has_page_policy(),
        "picker has no page or network injection"
    );
    for url in [
        "https://github.com",
        "https://GITHUB.COM:443/login?tab=x#section",
    ] {
        assert_eq!(
            plan.picker_origin(url).as_deref(),
            Some("https://github.com")
        );
    }
    for url in [
        "http://github.com/login",
        "https://github.com.evil.test/",
        "https://sub.github.com/",
        "https://github.com:8443/",
        "https://evil.test@github.com/",
        "https://github.com@evil.test/",
        "https://github.com./",
        "blob:https://github.com/xyz",
        "data:text/html,test",
        "file:///",
        "about:blank",
    ] {
        assert!(
            plan.picker_origin(url).is_none(),
            "unexpected grant for {url}"
        );
    }
}

#[test]
fn host_validation_rejects_wildcards_credentials_ports_ips_and_regex_syntax() {
    for host in [
        "*",
        "*.example.org",
        "example.org:443",
        "example.org/foo",
        "example.org.*",
        "example.org^",
        "example.org\n",
        "user@example.org",
        "UPPER.example",
        "127.0.0.1",
        "0x7f.1",
        "[::1]",
        "localhost",
        "sub.localhost",
        "printer.local",
        "foo.internal",
        "my.home.arpa",
        "x.invalid.",
        "two..labels",
        "-label.test",
        "not_a_host.test",
        "é.example",
    ] {
        let mut top = json(WRAP);
        top["host_permissions"] = json!([format!("https://{host}/*")]);
        reject(top);
        let mut net = json(QUIET);
        net["block"][0]["request_host"] = json!(host);
        reject(net);
    }
    for pattern in [
        "<all_urls>",
        "*://example.org/*",
        "http://example.org/*",
        "file://example.org/*",
        "https://example.org/*/path",
        "https://example.org/",
    ] {
        let mut doc = json(WRAP);
        doc["host_permissions"] = json!([pattern]);
        reject(doc);
    }
}

#[test]
fn no_injected_code_unknown_capabilities_or_unused_permissions() {
    for (field, val) in [
        ("enzim_manifest_version", json!(3)),
        ("permissions", json!([])),
        ("permissions", json!(["page", "page"])),
        ("permissions", json!(["page", "passwordPicker"])),
        ("permissions", json!(["page", "declarativeNetRequest"])),
        ("permissions", json!(["readPasswords"])),
        ("host_permissions", json!([])),
        (
            "host_permissions",
            json!(["https://a.test/*", "https://a.test/*"]),
        ),
        ("page", json!(["eval"])),
        ("page", json!(["wrapCode", "wrapCode"])),
        ("password_picker", json!(true)),
        ("content_scripts", json!([])),
        ("css", json!("url()")),
        ("script", json!("alert(1)")),
        ("id", json!("../x")),
        ("name", json!("spoof\n")),
        ("version", json!("1..0")),
    ] {
        let mut doc = json(WRAP);
        doc[field] = val;
        reject(doc);
    }
    for (field, val) in [
        ("resource_types", json!([])),
        ("resource_types", json!(["document"])),
        ("resource_types", json!(["image", "image"])),
        ("redirect", json!("https://other.example/")),
        ("headers", json!([])),
    ] {
        let mut doc = json(QUIET);
        doc["block"][0][field] = val;
        reject(doc);
    }
    let mut missing = json(LOGIN);
    missing["password_picker"] = json!(false);
    reject(missing);
}

#[test]
fn corrupt_stored_policy_fails_closed_without_invalidating_other_settings() {
    let entry = json!({"manifest":json(LOGIN),"enabled":true});
    for value in [
        json!([entry, entry]),
        json!([{"manifest":{},"enabled":true}]),
        json!("invalid"),
        json!(null),
    ] {
        let recovered: Registry = serde_json::from_value(value).expect("gracefully recover");
        assert!(recovered.is_empty());
        assert!(recovered.plan().picker_origins.is_empty());
    }
}

fn full_policy() -> Vec<Entry> {
    (0..MAX_EXTENSIONS)
        .map(|id| {
            let mut m = manifest(QUIET);
            m.id = format!("sample-{id}");
            m.host_permissions = (0..MAX_HOSTS)
                .map(|n| format!("https://host-{id}-{n}.example.test/*"))
                .collect();
            m.block = (0..MAX_RULES)
                .map(|n| Block {
                    request_host: format!("media-{id}-{n}.example.test"),
                    resource_types: vec![
                        Resource::Image,
                        Resource::Media,
                        Resource::Font,
                        Resource::Script,
                        Resource::StyleSheet,
                    ],
                })
                .collect();
            m.permissions.push(Permission::PasswordPicker);
            m.password_picker = true;
            Entry {
                store: None,
                manifest: m,
                enabled: true,
                pinned: false,
                grants: Vec::new(),
            }
        })
        .collect()
}

#[test]
fn quotas_bound_the_merged_native_list_and_denials_are_atomic() {
    let mut registry = Registry::validated(full_policy()).expect("maximum rule count");
    let network = registry.plan().network.as_ref().expect("native rules");
    let rules: Vec<Value> = serde_json::from_str(network).expect("native JSON");
    assert_eq!(rules.len(), MAX_EXTENSIONS * MAX_RULES);
    assert_eq!(
        rules[0]["trigger"]["if-top-url"]
            .as_array()
            .expect("sites")
            .len(),
        MAX_HOSTS
    );
    assert_eq!(rules[0]["trigger"]["resource-type"][4], "style-sheet");
    let previous = Arc::clone(registry.plan());
    assert!(registry.add(manifest(WRAP)).is_err());
    assert!(Arc::ptr_eq(&previous, registry.plan()));
    let mut too_many = full_policy();
    too_many[0]
        .manifest
        .host_permissions
        .push("https://extra.example/*".into());
    assert!(Registry::validated(too_many).is_err());
    let mut too_many = full_policy();
    too_many[0]
        .manifest
        .block
        .push(manifest(QUIET).block.remove(0));
    assert!(Registry::validated(too_many).is_err());
}

#[test]
fn development_tools_are_reviewed_not_privileged_code() {
    let mut registry = Registry::default();
    for bytes in tools::DEV_FIXTURES {
        registry.add(manifest(bytes)).unwrap();
    }
    assert_eq!(registry.entries().len(), 10);
    assert!(
        registry
            .entries()
            .iter()
            .all(|e| !e.enabled && e.grants.is_empty() && e.manifest.toolbar_action.is_some())
    );
    assert!(!registry.plan().has_page_policy());
    for bytes in tools::DEV_FIXTURES {
        let m = manifest(bytes);
        assert!(m.review()[0].len() > 10);
        for (field, val) in [
            ("permissions", json!(["toolbarAction", "passwordPicker"])),
            ("toolbar_action", json!("runArbitraryScript")),
            ("host_permissions", json!(["https://unrelated.example/*"])),
            ("grants", json!([])),
            ("page", json!(["wrapCode"])),
        ] {
            let mut item = json(bytes);
            item[field] = val;
            if field == "host_permissions"
                && matches!(
                    m.toolbar_action,
                    Some(
                        tools::Tool::Recipes
                            | tools::Tool::Images
                            | tools::Tool::Night
                            | tools::Tool::Media
                            | tools::Tool::Consent
                            | tools::Tool::Archive
                    )
                )
            {
                let recipe = manifest(&serde_json::to_vec(&item).unwrap());
                assert!(recipe.matches_site("https://unrelated.example"));
                assert!(!recipe.matches_site("https://outside.example"));
            } else {
                reject(item);
            }
        }
    }
    let mut saved = serde_json::to_value(registry).unwrap();
    saved[0]["grants"] =
        json!([{"origin":"https://www.youtube.com","enabled":true,"rule":{"consent":"accept"}}]);
    let restored: Registry = serde_json::from_value(saved).unwrap();
    assert!(restored.is_empty());
}

#[test]
fn legacy_upgrade_preserves_pins_rules_and_identity_not_changed_scope() {
    let old = json!([{"manifest":{"enzim_manifest_version":1,"id":"night-palette","name":"Night Palette","version":"1.0","permissions":["toolbarAction"],"host_permissions":[],"toolbar_action":"night"},"enabled":true,"pinned":true,"grants":[{"origin":"https://reading.example","enabled":true,"rule":{"night":"warm"}}]}]);
    let mut reg: Registry = serde_json::from_value(old).unwrap();
    let before = reg.revision().to_owned();
    assert_eq!(reg.entries().len(), 1);
    let next = manifest(tools::DEV_FIXTURES[9]);
    assert!(reg.install("stale", next.clone()).is_err());
    reg.install(&before, next.clone()).unwrap();
    let e = &reg.entries()[0];
    assert!(e.pinned && e.enabled && e.grants[0].enabled);
    assert_eq!(e.manifest.name, "Dark Pages");
    assert_eq!(e.grants[0].rule, tools::Rule::Night("warm".into()));
    assert_eq!(reg.plan().startup.len(), 1);
    let rev = reg.revision().to_owned();
    assert!(reg.install(&rev, next.clone()).is_err());
    let mut bad = next.clone();
    bad.version = "1.00".into();
    assert!(reg.install(&rev, bad).is_err());
    let mut other = manifest(tools::DEV_FIXTURES[5]);
    other.id = next.id.clone();
    other.version = "9".into();
    assert!(reg.install(&rev, other).is_err());
    assert_eq!(reg.revision(), rev);
    let mut good = next;
    good.version = "1.10".into();
    reg.install(&rev, good).unwrap();
    let revision = reg.revision().to_owned();
    reg.change(&revision, "night-palette", Some(false)).unwrap();
    assert!(reg.plan().startup.is_empty());
    let revision = reg.revision().to_owned();
    assert!(
        reg.edit(&revision, "night-palette", tools::Edit::Toggle(0))
            .is_err()
    );
    let revision = reg.revision().to_owned();
    reg.change(&revision, "night-palette", None).unwrap();
    assert!(reg.is_empty());
}
#[test]
fn author_commands_cannot_supply_grants_network_or_unbounded_steps() {
    let data = tools::DEV_FIXTURES[7];
    for choice in [
        json!({"name":"A","steps":[{"hide":"input"}]}),
        json!({"name":"B","steps":[{"hide":"#x {color:red}"}]}),
        json!({"name":"C","steps":[{"eval":"secret"}]}),
        json!({"name":"D","steps":[{"wrap":"pre"}],"enabled":true}),
        json!({"name":"E","steps":[{"wrap":"pre"}],"match":"https://wrong.test/*"}),
        json!({"name":"F","steps":vec![json!({"space":"p"});13]}),
    ] {
        let mut d = json(data);
        d["commands"] = json!([choice]);
        reject(d);
    }
    let mut d = json(data);
    d["toolbar_action"] = json!("gain");
    reject(d);
    let mut d = json(data);
    let command = d["commands"][0].clone();
    d["commands"] = json!(vec![command; 9]);
    reject(d);
}

#[test]
fn extension_incremental_grants_preserve_other_worlds_and_match_a_cold_restore() {
    use tools::{Edit, Grant, Inline, Rule};
    let mut registry = Registry::default();
    for bytes in [
        tools::DEV_FIXTURES[4],
        tools::DEV_FIXTURES[9],
        tools::DEV_FIXTURES[0],
        QUIET,
    ] {
        let m = manifest(bytes);
        let id = m.id.clone();
        registry.add(m).unwrap();
        enable(&mut registry, &id);
    }
    let save = |origin: &str, rule| {
        Edit::Save(Grant {
            origin: origin.into(),
            enabled: true,
            rule,
        })
    };
    let origin = "https://reading.example";
    let apply = |r: &mut Registry, id: &str, edit| {
        let revision = r.revision().to_owned();
        r.edit(&revision, id, edit)
    };
    apply(
        &mut registry,
        "night-palette",
        save(origin, Rule::Night("ink".into())),
    )
    .unwrap();
    apply(&mut registry, "tab-gain", save(origin, Rule::Level(64))).unwrap();
    let original = Arc::clone(registry.plan());
    let rev = registry.revision().to_owned();
    registry.pin(&rev, "tab-gain").unwrap();
    assert!(Arc::ptr_eq(&original, registry.plan()));
    assert!(registry.edit(&rev, "tab-gain", Edit::Toggle(0)).is_err());
    assert!(apply(&mut registry, "tab-gain", save(origin, Rule::Level(140))).is_err());
    assert!(
        apply(
            &mut registry,
            "night-palette",
            save("https://bad.example/x", Rule::Night("warm".into()))
        )
        .is_err()
    );
    assert!(Arc::ptr_eq(&original, registry.plan()));
    for (id, edit) in [
        ("tab-gain", Edit::Toggle(0)),
        ("tab-gain", Edit::Toggle(0)),
        ("tab-gain", save(origin, Rule::Level(91))),
        (
            "youtube-tools",
            save("https://www.youtube.com", Rule::Inline(Inline::Player)),
        ),
        ("youtube-tools", Edit::Remove(0)),
        ("tab-gain", Edit::Remove(0)),
    ] {
        apply(&mut registry, id, edit).unwrap();
        let current = registry.plan();
        let restored: Registry =
            serde_json::from_slice(&serde_json::to_vec(&registry).unwrap()).unwrap();
        assert_eq!(current.startup, restored.plan().startup);
        assert_eq!(current.inline_video, restored.plan().inline_video);
        assert_eq!(current.tools, restored.plan().tools);
        assert_eq!(current.injections, restored.plan().injections);
        assert_eq!(current.network, restored.plan().network);
        assert_eq!(current.context_tools, restored.plan().context_tools);
        assert_eq!(registry.revision(), restored.revision());
        assert!(Arc::ptr_eq(
            original.network.as_ref().unwrap(),
            current.network.as_ref().unwrap()
        ));
        assert!(Arc::ptr_eq(
            original.startup.last().unwrap(),
            current.startup.last().unwrap()
        ));
    }
    assert_eq!(registry.plan().startup.len(), 1);
    assert!(!registry.plan().inline_video);
}

#[test]
fn extension_menu_eligibility_stays_bound_to_the_current_origin_and_enabled_owner() {
    use enzui_webkit::{page::ContextTarget, web::PolicyUrl};
    let mut registry = Registry::default();
    let mut target = ContextTarget {
        image: Some(PolicyUrl::new("https://assets.example/logo.png")),
        ..Default::default()
    };
    let url = "https://news.example/story";
    registry.add(manifest(tools::DEV_FIXTURES[2])).unwrap();
    assert_eq!(registry.context_hits(url, &target).count(), 0);
    enable(&mut registry, "image-lookup");
    assert_eq!(registry.context_hits(url, &target).count(), 1);
    for invalid in [
        "http://news.example",
        "https://user@news.example/",
        "https://news.example:8443/",
        "about:blank",
    ] {
        assert_eq!(registry.context_hits(invalid, &target).count(), 0);
    }
    target.editable = true;
    assert_eq!(registry.context_hits(url, &target).count(), 0);
    target.editable = false;
    let revision = registry.revision().to_owned();
    registry
        .change(&revision, "image-lookup", Some(false))
        .unwrap();
    assert!(!registry.plan().context_tools);
    assert_eq!(registry.context_hits(url, &target).count(), 0);
}
