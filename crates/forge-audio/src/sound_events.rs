//! Named sound events for gameplay-friendly audio dispatch.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::{AudioError, AudioPlayer, HandleId};

const PROCEDURAL_SAMPLE_RATE: u32 = 44_100;
const PROCEDURAL_MAX_DURATION_SECONDS: f32 = 30.0;

fn default_volume() -> f32 {
    1.0
}

fn default_duration_seconds() -> f32 {
    0.25
}

fn default_frequency_hz() -> f32 {
    440.0
}

fn default_attack_seconds() -> f32 {
    0.002
}

fn default_release_seconds() -> f32 {
    0.01
}

// ── Sound definitions ────────────────────────────────────────────────────────

/// Basic waveform used by a generated sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralWaveform {
    /// A smooth sine wave tone.
    Sine,
    /// A hard-edged square wave tone.
    Square,
    /// A triangular wave tone.
    Triangle,
    /// A rising sawtooth wave tone.
    Saw,
    /// Deterministic sample-and-hold noise.
    Noise,
}

impl Default for ProceduralWaveform {
    fn default() -> Self {
        Self::Sine
    }
}

/// Simple fade envelope for generated sounds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProceduralEnvelope {
    /// Fade-in time in seconds.
    #[serde(default = "default_attack_seconds")]
    pub attack_seconds: f32,

    /// Fade-out time in seconds.
    #[serde(default = "default_release_seconds")]
    pub release_seconds: f32,
}

impl Default for ProceduralEnvelope {
    fn default() -> Self {
        Self {
            attack_seconds: default_attack_seconds(),
            release_seconds: default_release_seconds(),
        }
    }
}

/// Serializable descriptor for a small generated sound.
///
/// This intentionally covers lightweight gameplay cues: simple waveforms,
/// optional pitch sweeps, per-generator gain, and a short fade envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProceduralSound {
    /// Shape of the generated waveform.
    #[serde(default)]
    pub waveform: ProceduralWaveform,

    /// Generated clip duration in seconds.
    #[serde(default = "default_duration_seconds")]
    pub duration_seconds: f32,

    /// Start frequency in Hz.
    #[serde(default = "default_frequency_hz")]
    pub frequency: f32,

    /// Optional end frequency in Hz for a linear pitch sweep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_end: Option<f32>,

    /// Generator gain before the event/library playback volume is applied.
    #[serde(default = "default_volume")]
    pub volume: f32,

    /// Fade envelope applied to the generated samples.
    #[serde(default)]
    pub envelope: ProceduralEnvelope,
}

impl ProceduralSound {
    /// Create a generated sound with the given waveform, duration, and frequency.
    pub fn new(waveform: ProceduralWaveform, duration_seconds: f32, frequency: f32) -> Self {
        Self {
            waveform,
            duration_seconds,
            frequency,
            frequency_end: None,
            volume: default_volume(),
            envelope: ProceduralEnvelope::default(),
        }
    }

    /// Create a sine-wave generated sound.
    pub fn sine(duration_seconds: f32, frequency: f32) -> Self {
        Self::new(ProceduralWaveform::Sine, duration_seconds, frequency)
    }

    /// Create a noise generated sound.
    pub fn noise(duration_seconds: f32, frequency: f32) -> Self {
        Self::new(ProceduralWaveform::Noise, duration_seconds, frequency)
    }

    /// Generate this sound as mono 16-bit PCM WAV bytes.
    pub fn to_wav_bytes(&self) -> Vec<u8> {
        generate_procedural_wav(self)
    }
}

impl Default for ProceduralSound {
    fn default() -> Self {
        Self::sine(default_duration_seconds(), default_frequency_hz())
    }
}

/// Serializable sound metadata addressed by a logical gameplay name.
///
/// Store these in a [`SoundLibrary`] so gameplay code can emit `"jump"` or
/// `"music_battle"` instead of hard-coding asset paths at every call site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundDefinition {
    /// Asset path / ID of the audio clip (e.g. `"sounds/jump.ogg"`).
    #[serde(default)]
    pub clip: String,

    /// Default playback volume in the range `0.0` (silence) - `1.0` (full).
    #[serde(default = "default_volume")]
    pub volume: f32,

    /// Whether this sound should loop when played without an event override.
    #[serde(default)]
    pub looping: bool,

    /// Optional generated sound descriptor used when [`clip`](Self::clip) is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub procedural: Option<ProceduralSound>,
}

