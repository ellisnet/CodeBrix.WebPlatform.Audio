//! Loaded sounds: decoded once (Ogg/Vorbis by this crate, everything else by the browser, or a
//! finished block of the application's samples), registered under a name, played any number of
//! times at exact timeline times.

use codebrix_webplatform_types::attach::attached;
use codebrix_webplatform_types::timeline::SoundId;
use wasm_bindgen::JsCast;
use web_sys::{AudioBuffer, AudioContext, AudioNode, GainNode};

use super::engine::{scaled, target_of, AudioEngine, EngineEvent, Inner};
use crate::declick::FadeWindow;
use super::graph::{self, connect, EffectChain, Placement};
use super::js::{self, browser_error, performance_now, IN_A_BROWSER};
use super::source::Source;
use crate::analysis::block::BlockAnalysis;
use crate::effects::{Effect, EffectParam, ParamChange};
use crate::error::AudioError;
use crate::format::{ogg_codec, sniff, ContainerFormat, OggCodec, Sniffed};
use crate::mixing::{CopyDecision, CopyLimit, Fade};
use crate::playback::{resolve_start, CopyTiming, PausedCopy, SoundLoop, StartDecision};
use crate::raw::SampleBlock;
use crate::spatial::{SpatialOptions, Vec3};
use crate::speed::{checked_speed, CopyRun};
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
    /// How fast it plays (1 = as recorded, 2 = twice as fast and an octave higher: pitch follows
    /// speed), on top of the timeline's rate; kept to
    /// [`MIN_SPEED`](crate::speed::MIN_SPEED) .. [`MAX_SPEED`](crate::speed::MAX_SPEED).
    pub speed: f64,
    /// Analysis of its copies while they play (when it is not longer than
    /// [`super::EngineOptions::sound_analysis_limit`]). Default on.
    pub analysis: bool,
}

