//! Translate a closed, data-only userscript dialect. Imported source is never
//! stored or evaluated. Even an unrecognized trailing statement rejects the file.
use super::{Recipe, Step};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Token<'a> {
    Word(&'a str),
    Literal(&'a str),
}

fn tokens(mut body: &str) -> Option<Vec<Token<'_>>> {
    let mut result = Vec::new();
    while !body.is_empty() {
        body = body.trim_start();
        if body.is_empty() {
            break;
        }
        if result.len() >= 768 {
            return None;
        }
        if let Some(comment) = body.strip_prefix("//") {
            body = comment.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(comment) = body.strip_prefix("/*") {
            body = comment.split_once("*/")?.1;
        } else if let Some(quotes @ ('\'' | '"' | '`')) = body.chars().next() {
            let (literal, rest) = body.get(quotes.len_utf8()..)?.split_once(quotes)?;
            if literal.contains('\\')
                || literal.contains("${")
                || quotes != '`' && literal.contains(['\n', '\r'])
            {
                return None;
            }
            result.push(Token::Literal(literal));
            body = rest;
        } else {
            let n = if body.starts_with("=>") {
                2
            } else if body.starts_with(['{', '}', '(', ')', '.', ';', ',', '=']) {
                1
            } else {
                body.bytes()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                    .count()
            };
            if n == 0 {
                return None;
            }
            result.push(Token::Word(body.get(..n)?));
            body = body.get(n..)?;
        }
    }
    Some(result)
}

struct Parser<'a> {
    rest: &'a [Token<'a>],
    grant: &'a str,
    steps: Vec<Step>,
}
impl<'a> Parser<'a> {
    fn take(&mut self, word: &str) -> bool {
        if self.rest.first() != Some(&Token::Word(word)) {
            return false;
        }
        self.rest = &self.rest[1..];
        true
    }
    fn need(&mut self, word: &str) -> Option<()> {
        self.take(word).then_some(())
    }
    fn literal(&mut self) -> Option<&'a str> {
        let Token::Literal(literal) = self.rest.first()? else {
            return None;
        };
        self.rest = &self.rest[1..];
        Some(literal)
    }
    fn step(&mut self, target: &str, key: &str, value: &str, camel: bool) -> Option<()> {
        if self.steps.len() >= 12 || !Step::valid_target(target) {
            return None;
        }
        let s = target.to_owned();
        let key = if camel {
            match key {
                "whiteSpace" => "white-space",
                "maxWidth" => "max-width",
                "fontSize" => "font-size",
                "fontFamily" => "font-family",
                "textAlign" => "text-align",
                "lineHeight" => "line-height",
                "textDecoration" => "text-decoration",
                "fontStyle" => "font-style",
                "fontWeight" => "font-weight",
                "display" | "outline" => key,
                _ => return None,
            }
        } else {
            key
        };
        self.steps.push(match (key, value) {
            ("display", "none") => Step::Hide(s),
            ("white-space", "pre-wrap") => Step::Wrap(s),
            ("max-width", "96vw") => Step::Widen(s),
            ("font-size", "1.2em") => Step::Enlarge(s),
            ("outline", "3px solid #d88a21") => Step::Highlight(s),
            ("text-align", "center") => Step::Center(s),
            ("line-height", "1.7") => Step::Space(s),
            ("text-decoration", "underline") => Step::Underline(s),
            ("font-family", "monospace") => Step::Mono(s),
            ("font-weight", "bold") => Step::Bold(s),
            ("font-style", "italic") => Step::Italic(s),
            ("text-align", "justify") => Step::Justify(s),
            ("max-width", "none") => Step::Expand(s),
            ("white-space", "normal") => Step::Normal(s),
            _ => return None,
        });
        Some(())
    }
    fn css(&mut self, body: &str) -> Option<()> {
        for block in body.trim().strip_suffix('}')?.split('}') {
            let (selectors, properties) = block.split_once('{')?;
            for target in selectors.split(',') {
                for property in properties.trim().trim_end_matches(';').split(';') {
                    let (key, value) = property.split_once(':')?;
                    let raw = value.trim();
                    self.step(
                        target.trim(),
                        key.trim(),
                        raw.strip_suffix("!important").unwrap_or(raw).trim_end(),
                        false,
                    )?;
                }
            }
        }
        Some(())
    }
    fn assign(&mut self, target: &str) -> Option<()> {
        self.need(".")?;
        self.need("style")?;
        self.need(".")?;
        if self.take("setProperty") {
            self.need("(")?;
            let prop = self.literal()?;
            self.need(",")?;
            let value = self.literal()?;
            if self.take(",") && self.literal()? != "important" {
                return None;
            }
            self.need(")")?;
            self.step(target, prop, value, false)
        } else {
            let Token::Word(key) = *self.rest.first()? else {
                return None;
            };
            self.rest = &self.rest[1..];
            self.need("=")?;
            let value = self.literal()?;
            self.step(target, key, value, true)
        }
    }
    fn document(&mut self) -> Option<()> {
        self.need(".")?;
        if self.take("querySelectorAll") {
            self.need("(")?;
            let targets = self.literal()?;
            self.need(")")?;
            self.need(".")?;
            self.need("forEach")?;
            self.need("(")?;
            let paren = self.take("(");
            let Token::Word(param) = *self.rest.first()? else {
                return None;
            };
            if !matches!(
                param,
                "el" | "item" | "node" | "element" | "e" | "p" | "block" | "heading"
            ) {
                return None;
            }
            self.rest = &self.rest[1..];
            if paren {
                self.need(")")?;
            }
            self.need("=>")?;
            let block = self.take("{");
            let start = self.rest;
            for target in targets.split(',') {
                self.rest = start;
                self.need(param)?;
                self.assign(target.trim())?;
            }
            if block {
                self.take(";");
                self.need("}")?;
            }
            self.need(")")?;
            Some(())
        } else {
            let id = self.take("getElementById");
            if !id {
                self.need("querySelector")?;
            }
            self.need("(")?;
            let target = self.literal()?;
            self.need(")")?;
            if id {
                self.assign(&format!("#{target}"))
            } else if target.starts_with('#') {
                self.assign(target)
            } else {
                None
            }
        }
    }
    fn compile(mut self) -> Option<Vec<Step>> {
        let enclosed = self.take("(");
        if enclosed {
            let arrow = !self.take("function");
            self.need("(")?;
            self.need(")")?;
            if arrow {
                self.need("=>")?;
            }
            self.need("{")?;
        }
        if self.rest.first() == Some(&Token::Literal("use strict")) {
            self.rest = &self.rest[1..];
            self.take(";");
        }
        while !self.rest.is_empty() && self.rest.first() != Some(&Token::Word("}")) {
            if self.take("document") {
                self.document()?;
            } else {
                if self.grant == "GM_addStyle" {
                    self.need("GM_addStyle")?;
                } else if self.grant == "GM.addStyle" {
                    self.need("GM")?;
                    self.need(".")?;
                    self.need("addStyle")?;
                } else {
                    return None;
                }
                self.need("(")?;
                let body = self.literal()?;
                self.need(")")?;
                self.css(body)?;
            }
            self.take(";");
        }
        if enclosed {
            self.need("}")?;
            let outer = self.take(")");
            self.need("(")?;
            self.need(")")?;
            if !outer {
                self.need(")")?;
            }
            self.take(";");
        }
        self.rest.is_empty().then_some(self.steps)
    }
}