impl SoundDefinition {
    /// Create a one-shot sound definition.
    pub fn one_shot(clip: impl Into<String>, volume: f32) -> Self {
        Self {
            clip: clip.into(),
            volume,
            looping: false,
            procedural: None,
        }
    }

    /// Create a looping sound definition.
    pub fn looping(clip: impl Into<String>, volume: f32) -> Self {
        Self {
            clip: clip.into(),
            volume,
            looping: true,
            procedural: None,
        }
    }

    /// Create a one-shot generated sound definition.
    pub fn generated(procedural: ProceduralSound, volume: f32) -> Self {
        Self {
            clip: String::new(),
            volume,
            looping: false,
            procedural: Some(procedural),
        }
    }

    /// Create a looping generated sound definition.
    pub fn generated_looping(procedural: ProceduralSound, volume: f32) -> Self {
        Self {
            looping: true,
            ..Self::generated(procedural, volume)
        }
    }

    /// Generate WAV bytes when this definition is procedural and has no clip path.
    pub fn generated_wav_bytes(&self) -> Option<Vec<u8>> {
        if self.clip.is_empty() {
            self.procedural.as_ref().map(ProceduralSound::to_wav_bytes)
        } else {
            None
        }
    }
}

impl Default for SoundDefinition {
    fn default() -> Self {
        Self {
            clip: String::new(),
            volume: default_volume(),
            looping: false,
            procedural: None,
        }
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn sanitized_frequency(value: f32) -> f32 {
    finite_or(value, default_frequency_hz()).max(1.0)
}

fn envelope_gain(t: f32, duration: f32, envelope: ProceduralEnvelope) -> f32 {
    let attack = finite_or(envelope.attack_seconds, 0.0)
        .max(0.0)
        .min(duration);
    let release = finite_or(envelope.release_seconds, 0.0)
        .max(0.0)
        .min(duration);
    let mut gain: f32 = 1.0;

    if attack > 0.0 && t < attack {
        gain = gain.min(t / attack);
    }
    if release > 0.0 {
        let remaining = (duration - t).max(0.0);
        if remaining < release {
            gain = gain.min(remaining / release);
        }
    }

    gain.clamp(0.0, 1.0)
}

fn next_noise_sample(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

fn waveform_sample(
    waveform: ProceduralWaveform,
    phase: &mut f32,
    noise_phase: &mut f32,
    noise_value: &mut f32,
    noise_state: &mut u32,
    frequency: f32,
) -> f32 {
    let cycle_step = frequency / PROCEDURAL_SAMPLE_RATE as f32;

    match waveform {
        ProceduralWaveform::Sine => {
            let sample = (std::f32::consts::TAU * *phase).sin();
            *phase = (*phase + cycle_step).fract();
            sample
        }
        ProceduralWaveform::Square => {
            let sample = if *phase < 0.5 { 1.0 } else { -1.0 };
            *phase = (*phase + cycle_step).fract();
            sample
        }
        ProceduralWaveform::Triangle => {
            let sample = 1.0 - 4.0 * (*phase - 0.5).abs();
            *phase = (*phase + cycle_step).fract();
            sample
        }
        ProceduralWaveform::Saw => {
            let sample = 2.0 * *phase - 1.0;
            *phase = (*phase + cycle_step).fract();
            sample
        }
        ProceduralWaveform::Noise => {
            *noise_phase += cycle_step;
            if *noise_phase >= 1.0 {
                *noise_phase = (*noise_phase).fract();
                *noise_value = next_noise_sample(noise_state);
            }
            *noise_value
        }
    }
}

fn generate_procedural_wav(sound: &ProceduralSound) -> Vec<u8> {
    let duration = finite_or(sound.duration_seconds, default_duration_seconds()).clamp(
        1.0 / PROCEDURAL_SAMPLE_RATE as f32,
        PROCEDURAL_MAX_DURATION_SECONDS,
    );
    let sample_count = (duration * PROCEDURAL_SAMPLE_RATE as f32).ceil() as usize;
    let start_frequency = sanitized_frequency(sound.frequency);
    let end_frequency = sanitized_frequency(sound.frequency_end.unwrap_or(sound.frequency));
    let volume = finite_or(sound.volume, default_volume()).clamp(0.0, 1.0);

    let mut samples = Vec::with_capacity(sample_count);
    let mut phase = 0.0;
    let mut noise_phase = 1.0;
    let mut noise_value = 0.0;
    let mut noise_state = 0x6d2b_79f5;

    for index in 0..sample_count {
        let progress = if sample_count <= 1 {
            0.0
        } else {
            index as f32 / (sample_count - 1) as f32
        };
        let frequency = start_frequency + (end_frequency - start_frequency) * progress;
        let t = index as f32 / PROCEDURAL_SAMPLE_RATE as f32;
        let sample = waveform_sample(
            sound.waveform,
            &mut phase,
            &mut noise_phase,
            &mut noise_value,
            &mut noise_state,
            frequency,
        ) * volume
            * envelope_gain(t, duration, sound.envelope);
        samples.push((sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16);
    }

    mono_pcm_wav_bytes(&samples, PROCEDURAL_SAMPLE_RATE)
}

/// Encode mono 16-bit PCM samples as a complete in-memory WAV file
/// (44-byte RIFF header + data chunk).
///
/// Public so tests and tools encode WAV bytes through the same code path the
/// engine ships, rather than maintaining a parallel header writer.
pub fn mono_pcm_wav_bytes(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_size = (samples.len() * std::mem::size_of::<i16>()) as u32;
    let mut bytes = Vec::with_capacity(44 + data_size as usize);

    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());

    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }

    bytes
}

/// Serializable resource mapping logical gameplay names to sound definitions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundLibrary {
    /// Named sounds available to [`sound_event_system`].
    #[serde(default)]
    pub sounds: HashMap<String, SoundDefinition>,
}

impl SoundLibrary {
    /// Create an empty library.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or replace a named sound definition.
    pub fn insert(&mut self, name: impl Into<String>, sound: SoundDefinition) -> &mut Self {
        self.sounds.insert(name.into(), sound);
        self
    }

