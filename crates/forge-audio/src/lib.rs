//! Forge Engine audio — Kira integration.
//!
//! Provides `AudioPlayer` playback helpers, named sound-event resources, and
//! an `AudioPlugin` for the app builder.

pub mod playback;
pub mod sound_events;

pub use playback::{AudioError, AudioPlayer, AudioSource, HandleId, audio_system};
pub use sound_events::{
    ActiveSoundLoops, ProceduralEnvelope, ProceduralSound, ProceduralWaveform, SoundDefinition,
    SoundEvent, SoundEventAction, SoundEventQueue, SoundLibrary, sound_event_system,
};

use forge_app::{App, Plugin};
use kira::AudioManager as KiraManager;
use kira::AudioManagerSettings;
use kira::backend::DefaultBackend;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub use kira;

// ── Resource ────────────────────────────────────────────────────────────────

/// Wraps Kira's AudioManager for use by [`AudioPlayer`].
///
/// Create with [`AudioManager::try_new`] and pass to [`AudioPlayer::new`] when
/// constructing a player manually.
pub struct AudioManager {
    inner: KiraManager<DefaultBackend>,
}

impl AudioManager {
    /// Initialise the audio backend.  Returns `None` if the backend fails to
    /// initialise (e.g. no audio device available in headless CI).
    pub fn try_new() -> Option<Self> {
        match KiraManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(mgr) => {
                info!("Audio backend initialised");
                Some(Self { inner: mgr })
            }
            Err(err) => {
                warn!("Audio backend failed to initialise: {err}");
                None
            }
        }
    }

    /// Returns a mutable reference to the inner Kira manager.
    pub fn kira_mut(&mut self) -> &mut KiraManager<DefaultBackend> {
        &mut self.inner
    }
}

// ── Plugin ───────────────────────────────────────────────────────────────────

/// Plugin that registers audio systems and inserts an `AudioPlayer` if audio is available.
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().has_resource::<SoundLibrary>() {
            app.insert_resource(SoundLibrary::default());
        }
        if !app.world().has_resource::<SoundEventQueue>() {
            app.insert_resource(SoundEventQueue::default());
        }
        if !app.world().has_resource::<ActiveSoundLoops>() {
            app.insert_resource(ActiveSoundLoops::default());
        }

        if let Some(mgr) = AudioManager::try_new() {
            app.insert_resource(AudioPlayer::new(mgr));
        }

        app.add_system(audio_system);
        app.add_system(sound_event_system);
    }
}

// ── Volume helper ─────────────────────────────────────────────────────────────

/// Master volume setting (0.0 – 1.0).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MasterVolume(pub f64);

impl Default for MasterVolume {
    fn default() -> Self {
        Self(1.0)
    }
}
