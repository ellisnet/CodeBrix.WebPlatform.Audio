//! A streamed track in every state, met by every timeline event - what the browser layer does to
//! a stream for each event, done here on the browser-free track:
//!
//! - audio starts: `OggTrack::audio_started` (the browser layer's `StreamEntry::audio_started`);
//! - pause, resume, an interruption that stops the timeline and its end, a hidden page that pauses
//!   with the picture: the timeline stands still while frames (updates) go on - `Rig::hold`;
//! - a seek (back, forward, before the start, past the end), and the audio clock taking the
//!   timeline over again after an interruption carried on with frame time (a move of 0): what was
//!   handed out is let go and `OggTrack::place_on_timeline` places the track again -
//!   `Rig::jump`;
//! - a rate change: the timeline runs faster or slower against the frames - `Rig::run` with a
//!   longer or shorter step (the browser layer changes the playing buffers' speed; the track
//!   counts in timeline time only);
//! - a hidden page that keeps playing: updates four times a second instead of every frame.
//!
//! THE MATRIX (stream state x timeline event -> the test that covers it; "timeline::" names a test
//! of src/timeline.rs; "browser" marks what only the browser layer does, proven by the samples'
//! self-tests in a browser):
//!
//! | state \ event | audio starts | pause / resume | seek back within | seek forward within | seek before start | seek past end | rate change | interruption / its end | page hidden / visible | engine dropped | cut: stop, close, stop-all (faded) | cut: seek (faded out, in) |
//! |---|---|---|---|---|---|---|---|---|---|---|---|---|
//! | not started | audio_starting_keeps_a_placed_stream_in_its_place (passed: joins in position; ahead: waits; when ready: begins) | a_pause_before_audio_starts_holds_the_placement (+ timeline::a_pause_before_audio_starts_holds_frame_time_too) | a_seek_before_audio_starts_is_kept_until_it_does | a_seek_before_audio_starts_is_kept_until_it_does | a_seek_before_audio_starts_is_kept_until_it_does | a_seek_before_audio_starts_is_kept_until_it_does | n/a (no update before audio starts; timeline::a_rate_change_timed_on_the_audio_clock_takes_effect_there_without_a_jump) | n/a (no interruption before audio starts) | as pause (a_pause_before_audio_starts_holds_the_placement) | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | waiting for data | audio_starting_keeps_a_placed_stream_in_its_place (unanswered) | the_timeline_standing_still_leaves_every_state_where_it_stands | a_seek_back_within_the_track_brings_every_state_into_step | a_seek_forward_within_the_track_brings_every_state_into_step | a_seek_before_the_start_makes_every_state_wait_for_it | a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back | every_state_is_timed_on_the_timeline_whatever_its_rate | the_timeline_standing_still_... (stops) / the_audio_clock_taking_over_again_places_every_state_again (carries on) | the_timeline_standing_still_... (pauses) / a_hidden_page_that_keeps_playing_feeds_every_state (keeps playing) | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | playing | n/a (nothing plays before audio starts) | the_timeline_standing_still_leaves_every_state_where_it_stands | a_seek_back_within_the_track_brings_every_state_into_step | a_seek_forward_within_the_track_brings_every_state_into_step | a_seek_before_the_start_makes_every_state_wait_for_it | a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back | every_state_is_timed_on_the_timeline_whatever_its_rate | as for waiting | as for waiting | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | underrun | n/a | the_timeline_standing_still_leaves_every_state_where_it_stands | a_seek_back_within_the_track_brings_every_state_into_step | a_seek_forward_within_the_track_brings_every_state_into_step | a_seek_before_the_start_makes_every_state_wait_for_it | a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back | every_state_is_timed_on_the_timeline_whatever_its_rate | as for waiting | as for waiting | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | ended | audio_starting_keeps_a_placed_stream_in_its_place (stays ended) | tracks_at_rest_ask_for_nothing_while_the_timeline_runs_stands_or_changes_rate | a_seek_back_within_the_track_brings_every_state_into_step (played out, and sought past its end) | n/a (an ended track lies behind the timeline: forward stays past its end) | a_seek_before_the_start_makes_every_state_wait_for_it | a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back | tracks_at_rest_ask_for_nothing_... | the_audio_clock_taking_over_again_places_every_state_again | tracks_at_rest_ask_for_nothing_... | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | failed | audio_starting_keeps_a_placed_stream_in_its_place (stays failed) | tracks_at_rest_ask_for_nothing_... | a_seek_back_within_the_track_brings_every_state_into_step (tried again) | a_seek_forward_within_the_track_brings_every_state_into_step | a_seek_before_the_start_makes_every_state_wait_for_it | a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back | tracks_at_rest_ask_for_nothing_... | the_audio_clock_taking_over_again_places_every_state_again | tracks_at_rest_ask_for_nothing_... | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//! | stopped | audio_starting_keeps_a_placed_stream_in_its_place (nothing) | tracks_at_rest_ask_for_nothing_... | a_stopped_track_is_moved_by_nothing | a_stopped_track_is_moved_by_nothing | a_stopped_track_is_moved_by_nothing | a_stopped_track_is_moved_by_nothing | tracks_at_rest_ask_for_nothing_... | a_stopped_track_is_moved_by_nothing | tracks_at_rest_ask_for_nothing_... | browser | every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after | every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in |
//!
//! THE CUTS (the de-click fades of `crate::declick`, carried out by the browser layer on what a
//! stream has handed out): a stop, a close and stop-all cut every state at the first moment that
//! can be scheduled - what sounds then fades out over the de-click time and stops at the fade's
//! end, nothing later is heard, nothing more is handed out or asked for, and a stream that held
//! the timeline holds it no more (stop_all_releases_the_hold_of_a_stream_the_timeline_waits_for);
//! a seek cuts the old position the same way and the new position's first piece fades in.
//!
//! Also: a_looping_track_placed_again_wraps_from_the_new_time (a seek back across a wrap of a
//! whole-track loop); a_rejoin_after_running_dry_is_reported_in_the_update_that_hands_out_its_first_pieces
//! (the browser layer fades in the first piece of a rejoin from that event). "engine dropped" is the browser layer's alone: the streams go with the
//! engine, and every request loop ends (`NextRequests` gives None once the engine is gone); the
//! application's seeks and pauses of a stream that does NOT follow the timeline are covered by
//! a_track_shifted_in_time_carries_on_joined_without_a_new_download (tests.rs).

