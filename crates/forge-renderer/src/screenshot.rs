//! GPU framebuffer readback to PNG.
//!
//! Provides two entry-points:
//!
//! - [`capture_frame_to_png`] — reads an `Rgba16Float` wgpu texture (e.g. the
//!   HDR render target) back to the CPU, tone-maps/clamps to 8-bit, optionally
//!   downscales with a Lanczos3 filter, and returns raw PNG bytes.
//!
//! - [`encode_rgba_to_png_bytes`] — pure CPU helper: wraps an existing RGBA8
//!   byte slice into a PNG. Useful for tests and for other callers that already
//!   have decoded pixel data.
//!
//! ## v1 design note
//! Downscaling is done entirely on the CPU via `image::imageops::resize` after
//! readback, rather than with an extra GPU blit pass. This keeps the code
//! simple and is fast enough for occasional AI agent visual checks. For very
//! large surfaces (4K+) a GPU-side blit would be more efficient.
//!
//! ## bytes_per_row alignment
//! wgpu requires `bytes_per_row` to be aligned to
//! `COPY_BYTES_PER_ROW_ALIGNMENT` (256). We pad the mapped buffer accordingly
//! and strip the padding when constructing the `image::ImageBuffer`.

use image::{ImageBuffer, Rgba, imageops};
use thiserror::Error;

/// Errors that can occur during screenshot capture.
#[derive(Debug, Error)]
pub enum ScreenshotError {
    #[error("Source texture format {0:?} is not supported for readback (expected Rgba16Float or Rgba8Unorm/Bgra8Unorm)")]
    UnsupportedFormat(wgpu::TextureFormat),

    #[error("Buffer mapping failed: {0}")]
    MapFailed(#[from] wgpu::BufferAsyncError),

    #[error("PNG encoding failed: {0}")]
    PngEncode(String),

    #[error("Target dimensions are zero")]
    ZeroDimensions,
}

/// Size (in pixels) for the captured image.
#[derive(Debug, Clone, Copy)]
pub struct TargetSize {
    pub width: u32,
    pub height: u32,
}

impl Default for TargetSize {
    fn default() -> Self {
        Self {
            width: 256,
            height: 144,
        }
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Capture a wgpu texture to PNG bytes.
///
/// The source texture **must** have been created with
/// `TextureUsages::COPY_SRC`. Supported formats: `Rgba16Float`,
/// `Rgba8Unorm`, `Rgba8UnormSrgb`, `Bgra8Unorm`, `Bgra8UnormSrgb`.
///
/// The capture is:
/// 1. GPU → CPU buffer (blocking, using `device.poll(Maintain::Wait)`)
/// 2. f16 decode (or identity for u8 formats)
/// 3. CPU resize via `image::imageops::resize` (Lanczos3)
/// 4. PNG encode
///
/// Returns raw PNG bytes (`Vec<u8>`).
pub fn capture_frame_to_png(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source_texture: &wgpu::Texture,
    target_size: TargetSize,
) -> Result<Vec<u8>, ScreenshotError> {
    if target_size.width == 0 || target_size.height == 0 {
        return Err(ScreenshotError::ZeroDimensions);
    }

    let src_w = source_texture.width();
    let src_h = source_texture.height();
    let format = source_texture.format();

    // Bytes-per-pixel in the source format.
    let (bpp, is_f16, is_bgr) = match format {
        wgpu::TextureFormat::Rgba16Float => (8u32, true, false),
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => {
            (4, false, false)
        }
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => {
            (4, false, true)
        }
        _ => return Err(ScreenshotError::UnsupportedFormat(format)),
    };

    // Compute aligned bytes_per_row.
    let unaligned_bpr = src_w * bpp;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let aligned_bpr = (unaligned_bpr + align - 1) / align * align;
    let buffer_size = (aligned_bpr * src_h) as u64;

    // Allocate the staging buffer.
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot_staging"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    // Submit copy command.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("screenshot_encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: source_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(aligned_bpr),
                rows_per_image: Some(src_h),
            },
        },
        wgpu::Extent3d {
            width: src_w,
            height: src_h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));

    // Map the buffer (blocking).
    // wgpu 27: `device.poll(PollType::wait_indefinitely())` blocks until all
    // submitted work completes, after which the map callback will have fired.
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), wgpu::BufferAsyncError>>();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    // Ignore the PollStatus/PollError — we just need the GPU to drain.
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .expect("channel closed before callback")
        .map_err(ScreenshotError::MapFailed)?;

    let mapped = slice.get_mapped_range();
    let raw: &[u8] = &mapped;

    // Decode pixels, stripping row padding, into a flat RGBA8 vec.
    let mut rgba8: Vec<u8> = Vec::with_capacity((src_w * src_h * 4) as usize);

    if is_f16 {
        // Rgba16Float: 4 × f16 per pixel = 8 bytes per pixel.
        for row in 0..src_h {
            let row_start = (row * aligned_bpr) as usize;
            let row_bytes = (src_w * bpp) as usize;
            let row_data = &raw[row_start..row_start + row_bytes];
            for px in 0..src_w as usize {
                let base = px * 8;
                let r = f16_to_u8(u16::from_le_bytes([row_data[base], row_data[base + 1]]));
                let g = f16_to_u8(u16::from_le_bytes([row_data[base + 2], row_data[base + 3]]));
                let b = f16_to_u8(u16::from_le_bytes([row_data[base + 4], row_data[base + 5]]));
                // Alpha channel — HDR target alpha is unused; set opaque.
                rgba8.push(r);
                rgba8.push(g);
                rgba8.push(b);
                rgba8.push(255);
            }
        }
    } else if is_bgr {
        // Bgra8: swap R and B.
        for row in 0..src_h {
            let row_start = (row * aligned_bpr) as usize;
            let row_bytes = (src_w * bpp) as usize;
            let row_data = &raw[row_start..row_start + row_bytes];
            for px in 0..src_w as usize {
                let base = px * 4;
                rgba8.push(row_data[base + 2]); // R ← B
                rgba8.push(row_data[base + 1]); // G
                rgba8.push(row_data[base]); // B ← R
                rgba8.push(row_data[base + 3]); // A
            }
        }
    } else {
        // Rgba8: strip padding only.
        for row in 0..src_h {
            let row_start = (row * aligned_bpr) as usize;
            let row_bytes = (src_w * bpp) as usize;
            rgba8.extend_from_slice(&raw[row_start..row_start + row_bytes]);
        }
    }

    drop(mapped);
    staging.unmap();

    // Build ImageBuffer and resize.
    let src_img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(src_w, src_h, rgba8)
            .expect("pixel buffer size mismatch — should never happen");

    let final_img = if target_size.width == src_w && target_size.height == src_h {
        src_img
    } else {
        imageops::resize(
            &src_img,
            target_size.width,
            target_size.height,
            imageops::FilterType::Lanczos3,
        )
    };

    encode_rgba_to_png_bytes(final_img.as_raw(), target_size.width, target_size.height)
}

