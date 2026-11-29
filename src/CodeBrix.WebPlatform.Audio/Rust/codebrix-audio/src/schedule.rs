//! The scheduling ledger of one streamed track: it turns a run of pieces (already at the output
//! rate) into EXACT start times on the timeline, from the running SAMPLE COUNT - piece `n` starts
//! at `start_time + samples_before_it / sample_rate`, computed from the integer count each time,
//! never from accumulated floating-point seconds - and keeps the books of what is queued.
//!
//! - It knows how much is queued ahead of the play position ([`Ledger::queued_ahead`]) and
//!   whether more should be decoded ([`Ledger::wants_more`], against the buffer-ahead option).
//! - It releases pieces for scheduling a little before they are due ([`Ledger::update`], the
//!   schedule-ahead option), and DISCARDS AS PLAYED: a released piece leaves the ledger (the caller
//!   owns it), and the record of a released piece goes once its end has played. Nothing is kept
//!   behind the play position.
//! - It detects an UNDERRUN (nothing queued at the play position) and applies the track's policy:
//!   [`UnderrunPolicy::RunOn`] (the default: the timeline runs on, the track is silent, and when
//!   its samples arrive the part that is already late is skipped, so it rejoins in position) or
//!   [`UnderrunPolicy::WaitForTrack`] (the ledger asks for the timeline to stop before the queue
//!   runs dry, and says when it may resume).

use std::collections::VecDeque;

use crate::pcm::PcmPiece;

/// What happens when a streamed track runs out of samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnderrunPolicy {
    /// The timeline runs on; the track is silent until its samples arrive, then rejoins in
    /// position (what it missed is skipped). Effects and graphics never stall for one stream.
    #[default]
    RunOn,
    /// The timeline waits for this track: the ledger asks for it to stop
    /// ([`LedgerEvent::TimelineMustWait`]) before the queue runs dry, and to resume
    /// ([`LedgerEvent::TimelineMayResume`]) once enough is queued again.
    WaitForTrack,
}

/// The ledger's settings. Times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LedgerOptions {
    /// The output sample rate (the audio context's).
    pub sample_rate: u32,
    /// How much to keep decoded ahead of the play position (held, and processed).
    pub buffer_ahead: f64,
    /// How long before it is heard a piece is processed (by the pipeline: hook, resampler,
    /// analysis) and released for scheduling.
    pub schedule_ahead: f64,
    /// Under [`UnderrunPolicy::RunOn`], the least time between the play position and the start of
    /// a late piece's first sample (a piece cannot be started in the past).
    pub start_margin: f64,
    /// Under [`UnderrunPolicy::WaitForTrack`], the queue length below which the timeline must wait.
    pub wait_below: f64,
    /// Under [`UnderrunPolicy::WaitForTrack`], the queue length at which the timeline may resume.
    pub resume_at: f64,
    /// The underrun policy.
    pub policy: UnderrunPolicy,
}

impl LedgerOptions {
    /// The defaults for an output rate: 4 s ahead, processed and released 0.3 s before due
    /// ([`DEFAULT_SCHEDULE_AHEAD`]), 20 ms margin, wait below 0.1 s, resume at 1 s, run on.
    pub fn new(sample_rate: u32) -> LedgerOptions {
        LedgerOptions { sample_rate, buffer_ahead: 4.0, schedule_ahead: DEFAULT_SCHEDULE_AHEAD, start_margin: 0.02, wait_below: 0.1, resume_at: 1.0, policy: UnderrunPolicy::RunOn }
    }
}

/// The default schedule-ahead time (seconds): how long before it is heard a stream's audio is
/// processed (the hook, the resampler, the analysis) and handed to the browser. Short, so that a
/// change of a hook's parameters, or of what a generator makes, is heard within about this time;
/// long enough for a frame or two of the page's main thread being late. (A main-thread stall
/// longer than this is an underrun, handled by the stream's underrun policy.)
pub const DEFAULT_SCHEDULE_AHEAD: f64 = 0.3;

