//! The timing of one playing copy of a LOADED sound (a decoded effect or a finished block of
//! samples), as timeline arithmetic: where in the sound it is at a timeline time, when it ends, and
//! what becomes of a start asked for at a time already past or before audio has started. The
//! browser layer starts an `AudioBufferSourceNode` with these numbers; analysis of a playing sound
//! looks up its samples with [`CopyTiming::position_at`].
//!
//! The sound's playback rate follows the timeline's rate (pitch shifts), so one second of the
//! timeline plays one second of the sound at any rate - or `speed` seconds of it, for a copy with a
//! SPEED of its own ([`CopyTiming::speed`], [`crate::speed`]).

/// How a loaded sound loops (through the browser's own looping of the buffer, which is seamless).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SoundLoop {
    /// Plays once.
    #[default]
    Off,
    /// The whole sound repeats.
    Whole,
    /// Plays from the start to `end`, then the part from `start` to `end` repeats (seconds of the
    /// sound).
    Section {
        /// The loop start, in seconds of the sound.
        start: f64,
        /// The loop end, in seconds (after `start`).
        end: f64,
    },
}

impl SoundLoop {
    /// The loop kept usable for a sound of `duration` seconds: a section is kept inside the sound
    /// and must be longer than 1 ms, or the sound does not loop.
    pub fn checked(self, duration: f64) -> SoundLoop {
        match self {
            SoundLoop::Section { start, end } => {
                let start = if start.is_finite() { start.clamp(0.0, duration) } else { 0.0 };
                let end = if end.is_finite() { end.clamp(0.0, duration) } else { duration };
                if end - start > 0.001 {
                    SoundLoop::Section { start, end }
                } else {
                    SoundLoop::Off
                }
            }
            other => other,
        }
    }

    /// True when the sound loops.
    pub fn loops(self) -> bool {
        self != SoundLoop::Off
    }
}

/// When and how one copy plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyTiming {
    /// The timeline time its first sample is heard.
    pub start_time: f64,
    /// Where in the sound it starts, in seconds.
    pub offset: f64,
    /// The sound's length, in seconds.
    pub duration: f64,
    /// Its loop.
    pub looping: SoundLoop,
    /// The longest it plays, in seconds of the timeline (None: to its end, or for ever when it
    /// loops).
    pub play_for: Option<f64>,
    /// How many seconds of the sound one second of the timeline plays (1: as recorded; pitch
    /// follows speed). See [`at_speed`](Self::at_speed).
    pub speed: f64,
}

impl CopyTiming {
    /// The timing of a copy of a sound of `duration` seconds started at timeline time
    /// `start_time` from `offset` seconds into it.
    pub fn new(start_time: f64, offset: f64, duration: f64, looping: SoundLoop, play_for: Option<f64>) -> CopyTiming {
        let duration = duration.max(0.0);
        let offset = if offset.is_finite() { offset.clamp(0.0, duration) } else { 0.0 };
        CopyTiming { start_time, offset, duration, looping: looping.checked(duration), play_for: play_for.filter(|d| d.is_finite()).map(|d| d.max(0.0)), speed: 1.0 }
    }

    /// The same copy at `speed` (kept to what a copy can play at: [`crate::speed::checked_speed`];
    /// not a number: 1).
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// let fast = CopyTiming::new(10.0, 0.0, 3.0, SoundLoop::Off, None).at_speed(2.0);
    /// assert_eq!(fast.position_at(11.0), Some(2.0));
    /// assert_eq!(fast.ends_at(), Some(11.5));
    /// ```
    pub fn at_speed(self, speed: f64) -> CopyTiming {
        CopyTiming { speed: crate::speed::checked_speed(speed).unwrap_or(1.0), ..self }
    }

    /// The timeline time at which it ends; None for a loop that plays until stopped.
    pub fn ends_at(&self) -> Option<f64> {
        let natural = match self.looping {
            SoundLoop::Off => Some((self.duration - self.offset) / self.speed),
            _ => None,
        };
        let length = match (natural, self.play_for) {
            (Some(n), Some(p)) => Some(n.min(p)),
            (n, p) => n.or(p),
        };
        length.map(|l| self.start_time + l.max(0.0))
    }

    /// Where in the sound it is at timeline time `time`, in seconds; None before it starts or
    /// after it ends.
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// let copy = CopyTiming::new(10.0, 0.0, 3.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None);
    /// assert_eq!(copy.position_at(11.5), Some(1.5));
    /// assert_eq!(copy.position_at(12.5), Some(1.5), "once round the loop");
    /// assert_eq!(copy.position_at(9.0), None);
    /// ```
    pub fn position_at(&self, time: f64) -> Option<f64> {
        if time < self.start_time || self.ends_at().is_some_and(|end| time >= end) {
            return None;
        }
        Some(self.round_the_loop(self.offset + (time - self.start_time) * self.speed))
    }