/// Encode a flat RGBA8 byte slice into PNG bytes.
///
/// This is a pure-CPU helper and the only function exercised by unit tests —
/// no wgpu device is needed.
pub fn encode_rgba_to_png_bytes(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, ScreenshotError> {
    use image::ImageEncoder;
    use image::codecs::png::PngEncoder;

    let mut buf = Vec::new();
    let encoder = PngEncoder::new(&mut buf);
    encoder
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| ScreenshotError::PngEncode(e.to_string()))?;
    Ok(buf)
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Convert an IEEE 754 half-precision float (u16 bits) to a clamped u8.
///
/// The conversion tone-maps by clamping [0, 1] and then scaling to [0, 255].
/// Values above 1.0 (HDR) are clamped to 255.
#[inline]
fn f16_to_u8(bits: u16) -> u8 {
    let f = f16_to_f32(bits);
    (f.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Decode an IEEE 754 half-precision float from its u16 bit pattern to f32.
///
/// This is a portable software implementation; no external crate required.
#[inline]
fn f16_to_f32(bits: u16) -> f32 {
    let sign: u32 = ((bits as u32) >> 15) << 31;
    let exp: u32 = ((bits as u32) >> 10) & 0x1f;
    let mant: u32 = (bits as u32) & 0x3ff;

    let result: u32 = if exp == 0 {
        // Subnormal / zero
        if mant == 0 {
            sign
        } else {
            // Renormalise subnormal
            let mut e = 0u32;
            let mut m = mant;
            while (m & 0x400) == 0 {
                m <<= 1;
                e += 1;
            }
            sign | ((127 - 14 - e + 1) << 23) | ((m & 0x3ff) << 13)
        }
    } else if exp == 31 {
        // Inf or NaN
        sign | 0x7f800000 | (mant << 13)
    } else {
        // Normalised
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };

    f32::from_bits(result)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that `encode_rgba_to_png_bytes` returns valid PNG magic bytes.
    /// This test does NOT require a wgpu device — it exercises only the CPU path.
    #[test]
    fn test_encode_rgba_to_png_bytes_magic() {
        let width = 256u32;
        let height = 144u32;
        // Fill with a solid mid-grey RGBA image.
        let rgba: Vec<u8> = vec![128u8, 128, 128, 255]
            .into_iter()
            .cycle()
            .take((width * height * 4) as usize)
            .collect();

        let png_bytes = encode_rgba_to_png_bytes(&rgba, width, height)
            .expect("PNG encoding should succeed");

        // PNG magic bytes: 0x89 0x50 0x4E 0x47 (\x89PNG)
        assert!(
            png_bytes.starts_with(&[137, 80, 78, 71]),
            "Output does not start with PNG magic bytes: got {:?}",
            &png_bytes[..8.min(png_bytes.len())]
        );
        assert!(
            png_bytes.len() > 64,
            "PNG output is suspiciously small: {} bytes",
            png_bytes.len()
        );
    }

    /// Sanity-check the f16 decode helper for common values.
    #[test]
    fn test_f16_to_f32_common_values() {
        // 1.0 in f16 = 0x3c00
        let one = f16_to_f32(0x3c00);
        assert!((one - 1.0).abs() < 1e-4, "f16(1.0) decoded as {}", one);

        // 0.0 in f16 = 0x0000
        let zero = f16_to_f32(0x0000);
        assert!((zero - 0.0).abs() < 1e-9, "f16(0.0) decoded as {}", zero);

        // 0.5 in f16 = 0x3800
        let half = f16_to_f32(0x3800);
        assert!((half - 0.5).abs() < 1e-4, "f16(0.5) decoded as {}", half);
    }

    /// Check that HDR values clamp to 255 and zero maps to 0.
    #[test]
    fn test_f16_to_u8_clamping() {
        // 0.0 → 0
        assert_eq!(f16_to_u8(0x0000), 0);
        // 1.0 → 255
        assert_eq!(f16_to_u8(0x3c00), 255);
        // Large HDR value (e.g. 2.0, f16=0x4000) → clamped to 255
        assert_eq!(f16_to_u8(0x4000), 255);
    }
}