use super::*;

/// The clicks file: 75 s, mono, 22.05 kHz.
const LONG: &[u8] = CLICKS_MONO_22050;
/// One second of a sine, mono, 22.05 kHz (it ends quickly).
const SHORT: &[u8] = SINE_MONO_22050;
const RATE: u32 = 22050;

/// The states a stream is brought into.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// Opened, audio not started: no update yet (the timeline ran on frame time to 3 s); its
    /// first requests answered.
    NotStarted,
    /// Audio running, nothing answered.
    WaitingForData,
    Playing,
    /// Played, then the download stalled until it ran dry.
    Underrun,
    /// Played to its end (the short file).
    Ended,
    /// Sought past its end (the long file).
    EndedBySeek,
    /// Its first answer was not Ogg (a passing server error); later answers are good.
    Failed,
    Stopped,
}

/// A stream as the browser layer drives it. The timeline time being put out is the time heard
/// (no output delay, no offset); the output rate is the file's (no resampling), so a piece's
/// sample positions are the track's.
struct Rig {
    track: OggTrack,
    server: Server<'static>,
    reference: Vec<Vec<f32>>,
    time: f64,
    serving: bool,
    pieces: Vec<TrackPiece>,
    events: Vec<TrackEvent>,
}

impl Rig {
    fn new(file: &'static [u8], seekable: bool, start: TrackStart, chunk: usize) -> Rig {
        let size = seekable.then_some(file.len() as u64);
        Rig { track: OggTrack::new(options_without_resampling(), RATE, size, start, 0.0), server: Server::new(file, chunk), reference: decoded_all(file), time: 0.0, serving: true, pieces: Vec::new(), events: Vec::new() }
    }

