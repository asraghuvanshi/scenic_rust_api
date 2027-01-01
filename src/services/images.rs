//! Turns an uploaded photo into the two JPEGs we keep: a full-size one and a
//! thumbnail. Re-encoding drops all metadata, including the GPS position
//! phones write into photos, so the original bytes must never be stored.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
    Rgb, RgbImage,
};
use tokio::sync::Semaphore;

use crate::error::{AppError, AppResult};

/// Longest side, in pixels.
const FULL_SIDE: u32 = 1280;
const THUMB_SIDE: u32 = 400;
const FULL_QUALITY: u8 = 85;
const THUMB_QUALITY: u8 = 78;

/// A small file can unpack into a huge image; these stop it using up memory.
const MAX_SIDE: u32 = 12_000;
const MAX_DECODE_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Debug)]
pub struct ProcessedPhoto {
    pub full: Vec<u8>,
    pub thumb: Vec<u8>,
}

/// `permits` limits how many photos are decoded at the same time.
pub async fn process(bytes: Vec<u8>, permits: &Semaphore) -> AppResult<ProcessedPhoto> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::internal(format!("Image permits closed: {err}")))?;
    tokio::task::spawn_blocking(move || process_blocking(&bytes))
        .await
        .map_err(|err| AppError::internal(format!("Image task failed: {err}")))?
}

fn process_blocking(bytes: &[u8]) -> AppResult<ProcessedPhoto> {
    // Recognised by content, not by what the client claims.
    let format = match image::guess_format(bytes) {
        Ok(format @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => format,
        _ => return Err(AppError::validation("Photos must be JPEG, PNG or WebP images")),
    };

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);

    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().map_err(unreadable)?;
    // The colour profile says nothing about the user, and iPhone photos look
    // dull without theirs. It only fits if the pixels were RGB to begin with.
    let is_rgb = matches!(
        decoder.original_color_type(),
        ExtendedColorType::Rgb8 | ExtendedColorType::Rgba8
    );
    let icc_profile = if is_rgb { decoder.icc_profile().ok().flatten() } else { None };

    let mut photo = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    photo.apply_orientation(orientation);

    let full = flatten(fit(photo, FULL_SIDE));
    let thumb = fit(DynamicImage::ImageRgb8(full.clone()), THUMB_SIDE).into_rgb8();

    Ok(ProcessedPhoto {
        full: encode(&full, FULL_QUALITY, icc_profile.clone())?,
        thumb: encode(&thumb, THUMB_QUALITY, icc_profile)?,
    })
}

/// Shrinks to fit within `side` x `side`; never enlarges.
fn fit(photo: DynamicImage, side: u32) -> DynamicImage {
    if photo.width() <= side && photo.height() <= side {
        return photo;
    }
    photo.resize(side, side, FilterType::CatmullRom)
}

/// JPEG has no transparency: see-through areas become white, not black.
fn flatten(photo: DynamicImage) -> RgbImage {
    if !photo.color().has_alpha() {
        return photo.into_rgb8();
    }
    let rgba = photo.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let blend = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
        Rgb([blend(r), blend(g), blend(b)])
    })
}

fn encode(photo: &RgbImage, quality: u8, icc_profile: Option<Vec<u8>>) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    if let Some(profile) = icc_profile {
        // Only costs some colour accuracy if it fails.
        let _ = encoder.set_icc_profile(profile);
    }
    encoder
        .write_image(photo, photo.width(), photo.height(), ExtendedColorType::Rgb8)
        .map_err(|err| AppError::internal(format!("Could not encode a photo: {err}")))?;
    Ok(out)
}

fn unreadable(err: image::ImageError) -> AppError {
    tracing::info!("Photo rejected: {err}");
    match err {
        image::ImageError::Limits(_) => {
            AppError::validation("This photo's dimensions are too large")
        }
        _ => AppError::validation("This photo could not be read, please choose another"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        encode(&RgbImage::from_pixel(width, height, Rgb([200, 100, 50])), 90, None).unwrap()
    }

    /// Inserts an EXIF block with an orientation and a GPS latitude reference.
    fn with_exif(jpeg: &[u8], orientation: u8) -> Vec<u8> {
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        tiff.extend([2, 0]); // two entries
        tiff.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, orientation, 0, 0, 0]);
        tiff.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0]); // GPS block at 38
        tiff.extend([0, 0, 0, 0]);
        tiff.extend([1, 0]);
        tiff.extend([1, 0, 2, 0, 2, 0, 0, 0, b'N', 0, 0, 0]);
        tiff.extend([0, 0, 0, 0]);
        let len = (2 + 6 + tiff.len()) as u16;

        let mut out = jpeg[..2].to_vec();
        out.extend([0xFF, 0xE1]);
        out.extend(len.to_be_bytes());
        out.extend(b"Exif\0\0");
        out.extend(tiff);
        out.extend(&jpeg[2..]);
        out
    }

    fn has_exif(bytes: &[u8]) -> bool {
        bytes.windows(4).any(|w| w == b"Exif")
    }

    fn size(bytes: &[u8]) -> (u32, u32) {
        let photo = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).unwrap();
        (photo.width(), photo.height())
    }

    #[test]
    fn removes_metadata_and_applies_rotation() {
        let upload = with_exif(&jpeg(1600, 800), 6);
        assert!(has_exif(&upload));
        let photo = process_blocking(&upload).unwrap();
        assert!(!has_exif(&photo.full) && !has_exif(&photo.thumb));
        // Orientation 6 is a quarter turn: landscape becomes portrait.
        assert_eq!(size(&photo.full), (640, 1280));
        assert_eq!(size(&photo.thumb), (200, 400));
    }

    #[test]
    fn small_photos_are_not_enlarged() {
        let photo = process_blocking(&jpeg(300, 200)).unwrap();
        assert_eq!(size(&photo.full), (300, 200));
        assert_eq!(size(&photo.thumb), (300, 200));
    }

    #[test]
    fn transparency_becomes_white() {
        let mut png = Vec::new();
        DynamicImage::new_rgba8(10, 10)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let photo = process_blocking(&png).unwrap();
        let full = image::load_from_memory(&photo.full).unwrap().into_rgb8();
        assert!(full.get_pixel(5, 5).0.iter().all(|c| *c > 250));
    }

    #[test]
    fn rejects_what_is_not_a_readable_photo() {
        assert!(process_blocking(b"<html>not an image</html>").is_err());
        assert!(process_blocking(b"\0\0\0\x18ftypheic\0\0\0\0").is_err());
        let whole = jpeg(50, 50);
        assert!(process_blocking(&whole[..20]).is_err());
    }

    #[test]
    fn rejects_huge_dimensions() {
        assert!(process_blocking(&jpeg(MAX_SIDE + 1, 1)).is_err());
    }
}
