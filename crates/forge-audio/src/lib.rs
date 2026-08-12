//! Forge Engine audio system (Kira integration).
//!
//! Provides an [`AudioManager`] resource, an [`AudioSource`] ECS component,
//! and an [`audio_system`] that drives playback each frame.
//!
//! Audio initialization failures (e.g., no audio device) are handled
//! gracefully: the manager falls back to a no-op state and all operations
//! are silently skipped.

use std::path::{Path, PathBuf};

use forge_ecs::{Component, World};
use kira::{AudioManager as KiraManager, AudioManagerSettings, DefaultBackend};
use kira::sound::static_sound::StaticSoundData;
use serde::{Deserialize, Serialize};
use tracing;

// ── Component ────────────────────────────────────────────────────────────────

/// ECS component that marks an entity as an audio emitter.
///
/// Set `play_requested = true` to trigger playback on the next
/// [`audio_system`] run. The system resets the flag after handling it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSource {
    /// Path to the audio file (WAV, OGG, MP3 — depends on kira features).
    pub file_path: PathBuf,
    /// Whether to loop playback.
    pub looping: bool,
    /// Volume in `[0.0, 1.0]`.
    pub volume: f64,
    /// Set to `true` to request playback. Cleared by [`audio_system`].
    #[serde(skip)]
    pub play_requested: bool,
}

impl Component for AudioSource {}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            file_path: PathBuf::new(),
            looping: false,
            volume: 1.0,
            play_requested: false,
        }
    }
}

impl AudioSource {
    /// Creates an `AudioSource` for the given file path.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            file_path: path.into(),
            ..Default::default()
        }
    }

    /// Builder: set the looping flag.
    pub fn with_loop(mut self, looping: bool) -> Self {
        self.looping = looping;
        self
    }

    /// Builder: set the volume (clamped to `[0.0, 1.0]`).
    pub fn with_volume(mut self, volume: f64) -> Self {
        self.volume = volume.clamp(0.0, 1.0);
        self
    }
}

// ── Resource ─────────────────────────────────────────────────────────────────

/// Global audio manager resource.
///
/// Wraps Kira's [`KiraManager`]. Falls back to a disabled no-op state when
/// no audio device is available (e.g., CI / headless systems).
pub struct AudioManager {
    inner: Option<KiraManager<DefaultBackend>>,
}

impl AudioManager {
    /// Initialise the audio subsystem, connecting to the default device.
    pub fn new() -> Self {
        match KiraManager::new(AudioManagerSettings::default()) {
            Ok(manager) => {
                tracing::info!("Audio manager initialised");
                Self {
                    inner: Some(manager),
                }
            }
            Err(e) => {
                tracing::warn!("Audio unavailable: {e}. Running silently.");
                Self { inner: None }
            }
        }
    }

    /// Returns `true` if an audio device is available.
    pub fn is_available(&self) -> bool {
        self.inner.is_some()
    }

    /// Play a sound file immediately (one-shot). Returns `true` on success.
    pub fn play_file(&mut self, path: &Path) -> bool {
        let Some(manager) = self.inner.as_mut() else {
            return false;
        };

        let data = match StaticSoundData::from_file(path) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("Cannot load audio '{path:?}': {e}");
                return false;
            }
        };

        match manager.play(data) {
            Ok(_) => {
                tracing::debug!("Playing '{path:?}'");
                true
            }
            Err(e) => {
                tracing::warn!("Cannot play '{path:?}': {e}");
                false
            }
        }
    }
}

impl Default for AudioManager {
    fn default() -> Self {
        Self::new()
    }
}

// ── System ────────────────────────────────────────────────────────────────────

/// ECS system: process `AudioSource` components each frame.
///
/// For every entity with an [`AudioSource`] where `play_requested == true`,
/// plays the associated file and clears the flag.
pub fn audio_system(world: &mut World) {
    // Collect pending requests (immutable pass).
    let requests: Vec<(forge_ecs::Entity, PathBuf)> = {
        let mut q = forge_ecs::QueryState::<(forge_ecs::Entity, &AudioSource)>::new(world);
        let mut pending = Vec::new();
        q.for_each(world, |(entity, src)| {
            if src.play_requested && !src.file_path.as_os_str().is_empty() {
                pending.push((entity, src.file_path.clone()));
            }
        });
        pending
    };

    if requests.is_empty() {
        return;
    }

    for (entity, path) in &requests {
        if let Some(manager) = world.resource_mut::<AudioManager>() {
            manager.play_file(path);
        }
        // Clear the one-shot request flag.
        if let Some(src) = world.get_mut::<AudioSource>(*entity) {
            src.play_requested = false;
        }
    }
}

// ── Plugin ────────────────────────────────────────────────────────────────────

/// Plugin that inserts the [`AudioManager`] resource on first use.
pub struct AudioPlugin;

impl AudioPlugin {
    /// Insert the audio manager into the world (no-op if already present).
    pub fn build(&self, world: &mut World) {
        if !world.has_resource::<AudioManager>() {
            world.insert_resource(AudioManager::new());
        }
    }
}

// ── Re-exports ────────────────────────────────────────────────────────────────

/// Re-export kira types that callers may need.
pub use kira::sound::static_sound::StaticSoundData as KiraSoundData;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_source_default_values() {
        let src = AudioSource::default();
        assert!(!src.looping);
        assert_eq!(src.volume, 1.0);
        assert!(!src.play_requested);
        assert!(src.file_path.as_os_str().is_empty());
    }

    #[test]
    fn audio_source_builder_chain() {
        let src = AudioSource::new("test.wav").with_loop(true).with_volume(0.5);
        assert_eq!(src.file_path, PathBuf::from("test.wav"));
        assert!(src.looping);
        assert_eq!(src.volume, 0.5);
    }

    #[test]
    fn audio_source_volume_clamped() {
        assert_eq!(
            AudioSource::new("f").with_volume(2.0).volume,
            1.0,
            "clamped above"
        );
        assert_eq!(
            AudioSource::new("f").with_volume(-1.0).volume,
            0.0,
            "clamped below"
        );
    }

    #[test]
    fn audio_source_serde_roundtrip() {
        let src = AudioSource {
            file_path: PathBuf::from("sounds/ambient.wav"),
            looping: true,
            volume: 0.75,
            play_requested: true, // skip-serialized
        };
        let json = serde_json::to_string(&src).unwrap();
        let src2: AudioSource = serde_json::from_str(&json).unwrap();
        assert_eq!(src2.file_path, src.file_path);
        assert_eq!(src2.looping, src.looping);
        assert_eq!(src2.volume, src.volume);
        assert!(!src2.play_requested, "skipped field resets to false");
    }

    #[test]
    fn audio_system_no_panic_without_manager() {
        let mut world = forge_ecs::World::new();
        world.spawn((AudioSource {
            file_path: PathBuf::from("nonexistent.wav"),
            play_requested: true,
            ..Default::default()
        },));
        audio_system(&mut world); // must not panic
    }

    #[test]
    fn audio_system_clears_play_requested() {
        let mut world = forge_ecs::World::new();
        // Disabled AudioManager (no device) — still processes the flag.
        world.insert_resource(AudioManager { inner: None });

        let entity = world.spawn((AudioSource {
            file_path: PathBuf::from("test.wav"),
            play_requested: true,
            ..Default::default()
        },));

        audio_system(&mut world);

        assert!(
            !world.get::<AudioSource>(entity).unwrap().play_requested,
            "play_requested should be cleared"
        );
    }

    #[test]
    fn audio_manager_disabled_not_available() {
        let mgr = AudioManager { inner: None };
        assert!(!mgr.is_available());
    }
}
