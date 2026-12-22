//! Bundled Fluent locale catalogs with automatic discovery and English fallback.

use enzui_core::localization::{self, Catalog, CatalogBuilder, Locale, Localizer};
use std::{collections::BTreeMap, sync::OnceLock};

include!(concat!(env!("OUT_DIR"), "/embedded_locales.rs"));

fn build_catalog(entries: &[(&str, &str)]) -> Catalog {
    let mut builder = CatalogBuilder::new();
    for &(locale, source) in entries {
        if locale == "en-US" {
            builder
                .add_resource(locale, source)
                .expect("valid embedded English browser catalog");
        } else if let Err(error) = builder.add_resource(locale, source) {
            eprintln!("warning: skipping invalid browser locale {locale:?}: {error}");
        }
    }
    builder.build()
}

pub(crate) fn localizer() -> &'static Localizer {
    static LOCALIZER: OnceLock<Localizer> = OnceLock::new();
    LOCALIZER.get_or_init(|| {
        Localizer::new(
            build_catalog(&EMBEDDED_LOCALES),
            localization::preferred_locales(),
            Locale::default(),
        )
    })
}

/// Static-lifetime translated label for the active locale (cached per process locale).
pub(crate) fn tr(key: &'static str) -> &'static str {
    static CACHE: OnceLock<BTreeMap<&'static str, String>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let loc = localizer();
        let english = EMBEDDED_LOCALES
            .iter()
            .find(|(tag, _)| *tag == "en-US")
            .map(|(_, src)| *src)
            .unwrap_or_default();
        english
            .lines()
            .filter_map(|line| {
                let (k, v) = line.split_once(" = ")?;
                if v.contains('$') {
                    return None;
                }
                Some((k, loc.text(k)))
            })
            .collect()
    });
    map.get(key).map_or(key, String::as_str)
}
