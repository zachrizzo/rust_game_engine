//! Raster preview rendering for character manifests.
//!
//! This is intentionally CPU-only: it turns the same `VisualManifest` used for
//! headless verification into a simple orthographic PNG so agents and humans can
//! inspect character proportions without launching the renderer.

use std::path::Path;

use forge_observe::{VisualManifest, VisualPart};
use image::{ImageBuffer, ImageEncoder, Rgba, RgbaImage};

use crate::View;

const DEFAULT_BACKGROUND: [u8; 4] = [238, 241, 245, 255];
const EMPTY_COLOR: [u8; 4] = [164, 174, 186, 255];

/// Render a character manifest into an RGBA8 pixel buffer.
///
/// The output is an orthographic front or side projection. Each manifest part
/// draws as a shaded rectangle using `VisualPart.color`, with small outlines so
/// tiny face and weapon parts stay legible in thumbnails.
pub fn render_manifest_preview_rgba(
    manifest: &VisualManifest,
    view: View,
    width: u32,
    height: u32,
    background: [u8; 4],
) -> Vec<u8> {
    let width = width.max(1);
    let height = height.max(1);
    let mut image = ImageBuffer::from_pixel(width, height, Rgba(background));

    if manifest.parts.is_empty() {
        return image.into_raw();
    }

    let bounds = projected_bounds(&manifest.parts, view);
    let Some(frame) = Frame::from_bounds(bounds, width, height) else {
        return image.into_raw();
    };

    for (index, part) in manifest.parts.iter().enumerate() {
        let rect = project_rect(part, view, &frame);
        if rect.is_empty() {
            continue;
        }

        let base = color_from_part(part);
        let light_bias = 1.0 + (index as f32 % 3.0) * 0.015;
        let fill = shade(base, light_bias);
        let outline = shade(base, 0.58);
        let highlight = shade(base, 1.25);
        let shadow = shade(base, 0.72);

        fill_rect(&mut image, rect, fill);
        stroke_rect(&mut image, rect, outline);
        stroke_top_left(&mut image, rect, highlight);
        stroke_bottom_right(&mut image, rect, shadow);
    }

    image.into_raw()
}

