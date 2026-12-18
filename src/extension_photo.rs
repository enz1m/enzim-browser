//! Local search by image. Only the exact preview's re-encoded pixels can
//! be exported. Images never pass through an extension or page script.
use iced::widget::image::Handle;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use rustix::fs::{Mode, OFlags};
use std::{
    io::{Cursor, Read, Write},
    path::Path,
    sync::Arc,
};
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 12_000_000;
pub(crate) struct Photo {
    original: Arc<RgbaImage>,
    png: Vec<u8>,
    pub(crate) preview: Handle,
    pub(crate) size: (u32, u32),
}
impl std::fmt::Debug for Photo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReviewedImage(redacted)")
    }
}
impl Photo {
    pub(crate) fn read(path: &Path) -> Result<Arc<Self>, String> {
        let fd = rustix::fs::open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| "Select a regular local image.")?;
        let file = std::fs::File::from(fd);
        let info = file.metadata().map_err(|_| "Cannot inspect this image.")?;
        if !info.is_file() || info.len() > MAX_FILE {
            return Err("Use a regular image up to 8 MiB.".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read the image.")?;
        Self::decode(bytes)
            .ok_or_else(|| "Select a PNG or JPEG up to 8 MiB and 12 megapixels.".into())
    }
    pub(super) fn decode(bytes: Vec<u8>) -> Option<Arc<Self>> {
        if bytes.len() as u64 > MAX_FILE {
            return None;
        }
        let format = image::guess_format(&bytes).ok()?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
            return None;
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return None;
        }
        let orientation = decoder.orientation().ok()?;
        let mut source = DynamicImage::from_decoder(decoder).ok()?;
        source.apply_orientation(orientation);
        let mut pixels = source.into_rgba8();
        // Transparent pixels can contain information absent from a preview.
        // Flatten onto white before any crop, thumbnail or PNG encoding.
        for pixel in pixels.pixels_mut() {
            let alpha = u32::from(pixel[3]);
            for i in 0..3 {
                pixel[i] = ((u32::from(pixel[i]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
        if pixels.width() > 1600 || pixels.height() > 1600 {
            pixels = DynamicImage::ImageRgba8(pixels)
                .thumbnail(1600, 1600)
                .into_rgba8();
        }
        Self::render(Arc::new(pixels), [0, 0, 100, 100])
    }
    pub(crate) fn crop(&self, region: [u32; 4]) -> Result<Arc<Self>, String> {
        Self::render(Arc::clone(&self.original), region)
            .ok_or_else(|| "Check the selection and retry.".into())
    }
    pub(crate) fn square(&self) -> Result<Arc<Self>, String> {
        let (w, h) = self.original.dimensions();
        let size = w.min(h);
        Self::render_pixels(
            Arc::clone(&self.original),
            (w - size) / 2,
            (h - size) / 2,
            size,
            size,
        )
        .ok_or_else(|| "Could not crop the original image.".into())
    }
    fn render(original: Arc<RgbaImage>, [x, y, w, h]: [u32; 4]) -> Option<Arc<Self>> {
        if w == 0 || h == 0 || x.checked_add(w)? > 100 || y.checked_add(h)? > 100 {
            return None;
        }
        let (width, height) = original.dimensions();
        let left = x * width / 100;
        let top = y * height / 100;
        let end = ((x + w) * width).div_ceil(100);
        let bottom = ((y + h) * height).div_ceil(100);
        Self::render_pixels(original, left, top, end - left, bottom - top)
    }
    fn render_pixels(
        original: Arc<RgbaImage>,
        left: u32,
        top: u32,
        width: u32,
        height: u32,
    ) -> Option<Arc<Self>> {
        let image = DynamicImage::ImageRgba8(
            image::imageops::crop_imm(original.as_ref(), left, top, width, height).to_image(),
        );
        let size = (image.width(), image.height());
        let mut buffer = Cursor::new(Vec::new());
        image.write_to(&mut buffer, ImageFormat::Png).ok()?;
        let thumb = image.thumbnail(250, 148).into_rgba8();
        let preview = Handle::from_rgba(thumb.width(), thumb.height(), thumb.into_raw());
        Some(Arc::new(Self {
            original,
            png: buffer.into_inner(),
            preview,
            size,
        }))
    }
    pub(crate) fn save(&self, path: &Path) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        {
            return Err("Use a new filename ending in .png.".into());
        }
        let fd = rustix::fs::open(
            path,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| "Choose a new PNG filename. Existing files are never replaced.")?;
        let mut file = std::fs::File::from(fd);
        file.write_all(&self.png)
            .and_then(|()| file.sync_all())
            .map_err(|_| "Unable to finish writing the PNG. Do not share a partial file.".into())
    }
}
pub(crate) fn region(value: &str) -> Option<[u32; 4]> {
    let values = value
        .split(',')
        .map(|s| s.trim().parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let bounds: [u32; 4] = values.try_into().ok()?;
    let [x, y, w, h] = bounds;
    (w > 0 && h > 0 && x.checked_add(w)? <= 100 && y.checked_add(h)? <= 100).then_some(bounds)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_is_centered_on_full_sanitized_original_even_after_edits() {
        for (width, height) in [(101, 40), (41, 82), (9, 9)] {
            let raw = RgbaImage::from_fn(width, height, |x, y| {
                image::Rgba([x as u8, y as u8, 2, 255])
            });
            let original = Photo::render(Arc::new(raw), [0, 0, 20, 20]).unwrap();
            let square = original.square().unwrap();
            let edge = width.min(height);
            assert_eq!(square.size, (edge, edge));
            let out = image::load_from_memory(&square.png).unwrap().to_rgba8();
            assert_eq!(
                out.get_pixel(0, 0).0,
                [
                    ((width - edge) / 2) as u8,
                    ((height - edge) / 2) as u8,
                    2,
                    255
                ]
            );
        }
    }
    #[test]
    fn bounded_pixel_review_strips_trailing_data_and_invisible_rgb() {
        let mut raw = RgbaImage::from_pixel(100, 50, image::Rgba([1, 2, 3, 255]));
        raw.put_pixel(50, 0, image::Rgba([9, 8, 7, 0]));
        let mut bytes = Cursor::new(Vec::new());
        raw.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let mut bytes = bytes.into_inner();
        bytes.extend_from_slice(b"private-metadata");
        let p = Photo::decode(bytes).unwrap();
        let crop = p.crop(region("50,0,50,100").unwrap()).unwrap();
        assert_eq!(crop.size, (50, 50));
        assert!(!crop.png.windows(16).any(|s| s == b"private-metadata"));
        let image = image::load_from_memory(&crop.png).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(0, 0).0, [255; 4]);
        assert_eq!(image.get_pixel(1, 1).0, [1, 2, 3, 255]);
        for bad in ["0,1,1,100", "0,0,0,2", "4294967295,0,10,10", "10,20,30"] {
            assert!(region(bad).is_none());
        }
        assert!(Photo::decode(b"<svg/>".to_vec()).is_none());
        assert_eq!(format!("{p:?}"), "ReviewedImage(redacted)");
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).unwrap();
        let dir =
            std::env::temp_dir().join(format!("photo-review-{:016x}", u64::from_ne_bytes(nonce)));
        enzui_security::secure_dir::ensure_private_dir(&dir).unwrap();
        let file = dir.join("image.png");
        crop.save(&file).unwrap();
        assert!(p.save(&file).is_err());
        let link = dir.join("link.png");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(Photo::read(&link).is_err());
        assert!(Photo::read(&file).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
