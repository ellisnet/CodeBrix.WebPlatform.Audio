//! Loaded sounds: decoded once (Ogg/Vorbis by this crate, everything else by the browser, or a
//! finished block of the application's samples), registered under a name, played any number of
//! times at exact timeline times.

use codebrix_webplatform_types::timeline::SoundId;
use wasm_bindgen::JsCast;
use web_sys::{AudioBuffer, AudioContext, GainNode};

use super::engine::{scaled, target_of, AudioEngine, EngineEvent, Inner};
use crate::declick::FadeWindow;
use super::graph::{self, connect, EffectChain, Placement};
use super::js::{self, browser_error, performance_now};
use super::source::Source;
use crate::analysis::block::BlockAnalysis;
use crate::effects::{Effect, EffectParam, ParamChange};
use crate::error::AudioError;
use crate::format::{ogg_codec, sniff, ContainerFormat, OggCodec, Sniffed};
use crate::mixing::{CopyDecision, CopyLimit, Fade};
use crate::playback::{resolve_start, CopyTiming, SoundLoop, StartDecision};
use crate::raw::SampleBlock;
use crate::spatial::{SpatialOptions, Vec3};
use crate::timeline::Timeline;
use crate::vorbis::{DecoderState, VorbisStreamDecoder};

/// Which decoder made a loaded sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundSource {
    /// Ogg/Vorbis, decoded by this crate.
    OggVorbis,
    /// Decoded by the browser (FLAC, WAV, MP3, ...).
    Browser,
    /// The application's own samples.
    Samples,
}

/// What a loaded sound is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundInfo {
    /// The buffer's sample rate (a sound the browser decoded is at the audio context's rate).
    pub sample_rate: f32,
    /// Channels.
    pub channels: u32,
    /// Samples per channel.
    pub frames: u32,
    /// Seconds.
    pub duration: f64,
    /// The memory its samples hold, in bytes (4 per sample per channel), plus its analysis when
    /// that has been built.
    pub memory_bytes: usize,
    /// Which decoder made it.
    pub source: SoundSource,
}

/// How a sound plays unless a [`PlayOptions`] says otherwise; given when it is registered.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundOptions {
    /// The group it plays in (None: straight into the master).
    pub group: Option<String>,
    /// Its volume (1 = as recorded).
    pub volume: f32,
    /// Left-right pan, -1..1 (ignored for a positioned sound).
    pub pan: f32,
    /// Its loop.
    pub looping: SoundLoop,
    /// The limit on copies playing at once (None: no limit). The default when full: the oldest
    /// stops.
    pub copy_limit: Option<CopyLimit>,
    /// Positioned in space (with these settings) instead of panned left-right.
    pub spatial: Option<SpatialOptions>,
    /// An ordered chain of built-in effects on every copy.
    pub effects: Vec<Effect>,
    /// Analysis of its copies while they play (when it is not longer than
    /// [`super::EngineOptions::sound_analysis_limit`]). Default on.
    pub analysis: bool,
}

impl Default for SoundOptions {
    /// No group, volume 1, centred, no loop, no copy limit, not positioned, no effects, analysis
    /// on.
    fn default() -> Self {
        SoundOptions { group: None, volume: 1.0, pan: 0.0, looping: SoundLoop::Off, copy_limit: None, spatial: None, effects: Vec::new(), analysis: true }
    }
}

impl SoundOptions {
    /// The defaults in `group`.
    pub fn in_group(group: &str) -> SoundOptions {
        SoundOptions { group: Some(group.to_string()), ..SoundOptions::default() }
    }
}

/// What one play changes from the sound's [`SoundOptions`] (every field None: the defaults).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayOptions {
    /// The volume of this copy.
    pub volume: Option<f32>,
    /// Left-right pan of this copy.
    pub pan: Option<f32>,
    /// Where this copy is (for a positioned sound; a sound registered without
    /// [`SoundOptions::spatial`] is positioned with the default settings when this is given).
    pub position: Option<Vec3>,
    /// The group of this copy.
    pub group: Option<String>,
    /// The loop of this copy.
    pub looping: Option<SoundLoop>,
    /// Seconds into the sound to start from.
    pub offset: Option<f64>,
    /// The longest this copy plays, in seconds.
    pub play_for: Option<f64>,
    /// A fade in over this many seconds.
    pub fade_in: Option<f64>,
    /// The effects of this copy instead of the sound's.
    pub effects: Option<Vec<Effect>>,
}

