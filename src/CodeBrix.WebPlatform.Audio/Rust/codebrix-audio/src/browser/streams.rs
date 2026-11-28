//! Streams: an Ogg/Vorbis track the application downloads piece by piece (with seeking over
//! ranged reads and gapless loops), or samples it makes itself; decoded in thin slices, resampled
//! to the audio context's rate, and scheduled as audio buffers back to back on exact sample
//! boundaries, discarded as they play.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Weak;
use std::task::{Context, Poll, Waker};

use web_sys::{AudioContext, AudioNode, GainNode};

use super::engine::{scaled, target_of, AudioEngine, EngineEvent, Inner};
use super::graph::{self, connect, EffectChain, Placement};
use super::js::{self, performance_now};
use super::source::Source;
use crate::analysis::Analysis;
use crate::declick::{cut_piece, FadeWindow, GainLevel, PieceCut};
use crate::effects::{Effect, EffectParam, ParamChange};
use crate::error::AudioError;
use crate::mixing::Fade;
use crate::playback::SoundLoop;
use crate::raw::{SampleProcessor, SampleSource};
use crate::spatial::{SpatialOptions, Vec3};
use crate::timeline::Timeline;
use crate::track::{OggTrack, RawTrack, RequestId, TrackEvent, TrackLoop, TrackOptions, TrackPiece, TrackRequest, TrackStart, TrackState};

/// How far ahead of the output (seconds) a stream piece may wait for the piece after it, so that
/// its buffer can carry that piece's first sample (see `schedule_pieces`); closer than this it is
/// started without.
const GUARD_WAIT_LEAD: f64 = 0.15;

/// What a stream asks the application for (see [`crate::track`] for the protocol, and the
/// browser module's documentation for a complete example).
pub type StreamRequest = TrackRequest;

/// The engine's id of one stream (an [`OggStream`] or a [`RawStream`]): what
/// [`AudioEngine::playing`](super::AudioEngine::playing) lists it by, and what
/// [`AudioEngine::stop_playing`](super::AudioEngine::stop_playing) stops it by - also when the
/// application no longer has its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StreamId(pub u64);

/// How long after the hidden page's timer last fed the streams they must still have sound
/// handed over (seconds): three of its intervals.
const HIDDEN_LEAST_AHEAD: f64 = 0.75;

/// How far ahead of the first moment that can be scheduled (seconds) a stop asked for later is
/// carried out: what the stream has handed over reaches past it by then (the schedule-ahead time
/// is longer), so the cut lands on its time.
const STOP_LEAD: f64 = 0.05;

/// How the file of an Ogg/Vorbis stream can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamFile {
    /// Served with `[WireFile(CanSeek = true)]`: ranged reads work. The size of the whole file
    /// when known (None: the first ranged answer tells it).
    Seekable {
        /// The size of the whole file in bytes, when known.
        size: Option<u64>,
    },
    /// Only streamed from its start (`<name>_stream`): seeking and every loop pass stream it again
    /// from the start and decode up to the wanted sample.
    StartToEnd,
}

/// A stream's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamOptions {
    /// Buffering, underrun policy, loop, resampling quality, analysis (see [`TrackOptions`]).
    pub track: TrackOptions,
    /// Where in the track it starts, in seconds.
    pub start_at: f64,
    /// When it is heard: [`TrackStart::WhenReady`] (the default: as soon as it is ready; asked for
    /// before audio starts, when audio starts) or [`TrackStart::At`] a timeline time (PLACED ON
    /// THE TIMELINE, in step with the picture: the sample heard at timeline time `T` is the
    /// track's sample for `T` - also when it was opened before the first click, while the
    /// timeline ran on frame time, and after every timeline seek).
    pub start: TrackStart,
    /// The group it plays in (None: straight into the master).
    pub group: Option<String>,
    /// Its volume.
    pub volume: f32,
    /// Left-right pan, -1..1 (ignored when positioned).
    pub pan: f32,
    /// Positioned in space at this point with these settings, instead of panned.
    pub position: Option<(Vec3, SpatialOptions)>,
    /// An ordered chain of built-in effects.
    pub effects: Vec<Effect>,
    /// When the timeline is moved ([`AudioEngine::seek`]), the stream moves with it (true, the
    /// default: it stays in step with the picture; a raw stream ends); false lets it carry on
    /// where it is, uncut - what is scheduled keeps its place, nothing is downloaded again (music
    /// that must not notice a jump of the picture).
    pub follow_timeline_seek: bool,
    /// The most undecoded bytes held for one download before [`OggStream::pump`] (and
    /// [`OggStream::wants_bytes`]) holds back: the stream is not kept in memory.
    pub max_pending_bytes: usize,
}

impl Default for StreamOptions {
    /// The track defaults, from its start, when ready, no group, volume 1, centred, no effects,
    /// following timeline seeks, at most 256 KiB of undecoded bytes per download.
    fn default() -> Self {
        StreamOptions { track: TrackOptions::default(), start_at: 0.0, start: TrackStart::WhenReady, group: None, volume: 1.0, pan: 0.0, position: None, effects: Vec::new(), follow_timeline_seek: true, max_pending_bytes: 256 * 1024 }
    }
}

impl StreamOptions {
    /// The defaults in `group`.
    pub fn in_group(group: &str) -> StreamOptions {
        StreamOptions { group: Some(group.to_string()), ..StreamOptions::default() }
    }
}

enum Kind {
    Ogg(OggTrack),
    Raw(RawTrack),
}

struct Piece {
    generation: u32,
    end_time: f64,
    frames: usize,
    source: Source,
}