impl LedgerOptions {
    /// The same settings with everything processed and handed over as far ahead as it is held -
    /// the long schedule-ahead time (the most protection against main-thread stalls; a hook's
    /// change heard only after the buffer-ahead time).
    pub fn processed_as_held(mut self) -> LedgerOptions {
        self.schedule_ahead = self.buffer_ahead;
        self
    }
}

/// A piece released for scheduling.
#[derive(Clone, Debug, PartialEq)]
pub struct ScheduledPiece {
    /// The ledger's id for it (unique per ledger).
    pub id: u64,
    /// The samples; `samples.position` is the stream position (output-rate samples since the
    /// track started).
    pub samples: PcmPiece,
    /// The timeline time at which its first sample is to be heard.
    pub time: f64,
}

impl ScheduledPiece {
    /// The part of this piece heard from timeline time `at` on, timed where it was: what a
    /// stream PAUSED at `at` keeps of a piece it had handed over, to hand it over again when it
    /// resumes (moved by the pause's length). Exact to the sample: its first sample is the one
    /// heard at `at` (to the nearest sample; the whole piece when `at` is before it), its time
    /// that sample's. None when the piece is over by `at` (or `at` is not a number).
    ///
    /// ```
    /// use codebrix_audio::pcm::PcmPiece;
    /// use codebrix_audio::schedule::ScheduledPiece;
    ///
    /// let piece = ScheduledPiece { id: 1, samples: PcmPiece::new(4800, 48000, vec![vec![0.0; 4800]]), time: 2.0 };
    /// let kept = piece.heard_from(2.025).unwrap();
    /// assert_eq!((kept.samples.position, kept.samples.frames(), kept.time), (6000, 3600, 2.025));
    /// assert!(piece.heard_from(2.1).is_none(), "over by then");
    /// assert_eq!(piece.heard_from(1.0), Some(piece.clone()), "not begun: all of it");
    /// ```
    pub fn heard_from(&self, at: f64) -> Option<ScheduledPiece> {
        if !at.is_finite() {
            return None;
        }
        let frames = self.samples.frames();
        let rate = self.samples.sample_rate as f64;
        if rate <= 0.0 || frames == 0 {
            return None;
        }
        let skip = ((at - self.time) * rate).round().max(0.0);
        if skip >= frames as f64 {
            return None;
        }
        let skip = skip as usize;
        let mut kept = self.clone();
        kept.samples.trim_front(skip);
        kept.time = self.time + skip as f64 / rate;
        Some(kept)
    }

    /// The same piece heard `by` seconds later (a paused stream's pieces when it resumes).
    pub fn moved_by(&self, by: f64) -> ScheduledPiece {
        let mut moved = self.clone();
        if by.is_finite() {
            moved.time += by;
        }
        moved
    }
}

/// Something the caller acts on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LedgerEvent {
    /// Nothing is queued at the play position (stream position given).
    Underrun {
        /// The stream position at which the samples ran out.
        position: u64,
    },
    /// Samples are queued again after an underrun; `skipped` samples were too late and were
    /// skipped (always 0 under [`UnderrunPolicy::WaitForTrack`]).
    Recovered {
        /// The stream position of the first sample after the underrun.
        position: u64,
        /// Samples skipped because they arrived too late.
        skipped: u64,
    },
    /// [`UnderrunPolicy::WaitForTrack`]: stop the timeline now; the queue is about to run dry.
    TimelineMustWait,
    /// [`UnderrunPolicy::WaitForTrack`]: enough is queued again; the timeline may resume.
    TimelineMayResume,
    /// The last sample of the track has played.
    Ended,
}

/// How the track's buffer stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BufferState {
    /// Samples are queued at the play position.
    Playing,
    /// Nothing is queued at the play position (an underrun); the track is silent.
    Starved,
    /// [`UnderrunPolicy::WaitForTrack`]: the timeline is asked to wait for this track.
    Waiting,
    /// The track has played to its end.
    Ended,
}

/// The ledger of one streamed track.
#[derive(Clone, Debug)]
pub struct Ledger {
    options: LedgerOptions,
    start_time: f64,
    queued_end: u64,
    pending: VecDeque<PcmPiece>,
    released: VecDeque<(u64, u64, u64)>,
    next_id: u64,
    source_ended: bool,
    starved: bool,
    waiting: bool,
    ended: bool,
    skipped: u64,
    events: Vec<LedgerEvent>,
}