    /// A stream placed at `start` (or when ready), in state `reach`, with the timeline then at
    /// `rig.time`.
    fn reach(reach: Reach, seekable: bool, start: TrackStart) -> Rig {
        let file = if reach == Reach::Ended { SHORT } else { LONG };
        let chunk = if reach == Reach::Underrun { 256 } else { 4096 };
        let mut rig = Rig::new(file, seekable, start, chunk);
        let opened = match start {
            TrackStart::At(time) => time,
            TrackStart::WhenReady => 0.0,
        };
        match reach {
            Reach::NotStarted => {
                rig.server.serve_ogg(&mut rig.track);
                rig.server.serve_ogg(&mut rig.track);
                rig.time = 3.0;
            }
            Reach::WaitingForData => {
                rig.serving = false;
                rig.time = opened;
                rig.frames(1.0);
                assert_eq!(rig.track.state(rig.time), TrackState::Loading, "{reach:?}");
            }
            Reach::Playing => {
                rig.time = opened;
                rig.frames(2.0);
                assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{reach:?}");
            }
            Reach::Underrun => {
                rig.time = opened;
                rig.frames(0.6);
                rig.serving = false;
                let until = rig.time + 12.0;
                while rig.track.state(rig.time) != TrackState::Starved && rig.time < until {
                    rig.frames(0.02);
                }
                assert_eq!(rig.track.state(rig.time), TrackState::Starved, "{reach:?}");
                assert!(rig.events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })));
            }
            Reach::Ended => {
                rig.time = opened;
                rig.frames(1.6);
                assert_eq!(rig.track.state(rig.time), TrackState::Ended, "{reach:?}");
            }
            Reach::EndedBySeek => {
                rig.time = opened;
                rig.frames(1.0);
                rig.jump(opened + 80.0);
                rig.frames(1.0);
                assert_eq!(rig.track.state(rig.time), TrackState::Ended, "{reach:?}");
            }
            Reach::Failed => {
                rig.time = opened;
                rig.fail_first_answer();
                rig.frames(0.2);
                assert_eq!(rig.track.state(rig.time), TrackState::Failed, "{reach:?}");
            }
            Reach::Stopped => {
                rig.time = opened;
                rig.frames(1.5);
                rig.track.stop();
                rig.track.take_requests();
            }
        }
        rig.pieces.clear();
        rig.events.clear();
        rig
    }

    /// Frames of 20 ms for `seconds` of the timeline at rate 1.
    fn frames(&mut self, seconds: f64) {
        self.run(seconds, 0.02, 0.02);
    }

    /// Updates for `seconds` of the timeline, each `step` of it and `real` seconds of real time
    /// apart (20 ms frames at a rate of `step / 0.02`, or a hidden page's timer). The download
    /// goes on in real time: a chunk per 20 ms.
    fn run(&mut self, seconds: f64, step: f64, real: f64) {
        let end = self.time + seconds;
        let serves = ((real / 0.02).round() as usize).max(1);
        while self.time < end - 1e-9 {
            self.update_serving(serves);
            self.time += step;
        }
    }

    fn update(&mut self) {
        self.update_serving(1);
    }

    fn update_serving(&mut self, serves: usize) {
        for _ in 0..serves {
            if self.serving {
                self.server.serve_ogg(&mut self.track);
            }
        }
        if let Ok(pieces) = self.track.update(self.time, &mut || true) {
            self.pieces.extend(pieces);
        }
        self.events.extend(self.track.take_events());
    }

    /// The timeline stands still (paused, interrupted, the page hidden with the picture) for
    /// `frames` frames: updates go on at the same time.
    fn hold(&mut self, frames: usize) {
        for _ in 0..frames {
            self.update();
        }
    }

    /// The timeline moves to `to` (a seek; `to` equal to the time is the audio clock taking it
    /// over again): what was handed out is let go, the track is placed again.
    fn jump(&mut self, to: f64) -> bool {
        self.pieces.clear();
        self.time = to;
        self.track.place_on_timeline(to, to)
    }

    /// Audio starts with the timeline at its time.
    fn audio_starts(&mut self) {
        self.track.audio_started(self.time, self.time);
    }

    /// Answers the first request with bytes that are not Ogg (a passing error page), the rest
    /// normally from then on.
    fn fail_first_answer(&mut self) {
        let junk = b"<html><body>502 Bad Gateway - this is not an Ogg file at all, not even close</body></html>";
        let requests = self.track.take_requests();
        match requests[0] {
            TrackRequest::FetchRange { id, range } => {
                let start = match range {
                    ByteRange::From { start } | ByteRange::Span { start, .. } => start,
                    ByteRange::Last { .. } => 0,
                };
                self.track.provide_range(id, start, junk, self.server.file.len() as u64, Some(&self.server.etag));
            }
            TrackRequest::StreamFrom { id, .. } => {
                assert!(self.track.stream_answered(id, Some(&self.server.etag)));
                self.track.push_bytes(id, junk);
                self.track.end_of_bytes(id);
            }
            TrackRequest::Cancel { .. } => panic!("{requests:?}"),
        }
        for request in &requests[1..] {
            self.track.requests.push_back(*request);
        }
    }

    /// Every piece of the current generation handed out since the last jump, up to timeline time
    /// `until`, holds the track's exact samples for its time: track time = timeline time -
    /// `offset`; and something was handed out.
    fn assert_in_step(&self, offset: f64, until: f64, what: &str) {
        let generation = self.track.generation();
        let pieces: Vec<&TrackPiece> = self.pieces.iter().filter(|p| p.generation == generation && p.piece.time < until).collect();
        assert!(!pieces.is_empty(), "{what}: nothing handed out (state {:?}, events {:?})", self.track.state(self.time), self.events);
        let mut previous_end = f64::NEG_INFINITY;
        // A generation's sample positions count from its first sample, the track's start target.
        let first = (self.track.start_target() * RATE as f64).round() as u64;
        for p in pieces {
            let position = first + p.piece.samples.position;
            let track_time = position as f64 / RATE as f64;
            assert!((p.piece.time - (offset + track_time)).abs() <= 0.5 / RATE as f64 + 1e-9, "{what}: the piece at timeline {} holds track time {track_time} (offset {offset})", p.piece.time);
            assert!(p.piece.time >= previous_end - 1e-9, "{what}: pieces overlap at {}", p.piece.time);
            previous_end = p.piece.time + p.piece.samples.duration_seconds();
            let frames = p.piece.samples.frames();
            assert!(p.piece.samples.channels[0][..] == self.reference[0][position as usize..position as usize + frames], "{what}: the exact samples at track {track_time}");
        }
    }

    /// Nothing was asked for (apart from cancellations).
    fn asks_for_nothing(&mut self) -> bool {
        self.track.take_requests().iter().all(|r| matches!(r, TrackRequest::Cancel { .. }))
    }
}