pub(super) struct StreamEntry {
    pub(super) name: String,
    kind: Kind,
    pub(super) options: StreamOptions,
    gain: GainNode,
    placement: Placement,
    chain: Option<EffectChain>,
    pub(super) volume: f32,
    /// Where the pieces go in: a gain of its own, faded out and let go with the pieces at a cut
    /// (and the next one faded in), so that no cut clicks ([`crate::declick`]).
    cut: GainNode,
    /// The next piece scheduled fades in (a cut stopped sound that was handed over).
    fade_in_next: bool,
    /// The level of `cut` as scheduled (what a fade out of it starts from).
    cut_level: GainLevel,
    /// The audio-clock time after which everything this stream had handed over is silent.
    quiet_after: f64,
    /// A stop asked for at a timeline time later than what is handed over: carried out once the
    /// stream has handed over up to it.
    stop_pending: Option<f64>,
    /// Since when (performance milliseconds) this stream has held the timeline without a break.
    pub(super) waiting_since: Option<f64>,
    pieces: Vec<Piece>,
    waiting_pieces: VecDeque<TrackPiece>,
    events: Vec<TrackEvent>,
    waker: Option<Waker>,
    pub(super) stopped: bool,
}

impl StreamEntry {
    pub(super) fn track_state(&self, play_time: f64) -> TrackState {
        if self.stopped {
            return TrackState::Ended;
        }
        match &self.kind {
            Kind::Ogg(t) => t.state(play_time),
            Kind::Raw(t) => t.state(play_time),
        }
    }

    pub(super) fn wants_timeline_to_wait(&self, play_time: f64) -> bool {
        !self.stopped
            && match &self.kind {
                Kind::Ogg(t) => t.wants_timeline_to_wait(play_time),
                Kind::Raw(t) => t.wants_timeline_to_wait(play_time),
            }
    }

    /// Gives up waiting for good (the engine's [`super::EngineOptions::longest_wait`]).
    pub(super) fn give_up_waiting(&mut self, play_time: f64) {
        match &mut self.kind {
            Kind::Ogg(t) => t.give_up_waiting(play_time),
            Kind::Raw(t) => t.give_up_waiting(play_time),
        }
    }

    /// True for a stream of the application's own samples.
    pub(super) fn is_raw(&self) -> bool {
        matches!(self.kind, Kind::Raw(_))
    }

    /// The timeline time its current pieces began at, once placed.
    pub(super) fn start_time(&self) -> Option<f64> {
        match &self.kind {
            Kind::Ogg(t) => t.start_time(),
            Kind::Raw(t) => t.start_time(),
        }
    }

    pub(super) fn tick_chain(&mut self, now: f64, seconds: f64, clock: f64) {
        if let Some(chain) = self.chain.as_mut() {
            chain.tick(now, seconds, clock);
        }
    }

    /// The node the next pieces connect to.
    fn head(&self) -> AudioNode {
        match &self.chain {
            Some(c) => c.input().clone(),
            None => self.gain.clone().into(),
        }
    }

    fn wake(&mut self) {
        let has_requests = match &self.kind {
            Kind::Ogg(t) => t.pending_requests() > 0,
            Kind::Raw(_) => false,
        };
        if has_requests || self.stopped {
            if let Some(waker) = self.waker.take() {
                waker.wake();
            }
        }
    }

    fn collect_events(&mut self) {
        let events = match &mut self.kind {
            Kind::Ogg(t) => t.take_events(),
            Kind::Raw(t) => t.take_events(),
        };
        // A stream that rejoins after running dry comes back faded in.
        if events.iter().any(|e| matches!(e, TrackEvent::Recovered { .. })) {
            self.fade_in_next = true;
        }
        self.events.extend(events);
    }

    /// Audio has started (the first user action); `from` is the first timeline time that can be
    /// heard, `play_time` the time being put out. A stream that begins when ready begins now; one
    /// placed at a timeline time keeps its place: an Ogg/Vorbis stream whose time the timeline
    /// (on frame time until now) has passed is moved into position ([`OggTrack::audio_started`]),
    /// a raw stream joins in position (its late samples are skipped); one whose time is still
    /// ahead waits for it.
    pub(super) fn audio_started(&mut self, from: f64, play_time: f64) {
        if self.stopped {
            return;
        }
        if let Kind::Ogg(track) = &mut self.kind {
            track.audio_started(from, play_time);
        }
        self.wake();
    }

    /// The timeline jumped from `before` to `after`: a stream that follows the timeline's seeks
    /// moves with it (an Ogg stream seeks to its new position; a raw stream ends); one that does
    /// not carries on where it is, uncut - its pieces keep their places on the audio clock and its
    /// times move by the jump, so nothing is downloaded again.
    pub(super) fn reposition(&mut self, inner: &mut Inner, before: f64, after: f64) {
        if self.stopped {
            // A stopped stream is not moved: what of it still sounds (its stop's tail) belongs to
            // the old position, and fades out now.
            let at = inner.cut_start();
            inner.cut_entry(self, None, at, false);
            self.waiting_pieces.clear();
            return;
        }
        // (A move of 0 is the audio clock taking the timeline over again after it ran on frame
        // time: every stream is placed again on the new mapping, as below.)
        if !self.options.follow_timeline_seek && after != before {
            let by = after - before;
            for piece in &mut self.pieces {
                piece.source.shift(by);
                piece.end_time += by;
            }
            for piece in &mut self.waiting_pieces {
                piece.piece.time += by;
            }
            match &mut self.kind {
                Kind::Ogg(track) => track.shift_time(by),
                Kind::Raw(track) => track.shift_time(by),
            }
            return;
        }
        let play_time = inner.output_time();
        // The old position fades out from the first moment that can be scheduled; the new one
        // fades in.
        let at = inner.cut_start();
        inner.cut_entry(self, None, at, true);
        self.waiting_pieces.clear();
        match &mut self.kind {
            Kind::Ogg(track) => {
                // Its place on the timeline is kept: from the first moment that can be scheduled
                // at the new position, the sample heard at each time is the track's sample for
                // that time - also for a track that has ended (played out, or sought past its
                // end) or failed, when the timeline is inside the track again. A track that
                // begins when ready and has not begun is not placed yet, and is left to begin.
                track.place_on_timeline(play_time.max(after), play_time);
            }
            Kind::Raw(track) => {
                track.stop();
                self.stopped = true;
            }
        }
        self.wake();
    }