    /// The position of a copy that has run `elapsed` seconds into the sound (counted on through
    /// every repeat), taken round its loop.
    pub(crate) fn round_the_loop(&self, elapsed: f64) -> f64 {
        match self.looping {
            SoundLoop::Off => elapsed,
            SoundLoop::Whole if self.duration > 0.0 => elapsed % self.duration,
            SoundLoop::Whole => 0.0,
            SoundLoop::Section { start, end } if elapsed >= end => start + (elapsed - end) % (end - start),
            SoundLoop::Section { .. } => elapsed,
        }
    }

    /// True while it is heard at `time`.
    pub fn playing_at(&self, time: f64) -> bool {
        self.position_at(time).is_some()
    }

    /// Where in the sound its first sample is, in seconds: its offset (taken round its loop when
    /// it lies past a loop section's end); None for a copy that plays nothing at all (an offset
    /// at the sound's end, or a play time of 0).
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// assert_eq!(CopyTiming::new(4.0, 0.5, 3.0, SoundLoop::Off, None).first_position(), Some(0.5));
    /// assert_eq!(CopyTiming::new(4.0, 2.5, 3.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None).first_position(), Some(1.5));
    /// assert_eq!(CopyTiming::new(4.0, 3.0, 3.0, SoundLoop::Off, None).first_position(), None);
    /// ```
    pub fn first_position(&self) -> Option<f64> {
        self.position_at(self.start_time)
    }

    /// THE POSITION A COPY REPORTS at timeline time `time`, in seconds of the sound: while it
    /// plays, where it is ([`position_at`](Self::position_at): loops taken round, a stop or a
    /// play time taken into account); BEFORE ITS START (scheduled for a later time, or still
    /// within the schedule lead of a start asked for "now"), where it will start
    /// ([`first_position`](Self::first_position)) - it waits there; None once it has ended (and
    /// for a time that is not a number).
    ///
    /// The timeline's seconds are the sound's seconds at every rate (the sound follows the
    /// timeline's; only a [`speed`](Self::speed) of its own makes them differ), and a paused
    /// timeline stands still - so a copy's position stands still with it, and goes on from there on
    /// resume.
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// let copy = CopyTiming::new(10.0, 0.25, 2.0, SoundLoop::Whole, None);
    /// assert_eq!(copy.position_or_start_at(9.0), Some(0.25), "waits at its offset");
    /// assert_eq!(copy.position_or_start_at(12.0), Some(0.25), "once round the loop");
    /// let once = CopyTiming::new(10.0, 0.0, 2.0, SoundLoop::Off, None);
    /// assert_eq!(once.position_or_start_at(12.0), None, "ended");
    /// ```
    pub fn position_or_start_at(&self, time: f64) -> Option<f64> {
        if !time.is_finite() {
            return None;
        }
        if time < self.start_time {
            return self.first_position();
        }
        self.position_at(time)
    }
}

/// A copy PAUSED at a timeline time ([`CopyTiming::pause_at`]): where it stands in the sound, and
/// what it still has to play. [`resume_at`](PausedCopy::resume_at) gives the timing it goes on
/// with - from the very position it stood at, its loop and what is left of its play time intact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PausedCopy {
    /// The timeline time it was paused at.
    pub at: f64,
    /// Where in the sound it stands, in seconds (what [`CopyTiming::position_or_start_at`] gave
    /// at `at`: its offset when it had not begun).
    pub position: f64,
    /// The sound's length, in seconds.
    pub duration: f64,
    /// Its loop.
    pub looping: SoundLoop,
    /// What is left of its play time, in seconds (None: it plays to its end, or for ever when it
    /// loops).
    pub play_left: Option<f64>,
    /// The speed it goes on at ([`CopyTiming::speed`]).
    pub speed: f64,
}

impl PausedCopy {
    /// The timing of the copy resumed at timeline time `at`: its first sample there is the one
    /// it stood at.
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// let copy = CopyTiming::new(10.0, 0.0, 2.0, SoundLoop::Whole, None);
    /// let paused = copy.pause_at(12.5).unwrap();
    /// assert_eq!(paused.position, 0.5);
    /// let resumed = paused.resume_at(20.0);
    /// assert_eq!(resumed.position_at(20.0), Some(0.5));
    /// assert_eq!(resumed.position_at(21.75), Some(0.25), "round its loop as before");
    /// ```
    pub fn resume_at(&self, at: f64) -> CopyTiming {
        CopyTiming::new(at, self.position, self.duration, self.looping, self.play_left).at_speed(self.speed)
    }
}

