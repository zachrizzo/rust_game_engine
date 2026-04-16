use forge_core::{ForgeError, ForgeResult};

/// Loaded image pixel data in RGBA format.
pub struct ImageData {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Load an image file and return RGBA pixel data.
pub fn load_image(path: &std::path::Path) -> ForgeResult<ImageData> {
    let img = image::open(path)
        .map_err(|e| ForgeError::asset_load_failed(path.display().to_string(), e))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Ok(ImageData {
        pixels: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_png_image() {
        // Create a minimal 2x2 red PNG using the image crate.
        let dir = std::env::temp_dir().join("forge_image_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.png");

        let mut img = image::RgbaImage::new(2, 2);
        for pixel in img.pixels_mut() {
            *pixel = image::Rgba([255, 0, 0, 255]);
        }
        img.save(&path).unwrap();

        let data = load_image(&path).unwrap();
        assert_eq!(data.width, 2);
        assert_eq!(data.height, 2);
        assert_eq!(data.pixels.len(), 2 * 2 * 4); // RGBA
        // First pixel should be red.
        assert_eq!(&data.pixels[0..4], &[255, 0, 0, 255]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_nonexistent_image_returns_error() {
        let result = load_image(std::path::Path::new("/nonexistent/path.png"));
        assert!(result.is_err());
    }
}