    /// Register or replace a named one-shot sound.
    pub fn insert_one_shot(
        &mut self,
        name: impl Into<String>,
        clip: impl Into<String>,
        volume: f32,
    ) -> &mut Self {
        self.insert(name, SoundDefinition::one_shot(clip, volume))
    }

    /// Register or replace a named looping sound.
    pub fn insert_looping(
        &mut self,
        name: impl Into<String>,
        clip: impl Into<String>,
        volume: f32,
    ) -> &mut Self {
        self.insert(name, SoundDefinition::looping(clip, volume))
    }

    /// Get a sound definition by logical name.
    pub fn get(&self, name: &str) -> Option<&SoundDefinition> {
        self.sounds.get(name)
    }

    /// Returns `true` if the library has a sound with this logical name.
    pub fn contains(&self, name: &str) -> bool {
        self.sounds.contains_key(name)
    }

    /// Number of named sounds in the library.
    pub fn len(&self) -> usize {
        self.sounds.len()
    }

    /// Returns `true` if the library contains no sounds.
    pub fn is_empty(&self) -> bool {
        self.sounds.is_empty()
    }
}

// ── Sound events ─────────────────────────────────────────────────────────────

/// Command represented by a [`SoundEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundEventAction {
    /// Play the named sound using the library defaults plus event overrides.
    Play,
    /// Stop a previously-started looping sound.
    StopLoop,
}

impl Default for SoundEventAction {
    fn default() -> Self {
        Self::Play
    }
}

/// Serializable gameplay request to play or stop a logical sound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundEvent {
    /// Logical sound name looked up in [`SoundLibrary`].
    #[serde(default)]
    pub name: String,

    /// What this event should do.
    #[serde(default)]
    pub action: SoundEventAction,

    /// Optional per-event volume override.
    #[serde(default)]
    pub volume: Option<f32>,

    /// Optional per-event looping override.
    #[serde(default)]
    pub looping: Option<bool>,

    /// Optional stable key for controlling a looping instance.
    ///
    /// When omitted, the sound name itself is used. Supplying a distinct key
    /// lets multiple entities play the same looping sound independently.
    #[serde(default)]
    pub loop_key: Option<String>,
}

