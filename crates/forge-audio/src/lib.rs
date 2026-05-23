//! Forge Engine audio — Kira integration.
//!
//! Provides an `AudioManager` resource for playing sounds, a `SoundHandle`
//! for controlling playback, and an `AudioPlugin` for the app builder.

pub mod playback;

pub use playback::{AudioError, AudioPlayer, AudioSource, HandleId, audio_system};

use forge_app::{App, Plugin};
use kira::AudioManager as KiraManager;
use kira::AudioManagerSettings;
use kira::backend::DefaultBackend;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub use kira;

// ── Resource ────────────────────────────────────────────────────────────────

/// Wraps Kira's AudioManager as an ECS resource.
///
/// Insert via `AudioPlugin` or `App::insert_resource(AudioManager::new())`.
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

/// Plugin that inserts an `AudioManager` resource if audio is available.
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mgr) = AudioManager::try_new() {
            app.insert_resource(mgr);
        }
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
