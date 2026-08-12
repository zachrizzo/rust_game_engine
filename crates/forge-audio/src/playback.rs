//! Audio playback — ECS component, AudioPlayer resource, and per-frame system.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use kira::Tween;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{debug, warn};

use crate::AudioManager;

// ── Error type ────────────────────────────────────────────────────────────────

/// Errors that can occur during audio playback.
#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Audio backend unavailable")]
    BackendUnavailable,

    #[error("Failed to load clip '{0}': {1}")]
    LoadFailed(String, String),

    #[error("Failed to play clip '{0}': {1}")]
    PlayFailed(String, String),

    #[error("No audio handle with id {0}")]
    HandleNotFound(u64),
}

// ── HandleId ─────────────────────────────────────────────────────────────────

/// An opaque identifier for a playing looped sound, returned by
/// [`AudioPlayer::play_looping`] and accepted by [`AudioPlayer::stop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HandleId(pub u64);

// ── AudioSource component ─────────────────────────────────────────────────────

/// ECS component that describes an audio source attached to an entity.
///
/// Attach this component to an entity before it is spawned and set
/// `play_on_spawn = true` to have the audio system dispatch playback
/// automatically on the first frame the entity is alive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSource {
    /// Asset path / ID of the audio clip (e.g. `"sounds/footstep.ogg"`).
    pub clip: String,

    /// If `true`, the clip starts playing on the first frame this component
    /// is observed by [`audio_system`].  The field is then set to `false` to
    /// prevent re-triggering.
    pub play_on_spawn: bool,

    /// Whether the clip should loop indefinitely.
    pub looping: bool,

    /// Playback volume in the range `0.0` (silence) – `1.0` (full).
    pub volume: f32,

    /// Internal: tracks whether play_on_spawn has already fired.
    #[serde(skip)]
    pub(crate) played: bool,
}

impl AudioSource {
    /// Create a new one-shot source.
    pub fn one_shot(clip: impl Into<String>, volume: f32) -> Self {
        Self {
            clip: clip.into(),
            play_on_spawn: true,
            looping: false,
            volume,
            played: false,
        }
    }

    /// Create a new looping source.
    pub fn looping(clip: impl Into<String>, volume: f32) -> Self {
        Self {
            clip: clip.into(),
            play_on_spawn: true,
            looping: true,
            volume,
            played: false,
        }
    }
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            clip: String::new(),
            play_on_spawn: false,
            looping: false,
            volume: 1.0,
            played: false,
        }
    }
}

// Implement ECS Component for AudioSource.
impl forge_ecs::component::Component for AudioSource {}

// ── Volume conversion ─────────────────────────────────────────────────────────

/// Convert a linear volume scalar (0.0 – 1.0) to Kira's `Decibels`.
fn linear_to_decibels(linear: f32) -> kira::Decibels {
    if linear >= 1.0 {
        return kira::Decibels::IDENTITY;
    }
    if linear <= 0.0 {
        return kira::Decibels::SILENCE;
    }
    kira::Decibels(20.0 * linear.log10())
}

// ── AudioPlayer resource ──────────────────────────────────────────────────────

static NEXT_HANDLE_ID: AtomicU64 = AtomicU64::new(1);

/// ECS resource that wraps the Kira `AudioManager` and provides high-level
/// playback helpers.
///
/// Inserted by [`AudioPlugin`](crate::AudioPlugin) when a backend is available.
pub struct AudioPlayer {
    manager: crate::AudioManager,
    /// Live handles for looped sounds keyed by `HandleId`.
    active: HashMap<u64, StaticSoundHandle>,
}

impl AudioPlayer {
    /// Wraps an existing `AudioManager`.
    pub fn new(manager: AudioManager) -> Self {
        Self {
            manager,
            active: HashMap::new(),
        }
    }

    /// Play a one-shot clip from raw bytes.  The bytes must be in a format
    /// supported by the `kira` backend (ogg, wav, mp3, flac, …).
    ///
    /// `clip_path` is only used for error messages.
    pub fn play_one_shot_bytes(
        &mut self,
        clip_path: &str,
        bytes: Vec<u8>,
        volume: f32,
    ) -> Result<(), AudioError> {
        let cursor = std::io::Cursor::new(bytes);
        let data = StaticSoundData::from_cursor(cursor)
            .map_err(|e| AudioError::LoadFailed(clip_path.to_string(), e.to_string()))?
            .volume(linear_to_decibels(volume));

        self.manager
            .kira_mut()
            .play(data)
            .map_err(|e| AudioError::PlayFailed(clip_path.to_string(), e.to_string()))?;
        Ok(())
    }

    /// Play a clip identified by its file-system path.  The file is read from
    /// disk on each call (no caching — prefer using the asset server +
    /// [`play_one_shot_bytes`](Self::play_one_shot_bytes) for hot paths).
    pub fn play_one_shot(&mut self, clip_path: &str, volume: f32) -> Result<(), AudioError> {
        let bytes = std::fs::read(clip_path)
            .map_err(|e| AudioError::LoadFailed(clip_path.to_string(), e.to_string()))?;
        self.play_one_shot_bytes(clip_path, bytes, volume)
    }

