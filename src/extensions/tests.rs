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
