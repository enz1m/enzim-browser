//! User-requested lookups. A web page never names a request target, supplies
//! headers or receives a service response. Contributions require a separate
//! native review, explicit submission and per-profile local identity.
#[path = "contribution.rs"]
mod contribution;
use super::{tools::Tool, web_origin};
pub(crate) use contribution::Contribution;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;
use url::Url;

const LIMIT: usize = 512 * 1024;
pub(crate) const CATEGORIES: [&str; 7] = [
    "sponsor",
    "selfpromo",
    "interaction",
    "intro",
    "outro",
    "preview",
    "music_offtopic",
];
#[derive(Clone, Debug)]
pub(crate) struct Segment {
    pub(crate) category: String,
    pub(crate) range: [f64; 2],
    pub(crate) duration: Option<f64>,
}
#[derive(Clone, Debug)]
pub(crate) enum Report {
    Rating { likes: u64, dislikes: u64 },
    Segments(Vec<Segment>),
}
pub(crate) fn video_id(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    if !matches!(
        url.host_str()?,
        "www.youtube.com" | "m.youtube.com" | "youtube.com"
    ) || web_origin(address).is_none()
    {
        return None;
    }
    let id = if url.path() == "/watch" {
        let mut ids = url.query_pairs().filter(|(k, _)| k == "v");
        let (_, v) = ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        v.into_owned()
    } else {
        let mut parts = url.path_segments()?;
        if !matches!(parts.next()?, "shorts" | "live" | "embed") {
            return None;
        }
        let id = parts.next()?.to_owned();
        if parts.next().is_some_and(|p| !p.is_empty()) || parts.next().is_some() {
            return None;
        }
        id
    };
    (id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)))
    .then_some(id)
}
fn endpoint(tool: Tool, id: &str) -> Option<String> {
    match tool {
        Tool::Playback => Some(format!(
            "https://returnyoutubedislikeapi.com/votes?videoId={id}"
        )),
        Tool::Segments => {
            let hash = format!("{:x}", Sha256::digest(id.as_bytes()));
            let mut url = Url::parse(&format!(
                "https://sponsor.ajay.app/api/skipSegments/{}",
                hash.get(..4)?
            ))
            .ok()?;
            url.query_pairs_mut()
                .append_pair("categories", &serde_json::to_string(&CATEGORIES).ok()?)
                .append_pair("actionTypes", r#"["skip"]"#);
            Some(url.into())
        }
        _ => None,
    }
}
fn request(url: &str, body: Option<&[u8]>) -> Result<(u32, Vec<u8>), ()> {
    transfer(url, body, None)
}
fn transfer(
    url: &str,
    body: Option<&[u8]>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<(u32, Vec<u8>), ()> {
    let cancelled = || cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire));
    if cancelled() {
        return Err(());
    }
    // Match Enzim's network-startup ordering. No cookies, redirects or
    // account state. Bound both transfer size and wall time.
    crate::startup::renderer_probe::wait().map_err(|_| ())?;
    if cancelled() {
        return Err(());
    }
    let mut easy = curl::easy::Easy::new();
    if cancel.is_some() {
        easy.progress(true).map_err(|_| ())?;
    }
    easy.url(url).map_err(|_| ())?;
    easy.follow_location(false).map_err(|_| ())?;
    easy.useragent("Enzim Browser local extension tools/1.0")
        .map_err(|_| ())?;
    easy.connect_timeout(Duration::from_secs(3))
        .map_err(|_| ())?;
    easy.timeout(Duration::from_secs(8)).map_err(|_| ())?;
    if let Some(body) = body {
        let mut headers = curl::easy::List::new();
        headers
            .append("Content-Type: application/json")
            .map_err(|_| ())?;
        easy.http_headers(headers).map_err(|_| ())?;
        easy.post(true).map_err(|_| ())?;
        easy.post_fields_copy(body).map_err(|_| ())?;
    }
    let mut bytes = Vec::new();
    {
        let mut transfer = easy.transfer();
        if cancel.is_some() {
            transfer
                .progress_function(|_, _, _, _| !cancelled())
                .map_err(|_| ())?;
        }
        transfer
            .write_function(|chunk| {
                if cancelled() || bytes.len() + chunk.len() > LIMIT {
                    return Ok(0);
                }
                bytes.extend_from_slice(chunk);
                Ok(chunk.len())
            })
            .map_err(|_| ())?;
        transfer.perform().map_err(|_| ())?;
    }
    Ok((easy.response_code().map_err(|_| ())?, bytes))
}
pub(crate) fn lookup_video(
    tool: Tool,
    id: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Report, String> {
    if id.len() != 11
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        || cancel.load(std::sync::atomic::Ordering::Acquire)
    {
        return Err("Not a current video.".into());
    }
    lookup_using(
        tool,
        &format!("https://www.youtube.com/watch?v={id}"),
        |url| {
            let (status, bytes) = transfer(url, None, Some(cancel))?;
            (status == 200).then_some(bytes).ok_or(())
        },
    )
}
pub(crate) fn lookup_using(
    tool: Tool,
    address: &str,
    request: impl FnOnce(&str) -> Result<Vec<u8>, ()>,
) -> Result<Report, String> {
    let id = video_id(address).ok_or("Open one YouTube video first.")?;
    let url = endpoint(tool, &id).ok_or("No service for this tool.")?;
    let data = request(&url)
        .map_err(|()| "Service unavailable or no record found. No changes were made.")?;
    if data.len() > LIMIT {
        return Err("Response too large.".into());
    }
    let parsed: Value =
        serde_json::from_slice(&data).map_err(|_| "Unexpected service response.")?;
    match tool {
        Tool::Playback => {
            if parsed.get("id").is_some_and(|v| v.as_str() != Some(&id)) {
                return Err("Wrong video.".into());
            }
            let votes = |key: &str| {
                parsed
                    .get(key)
                    .and_then(serde_json::Value::as_u64)
                    .filter(|n| *n <= 1_000_000_000_000)
                    .ok_or("Estimate unavailable.")
            };
            Ok(Report::Rating {
                likes: votes("likes")?,
                dislikes: votes("dislikes")?,
            })
        }
        Tool::Segments => {
            let items = parsed
                .as_array()
                .and_then(|list| list.iter().find(|row| row["videoID"].as_str() == Some(&id)))
                .and_then(|row| row["segments"].as_array())
                .ok_or("No segments for this video.")?;
            let mut segments = items
                .iter()
                .filter_map(|row| {
                    if row["actionType"] != "skip" {
                        return None;
                    }
                    let category = row["category"].as_str()?;
                    if !CATEGORIES.contains(&category) {
                        return None;
                    }
                    let range =
                        checked_range(row["segment"][0].as_f64()?, row["segment"][1].as_f64()?)?;
                    // Older records omit duration or use zero. When present
                    // carry it into the playback clock's stale-edit guard.
                    let duration = match row.get("videoDuration") {
                        None | Some(Value::Null) => None,
                        Some(n) if n.as_f64() == Some(0.) => None,
                        Some(n) => Some(
                            n.as_f64()
                                .filter(|d| (1.0..=86400.).contains(d) && range[1] <= d + 0.5)?,
                        ),
                    };
                    Some(Segment {
                        category: category.into(),
                        range,
                        duration,
                    })
                })
                .take(128)
                .collect::<Vec<_>>();
            segments.sort_by(|x, y| x.range[0].total_cmp(&y.range[0]));
            if segments.is_empty() {
                return Err("No skippable segments found.".into());
            }
            Ok(Report::Segments(segments))
        }
        _ => Err("Unknown service.".into()),
    }
}
fn checked_range(start: f64, end: f64) -> Option<[f64; 2]> {
    (start.is_finite() && end.is_finite() && start >= 0. && end - start >= 0.1 && end <= 86400.)
        .then_some([start, end])
}
// The service response is sorted. Union intervals before reporting a total.
pub(crate) fn covered_seconds(values: &[Segment]) -> f64 {
    let mut end = 0f64;
    let mut total = 0f64;
    for Segment { range: [a, b], .. } in values {
        total += (b - a.max(end)).max(0.);
        end = end.max(*b);
    }
    total
}
fn seconds(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.'))
    {
        return None;
    }
    let mut parts = s.rsplit(':');
    let seconds = parts.next()?;
    let sec = seconds.parse::<f64>().ok()?;
    let Some(minutes) = parts.next() else {
        return Some(sec);
    };
    if seconds.split('.').next()?.len() != 2 || sec >= 60. {
        return None;
    }
    let min = minutes.parse::<u32>().ok()?;
    let Some(hours) = parts.next() else {
        return Some(f64::from(min) * 60. + sec);
    };
    if parts.next().is_some() || min >= 60 || minutes.len() != 2 {
        return None;
    }
    Some(f64::from(hours.parse::<u32>().ok()?) * 3600. + f64::from(min) * 60. + sec)
}
pub(crate) fn parse_ranges(input: &str) -> Result<Vec<[f64; 2]>, String> {
    let mut ranges = vec![];
    for pair in input.split(',') {
        let r = pair
            .trim()
            .split_once('-')
            .and_then(|(a, b)| checked_range(seconds(a)?, seconds(b)?));
        ranges.push(r.ok_or("Use seconds or timestamps, e.g. 15-32, 1:30-1:44.5.")?);
        if ranges.len() > 32 {
            return Err("Use at most 32 ranges.".into());
        }
    }
    Ok(ranges)
}
pub(crate) fn direct(url: &str, media: bool) -> bool {
    if url.len() > 1536
        || web_origin(url).is_none()
        || url.bytes().any(|b| b.is_ascii_control() || b == b'\\')
    {
        return false;
    }
    let Ok(u) = Url::parse(url) else { return false };
    if u.as_str() != url || u.query().is_some() || u.fragment().is_some() {
        return false;
    }
    if !media {
        return true;
    }
    let ext = u
        .path()
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some(
            "mp4"
                | "webm"
                | "mov"
                | "ogv"
                | "m4v"
                | "ogg"
                | "mp3"
                | "wav"
                | "m4a"
                | "flac"
                | "opus"
                | "vtt"
        )
    )
}
pub(crate) fn public_page(address: &str) -> Option<String> {
    web_origin(address)?;
    let mut url = Url::parse(address).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    (url.as_str().len() <= 1536).then(|| url.into())
}
pub(crate) fn search(provider: &str, photo: &str) -> Option<String> {
    if !direct(photo, false) {
        return None;
    }
    let (page, key) = match provider {
        "Lens" => ("https://lens.google.com/uploadbyurl", "url"),
        "TinEye" => ("https://tineye.com/search", "url"),
        "Bing" => ("https://www.bing.com/images/search", "imgurl"),
        "Yandex" => ("https://yandex.com/images/search", "url"),
        _ => return None,
    };
    let mut url = Url::parse(page).ok()?;
    url.query_pairs_mut().append_pair(key, photo);
    if provider == "Bing" {
        url.query_pairs_mut()
            .append_pair("view", "detailv2")
            .append_pair("iss", "sbi");
    }
    if provider == "Yandex" {
        url.query_pairs_mut().append_pair("rpt", "imageview");
    }
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const VIDEO: &str = "https://www.youtube.com/watch?v=abc_123-X9Z";
    #[test]
    fn video_ids_have_one_authority() {
        for bad in [
            "https://youtube.com.example.org/watch?v=abc_123-X9Z",
            "https://www.youtube.com:9999/watch?v=abc_123-X9Z",
            "https://www.youtube.com/watch?v=abc_123-X9Z&v=aaaaaaaaaaa",
            "https://www.youtube.com/watch?v=aaaaaaaaa%2Fb",
        ] {
            assert!(lookup_using(Tool::Playback, bad, |_| panic!("must not fetch")).is_err());
        }
        assert_eq!(
            video_id("https://m.youtube.com/shorts/abc_123-X9Z"),
            video_id(VIDEO)
        );
        assert!(lookup_using(Tool::Night, VIDEO, |_| panic!("must not fetch")).is_err());
    }
    #[test]
    fn synthetic_dislike_and_sponsor_services() {
        let rating = lookup_using(Tool::Playback, VIDEO, |url| {
            assert_eq!(
                url,
                "https://returnyoutubedislikeapi.com/votes?videoId=abc_123-X9Z"
            );
            Ok(br#"{"id":"abc_123-X9Z","likes":82,"dislikes":18}"#.to_vec())
        })
        .unwrap();
        assert!(matches!(
            rating,
            Report::Rating {
                likes: 82,
                dislikes: 18
            }
        ));
        let report=lookup_using(Tool::Segments,VIDEO,|url|{
            assert!(!url.contains("abc_123-X9Z"));
            assert!(url.starts_with("https://sponsor.ajay.app/api/skipSegments/"));
            let parsed=Url::parse(url).unwrap();
            assert_eq!(parsed.path().rsplit('/').next().unwrap().len(),4);
            Ok(serde_json::to_vec(&json!([
                {"videoID":"another-id","segments":[{"actionType":"skip","category":"sponsor","segment":[0,80]}]},
                {"videoID":"abc_123-X9Z","segments":[
                    {"actionType":"skip","category":"sponsor","segment":[5,8]},
                    {"actionType":"skip","category":"unknown","segment":[2,9]},
                    {"actionType":"mute","category":"intro","segment":[2,9]},
                    {"actionType":"skip","category":"intro","segment":[9,1]}
                ]}
            ])).unwrap())
        }).unwrap();
        let Report::Segments(rows) = report else {
            panic!()
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].range, [5., 8.]);
        assert!(lookup_using(Tool::Playback, VIDEO, |_| Ok(vec![0; LIMIT + 1])).is_err());
        assert!(
            lookup_using(Tool::Playback, VIDEO, |_| Ok(
                br#"{"likes":1,"dislikes":1,"id":"another"}"#.to_vec()
            ))
            .is_err()
        );
    }
    #[test]
    fn no_secrets_or_stream_lists_in_external_actions() {
        for url in [
            "https://example.org/a.mp4?token=abc",
            "https://example.org/a.mp4#x",
            "https://admin@example.org/a.mp4",
            "https://127.0.0.1/a.mp4",
            "file:///clip.mp4",
            "https://server.local/a.mp4",
        ] {
            assert!(!direct(url, true));
            assert!(search("Lens", url).is_none());
        }
        assert!(!direct("https://example.org/list.m3u8", true));
        assert!(direct("https://cdn.example.org/file.WEBM", true));
        assert_eq!(
            public_page("https://example.org/a?q=s#t").as_deref(),
            Some("https://example.org/a")
        );
        for provider in ["Bing", "Lens", "TinEye", "Yandex"] {
            let target =
                Url::parse(&search(provider, "https://example.org/1.png").unwrap()).unwrap();
            assert!(
                target
                    .query_pairs()
                    .any(|(_, v)| v == "https://example.org/1.png")
            );
        }
        assert!(parse_ranges("1-3, 5-9.5").is_ok());
        for invalid in ["NaN-3", "1-inf", "2-2", "-1-2", "3-2", "0-999999"] {
            assert!(parse_ranges(invalid).is_err());
        }
    }
}
