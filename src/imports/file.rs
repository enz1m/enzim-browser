//! Bookmarks from the HTML file (the Netscape format) that every browser exports.

use super::{
    Bookmark, Source,
    read::{MAX_ROWS, MAX_TEXT_BYTES, add_bookmark, title},
    web_url,
};
use std::{io::Read, path::Path};

pub(crate) fn from_file(path: &Path) -> Vec<Source> {
    vec![Source {
        browser: "Bookmarks file".into(),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path: path.to_owned(),
        family: None,
    }]
}

pub(super) fn read(path: &Path, folders: &mut Vec<Vec<String>>) -> Result<Vec<Bookmark>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_TEXT_BYTES {
        return Err("The file is larger than the 64 MiB import limit.".into());
    }
    parse(&String::from_utf8_lossy(&bytes), folders)
}

/// `<H3>` names the folder whose contents the next `<DL>` holds; the outermost list has
/// no name.
fn parse(html: &str, paths: &mut Vec<Vec<String>>) -> Result<Vec<Bookmark>, String> {
    let mut out = Vec::new();
    let mut bytes = 0;
    let mut lists: Vec<Option<String>> = Vec::new();
    let mut named = None;
    let mut rest = html;
    while let Some((_, after)) = rest.split_once('<') {
        rest = after;
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let (tag, after) = split_tag(rest);
        rest = after;
        let name = tag
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match name.as_str() {
            "dl" => {
                if lists.len() > 64 {
                    return Err("The bookmark tree exceeds the import limit.".into());
                }
                lists.push(named.take());
                if lists
                    .last()
                    .is_some_and(|name| name.as_ref().is_some_and(|n| !n.is_empty()))
                {
                    let path: Vec<_> = lists
                        .iter()
                        .flatten()
                        .filter(|n| !n.is_empty())
                        .cloned()
                        .collect();
                    bytes += path.iter().map(String::len).sum::<usize>();
                    if paths.len() >= MAX_ROWS || bytes > MAX_TEXT_BYTES {
                        return Err("The bookmark tree exceeds the import limit.".into());
                    }
                    paths.push(path);
                }
            }
            "/dl" => {
                lists.pop();
            }
            "h3" => named = Some(title(text_before_tag(rest).trim())),
            "a" => {
                let Some(url) = attribute(tag, "href").and_then(|url| web_url(url.trim())) else {
                    continue;
                };
                if out.len() >= MAX_ROWS {
                    return Err("The bookmark tree exceeds the import limit.".into());
                }
                let folders = lists
                    .iter()
                    .flatten()
                    .filter(|name| !name.is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                let name = title(text_before_tag(rest).trim());
                add_bookmark(&mut out, url, name, &folders, &mut bytes)?;
            }
            _ => {}
        }
    }
    Ok(out)
}

/// A tag's inside and what follows it; a `>` in a quoted value does not end the tag.
fn split_tag(rest: &str) -> (&str, &str) {
    let mut quote = None;
    for (at, c) in rest.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => {
                let (tag, after) = rest.split_at(at);
                return (tag, after.strip_prefix('>').unwrap_or_default());
            }
            None => {}
        }
    }
    (rest, "")
}

fn text_before_tag(rest: &str) -> String {
    unescape(rest.split('<').next().unwrap_or_default())
}

fn attribute(tag: &str, wanted: &str) -> Option<String> {
    let mut rest = tag.split_once(char::is_whitespace)?.1;
    loop {
        let (name, after) = rest.split_once('=')?;
        // Attributes without a value may stand before this one.
        let name = name.split_whitespace().last().unwrap_or_default();
        let after = after.trim_start();
        let quoted = ['"', '\''].into_iter().find_map(|quote| {
            let value = after.strip_prefix(quote)?;
            Some(value.split_once(quote).unwrap_or((value, "")))
        });
        let (value, next) =
            quoted.unwrap_or_else(|| after.split_once(char::is_whitespace).unwrap_or((after, "")));
        if name.eq_ignore_ascii_case(wanted) {
            return Some(unescape(value));
        }
        rest = next;
    }
}

fn unescape(text: &str) -> String {
    let mut parts = text.split('&');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let decoded = part
            .split_once(';')
            .and_then(|(name, after)| Some((entity(name)?, after)));
        match decoded {
            Some((c, after)) => {
                out.push(c);
                out.push_str(after);
            }
            None => {
                out.push('&');
                out.push_str(part);
            }
        }
    }
    out
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    })
}
