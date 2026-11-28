//! Loops of a streamed track, gapless, with nothing kept: whole-track loops and loop sections (an
//! intro that plays once, then a part from the loop start to the loop end that repeats).
//!
//! A streamed track is discarded as it plays, so each pass of a loop is decoded afresh: for a
//! long track, returning to the loop start is a seek (a ranged request). To stay gapless, the
//! feed asks for the next pass EARLY - [`FeedEvent::RequestLoopStart`], raised once per pass when
//! the decoded audio comes within the lead time of the loop end - as part of the normal buffering
//! ahead. The caller then starts a second decoder at the loop start (dropping what lies before it)
//! for that pass. Every piece is pushed with the number of the pass its decoder was started for
//! ([`TrackFeed::push`]); pieces of the next pass are held while the current pass is still being
//! pushed. The feed cuts the current pass exactly at the loop end ([`FeedEvent::PassComplete`]:
//! its decoder can stop) and joins the next pass right after it, so the output is ONE continuous
//! run of samples (the resampler after it never sees a join).
//!
//! Positions here are in the track's own sample rate: TRACK positions (where in the file) and
//! FEED positions (samples output since playback began, continuous across passes).

use std::collections::VecDeque;

use crate::pcm::PcmPiece;

/// The longest gap in a decoded stream filled with silence, in seconds; a longer one is taken as a
/// discontinuity and closed (the next samples follow at once).
pub const MAX_GAP_SECONDS: u64 = 1;

/// How a track loops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LoopMode {
    /// Plays once.
    #[default]
    Off,
    /// The whole track repeats: from its end back to its start.
    WholeTrack,
    /// The track plays from its start (the intro) to `end`, then the part from `start` to `end`
    /// repeats. Track positions in samples; `start < end`.
    Section {
        /// The loop start (track position).
        start: u64,
        /// The loop end (track position, exclusive).
        end: u64,
    },
}

/// A piece out of the feed.
#[derive(Clone, Debug, PartialEq)]
pub struct FedPiece {
    /// The samples; `samples.position` is the FEED position (continuous since playback began).
    pub samples: PcmPiece,
    /// The track position of the first sample.
    pub track_position: u64,
    /// The pass it belongs to (0 for the first).
    pub pass: u32,
}

/// Something the caller acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedEvent {
    /// Start decoding the next pass now: from `track_position` (the loop start, or 0 for a whole
    /// track loop), with samples before it dropped, and push its pieces with
    /// [`TrackFeed::push`], with this pass number.
    RequestLoopStart {
        /// Where the next pass begins.
        track_position: u64,
        /// The number of the next pass.
        pass: u32,
    },
    /// A pass reached its end: its decoder (and download) can stop; anything still pushed for it
    /// is dropped.
    PassComplete {
        /// The number of the pass.
        pass: u32,
    },
    /// A new pass began at this feed position.
    PassStarted {
        /// The number of the pass.
        pass: u32,
        /// The feed position of its first sample.
        feed_position: u64,
    },
    /// The track has ended (no loop, or the loop was turned off): nothing more will be fed.
    TrackEnded {
        /// The feed position just after the last sample.
        feed_position: u64,
    },
}

/// The loop logic of one streamed track.
#[derive(Clone, Debug)]
pub struct TrackFeed {
    mode: LoopMode,
    sample_rate: u32,
    lead: u64,
    track_end: Option<u64>,
    pass: u32,
    expected: u64,
    fed: u64,
    requested: bool,
    next_pass: VecDeque<PcmPiece>,
    next_pass_ended: bool,
    ended: bool,
    events: Vec<FeedEvent>,
    /// The feed position at which the current pass began (a pass that feeds nothing ends the loop).
    pass_began_at: u64,
}

impl TrackFeed {
    /// A feed for a track at `sample_rate` whose playback begins at track position `start` (0, or
    /// a seek target), looping as `mode` says, asking for the next pass `lead_seconds` before the
    /// loop end. `track_end` is the track's length in samples when known (from a seekable file's
    /// end); a whole-track loop needs it for the early request (without it, the next pass is asked
    /// for when the current one ends).
    pub fn new(mode: LoopMode, sample_rate: u32, lead_seconds: f64, start: u64, track_end: Option<u64>) -> TrackFeed {
        TrackFeed {
            mode,
            sample_rate,
            lead: (lead_seconds.max(0.0) * sample_rate as f64).round() as u64,
            track_end,
            pass: 0,
            expected: start,
            fed: 0,
            requested: false,
            next_pass: VecDeque::new(),
            next_pass_ended: false,
            ended: false,
            events: Vec::new(),
            pass_began_at: 0,
        }
        .fitted()
    }