impl Ledger {
    /// A ledger whose stream position 0 is heard at timeline time `start_time`.
    pub fn new(options: LedgerOptions, start_time: f64) -> Ledger {
        Ledger {
            options,
            start_time,
            queued_end: 0,
            pending: VecDeque::new(),
            released: VecDeque::new(),
            next_id: 1,
            source_ended: false,
            starved: false,
            waiting: false,
            ended: false,
            skipped: 0,
            events: Vec::new(),
        }
    }

    /// The settings.
    pub fn options(&self) -> &LedgerOptions {
        &self.options
    }

    /// The timeline time at which stream position 0 is heard.
    pub fn start_time(&self) -> f64 {
        self.start_time
    }

    /// Moves every time of the ledger by `by` seconds of timeline time (the timeline jumped and
    /// the stream is to carry on where it is: what it schedules from now on keeps its place on the
    /// audio clock).
    pub fn shift(&mut self, by: f64) {
        if by.is_finite() {
            self.start_time += by;
        }
    }

    /// The timeline time at which stream position `position` is heard, from the integer count.
    pub fn time_of(&self, position: u64) -> f64 {
        self.start_time + position as f64 / self.options.sample_rate as f64
    }

    /// The stream position heard at timeline time `time` (whole samples, rounded down; 0 before
    /// the start).
    pub fn position_at(&self, time: f64) -> u64 {
        let samples = (time - self.start_time) * self.options.sample_rate as f64;
        if samples <= 0.0 {
            0
        } else {
            samples.floor() as u64
        }
    }

    /// The stream position just after the last sample queued.
    pub fn queued_end(&self) -> u64 {
        self.queued_end
    }

    /// Samples skipped so far because they arrived too late.
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    /// The samples held and not yet released, per channel (what the ledger's memory holds).
    pub fn held_frames(&self) -> usize {
        self.pending.iter().map(PcmPiece::frames).sum()
    }

    /// Appends samples (one vector per channel, at the output rate) after the last ones queued.
    pub fn push(&mut self, channels: Vec<Vec<f32>>) {
        let piece = PcmPiece::new(self.queued_end, self.options.sample_rate, channels);
        if piece.is_empty() {
            return;
        }
        self.queued_end = piece.end_position();
        self.pending.push_back(piece);
    }

    /// Says that no more samples will be pushed (the track's end).
    pub fn end_of_stream(&mut self) {
        self.source_ended = true;
    }

    /// Stops waiting for good: the policy becomes [`UnderrunPolicy::RunOn`] (the engine's limit on
    /// how long one stream may hold the timeline). A ledger that was asking the timeline to wait
    /// says it may resume ([`LedgerEvent::TimelineMayResume`]); from then on it runs on through an
    /// underrun and rejoins in position. Nothing changes under [`UnderrunPolicy::RunOn`].
    pub fn give_up_waiting(&mut self) {
        if self.options.policy != UnderrunPolicy::WaitForTrack {
            return;
        }
        self.options.policy = UnderrunPolicy::RunOn;
        if self.waiting {
            self.waiting = false;
            self.events.push(LedgerEvent::TimelineMayResume);
        }
    }

    /// True once [`end_of_stream`](Self::end_of_stream) was called.
    pub fn source_ended(&self) -> bool {
        self.source_ended
    }

    /// Seconds queued ahead of timeline time `play_time` (0 when nothing is).
    pub fn queued_ahead(&self, play_time: f64) -> f64 {
        let play = self.position_at(play_time);
        self.queued_end.saturating_sub(play) as f64 / self.options.sample_rate as f64
    }

    /// True while less than the buffer-ahead amount is queued and the track has not ended: decode
    /// more.
    pub fn wants_more(&self, play_time: f64) -> bool {
        !self.source_ended && self.queued_ahead(play_time) < self.options.buffer_ahead
    }

    /// How the buffer stands at timeline time `play_time`.
    pub fn state(&self, play_time: f64) -> BufferState {
        if self.ended || (self.source_ended && self.position_at(play_time) >= self.queued_end && play_time >= self.start_time) {
            BufferState::Ended
        } else if self.waiting {
            BufferState::Waiting
        } else if self.position_at(play_time) >= self.queued_end && play_time >= self.start_time {
            BufferState::Starved
        } else {
            BufferState::Playing
        }
    }