    /// Play a looping clip from raw bytes, returning a `HandleId` that can be
    /// passed to [`stop`](Self::stop).
    pub fn play_looping_bytes(
        &mut self,
        clip_path: &str,
        bytes: Vec<u8>,
        volume: f32,
    ) -> Result<HandleId, AudioError> {
        let cursor = std::io::Cursor::new(bytes);
        let settings = StaticSoundSettings::default().loop_region(..);
        let data = StaticSoundData::from_cursor(cursor)
            .map_err(|e| AudioError::LoadFailed(clip_path.to_string(), e.to_string()))?
            .volume(linear_to_decibels(volume))
            .with_settings(settings);

        let handle = self
            .manager
            .kira_mut()
            .play(data)
            .map_err(|e| AudioError::PlayFailed(clip_path.to_string(), e.to_string()))?;

        let id = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
        self.active.insert(id, handle);
        Ok(HandleId(id))
    }

    /// Play a looping clip by file-system path.
    pub fn play_looping(&mut self, clip_path: &str, volume: f32) -> Result<HandleId, AudioError> {
        let bytes = std::fs::read(clip_path)
            .map_err(|e| AudioError::LoadFailed(clip_path.to_string(), e.to_string()))?;
        self.play_looping_bytes(clip_path, bytes, volume)
    }

    /// Stop a looping clip previously started with [`play_looping`](Self::play_looping)
    /// or [`play_looping_bytes`](Self::play_looping_bytes).
    pub fn stop(&mut self, handle: HandleId) -> Result<(), AudioError> {
        match self.active.remove(&handle.0) {
            Some(mut h) => {
                h.stop(Tween::default());
                Ok(())
            }
            None => Err(AudioError::HandleNotFound(handle.0)),
        }
    }
}

// ── audio_system ──────────────────────────────────────────────────────────────

/// Per-frame system: iterate entities with an [`AudioSource`] component that
/// has `play_on_spawn = true` and `played = false`, dispatch playback via the
/// [`AudioPlayer`] resource, and mark them as played.
///
/// Call this from your app's update loop after inserting the `AudioPlayer`
/// resource.  If the `AudioPlayer` resource is not present (headless / CI),
/// the function is a no-op.
///
/// # Example
///
/// ```ignore
/// // In your update loop:
/// forge_audio::playback::audio_system(&mut world);
/// ```
pub fn audio_system(world: &mut forge_ecs::World) {
    use forge_ecs::{Entity, QueryState};

    // Collect entities that need one-shot or looping playback.
    let mut to_play: Vec<(Entity, String, f32, bool)> = Vec::new();
    {
        let mut query = QueryState::<(Entity, &AudioSource)>::new(world);
        for (entity, source) in query.collect(world) {
            if source.play_on_spawn && !source.played {
                to_play.push((entity, source.clip.clone(), source.volume, source.looping));
            }
        }
    }

    for (entity, clip, volume, looping) in to_play {
        // Mark as played first so that we don't re-trigger even on error.
        if let Some(source) = world.get_mut::<AudioSource>(entity) {
            source.played = true;
        }

        // Dispatch to AudioPlayer if it's available.
        if let Some(player) = world.resource_mut::<AudioPlayer>() {
            let result = if looping {
                player.play_looping(&clip, volume).map(|_| ())
            } else {
                player.play_one_shot(&clip, volume)
            };
            if let Err(e) = result {
                warn!("audio_system: failed to play '{}': {}", clip, e);
            }
        } else {
            debug!(
                "audio_system: AudioPlayer resource not present; dropping '{}'",
                clip
            );
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_source_serde_roundtrip() {
        let src = AudioSource {
            clip: "sounds/boom.ogg".to_string(),
            play_on_spawn: true,
            looping: false,
            volume: 0.75,
            played: false,
        };

        let json = serde_json::to_string(&src).expect("serialize");
        let restored: AudioSource = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored.clip, src.clip);
        assert_eq!(restored.play_on_spawn, src.play_on_spawn);
        assert_eq!(restored.looping, src.looping);
        assert!((restored.volume - src.volume).abs() < 1e-6);
        // `played` is #[serde(skip)], so it resets to false on deserialize.
        assert!(!restored.played);
    }

    #[test]
    fn audio_source_serde_skip_played_field() {
        let mut src = AudioSource::one_shot("test.wav", 1.0);
        src.played = true; // simulate having played

        let json = serde_json::to_string(&src).expect("serialize");
        // `played` should not appear in the serialized form.
        assert!(!json.contains("played"), "played field must be skipped");

        let restored: AudioSource = serde_json::from_str(&json).expect("deserialize");
        // Must reset to false after deserialize.
        assert!(!restored.played);
    }

    #[test]
    fn linear_to_decibels_identity() {
        let db = linear_to_decibels(1.0);
        assert_eq!(db, kira::Decibels::IDENTITY);
    }

    #[test]
    fn linear_to_decibels_silence() {
        let db = linear_to_decibels(0.0);
        assert_eq!(db, kira::Decibels::SILENCE);
    }

    #[test]
    fn handle_id_serde() {
        let h = HandleId(42);
        let json = serde_json::to_string(&h).unwrap();
        let restored: HandleId = serde_json::from_str(&json).unwrap();
        assert_eq!(h, restored);
    }
}
