//! Integration test: prove that audio actually flows through kira.
//!
//! The test generates a 100 ms 440 Hz sine-wave WAV entirely in memory (no
//! bundled binary assets), then pushes it through `AudioPlayer` using the real
//! kira `DefaultBackend`.
//!
//! # Why `#[ignore]`?
//!
//! kira's `DefaultBackend` attempts to open a real audio device via CPAL.  On
//! headless CI runners (no sound card / no PulseAudio / no CoreAudio session)
//! `AudioManager::try_new()` returns `None`.  The tests are therefore marked
//! `#[ignore]` so the normal `cargo test` run stays green everywhere, while a
//! developer on a machine with audio hardware can run:
//!
//! ```text
//! cargo test -p forge-audio --test playback_smoke -- --ignored --nocapture
//! ```
//!
//! If the backend does init (try_new returns Some), the tests WILL exercise the
//! real kira path and panic on any error.

use std::path::Path;
use std::time::Duration;

use forge_audio::{AudioManager, AudioPlayer};

// ── WAV generator ─────────────────────────────────────────────────────────────

/// Generates a minimal mono PCM WAV in memory.
///
/// `duration_ms` – clip length in milliseconds
/// `freq_hz`     – sine frequency (440 Hz = concert A)
fn sine_wav_bytes(duration_ms: u32, freq_hz: f32) -> Vec<u8> {
    let sample_rate: u32 = 44_100;
    let n_samples = (sample_rate * duration_ms / 1000) as usize;
    let mut samples: Vec<i16> = Vec::with_capacity(n_samples);
    for i in 0..n_samples {
        let t = i as f32 / sample_rate as f32;
        let v = (2.0 * std::f32::consts::PI * freq_hz * t).sin();
        samples.push((v * i16::MAX as f32 * 0.3) as i16);
    }

    let data_size = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + samples.len() * 2);

    // RIFF chunk descriptor
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_size).to_le_bytes()); // ChunkSize
    buf.extend_from_slice(b"WAVE");

    // fmt sub-chunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size (PCM)
    buf.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat (1 = PCM)
    buf.extend_from_slice(&1u16.to_le_bytes()); // NumChannels (mono)
    buf.extend_from_slice(&sample_rate.to_le_bytes()); // SampleRate
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // ByteRate
    buf.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    buf.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample

    // data sub-chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());
    for s in &samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }

    buf
}

/// Write the WAV bytes to a temp file and return the path.
fn write_sine_wav(path: &Path, duration_ms: u32, freq_hz: f32) -> std::io::Result<()> {
    let bytes = sine_wav_bytes(duration_ms, freq_hz);
    std::fs::write(path, bytes)
}

// ── Helper ────────────────────────────────────────────────────────────────────

/// Attempt to build an `AudioPlayer`.  Returns `None` if the backend is
/// unavailable (headless CI), in which case the caller should skip the test.
fn try_build_player() -> Option<AudioPlayer> {
    let manager = AudioManager::try_new()?;
    Some(AudioPlayer::new(manager))
}

// ── Tests ─────────────────────────────────────────────────────────────────────

/// One-shot playback from raw bytes returns `Ok(())` and the player does not
/// panic or error out while kira processes the buffer.
#[test]
#[ignore = "requires audio hardware — run with: cargo test -p forge-audio --test playback_smoke -- --ignored --nocapture"]
fn one_shot_bytes_returns_ok() {
    let mut player = match try_build_player() {
        Some(p) => p,
        None => {
            eprintln!("SKIP: audio backend unavailable");
            return;
        }
    };

    let wav = sine_wav_bytes(100, 440.0);
    player
        .play_one_shot_bytes("sine_440hz.wav", wav, 0.5)
        .expect("play_one_shot_bytes must return Ok");

    // Give kira's mixer thread 50 ms to ingest the buffer without panicking.
    std::thread::sleep(Duration::from_millis(50));
    // If we reach here kira processed the audio without errors.
    eprintln!("one_shot_bytes_returns_ok: PASSED");
}

