//! The engine as the platform's clock provider and sound provider
//! (`codebrix_webplatform_types::timeline`, the same module as `codebrix_webplatform::timeline`),
//! and the engine's own analysis API.

use std::cell::{Cell, RefCell};
use std::rc::Weak;

use codebrix_webplatform_types::timeline::{self as platform, AnalysisRequest, AudioAnalysis, AudioProvider, ClockProvider, SoundId};

use super::engine::{AudioEngine, Inner};
use crate::analysis::mix::{mix, MixScales};
use crate::analysis::Analysis;
use crate::error::AudioError;

/// What the registry holds: a weak link to the engine (the registry never keeps the engine
/// alive; when the engine is dropped it unregisters these).
pub(super) struct Providers {
    inner: Weak<RefCell<Inner>>,
    last_now: Cell<f64>,
    last_rate: Cell<f64>,
    last_state: Cell<platform::TimelineState>,
    last_seeks: Cell<u64>,
}

impl Providers {
    pub(super) fn new(inner: Weak<RefCell<Inner>>) -> Providers {
        Providers { inner, last_now: Cell::new(0.0), last_rate: Cell::new(1.0), last_state: Cell::new(platform::TimelineState::NotStarted), last_seeks: Cell::new(1) }
    }

    /// Runs `f` on the engine when it can be borrowed (it cannot while the engine is in the
    /// middle of an update - from a processing hook - or is gone).
    fn read<R>(&self, f: impl FnOnce(&Inner) -> R) -> Option<R> {
        let inner = self.inner.upgrade()?;
        let i = inner.try_borrow().ok()?;
        Some(f(&i))
    }

    fn engine(&self) -> Option<AudioEngine> {
        self.inner.upgrade().map(|inner| AudioEngine { inner })
    }
}

impl ClockProvider for Providers {
    fn now(&self) -> f64 {
        if let Some(now) = self.read(|i| i.now()) {
            self.last_now.set(now);
        }
        self.last_now.get()
    }

    fn time_at_frame(&self, timestamp_ms: f64) -> f64 {
        self.read(|i| i.time_at_frame(timestamp_ms)).unwrap_or_else(|| self.last_now.get())
    }

    fn state(&self) -> platform::TimelineState {
        if let Some(state) = self.read(|i| i.timeline.state()) {
            self.last_state.set(state);
        }
        self.last_state.get()
    }

    fn rate(&self) -> f64 {
        if let Some(rate) = self.read(|i| i.rate()) {
            self.last_rate.set(rate);
        }
        self.last_rate.get()
    }

    fn pause(&self) {
        if let Some(engine) = self.engine() {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.pause();
            }
        }
    }

    fn resume(&self) {
        if let Some(engine) = self.engine() {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.resume();
            }
        }
    }

    fn seek(&self, seconds: f64) {
        if let Some(engine) = self.engine() {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.seek(seconds);
            }
        }
    }

    /// The moves of the timeline since the engine was made, counting its making as the first: 1,
    /// plus one for every real seek and every change of the application offset (the engine's
    /// [`AudioEngine::seek_count`]). A seek to the time the timeline already reads is ignored
    /// completely by the engine (nothing stopped, dropped or asked for again) and is not counted;
    /// pauses, resumes and rate changes are not moves.
    fn seek_count(&self) -> u64 {
        if let Some(count) = self.read(|i| i.moves()) {
            self.last_seeks.set(count);
        }
        self.last_seeks.get()
    }

    fn set_rate(&self, rate: f64) {
        if let Some(engine) = self.engine() {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.set_rate(rate);
            }
        }
    }
}

impl AudioProvider for Providers {
    /// Plays the sound registered under `name` at `at`. None when no sound has that name (or the
    /// engine is busy or gone). A start the copy limit ignores still gives an id (of a copy that
    /// never plays; stopping it does nothing).
    fn play(&self, name: &str, at: f64) -> Option<SoundId> {
        let engine = self.engine()?;
        if engine.inner.try_borrow_mut().is_err() {
            return None;
        }
        match engine.play(name, at) {
            Ok(id) => Some(id),
            Err(AudioError::CopyLimitReached(_)) => {
                let mut i = engine.inner.borrow_mut();
                let id = i.next_sound_id;
                i.next_sound_id += 1;
                Some(SoundId(id))
            }
            Err(_) => None,
        }
    }

    fn stop(&self, sound: SoundId, at: f64) {
        if let Some(engine) = self.engine() {
            if engine.inner.try_borrow_mut().is_ok() {
                engine.stop(sound, at);
            }
        }
    }

    fn analysis(&self, at: f64, request: &AnalysisRequest) -> Option<AudioAnalysis> {
        let engine = self.engine()?;
        if engine.inner.try_borrow_mut().is_err() {
            return None;
        }
        engine.analysis(at, request.source.as_deref(), request.waveform_samples, request.spectrum_bands).map(AudioAnalysis::from)
    }
}

impl AudioEngine {
    /// The sound at timeline time `at` (may be a little ahead of what is heard - a visualizer can
    /// be exactly in time, or lead on purpose).
    ///
    /// `source`:
    /// - None: EVERYTHING HEARD - every stream and every loaded sound playing at `at`, each at the
    ///   gain it is heard at (its volume times its group's and the master's; muted parts left
    ///   out), combined as [`crate::analysis::mix`] says. Not included: fades in progress (the
    ///   volume last set is used), panning and positional attenuation, and the browser's built-in
    ///   effects. Nothing playing gives silence.
    /// - Some(name) of a loaded sound: its copies playing at `at` (each at full level).
    /// - Some(name) of a stream: that stream's own sound (None when that time is not held).
    /// - Some(name) of a group: the sounds and streams in the group, combined as for None.
    ///
    /// None when `source` names nothing (or a stream whose analysis is off or not held).
    pub fn analysis(&self, at: f64, source: Option<&str>, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        let mut i = self.inner.borrow_mut();
        let scales = MixScales { spectrum_floor_db: i.options.analyzer.spectrum_floor_db, loudness_floor_db: i.options.analyzer.loudness_floor_db };
        let mut parts = i.stream_parts(at, source, waveform_samples, spectrum_bands);
        parts.extend(i.sound_parts(at, source, waveform_samples, spectrum_bands));
        match source {
            None => Some(mix(&parts, at, waveform_samples, spectrum_bands, scales)),
            Some(name) => {
                let is_sound = i.sounds.contains_key(name);
                let is_stream = i.streams.values().any(|s| s.name == name);
                let is_group = i.groups.contains_key(name);
                if is_stream && !is_sound && parts.len() == 1 {
                    return parts.pop().map(|(analysis, _)| analysis);
                }
                if is_stream && !is_sound && parts.is_empty() {
                    return None;
                }
                if is_sound || is_group || !parts.is_empty() {
                    Some(mix(&parts, at, waveform_samples, spectrum_bands, scales))
                } else {
                    None
                }
            }
        }
    }

    /// As [`analysis`](Self::analysis), in the platform's request and result types.
    pub fn analysis_for(&self, at: f64, request: &AnalysisRequest) -> Option<AudioAnalysis> {
        self.analysis(at, request.source.as_deref(), request.waveform_samples, request.spectrum_bands).map(AudioAnalysis::from)
    }
}