pub(super) struct LoadedSound {
    pub(super) buffer: AudioBuffer,
    pub(super) info: SoundInfo,
    pub(super) options: SoundOptions,
    pub(super) block: Option<BlockAnalysis>,
    pub(super) block_refused: bool,
}

/// A play asked for while sound cannot be scheduled yet (before audio starts, or while stopped).
pub(super) struct PendingPlay {
    id: u64,
    name: String,
    pub(super) at: f64,
    options: PlayOptions,
    before_audio: bool,
}

impl PendingPlay {
    pub(super) fn id(&self) -> u64 {
        self.id
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn group(&self) -> Option<String> {
        self.options.group.clone()
    }

    pub(super) fn volume(&self) -> Option<f32> {
        self.options.volume
    }
}

/// One playing copy.
pub(super) struct Copy {
    pub(super) name: String,
    pub(super) group: Option<String>,
    pub(super) volume: f32,
    pub(super) timing: CopyTiming,
    source: Option<Source>,
    gain: GainNode,
    placement: Placement,
    chain: Option<EffectChain>,
    /// How long its effects go on sounding after it has ended (an echo, a reverb), in seconds.
    tail: f64,
}

impl Copy {
    pub(super) fn source_follow(&mut self, context: &AudioContext, timeline: &Timeline) -> Result<(), AudioError> {
        match self.source.as_mut() {
            Some(source) => source.follow(context, timeline),
            None => Ok(()),
        }
    }

    /// Starts the copy again from where it is at timeline time `at` (its position by its timing),
    /// on the timeline's current mapping. False when it is over by then (or cannot be scheduled).
    pub(super) fn restart_at(&mut self, context: &AudioContext, timeline: &Timeline, at: f64) -> Result<bool, AudioError> {
        let (Some(position), Some(old)) = (self.timing.position_at(at), self.source.as_ref()) else {
            return Ok(false);
        };
        let fresh = old.restart(context, timeline, at, position)?;
        old.discard();
        self.source = fresh;
        Ok(self.source.is_some())
    }

    /// True while the copy has been scheduled but is not heard yet.
    pub(super) fn waits_to_start(&self, context: &AudioContext) -> bool {
        self.source.as_ref().is_some_and(|source| !source.has_begun(context))
    }

    pub(super) fn tick_chain(&mut self, now: f64, seconds: f64, clock: f64) {
        if let Some(chain) = self.chain.as_mut() {
            chain.tick(now, seconds, clock);
        }
    }

