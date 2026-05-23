//! Executor for audio commands.

use forge_audio::AudioPlayer;
use forge_ecs::World;

use crate::bridge::EngineResponse;

/// Execute the `PlaySound` engine command.
///
/// Dispatches to `AudioPlayer::play_one_shot` or `AudioPlayer::play_looping`
/// depending on the `looping` flag.  Returns `{ ok: true }` on success,
/// `{ ok: true, handle: <u64> }` for looping sounds, and an error response
/// if the clip path is invalid or audio is unavailable.
pub(super) fn execute_play_sound(
    world: &mut World,
    clip: String,
    volume: f32,
    looping: bool,
) -> EngineResponse {
    // Validate clip path exists on disk before attempting to play.
    if !std::path::Path::new(&clip).exists() {
        return EngineResponse::Error {
            code: "audio_clip_not_found".to_string(),
            message: format!("Audio clip not found: '{}'", clip),
            suggestion: Some(
                "Check that the file exists and is a supported format (.ogg or .wav).".to_string(),
            ),
        };
    }

    let Some(player) = world.resource_mut::<AudioPlayer>() else {
        return EngineResponse::error(
            "audio_unavailable",
            "Audio backend is not available (no AudioPlayer resource).",
        );
    };

    if looping {
        match player.play_looping(&clip, volume) {
            Ok(handle) => EngineResponse::success(serde_json::json!({
                "ok": true,
                "handle": handle.0,
            })),
            Err(e) => EngineResponse::error("audio_play_failed", e.to_string()),
        }
    } else {
        match player.play_one_shot(&clip, volume) {
            Ok(()) => EngineResponse::success(serde_json::json!({ "ok": true })),
            Err(e) => EngineResponse::error("audio_play_failed", e.to_string()),
        }
    }
}