/// The states that can meet a timeline event once audio runs, with a name for messages.
const RUNNING_STATES: [Reach; 6] = [Reach::WaitingForData, Reach::Playing, Reach::Underrun, Reach::EndedBySeek, Reach::Failed, Reach::Ended];

#[test]
fn audio_starting_keeps_a_placed_stream_in_its_place() {
    for seekable in [true, false] {
        // Placed at 0, opened at start-up, answered before the click; the click at 3 s: it joins
        // in position (a seek), the sample heard at T is the track's for T.
        let mut rig = Rig::reach(Reach::NotStarted, seekable, TrackStart::At(0.0));
        rig.audio_starts();
        assert_eq!(rig.track.generation(), 1, "seekable {seekable}: moved into position");
        rig.frames(2.0);
        rig.assert_in_step(0.0, 5.0, &format!("seekable {seekable}, passed"));
        assert!(rig.pieces.iter().all(|p| p.piece.time >= 3.0));
        // Nothing answered before the click: the same.
        let mut rig = Rig::new(LONG, seekable, TrackStart::At(0.0), 4096);
        rig.time = 3.0;
        rig.audio_starts();
        rig.frames(2.0);
        rig.assert_in_step(0.0, 5.0, &format!("seekable {seekable}, unanswered"));
        // Placed at 5, the click at 3: it waits for its time, nothing asked for again.
        let mut rig = Rig::reach(Reach::NotStarted, seekable, TrackStart::At(5.0));
        let made = rig.track.requests_made();
        rig.audio_starts();
        assert_eq!((rig.track.generation(), rig.track.requests_made()), (0, made), "seekable {seekable}: waits");
        rig.frames(4.0);
        rig.assert_in_step(5.0, 7.0, &format!("seekable {seekable}, ahead"));
        assert_eq!(rig.pieces[0].piece.time, 5.0, "seekable {seekable}: begins at its time");
        assert_eq!(rig.pieces[0].piece.samples.position, 0, "seekable {seekable}: from its first sample");
        // When ready: begins when audio starts (the owner's ruling for music asked for before).
        let mut rig = Rig::reach(Reach::NotStarted, seekable, TrackStart::WhenReady);
        rig.audio_starts();
        rig.frames(2.0);
        let first = &rig.pieces[0];
        assert_eq!(first.piece.samples.position, 0, "seekable {seekable}: from its start");
        assert!((first.piece.time - (3.0 + rig.track.options().ready_lead)).abs() < 0.03, "seekable {seekable}: when ready, at {}", first.piece.time);
        rig.assert_in_step(first.piece.time, 5.0, &format!("seekable {seekable}, when ready"));
    }
    // Ended (opened past its end), failed and stopped before the click: they stay so.
    let mut ended = OggTrack::new(options_without_resampling(), RATE, Some(LONG.len() as u64), TrackStart::At(0.0), 100.0);
    Server::new(LONG, 4096).serve_ogg(&mut ended);
    assert_eq!(ended.state(3.0), TrackState::Ended);
    ended.audio_started(3.0, 3.0);
    assert!(ended.take_requests().is_empty() && ended.state(3.0) == TrackState::Ended);
    let mut failed = Rig::new(LONG, true, TrackStart::At(0.0), 4096);
    failed.fail_first_answer();
    failed.track.take_requests();
    failed.time = 3.0;
    failed.audio_starts();
    assert!(failed.asks_for_nothing() && failed.track.state(3.0) == TrackState::Failed);
    let mut stopped = Rig::reach(Reach::NotStarted, true, TrackStart::At(0.0));
    stopped.track.stop();
    stopped.track.take_requests();
    stopped.audio_starts();
    assert!(stopped.asks_for_nothing() && stopped.track.state(3.0) == TrackState::Ended);
}