impl SoundEvent {
    /// Create a play event for a logical sound.
    pub fn play(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            action: SoundEventAction::Play,
            volume: None,
            looping: None,
            loop_key: None,
        }
    }

    /// Create a one-shot play event for a logical sound.
    pub fn one_shot(name: impl Into<String>) -> Self {
        Self::play(name).with_looping(false)
    }

    /// Create a looping play event for a logical sound.
    pub fn looping(name: impl Into<String>) -> Self {
        Self::play(name).with_looping(true)
    }

    /// Create an event that stops a looping sound.
    pub fn stop_loop(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            action: SoundEventAction::StopLoop,
            volume: None,
            looping: None,
            loop_key: None,
        }
    }

    /// Set a per-event volume override.
    pub fn with_volume(mut self, volume: f32) -> Self {
        self.volume = Some(volume);
        self
    }

    /// Set whether this event should play as a loop.
    pub fn with_looping(mut self, looping: bool) -> Self {
        self.looping = Some(looping);
        self
    }

    /// Set the stable loop key used for start/stop control.
    pub fn with_loop_key(mut self, loop_key: impl Into<String>) -> Self {
        self.loop_key = Some(loop_key.into());
        self
    }

    fn effective_loop_key(&self) -> String {
        self.loop_key.clone().unwrap_or_else(|| self.name.clone())
    }
}

impl Default for SoundEvent {
    fn default() -> Self {
        Self::play("")
    }
}

/// Serializable FIFO resource for gameplay sound events.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundEventQueue {
    /// Queued events drained by [`sound_event_system`].
    #[serde(default)]
    pub events: Vec<SoundEvent>,
}

impl SoundEventQueue {
    /// Create an empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue an arbitrary sound event.
    pub fn push(&mut self, event: SoundEvent) -> &mut Self {
        self.events.push(event);
        self
    }

    /// Queue a play event using the library's default looping mode.
    pub fn play(&mut self, name: impl Into<String>) -> &mut Self {
        self.push(SoundEvent::play(name))
    }

    /// Queue a one-shot play event.
    pub fn one_shot(&mut self, name: impl Into<String>) -> &mut Self {
        self.push(SoundEvent::one_shot(name))
    }

    /// Queue a looping play event.
    pub fn looping(&mut self, name: impl Into<String>) -> &mut Self {
        self.push(SoundEvent::looping(name))
    }

    /// Queue a stop event for a looping sound.
    pub fn stop_loop(&mut self, name: impl Into<String>) -> &mut Self {
        self.push(SoundEvent::stop_loop(name))
    }

    /// Drain all queued events in FIFO order.
    pub fn drain(&mut self) -> Vec<SoundEvent> {
        self.events.drain(..).collect()
    }

    /// Clear all queued events without dispatching them.
    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// Number of queued events.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Returns `true` if the queue contains no events.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// Runtime resource that tracks loop handles by stable logical key.
///
/// These handles are only meaningful for the current process. The type derives
/// serde for tooling visibility, but games should not persist it as save data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActiveSoundLoops {
    /// Active loop handles keyed by [`SoundEvent::loop_key`] or sound name.
    #[serde(default)]
    pub loops: HashMap<String, HandleId>,
}

impl ActiveSoundLoops {
    /// Create an empty active loop registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the handle for an active loop key.
    pub fn get(&self, loop_key: &str) -> Option<HandleId> {
        self.loops.get(loop_key).copied()
    }

    /// Returns `true` when a loop key is currently tracked.
    pub fn contains(&self, loop_key: &str) -> bool {
        self.loops.contains_key(loop_key)
    }

    /// Number of active loops currently tracked.
    pub fn len(&self) -> usize {
        self.loops.len()
    }