/// Encode a character manifest preview as PNG bytes.
pub fn render_manifest_preview_png(
    manifest: &VisualManifest,
    view: View,
    width: u32,
    height: u32,
    background: [u8; 4],
) -> Result<Vec<u8>, image::ImageError> {
    let rgba = render_manifest_preview_rgba(manifest, view, width, height, background);
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(
        &rgba,
        width.max(1),
        height.max(1),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(png)
}

/// Write a front or side PNG preview to disk.
pub fn save_manifest_preview_png(
    manifest: &VisualManifest,
    view: View,
    width: u32,
    height: u32,
    path: impl AsRef<Path>,
) -> Result<(), image::ImageError> {
    let bytes = render_manifest_preview_png(manifest, view, width, height, DEFAULT_BACKGROUND)?;
    std::fs::write(path, bytes).map_err(image::ImageError::IoError)
}

#[derive(Debug, Clone, Copy)]
struct ProjectedBounds {
    min_h: f32,
    max_h: f32,
    min_v: f32,
    max_v: f32,
}

impl ProjectedBounds {
    fn width(self) -> f32 {
        self.max_h - self.min_h
    }

    fn height(self) -> f32 {
        self.max_v - self.min_v
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    min_h: f32,
    max_v: f32,
    scale: f32,
    left_px: f32,
    top_px: f32,
}

impl Frame {
    fn from_bounds(bounds: ProjectedBounds, width: u32, height: u32) -> Option<Self> {
        let span_h = bounds.width();
        let span_v = bounds.height();
        if span_h <= f32::EPSILON || span_v <= f32::EPSILON {
            return None;
        }

        let margin = (width.min(height) as f32 * 0.08).clamp(10.0, 48.0);
        let content_w = (width as f32 - margin * 2.0).max(1.0);
        let content_h = (height as f32 - margin * 2.0).max(1.0);
        let scale = (content_w / span_h).min(content_h / span_v);
        let drawn_w = span_h * scale;
        let drawn_h = span_v * scale;

        Some(Self {
            min_h: bounds.min_h,
            max_v: bounds.max_v,
            scale,
            left_px: (width as f32 - drawn_w) * 0.5,
            top_px: (height as f32 - drawn_h) * 0.5,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Rect {
    fn is_empty(self) -> bool {
        self.x1 < self.x0 || self.y1 < self.y0
    }
}

fn projected_bounds(parts: &[VisualPart], view: View) -> ProjectedBounds {
    let mut min_h = f32::MAX;
    let mut max_h = f32::MIN;
    let mut min_v = f32::MAX;
    let mut max_v = f32::MIN;

    for part in parts {
        let (hc, vc, hs, vs) = projected(part, view);
        let half_h = hs * 0.5;
        let half_v = vs * 0.5;
        min_h = min_h.min(hc - half_h);
        max_h = max_h.max(hc + half_h);
        min_v = min_v.min(vc - half_v);
        max_v = max_v.max(vc + half_v);
    }

    let pad_h = ((max_h - min_h) * 0.08).max(0.08);
    let pad_v = ((max_v - min_v) * 0.08).max(0.08);

    ProjectedBounds {
        min_h: min_h - pad_h,
        max_h: max_h + pad_h,
        min_v: min_v - pad_v,
        max_v: max_v + pad_v,
    }
}

fn project_rect(part: &VisualPart, view: View, frame: &Frame) -> Rect {
    let (hc, vc, hs, vs) = projected(part, view);
    let min_h = hc - hs * 0.5;
    let max_h = hc + hs * 0.5;
    let min_v = vc - vs * 0.5;
    let max_v = vc + vs * 0.5;

    let x0 = frame.left_px + (min_h - frame.min_h) * frame.scale;
    let x1 = frame.left_px + (max_h - frame.min_h) * frame.scale;
    let y0 = frame.top_px + (frame.max_v - max_v) * frame.scale;
    let y1 = frame.top_px + (frame.max_v - min_v) * frame.scale;

    Rect {
        x0: x0.floor() as i32,
        y0: y0.floor() as i32,
        x1: x1.ceil() as i32,
        y1: y1.ceil() as i32,
    }
}

fn projected(part: &VisualPart, view: View) -> (f32, f32, f32, f32) {
    match view {
        View::Front => (part.offset[0], part.offset[1], part.size[0], part.size[1]),
        View::Side => (part.offset[2], part.offset[1], part.size[2], part.size[1]),
    }
}

fn color_from_part(part: &VisualPart) -> [u8; 4] {
    let [r, g, b, a] = part.color;
    if a <= 0.0 {
        return EMPTY_COLOR;
    }

    [
        channel_to_u8(r),
        channel_to_u8(g),
        channel_to_u8(b),
        channel_to_u8(a),
    ]
}

fn channel_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn shade(color: [u8; 4], factor: f32) -> [u8; 4] {
    [
        ((color[0] as f32 * factor).min(255.0)).round() as u8,
        ((color[1] as f32 * factor).min(255.0)).round() as u8,
        ((color[2] as f32 * factor).min(255.0)).round() as u8,
        color[3],
    ]
}

fn fill_rect(image: &mut RgbaImage, rect: Rect, color: [u8; 4]) {
    for y in rect.y0..=rect.y1 {
        for x in rect.x0..=rect.x1 {
            put_pixel_checked(image, x, y, color);
        }
    }
}

fn stroke_rect(image: &mut RgbaImage, rect: Rect, color: [u8; 4]) {
    for x in rect.x0..=rect.x1 {
        put_pixel_checked(image, x, rect.y0, color);
        put_pixel_checked(image, x, rect.y1, color);
    }
    for y in rect.y0..=rect.y1 {
        put_pixel_checked(image, rect.x0, y, color);
        put_pixel_checked(image, rect.x1, y, color);
    }
}

fn stroke_top_left(image: &mut RgbaImage, rect: Rect, color: [u8; 4]) {
    for x in rect.x0 + 1..rect.x1 {
        put_pixel_checked(image, x, rect.y0 + 1, color);
    }
    for y in rect.y0 + 1..rect.y1 {
        put_pixel_checked(image, rect.x0 + 1, y, color);
    }
}

fn stroke_bottom_right(image: &mut RgbaImage, rect: Rect, color: [u8; 4]) {
    for x in rect.x0 + 1..rect.x1 {
        put_pixel_checked(image, x, rect.y1 - 1, color);
    }
    for y in rect.y0 + 1..rect.y1 {
        put_pixel_checked(image, rect.x1 - 1, y, color);
    }
}

fn put_pixel_checked(image: &mut RgbaImage, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 {
        return;
    }

    let (x, y) = (x as u32, y as u32);
    if x < image.width() && y < image.height() {
        image.put_pixel(x, y, Rgba(color));
    }
}

#[cfg(test)]
mod tests {
    use forge_observe::{VisualManifest, VisualPart};

    use super::*;

    fn test_manifest() -> VisualManifest {
        VisualManifest::from_parts(
            1,
            "Preview Test",
            vec![
                VisualPart {
                    role: "torso".into(),
                    offset: [0.0, 0.9, 0.0],
                    size: [0.6, 0.8, 0.3],
                    material: "mat_blue".into(),
                    color: [0.1, 0.2, 0.8, 1.0],
                },
                VisualPart {
                    role: "head".into(),
                    offset: [0.0, 1.5, 0.0],
                    size: [0.3, 0.3, 0.3],
                    material: "mat_skin".into(),
                    color: [0.8, 0.6, 0.45, 1.0],
                },
            ],
        )
    }

    #[test]
    fn preview_rgba_has_expected_length() {
        let rgba =
            render_manifest_preview_rgba(&test_manifest(), View::Front, 64, 48, DEFAULT_BACKGROUND);
        assert_eq!(rgba.len(), 64 * 48 * 4);
    }

    #[test]
    fn preview_png_has_png_magic() {
        let png =
            render_manifest_preview_png(&test_manifest(), View::Front, 64, 48, DEFAULT_BACKGROUND)
                .expect("preview png should encode");
        assert!(png.starts_with(&[137, 80, 78, 71]));
        assert!(png.len() > 64);
    }

    #[test]
    fn preview_contains_non_background_pixels() {
        let rgba =
            render_manifest_preview_rgba(&test_manifest(), View::Front, 64, 48, DEFAULT_BACKGROUND);
        let any_character_pixel = rgba
            .chunks_exact(4)
            .any(|px| px != DEFAULT_BACKGROUND.as_slice());
        assert!(any_character_pixel);
    }
}