#[test]
fn a_pause_before_audio_starts_holds_the_placement() {
    // The frame-time timeline paused at 3 s; audio starts while paused, at 3 s: the stream placed
    // at 0 is moved to 3 s and begins there when the timeline runs again.
    let mut rig = Rig::reach(Reach::NotStarted, true, TrackStart::At(0.0));
    rig.audio_starts();
    rig.hold(50);
    assert!(rig.pieces.iter().all(|p| p.piece.time >= 3.0 && p.piece.time < 3.0 + rig.track.options().schedule_ahead + 0.01), "nothing for later times while paused");
    rig.frames(2.0);
    rig.assert_in_step(0.0, 5.0, "audio started while paused");
}

#[test]
fn a_seek_before_audio_starts_is_kept_until_it_does() {
    for (to, what) in [(1.0, "back"), (40.0, "forward"), (80.0, "past the end")] {
        let mut rig = Rig::reach(Reach::NotStarted, true, TrackStart::At(0.0));
        // The frame-time timeline is sought (the browser layer places every stream again); the
        // click comes 1 s later.
        assert!(rig.jump(to));
        rig.server.serve_ogg(&mut rig.track);
        rig.time += 1.0;
        rig.audio_starts();
        rig.frames(2.0);
        if to > 75.0 {
            assert_eq!(rig.track.state(rig.time), TrackState::Ended, "{what}");
            assert!(rig.jump(10.0), "{what}");
            rig.frames(2.0);
            rig.assert_in_step(0.0, 12.0, what);
        } else {
            rig.assert_in_step(0.0, to + 3.0, what);
        }
    }
    // Before the start of a stream placed at 10 s: it waits for 10 s.
    let mut rig = Rig::reach(Reach::NotStarted, true, TrackStart::At(10.0));
    rig.time = 12.0;
    rig.jump(5.0);
    rig.time = 6.0;
    rig.audio_starts();
    rig.frames(6.0);
    assert_eq!((rig.pieces[0].piece.time, rig.pieces[0].piece.samples.position), (10.0, 0));
    rig.assert_in_step(10.0, 12.0, "before its start");
}

#[test]
fn the_timeline_standing_still_leaves_every_state_where_it_stands() {
    for seekable in [true, false] {
        for reach in [Reach::WaitingForData, Reach::Playing, Reach::Underrun] {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            let state = rig.track.state(rig.time);
            // Paused (or interrupted, or hidden with the picture) for 3 s of frames; the download
            // comes back meanwhile.
            rig.serving = true;
            rig.hold(150);
            let lead = rig.track.options().schedule_ahead + 0.01;
            assert!(rig.pieces.iter().all(|p| p.piece.time < rig.time + lead), "{what}: nothing handed out for later than the schedule-ahead time");
            if state == TrackState::Playing {
                assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}: still playing where it stood");
            }
            assert!(!rig.events.iter().any(|e| matches!(e, TrackEvent::Ended | TrackEvent::Failed(_))), "{what}: {:?}", rig.events);
            let stood = rig.time;
            rig.frames(3.0);
            rig.assert_in_step(0.0, stood + 3.0, &what);
            assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}: playing after the resume");
            if state == TrackState::Playing {
                assert!(!rig.events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })), "{what}: no underrun from the pause: {:?}", rig.events);
            }
        }
    }
}

#[test]
fn tracks_at_rest_ask_for_nothing_while_the_timeline_runs_stands_or_changes_rate() {
    for seekable in [true, false] {
        for reach in [Reach::Ended, Reach::EndedBySeek, Reach::Failed, Reach::Stopped] {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            let state = rig.track.state(rig.time);
            rig.hold(50);
            rig.run(2.0, 0.04, 0.02);
            rig.run(1.0, 0.25, 0.25);
            rig.hold(50);
            assert!(rig.asks_for_nothing(), "{what}");
            assert!(rig.pieces.is_empty(), "{what}");
            assert_eq!(rig.track.state(rig.time), state, "{what}");
        }
    }
}

#[test]
fn a_seek_back_within_the_track_brings_every_state_into_step() {
    for seekable in [true, false] {
        for reach in RUNNING_STATES {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            rig.serving = true;
            let to = match reach {
                Reach::Ended => 0.25,
                Reach::EndedBySeek => 10.0,
                _ => (rig.time - 1.0).max(0.5),
            };
            assert!(rig.jump(to), "{what}: placed again");
            rig.frames(0.6);
            rig.assert_in_step(0.0, to + 0.6, &what);
            assert!(matches!(rig.track.state(rig.time), TrackState::Playing | TrackState::Ended), "{what}: {:?}", rig.track.state(rig.time));
        }
    }
}