    pub(super) fn follow(&mut self, context: &AudioContext, timeline: &Timeline) -> Result<(), AudioError> {
        for piece in &mut self.pieces {
            piece.source.follow(context, timeline)?;
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        for piece in self.pieces.drain(..) {
            piece.source.discard();
        }
        let _ = self.cut.disconnect();
        if let Some(chain) = &self.chain {
            chain.disconnect();
        }
        let _ = self.gain.disconnect();
        self.placement.disconnect();
    }
}

impl Inner {
    fn new_entry(&mut self, name: &str, kind: Kind, options: StreamOptions) -> Result<u64, AudioError> {
        let destination = self.destination_for(options.group.as_deref())?;
        let gain = graph::gain(&self.context, options.volume.max(0.0))?;
        let placement = match &options.position {
            Some((position, spatial)) => graph::spatial(&self.context, spatial, *position)?,
            None => graph::stereo(&self.context, options.pan)?,
        };
        let chain = if options.effects.is_empty() { None } else { Some(self.build_chain(&options.effects)?) };
        if let Some(c) = &chain {
            connect(c.output(), &gain)?;
        }
        connect(&gain, placement.node())?;
        connect(placement.node(), &destination)?;
        let cut = graph::gain(&self.context, 1.0)?;
        match &chain {
            Some(c) => connect(&cut, c.input())?,
            None => connect(&cut, &gain)?,
        }
        let id = self.next_stream_id;
        self.next_stream_id += 1;
        let volume = options.volume.max(0.0);
        self.streams.insert(
            id,
            StreamEntry { name: name.to_string(), kind, options, gain, placement, chain, volume, cut, fade_in_next: false, cut_level: GainLevel::Full, quiet_after: 0.0, stop_pending: None, waiting_since: None, pieces: Vec::new(), waiting_pieces: VecDeque::new(), events: Vec::new(), waker: None, stopped: false },
        );
        Ok(id)
    }

    /// CUTS what a stream has handed over (of generation `generation` and before; None: all) at
    /// audio-clock time `at`, without a click: its pieces' gain fades out over the de-click time
    /// from `at`, pieces sounding then (or beginning during the fade) stop at the fade's end, later
    /// ones are dropped, and the pieces and that gain are let go after the fade; the stream's
    /// next pieces go into a new gain, faded in when `fade_in_next` and something was cut (a
    /// seek: the new position follows the old). While the audio does not run, what was handed
    /// over goes at once (nothing is heard).
    pub(super) fn cut_entry(&mut self, entry: &mut StreamEntry, generation: Option<u32>, at: f64, fade_in_next: bool) {
        let (cut, kept): (Vec<Piece>, Vec<Piece>) = entry.pieces.drain(..).partition(|p| generation.is_none_or(|g| p.generation <= g));
        entry.pieces = kept;
        if cut.is_empty() {
            return;
        }
        let declick = self.options.declick.max(0.0);
        let running = js::context_state(&self.context) == "running";
        if !running || declick == 0.0 {
            for piece in cut {
                piece.source.discard();
            }
            return;
        }
        let window = FadeWindow::from(at, declick);
        let mut fading = Vec::new();
        for piece in cut {
            match cut_piece(piece.source.audio_start(), piece.source.audio_end().unwrap_or(f64::INFINITY), window.start, declick) {
                PieceCut::Untouched => fading.push(piece.source),
                PieceCut::StopAt(end) => {
                    piece.source.stop_on_audio_clock(end);
                    fading.push(piece.source);
                }
                PieceCut::Drop => piece.source.discard(),
            }
        }
        // Pieces of a newer generation already handed over (the stream placed again shortly after
        // a seek, under load) are on the gain being faded: those not begun yet move to the fresh
        // gain below (started again there), so that the old ones still fade. Only when one of them
        // already sounds do the old pieces go at once (it cannot be moved without a click).
        if entry.pieces.iter().any(|p| p.source.has_begun(&self.context)) {
            for source in fading {
                source.discard();
            }
            return;
        }
        let Ok(fresh) = graph::gain(&self.context, if fade_in_next { 0.0 } else { 1.0 }) else {
            for source in fading {
                source.discard();
            }
            return;
        };
        if connect(&fresh, &entry.head()).is_err() {
            for source in fading {
                source.discard();
            }
            return;
        }
        let mut fade_in_next = fade_in_next;
        let mut fresh_level = if fade_in_next { GainLevel::Silent } else { GainLevel::Full };
        if !entry.pieces.is_empty() {
            let head: AudioNode = fresh.clone().into();
            let mut moved = Vec::new();
            for mut piece in entry.pieces.drain(..) {
                if let Ok(Some(source)) = piece.source.restart_into(&self.context, &self.timeline, &head) {
                    piece.source = source;
                    moved.push(piece);
                }
            }
            entry.pieces = moved;
            // They are scheduled already: the new gain fades in from the first of them now.
            if let Some(first) = entry.pieces.iter().map(|p| p.source.audio_start()).reduce(f64::min) {
                if fade_in_next {
                    let window_in = FadeWindow::from(first.max(window.start), declick);
                    graph::fade_in(&fresh.gain(), &window_in, 1.0);
                    fresh_level = GainLevel::FadingIn(window_in);
                    fade_in_next = false;
                }
            }
        }
        let old = std::mem::replace(&mut entry.cut, fresh);
        graph::fade_out(&old.gain(), &window, entry.cut_level.at(window.start) as f32);
        entry.cut_level = fresh_level;
        entry.fade_in_next = fade_in_next;
        entry.quiet_after = entry.quiet_after.max(window.end);
        self.retire(
            window.end,
            Box::new(move || {
                for source in fading {
                    source.discard();
                }
                let _ = old.disconnect();
            }),
        );
    }

    /// Stops a stream at timeline time `at` (the first moment that can be scheduled when that is
    /// past): every download is cancelled, nothing more is handed over, what was handed over
    /// fades out from `at` ([`Inner::cut_entry`]). A time further ahead waits: the stream plays
    /// on until shortly before it ([`STOP_LEAD`]), when what is handed over reaches past it.
    pub(super) fn stop_entry(&mut self, entry: &mut StreamEntry, at: f64) {
        if entry.stopped {
            return;
        }
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        let at = if at.is_finite() { at.max(earliest) } else { earliest };
        if at > earliest + STOP_LEAD {
            entry.stop_pending = Some(at);
            return;
        }
        entry.stop_pending = None;
        match &mut entry.kind {
            Kind::Ogg(t) => t.stop(),
            Kind::Raw(t) => t.stop(),
        }
        entry.stopped = true;
        let audio_at = self.timeline.audio_time_for(at).unwrap_or(0.0).max(self.cut_start());
        self.cut_entry(entry, None, audio_at, false);
        entry.waiting_pieces.clear();
        entry.collect_events();
        entry.wake();
    }