    fn disconnect(&self) {
        if let Some(source) = &self.source {
            source.discard();
        }
        if let Some(chain) = &self.chain {
            chain.disconnect();
        }
        let _ = self.gain.disconnect();
        self.placement.disconnect();
    }
}

async fn decode_ogg(context: &AudioContext, bytes: &[u8], slice_ms: f64) -> Result<AudioBuffer, AudioError> {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(bytes);
    decoder.end_of_bytes();
    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut rate = 0;
    loop {
        let deadline = performance_now() + slice_ms.max(1.0);
        let decoded = decoder.decode_while(usize::MAX, &mut || performance_now() < deadline)?;
        if let Some(piece) = decoded.piece {
            rate = piece.sample_rate;
            if channels.is_empty() {
                channels = vec![Vec::new(); piece.channel_count()];
            }
            for (all, more) in channels.iter_mut().zip(piece.channels) {
                all.extend(more);
            }
        }
        if decoded.state != DecoderState::Ready {
            break;
        }
        js::yield_now().await;
    }
    if channels.is_empty() || rate == 0 {
        return Err(AudioError::Empty);
    }
    graph::buffer_from(context, rate, &channels)
}

async fn decode_in_browser(context: &AudioContext, bytes: &[u8]) -> Result<AudioBuffer, AudioError> {
    let array = js_sys::Uint8Array::from(bytes);
    let promise = context.decode_audio_data(&array.buffer()).map_err(|e| AudioError::BrowserCouldNotDecode(js::describe(&e)))?;
    let value = js::wait(promise).await.map_err(|e| AudioError::BrowserCouldNotDecode(js::describe(&e)))?;
    value.dyn_into::<AudioBuffer>().map_err(|_| AudioError::BrowserCouldNotDecode("the browser returned no audio".to_string()))
}

impl AudioEngine {
    /// Loads a sound file and registers it under `name` (replacing a sound of that name). The
    /// format is told from the first bytes: Ogg/Vorbis is ALWAYS decoded by this crate, in thin
    /// slices that let the page run between them; everything else (FLAC - recommended for
    /// effects: lossless, exact length -, WAV, MP3, ...) by the browser's own decoder. A sound
    /// stays loaded until [`release_sound`](Self::release_sound).
    ///
    /// ```no_run
    /// # async fn example(engine: codebrix_audio::browser::AudioEngine, bytes: Vec<u8>) -> Result<(), codebrix_audio::AudioError> {
    /// use codebrix_audio::browser::SoundOptions;
    ///
    /// let info = engine.load_sound("hit", &bytes, SoundOptions::in_group("effects")).await?;
    /// assert!(info.duration > 0.0);
    /// engine.play("hit", engine.now())?;
    /// # Ok(()) }
    /// ```
    pub async fn load_sound(&self, name: &str, bytes: &[u8], options: SoundOptions) -> Result<SoundInfo, AudioError> {
        if bytes.is_empty() {
            return Err(AudioError::Empty);
        }
        let (context, slice_ms) = {
            let i = self.inner.borrow();
            (i.context.clone(), i.options.load_slice_ms)
        };
        let (buffer, source) = match sniff(bytes) {
            Sniffed::Format(ContainerFormat::Ogg) => match ogg_codec(bytes) {
                OggCodec::Vorbis => (decode_ogg(&context, bytes, slice_ms).await?, SoundSource::OggVorbis),
                OggCodec::Opus => return Err(AudioError::UnsupportedOgg("Opus")),
                OggCodec::Flac => return Err(AudioError::UnsupportedOgg("FLAC (use a plain .flac file instead)")),
                OggCodec::Unknown => return Err(AudioError::UnsupportedOgg("an unknown codec")),
                OggCodec::NeedMoreBytes => return Err(AudioError::Decode(crate::vorbis::DecodeError::NotOgg)),
            },
            _ => (decode_in_browser(&context, bytes).await?, SoundSource::Browser),
        };
        Ok(self.inner.borrow_mut().register(name, buffer, source, options))
    }

    /// Registers a finished block of the application's own samples as a sound under `name`.
    pub fn add_samples(&self, name: &str, block: SampleBlock, options: SoundOptions) -> Result<SoundInfo, AudioError> {
        let mut i = self.inner.borrow_mut();
        let buffer = graph::buffer_from(&i.context, block.sample_rate(), block.channels())?;
        Ok(i.register(name, buffer, SoundSource::Samples, options))
    }

    /// Releases a loaded sound (its copies stop now, with the short de-click fade:
    /// [`EngineOptions::declick`](super::EngineOptions::declick)); true when there was one.
    pub fn release_sound(&self, name: &str) -> bool {
        let mut i = self.inner.borrow_mut();
        i.release(name)
    }

    /// What a loaded sound is; None when no sound has that name.
    pub fn sound_info(&self, name: &str) -> Option<SoundInfo> {
        let i = self.inner.borrow();
        let sound = i.sounds.get(name)?;
        let mut info = sound.info;
        info.memory_bytes += sound.block.as_ref().map_or(0, BlockAnalysis::memory_bytes);
        Some(info)
    }

    /// The names of the loaded sounds.
    pub fn sound_names(&self) -> Vec<String> {
        self.inner.borrow().sounds.keys().cloned().collect()
    }

    /// The memory all loaded sounds hold, in bytes (samples, and analysis built so far).
    pub fn sound_memory(&self) -> usize {
        let i = self.inner.borrow();
        i.memory.total_bytes() + i.sounds.values().filter_map(|s| s.block.as_ref()).map(BlockAnalysis::memory_bytes).sum::<usize>()
    }

    /// Changes a registered sound's defaults (for copies started from now on).
    pub fn set_sound_options(&self, name: &str, options: SoundOptions) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let sound = i.sounds.get_mut(name).ok_or_else(|| AudioError::UnknownSound(name.to_string()))?;
        sound.options = options;
        Ok(())
    }