#[test]
fn a_seek_forward_within_the_track_brings_every_state_into_step() {
    for seekable in [true, false] {
        for reach in [Reach::WaitingForData, Reach::Playing, Reach::Underrun, Reach::Failed] {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            rig.serving = true;
            let to = rig.time + 30.0;
            assert!(rig.jump(to), "{what}");
            // (A file that cannot seek is streamed from its start again: from a slow server that
            // takes a few seconds.)
            rig.frames(if seekable { 2.0 } else { 6.0 });
            rig.assert_in_step(0.0, rig.time, &what);
            assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}");
        }
    }
}

#[test]
fn a_seek_before_the_start_makes_every_state_wait_for_it() {
    for seekable in [true, false] {
        for reach in RUNNING_STATES {
            let what = format!("{reach:?}, seekable {seekable}");
            // Placed at 10 s, brought into its state from there; the timeline sought to 5 s.
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(10.0));
            rig.serving = true;
            assert!(rig.jump(5.0), "{what}");
            rig.frames(4.0);
            assert!(rig.pieces.iter().all(|p| p.piece.time >= 10.0), "{what}: nothing before its start");
            assert!(rig.track.state(7.0) == TrackState::Loading, "{what}: waits for its start");
            rig.frames(1.0);
            let first = rig.pieces.first().unwrap_or_else(|| panic!("{what}: nothing handed out"));
            assert_eq!((first.piece.time, first.piece.samples.position), (10.0, 0), "{what}: begins at its start");
            rig.assert_in_step(10.0, 11.0, &what);
        }
    }
}

#[test]
fn a_seek_past_the_end_ends_every_state_and_a_seek_back_brings_it_back() {
    for seekable in [true, false] {
        for reach in RUNNING_STATES {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            rig.serving = true;
            let end = if reach == Reach::Ended { 1.0 } else { 75.0 };
            assert!(rig.jump(end + 5.0), "{what}");
            let known = rig.track.duration().is_some();
            // (A file that cannot seek and whose length is not known yet is streamed to its end.)
            let until = rig.time + 15.0;
            while rig.track.state(rig.time) != TrackState::Ended && rig.time < until {
                rig.frames(0.1);
            }
            assert_eq!(rig.track.state(rig.time), TrackState::Ended, "{what}");
            assert!(rig.pieces.is_empty(), "{what}: nothing heard past the end");
            if seekable && known {
                let downloads = rig.server.streamed_from.len();
                rig.jump(end + 9.0);
                rig.frames(0.5);
                assert_eq!(rig.server.streamed_from.len(), downloads, "{what}: past the known end nothing is downloaded");
            }
            // Back inside the track: it plays again, in step (the scrub past the end and back).
            let back = end * 0.4;
            assert!(rig.jump(back), "{what}: placed again after ending");
            rig.frames(if seekable || reach != Reach::Underrun { 0.5 } else { 6.0 });
            rig.assert_in_step(0.0, rig.time, &what);
            assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}: playing again");
        }
    }
}

#[test]
fn every_state_is_timed_on_the_timeline_whatever_its_rate() {
    for rate in [2.0, 0.5] {
        for reach in [Reach::WaitingForData, Reach::Playing, Reach::Underrun] {
            let what = format!("{reach:?} at rate {rate}");
            let mut rig = Rig::reach(reach, true, TrackStart::At(0.0));
            rig.serving = true;
            let from = rig.time;
            rig.run(4.0, 0.02 * rate, 0.02);
            rig.assert_in_step(0.0, from + 4.0, &what);
            if reach == Reach::Playing {
                assert!(!rig.events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })), "{what}: {:?}", rig.events);
            }
        }
    }
}

#[test]
fn the_audio_clock_taking_over_again_places_every_state_again() {
    for seekable in [true, false] {
        for reach in RUNNING_STATES {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            rig.serving = true;
            // Interrupted, carrying on with frame time for 2 s: no update reaches the streams
            // (the audio clock is not running); then the audio runs again - a move of 0.
            rig.time += 2.0;
            let at = rig.time;
            assert!(rig.jump(at), "{what}");
            rig.frames(1.0);
            if at < rig.track.duration().unwrap_or(75.0) {
                rig.assert_in_step(0.0, at + 1.0, &what);
                assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}");
            } else {
                assert_eq!(rig.track.state(rig.time), TrackState::Ended, "{what}: past its end it stays ended");
                assert!(rig.pieces.is_empty(), "{what}");
            }
        }
    }
}