/// One-shot playback from a file path round-trips through disk I/O and kira.
#[test]
#[ignore = "requires audio hardware — run with: cargo test -p forge-audio --test playback_smoke -- --ignored --nocapture"]
fn one_shot_path_returns_ok() {
    let mut player = match try_build_player() {
        Some(p) => p,
        None => {
            eprintln!("SKIP: audio backend unavailable");
            return;
        }
    };

    let dir = std::env::temp_dir();
    let wav_path = dir.join("forge_audio_test_one_shot.wav");
    write_sine_wav(&wav_path, 100, 440.0).expect("write temp WAV");

    player
        .play_one_shot(wav_path.to_str().unwrap(), 0.5)
        .expect("play_one_shot must return Ok");

    std::thread::sleep(Duration::from_millis(50));
    eprintln!("one_shot_path_returns_ok: PASSED");

    let _ = std::fs::remove_file(&wav_path);
}

/// Looping playback from raw bytes returns a valid `HandleId`; stopping it
/// returns `Ok(())` with no panic.
#[test]
#[ignore = "requires audio hardware — run with: cargo test -p forge-audio --test playback_smoke -- --ignored --nocapture"]
fn looping_bytes_start_and_stop() {
    let mut player = match try_build_player() {
        Some(p) => p,
        None => {
            eprintln!("SKIP: audio backend unavailable");
            return;
        }
    };

    let wav = sine_wav_bytes(100, 440.0);
    let handle = player
        .play_looping_bytes("loop_440hz.wav", wav, 0.3)
        .expect("play_looping_bytes must return Ok(HandleId)");

    // Let it loop for 50 ms.
    std::thread::sleep(Duration::from_millis(50));

    // Stop the loop — must succeed.
    player.stop(handle).expect("stop(handle) must return Ok");

    // Brief pause to let kira finish the stop tween.
    std::thread::sleep(Duration::from_millis(20));
    eprintln!("looping_bytes_start_and_stop: PASSED (handle id = {:?})", handle);
}

/// Stopping a handle that does not exist must return `HandleNotFound`, not panic.
#[test]
#[ignore = "requires audio hardware — run with: cargo test -p forge-audio --test playback_smoke -- --ignored --nocapture"]
fn stop_unknown_handle_returns_err() {
    let mut player = match try_build_player() {
        Some(p) => p,
        None => {
            eprintln!("SKIP: audio backend unavailable");
            return;
        }
    };

    use forge_audio::HandleId;
    let bogus = HandleId(u64::MAX);
    let result = player.stop(bogus);
    assert!(
        result.is_err(),
        "stopping an unknown handle must return Err"
    );
    eprintln!(
        "stop_unknown_handle_returns_err: PASSED — err = {:?}",
        result.unwrap_err()
    );
}

/// WAV generator sanity-check: output has the right size and RIFF header.
/// This test runs everywhere (no audio hardware needed).
#[test]
fn sine_wav_generator_produces_valid_header() {
    let bytes = sine_wav_bytes(100, 440.0);

    // Minimum WAV is 44-byte header + at least 1 sample.
    assert!(bytes.len() >= 44, "WAV must be at least 44 bytes");

    // RIFF magic
    assert_eq!(&bytes[0..4], b"RIFF", "RIFF magic mismatch");
    assert_eq!(&bytes[8..12], b"WAVE", "WAVE format mismatch");
    assert_eq!(&bytes[12..16], b"fmt ", "fmt chunk missing");
    assert_eq!(&bytes[36..40], b"data", "data chunk missing");

    // 100 ms at 44100 Hz mono 16-bit = 4410 samples × 2 bytes = 8820 bytes data
    let data_size = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
    assert_eq!(data_size, 8820, "unexpected data chunk size");

    eprintln!("sine_wav_generator_produces_valid_header: PASSED ({} bytes)", bytes.len());
}