    /// Plays the sound registered under `name` at timeline time `at` (a time already past means
    /// now) with its defaults. Asked for before audio has started, it plays when audio starts
    /// (a one-off that is late by then is dropped by default; see
    /// [`crate::playback::LateStartPolicy`]).
    pub fn play(&self, name: &str, at: f64) -> Result<SoundId, AudioError> {
        self.play_with(name, at, PlayOptions::default())
    }

    /// As [`play`](Self::play), with this copy's own settings. Fails with
    /// [`AudioError::UnknownSound`], or [`AudioError::CopyLimitReached`] when the sound's copy
    /// limit ignores new copies and is full.
    pub fn play_with(&self, name: &str, at: f64, options: PlayOptions) -> Result<SoundId, AudioError> {
        let mut i = self.inner.borrow_mut();
        if !i.sounds.contains_key(name) {
            return Err(AudioError::UnknownSound(name.to_string()));
        }
        let id = i.next_sound_id;
        i.next_sound_id += 1;
        if !i.can_schedule() {
            let before_audio = !i.timeline.audio_started();
            i.pending.push(PendingPlay { id, name: name.to_string(), at, options, before_audio });
            return Ok(SoundId(id));
        }
        i.start_copy(id, name, at, options, false)?;
        Ok(SoundId(id))
    }

    /// Stops a playing copy at timeline time `at` (now when past).
    pub fn stop(&self, sound: SoundId, at: f64) {
        self.inner.borrow_mut().stop_copy(sound.0, at, None);
    }

    /// Fades a copy out over `duration` seconds from `at`, then stops it.
    pub fn stop_with_fade(&self, sound: SoundId, at: f64, duration: f64) {
        self.inner.borrow_mut().stop_copy(sound.0, at, Some(duration.max(0.0)));
    }

    /// True while a copy plays (or waits to start).
    pub fn is_playing(&self, sound: SoundId) -> bool {
        let i = self.inner.borrow();
        i.copies.contains_key(&sound.0) || i.pending.iter().any(|p| p.id == sound.0)
    }

