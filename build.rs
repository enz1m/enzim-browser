//! Prepare bundled rule sources and runtime-specific native filter bytecode.

#[path = "src/cosmetic_engine.rs"]
mod cosmetic_engine;
#[path = "src/filter_rules.rs"]
mod filter_rules;

use sha2::Digest;

use std::{
    collections::BTreeSet,
    env,
    fmt::Write as FmtWrite,
    fs,
    io::Write as IoWrite,
    path::{Path, PathBuf},
    process::Command,
};

fn is_valid_bcp47(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let Some(lang) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    for sub in parts {
        if !(1..=8).contains(&sub.len()) || !sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return false;
        }
    }
    true
}

fn generate_embedded_locales(root: &Path, out: &Path) {
    let locales_dir = root.join("assets/locales");
    println!("cargo:rerun-if-changed=assets/locales");
    let mut seen = BTreeSet::new();
    let mut entries: Vec<(String, PathBuf)> = fs::read_dir(&locales_dir)
        .expect("read assets/locales")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("ftl") {
                return None;
            }
            let stem = path.file_stem()?.to_str()?.to_owned();
            if !is_valid_bcp47(&stem) {
                println!(
                    "cargo:warning=ignoring non-BCP-47 locale filename: {}",
                    path.display()
                );
                return None;
            }
            if !seen.insert(stem.to_ascii_lowercase()) {
                println!("cargo:warning=ignoring duplicate locale tag: {stem}");
                return None;
            }
            println!("cargo:rerun-if-changed={}", path.display());
            Some((stem, path))
        })
        .collect();
    entries.sort_by(|a, b| (a.0 != "en-US", &a.0).cmp(&(b.0 != "en-US", &b.0)));

    let mut generated = format!(
        "const EMBEDDED_LOCALES: [(&str, &str); {}] = [\n",
        entries.len()
    );
    for (tag, path) in &entries {
        let path_str = path.to_str().expect("UTF-8 locale path");
        writeln!(generated, "    ({tag:?}, include_str!({path_str:?})),")
            .expect("write locale entry");
    }
    generated.push_str("];\n");
    fs::write(out.join("embedded_locales.rs"), generated).expect("write embedded_locales.rs");
}

fn main() {
    let mut cargo = std::io::stdout().lock();
    for path in [
        "src/filter_rules.rs",
        "src/cosmetic_engine.rs",
        "resources/filters",
        "tools/compile_native_filters.py",
        "DEPENDENCIES.json",
    ] {
        writeln!(cargo, "cargo:rerun-if-changed={path}").expect("publish build dependency");
    }
    writeln!(
        cargo,
        "cargo:rerun-if-env-changed=ENZIM_BROWSER_FLATPAK_BUILD"
    )
    .expect("publish Flatpak build dependency");
    if env::var_os("ENZIM_BROWSER_FLATPAK_BUILD").is_some() {
        writeln!(
            cargo,
            "cargo:rerun-if-changed=/usr/local/share/enzim-webkit/runtime.ini"
        )
        .expect("publish shared SDK dependency");
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    generate_embedded_locales(&root, &out);
    fs::write(
        out.join("cosmetic-engine.bin"),
        cosmetic_engine::build(false).serialize(),
    )
    .expect("write prepared cosmetic engine");
    let modes = [5, 6, 9, 10];
    let bundles =
        modes.map(|mode| filter_rules::convert(mode, true).expect("bundled filter conversion"));
    for (mode, bundle) in modes.iter().zip(&bundles) {
        fs::write(out.join(format!("filters-{mode}.json")), &bundle.json)
            .expect("write filter source");
    }
    let native = env::var_os("CARGO_FEATURE_WPE").is_some()
        && env::var("HOST").ok() == env::var("TARGET").ok();
    if native {
        let status = Command::new("python3")
            .arg(root.join("tools/compile_native_filters.py"))
            .arg(&out)
            .status()
            .expect("start native filter compiler");
        assert!(status.success(), "native filter preparation failed");
        writeln!(
            cargo,
            "cargo:rustc-env=ENZIM_NATIVE_FILTER_OUTPUT={}",
            out.display()
        )
        .expect("publish native filter store");
    }
    let mut generated = String::from(
        "type BundledFilter = (&'static str, &'static [u8], usize, usize, usize);\nfn bundled(mode: usize) -> Option<BundledFilter> {\nmatch mode {\n",
    );
    for (mode, bundle) in modes.iter().zip(&bundles) {
        let bytecode = if native {
            let bytes =
                format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/native/{mode}.bin\"))");
            // Flatpak installs the same bytecode separately. Keep it embedded for seed tests.
            if env::var_os("ENZIM_BROWSER_FLATPAK_BUILD").is_some() {
                format!("{{ #[cfg(test)] {{ {bytes} }} #[cfg(not(test))] {{ &[] }} }}")
            } else {
                bytes
            }
        } else {
            "&[]".to_owned()
        };
        writeln!(generated, "{mode} => Some((include_str!(concat!(env!(\"OUT_DIR\"), \"/filters-{mode}.json\")), {bytecode}, {}, {}, {})),", bundle.input, bundle.converted, bundle.rules).expect("write generated rule match");
    }
    generated.push_str("_ => None,\n}\n}\n");
    generated.push_str("fn bundled_identity(mode: usize) -> Option<&'static str> { match mode {\n");
    for (mode, bundle) in modes.iter().zip(&bundles) {
        let identifier = format!(
            "enzui-rules-v1-{:x}",
            sha2::Sha256::digest(bundle.json.as_bytes())
        );
        writeln!(generated, "{mode} => Some({identifier:?}),")
            .expect("write prepared native identity");
    }
    generated.push_str("_ => None,\n}\n}\n");
    fs::write(out.join("bundled_filters.rs"), generated).expect("write bundled filter module");
}