    /// The per-frame work on streams: decode within the budget, schedule what is due, let go of
    /// what has played.
    pub(super) fn update_streams(&mut self, deadline: f64) {
        if !self.timeline.audio_started() {
            return;
        }
        let play_time = self.output_time();
        let heard = self.now();
        let margin = self.options.cleanup_margin.max(0.0);
        let least_ahead = if self.feeding_from_timer() { HIDDEN_LEAST_AHEAD } else { 0.0 };
        let ids: Vec<u64> = self.streams.keys().copied().collect();
        for id in ids {
            let Some(mut entry) = self.streams.remove(&id) else {
                continue;
            };
            if let Some(at) = entry.stop_pending {
                if at <= play_time + self.options.schedule_lead.max(0.0) + STOP_LEAD {
                    self.stop_entry(&mut entry, at);
                }
            }
            if !entry.stopped {
                match &mut entry.kind {
                    Kind::Ogg(t) => t.set_least_ahead(least_ahead),
                    Kind::Raw(t) => t.set_least_ahead(least_ahead),
                }
                let mut keep_going = || performance_now() < deadline;
                let result = match &mut entry.kind {
                    Kind::Ogg(t) => t.update(play_time, &mut keep_going),
                    Kind::Raw(t) => t.update(play_time),
                };
                // A failure is reported among the stream's events (TrackEvent::Failed).
                if let Ok(pieces) = result {
                    entry.waiting_pieces.extend(pieces);
                }
            }
            self.schedule_pieces(&mut entry);
            entry.pieces.retain(|piece| {
                if heard > piece.end_time + margin {
                    piece.source.discard();
                    false
                } else {
                    true
                }
            });
            entry.collect_events();
            // A raw stream that has played to its end cannot be played again: it is let go like a
            // stopped one. (An Ogg/Vorbis stream that ended stays for a replay, holding only what
            // that needs: see the browser module's documentation, STREAMS THAT END.)
            let raw_ended = matches!(&entry.kind, Kind::Raw(t) if t.state(play_time) == TrackState::Ended);
            if (entry.stopped || raw_ended) && entry.pieces.is_empty() && entry.waiting_pieces.is_empty() {
                // Stopped (or a raw stream ended) and played out: the stream is let go (its nodes
                // too, once the fade of its stop has sounded); its request loop ends
                // (next_requests gives None for a stream that is gone).
                if let Some(waker) = entry.waker.take() {
                    waker.wake();
                }
                self.let_go_entry(entry);
                continue;
            }
            entry.wake();
            self.streams.insert(id, entry);
        }
    }

    /// Closes a stream: stopped now (with the de-click fade) and forgotten; its request loop ends.
    pub(super) fn close_stream(&mut self, id: u64) {
        let Some(mut entry) = self.streams.remove(&id) else {
            return;
        };
        if !entry.stopped {
            match &mut entry.kind {
                Kind::Ogg(t) => t.stop(),
                Kind::Raw(t) => t.stop(),
            }
            entry.stopped = true;
        }
        let at = self.cut_start();
        self.cut_entry(&mut entry, None, at, false);
        entry.waiting_pieces.clear();
        if let Some(waker) = entry.waker.take() {
            waker.wake();
        }
        self.let_go_entry(entry);
    }

    /// Lets a stream's nodes go: at once, or after the fade of its last cut has sounded.
    pub(super) fn let_go_entry(&mut self, mut entry: StreamEntry) {
        if entry.quiet_after > self.context.current_time() {
            let after = entry.quiet_after;
            self.retire(after, Box::new(move || entry.disconnect()));
        } else {
            entry.disconnect();
        }
    }

    /// Turns released pieces into audio buffers started at their times. Each buffer carries ONE
    /// MORE sample than its piece - the first of the piece after it - and is stopped at its
    /// piece's end: a browser playing a buffer faster or slower than its rate (the timeline's rate
    /// is not 1) interpolates between samples, and without the next one its last moments would be
    /// a sample short (measured in Chrome: a one-sample seam at every join at rates 2 and 0.5). A
    /// piece whose successor is not released yet waits for it while it is more than
    /// [`GUARD_WAIT_LEAD`] ahead (the last piece of a stream too, so it is started that much ahead
    /// instead of the schedule-ahead time).
    fn schedule_pieces(&mut self, entry: &mut StreamEntry) {
        let rate = self.context.sample_rate();
        let output_time = self.output_time();
        while !entry.waiting_pieces.is_empty() {
            if !self.can_schedule() {
                return;
            }
            let next_first: Option<Vec<f32>> = match (entry.waiting_pieces.front(), entry.waiting_pieces.get(1)) {
                (Some(piece), Some(next)) if next.generation == piece.generation && next.piece.samples.position == piece.piece.samples.end_position() => Some(next.piece.samples.channels.iter().map(|c| c.first().copied().unwrap_or(0.0)).collect()),
                _ => None,
            };
            if next_first.is_none() && entry.waiting_pieces.len() == 1 && !entry.stopped {
                let ahead = entry.waiting_pieces.front().map_or(0.0, |p| p.piece.time - output_time);
                if ahead > GUARD_WAIT_LEAD {
                    return;
                }
            }
            let Some(piece) = entry.waiting_pieces.pop_front() else {
                return;
            };
            let samples = &piece.piece.samples;
            let end_time = piece.piece.time + samples.duration_seconds();
            let guarded: Vec<Vec<f32>>;
            let channels = match &next_first {
                Some(first) => {
                    guarded = samples.channels.iter().zip(first).map(|(c, f)| {
                        let mut c = c.clone();
                        c.push(*f);
                        c
                    }).collect();
                    &guarded
                }
                None => &samples.channels,
            };
            let buffer = match graph::buffer_from(&self.context, rate as u32, channels) {
                Ok(buffer) => buffer,
                Err(error) => {
                    self.events.push(EngineEvent::Problem(error.to_string()));
                    continue;
                }
            };
            let head: AudioNode = entry.cut.clone().into();
            let stop_at = next_first.as_ref().map(|_| end_time);
            match Source::start(&self.context, &self.timeline, &buffer, &head, piece.piece.time, 0.0, SoundLoop::Off, stop_at) {
                Ok(Some(source)) => {
                    if entry.fade_in_next {
                        // The first sound after a cut (a seek, a rejoin) fades in.
                        entry.fade_in_next = false;
                        let window = FadeWindow::from(source.audio_start(), self.options.declick.max(0.0));
                        graph::fade_in(&entry.cut.gain(), &window, 1.0);
                        entry.cut_level = GainLevel::FadingIn(window);
                    }
                    entry.pieces.push(Piece { generation: piece.generation, end_time, frames: samples.frames(), source });
                }
                Ok(None) => {}
                Err(error) => self.events.push(EngineEvent::Problem(error.to_string())),
            }
        }
    }