#[test]
fn a_hidden_page_that_keeps_playing_feeds_every_state() {
    for reach in [Reach::WaitingForData, Reach::Playing, Reach::Underrun] {
        let what = format!("{reach:?}");
        let mut rig = Rig::reach(reach, true, TrackStart::At(0.0));
        rig.serving = true;
        let from = rig.time;
        // No animation frames: the engine's timer, four times a second.
        rig.run(6.0, 0.25, 0.25);
        rig.assert_in_step(0.0, from + 6.0, &what);
        assert_eq!(rig.track.state(rig.time), TrackState::Playing, "{what}");
        if reach == Reach::Playing {
            assert!(!rig.events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })), "{what}: {:?}", rig.events);
        }
    }
}

#[test]
fn a_stopped_track_is_moved_by_nothing() {
    for seekable in [true, false] {
        let mut rig = Rig::reach(Reach::Stopped, seekable, TrackStart::At(0.0));
        for to in [0.5, 30.0, 80.0, rig.time] {
            assert!(!rig.jump(to), "seekable {seekable}: a stopped track is not placed again ({to})");
        }
        rig.track.seek(10.0, TrackStart::WhenReady, rig.time);
        rig.frames(1.0);
        assert!(rig.asks_for_nothing(), "seekable {seekable}");
        assert!(rig.pieces.is_empty(), "seekable {seekable}");
        assert!(rig.track.is_stopped());
        assert_eq!(rig.track.state(rig.time), TrackState::Ended);
    }
}

#[test]
fn a_looping_track_placed_again_wraps_from_the_new_time() {
    // A whole-track loop of the 1 s file, placed at 0: at timeline 2.5 it plays 0.5 of its third
    // pass; a seek to 0.25 puts it at 0.25 of its first, at once (not 1.75 s of silence).
    let options = TrackOptions { looping: TrackLoop::WholeTrack, loop_lead: 0.5, ..options_without_resampling() };
    let mut rig = Rig::new(SHORT, true, TrackStart::At(0.0), 4096);
    rig.track = OggTrack::new(options, RATE, Some(SHORT.len() as u64), TrackStart::At(0.0), 0.0);
    rig.frames(2.5);
    assert_eq!(rig.track.position_at(2.5), Some(0.5));
    assert!(rig.jump(0.25));
    rig.frames(0.5);
    rig.assert_in_step(0.0, 0.95, "the first pass again");
    // Sought to 3.7: 0.7 of the fourth pass.
    assert!(rig.jump(3.7));
    rig.frames(0.25);
    let first = &rig.pieces[0];
    assert!((first.piece.time - 3.7).abs() < 0.03, "at once: {}", first.piece.time);
    rig.assert_in_step(3.0, 3.95, "the fourth pass");
}

/// The de-click time the engine uses by default.
const DECLICK: f64 = 0.005;

/// What the browser layer does to the pieces handed out when it cuts a stream at `at`: the
/// decision for each, and whether something sounded at the cut.
fn cut(pieces: &[TrackPiece], at: f64) -> (Vec<crate::declick::PieceCut>, bool) {
    let cuts: Vec<_> = pieces.iter().map(|p| crate::declick::cut_piece(p.piece.time, p.piece.time + p.piece.samples.duration_seconds(), at, DECLICK)).collect();
    let sounded = cuts.iter().any(|c| matches!(c, crate::declick::PieceCut::StopAt(_)));
    (cuts, sounded)
}

/// Checks that after a cut at `at` nothing handed out is heard past the end of its fade.
fn nothing_heard_after_the_fade(pieces: &[TrackPiece], cuts: &[crate::declick::PieceCut], at: f64, what: &str) {
    use crate::declick::PieceCut;
    for (piece, decision) in pieces.iter().zip(cuts) {
        let end = piece.piece.time + piece.piece.samples.duration_seconds();
        match decision {
            PieceCut::Untouched => assert!(end <= at + 1e-12, "{what}"),
            PieceCut::StopAt(stop) => assert!((stop - (at + DECLICK)).abs() < 1e-12 && piece.piece.time < at + DECLICK, "{what}: faded, stopped at the fade's end"),
            PieceCut::Drop => assert!(piece.piece.time >= at + DECLICK, "{what}"),
        }
    }
}

