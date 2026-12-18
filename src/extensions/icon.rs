//! Package icon snapshots. Parse an intentionally small subset of SVG, never
//! give the renderer a filename, an XML input string or a package-supplied URI.
use super::*;
use enzui_widgets::icon::IconSource;
use rustix::fs::{Mode, OFlags};
use std::fmt::Write as _;
use std::path::Component;

const MAX_ICON: usize = 4096;
const NS: &str = "http://www.w3.org/2000/svg";
const INVALID: &str =
    "Use a 24×24 SVG up to 4 KiB: outline or flat #RRGGBB paths and circles, no styles or links.";
const NAMES: &[&str] = &[
    "puzzle",
    "book-open",
    "bookmark",
    "camera",
    "check",
    "clock",
    "code",
    "download",
    "eraser",
    "eye",
    "file-text",
    "folder-open",
    "globe",
    "heart",
    "history",
    "image",
    "layers",
    "link",
    "list",
    "moon",
    "music",
    "pin",
    "play",
    "search",
    "settings",
    "shield",
    "shield-check",
    "skip-forward",
    "sliders-horizontal",
    "star",
    "sun",
    "volume-2",
    "zap",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Icon {
    Symbol(String),
    Svg(String),
    File(String),
}

impl Manifest {
    pub(crate) fn icon_source(&self) -> IconSource {
        if let Some(handle) = &self.artwork {
            return handle.clone();
        }
        if let Some(Icon::Symbol(s)) = &self.icon
            && NAMES.contains(&s.as_str())
        {
            return IconSource::Named(s.clone());
        }
        IconSource::Named("puzzle".into())
    }
    pub(super) fn prepare_art(&mut self, dir: Option<&std::fs::File>) -> Result<(), String> {
        self.artwork = None;
        let input = match &self.icon {
            None => return Ok(()),
            Some(Icon::Symbol(s)) if NAMES.contains(&s.as_str()) => return Ok(()),
            Some(Icon::Symbol(_)) => return Err("Use an approved monochrome icon symbol.".into()),
            Some(Icon::File(name)) => {
                let parent =
                    dir.ok_or("Package icon must be embedded in the installed snapshot.")?;
                let valid = name.strip_suffix(".svg").is_some_and(|stem| {
                    (1..=48).contains(&stem.len())
                        && stem
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                });
                if !valid {
                    return Err("Use one local SVG filename, not a path or URL.".into());
                }
                let f = file_at(parent, name)?;
                String::from_utf8(super::Manifest::bounded(f, MAX_ICON)?).map_err(|_| INVALID)?
            }
            Some(Icon::Svg(text)) => text.clone(),
        };
        let canonical = sanitize(&input).ok_or(INVALID)?;
        let handle = iced::widget::svg::Handle::from_memory(canonical.as_bytes().to_vec());
        self.artwork = Some(if canonical.contains("=\"#") {
            IconSource::Svg(handle)
        } else {
            IconSource::SymbolicSvg(handle)
        });
        self.icon = Some(Icon::Svg(canonical));
        Ok(())
    }
    pub(super) fn icon_review(&self) -> &'static str {
        if matches!(self.artwork, Some(IconSource::Svg(_))) {
            return "Icon · checked flat-color SVG snapshot";
        }
        match self.icon {
            Some(Icon::Svg(_)) => "Icon · checked monochrome SVG snapshot",
            Some(Icon::Symbol(_)) => "Icon · built-in outline symbol",
            _ => "Icon · default puzzle",
        }
    }
}

// Hold the same directory descriptor for both files. NOFOLLOW on the last
// component alone is insufficient if an ancestor or the package is replaced.
pub(super) fn package_dir(path: &Path) -> Result<std::fs::File, String> {
    let error = "Cannot open the selected extension directory safely.";
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut fd = rustix::fs::open(
        if path.is_absolute() { "/" } else { "." },
        flags,
        Mode::empty(),
    )
    .map_err(|_| error)?;
    for item in path.parent().ok_or(error)?.components() {
        match item {
            Component::Normal(name) => {
                fd = rustix::fs::openat(&fd, name, flags, Mode::empty()).map_err(|_| error)?;
            }
            Component::RootDir | Component::CurDir => {}
            _ => return Err(error.into()),
        }
    }
    Ok(fd.into())
}
pub(super) fn file_at(
    dir: &std::fs::File,
    name: impl AsRef<std::ffi::OsStr>,
) -> Result<std::fs::File, String> {
    let fd = rustix::fs::openat(
        dir,
        name.as_ref(),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| "Cannot open the selected extension file or local icon.".to_owned())?;
    Ok(fd.into())
}