    /// Returns `true` if no loops are currently tracked.
    pub fn is_empty(&self) -> bool {
        self.loops.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ResolvedSoundSource {
    Clip(String),
    Procedural {
        label: String,
        sound: ProceduralSound,
    },
}

impl ResolvedSoundSource {
    fn from_definition(name: &str, sound: &SoundDefinition) -> Self {
        if sound.clip.is_empty() {
            if let Some(procedural) = &sound.procedural {
                return Self::Procedural {
                    label: format!("generated:{name}.wav"),
                    sound: procedural.clone(),
                };
            }
        }

        Self::Clip(sound.clip.clone())
    }

    fn label(&self) -> &str {
        match self {
            Self::Clip(clip) => clip,
            Self::Procedural { label, .. } => label,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ResolvedSoundCommand {
    OneShot {
        name: String,
        source: ResolvedSoundSource,
        volume: f32,
    },
    StartLoop {
        name: String,
        source: ResolvedSoundSource,
        volume: f32,
        loop_key: String,
    },
    StopLoop {
        name: String,
        loop_key: String,
    },
}

fn resolve_sound_events(
    events: &[SoundEvent],
    library: &SoundLibrary,
) -> Vec<ResolvedSoundCommand> {
    let mut commands = Vec::with_capacity(events.len());

    for event in events {
        match event.action {
            SoundEventAction::Play => {
                let Some(sound) = library.get(&event.name) else {
                    warn!(
                        "sound_event_system: sound '{}' is not registered in SoundLibrary",
                        event.name
                    );
                    continue;
                };

                let volume = event.volume.unwrap_or(sound.volume);
                let looping = event.looping.unwrap_or(sound.looping);
                if looping {
                    commands.push(ResolvedSoundCommand::StartLoop {
                        name: event.name.clone(),
                        source: ResolvedSoundSource::from_definition(&event.name, sound),
                        volume,
                        loop_key: event.effective_loop_key(),
                    });
                } else {
                    commands.push(ResolvedSoundCommand::OneShot {
                        name: event.name.clone(),
                        source: ResolvedSoundSource::from_definition(&event.name, sound),
                        volume,
                    });
                }
            }
            SoundEventAction::StopLoop => commands.push(ResolvedSoundCommand::StopLoop {
                name: event.name.clone(),
                loop_key: event.effective_loop_key(),
            }),
        }
    }

    commands
}

fn play_one_shot_source(
    player: &mut AudioPlayer,
    source: &ResolvedSoundSource,
    volume: f32,
) -> Result<(), AudioError> {
    match source {
        ResolvedSoundSource::Clip(clip) => player.play_one_shot(clip, volume),
        ResolvedSoundSource::Procedural { label, sound } => {
            player.play_one_shot_bytes(label, sound.to_wav_bytes(), volume)
        }
    }
}

fn play_looping_source(
    player: &mut AudioPlayer,
    source: &ResolvedSoundSource,
    volume: f32,
) -> Result<HandleId, AudioError> {
    match source {
        ResolvedSoundSource::Clip(clip) => player.play_looping(clip, volume),
        ResolvedSoundSource::Procedural { label, sound } => {
            player.play_looping_bytes(label, sound.to_wav_bytes(), volume)
        }
    }
}

fn run_sound_command(
    command: ResolvedSoundCommand,
    player: &mut AudioPlayer,
    active_loops: &mut ActiveSoundLoops,
) {
    match command {
        ResolvedSoundCommand::OneShot {
            name,
            source,
            volume,
        } => {
            if let Err(err) = play_one_shot_source(player, &source, volume) {
                warn!(
                    "sound_event_system: failed to play sound '{}' from '{}': {}",
                    name,
                    source.label(),
                    err
                );
            }
        }
        ResolvedSoundCommand::StartLoop {
            name,
            source,
            volume,
            loop_key,
        } => {
            if active_loops.contains(&loop_key) {
                debug!(
                    "sound_event_system: loop '{}' for sound '{}' is already active",
                    loop_key, name
                );
                return;
            }

            match play_looping_source(player, &source, volume) {
                Ok(handle) => {
                    active_loops.loops.insert(loop_key, handle);
                }
                Err(err) => {
                    warn!(
                        "sound_event_system: failed to start loop '{}' from '{}': {}",
                        name,
                        source.label(),
                        err
                    );
                }
            }
        }
        ResolvedSoundCommand::StopLoop { name, loop_key } => {
            let Some(handle) = active_loops.loops.remove(&loop_key) else {
                debug!(
                    "sound_event_system: no active loop '{}' for sound '{}'",
                    loop_key, name
                );
                return;
            };

            if let Err(err) = player.stop(handle) {
                warn!(
                    "sound_event_system: failed to stop loop '{}' for sound '{}': {}",
                    loop_key, name, err
                );
            }
        }
    }
}

// ── System ───────────────────────────────────────────────────────────────────

/// Drain [`SoundEventQueue`] and dispatch resolved sounds through [`AudioPlayer`].
///
/// Missing [`SoundEventQueue`], [`SoundLibrary`], or [`AudioPlayer`] resources
/// are treated as no-ops so headless runs and tests do not need an audio device.
pub fn sound_event_system(world: &mut forge_ecs::World) {
    let Some(mut queue) = world.remove_resource::<SoundEventQueue>() else {
        return;
    };
    let events = queue.drain();
    world.insert_resource(queue);

    if events.is_empty() {
        return;
    }

    let Some(library) = world.resource::<SoundLibrary>() else {
        debug!("sound_event_system: SoundLibrary resource not present; dropping sound events");
        return;
    };
    let commands = resolve_sound_events(&events, library);

    if commands.is_empty() {
        return;
    }

    if !world.has_resource::<AudioPlayer>() {
        debug!("sound_event_system: AudioPlayer resource not present; dropping sound events");
        return;
    }

    let mut active_loops = world
        .remove_resource::<ActiveSoundLoops>()
        .unwrap_or_default();
    if let Some(player) = world.resource_mut::<AudioPlayer>() {
        for command in commands {
            run_sound_command(command, player, &mut active_loops);
        }
    }
    world.insert_resource(active_loops);
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_definition_serde_defaults() {
        let json = r#"{"clip":"sounds/jump.ogg"}"#;
        let sound: SoundDefinition = serde_json::from_str(json).expect("deserialize");

        assert_eq!(sound.clip, "sounds/jump.ogg");
        assert_eq!(sound.volume, 1.0);
        assert!(!sound.looping);
        assert!(sound.procedural.is_none());
    }

    #[test]
    fn procedural_sound_generates_valid_wav_bytes() {
        let bytes = ProceduralSound::sine(0.05, 440.0).to_wav_bytes();

        assert!(bytes.len() > 44);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
    }

    #[test]
    fn sound_definition_roundtrips_with_procedural_field() {
        let json = r#"{
            "clip": "",
            "volume": 0.7,
            "looping": false,
            "procedural": {
                "waveform": "sine",
                "duration_seconds": 0.2,
                "frequency": 220.0,
                "frequency_end": 440.0,
                "volume": 0.9,
                "envelope": {
                    "attack_seconds": 0.01,
                    "release_seconds": 0.02
                }
            }
        }"#;

        let sound: SoundDefinition = serde_json::from_str(json).expect("deserialize");
        assert!(sound.procedural.is_some());

        let serialized = serde_json::to_string(&sound).expect("serialize");
        let restored: SoundDefinition = serde_json::from_str(&serialized).expect("deserialize");

        assert_eq!(restored, sound);
    }

    #[test]
    fn clip_only_sound_definition_serializes_without_procedural_field() {
        let sound = SoundDefinition::one_shot("sounds/jump.ogg", 0.8);
        let value = serde_json::to_value(&sound).expect("serialize");

        assert_eq!(value["clip"], "sounds/jump.ogg");
        assert!((value["volume"].as_f64().expect("volume") - 0.8).abs() < 1e-6);
        assert_eq!(value["looping"], false);
        assert!(value.get("procedural").is_none());
    }

    #[test]
    fn sound_library_roundtrip() {
        let mut library = SoundLibrary::new();
        library
            .insert_one_shot("jump", "sounds/jump.ogg", 0.8)
            .insert_looping("music", "sounds/music.ogg", 0.35);

        let json = serde_json::to_string(&library).expect("serialize");
        let restored: SoundLibrary = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored, library);
        assert!(restored.contains("jump"));
        assert_eq!(restored.len(), 2);
    }

    #[test]
    fn sound_event_queue_helpers_preserve_order() {
        let mut queue = SoundEventQueue::new();
        queue
            .one_shot("jump")
            .looping("engine")
            .push(SoundEvent::stop_loop("engine").with_loop_key("ship_1"));

        let events = queue.drain();

        assert!(queue.is_empty());
        assert_eq!(events[0], SoundEvent::one_shot("jump"));
        assert_eq!(events[1], SoundEvent::looping("engine"));
        assert_eq!(
            events[2],
            SoundEvent::stop_loop("engine").with_loop_key("ship_1")
        );
    }

    #[test]
    fn resolve_sound_events_applies_defaults_and_overrides() {
        let mut library = SoundLibrary::new();
        library
            .insert_one_shot("jump", "sounds/jump.ogg", 0.8)
            .insert_looping("music", "sounds/music.ogg", 0.25);

        let events = vec![
            SoundEvent::play("jump"),
            SoundEvent::play("jump").with_volume(0.4).with_looping(true),
            SoundEvent::stop_loop("music"),
        ];
        let commands = resolve_sound_events(&events, &library);

        assert_eq!(
            commands,
            vec![
                ResolvedSoundCommand::OneShot {
                    name: "jump".to_string(),
                    source: ResolvedSoundSource::Clip("sounds/jump.ogg".to_string()),
                    volume: 0.8,
                },
                ResolvedSoundCommand::StartLoop {
                    name: "jump".to_string(),
                    source: ResolvedSoundSource::Clip("sounds/jump.ogg".to_string()),
                    volume: 0.4,
                    loop_key: "jump".to_string(),
                },
                ResolvedSoundCommand::StopLoop {
                    name: "music".to_string(),
                    loop_key: "music".to_string(),
                },
            ]
        );
    }

    #[test]
    fn resolve_sound_events_uses_procedural_when_clip_is_missing() {
        let mut library = SoundLibrary::new();
        let procedural = ProceduralSound {
            frequency_end: Some(880.0),
            ..ProceduralSound::sine(0.1, 440.0)
        };
        library.insert("laser", SoundDefinition::generated(procedural.clone(), 0.6));

        let commands = resolve_sound_events(&[SoundEvent::one_shot("laser")], &library);

        assert_eq!(
            commands,
            vec![ResolvedSoundCommand::OneShot {
                name: "laser".to_string(),
                source: ResolvedSoundSource::Procedural {
                    label: "generated:laser.wav".to_string(),
                    sound: procedural,
                },
                volume: 0.6,
            }]
        );
    }

    #[test]
    fn resolve_sound_events_skips_missing_names() {
        let events = vec![SoundEvent::play("missing")];
        let commands = resolve_sound_events(&events, &SoundLibrary::new());

        assert!(commands.is_empty());
    }

    #[test]
    fn sound_event_system_drains_without_audio_player() {
        let mut world = forge_ecs::World::new();
        let mut library = SoundLibrary::new();
        library.insert_one_shot("jump", "sounds/jump.ogg", 0.8);

        let mut queue = SoundEventQueue::new();
        queue.one_shot("jump");
        world.insert_resource(library);
        world.insert_resource(queue);

        sound_event_system(&mut world);

        let queue = world
            .resource::<SoundEventQueue>()
            .expect("queue resource remains present");
        assert!(queue.is_empty());
        assert!(!world.has_resource::<ActiveSoundLoops>());
    }

    #[test]
    fn sound_event_system_drains_generated_without_audio_player() {
        let mut world = forge_ecs::World::new();
        let mut library = SoundLibrary::new();
        library.insert(
            "laser",
            SoundDefinition::generated(ProceduralSound::sine(0.05, 660.0), 0.8),
        );

        let mut queue = SoundEventQueue::new();
        queue.one_shot("laser");
        world.insert_resource(library);
        world.insert_resource(queue);

        sound_event_system(&mut world);

        let queue = world
            .resource::<SoundEventQueue>()
            .expect("queue resource remains present");
        assert!(queue.is_empty());
        assert!(!world.has_resource::<ActiveSoundLoops>());
    }

    #[test]
    fn sound_event_system_drains_without_sound_library() {
        let mut world = forge_ecs::World::new();
        let mut queue = SoundEventQueue::new();
        queue.one_shot("jump");
        world.insert_resource(queue);

        sound_event_system(&mut world);

        let queue = world
            .resource::<SoundEventQueue>()
            .expect("queue resource remains present");
        assert!(queue.is_empty());
    }

    #[test]
    fn active_sound_loops_serde_roundtrip() {
        let mut loops = ActiveSoundLoops::new();
        loops.loops.insert("engine".to_string(), HandleId(7));

        let json = serde_json::to_string(&loops).expect("serialize");
        let restored: ActiveSoundLoops = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(restored, loops);
        assert_eq!(restored.get("engine"), Some(HandleId(7)));
    }
}