impl Recipe {
    pub(crate) fn import(path: &std::path::Path, origin: &str) -> Result<String, String> {
        if super::super::web_origin(origin).as_deref() != Some(origin) {
            return Err("Supply one exact, public HTTPS origin without a path.".into());
        }
        let bytes = super::super::Manifest::read_document(path)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| "Use a UTF-8 recipe file.")?
            .trim_start_matches('\u{feff}')
            .trim();
        let recipe = if text.starts_with("// ==UserScript==") {
            Self::import_styles(text,origin).ok_or("Unsupported userscript. Use this HTTPS site only, no privileged grants, and literal GM_addStyle, GM.addStyle or DOM display changes. Nothing was run.")?
        } else {
            Self::parse(text, origin)?
        };
        let output = serde_json::to_string(&recipe).map_err(|_| "Recipe could not be decoded.")?;
        if output.len() > 4096 {
            return Err("Use a smaller display script for review.".into());
        }
        Ok(output)
    }
    fn import_styles(text: &str, origin: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != "// ==UserScript==" {
            return None;
        }
        let (mut name, mut timing, mut grant, mut top) = (None, None, None, false);
        let mut patterns = Vec::new();
        let mut exclude = Vec::new();
        for _ in 0..64 {
            let header = lines.next()?.trim();
            if header == "// ==/UserScript==" {
                let body = lines.collect::<Vec<_>>().join("\n");
                let tokens = tokens(&body)?;
                let parser = Parser {
                    rest: &tokens,
                    grant: grant.unwrap_or("none"),
                    steps: Vec::new(),
                };
                let mut include = patterns.into_iter();
                let recipe = Self {
                    name: name?,
                    pattern: include.next()?,
                    include: include.collect(),
                    exclude,
                    early: timing == Some("document-start"),
                    idle: timing.unwrap_or("document-idle") == "document-idle",
                    steps: parser.compile()?,
                };
                return recipe.valid(origin).then_some(recipe);
            }
            let header = header.strip_prefix("//")?.trim();
            if header.is_empty() {
                continue;
            }
            let (key, value) = header
                .split_once(char::is_whitespace)
                .map_or((header, ""), |(k, v)| (k, v.trim()));
            if value.len() > 256 || value.contains(char::is_control) {
                return None;
            }
            match key {
                "@name" if name.is_none() => name = Some(value.to_owned()),
                "@match" | "@include" if patterns.len() < 8 => patterns.push(value.to_owned()),
                "@exclude" | "@exclude-match" if exclude.len() < 8 => {
                    exclude.push(value.to_owned());
                }
                "@grant"
                    if grant.is_none()
                        && matches!(value, "none" | "GM_addStyle" | "GM.addStyle") =>
                {
                    grant = Some(value);
                }
                "@run-at"
                    if timing.is_none()
                        && matches!(value, "document-start" | "document-end" | "document-idle") =>
                {
                    timing = Some(value);
                }
                "@noframes" if !top && value.is_empty() => top = true,
                "@version" | "@description" | "@namespace" | "@license" | "@author"
                | "@copyright" | "@homepage" | "@homepageURL" | "@supportURL" | "@icon"
                    if !value.is_empty() => {}
                _ => return None,
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const TEMPLATE: &str = include_str!("../../examples/extensions/focus.user.js");
    #[test]
    fn none_grant_translation_never_executes_page_code() {
        let template = include_str!("../../examples/extensions/reading.user.js");
        let origin = "https://example.org";
        let result = Recipe::import_styles(template, origin).unwrap();
        assert!(result.idle);
        assert_eq!(
            result.steps,
            vec![
                Step::Hide("#sidebar".into()),
                Step::Space("p".into()),
                Step::Mono("#code-sample".into())
            ]
        );
        assert!(
            !serde_json::to_string(&result)
                .unwrap()
                .contains("document.")
        );
        for bad in [
            template.replace("@grant none", "@grant GM_xmlhttpRequest"),
            template.replace("getElementById", "eval"),
            template.replace("querySelectorAll", "querySelector"),
            template.replace("el.style.lineHeight", "other.style.lineHeight"),
            template.replace("el.style.lineHeight", "el.value"),
            template.replace("el.style.lineHeight", "el.style.backgroundImage"),
            format!("{template}\nfetch('https://elsewhere.example/')"),
        ] {
            assert!(Recipe::import_styles(&bad, origin).is_none());
        }
    }
    #[test]
    fn exact_path_exclusions_and_display_declarations_only() {
        let local = TEMPLATE.replace(
            "example.org/*",
            "example.org/posts/*\n// @exclude https://example.org/posts/private*",
        );
        let text = format!(
            "{local}\nGM_addStyle('p, pre {{ line-height:1.7; font-family: monospace; }} h1 {{ text-align:center }}');"
        );
        let recipe = Recipe::import_styles(&text, "https://example.org").unwrap();
        assert_eq!(recipe.exclude, ["https://example.org/posts/private*"]);
        assert_eq!(recipe.steps.len(), 7);
        for bad in [
            "elsewhere.org/posts/*",
            "example.org/../*",
            "example.org/*?*",
            "example.org//x*",
        ] {
            assert!(
                Recipe::import_styles(
                    &text.replace("example.org/posts/*", bad),
                    "https://example.org"
                )
                .is_none()
            );
        }
    }
    #[test]
    fn translators_fail_closed_without_executing_code() {
        let origin = "https://example.org";
        let recipe = Recipe::import_styles(TEMPLATE, origin).unwrap();
        assert_eq!(
            recipe.steps,
            vec![Step::Hide("aside".into()), Step::Widen("article".into())]
        );
        assert!(Recipe::import_styles(TEMPLATE, "https://other.example.org").is_none());
        for malformed in [
            TEMPLATE.replace("GM_addStyle(\"aside", "GM_addStyle(\"input"),
            TEMPLATE.replace(
                "display: none",
                "background:url(https://other.example.org/)",
            ),
            TEMPLATE.replace("@grant", "@require"),
            TEMPLATE.replace("@run-at document-end", "@run-at context-menu"),
            TEMPLATE.replace("example.org", "*.example.org"),
            format!("{TEMPLATE}\nalert(1);"),
            TEMPLATE.replace(
                "// @match",
                "// @match https://elsewhere.example.org/*\n// @match",
            ),
        ] {
            assert!(Recipe::import_styles(&malformed, origin).is_none());
        }
    }
    #[test]
    fn import_file_is_only_a_local_review_draft() {
        let text = Recipe::import(
            std::path::Path::new("examples/extensions/focus.user.js"),
            "https://example.org",
        )
        .unwrap();
        assert!(!text.contains("GM_addStyle"));
        assert!(Recipe::parse(&text, "https://example.org").is_ok());
    }

    #[test]
    fn extension_portable_userscript_headers_wrappers_and_setters() {
        let origin = "https://www.iana.org";
        let a = Recipe::import_styles(
            include_str!("../../examples/extensions/iana-reading.user.js"),
            origin,
        )
        .unwrap();
        assert_eq!(a.steps.len(), 5);
        assert!(a.early && !a.idle);
        assert_eq!(a.include, ["https://www.iana.org/domains/*"]);
        assert_eq!(a.exclude, ["https://www.iana.org/help/contact*"]);
        let b = Recipe::import_styles(
            include_str!("../../examples/extensions/iana-type.user.js"),
            origin,
        )
        .unwrap();
        assert!(!b.early && !b.idle);
        assert_eq!(
            b.steps,
            vec![
                Step::Center("h1".into()),
                Step::Center("h2".into()),
                Step::Mono("p".into())
            ]
        );
        let c = Recipe::import_styles(
            include_str!("../../examples/extensions/mdn-headings.user.js"),
            "https://developer.mozilla.org",
        )
        .unwrap();
        assert!(c.idle && !c.early);
        assert_eq!(c.steps.len(), 4);
        for recipe in [a, b, c] {
            let text = serde_json::to_string(&recipe).unwrap();
            assert!(!text.contains("GM") && !text.contains("document.") && !text.contains("=>"));
        }
    }
    #[test]
    fn extension_rejects_mixed_authority_and_partial_translations() {
        let origin = "https://www.iana.org";
        let source = include_str!("../../examples/extensions/iana-reading.user.js");
        for (old, new) in [
            ("GM_addStyle(", "GM.addStyle("),
            ("GM_addStyle(", "eval("),
            ("@noframes", "@noframes false"),
            ("line-height: 1.7", "line-height: $\u{7b}value}"),
            (
                "line-height: 1.7",
                "background:url(https://elsewhere.test/)",
            ),
            ("@include", "@require"),
            ("@include", "@downloadURL"),
            ("@noframes", "@grant unsafeWindow"),
            ("@noframes", "@grant GM_xmlhttpRequest"),
            ("@noframes", "@grant GM.getValue"),
            ("@noframes", "@connect *"),
            (
                "https://www.iana.org/domains/",
                "https://elsewhere.example/domains/",
            ),
            ("h1 {", "input {"),
            ("p {", "button {"),
            ("h1 {", "[value] {"),
            ("h1 {", "p:has(*) {"),
            ("document-start", "context-menu"),
            ("})();", "})(); window.alert(1)"),
        ] {
            assert!(Recipe::import_styles(&source.replace(old, new), origin).is_none());
        }
        assert!(Recipe::import_styles(source, "https://www.iana.org.example").is_none());
        for malformed in [
            r#"{"name":"A","match":"https://www.iana.org/*","early":true,"idle":true,"steps":[{"hide":"aside"}]}"#,
            r#"{"name":"A","match":"https://www.iana.org/*","include":["https://elsewhere.test/*"],"steps":[{"hide":"aside"}]}"#,
        ] {
            assert!(Recipe::parse(malformed, origin).is_err());
        }
    }
}