    /// The per-frame call: forgets what has played, detects underruns and recoveries (see
    /// [`take_events`](Self::take_events)), and returns the pieces due for scheduling within the
    /// schedule-ahead time, with their exact timeline times.
    pub fn update(&mut self, play_time: f64) -> Vec<ScheduledPiece> {
        self.update_with(play_time, self.options.schedule_ahead, 0.0)
    }

    /// As [`update`](Self::update), releasing what is due within `ahead` seconds, and with
    /// `upstream` seconds of samples on their way that are not queued here yet (held before the
    /// ledger: the waiting policy counts them as queued, since they will be queued in time).
    pub fn update_with(&mut self, play_time: f64, ahead: f64, upstream: f64) -> Vec<ScheduledPiece> {
        let rate = self.options.sample_rate as f64;
        let play = self.position_at(play_time);
        let started = play_time >= self.start_time;
        while let Some(&(_, _, end)) = self.released.front() {
            if end <= play && started {
                self.released.pop_front();
            } else {
                break;
            }
        }
        if self.ended {
            return Vec::new();
        }
        if self.source_ended && started && play >= self.queued_end {
            self.ended = true;
            self.pending.clear();
            self.events.push(LedgerEvent::Ended);
            return Vec::new();
        }
        let queued = self.queued_end.saturating_sub(play) as f64 / rate + upstream.max(0.0);
        match self.options.policy {
            UnderrunPolicy::WaitForTrack => {
                // Also before the start: a track whose start comes within the wait threshold with
                // too little queued stops the timeline there, so it begins on time, not late.
                let near_start = started || play_time + self.options.wait_below >= self.start_time;
                if !self.waiting && near_start && !self.source_ended && queued < self.options.wait_below {
                    self.waiting = true;
                    self.events.push(LedgerEvent::TimelineMustWait);
                }
                if self.waiting && (queued >= self.options.resume_at || self.source_ended) {
                    self.waiting = false;
                    self.events.push(LedgerEvent::TimelineMayResume);
                }
            }
            UnderrunPolicy::RunOn => {
                if started && !self.starved && play >= self.queued_end {
                    self.starved = true;
                    self.events.push(LedgerEvent::Underrun { position: self.queued_end });
                }
                if started {
                    // Late samples are skipped: the track rejoins in position. After an underrun
                    // the first sample kept is at least the start margin ahead, so it can still be
                    // started exactly on time; otherwise only samples already past are skipped.
                    let margin = if self.starved { (self.options.start_margin * rate).ceil() as u64 } else { 0 };
                    let earliest = play + margin;
                    let mut skipped_now = 0;
                    while let Some(front) = self.pending.front_mut() {
                        if front.position >= earliest {
                            break;
                        }
                        if front.end_position() <= earliest {
                            skipped_now += front.frames() as u64;
                            self.pending.pop_front();
                        } else {
                            let cut = (earliest - front.position) as usize;
                            skipped_now += cut as u64;
                            front.trim_front(cut);
                        }
                    }
                    self.skipped += skipped_now;
                    if self.starved {
                        if let Some(front) = self.pending.front() {
                            self.starved = false;
                            self.events.push(LedgerEvent::Recovered { position: front.position, skipped: skipped_now });
                        }
                    }
                }
            }
        }
        if self.waiting {
            return Vec::new();
        }
        let horizon = play_time + ahead.max(0.0);
        let mut due = Vec::new();
        while let Some(front) = self.pending.front() {
            if self.time_of(front.position) > horizon {
                break;
            }
            let Some(piece) = self.pending.pop_front() else {
                break;
            };
            let id = self.next_id;
            self.next_id += 1;
            self.released.push_back((id, piece.position, piece.end_position()));
            due.push(ScheduledPiece { id, time: self.time_of(piece.position), samples: piece });
        }
        due
    }

    /// The events since the last call, in order.
    pub fn take_events(&mut self) -> Vec<LedgerEvent> {
        std::mem::take(&mut self.events)
    }