#[test]
fn every_state_cut_by_a_stop_fades_what_sounds_and_hands_out_nothing_after() {
    for reach in RUNNING_STATES.into_iter().chain([Reach::NotStarted, Reach::Stopped]) {
        for seekable in [true, false] {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            if reach != Reach::NotStarted {
                rig.frames(0.5);
            }
            // A stop "now": at the first moment that can be scheduled (20 ms ahead).
            let at = rig.time + 0.02;
            let (cuts, sounded) = cut(&rig.pieces, at);
            nothing_heard_after_the_fade(&rig.pieces, &cuts, at, &what);
            if reach == Reach::Playing {
                assert!(sounded, "{what}: the playing stream sounded at the cut, and fades out");
            }
            if matches!(reach, Reach::Ended | Reach::EndedBySeek | Reach::Failed | Reach::Stopped | Reach::NotStarted | Reach::WaitingForData) {
                assert!(!sounded, "{what}: nothing sounded, nothing to fade");
            }
            rig.track.stop();
            rig.pieces.clear();
            let _ = rig.track.take_requests();
            rig.frames(1.0);
            assert!(rig.pieces.is_empty(), "{what}: nothing handed out after the stop");
            assert!(rig.asks_for_nothing(), "{what}: nothing asked for after the stop");
            assert!(!rig.track.wants_timeline_to_wait(rig.time), "{what}");
            let state = rig.track.state(rig.time);
            assert!(state == TrackState::Ended || (reach == Reach::Failed && state == TrackState::Failed), "{what}: {state:?}");
        }
    }
}

#[test]
fn every_state_cut_by_a_seek_fades_the_old_position_out_and_the_new_in() {
    for reach in RUNNING_STATES {
        for seekable in [true, false] {
            let what = format!("{reach:?}, seekable {seekable}");
            let mut rig = Rig::reach(reach, seekable, TrackStart::At(0.0));
            rig.frames(0.5);
            let before = rig.pieces.clone();
            let at = rig.time + 0.02;
            let (cuts, sounded) = cut(&before, at);
            nothing_heard_after_the_fade(&before, &cuts, at, &what);
            // The seek: back to 5 s.
            rig.jump(5.0);
            rig.frames(2.0);
            let generation = rig.track.generation();
            let first = rig.pieces.iter().find(|p| p.generation == generation);
            if reach == Reach::Playing {
                assert!(sounded, "{what}");
                // Something sounded: the new position fades in (the browser layer's flag), from
                // its first piece.
                let first = first.expect("the new position plays");
                assert!(crate::declick::fades_in_after(Some(5.0), first.piece.time, 1.0), "{what}: the new position follows the cut and fades in");
            }
            if let Some(first) = first {
                assert!(first.piece.time >= 5.0 - 1e-9, "{what}: the new position begins at or after the seek");
            }
        }
    }
}

#[test]
fn a_rejoin_after_running_dry_is_reported_in_the_update_that_hands_out_its_first_pieces() {
    // The browser layer fades in the first piece of a rejoin, read from this event: it must come
    // with that piece, not an update later (when that piece already sounds at full level).
    for seekable in [true, false] {
        let mut rig = Rig::reach(Reach::Underrun, seekable, TrackStart::At(0.0));
        rig.serving = true;
        let until = rig.time + 5.0;
        while rig.pieces.is_empty() && rig.time < until {
            rig.events.clear();
            rig.update();
            rig.time += 0.02;
        }
        assert!(!rig.pieces.is_empty(), "seekable {seekable}: it rejoins");
        assert!(rig.events.iter().any(|e| matches!(e, TrackEvent::Recovered { .. })), "seekable {seekable}: the rejoin is reported with its first pieces: {:?}", rig.events);
        rig.events.clear();
        rig.frames(1.0);
        assert!(!rig.events.iter().any(|e| matches!(e, TrackEvent::Recovered { .. })), "seekable {seekable}: and only then: {:?}", rig.events);
    }
}

#[test]
fn stop_all_releases_the_hold_of_a_stream_the_timeline_waits_for() {
    // A stream under the waiting policy, served too slowly: it holds the timeline.
    let options = TrackOptions { underrun: UnderrunPolicy::WaitForTrack, ..options_without_resampling() };
    let mut track = OggTrack::new(options, RATE, Some(LONG.len() as u64), TrackStart::At(0.0), 0.0);
    let mut server = Server::new(LONG, 64);
    let mut time = 0.0;
    while !track.wants_timeline_to_wait(time) && time < 5.0 {
        server.serve_ogg(&mut track);
        let _ = track.update(time, &mut || true);
        time += 0.02;
    }
    assert!(track.wants_timeline_to_wait(time), "it holds the timeline");
    // Stop-all stops it: the hold is gone at once, and stays gone however it is served.
    track.stop();
    assert!(!track.wants_timeline_to_wait(time));
    for _ in 0..50 {
        server.serve_ogg(&mut track);
        assert!(track.update(time, &mut || true).unwrap().is_empty());
        assert!(!track.wants_timeline_to_wait(time));
    }
}