    /// The loop fitted to the track's length once it is known: a section that begins at or after
    /// the end is no loop at all, one that ends after it ends there.
    fn fitted(mut self) -> TrackFeed {
        self.fit_mode();
        self
    }

    fn fit_mode(&mut self) {
        if let (LoopMode::Section { start, end }, Some(track_end)) = (self.mode, self.track_end) {
            self.mode = if start >= track_end { LoopMode::Off } else { LoopMode::Section { start, end: end.min(track_end) } };
        }
    }

    /// The track's sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The loop mode.
    pub fn mode(&self) -> LoopMode {
        self.mode
    }

    /// Changes the loop mode from now on (turning a loop off lets the current pass play to the
    /// track's end).
    pub fn set_mode(&mut self, mode: LoopMode) {
        self.mode = mode;
        self.fit_mode();
    }

    /// Tells the feed the track's length in samples, once known.
    pub fn set_track_end(&mut self, end: u64) {
        self.track_end = Some(end);
        self.fit_mode();
    }

    /// The current pass (0 for the first).
    pub fn pass(&self) -> u32 {
        self.pass
    }

    /// The feed position just after the last sample fed.
    pub fn feed_position(&self) -> u64 {
        self.fed
    }

    /// The track position of the next sample the current pass expects.
    pub fn track_position(&self) -> u64 {
        self.expected
    }

    /// True once the track has ended.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Where a pass of the loop begins (track position).
    pub fn loop_start(&self) -> u64 {
        match self.mode {
            LoopMode::Section { start, .. } => start,
            _ => 0,
        }
    }

    /// Where a pass ends (track position, exclusive): the loop end, or the track's end (None while
    /// unknown, or for a track that does not loop and whose end is not known).
    pub fn pass_end(&self) -> Option<u64> {
        match self.mode {
            LoopMode::Section { end, .. } => Some(end),
            _ => self.track_end,
        }
    }

    fn loops(&self) -> bool {
        self.mode != LoopMode::Off
    }

    /// The events since the last call, in order.
    pub fn take_events(&mut self) -> Vec<FeedEvent> {
        std::mem::take(&mut self.events)
    }

    /// Takes a decoded piece (positions are track positions) from the decoder started for `pass`
    /// (0 for the first; the number a [`FeedEvent::RequestLoopStart`] gave for the others), and
    /// returns what it adds to the continuous output: for the current pass, the piece cut at the
    /// pass end, a gap in the positions filled with silence, and - when it completes the pass - the
    /// next pass's pieces held so far. A piece of the next pass is held; a piece of a pass already
    /// complete is dropped.
    pub fn push(&mut self, pass: u32, piece: PcmPiece) -> Vec<FedPiece> {
        let mut out = Vec::new();
        if self.ended {
            return out;
        }
        if pass == self.pass {
            self.feed_current(piece, &mut out);
        } else if pass == self.pass + 1 && self.loops() {
            self.next_pass.push_back(piece);
        }
        out
    }

    /// The decoder started for `pass` has reached the end of the file. For the current pass that
    /// ends the pass (for a whole-track loop whose length was not known, that end is the pass end);
    /// for the next pass it is noted and takes effect when that pass is played. Returns what this
    /// completes.
    pub fn source_finished(&mut self, pass: u32) -> Vec<FedPiece> {
        let mut out = Vec::new();
        if self.ended {
            return out;
        }
        if pass == self.pass {
            if self.track_end.is_none() {
                self.track_end = Some(self.expected);
                self.fit_mode();
            }
            self.complete_pass(&mut out);
        } else if pass == self.pass + 1 {
            self.next_pass_ended = true;
        }
        out
    }

    fn feed_current(&mut self, mut piece: PcmPiece, out: &mut Vec<FedPiece>) {
        if piece.is_empty() {
            return;
        }
        let end = self.pass_end();
        // Drop what lies before the expected position (overlap), fill what lies between with
        // silence (a gap in the decoded stream).
        if piece.position < self.expected {
            let cut = (self.expected - piece.position) as usize;
            piece.trim_front(cut);
            if piece.is_empty() {
                return;
            }
        }
        if piece.position > self.expected {
            let mut gap = piece.position - self.expected;
            if let Some(end) = end {
                gap = gap.min(end.saturating_sub(self.expected));
            }
            if gap > self.sample_rate as u64 * MAX_GAP_SECONDS {
                // Not a gap but a discontinuity (a stream whose positions begin far above 0, a jump
                // in a damaged file): the piece follows at once, nothing is invented in between.
                self.expected = piece.position;
            } else if gap > 0 {
                let silence = PcmPiece::new(self.expected, piece.sample_rate, vec![vec![0.0; gap as usize]; piece.channel_count()]);
                self.emit(silence, out);
            }
        }
        if let Some(end) = end {
            if self.loops() || self.track_end.is_some() {
                piece.keep_positions(piece.position, end);
            }
        }
        if !piece.is_empty() {
            self.emit(piece, out);
        }
        self.check_lead();
        if let Some(end) = end {
            if self.expected >= end && (self.loops() || self.track_end.is_some()) {
                self.complete_pass(out);
            }
        }
    }