fn number(s: &str) -> Option<f32> {
    if s.is_empty()
        || s.len() > 5
        || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || s.starts_with('.')
        || s.ends_with('.')
        || s.split_once('.').is_some_and(|(_, f)| f.len() > 2)
    {
        return None;
    }
    s.parse::<f32>().ok().filter(|v| (0.0..=24.0).contains(v))
}
fn outline(s: &str, budget: &mut usize) -> Option<String> {
    let mut tokens = s.split_ascii_whitespace();
    let mut result = String::new();
    let mut point: Option<(f32, f32)> = None;
    let mut drawn = false;
    while let Some(op) = tokens.next() {
        *budget = budget.checked_sub(1)?;
        let n = match op {
            "M" | "L" => 2,
            "H" | "V" => 1,
            "Q" => 4,
            "C" => 6,
            "Z" => 0,
            _ => return None,
        };
        if op != "M" && point.is_none() {
            return None;
        }
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(op);
        let mut values = [0f32; 6];
        for v in values.iter_mut().take(n) {
            *v = number(tokens.next()?)?;
            result.push(' ');
            result.push_str(&v.to_string());
        }
        let next = match op {
            "Z" => None,
            "H" => Some((values[0], point?.1)),
            "V" => Some((point?.0, values[0])),
            _ => Some((values[n - 2], values[n - 1])),
        };
        if op != "M" && next.is_some() && point != next {
            drawn = true;
        }
        point = next;
    }
    drawn.then_some(result)
}
// Resolve pigment literally. No CSS values, references or external resources.
// A coloured glyph explicitly describes every layer. Symbolic outlines are
// kept on their original canonical path so existing digests do not change.
fn pigment(v: &str) -> Option<String> {
    let rgb = v.strip_prefix('#')?;
    (rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", rgb.to_ascii_lowercase()))
}
fn paint(node: roxmltree::Node<'_, '_>, geometry: usize) -> Option<String> {
    let extra = node.attributes().len().checked_sub(geometry)?;
    match (
        extra,
        node.attribute("fill"),
        node.attribute("stroke"),
        node.attribute("stroke-width"),
    ) {
        (1, Some(rgb), None, None) => Some(format!(r#" fill="{}""#, pigment(rgb)?)),
        (3, Some("none"), Some(rgb), Some(w)) => {
            let n = number(w)?;
            if !(0.5..=4.).contains(&n) {
                return None;
            }
            Some(format!(
                r#" fill="none" stroke="{}" stroke-width="{n}""#,
                pigment(rgb)?
            ))
        }
        _ => None,
    }
}
fn sanitize(s: &str) -> Option<String> {
    if s.len() > MAX_ICON
        || !s.is_ascii()
        || s.contains('&')
        || s.contains("<!")
        || s.contains("<?")
        || s.contains("xmlns:")
    {
        return None;
    }
    let doc = roxmltree::Document::parse_with_options(
        s,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 64,
        },
    )
    .ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg"
        || root.tag_name().namespace() != Some(NS)
        || root.attribute("viewBox") != Some("0 0 24 24")
    {
        return None;
    }
    let mut width = 2.;
    for a in root.attributes() {
        if a.namespace().is_some() {
            return None;
        }
        match (a.name(), a.value()) {
            ("viewBox", "0 0 24 24")
            | ("stroke", "currentColor")
            | ("fill", "none")
            | ("stroke-linejoin" | "stroke-linecap", "round")
            | ("width" | "height", "24") => (),
            ("stroke-width", s) => {
                width = number(s)?;
                if !(1.0..=3.0).contains(&width) {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let colored = root
        .children()
        .filter(roxmltree::Node::is_element)
        .any(|n| n.has_attribute("fill") || n.has_attribute("stroke"));
    if colored && (root.has_attribute("stroke") || root.has_attribute("stroke-width")) {
        return None;
    }
    let mut result = if colored {
        format!(
            r#"<svg xmlns="{NS}" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-linejoin="round">"#
        )
    } else {
        format!(
            r#"<svg xmlns="{NS}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">"#
        )
    };
    let mut budget = 96;
    let mut count = 0;
    for node in root.children() {
        if node.is_text() && node.text()?.trim().is_empty() {
            continue;
        }
        count += 1;
        if count > 24
            || !node.is_element()
            || node.has_children()
            || node.tag_name().namespace() != Some(NS)
            || node.attributes().any(|a| a.namespace().is_some())
        {
            return None;
        }
        let shape = node.tag_name().name();
        let geometry = match shape {
            "path" => 1,
            "circle" => 3,
            _ => return None,
        };
        let paint = if colored {
            paint(node, geometry)?
        } else if node.attributes().len() == geometry {
            String::new()
        } else {
            return None;
        };
        match shape {
            "path" => {
                let d = outline(node.attribute("d")?, &mut budget)?;
                write!(result, r#"<path{paint} d="{d}"/>"#).expect("SVG string");
            }
            "circle" => {
                let x = number(node.attribute("cx")?)?;
                let y = number(node.attribute("cy")?)?;
                let r = number(node.attribute("r")?)?;
                if r < 0.5 || x - r < 0. || y - r < 0. || x + r > 24. || y + r > 24. {
                    return None;
                }
                write!(result, r#"<circle{paint} cx="{x}" cy="{y}" r="{r}"/>"#)
                    .expect("SVG string");
            }
            _ => return None,
        }
    }
    result.push_str("</svg>");
    (count > 0 && result.len() <= MAX_ICON).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    const THIRD: &[u8] = tools::DEV_FIXTURES[7];
    fn sample(icon: Value) -> Vec<u8> {
        let mut v: Value = serde_json::from_slice(THIRD).unwrap();
        v["icon"] = icon;
        serde_json::to_vec(&v).unwrap()
    }
    fn svg(path: &str) -> String {
        format!(r#"<svg xmlns="{NS}" viewBox="0 0 24 24">{path}</svg>"#)
    }
    #[test]
    fn artwork_is_rebuilt_from_geometry_and_cached() {
        let raw = svg(r#"<path d="M 1.0 0 L 12 23 Z"/><circle cx="4" cy="3" r="1.5"/>"#);
        let canonical = sanitize(&raw).unwrap();
        assert_ne!(raw, canonical);
        assert_eq!(sanitize(&canonical), Some(canonical.clone()));
        let m = Manifest::parse(&sample(json!({"svg":raw}))).unwrap();
        assert!(m.icon_source().is_symbolic());
        assert_eq!(serde_json::to_value(&m).unwrap()["icon"]["svg"], canonical);
        assert!(
            matches!(Manifest::parse(&sample(json!({"symbol":"book-open"}))).unwrap().icon_source(),IconSource::Named(s)if s=="book-open")
        );
    }
    #[test]
    fn active_markup_and_unbounded_geometry_are_refused() {
        for unsafe_element in [
            "<script/>",
            "<foreignObject/>",
            "<use href='a'/>",
            "<image href='b'/>",
            "<style/>",
            "<animate/>",
            "<path fill='red' d='M 2 3 H 8'/>",
            "<path onload='x' d='M 2 3 H 8'/>",
            "<path d='M 0 0 L 25 0'/>",
            "<path d='M 2 0 L -1 0'/>",
            "<path d='M 0 2 L NaN 0'/>",
            "<path d='M 0 0 L 1e5 2'/>",
            "<path d='M 1 1 Z'/>",
            "<path d='L 1 1'/>",
            "<path d='M 2 3 Q 1 2'/>",
            "<path d='M 0 1 H 2'><animate/></path>",
            "<circle cx='2' cy='8' r='8'/>",
            "<circle cx='8' cy='8' r='0'/>",
            "<!--x-->",
            "<path d='M 0 0 L 1 1' xmlns='https://invalid.test/'/>",
        ] {
            assert!(sanitize(&svg(unsafe_element)).is_none(), "{unsafe_element}");
        }
        let good = svg("<path d='M 0 0 L 2 3'/>");
        for bad in [
            good.replace("<svg ", "<svg onload='test' "),
            good.replace("0 0 24 24", "0 0 24 2400"),
            good.replace("<svg ", "<svg style='stroke:url(x)' "),
            format!("<!DOCTYPE svg>{good}"),
            format!("<?xml-stylesheet href='a'?>{good}"),
            svg(&"<path d='M 0 0 L 2 3'/>".repeat(25)),
            svg(&format!("<path d='M 0 0 {}'/>", "H 1 ".repeat(97))),
            format!("{}{}", good, " ".repeat(4096)),
        ] {
            assert!(sanitize(&bad).is_none());
        }
        for bad in [
            json!({"symbol":"unknown"}),
            json!({"symbol":"star","svg":"x"}),
            json!({"svg":"https://example.test/x.svg"}),
            json!({"file":"icon.svg"}),
        ] {
            assert!(Manifest::parse(&sample(bad)).is_err());
        }
    }
    #[test]
    fn sibling_snapshot_rejects_traversal_and_symlinks_and_persists_without_files() {
        use std::{fs, os::unix::fs::symlink};
        let root = std::env::temp_dir().join(format!("package-icons-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let package = root.join("local");
        fs::create_dir(&package).unwrap();
        let path = package.join("manifest.json");
        fs::write(package.join("icon.svg"), svg("<path d='M 2 3 H 8'/>")).unwrap();
        symlink(package.join("icon.svg"), package.join("linked.svg")).unwrap();
        symlink(&package, root.join("alias")).unwrap();
        for file in [
            "../icon.svg",
            "/icon.svg",
            "sub/icon.svg",
            "..",
            "linked.svg",
            "missing.svg",
            "file:icon.svg",
            "https://example.test/i.svg",
        ] {
            fs::write(&path, sample(json!({"file":file}))).unwrap();
            assert!(Manifest::read(&path).is_err());
        }
        fs::write(&path, sample(json!({"file":"icon.svg"}))).unwrap();
        assert!(Manifest::read(&root.join("alias/manifest.json")).is_err());
        let mut registry = Registry::default();
        registry.add(Manifest::read(&path).unwrap()).unwrap();
        let mut saved = serde_json::to_value(&registry).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert!(saved[0]["manifest"]["icon"]["svg"].is_string());
        let restored: Registry = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(registry.revision(), restored.revision());
        assert!(restored.entries()[0].manifest.icon_source().is_app_owned());
        for corrupt in [
            json!({"file":"icon.svg"}),
            json!({"svg":"not svg"}),
            json!({"symbol":"lost-symbol"}),
        ] {
            saved[0]["manifest"]["icon"] = corrupt;
            let restored: Registry = serde_json::from_value(saved.clone()).unwrap();
            assert!(
                matches!(restored.entries()[0].manifest.icon_source(),IconSource::Named(s) if s=="puzzle")
            );
        }
    }
    #[test]
    fn flat_colors_are_strict_idempotent_and_never_tinted() {
        let shape = svg(
            r##"<path fill="#AB2200" d="M 2 2 L 16 12 L 2 21 Z"/><circle fill="none" stroke="#8899AA" stroke-width="2.5" cx="10" cy="10" r="6"/>"##,
        );
        let canonical = sanitize(&shape).unwrap();
        assert_eq!(sanitize(&canonical), Some(canonical.clone()));
        assert!(canonical.contains("#ab2200"));
        let data = sample(json!({"svg":shape}));
        let snap = Manifest::parse(&data).unwrap();
        assert!(matches!(snap.icon_source(), IconSource::Svg(_)));
        assert!(snap.icon_review().contains("flat-color"));
        for attr in [
            "red",
            "url(#mask)",
            "currentColor",
            "#abc",
            "#aa008855",
            "#aa0x00",
            "var(--bg)",
            "none",
            " #fff000",
        ] {
            assert!(sanitize(&shape.replace("#AB2200", attr)).is_none());
        }
        for bad in [
            shape.replace("2.5", "4.1"),
            shape.replace("<path ", "<path style='color:red' "),
            shape.replace("<path ", "<path href='https://example.org' "),
            shape.replace("<svg ", "<svg stroke='currentColor' "),
            shape.replace("fill=\"#AB2200\"", ""),
            shape.replace("cx=\"10\"", "onclick=\"x\""),
            shape.replace("stroke-width=\"2.5\"", "filter=\"url(#x)\""),
        ] {
            assert!(sanitize(&bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn ten_standalone_packages_have_distinct_art_and_source_matches_portable() {
        let mut art = BTreeSet::new();
        for data in tools::DEV_FIXTURES {
            let portable = Manifest::parse(data).unwrap();
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("dev-extensions/src");
            let local = Manifest::read(&root.join(&portable.id).join("manifest.json")).unwrap();
            assert_eq!(local.digest(), portable.digest());
            assert!(matches!(portable.icon_source(), IconSource::Svg(_)));
            assert!(portable.popup_style.is_some());
            let Some(Icon::Svg(svg)) = portable.icon else {
                panic!("missing SVG")
            };
            assert!(art.insert(svg));
        }
    }
}
