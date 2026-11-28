//! The timing of one playing copy of a LOADED sound (a decoded effect or a finished block of
//! samples), as timeline arithmetic: where in the sound it is at a timeline time, when it ends, and
//! what becomes of a start asked for at a time already past or before audio has started. The
//! browser layer starts an `AudioBufferSourceNode` with these numbers; analysis of a playing sound
//! looks up its samples with [`CopyTiming::position_at`].
//!
//! Timeline seconds and seconds of the sound are the same thing here: the sound's playback rate
//! follows the timeline's rate (pitch shifts), so one second of the timeline plays one second of
//! the sound at any rate.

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
    /// The longest it plays, in seconds (None: to its end, or for ever when it loops).
    pub play_for: Option<f64>,
}

impl CopyTiming {
    /// The timing of a copy of a sound of `duration` seconds started at timeline time
    /// `start_time` from `offset` seconds into it.
    pub fn new(start_time: f64, offset: f64, duration: f64, looping: SoundLoop, play_for: Option<f64>) -> CopyTiming {
        let duration = duration.max(0.0);
        let offset = if offset.is_finite() { offset.clamp(0.0, duration) } else { 0.0 };
        CopyTiming { start_time, offset, duration, looping: looping.checked(duration), play_for: play_for.filter(|d| d.is_finite()).map(|d| d.max(0.0)) }
    }

    /// The timeline time at which it ends; None for a loop that plays until stopped.
    pub fn ends_at(&self) -> Option<f64> {
        let natural = match self.looping {
            SoundLoop::Off => Some(self.duration - self.offset),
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
        let elapsed = self.offset + (time - self.start_time);
        Some(match self.looping {
            SoundLoop::Off => elapsed,
            SoundLoop::Whole if self.duration > 0.0 => elapsed % self.duration,
            SoundLoop::Whole => 0.0,
            SoundLoop::Section { start, end } if elapsed >= end => start + (elapsed - end) % (end - start),
            SoundLoop::Section { .. } => elapsed,
        })
    }

    /// True while it is heard at `time`.
    pub fn playing_at(&self, time: f64) -> bool {
        self.position_at(time).is_some()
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