    fn emit(&mut self, mut piece: PcmPiece, out: &mut Vec<FedPiece>) {
        let track_position = piece.position;
        self.expected = piece.end_position();
        piece.position = self.fed;
        self.fed += piece.frames() as u64;
        out.push(FedPiece { samples: piece, track_position, pass: self.pass });
    }

    fn check_lead(&mut self) {
        if !self.loops() || self.requested {
            return;
        }
        if let Some(end) = self.pass_end() {
            if self.expected + self.lead >= end {
                self.requested = true;
                self.events.push(FeedEvent::RequestLoopStart { track_position: self.loop_start(), pass: self.pass + 1 });
            }
        }
    }

    fn complete_pass(&mut self, out: &mut Vec<FedPiece>) {
        self.events.push(FeedEvent::PassComplete { pass: self.pass });
        // A pass of a loop that fed nothing (its section lies outside what the file holds) would
        // start another empty pass for ever: the track ends instead.
        let empty_loop_pass = self.loops() && self.pass > 0 && self.fed == self.pass_began_at;
        if !self.loops() || empty_loop_pass {
            self.ended = true;
            self.events.push(FeedEvent::TrackEnded { feed_position: self.fed });
            return;
        }
        if !self.requested {
            // The end came before the lead time could be reached (end unknown, or a very short
            // loop): ask now.
            self.requested = true;
            self.events.push(FeedEvent::RequestLoopStart { track_position: self.loop_start(), pass: self.pass + 1 });
        }
        self.pass += 1;
        self.pass_began_at = self.fed;
        self.expected = self.loop_start();
        self.requested = false;
        self.events.push(FeedEvent::PassStarted { pass: self.pass, feed_position: self.fed });
        let held: Vec<PcmPiece> = self.next_pass.drain(..).collect();
        let held_ended = std::mem::take(&mut self.next_pass_ended);
        for piece in held {
            if self.ended {
                break;
            }
            let pass = self.pass;
            self.feed_current(piece, out);
            if self.pass != pass {
                // The held pieces ran past this pass's end too (a loop shorter than the lead
                // time): what remains of them is dropped; the next pass is asked for again.
                return;
            }
        }
        if held_ended {
            if self.track_end.is_none() {
                self.track_end = Some(self.expected);
                self.fit_mode();
            }
            self.complete_pass(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A "track" whose sample at position p has the value p (so joins can be read off).
    fn track_piece(start: u64, frames: usize) -> PcmPiece {
        PcmPiece::new(start, 1000, vec![(0..frames).map(|i| (start + i as u64) as f32).collect()])
    }

    fn values(pieces: &[FedPiece]) -> Vec<f32> {
        pieces.iter().flat_map(|p| p.samples.channels[0].clone()).collect()
    }

    fn assert_continuous(pieces: &[FedPiece], from: u64) {
        let mut at = from;
        for p in pieces {
            assert_eq!(p.samples.position, at);
            at = p.samples.end_position();
        }
    }

    #[test]
    fn without_a_loop_the_track_passes_through_and_ends() {
        let mut feed = TrackFeed::new(LoopMode::Off, 1000, 2.0, 0, None);
        let mut out = feed.push(0, track_piece(0, 300));
        out.extend(feed.push(0, track_piece(300, 200)));
        out.extend(feed.source_finished(0));
        assert_continuous(&out, 0);
        assert_eq!(values(&out), (0..500).map(|v| v as f32).collect::<Vec<_>>());
        assert_eq!(feed.take_events(), vec![FeedEvent::PassComplete { pass: 0 }, FeedEvent::TrackEnded { feed_position: 500 }]);
    }

    #[test]
    fn a_loop_section_plays_the_intro_once_and_repeats_the_section_gaplessly() {
        // Intro 0..400, loop 400..1000, lead 0.25 s = 250 samples.
        let mut feed = TrackFeed::new(LoopMode::Section { start: 400, end: 1000 }, 1000, 0.25, 0, Some(1200));
        let mut out = Vec::new();
        let mut events = Vec::new();
        for start in (0..1200).step_by(100) {
            out.extend(feed.push(0, track_piece(start, 100)));
            events.extend(feed.take_events());
            if events.iter().any(|e| matches!(e, FeedEvent::RequestLoopStart { .. })) && feed.pass() == 0 && start >= 700 {
                break;
            }
        }
        assert_eq!(events[0], FeedEvent::RequestLoopStart { track_position: 400, pass: 1 });
        // The second decoder starts at the loop start, while the first is still running.
        for start in (400..1000).step_by(150) {
            out.extend(feed.push(1, track_piece(start, 150)));
        }
        for start in (800..1200).step_by(100) {
            out.extend(feed.push(0, track_piece(start, 100)));
        }
        events.extend(feed.take_events());
        assert_continuous(&out, 0);
        let expected: Vec<f32> = (0..1000).chain(400..1000).map(|v| v as f32).collect();
        assert_eq!(values(&out), expected);
        assert!(events.contains(&FeedEvent::PassStarted { pass: 1, feed_position: 1000 }));
        // Pass 1 completed too (its pieces reached the loop end): pass 2 is under way and asked for.
        assert_eq!(feed.pass(), 2);
        assert!(events.contains(&FeedEvent::RequestLoopStart { track_position: 400, pass: 2 }));
    }

    #[test]
    fn a_whole_track_loop_asks_for_the_start_before_the_end() {
        let mut feed = TrackFeed::new(LoopMode::WholeTrack, 1000, 0.3, 0, Some(1000));
        feed.push(0, track_piece(0, 600));
        assert!(feed.take_events().is_empty());
        feed.push(0, track_piece(600, 100));
        assert_eq!(feed.take_events(), vec![FeedEvent::RequestLoopStart { track_position: 0, pass: 1 }]);
        feed.push(0, track_piece(700, 100));
        assert!(feed.take_events().is_empty(), "asked once per pass");
    }

    #[test]
    fn a_whole_track_loop_of_unknown_length_asks_at_the_end() {
        let mut feed = TrackFeed::new(LoopMode::WholeTrack, 1000, 0.3, 0, None);
        let mut out = feed.push(0, track_piece(0, 500));
        out.extend(feed.source_finished(0));
        assert_eq!(
            feed.take_events(),
            vec![FeedEvent::PassComplete { pass: 0 }, FeedEvent::RequestLoopStart { track_position: 0, pass: 1 }, FeedEvent::PassStarted { pass: 1, feed_position: 500 }]
        );
        out.extend(feed.push(1, track_piece(0, 500)));
        assert_continuous(&out, 0);
        assert_eq!(feed.pass_end(), Some(500));
    }

    #[test]
    fn overlaps_are_dropped_and_gaps_filled_with_silence() {
        let mut feed = TrackFeed::new(LoopMode::Off, 1000, 1.0, 100, None);
        let mut out = feed.push(0, track_piece(50, 100));
        out.extend(feed.push(0, track_piece(180, 20)));
        assert_continuous(&out, 0);
        let v = values(&out);
        assert_eq!(v.len(), 100);
        assert_eq!(v[0], 100.0);
        assert_eq!(v[49], 149.0);
        assert!(v[50..80].iter().all(|&x| x == 0.0));
        assert_eq!(v[80], 180.0);
        assert_eq!(out[0].track_position, 100);
    }

    #[test]
    fn a_seek_into_the_loop_section_starts_there() {
        let mut feed = TrackFeed::new(LoopMode::Section { start: 100, end: 300 }, 1000, 0.05, 250, Some(400));
        let mut out = feed.push(0, track_piece(250, 100));
        let events = feed.take_events();
        assert_eq!(events[0], FeedEvent::RequestLoopStart { track_position: 100, pass: 1 });
        assert_eq!(feed.pass(), 1, "the intro part ended at the loop end at once");
        out.extend(feed.push(1, track_piece(100, 50)));
        out.extend(feed.push(0, track_piece(350, 50)));
        out.extend(feed.push(1, track_piece(150, 10)));
        assert_continuous(&out, 0);
        let expected: Vec<f32> = (250..300).chain(100..160).map(|v| v as f32).collect();
        assert_eq!(values(&out), expected, "the old decoder's piece past the loop end is dropped");
    }

    #[test]
    fn turning_the_loop_off_lets_the_track_end() {
        let mut feed = TrackFeed::new(LoopMode::WholeTrack, 1000, 0.1, 0, Some(1000));
        feed.push(0, track_piece(0, 500));
        feed.set_mode(LoopMode::Off);
        let out = feed.push(0, track_piece(500, 500));
        assert_eq!(out.last().unwrap().samples.end_position(), 1000);
        assert!(feed.ended());
    }
}