impl CopyTiming {
    /// The copy PAUSED at timeline time `at`: where it stands then (waiting at its first position
    /// when it has not begun) and what is left of it. None when it has ended by then (or `at` is
    /// not a number). The loop is kept: a copy paused inside a loop section resumes inside it and
    /// goes on repeating the section.
    ///
    /// ```
    /// use codebrix_audio::playback::{CopyTiming, SoundLoop};
    ///
    /// let once = CopyTiming::new(1.0, 0.0, 3.0, SoundLoop::Off, Some(2.0));
    /// let paused = once.pause_at(2.5).unwrap();
    /// assert_eq!((paused.position, paused.play_left), (1.5, Some(0.5)));
    /// assert_eq!(paused.resume_at(10.0).ends_at(), Some(10.5), "what was left of its play time");
    /// assert!(once.pause_at(3.0).is_none(), "ended by then");
    /// ```
    pub fn pause_at(&self, at: f64) -> Option<PausedCopy> {
        let position = self.position_or_start_at(at)?;
        // What is left: the time to its end from the pause (or from its start, when it had not
        // begun), as play time - None when it plays to its natural end or loops for ever.
        let from = at.max(self.start_time);
        let play_left = self.play_for.map(|play| (self.start_time + play - from).max(0.0));
        // (Paused in a section's repeats, the position lies inside the section: resumed, it plays
        // to the section's end and repeats it on.)
        Some(PausedCopy { at, position, duration: self.duration, looping: self.looping, play_left, speed: self.speed })
    }
}

/// What to do with sounds asked for while audio has not started yet (before the first user
/// action), once it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LateStartPolicy {
    /// One-off sounds whose time has passed by more than `late_tolerance` when audio starts are
    /// dropped (true, the default) or played at once from their start (false).
    pub drop_late_one_offs: bool,
    /// How late (seconds) a one-off may be and still play.
    pub late_tolerance: f64,
}

impl Default for LateStartPolicy {
    /// Late one-offs are dropped; 50 ms counts as on time.
    fn default() -> Self {
        LateStartPolicy { drop_late_one_offs: true, late_tolerance: 0.05 }
    }
}

/// What a start becomes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StartDecision {
    /// Start at this timeline time.
    At(f64),
    /// Do not play it.
    Drop,
}

/// Resolves a start asked for at timeline time `at` when the timeline reads `now`: a time not yet
/// reached stays; a time already past means now plus `lead` (the least time needed to schedule
/// it) - except a one-off (`loops` false) that was asked for before audio started
/// (`asked_before_audio`) and is later than the policy allows, which is dropped (looping sounds
/// and music start when audio starts).
///
/// ```
/// use codebrix_audio::playback::{resolve_start, LateStartPolicy, StartDecision};
///
/// let policy = LateStartPolicy::default();
/// assert_eq!(resolve_start(5.0, 4.0, 0.01, false, false, policy), StartDecision::At(5.0));
/// assert_eq!(resolve_start(3.0, 4.0, 0.01, false, false, policy), StartDecision::At(4.01));
/// assert_eq!(resolve_start(3.0, 4.0, 0.01, false, true, policy), StartDecision::Drop);
/// assert_eq!(resolve_start(3.0, 4.0, 0.01, true, true, policy), StartDecision::At(4.01));
/// ```
pub fn resolve_start(at: f64, now: f64, lead: f64, loops: bool, asked_before_audio: bool, policy: LateStartPolicy) -> StartDecision {
    let earliest = now + lead.max(0.0);
    if !at.is_finite() {
        return StartDecision::At(earliest);
    }
    if at >= earliest {
        return StartDecision::At(at);
    }
    if asked_before_audio && !loops && policy.drop_late_one_offs && now - at > policy.late_tolerance {
        return StartDecision::Drop;
    }
    StartDecision::At(earliest)
}

