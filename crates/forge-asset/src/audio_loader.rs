//! Asset loader for `.ogg` and `.wav` audio files.
//!
//! Produces a [`AudioClip`] that stores the raw decoded bytes and sample metadata.
//! The clip can later be handed to `forge_audio::AudioPlayer` for playback.

use forge_core::{ForgeError, ForgeResult};
use kira::sound::static_sound::StaticSoundData;

use crate::loader::AssetLoader;

/// A loaded audio clip — holds the raw PCM frames decoded from disk.
///
/// This is the asset type produced by [`AudioLoader`].  Pass the contained
/// `data` to `AudioPlayer::play_one_shot_bytes` / `play_looping_bytes`.
#[derive(Clone)]
pub struct AudioClip {
    /// Fully-decoded Kira static sound data, ready for playback.
    pub data: StaticSoundData,
}

/// Asset loader for `.ogg` and `.wav` files.
///
/// Register with the [`AssetServer`](crate::AssetServer):
///
/// ```ignore
/// asset_server.add_loader(AudioLoader);
/// ```
pub struct AudioLoader;

impl AssetLoader for AudioLoader {
    type Asset = AudioClip;

    fn extensions(&self) -> &[&str] {
        &["ogg", "wav"]
    }

    fn load(&self, bytes: &[u8]) -> ForgeResult<AudioClip> {
        let cursor = std::io::Cursor::new(bytes.to_vec());
        let data = StaticSoundData::from_cursor(cursor)
            .map_err(|e| ForgeError::asset_load_failed("<audio>", e))?;
        Ok(AudioClip { data })
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_loader_extensions() {
        let loader = AudioLoader;
        let exts = loader.extensions();
        assert!(exts.contains(&"ogg"));
        assert!(exts.contains(&"wav"));
    }

    #[test]
    fn audio_loader_invalid_bytes_returns_error() {
        let loader = AudioLoader;
        // Random bytes that are not valid audio should return an error.
        let result = loader.load(b"not valid audio data at all!!!");
        assert!(result.is_err());
    }
}