    /// Changes a copy's volume: `change` at timeline time `at`.
    pub fn set_sound_volume(&self, sound: SoundId, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let copy = i.copies.get_mut(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let from = copy.volume;
        copy.volume = target_of(change).max(0.0);
        let param = copy.gain.gain();
        let change = scaled(change, copy.volume);
        i.apply(&param, change, from, at)
    }

    /// Runs a [`Fade`] on a copy's volume (two of them, from [`crate::mixing::cross_fade`], make
    /// a cross-fade between two copies).
    pub fn fade_sound(&self, sound: SoundId, fade: Fade) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let copy = i.copies.get_mut(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        copy.volume = fade.to.max(0.0);
        let param = copy.gain.gain();
        i.apply_fade(&param, &fade)
    }

    /// Changes a copy's left-right pan (-1..1): `change` at `at`. Not for a positioned copy.
    pub fn set_sound_pan(&self, sound: SoundId, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let copy = i.copies.get(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let Placement::Stereo(panner) = &copy.placement else {
            return Err(AudioError::InvalidValue("a positioned sound is moved with set_sound_position, not panned".to_string()));
        };
        let param = panner.pan();
        let from = param.value();
        let change = match change {
            ParamChange::Set(v) => ParamChange::Set(crate::mixing::clamp_pan(v)),
            ParamChange::Ramp { to, duration } => ParamChange::Ramp { to: crate::mixing::clamp_pan(to), duration },
        };
        i.apply(&param, change, from, at)
    }

    /// Moves a positioned copy (metres; see [`crate::spatial`] for the axes). It GLIDES from
    /// where it is to the new position over
    /// [`EngineOptions::glide`](super::EngineOptions::glide) (one frame by
    /// default), so a source moved every frame moves smoothly instead of in steps (where the
    /// browser lacks the panner's position parameters it is placed at once). Call it each frame
    /// for a moving source.
    pub fn set_sound_position(&self, sound: SoundId, position: Vec3) -> Result<(), AudioError> {
        let i = self.inner.borrow();
        let copy = i.copies.get(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let Placement::Spatial(panner) = &copy.placement else {
            return Err(AudioError::InvalidValue("the sound was not started positioned (give it a position or spatial settings)".to_string()));
        };
        let p = crate::spatial::checked_position(position);
        graph::glide_panner(panner, p, i.cut_start(), i.options.glide.max(0.0));
        Ok(())
    }

    /// Changes a parameter of effect `index` of a copy's chain: `change` at `at` (a
    /// distortion's amount, [`EffectParam::Amount`], at once).
    pub fn set_sound_effect_param(&self, sound: SoundId, index: usize, param: EffectParam, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let now = i.cut_start();
        let copy = i.copies.get_mut(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let chain = copy.chain.as_mut().ok_or_else(|| AudioError::UnknownName(format!("effects of sound {}", sound.0)))?;
        if let Some(done) = chain.amount_change(index, param, change, now) {
            return done;
        }
        let (audio_param, change, from) = chain.prepare_param(index, param, change)?;
        i.apply(&audio_param, change, from, at)
    }

    /// GLIDES parameter `param` of effect `index` of a copy's chain to `to`: from wherever it is,
    /// in a straight line over [`EngineOptions::glide`](super::EngineOptions::glide) (one frame by
    /// default) - for a value changed every frame. A distortion's amount
    /// ([`EffectParam::Amount`]) cross-fades from the old curve to the new one.
    pub fn glide_sound_effect_param(&self, sound: SoundId, index: usize, param: EffectParam, to: f32) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let (now, seconds, clock) = (i.cut_start(), i.options.glide.max(0.0), i.context.current_time());
        let copy = i.copies.get_mut(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let chain = copy.chain.as_mut().ok_or_else(|| AudioError::UnknownName(format!("effects of sound {}", sound.0)))?;
        let glided = chain.glide_param(index, param, to, now, seconds, clock)?;
        i.forget_automation(glided);
        Ok(())
    }

    /// Changes a distortion's amount in a copy's chain, at once (the same as
    /// [`set_sound_effect_param`](Self::set_sound_effect_param) with [`EffectParam::Amount`]; to
    /// change it every frame, [`glide_sound_effect_param`](Self::glide_sound_effect_param)).
    pub fn set_sound_distortion(&self, sound: SoundId, index: usize, amount: f32) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let now = i.cut_start();
        let copy = i.copies.get_mut(&sound.0).ok_or_else(|| AudioError::UnknownName(format!("sound {}", sound.0)))?;
        let chain = copy.chain.as_mut().ok_or_else(|| AudioError::UnknownName(format!("effects of sound {}", sound.0)))?;
        chain.set_distortion_amount(index, amount, now)
    }
}

impl Inner {
    fn register(&mut self, name: &str, buffer: AudioBuffer, source: SoundSource, options: SoundOptions) -> SoundInfo {
        self.release(name);
        let info = SoundInfo {
            sample_rate: buffer.sample_rate(),
            channels: buffer.number_of_channels(),
            frames: buffer.length(),
            duration: buffer.duration(),
            memory_bytes: buffer.length() as usize * buffer.number_of_channels() as usize * std::mem::size_of::<f32>(),
            source,
        };
        self.memory.loaded(name, info.memory_bytes);
        self.sounds.insert(name.to_string(), LoadedSound { buffer, info, options, block: None, block_refused: false });
        info
    }

    fn release(&mut self, name: &str) -> bool {
        let ids: Vec<u64> = self.copies.iter().filter(|(_, c)| c.name == name).map(|(id, _)| *id).collect();
        for id in ids {
            self.cut_copy(id);
        }
        self.pending.retain(|p| p.name != name);
        self.memory.released(name);
        self.sounds.remove(name).is_some()
    }

    pub(super) fn discard_copy(&mut self, id: u64) {
        if let Some(copy) = self.copies.remove(&id) {
            copy.disconnect();
            self.copy_tracker.finished(id);
        }
    }

    /// Cuts a copy NOW (a release, a timeline seek, stop-all): one that sounds - or begins
    /// within the fade - fades out over the de-click time from the first moment that can be
    /// scheduled, its source stops at the fade's end, and its nodes are let go after it; one that
    /// is not heard (it waits for a later start, or the audio is not running) goes at once. It is
    /// gone from the engine's copies at once either way.
    pub(super) fn cut_copy(&mut self, id: u64) {
        let Some(copy) = self.copies.remove(&id) else {
            return;
        };
        self.copy_tracker.finished(id);
        let declick = self.options.declick.max(0.0);
        let window = FadeWindow::from(self.cut_start(), declick);
        let running = super::js::context_state(&self.context) == "running";
        let sounding = copy.source.as_ref().is_some_and(|s| s.audio_start() < window.end);
        if !running || !sounding || declick == 0.0 {
            copy.disconnect();
            return;
        }
        let gain = copy.gain.gain();
        // The level it has at the fade's start: its volume, or where a change still under way has
        // brought it (the fade is set to start from it explicitly).
        let level = self.level_at(&gain, self.output_time() + self.options.schedule_lead.max(0.0), copy.volume);
        // Its kept volume changes must not bring it back up when the timeline's mapping changes.
        self.automations.retain(|(param, _)| param != &gain);
        graph::fade_out(&gain, &window, level);
        if let Some(source) = &copy.source {
            source.stop_on_audio_clock(window.end);
        }
        self.retire(window.end, Box::new(move || copy.disconnect()));
    }

    pub(super) fn start_copy(&mut self, id: u64, name: &str, at: f64, options: PlayOptions, before_audio: bool) -> Result<(), AudioError> {
        let sound = self.sounds.get(name).ok_or_else(|| AudioError::UnknownSound(name.to_string()))?;
        let defaults = sound.options.clone();
        let buffer = sound.buffer.clone();
        let duration = sound.info.duration;
        let looping = options.looping.unwrap_or(defaults.looping).checked(duration);
        let now = self.output_time();
        let start = match resolve_start(at, now, self.options.schedule_lead, looping.loops(), before_audio, self.options.late_starts) {
            StartDecision::At(start) => start,
            StartDecision::Drop => {
                self.events.push(EngineEvent::SoundDropped { name: name.to_string() });
                return Ok(());
            }
        };
        let timing = CopyTiming::new(start, options.offset.unwrap_or(0.0), duration, looping, options.play_for);
        match self.copy_tracker.request(name, id, start, timing.ends_at(), defaults.copy_limit) {
            CopyDecision::Ignore => return Err(AudioError::CopyLimitReached(name.to_string())),
            CopyDecision::StartAndStop(old) => {
                for old_id in old {
                    self.stop_copy(old_id, start, None);
                }
            }
            CopyDecision::Start => {}
        }
        let group = options.group.clone().or(defaults.group.clone());
        let destination = self.destination_for(group.as_deref())?;
        let volume = options.volume.unwrap_or(defaults.volume).max(0.0);
        let gain = graph::gain(&self.context, if options.fade_in.is_some() { 0.0 } else { volume })?;
        let placement = match (options.position, defaults.spatial) {
            (Some(position), spatial) => graph::spatial(&self.context, &spatial.unwrap_or_default(), position)?,
            (None, Some(spatial)) => graph::spatial(&self.context, &spatial, [0.0; 3])?,
            (None, None) => graph::stereo(&self.context, options.pan.unwrap_or(defaults.pan))?,
        };
        let effects = options.effects.clone().unwrap_or(defaults.effects.clone());
        let chain = if effects.is_empty() { None } else { Some(self.build_chain(&effects)?) };
        let tail = crate::effects::effects_tail(&effects, &|name| self.sounds.get(name).map(|s| s.info.duration));
        let head = match &chain {
            Some(c) => {
                connect(c.output(), &gain)?;
                c.input().clone()
            }
            None => gain.clone().into(),
        };
        connect(&gain, placement.node())?;
        connect(placement.node(), &destination)?;
        let source = Source::start(&self.context, &self.timeline, &buffer, &head, start, timing.offset, looping, timing.ends_at().filter(|_| timing.play_for.is_some()))?;
        if let Some(fade) = options.fade_in {
            self.apply(&gain.gain(), ParamChange::Ramp { to: volume, duration: fade }, 0.0, start)?;
        }
        self.copies.insert(id, Copy { name: name.to_string(), group, volume, timing, source, gain, placement, chain, tail });
        Ok(())
    }

    pub(super) fn stop_copy(&mut self, id: u64, at: f64, fade: Option<f64>) {
        if let Some(index) = self.pending.iter().position(|p| p.id == id) {
            self.pending.remove(index);
            return;
        }
        let lead = self.options.schedule_lead;
        let now = self.output_time();
        let at = if at.is_finite() { at.max(now + lead) } else { now + lead };
        let declick = self.options.declick;
        let Some(copy) = self.copies.get(&id) else {
            return;
        };
        let (param, volume) = (copy.gain.gain(), copy.volume);
        let length = fade.unwrap_or(declick);
        let _ = self.apply(&param, ParamChange::Ramp { to: 0.0, duration: length }, volume, at);
        let Some(copy) = self.copies.get_mut(&id) else {
            return;
        };
        let end = at + length;
        copy.timing.play_for = Some((end - copy.timing.start_time).max(0.0));
        if let Some(source) = copy.source.as_mut() {
            source.stop(&self.timeline, end);
        }
    }

    pub(super) fn on_audio_started(&mut self) {
        let now = self.now();
        let play_time = self.output_time();
        let from = play_time.max(now);
        for entry in self.streams.values_mut() {
            entry.audio_started(from, play_time);
        }
    }

    /// Starts the plays asked for while nothing could be scheduled, once something can.
    pub(super) fn start_pending(&mut self) {
        if !self.can_schedule() || self.pending.is_empty() {
            return;
        }
        for play in std::mem::take(&mut self.pending) {
            match self.start_copy(play.id, &play.name, play.at, play.options, play.before_audio) {
                Ok(()) | Err(AudioError::CopyLimitReached(_)) => {}
                Err(error) => self.events.push(EngineEvent::Problem(error.to_string())),
            }
        }
    }

    /// Lets go of copies that have finished, and keeps the others in step with the timeline.
    pub(super) fn update_copies(&mut self) {
        let now = self.now();
        let margin = self.options.cleanup_margin.max(0.0);
        let finished: Vec<u64> = self
            .copies
            .iter()
            .filter(|(_, c)| c.source.is_none() || c.timing.ends_at().is_some_and(|end| now > end + margin + c.tail))
            .map(|(id, _)| *id)
            .collect();
        for id in finished {
            self.discard_copy(id);
        }
        if self.epoch != self.followed_epoch() {
            self.follow_timeline();
            self.mark_followed();
        }
    }

    /// Builds the analysis of loaded sounds that have been asked for, within the frame's budget.
    pub(super) fn build_analysis(&mut self, deadline: f64) {
        for sound in self.sounds.values_mut() {
            if let Some(block) = sound.block.as_mut() {
                while !block.is_built() && performance_now() < deadline {
                    block.build(16_384);
                }
            }
        }
    }

    /// The parts of "everything heard" (or of `source`) that come from loaded sounds: the
    /// analysis of each copy playing at `at`, with the gain it is heard at.
    pub(super) fn sound_parts(&mut self, at: f64, source: Option<&str>, waveform: usize, bands: usize) -> Vec<(crate::analysis::Analysis, f32)> {
        let limit = self.options.sound_analysis_limit;
        let template = self.options.analyzer;
        let mut wanted: Vec<(String, f64, f32)> = Vec::new();
        for copy in self.copies.values() {
            let matches = match source {
                None => true,
                Some(name) => copy.name == name || copy.group.as_deref() == Some(name),
            };
            if !matches {
                continue;
            }
            if let Some(position) = copy.timing.position_at(at) {
                let gain = if source == Some(copy.name.as_str()) { 1.0 } else { self.mix.gain(copy.group.as_deref(), copy.volume) };
                wanted.push((copy.name.clone(), position, gain));
            }
        }
        let mut parts = Vec::new();
        for (name, position, gain) in wanted {
            let Some(sound) = self.sounds.get_mut(&name) else {
                continue;
            };
            if sound.block.is_none() && !sound.block_refused {
                if !sound.options.analysis || sound.info.duration > limit {
                    sound.block_refused = true;
                } else {
                    let channels: Vec<Vec<f32>> = (0..sound.info.channels).filter_map(|c| sound.buffer.get_channel_data(c).ok()).collect();
                    let mut options = template;
                    options.sample_rate = sound.info.sample_rate as u32;
                    sound.block = BlockAnalysis::new(options, &channels);
                    sound.block_refused = sound.block.is_none();
                }
            }
            let rate = sound.info.sample_rate as f64;
            if let Some(block) = sound.block.as_mut() {
                if let Some(analysis) = block.analyse((position * rate) as u64, waveform, bands) {
                    parts.push((analysis.retimed(at), gain));
                }
            }
        }
        parts
    }
}

impl From<wasm_bindgen::JsValue> for AudioError {
    fn from(value: wasm_bindgen::JsValue) -> Self {
        browser_error(value)
    }
}
