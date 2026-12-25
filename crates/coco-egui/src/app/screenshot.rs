//! `screenshot`: the raw machine framebuffer (not the TV-processed display
//! texture), optionally stretched to the display's aspect ratio and shrunk
//! to a maximum size, then PNG-encoded and base64'd.
//!
//! The canvas is 640×240 with 1:2 pixels; a vision model reading it as
//! square pixels sees everything squashed. Aspect correction uses the same
//! [`TARGET_ASPECT`] the window's letterboxed display fits the texture to
//! (`app/frame.rs`), so the image has the shape the user sees.

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use image::RgbaImage;
use image::imageops::{self, FilterType};

use crate::control::{Reply, ScreenshotOptions};
use crate::{CocoApp, TARGET_ASPECT};

/// Bytes per framebuffer pixel (RGBA8).
const BYTES_PER_PIXEL: usize = 4;
/// Filter for the aspect stretch: 640×240 → 640×480 repeats whole rows, so
/// CoCo pixels keep their hard edges instead of blurring into their
/// neighbours.
const STRETCH_FILTER: FilterType = FilterType::Nearest;
/// Filter for shrinking to `max_size`: it averages the source pixels a
/// destination pixel covers instead of dropping rows, so one-pixel text
/// strokes survive.
const SHRINK_FILTER: FilterType = FilterType::Triangle;

impl CocoApp {
    /// `screenshot`: the current framebuffer, scaled as `options` say.
    pub(crate) fn screenshot(&self, options: ScreenshotOptions) -> Result<Reply, String> {
        let image = scale_frame(
            &self.machine.framebuffer,
            self.machine.fb_width,
            self.machine.fb_height,
            options,
        )?;
        let (width, height) = image.dimensions();
        let mut png_bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .map_err(|e| format!("could not encode screenshot: {e}"))?;
        Ok(Reply::Screenshot {
            png_base64: BASE64.encode(png_bytes),
            width,
            height,
        })
    }
}

/// `framebuffer` (RGBA8, `width`×`height`) as an image scaled per `options`:
/// stretched to [`aspect_size`] first, then shrunk to [`bounded_size`].
pub(crate) fn scale_frame(
    framebuffer: &[u8],
    width: u32,
    height: u32,
    options: ScreenshotOptions,
) -> Result<RgbaImage, String> {
    let len = width as usize * height as usize * BYTES_PER_PIXEL;
    let pixels = framebuffer
        .get(..len)
        .ok_or_else(|| format!("framebuffer holds fewer than {width}×{height} pixels"))?;
    let mut image = RgbaImage::from_raw(width, height, pixels.to_vec())
        .ok_or_else(|| format!("framebuffer holds fewer than {width}×{height} pixels"))?;
    if options.aspect_correct {
        image = resize_to(image, aspect_size(width, height), STRETCH_FILTER);
    }
    if let Some(max_size) = options.max_size {
        let (w, h) = image.dimensions();
        image = resize_to(image, bounded_size(w, h, max_size), SHRINK_FILTER);
    }
    Ok(image)
}

fn resize_to(image: RgbaImage, (width, height): (u32, u32), filter: FilterType) -> RgbaImage {
    if image.dimensions() == (width, height) {
        image
    } else {
        imageops::resize(&image, width, height, filter)
    }
}

/// `width`×`height` grown along one axis to [`TARGET_ASPECT`]: a frame
/// wider than 4:3 gains height, a narrower one gains width, so no source
/// pixel is lost. 640×240 becomes 640×480.
pub(crate) fn aspect_size(width: u32, height: u32) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let aspect = f64::from(TARGET_ASPECT);
    if w > h * aspect {
        (width, (w / aspect).round() as u32)
    } else {
        ((h * aspect).round() as u32, height)
    }
}

/// `width`×`height` shrunk, keeping its shape, so its longer side is at most
/// `max_size`; never grown. The shorter side keeps at least one pixel.
pub(crate) fn bounded_size(width: u32, height: u32, max_size: u32) -> (u32, u32) {
    let longer = width.max(height);
    if longer <= max_size {
        return (width, height);
    }
    let shrink = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(max_size) + u64::from(longer) / 2) / u64::from(longer);
        (scaled as u32).max(1)
    };
    (shrink(width), shrink(height))
}

#[cfg(test)]
#[path = "screenshot_test.rs"]
mod tests;