    pub(super) fn stream_parts(&mut self, at: f64, source: Option<&str>, waveform: usize, bands: usize) -> Vec<(Analysis, f32)> {
        let mut parts = Vec::new();
        for entry in self.streams.values_mut() {
            let matches = match source {
                None => true,
                Some(name) => entry.name == name || entry.options.group.as_deref() == Some(name),
            };
            if !matches || entry.stopped {
                continue;
            }
            let analysis = match &mut entry.kind {
                Kind::Ogg(t) => t.analysis(at, waveform, bands),
                Kind::Raw(t) => t.analysis(at, waveform, bands),
            };
            if let Some(analysis) = analysis {
                let gain = if source == Some(entry.name.as_str()) { 1.0 } else { self.mix.gain(entry.options.group.as_deref(), entry.volume) };
                parts.push((analysis, gain));
            }
        }
        parts
    }
}

/// Operations both kinds of stream handle share.
macro_rules! common_stream_methods {
    () => {
        fn with<R>(&self, f: impl FnOnce(&mut Inner, &mut StreamEntry) -> R) -> Option<R> {
            let inner = self.inner.upgrade()?;
            let mut i = inner.borrow_mut();
            let mut entry = i.streams.remove(&self.id)?;
            let result = f(&mut i, &mut entry);
            entry.wake();
            i.streams.insert(self.id, entry);
            Some(result)
        }

        /// The engine's id of the stream (what [`AudioEngine::playing`] lists it by).
        pub fn id(&self) -> StreamId {
            StreamId(self.id)
        }

        /// The stream's name (what analysis and groups know it by).
        pub fn name(&self) -> String {
            self.with(|_, e| e.name.clone()).unwrap_or_default()
        }

        /// Where the stream stands now.
        pub fn state(&self) -> TrackState {
            self.with(|i, e| e.track_state(i.output_time())).unwrap_or(TrackState::Ended)
        }

        /// The events since the last call, in order.
        pub fn take_events(&self) -> Vec<TrackEvent> {
            self.with(|_, e| {
                e.collect_events();
                std::mem::take(&mut e.events)
            })
            .unwrap_or_default()
        }

        /// Changes the stream's volume: `change` at timeline time `at`.
        pub fn set_volume(&self, change: ParamChange, at: f64) -> Result<(), AudioError> {
            self.with(|i, e| {
                let from = e.volume;
                e.volume = target_of(change).max(0.0);
                let param = e.gain.gain();
                i.apply(&param, scaled(change, e.volume), from, at)
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// Runs a [`Fade`] on the stream's volume (two of them, from
        /// [`crate::mixing::cross_fade`], cross-fade two streams).
        pub fn fade(&self, fade: Fade) -> Result<(), AudioError> {
            self.with(|i, e| {
                e.volume = fade.to.max(0.0);
                let param = e.gain.gain();
                i.apply_fade(&param, &fade)
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// Changes the left-right pan: `change` at `at` (not for a positioned stream).
        pub fn set_pan(&self, change: ParamChange, at: f64) -> Result<(), AudioError> {
            self.with(|i, e| match &e.placement {
                Placement::Stereo(panner) => {
                    let param = panner.pan();
                    let from = param.value();
                    i.apply(&param, change, from, at)
                }
                Placement::Spatial(_) => Err(AudioError::InvalidValue("a positioned stream is moved with set_position".to_string())),
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// Moves a positioned stream (metres): it glides there over
        /// [`EngineOptions::glide`](super::EngineOptions::glide) (one frame by
        /// default), so a stream moved every frame moves smoothly.
        pub fn set_position(&self, position: Vec3) -> Result<(), AudioError> {
            self.with(|i, e| match &e.placement {
                Placement::Spatial(panner) => {
                    let p = crate::spatial::checked_position(position);
                    graph::glide_panner(panner, p, i.cut_start(), i.options.glide.max(0.0));
                    Ok(())
                }
                Placement::Stereo(_) => Err(AudioError::InvalidValue("the stream was not opened positioned".to_string())),
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// Changes a parameter of effect `index` of the stream's chain: `change` at `at` (a
        /// distortion's amount, [`EffectParam::Amount`], at once).
        pub fn set_effect_param(&self, index: usize, param: EffectParam, change: ParamChange, at: f64) -> Result<(), AudioError> {
            self.with(|i, e| {
                let now = i.cut_start();
                match e.chain.as_mut() {
                    Some(chain) => {
                        if let Some(done) = chain.amount_change(index, param, change, now) {
                            return done;
                        }
                        let (audio_param, change, from) = chain.prepare_param(index, param, change)?;
                        i.apply(&audio_param, change, from, at)
                    }
                    None => Err(AudioError::UnknownName("effects of the stream".to_string())),
                }
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// GLIDES parameter `param` of effect `index` of the stream's chain to `to`: from
        /// wherever it is, in a straight line over
        /// [`EngineOptions::glide`](super::EngineOptions::glide) (one frame by default) - for a
        /// value changed every frame. A distortion's amount ([`EffectParam::Amount`])
        /// cross-fades from the old curve to the new one.
        pub fn glide_effect_param(&self, index: usize, param: EffectParam, to: f32) -> Result<(), AudioError> {
            self.with(|i, e| {
                let (now, seconds, clock) = (i.cut_start(), i.options.glide.max(0.0), i.context.current_time());
                match e.chain.as_mut() {
                    Some(chain) => {
                        let glided = chain.glide_param(index, param, to, now, seconds, clock)?;
                        i.forget_automation(glided);
                        Ok(())
                    }
                    None => Err(AudioError::UnknownName("effects of the stream".to_string())),
                }
            })
            .unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
        }

        /// The audio buffers of this stream handed to the browser and not yet let go (each is let
        /// go [`super::EngineOptions::cleanup_margin`] after it has played), and the samples per
        /// channel they hold together: what the stream holds in the browser. It stays bounded over
        /// a long stream (about the schedule-ahead time's worth).
        pub fn scheduled_buffers(&self) -> (usize, usize) {
            self.with(|_, e| (e.pieces.len(), e.pieces.iter().map(|p| p.frames).sum())).unwrap_or((0, 0))
        }

        /// Sets the processing hook: the application's own function on the stream's samples as
        /// they are processed - the schedule-ahead time
        /// ([`TrackOptions::schedule_ahead`], 0.3 s by default) before they are heard, however
        /// far ahead the stream holds decoded audio - so a change of its parameters is heard about
        /// that soon (plus the output delay). It must not call the engine.
        pub fn set_processor(&self, processor: Option<Box<dyn SampleProcessor>>) {
            self.with(|_, e| match &mut e.kind {
                Kind::Ogg(t) => t.set_processor(processor),
                Kind::Raw(t) => t.set_processor(processor),
            });
        }

        /// The stream's sound at timeline time `at` (may be slightly ahead of what is heard);
        /// None when analysis is off or that time is not held.
        pub fn analysis(&self, at: f64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
            self.with(|_, e| match &mut e.kind {
                Kind::Ogg(t) => t.analysis(at, waveform_samples, spectrum_bands),
                Kind::Raw(t) => t.analysis(at, waveform_samples, spectrum_bands),
            })
            .flatten()
        }

        /// STOPS the stream - silences it - at timeline time `at` (now when past), with the
        /// short de-click fade ([`EngineOptions::declick`](super::EngineOptions::declick)); every
        /// download is cancelled and its nodes are let go after the fade. A stop asked for later
        /// lets it play until then. The handle is then finished (its request loop ends). Not the
        /// same as a raw stream's `finish_input` (which lets what was given play out).
        pub fn stop(&self, at: f64) {
            let Some(inner) = self.inner.upgrade() else {
                return;
            };
            let mut i = inner.borrow_mut();
            if let Some(mut entry) = i.streams.remove(&self.id) {
                i.stop_entry(&mut entry, at);
                i.streams.insert(self.id, entry);
            }
        }

        /// Lets the stream go entirely: stops it now (with the de-click fade) and forgets it.
        pub fn close(&self) {
            if let Some(inner) = self.inner.upgrade() {
                let mut i = inner.borrow_mut();
                i.close_stream(self.id);
            }
        }
    };
}

/// An Ogg/Vorbis stream the application downloads for it. See the browser module's
/// documentation for the request loop, with a complete example.
#[derive(Clone)]
pub struct OggStream {
    inner: Weak<RefCell<Inner>>,
    id: u64,
}

/// A stream of samples the application makes itself (synthesised, rendered), pushed piece by
/// piece. Push while [`wants_seconds`](Self::wants_seconds) is above 0 (for example once per
/// frame).
#[derive(Clone)]
pub struct RawStream {
    inner: Weak<RefCell<Inner>>,
    id: u64,
}

impl AudioEngine {
    /// Opens an Ogg/Vorbis stream named `name` (the name analysis knows it by). The first
    /// requests are ready at once ([`OggStream::take_requests`] or
    /// [`OggStream::next_requests`]). Opened before audio has started, it waits: one that begins
    /// when ready ([`TrackStart::WhenReady`]) begins when audio does; one placed at a timeline
    /// time ([`TrackStart::At`]) keeps its place on the timeline (which runs on frame time until
    /// then) - when audio starts it joins in position, moved there through the request protocol
    /// if the timeline has passed its start, or waits for its start if that is still ahead.
    pub fn open_stream(&self, name: &str, file: StreamFile, options: StreamOptions) -> Result<OggStream, AudioError> {
        let mut i = self.inner.borrow_mut();
        let output_rate = i.context.sample_rate() as u32;
        let size = match file {
            StreamFile::Seekable { size } => Some(size.unwrap_or(0)),
            StreamFile::StartToEnd => None,
        };
        let track = OggTrack::new(options.track, output_rate, size, options.start, options.start_at);
        let id = i.new_entry(name, Kind::Ogg(track), options)?;
        Ok(OggStream { inner: self.inner_weak(), id })
    }

    /// Opens a stream of the application's own samples at `sample_rate` with `channels` channels.
    pub fn open_raw_stream(&self, name: &str, sample_rate: u32, channels: usize, options: StreamOptions) -> Result<RawStream, AudioError> {
        let mut i = self.inner.borrow_mut();
        let output_rate = i.context.sample_rate() as u32;
        let track = RawTrack::new(options.track, output_rate, sample_rate, channels, options.start)?;
        let id = i.new_entry(name, Kind::Raw(track), options)?;
        Ok(RawStream { inner: self.inner_weak(), id })
    }

    fn inner_weak(&self) -> Weak<RefCell<Inner>> {
        std::rc::Rc::downgrade(&self.inner)
    }
}

impl OggStream {
    common_stream_methods!();

    fn with_track<R>(&self, f: impl FnOnce(&mut OggTrack) -> R) -> Option<R> {
        self.with(|_, e| match &mut e.kind {
            Kind::Ogg(t) => Some(f(t)),
            Kind::Raw(_) => None,
        })
        .flatten()
    }

    /// The requests to act on now (each handed out once).
    pub fn take_requests(&self) -> Vec<StreamRequest> {
        self.with_track(|t| t.take_requests()).unwrap_or_default()
    }

    /// Waits for the next requests; None once the stream has been stopped or closed (or the
    /// engine is gone): the application's request loop ends there. A stream that played to its end
    /// (or failed) keeps waiting, because a seek - a replay, a scrub back, a timeline seek - asks
    /// for more; call [`stop`](Self::stop) or [`close`](Self::close) when it is done with.
    pub fn next_requests(&self) -> NextRequests {
        NextRequests { inner: self.inner.clone(), id: self.id }
    }

    /// The answer to [`StreamRequest::FetchRange`] `id`: the `FilePart`'s fields (`start`,
    /// `bytes`, `total_size`, `etag`).
    pub fn provide_range(&self, id: RequestId, start: u64, bytes: &[u8], total_size: u64, etag: Option<&str>) {
        self.with_track(|t| t.provide_range(id, start, bytes, total_size, etag));
    }

    /// A ranged read failed (the server refused, or answered the whole file): the stream fails
    /// with `reason`.
    pub fn range_failed(&self, id: RequestId, reason: &str) {
        self.with_track(|t| t.range_failed(id, reason));
    }

    /// The answer to [`StreamRequest::StreamFrom`] `id` has arrived with this ETag (the
    /// platform client's `ByteStream::etag()`): call it before [`pump`](Self::pump). The ETag is
    /// compared with the one the stream learned from its earlier answers, so a file replaced on
    /// the server between the ranged reads and a download, or between two downloads (a loop
    /// pass, a seek), is noticed: the stream plans again when nothing of it has been decoded yet,
    /// and otherwise fails with [`crate::seek::SeekError::FileChanged`] ("the file changed
    /// between two requests", a [`TrackEvent::Failed`] event). False when the download is not
    /// wanted (stop it).
    pub fn stream_answered(&self, id: RequestId, etag: Option<&str>) -> bool {
        self.with_track(|t| t.stream_answered(id, etag)).unwrap_or(false)
    }

    /// The next piece of the download for [`StreamRequest::StreamFrom`] `id`. False when that
    /// download is no longer wanted (stop it).
    pub fn push(&self, id: RequestId, bytes: &[u8]) -> bool {
        self.with_track(|t| t.push_bytes(id, bytes)).unwrap_or(false)
    }

    /// The download for `id` has ended (completely, or broken off): its bytes are all in. (About
    /// one download only; to silence the stream, [`stop`](Self::stop) it.)
    pub fn end_of_bytes(&self, id: RequestId) {
        self.with_track(|t| t.end_of_bytes(id));
    }

    /// True while the download for `id` should go on delivering now: it is still wanted, and
    /// fewer than [`StreamOptions::max_pending_bytes`] of its bytes wait to be decoded. (The
    /// stream is not kept in memory: a reader that holds back while this is false lets the
    /// network do the waiting.)
    pub fn wants_bytes(&self, id: RequestId) -> bool {
        self.with(|_, e| {
            let limit = e.options.max_pending_bytes.max(4096);
            match &e.kind {
                Kind::Ogg(t) => t.pending_bytes(id).is_some_and(|held| held < limit),
                Kind::Raw(_) => false,
            }
        })
        .unwrap_or(false)
    }

    /// True while the download for `id` is still wanted at all.
    pub fn is_wanted(&self, id: RequestId) -> bool {
        self.with_track(|t| t.pending_bytes(id).is_some()).unwrap_or(false)
    }

    /// Feeds the download for [`StreamRequest::StreamFrom`] `id` from `next` - any async source
    /// of pieces, such as the platform client's `ByteStream` (`async || body.next().await`) -
    /// until it ends, the download is no longer wanted, or it fails (the source's error is
    /// returned, and the stream ends early: what arrived plays). Holds back while enough bytes
    /// wait to be decoded.
    pub async fn pump<E>(&self, id: RequestId, mut next: impl AsyncFnMut() -> Option<Result<Vec<u8>, E>>) -> Result<(), E> {
        loop {
            while self.is_wanted(id) && !self.wants_bytes(id) {
                js::sleep_ms(20).await;
            }
            if !self.is_wanted(id) {
                return Ok(());
            }
            match next().await {
                Some(Ok(bytes)) => {
                    if !self.push(id, &bytes) {
                        return Ok(());
                    }
                }
                Some(Err(error)) => {
                    self.end_of_bytes(id);
                    return Err(error);
                }
                None => {
                    self.end_of_bytes(id);
                    return Ok(());
                }
            }
        }
    }

    /// Moves to `seconds` into the track, heard as soon as it is ready (a user's seek).
    pub fn seek(&self, seconds: f64) {
        self.seek_with(seconds, TrackStart::WhenReady);
    }

    /// Moves to `seconds` into the track, heard from `start` (a timeline time keeps it in step:
    /// what arrives late is skipped, or the timeline waits under the waiting policy).
    pub fn seek_with(&self, seconds: f64, start: TrackStart) {
        self.with(|i, e| {
            if e.stopped {
                return;
            }
            let play_time = i.output_time();
            if let Kind::Ogg(t) = &mut e.kind {
                let cut = t.seek(seconds, start, play_time);
                // The old position fades out where the new one begins (or now), and the new one
                // fades in.
                let at = i.timeline.audio_time_for(cut.at).unwrap_or(0.0).max(i.cut_start());
                i.cut_entry(e, Some(cut.generation), at, true);
                e.waiting_pieces.retain(|p| p.generation > cut.generation);
            }
        });
    }

    /// Changes the loop from now on.
    pub fn set_looping(&self, looping: TrackLoop) {
        self.with(|_, e| {
            e.options.track.looping = looping;
            if let Kind::Ogg(t) = &mut e.kind {
                t.set_looping(looping);
            }
        });
    }

    /// The track's length in seconds, when known.
    pub fn duration(&self) -> Option<f64> {
        self.with_track(|t| t.duration()).flatten()
    }

    /// The position in the track being heard now, in seconds (loops taken into account); None
    /// before its first sample is scheduled.
    pub fn position(&self) -> Option<f64> {
        self.with(|i, e| {
            let heard = i.now();
            let looping = e.options.track.looping;
            match &e.kind {
                Kind::Ogg(t) => {
                    let start = t.start_time()?;
                    Some(looping.position_after(t.start_target() + (heard - start).max(0.0), t.duration()))
                }
                Kind::Raw(_) => None,
            }
        })
        .flatten()
    }

    /// Seconds of the track decoded and waiting ahead of what is being put into the output now
    /// (the buffer-ahead amount once the download keeps up; 0 while starved) - held and
    /// processed together.
    pub fn queued_ahead(&self) -> f64 {
        self.with(|i, e| match &e.kind {
            Kind::Ogg(t) => t.queued_ahead(i.output_time()),
            Kind::Raw(_) => 0.0,
        })
        .unwrap_or(0.0)
    }

    /// Seconds of the track processed (hook, resampler, analysis) and handed over or about to
    /// be, ahead of what is being put into the output now: about the schedule-ahead time.
    pub fn processed_ahead(&self) -> f64 {
        self.with(|i, e| match &e.kind {
            Kind::Ogg(t) => t.processed_ahead(i.output_time()),
            Kind::Raw(_) => 0.0,
        })
        .unwrap_or(0.0)
    }

    /// How many requests (ranged reads and downloads) the stream has made so far.
    pub fn requests_made(&self) -> u64 {
        self.with_track(|t| t.requests_made()).unwrap_or(0)
    }

    /// The track's comments (title, artist, ...), once its headers are read.
    pub fn comments(&self) -> Vec<(String, String)> {
        self.with_track(|t| t.comments()).unwrap_or_default()
    }
}

impl RawStream {
    common_stream_methods!();

    fn with_track<R>(&self, f: impl FnOnce(&mut RawTrack) -> R) -> Option<R> {
        self.with(|_, e| match &mut e.kind {
            Kind::Raw(t) => Some(f(t)),
            Kind::Ogg(_) => None,
        })
        .flatten()
    }

    /// The next samples, one vector per channel.
    pub fn push(&self, channels: Vec<Vec<f32>>) -> Result<(), AudioError> {
        self.with_track(|t| t.push(channels).map_err(AudioError::from)).unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
    }

    /// The next samples, interleaved.
    pub fn push_interleaved(&self, samples: &[f32]) -> Result<(), AudioError> {
        self.with_track(|t| t.push_interleaved(samples).map_err(AudioError::from)).unwrap_or(Err(AudioError::UnknownName("stream".to_string())))
    }

    /// No more samples will come: what was pushed PLAYS OUT, then the stream ends. NOT a stop: to
    /// silence the stream now, [`stop`](Self::stop) it (or [`close`](Self::close) it).
    pub fn finish_input(&self) {
        self.with_track(|t| t.finish_input());
    }

    /// How many seconds of samples the stream can take now: up to the buffer-ahead time
    /// ([`TrackOptions::buffer_ahead`]) ahead of what is being put out (0: full, input
    /// finished, ended, or fed by a pulled source). Push while it is above 0.
    pub fn wants_seconds(&self) -> f64 {
        self.with(|i, e| match &e.kind {
            Kind::Raw(t) => t.wants_seconds(i.output_time()),
            Kind::Ogg(_) => 0.0,
        })
        .unwrap_or(0.0)
    }

    /// The timeline time up to which the stream wants samples pushed (what is being put out now
    /// plus the buffer-ahead time); None when it wants none. Push until
    /// [`pushed_until`](Self::pushed_until) reaches it. What is pushed is heard in order, so a
    /// change of what the application makes is heard only after what it pushed before: for sound
    /// that must answer changes quickly, lower the buffer-ahead time or use a pulled source
    /// ([`set_source`](Self::set_source)).
    pub fn wants_until(&self) -> Option<f64> {
        self.with(|i, e| match &e.kind {
            Kind::Raw(t) => t.wants_until(i.output_time()),
            Kind::Ogg(_) => None,
        })
        .flatten()
    }

    /// The timeline time up to which samples have been given (pushed or pulled).
    pub fn pushed_until(&self) -> f64 {
        self.with(|i, e| match &e.kind {
            Kind::Raw(t) => t.pushed_until(i.output_time()),
            Kind::Ogg(_) => i.output_time(),
        })
        .unwrap_or(0.0)
    }

    /// Seconds given (pushed or pulled) and not yet put out.
    pub fn queued_ahead(&self) -> f64 {
        self.with(|i, e| match &e.kind {
            Kind::Raw(t) => t.queued_ahead(i.output_time()),
            Kind::Ogg(_) => 0.0,
        })
        .unwrap_or(0.0)
    }

    /// Sets (None: removes) a PULLED source of the stream's samples ([`SampleSource`]): the
    /// stream asks it for the next samples only the schedule-ahead time
    /// ([`TrackOptions::schedule_ahead`], 0.3 s by default) before they are heard, so a change of
    /// what it makes is heard about that soon. Use it instead of pushing. The source runs on the
    /// page's main thread, inside the engine's update: it must not call the engine.
    pub fn set_source(&self, source: Option<Box<dyn SampleSource>>) {
        self.with_track(|t| t.set_source(source));
    }
}

/// The future of [`OggStream::next_requests`].
pub struct NextRequests {
    inner: Weak<RefCell<Inner>>,
    id: u64,
}

impl Future for NextRequests {
    type Output = Option<Vec<StreamRequest>>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Some(inner) = self.inner.upgrade() else {
            return Poll::Ready(None);
        };
        let Ok(mut i) = inner.try_borrow_mut() else {
            cx.waker().wake_by_ref();
            return Poll::Pending;
        };
        let Some(entry) = i.streams.get_mut(&self.id) else {
            return Poll::Ready(None);
        };
        let requests = match &mut entry.kind {
            Kind::Ogg(t) => t.take_requests(),
            Kind::Raw(_) => return Poll::Ready(None),
        };
        if !requests.is_empty() {
            return Poll::Ready(Some(requests));
        }
        // A stream that has ENDED (or failed) keeps its request loop: a seek (a replay, a scrub
        // back, a timeline seek) brings new requests into it. Only a stopped or closed stream ends
        // the loop.
        if entry.stopped {
            return Poll::Ready(None);
        }
        entry.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}
