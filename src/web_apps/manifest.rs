//! What a page says about itself for an install: its name, first page and
//! picture. The page is not trusted with any of it.
use base64::Engine as _;
use image::{ImageFormat, RgbaImage, imageops};

pub(crate) const SOURCE: &str = include_str!("../web_app.js");
pub(crate) const HANDLER: &str = "enzimWebApp";
/// The longest name a launcher gets.
pub(crate) const NAME: usize = 60;
const SIDE: u32 = 256;
const MAX_ICON: usize = 1024 * 1024;

pub(crate) struct Offer {
    pub(crate) name: String,
    pub(crate) start_url: String,
    pub(crate) icon: Option<String>,
    /// The picture is only a letter, for want of one from the site.
    pub(crate) drawn: bool,
}

/// Takes one message of the page at `address`. The picture comes first, in
/// parts kept in `icon`; the last message completes the offer.
pub(crate) fn read(address: &str, icon: &mut String, json: &str) -> Option<Offer> {
    let text: String = serde_json::from_str(json).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    if let Some(part) = value["icon"].as_str() {
        if icon.len() + part.len() <= MAX_ICON {
            icon.push_str(part);
        }
        return None;
    }
    let page = url::Url::parse(address).ok()?;
    let same_origin = |other: &str| {
        url::Url::parse(other)
            .ok()
            .filter(|url| url.origin() == page.origin())
    };
    same_origin(value["page"].as_str()?)?;
    let start_url = value["start"]
        .as_str()
        .and_then(same_origin)
        .map_or_else(|| address.to_owned(), String::from);
    Some(Offer {
        name: tidy_name(value["name"].as_str()?),
        start_url,
        icon: icon
            .strip_prefix("data:image/png;base64,")
            .and_then(picture),
        drawn: value["drawn"] == true,
    })
}

/// A name for a launcher: one line, without the marks a desktop entry reads.
pub(crate) fn tidy_name(name: &str) -> String {
    let line: String = name
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .filter(|letter| *letter != '\\')
        .collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars()
        .take(NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Decodes and encodes again, so that a launcher only ever gets a plain
/// square PNG.
fn picture(encoded: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    (image.dimensions() == (SIDE, SIDE)).then(|| encode(&image))?
}

fn encode(image: &RgbaImage) -> Option<String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(bytes.into_inner()))
}

/// The picture until the page gave its own: its small icon on a tile.
pub(crate) fn plain_icon(small: Option<&iced::widget::image::Handle>) -> String {
    let mut tile = RgbaImage::new(SIDE, SIDE);
    let radius = 52.0_f32;
    for (x, y, pixel) in tile.enumerate_pixels_mut() {
        #[allow(clippy::cast_precision_loss, reason = "the tile is 256 pixels wide")]
        let edge = |at: u32| ((at as f32 + 0.5 - 128.0).abs() - (112.0 - radius)).max(0.0);
        let cover = (radius + 0.5 - edge(x).hypot(edge(y))).clamp(0.0, 1.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the cover is between 0 and 1"
        )]
        let alpha = (cover * 255.0) as u8;
        *pixel = image::Rgba([255, 255, 255, alpha]);
    }
    if let Some(iced::widget::image::Handle::Rgba {
        width,
        height,
        pixels,
        ..
    }) = small
        && let Some(small) = RgbaImage::from_raw(*width, *height, pixels.to_vec())
    {
        let small = imageops::resize(&small, 128, 128, imageops::FilterType::Lanczos3);
        imageops::overlay(&mut tile, &small, 64, 64);
    }
    encode(&tile).unwrap_or_default()
}

pub(crate) fn handle(icon: &str) -> Option<iced::widget::image::Handle> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(icon)
        .ok()?;
    let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    Some(iced::widget::image::Handle::from_rgba(
        image.width(),
        image.height(),
        image.into_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_offers_only_its_own_site() {
        let offer = |start: &str, page: &str| {
            let text = serde_json::json!({
                "page": page, "name": "Mail\nExec=rm", "start": start,
            })
            .to_string();
            read(
                "https://mail.example.org/inbox",
                &mut "data:image/png;base64,AAAA".to_owned(),
                &serde_json::Value::from(text).to_string(),
            )
        };
        let good = offer(
            "https://mail.example.org/app",
            "https://mail.example.org/inbox",
        )
        .expect("an offer");
        assert_eq!(good.start_url, "https://mail.example.org/app");
        assert_eq!(good.name, "Mail Exec=rm");
        assert!(good.icon.is_none());
        let other = offer("https://evil.example/", "https://mail.example.org/").expect("an offer");
        assert_eq!(other.start_url, "https://mail.example.org/inbox");
        assert!(offer("https://evil.example/", "https://evil.example/").is_none());
    }
}