impl Default for SoundOptions {
    /// No group, volume 1, centred, no loop, no copy limit, not positioned, no effects, speed
    /// 1, analysis on.
    fn default() -> Self {
        SoundOptions { group: None, volume: 1.0, pan: 0.0, looping: SoundLoop::Off, copy_limit: None, spatial: None, effects: Vec::new(), speed: 1.0, analysis: true }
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
    /// The settings this copy is positioned with instead of the sound's own
    /// [`SoundOptions::spatial`] (a sound registered without any is positioned with these).
    pub spatial: Option<SpatialOptions>,
    /// The group of this copy.
    pub group: Option<String>,
    /// The loop of this copy.
    pub looping: Option<SoundLoop>,
    /// Seconds into the sound to start from.
    pub offset: Option<f64>,
    /// The longest this copy plays, in seconds of the timeline.
    pub play_for: Option<f64>,
    /// A fade in over this many seconds.
    pub fade_in: Option<f64>,
    /// The effects of this copy instead of the sound's.
    pub effects: Option<Vec<Effect>>,
    /// The speed of this copy ([`SoundOptions::speed`]; changed while it plays with
    /// [`AudioEngine::set_sound_speed`]).
    pub speed: Option<f64>,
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
    /// Its timing and its speed.
    pub(super) run: CopyRun,
    source: Option<Source>,
    gain: GainNode,
    placement: Placement,
    chain: Option<EffectChain>,
    /// How long its effects go on sounding after it has ended (an echo, a reverb), in seconds.
    tail: f64,
    /// Paused ([`AudioEngine::pause_sound`]): where it stands, and a resume waiting for the
    /// timeline to run again.
    pub(super) paused: Option<CopyPause>,
}

/// A paused copy's state.
pub(super) struct CopyPause {
    pub(super) paused: PausedCopy,
    /// A resume asked for while nothing could be scheduled (the timeline standing still).
    resume_at: Option<f64>,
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
        let (Some(position), Some(old)) = (self.run.position_at(at), self.source.as_ref()) else {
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

/// Waits until a file may be decoded. On a page that arrived already drawn that is once the
/// application is attached to it: a sound that is ready before would show on the page ("loading"
/// gone, a button enabled), which would then be another page than the one that arrived. On every
/// other page the wait is over at once; outside a browser it never ends.
pub(super) async fn may_decode(in_a_browser: bool) {
    attached().await;
    if !in_a_browser {
        std::future::pending::<()>().await;
    }
}

async fn decode_ogg(context: &AudioContext, bytes: &[u8], slice_ms: f64) -> Result<AudioBuffer, AudioError> {
    may_decode(IN_A_BROWSER).await;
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
    may_decode(IN_A_BROWSER).await;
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
    /// On a page that arrived already drawn the decoding starts once the application is attached to
    /// it, and outside a browser it never does: a page that is drawn there keeps showing what it
    /// shows while a sound is being loaded, and a browser shows the same until the attach.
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
        if !IN_A_BROWSER {
            return Ok(i.register_unheard(name, buffer, &block, options));
        }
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

    /// WHERE A COPY IS, in seconds of the sound, for the time being heard now ([`now`](Self::now)) -
    /// the loaded sounds' counterpart of `OggStream::position`. It counts from the copy's REAL
    /// start: the time it was scheduled at (a start asked for "now", or for a time already past,
    /// is the first moment that can still be scheduled, the schedule lead later), not the time
    /// asked for. Loops are taken round (the whole sound or a section), a pause stands it still
    /// and a resume goes on from there, a rate other than 1 moves it at that rate (the timeline's
    /// seconds are the sound's), and a stop - with its fade - ends it where the copy goes silent
    /// ([`CopyTiming::position_or_start_at`]).
    ///
    /// Before its start - scheduled for a later time, still within the schedule lead, or asked
    /// for before audio started or while the timeline stands still (it starts when sound can be
    /// scheduled) - it is where the copy will start: its offset. `None` once the copy has ENDED
    /// (played to its end, stopped, released, cut by a timeline seek or by stop-all, stopped by
    /// the copy limit, dropped as a late start), and for an id the engine never gave out or a
    /// start the copy limit refused. [`is_playing`](Self::is_playing) can still be true for a
    /// short while after the position is None: the copy's nodes are let go a little after its
    /// end ([`EngineOptions::cleanup_margin`](super::EngineOptions::cleanup_margin), and an echo
    /// or reverb tail).
    ///
    /// ```no_run
    /// # fn example(engine: codebrix_audio::browser::AudioEngine) -> Result<(), codebrix_audio::AudioError> {
    /// let id = engine.play("music-box", engine.now())?;
    /// // Every frame: where the copy is, e.g. to draw a play head.
    /// if let Some(seconds) = engine.sound_position(id) {
    ///     let _ = seconds;
    /// }
    /// # Ok(()) }
    /// ```
    pub fn sound_position(&self, sound: SoundId) -> Option<f64> {
        let i = self.inner.borrow();
        if let Some(copy) = i.copies.get(&sound.0) {
            let now = i.now();
            return match &copy.paused {
                // Paused: it stands where it was paused (from the pause's time on).
                Some(pause) if now >= pause.paused.at => Some(pause.paused.position),
                _ => copy.run.position_or_start_at(now),
            };
        }
        let play = i.pending.iter().find(|p| p.id == sound.0)?;
        let loaded = i.sounds.get(&play.name)?;
        let duration = loaded.info.duration;
        let looping = play.options.looping.unwrap_or(loaded.options.looping).checked(duration);
        CopyTiming::new(0.0, play.options.offset.unwrap_or(0.0), duration, looping, play.options.play_for).first_position()
    }

    /// A copy's timing AS SCHEDULED ([`CopyTiming`]): the timeline time its first sample is heard
    /// (the real start - see [`sound_position`](Self::sound_position)), its offset, the sound's
    /// length, its loop and how long it plays (a stop sets that to where the stop's fade ends).
    /// With it the application can ask where the copy is at any timeline time
    /// ([`CopyTiming::position_or_start_at`], for instance at
    /// [`time_at_frame`](Self::time_at_frame) of a frame). `None` for a play not scheduled yet
    /// (asked for before audio started, or while the timeline stands still: it has no start time
    /// until then), for a copy that has been let go, and for an id the engine never gave out.
    ///
    /// While the copy is PAUSED ([`pause_sound`](Self::pause_sound)) this is its timing up to the
    /// pause (it ends there); once resumed, the timing it goes on with.
    ///
    /// Of a copy whose SPEED was changed ([`set_sound_speed`](Self::set_sound_speed)) this is its
    /// timing from now on: `start_time` is now, `offset` where it is now and `speed` its speed now,
    /// so that it tells the position for as long as the speed stays. Ask again after each change.
    pub fn sound_timing(&self, sound: SoundId) -> Option<CopyTiming> {
        let i = self.inner.borrow();
        i.copies.get(&sound.0).map(|copy| copy.run.timing_at(i.now()))
    }

    /// PAUSES ONE COPY at timeline time `at` (the first moment that can be scheduled when that is
    /// past): it fades out over the de-click time from `at` and stands there - its
    /// [`sound_position`](Self::sound_position) stays where it was at `at` - until
    /// [`resume_sound`](Self::resume_sound), which goes on from that very position (its loop and
    /// what is left of its play time kept). [`is_playing`](Self::is_playing) stays true while it is
    /// paused (the copy is held: a stop, the release of its sound, stop-all and the copy limit
    /// end it as any copy); [`playing`](Self::playing) lists it as
    /// [`PlayingState::Scheduled`](super::PlayingState::Scheduled) (it sounds again when
    /// resumed). A paused copy stands OUTSIDE the timeline: the engine's pause, a rate change and
    /// a timeline seek leave it as it is. True when paused; false for an id that plays nothing
    /// (never given out, ended, a play not started yet - before audio started, or while the
    /// timeline stands still -, or a start the copy limit refused) and for a copy paused already
    /// or that ends by `at`.
    pub fn pause_sound(&self, sound: SoundId, at: f64) -> bool {
        self.inner.borrow_mut().pause_copy(sound.0, at)
    }

    /// RESUMES A PAUSED COPY at timeline time `at` (the first moment that can be scheduled when
    /// that is past, and not before its pause's fade is over): the position it stood at is heard
    /// at `at`, faded in over the de-click time, and it plays on from there (round its loop, for
    /// what is left of its play time). Asked for while the timeline stands still (the engine
    /// paused), it resumes when the timeline runs again. False when the copy is not paused.
    pub fn resume_sound(&self, sound: SoundId, at: f64) -> bool {
        self.inner.borrow_mut().resume_copy(sound.0, at)
    }

    /// True while a copy is paused ([`pause_sound`](Self::pause_sound)).
    pub fn is_sound_paused(&self, sound: SoundId) -> bool {
        self.inner.borrow().copies.get(&sound.0).is_some_and(|copy| copy.paused.is_some())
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

    /// CHANGES A COPY'S SPEED (1 = as recorded, 2 = twice as fast and an octave higher: pitch follows
    /// speed) at timeline time `at` (the first moment that can be scheduled when that is past): at
    /// once ([`ParamChange::Set`]) or in a straight line ([`ParamChange::Ramp`]) from the speed it
    /// has then. The sound goes on without a break or a click either way; for a value changed every
    /// frame (an engine's revolutions, a passing car) give each change a ramp of about a frame. It
    /// takes the place of the changes asked for after `at`.
    ///
    /// The speed stands on top of the timeline's rate, and everything about the copy counts it in:
    /// its loop, [`sound_position`](Self::sound_position), its end, a pause and a resume. A time it
    /// may play ([`PlayOptions::play_for`]) and its fades are seconds of the timeline, whatever the
    /// speed. Kept to [`MIN_SPEED`](crate::speed::MIN_SPEED) ..
    /// [`MAX_SPEED`](crate::speed::MAX_SPEED). A paused copy, and a play not started yet, take it at
    /// once, for when they sound. Fails for a speed that is not a number and for a copy that is
    /// gone. Streams have no speed of their own.
    pub fn set_sound_speed(&self, sound: SoundId, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let speed = checked_speed(f64::from(target_of(change))).ok_or_else(|| AudioError::InvalidValue("a speed must be a number".to_string()))?;
        let seconds = match change {
            ParamChange::Set(_) => 0.0,
            ParamChange::Ramp { duration, .. } => duration,
        };
        let mut i = self.inner.borrow_mut();
        if let Some(play) = i.pending.iter_mut().find(|p| p.id == sound.0) {
            play.options.speed = Some(speed);
            return Ok(());
        }
        i.change_speed(sound.0, speed, seconds, at)
    }

    /// The speed a copy is heard at now ([`set_sound_speed`](Self::set_sound_speed)), or begins at;
    /// None for a copy that is gone.
    pub fn sound_speed(&self, sound: SoundId) -> Option<f64> {
        let i = self.inner.borrow();
        if let Some(copy) = i.copies.get(&sound.0) {
            return Some(copy.paused.as_ref().map_or_else(|| copy.run.curve().speed_at(i.now()), |p| p.paused.speed));
        }
        let play = i.pending.iter().find(|p| p.id == sound.0)?;
        let speed = play.options.speed.or_else(|| i.sounds.get(&play.name).map(|s| s.options.speed))?;
        Some(checked_speed(speed).unwrap_or(1.0))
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
        let (now, seconds, clock) = (i.cut_start(), i.options.glide.max(0.0), i.audio_clock());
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

    /// As [`register`](Self::register), outside a browser: `buffer` can say nothing of itself, so
    /// what a browser would say of it is told by the samples.
    fn register_unheard(&mut self, name: &str, buffer: AudioBuffer, block: &SampleBlock, options: SoundOptions) -> SoundInfo {
        self.release(name);
        let (channels, frames) = (block.channels().len(), block.channels().first().map_or(0, Vec::len));
        let info = SoundInfo {
            sample_rate: block.sample_rate() as f32,
            channels: channels as u32,
            frames: frames as u32,
            duration: frames as f64 / f64::from(block.sample_rate()),
            memory_bytes: frames * channels * std::mem::size_of::<f32>(),
            source: SoundSource::Samples,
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
        let Some(mut copy) = self.copies.remove(&id) else {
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
        if let Some(source) = copy.source.as_mut() {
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
        let timing = CopyTiming::new(start, options.offset.unwrap_or(0.0), duration, looping, options.play_for).at_speed(options.speed.unwrap_or(defaults.speed));
        let run = CopyRun::new(timing);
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
        let placement = match (options.position, options.spatial.or(defaults.spatial)) {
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
        let source = Source::start(&self.context, &self.timeline, &buffer, &head, start, timing.offset, looping, timing.play_for.map(|p| timing.start_time + p), 0.0, Some(run.curve().clone()))?;
        if let Some(fade) = options.fade_in {
            self.apply(&gain.gain(), ParamChange::Ramp { to: volume, duration: fade }, 0.0, start)?;
        }
        self.copies.insert(id, Copy { name: name.to_string(), group, volume, run, source, gain, placement, chain, tail, paused: None });
        Ok(())
    }

    pub(super) fn pause_copy(&mut self, id: u64, at: f64) -> bool {
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        let at = if at.is_finite() { at.max(earliest) } else { earliest };
        let declick = self.options.declick.max(0.0);
        let Some(copy) = self.copies.get(&id) else {
            return false;
        };
        if copy.paused.is_some() {
            return false;
        }
        let Some(paused) = copy.run.pause_at(at) else {
            return false;
        };
        let (param, volume) = (copy.gain.gain(), copy.volume);
        let _ = self.apply(&param, ParamChange::Ramp { to: 0.0, duration: declick }, volume, at);
        let Some(copy) = self.copies.get_mut(&id) else {
            return false;
        };
        // Its timing as scheduled now ends at the pause (analysis, sound_timing); its source
        // after the fade.
        copy.run.stop_at(at);
        if let Some(source) = copy.source.as_mut() {
            source.stop(&self.timeline, at + declick);
        }
        copy.paused = Some(CopyPause { paused, resume_at: None });
        // Held for as long as it stands: it counts as playing for the copy limit.
        self.copy_tracker.ends(id, None);
        true
    }

    pub(super) fn resume_copy(&mut self, id: u64, at: f64) -> bool {
        let can_schedule = self.can_schedule();
        let Some(pause) = self.copies.get_mut(&id).and_then(|copy| copy.paused.as_mut()) else {
            return false;
        };
        if !can_schedule {
            pause.resume_at = Some(at);
            return true;
        }
        self.start_resumed(id, at)
    }

    /// Starts a paused copy again at `at` (see [`AudioEngine::resume_sound`]).
    fn start_resumed(&mut self, id: u64, at: f64) -> bool {
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        let declick = self.options.declick.max(0.0);
        let Some(copy) = self.copies.get(&id) else {
            return false;
        };
        let Some(pause) = copy.paused.as_ref() else {
            return false;
        };
        let at = if at.is_finite() { at.max(earliest) } else { earliest }.max(pause.paused.at + declick);
        let timing = pause.paused.resume_at(at);
        let run = CopyRun::new(timing);
        let Some(buffer) = self.sounds.get(&copy.name).map(|s| s.buffer.clone()) else {
            self.discard_copy(id);
            return false;
        };
        let head: AudioNode = match &copy.chain {
            Some(chain) => chain.input().clone(),
            None => copy.gain.clone().into(),
        };
        let (param, volume) = (copy.gain.gain(), copy.volume);
        let started = Source::start(&self.context, &self.timeline, &buffer, &head, at, timing.offset, timing.looping, timing.play_for.map(|p| timing.start_time + p), 0.0, Some(run.curve().clone()));
        let source = match started {
            Ok(Some(source)) => source,
            Ok(None) => {
                // Nothing left to play from there.
                self.discard_copy(id);
                return false;
            }
            Err(error) => {
                self.events.push(EngineEvent::Problem(error.to_string()));
                self.discard_copy(id);
                return false;
            }
        };
        let _ = self.apply(&param, ParamChange::Ramp { to: volume, duration: declick }, 0.0, at);
        let Some(copy) = self.copies.get_mut(&id) else {
            return false;
        };
        if let Some(old) = copy.source.replace(source) {
            old.discard();
        }
        copy.run = run;
        copy.paused = None;
        self.copy_tracker.ends(id, timing.ends_at());
        true
    }

    /// Changes a copy's speed (see [`AudioEngine::set_sound_speed`]).
    fn change_speed(&mut self, id: u64, speed: f64, seconds: f64, at: f64) -> Result<(), AudioError> {
        let (output, now) = (self.output_time(), self.now());
        let earliest = output + self.options.schedule_lead.max(0.0);
        let at = if at.is_finite() { at.max(earliest) } else { earliest };
        let copy = self.copies.get_mut(&id).ok_or_else(|| AudioError::UnknownName(format!("sound {id}")))?;
        if let Some(pause) = copy.paused.as_mut() {
            pause.paused.speed = speed;
            return Ok(());
        }
        // (What is being heard lies behind what is put out: the changes of the last seconds are kept.)
        copy.run.change_speed(at, speed, seconds, now.min(output) - 1.0);
        if let Some(source) = copy.source.as_mut() {
            source.set_speed(&self.timeline, copy.run.curve());
        }
        let ends_at = copy.run.ends_at();
        self.copy_tracker.ends(id, ends_at);
        Ok(())
    }

    pub(super) fn stop_copy(&mut self, id: u64, at: f64, fade: Option<f64>) {
        if let Some(index) = self.pending.iter().position(|p| p.id == id) {
            self.pending.remove(index);
            return;
        }
        if self.copies.get(&id).is_some_and(|copy| copy.paused.is_some()) {
            // A paused copy is silent (or fading into its pause): it is let go, with the de-click
            // fade if anything of it still sounds.
            self.cut_copy(id);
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
        copy.run.stop_at(end);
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
            .filter(|(_, c)| c.paused.is_none() && (c.source.is_none() || c.run.ends_at().is_some_and(|end| now > end + margin + c.tail)))
            .map(|(id, _)| *id)
            .collect();
        for id in finished {
            self.discard_copy(id);
        }
        // Resumes asked for while the timeline stood still.
        if self.can_schedule() {
            let resumes: Vec<(u64, f64)> = self.copies.iter().filter_map(|(id, c)| c.paused.as_ref().and_then(|p| p.resume_at).map(|at| (*id, at))).collect();
            for (id, at) in resumes {
                self.start_resumed(id, at);
            }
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
        let mut wanted: Vec<(String, f64, f64, f32)> = Vec::new();
        for copy in self.copies.values() {
            let matches = match source {
                None => true,
                Some(name) => copy.name == name || copy.group.as_deref() == Some(name),
            };
            if !matches {
                continue;
            }
            if let Some(position) = copy.run.position_at(at) {
                let gain = if source == Some(copy.name.as_str()) { 1.0 } else { self.mix.gain(copy.group.as_deref(), copy.volume) };
                wanted.push((copy.name.clone(), position, copy.run.curve().speed_at(at), gain));
            }
        }
        let mut parts = Vec::new();
        for (name, position, speed, gain) in wanted {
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
                    parts.push((analysis.retimed_at_speed(at, speed), gain));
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
