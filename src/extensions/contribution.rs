//! A contribution is a one-shot, user-authored public request. No background
//! submissions, identity in the URL, voting, view events or automatic retries.
use super::{CATEGORIES, checked_range, parse_ranges, video_id};
use enzui_core::state_authority::{CustodySnapshot, StateAuthority};
use serde_json::json;
use std::path::Path;
const API: &str = "https://sponsor.ajay.app/api/skipSegments";
#[derive(Clone, Debug)]
pub(crate) struct Contribution {
    pub(crate) video: String,
    pub(crate) category: &'static str,
    pub(crate) range: [f64; 2],
    pub(crate) duration: f64,
}
impl Contribution {
    pub(crate) fn new(address: &str, draft: &str, group: usize, duration: f64) -> Option<Self> {
        let [range]: [[f64; 2]; 1] = parse_ranges(draft).ok()?.try_into().ok()?;
        if !duration.is_finite()
            || !(1.0..=86400.).contains(&duration)
            || range[1] > duration
            || range[1] - range[0] < 1.0
            || range[1] - range[0] >= duration
        {
            return None;
        }
        Some(Self {
            video: video_id(address)?,
            category: *CATEGORIES.get(group)?,
            range: checked_range(range[0], range[1])?,
            duration,
        })
    }
    fn send_using(
        self,
        identity: &str,
        post: impl FnOnce(&str, &[u8]) -> Result<u32, ()>,
    ) -> Result<String, String> {
        let request = json!({
            "videoID": self.video, "userID":identity,
            "userAgent":concat!("EnzimBrowser/",env!("CARGO_PKG_VERSION")),
            "service":"YouTube","videoDuration":self.duration,
            "segments":[{"segment":self.range,"category":self.category,"actionType":"skip"}]
        });
        let data = serde_json::to_vec(&request).map_err(|_| "Could not prepare segment.")?;
        match post(API, &data) {
            Ok(200) => Ok(
                "SponsorBlock acknowledged the request. Publication is subject to moderation."
                    .into(),
            ),
            Ok(409) => Err("SponsorBlock reports a duplicate segment.".into()),
            Ok(429) => Err("SponsorBlock rate limit. No automatic retry.".into()),
            Ok(400 | 403) => {
                Err("SponsorBlock did not accept this segment. Check its guidelines.".into())
            }
            _ => Err("Delivery uncertain. Check the listing before submitting again.".into()),
        }
    }
    pub(crate) fn send(self) -> Result<String, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        LAST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |last| {
            (now.saturating_sub(last) >= 30).then_some(now)
        })
        .map_err(|_| "Wait 30 seconds between public contributions.")?;
        let path = crate::browser_profile::paths()
            .data
            .join("segment-skip.identity");
        let id = local_identity(&path)
            .map_err(|_| "Private contributor identity unavailable. Nothing sent.")?;
        self.send_using(&id, |url, bytes| {
            super::request(url, Some(bytes)).map(|(code, _)| code)
        })
    }
}
// Contributor identity stays outside the session, page world and diagnostics.
fn local_identity(path: &Path) -> Result<String, ()> {
    match StateAuthority::open_existing(path) {
        Ok(existing) => {
            let CustodySnapshot::Current {
                bytes,
                overflow: false,
                ..
            } = existing.read_bounded(64).map_err(|_| ())?
            else {
                return Err(());
            };
            if bytes.len() != 64 || !bytes.iter().all(u8::is_ascii_hexdigit) {
                return Err(());
            }
            String::from_utf8(bytes.to_vec()).map_err(|_| ())
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && std::fs::symlink_metadata(path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            let mut rng = [0; 32];
            getrandom::fill(&mut rng).map_err(|_| ())?;
            let identity = rng.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let mut authority = StateAuthority::create_new(path).map_err(|_| ())?;
            authority.publish(identity.as_bytes()).map_err(|_| ())?;
            Ok(identity)
        }
        _ => Err(()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const URL: &str = "https://www.youtube.com/watch?v=abc_123-X9Z";
    #[test]
    fn contributor_id_is_profile_local_reused_and_never_follows_a_symlink() {
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let base =
            std::env::temp_dir().join(format!("enzim-id-{:016x}", u64::from_ne_bytes(nonce)));
        enzui_security::secure_dir::ensure_private_dir(&base).unwrap();
        let a = base.join("first");
        let b = base.join("second");
        let id = local_identity(&a).unwrap();
        assert_eq!(id.len(), 64);
        assert!(local_identity(&a).unwrap() == id);
        assert!(local_identity(&b).unwrap() != id);
        let link = base.join("link");
        std::os::unix::fs::symlink(&a, &link).unwrap();
        assert!(local_identity(&link).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn only_a_reviewed_single_segment_is_encoded_for_the_fixed_provider() {
        for value in ["1-1.1", "1-5,6-8", "0-60", "10-90", "a-21"] {
            assert!(Contribution::new(URL, value, 0, 60.).is_none());
        }
        assert!(Contribution::new(URL, "2-5", 8, 60.).is_none());
        assert!(Contribution::new(URL, "2-5", 0, f64::NAN).is_none());
        let approved = Contribution::new(URL, "2-5", 0, 60.).unwrap();
        let fake = "b".repeat(64);
        for code in [200, 400, 403, 409, 429, 500] {
            let result = approved.clone().send_using(&fake, |url, body| {
                assert_eq!(url, API);
                let payload: serde_json::Value = serde_json::from_slice(body).unwrap();
                assert_eq!(payload["userID"], fake);
                assert_eq!(payload["videoID"], "abc_123-X9Z");
                assert_eq!(
                    payload["segments"],
                    json!([{"category":"sponsor","actionType":"skip","segment":[2.,5.]}])
                );
                Ok(code)
            });
            assert_eq!(result.is_ok(), code == 200);
            assert!(!format!("{result:?}").contains(&fake));
        }
    }
}