/// Whether a loaded sound's copy - or a play still waiting to be started - is kept when the
/// timeline is MOVED by a real seek to `new_position` (a seek that changes nothing moves nothing):
/// - a copy already SOUNDING stops (what is heard belongs to the time the timeline left);
/// - a copy or play that waits for a timeline time at or after the new position is kept, and is
///   placed again on the new mapping, so it is heard when the timeline reaches its time;
/// - one whose time the jump has passed (a seek forward over it), or that asked for "now" (a time
///   that is not a finite number), is dropped.
///
/// ```
/// use codebrix_audio::playback::survives_seek;
///
/// assert!(survives_seek(12.0, false, 10.0));
/// assert!(!survives_seek(12.0, true, 10.0));
/// assert!(!survives_seek(8.0, false, 10.0));
/// ```
pub fn survives_seek(start_time: f64, sounding: bool, new_position: f64) -> bool {
    !sounding && start_time.is_finite() && start_time >= new_position
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_off_ends_after_its_length_from_its_offset() {
        let copy = CopyTiming::new(2.0, 0.5, 1.5, SoundLoop::Off, None);
        assert_eq!(copy.ends_at(), Some(3.0));
        assert_eq!(copy.position_at(2.25), Some(0.75));
        assert!(!copy.playing_at(3.0));
        let cut = CopyTiming::new(2.0, 0.0, 1.5, SoundLoop::Off, Some(0.5));
        assert_eq!(cut.ends_at(), Some(2.5));
    }

    #[test]
    fn a_loop_plays_until_stopped_or_for_its_play_time() {
        let whole = CopyTiming::new(0.0, 0.0, 2.0, SoundLoop::Whole, None);
        assert_eq!(whole.ends_at(), None);
        assert_eq!(whole.position_at(5.0), Some(1.0));
        let limited = CopyTiming::new(0.0, 0.0, 2.0, SoundLoop::Whole, Some(7.0));
        assert_eq!(limited.ends_at(), Some(7.0));
    }

    #[test]
    fn a_section_outside_the_sound_is_kept_inside_or_dropped() {
        assert_eq!(SoundLoop::Section { start: -1.0, end: 9.0 }.checked(3.0), SoundLoop::Section { start: 0.0, end: 3.0 });
        assert_eq!(SoundLoop::Section { start: 2.0, end: 2.0 }.checked(3.0), SoundLoop::Off);
        let offset_past_the_end = CopyTiming::new(0.0, 10.0, 3.0, SoundLoop::Off, None);
        assert_eq!(offset_past_the_end.ends_at(), Some(0.0));
    }

    #[test]
    fn a_copy_reports_where_it_waits_before_its_start() {
        // Asked for "now" at 4.0, resolved to now plus the schedule lead: until 4.02 the copy
        // reports its first position, not a position counted from the time asked for.
        let start = match resolve_start(3.0, 4.0, 0.02, false, false, LateStartPolicy::default()) {
            StartDecision::At(at) => at,
            StartDecision::Drop => panic!("a start after audio started is never dropped"),
        };
        let copy = CopyTiming::new(start, 0.5, 2.0, SoundLoop::Off, None);
        assert_eq!(copy.position_or_start_at(4.01), Some(0.5));
        assert_eq!(copy.position_or_start_at(start), Some(0.5));
        assert!((copy.position_or_start_at(4.52).unwrap() - 1.0).abs() < 1e-9, "counted from the real start");
        assert_eq!(copy.position_or_start_at(f64::NAN), None);
        assert_eq!(copy.position_or_start_at(f64::INFINITY), None);
    }

    #[test]
    fn a_reported_position_is_taken_round_its_loop() {
        let whole = CopyTiming::new(1.0, 0.0, 0.5, SoundLoop::Whole, None);
        assert!((whole.position_or_start_at(2.2).unwrap() - 0.2).abs() < 1e-9, "1.2 s played: twice round and 0.2");
        let section = CopyTiming::new(0.0, 0.0, 3.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None);
        assert_eq!(section.position_or_start_at(1.5), Some(1.5), "the intro is played once");
        assert_eq!(section.position_or_start_at(2.5), Some(1.5), "then the section repeats");
        assert_eq!(section.position_or_start_at(4.25), Some(1.25));
        let past_the_section = CopyTiming::new(5.0, 2.5, 3.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None);
        assert_eq!(past_the_section.position_or_start_at(4.0), Some(1.5), "an offset past the section waits where it plays from");
    }

    #[test]
    fn a_reported_position_ends_with_the_copy() {
        let once = CopyTiming::new(0.0, 0.5, 1.5, SoundLoop::Off, None);
        assert_eq!(once.position_or_start_at(0.75), Some(1.25));
        assert_eq!(once.position_or_start_at(1.0), None, "its end: 1 s from its offset");
        let mut stopped = CopyTiming::new(0.0, 0.0, 4.0, SoundLoop::Whole, None);
        // A stop (with its fade) at 2.5 ends the copy there, as the browser layer records it.
        stopped.play_for = Some(2.5);
        assert_eq!(stopped.position_or_start_at(2.0), Some(2.0));
        assert_eq!(stopped.position_or_start_at(2.5), None);
        let nothing = CopyTiming::new(3.0, 1.0, 1.0, SoundLoop::Off, None);
        assert_eq!(nothing.first_position(), None, "an offset at the end plays nothing");
        assert_eq!(nothing.position_or_start_at(2.0), None);
        let no_time = CopyTiming::new(3.0, 0.0, 1.0, SoundLoop::Whole, Some(0.0));
        assert_eq!(no_time.position_or_start_at(2.0), None, "a play time of 0 plays nothing");
    }

    #[test]
    fn a_reported_position_stands_still_with_the_timeline() {
        // A paused timeline reads the same time until it resumes; so does the position.
        let copy = CopyTiming::new(0.0, 0.0, 10.0, SoundLoop::Off, None);
        let paused_at = 3.25;
        assert_eq!(copy.position_or_start_at(paused_at), copy.position_or_start_at(paused_at));
        assert_eq!(copy.position_or_start_at(paused_at + 0.5), Some(3.75), "and goes on from there");
    }

    #[test]
    fn a_paused_copy_resumes_from_the_position_it_stood_at() {
        let copy = CopyTiming::new(2.0, 0.25, 3.0, SoundLoop::Off, None);
        let paused = copy.pause_at(3.0).unwrap();
        assert_eq!(paused.position, 1.25);
        assert_eq!(paused.play_left, None, "plays to its natural end");
        let resumed = paused.resume_at(7.5);
        assert_eq!(resumed.position_or_start_at(7.0), Some(1.25), "it waits where it stood until the resume");
        assert_eq!(resumed.position_or_start_at(8.0), Some(1.75));
        assert_eq!(resumed.ends_at(), Some(9.25), "the 1.75 s that were left");
        // Every moment it plays, before and after the pause, together: the sound once, no sample twice or missed.
        let played_before = paused.at - copy.start_time;
        let played_after = resumed.ends_at().unwrap() - resumed.start_time;
        assert!((copy.offset + played_before + played_after - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_copy_paused_in_a_loop_section_repeats_the_section_after_its_resume() {
        let copy = CopyTiming::new(0.0, 0.0, 3.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None);
        let paused = copy.pause_at(2.75).unwrap();
        assert_eq!(paused.position, 1.75, "in the section's first repeat");
        let resumed = paused.resume_at(10.0);
        assert_eq!(resumed.position_at(10.0), Some(1.75));
        assert_eq!(resumed.position_at(10.5), Some(1.25), "round the section");
        assert_eq!(resumed.ends_at(), None, "a loop goes on until stopped");
        let whole = CopyTiming::new(0.0, 0.0, 2.0, SoundLoop::Whole, Some(5.0)).pause_at(3.0).unwrap();
        assert_eq!((whole.position, whole.play_left), (1.0, Some(2.0)));
        assert_eq!(whole.resume_at(4.0).ends_at(), Some(6.0));
    }

    #[test]
    fn a_copy_paused_before_its_start_resumes_from_its_first_position() {
        let copy = CopyTiming::new(5.0, 0.5, 2.0, SoundLoop::Off, Some(1.0));
        let paused = copy.pause_at(4.0).unwrap();
        assert_eq!((paused.position, paused.play_left), (0.5, Some(1.0)), "all of its play time is left");
        assert_eq!(paused.resume_at(6.0).ends_at(), Some(7.0));
        assert!(copy.pause_at(6.0).is_none(), "ended by then");
        assert!(copy.pause_at(f64::NAN).is_none());
    }

    #[test]
    fn late_starts_follow_the_policy() {
        let keep = LateStartPolicy { drop_late_one_offs: false, ..LateStartPolicy::default() };
        assert_eq!(resolve_start(1.0, 4.0, 0.0, false, true, keep), StartDecision::At(4.0));
        let policy = LateStartPolicy::default();
        assert_eq!(resolve_start(3.97, 4.0, 0.0, false, true, policy), StartDecision::At(4.0), "within the tolerance");
        assert_eq!(resolve_start(f64::NAN, 4.0, 0.02, false, false, policy), StartDecision::At(4.02));
    }

    #[test]
    fn a_seek_keeps_what_waits_for_a_later_time_and_stops_what_sounds() {
        assert!(survives_seek(10.0, false, 10.0), "a play at the new position itself is kept");
        assert!(survives_seek(30.0, false, 2.0), "a seek back keeps a play for later");
        assert!(!survives_seek(9.99, false, 10.0), "a seek forward over a play drops it");
        assert!(!survives_seek(40.0, true, 2.0), "a sounding copy stops");
        assert!(!survives_seek(f64::NAN, false, 0.0));
    }
}