    /// The ids of released pieces that have not finished playing at timeline time `play_time` -
    /// those the caller must stop when the track is stopped or moved.
    pub fn playing_ids(&self, play_time: f64) -> Vec<u64> {
        let play = self.position_at(play_time);
        self.released.iter().filter(|(_, _, end)| *end > play).map(|(id, _, _)| *id).collect()
    }

    /// Starts again (after a seek, or a new track): forgets everything queued, and puts stream
    /// position 0 at timeline time `start_time`. Returns the ids of released pieces, which the
    /// caller stops.
    pub fn restart(&mut self, start_time: f64) -> Vec<u64> {
        let ids = self.released.iter().map(|(id, _, _)| *id).collect();
        let next_id = self.next_id;
        *self = Ledger::new(self.options, start_time);
        self.next_id = next_id;
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_stream_keeps_exactly_the_samples_after_the_pause() {
        let samples: Vec<f32> = (0..4800).map(|i| i as f32).collect();
        let piece = ScheduledPiece { id: 7, samples: PcmPiece::new(96_000, 48_000, vec![samples.clone(), samples]), time: 10.0 };
        let kept = piece.heard_from(10.05).unwrap();
        assert_eq!(kept.samples.position, 96_000 + 2400);
        assert_eq!(kept.samples.channels[1][0], 2400.0, "the sample heard at the pause comes first");
        assert_eq!(kept.samples.frames(), 2400);
        assert_eq!(kept.time, 10.05);
        let moved = kept.moved_by(3.5);
        assert_eq!((moved.time, moved.samples.position), (13.55, kept.samples.position), "later, the same samples");
        // Half a sample rounds to the nearest; the last sample is kept up to its own time.
        assert_eq!(piece.heard_from(10.0 + 0.4 / 48_000.0).unwrap().samples.frames(), 4800);
        assert_eq!(piece.heard_from(10.0 + 4799.0 / 48_000.0).unwrap().samples.frames(), 1);
        assert!(piece.heard_from(10.1).is_none());
        assert!(piece.heard_from(f64::NAN).is_none());
        assert_eq!(piece.moved_by(f64::NAN), piece);
    }

    fn samples(frames: usize) -> Vec<Vec<f32>> {
        vec![vec![0.25; frames], vec![-0.25; frames]]
    }

    fn options() -> LedgerOptions {
        let mut options = LedgerOptions::new(48000);
        options.schedule_ahead = 0.25;
        options
    }

    #[test]
    fn start_times_come_from_the_sample_count_and_join_exactly() {
        let mut options = options();
        options.schedule_ahead = 1000.0;
        let mut ledger = Ledger::new(options, 10.0);
        let sizes = [1, 1023, 4096, 7, 48000, 333];
        for size in sizes {
            ledger.push(samples(size));
        }
        let due = ledger.update(10.0);
        let mut position = 0;
        for piece in &due {
            assert_eq!(piece.samples.position, position);
            assert_eq!(piece.time, 10.0 + position as f64 / 48000.0);
            position = piece.samples.end_position();
        }
        assert_eq!(position, sizes.iter().sum::<usize>() as u64);
    }

    #[test]
    fn a_million_pieces_later_the_time_is_still_exact() {
        let ledger = Ledger::new(options(), 0.1);
        let position = 1_000_000u64 * 1024;
        assert_eq!(ledger.time_of(position), 0.1 + position as f64 / 48000.0);
    }

    #[test]
    fn pieces_are_released_only_within_the_schedule_ahead_time() {
        let mut ledger = Ledger::new(options(), 0.0);
        for _ in 0..10 {
            ledger.push(samples(4800));
        }
        let due = ledger.update(0.0);
        assert_eq!(due.len(), 3, "the pieces at 0, 0.1 and 0.2 s");
        assert_eq!(ledger.held_frames(), 7 * 4800);
        assert!((ledger.queued_ahead(0.0) - 1.0).abs() < 1e-9);
        assert!(ledger.wants_more(0.0));
        let due = ledger.update(0.25);
        assert_eq!(due.len(), 3, "the pieces at 0.3, 0.4 and 0.5 s");
        assert_eq!(due[0].samples.position, 3 * 4800);
    }

    #[test]
    fn played_pieces_are_forgotten() {
        let mut ledger = Ledger::new(options(), 0.0);
        ledger.push(samples(4800));
        ledger.push(samples(4800));
        let due = ledger.update(0.0);
        assert_eq!(ledger.playing_ids(0.0), due.iter().map(|p| p.id).collect::<Vec<_>>());
        ledger.update(0.15);
        assert_eq!(ledger.playing_ids(0.15), vec![due[1].id]);
    }

    #[test]
    fn running_on_an_underrun_skips_the_late_samples_and_rejoins_in_position() {
        let mut ledger = Ledger::new(options(), 0.0);
        ledger.push(samples(4800));
        ledger.update(0.0);
        assert!(ledger.take_events().is_empty());
        ledger.update(0.2);
        assert_eq!(ledger.take_events(), vec![LedgerEvent::Underrun { position: 4800 }]);
        assert_eq!(ledger.state(0.2), BufferState::Starved);
        // The rest arrives late: 0.1 s .. 0.6 s of the track, at play time 0.3.
        ledger.push(samples(24000));
        let due = ledger.update(0.3);
        let margin = (0.02f64 * 48000.0).ceil() as u64;
        let earliest = (0.3f64 * 48000.0) as u64 + margin;
        assert_eq!(due[0].samples.position, earliest);
        assert_eq!(due[0].time, earliest as f64 / 48000.0);
        assert_eq!(ledger.take_events(), vec![LedgerEvent::Recovered { position: earliest, skipped: earliest - 4800 }]);
        assert_eq!(ledger.skipped(), earliest - 4800);
        assert_eq!(ledger.state(0.31), BufferState::Playing);
    }

    #[test]
    fn waiting_for_the_track_asks_the_timeline_to_stop_and_to_resume() {
        let mut options = options();
        options.policy = UnderrunPolicy::WaitForTrack;
        let mut ledger = Ledger::new(options, 0.0);
        ledger.push(samples(9600));
        ledger.update(0.0);
        assert!(ledger.take_events().is_empty());
        ledger.update(0.12);
        assert_eq!(ledger.take_events(), vec![LedgerEvent::TimelineMustWait]);
        assert_eq!(ledger.state(0.12), BufferState::Waiting);
        // The timeline stands at 0.12 while more arrives.
        ledger.push(samples(24000));
        assert!(ledger.update(0.12).is_empty(), "nothing is released while waiting");
        ledger.push(samples(24000));
        let due = ledger.update(0.12);
        assert_eq!(ledger.take_events(), vec![LedgerEvent::TimelineMayResume]);
        assert_eq!(due[0].samples.position, 9600, "nothing was skipped");
        assert_eq!(ledger.skipped(), 0);
    }

    #[test]
    fn the_end_is_reported_once_the_last_sample_has_played() {
        let mut ledger = Ledger::new(options(), 1.0);
        ledger.push(samples(4800));
        ledger.end_of_stream();
        assert!(!ledger.wants_more(1.0));
        ledger.update(1.0);
        ledger.update(1.05);
        assert!(ledger.take_events().is_empty());
        ledger.update(1.1);
        assert_eq!(ledger.take_events(), vec![LedgerEvent::Ended]);
        assert_eq!(ledger.state(1.2), BufferState::Ended);
    }

    #[test]
    fn nothing_starves_before_the_start_time() {
        let mut ledger = Ledger::new(options(), 5.0);
        ledger.update(1.0);
        assert!(ledger.take_events().is_empty());
        assert_eq!(ledger.state(1.0), BufferState::Playing);
    }

    #[test]
    fn restart_returns_the_pieces_to_stop_and_starts_counting_again() {
        let mut ledger = Ledger::new(options(), 0.0);
        ledger.push(samples(4800));
        let due = ledger.update(0.0);
        let stopped = ledger.restart(30.0);
        assert_eq!(stopped, vec![due[0].id]);
        assert_eq!(ledger.queued_end(), 0);
        ledger.push(samples(100));
        let again = ledger.update(30.0);
        assert!(again[0].id > due[0].id);
        assert_eq!(again[0].time, 30.0);
    }
}
