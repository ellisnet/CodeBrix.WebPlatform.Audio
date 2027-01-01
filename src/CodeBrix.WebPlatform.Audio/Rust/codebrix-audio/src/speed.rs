//! The SPEED of one playing copy of a loaded sound, as arithmetic: how fast it runs through its
//! samples compared with how it was recorded (2 = twice as fast and an octave higher: pitch follows
//! speed), changed while it plays at exact timeline times, at once or along a straight line, and
//! where in the sound it is after all that.
//!
//! The speed stands on top of the timeline's rate: a copy at speed 2 on a timeline at rate 0.5 is
//! heard as recorded. One second of the timeline plays `speed` seconds of the sound.

use crate::playback::{CopyTiming, PausedCopy, SoundLoop};
use crate::timeline::Timeline;

/// The slowest speed a copy plays at (slower ones are taken as it: a copy stands still by being
/// paused, not by a speed of 0).
pub const MIN_SPEED: f64 = 0.0625;

/// The fastest speed a copy plays at (faster ones are taken as it).
pub const MAX_SPEED: f64 = 16.0;

/// A speed kept to what a copy can play at ([`MIN_SPEED`] .. [`MAX_SPEED`]); None for one that is
/// not a number.
///
/// ```
/// use codebrix_audio::speed::{checked_speed, MAX_SPEED, MIN_SPEED};
///
/// assert_eq!(checked_speed(1.5), Some(1.5));
/// assert_eq!((checked_speed(0.0), checked_speed(1e9)), (Some(MIN_SPEED), Some(MAX_SPEED)));
/// assert_eq!(checked_speed(f64::NAN), None);
/// ```
pub fn checked_speed(speed: f64) -> Option<f64> {
    (!speed.is_nan()).then(|| speed.clamp(MIN_SPEED, MAX_SPEED))
}

/// A moment the speed is known at; between two of them it runs in a straight line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Knot {
    /// Timeline seconds.
    time: f64,
    speed: f64,
    /// Seconds of the sound played from the curve's first knot until `time`.
    played: f64,
}

/// The speed of one copy over the timeline: a line through its changes, as it was before the first
/// of them and as it is after the last.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpeedCurve {
    /// At least one, in time order; two at one time are a jump.
    knots: Vec<Knot>,
}

/// One change for a browser parameter on the audio clock (see [`SpeedCurve::events`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SpeedEvent {
    /// The value from audio-clock time `at` on.
    Set { value: f64, at: f64 },
    /// A straight line from the event before to `value` at audio-clock time `at`.
    Ramp { value: f64, at: f64 },
}

impl SpeedCurve {
    /// One speed all along; what is played is counted from timeline time `start`.
    pub(crate) fn constant(start: f64, speed: f64) -> SpeedCurve {
        SpeedCurve { knots: vec![Knot { time: start, speed: checked_speed(speed).unwrap_or(1.0), played: 0.0 }] }
    }

    /// True while nothing is changed: the speed is one and the same all along.
    pub(crate) fn is_constant(&self) -> bool {
        self.knots.iter().all(|k| k.speed == self.knots[0].speed)
    }

    /// The speed at timeline time `time`.
    pub(crate) fn speed_at(&self, time: f64) -> f64 {
        let after = self.knots.partition_point(|k| k.time <= time);
        match (after.checked_sub(1).map(|i| self.knots[i]), self.knots.get(after)) {
            (Some(a), Some(b)) => a.speed + (b.speed - a.speed) * (time - a.time) / (b.time - a.time),
            (Some(a), None) => a.speed,
            (None, _) => self.knots[0].speed,
        }
    }

    /// The speed after every change asked for so far.
    pub(crate) fn target(&self) -> f64 {
        self.knots.last().map_or(1.0, |k| k.speed)
    }

    /// Seconds of the sound played from the curve's start until timeline time `time` (negative
    /// before it).
    pub(crate) fn played_at(&self, time: f64) -> f64 {
        let after = self.knots.partition_point(|k| k.time <= time);
        let from = self.knots[after.saturating_sub(1)];
        from.played + (time - from.time) * (from.speed + self.speed_at(time)) / 2.0
    }

    /// The timeline time at which `played` seconds of the sound have been played: the inverse of
    /// [`played_at`](Self::played_at).
    pub(crate) fn time_of(&self, played: f64) -> f64 {
        let after = self.knots.partition_point(|k| k.played <= played);
        let from = self.knots[after.saturating_sub(1)];
        let left = played - from.played;
        let slope = match (after > 0).then(|| self.knots.get(after)).flatten() {
            Some(to) => (to.speed - from.speed) / (to.time - from.time),
            None => 0.0,
        };
        // from.speed t + slope t^2 / 2 = left, solved so that a slope of 0 is no special case.
        let root = (from.speed * from.speed + 2.0 * slope * left).max(0.0).sqrt();
        from.time + 2.0 * left / (from.speed + root)
    }

    /// The speed goes to `to` from timeline time `at` on: in a straight line over `seconds`, or at
    /// once (0). It takes the place of every change at or after `at`.
    pub(crate) fn change(&mut self, at: f64, to: f64, seconds: f64) {
        let here = Knot { time: at, speed: self.speed_at(at), played: self.played_at(at) };
        self.knots.retain(|k| k.time < at);
        self.knots.push(here);
        let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.knots.push(Knot { time: at + seconds, speed: to, played: here.played + seconds * (here.speed + to) / 2.0 });
    }

    /// Forgets the changes that were over before timeline time `time` (what was played until then
    /// stays counted).
    pub(crate) fn forget_before(&mut self, time: f64) {
        let after = self.knots.partition_point(|k| k.time <= time);
        if after > 1 {
            self.knots.drain(..after - 1);
        }
    }

    /// What a browser's playback-rate parameter is told so that a copy runs at this speed on
    /// `timeline`, whose rate (a change of it still to come included) multiplies it: the value at
    /// audio-clock time `now`, and every change after it in order. None when the timeline does not
    /// map to the audio clock (stopped).
    pub(crate) fn events(&self, timeline: &Timeline, now: f64) -> Option<(f64, Vec<SpeedEvent>)> {
        let change = timeline.rate_change().filter(|(_, at)| *at > now);
        let before = if change.is_some() { timeline.rate_before_change() } else { timeline.rate() };
        // The timeline's rate just before and from audio-clock time `t` on.
        let rate_before = |t: f64| match change {
            Some((rate, at)) if t > at => rate,
            _ => before,
        };
        let rate_from = |t: f64| match change {
            Some((rate, at)) if t >= at => rate,
            _ => before,
        };
        let first = self.speed_at(timeline.time_for_audio(now)?) * rate_from(now);
        let mut events = Vec::new();
        // The stretches of the curve still to come, each on the audio clock.
        let mut pieces: Vec<(f64, f64, Knot, Knot)> = Vec::new();
        for pair in self.knots.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (from, to) = (timeline.audio_time_for(a.time)?, timeline.audio_time_for(b.time)?);
            if to > now || (to == from && from > now) {
                pieces.push((from, to, a, b));
            }
        }
        let mut changed = change;
        for (from, to, a, b) in pieces {
            // (Straight in timeline time: a change of the rate on the way bends it on the audio clock.)
            let at = |t: f64| timeline.time_for_audio(t).map_or(a.speed, |time| a.speed + (b.speed - a.speed) * ((time - a.time) / (b.time - a.time)).clamp(0.0, 1.0));
            let begin = from.max(now);
            if let Some((rate, when)) = changed {
                if when <= begin {
                    // (Between two changes of the curve, or before the first: the speed stands.)
                    events.push(SpeedEvent::Set { value: a.speed * rate, at: when });
                    changed = None;
                }
            }
            if to <= from {
                events.push(SpeedEvent::Set { value: b.speed * rate_from(to), at: to });
                continue;
            }
            if a.speed == b.speed {
                continue;
            }
            events.push(SpeedEvent::Set { value: at(begin) * rate_from(begin), at: begin });
            if let Some((rate, when)) = changed {
                if when < to {
                    events.push(SpeedEvent::Ramp { value: at(when) * rate_before(when), at: when });
                    events.push(SpeedEvent::Set { value: at(when) * rate, at: when });
                    changed = None;
                }
            }
            events.push(SpeedEvent::Ramp { value: b.speed * rate_before(to), at: to });
        }
        if let Some((rate, when)) = changed {
            events.push(SpeedEvent::Set { value: self.speed_at(timeline.time_for_audio(when)?) * rate, at: when });
        }
        Some((first, events))
    }
}

/// One copy as it runs: its timing as it was started, and its speed since.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CopyRun {
    /// As it was started (its `speed` the one it started with); a stop sets `play_for`.
    pub(crate) timing: CopyTiming,
    curve: SpeedCurve,
}

impl CopyRun {
    pub(crate) fn new(timing: CopyTiming) -> CopyRun {
        CopyRun { timing, curve: SpeedCurve::constant(timing.start_time, timing.speed) }
    }

    /// The speed over the timeline.
    pub(crate) fn curve(&self) -> &SpeedCurve {
        &self.curve
    }

    /// When it ends, every change of its speed known so far counted in ([`CopyTiming::ends_at`]).
    pub(crate) fn ends_at(&self) -> Option<f64> {
        let natural = (self.timing.looping == SoundLoop::Off).then(|| self.curve.time_of((self.timing.duration - self.timing.offset).max(0.0)));
        let stop = self.timing.play_for.map(|p| self.timing.start_time + p.max(0.0));
        match (natural, stop) {
            (Some(n), Some(s)) => Some(n.min(s)),
            (n, s) => n.or(s),
        }
    }

    /// Where in the sound it is at timeline time `time` ([`CopyTiming::position_at`]).
    pub(crate) fn position_at(&self, time: f64) -> Option<f64> {
        if time.is_nan() || time < self.timing.start_time || self.ends_at().is_some_and(|end| time >= end) {
            return None;
        }
        Some(self.timing.round_the_loop(self.timing.offset + self.curve.played_at(time)))
    }

    /// The position it reports ([`CopyTiming::position_or_start_at`]).
    pub(crate) fn position_or_start_at(&self, time: f64) -> Option<f64> {
        if !time.is_finite() {
            return None;
        }
        self.position_at(time.max(self.timing.start_time))
    }

    /// The copy paused at `at` ([`CopyTiming::pause_at`]), to go on at the speed it was going to.
    pub(crate) fn pause_at(&self, at: f64) -> Option<PausedCopy> {
        let position = self.position_or_start_at(at)?;
        let from = at.max(self.timing.start_time);
        let play_left = self.timing.play_for.map(|play| (self.timing.start_time + play - from).max(0.0));
        let speed = self.curve.target();
        Some(PausedCopy { at, position, duration: self.timing.duration, looping: self.timing.looping, play_left, speed })
    }

    /// Changes the speed from timeline time `at` on ([`SpeedCurve::change`]); what is over by
    /// `forget` is not kept.
    pub(crate) fn change_speed(&mut self, at: f64, to: f64, seconds: f64, forget: f64) {
        self.curve.forget_before(forget);
        self.curve.change(at.max(self.timing.start_time), to, seconds);
    }

    /// Ends it at timeline time `end`.
    pub(crate) fn stop_at(&mut self, end: f64) {
        self.timing.play_for = Some((end - self.timing.start_time).max(0.0));
    }

    /// Its timing seen from timeline time `time`: as it was started while its speed was never
    /// changed; else a timing that begins at `time` where the copy is then, at its speed then - so
    /// that it tells the position for as long as the speed stays.
    pub(crate) fn timing_at(&self, time: f64) -> CopyTiming {
        if self.curve.is_constant() || time <= self.timing.start_time {
            return self.timing;
        }
        match self.position_at(time) {
            Some(position) => CopyTiming {
                start_time: time,
                offset: position,
                play_for: self.timing.play_for.map(|p| (self.timing.start_time + p - time).max(0.0)),
                speed: self.curve.speed_at(time),
                ..self.timing
            },
            None => self.timing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::ClockReading;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn run(offset: f64, duration: f64, looping: SoundLoop, play_for: Option<f64>, speed: f64) -> CopyRun {
        CopyRun::new(CopyTiming::new(10.0, offset, duration, looping, play_for).at_speed(speed))
    }

    #[test]
    fn a_curve_counts_what_was_played_and_finds_the_time_again() {
        let mut curve = SpeedCurve::constant(10.0, 1.0);
        curve.change(12.0, 3.0, 2.0);
        curve.change(20.0, 0.5, 0.0);
        // 2 s at 1, 2 s at 2 on average, 6 s at 3, then half speed.
        for (time, played) in [(9.0, -1.0), (11.0, 1.0), (12.0, 2.0), (13.0, 3.5), (14.0, 6.0), (20.0, 24.0), (22.0, 25.0)] {
            assert!(near(curve.played_at(time), played), "at {time}: {}", curve.played_at(time));
            assert!(near(curve.time_of(played), time), "{played} played: {}", curve.time_of(played));
        }
        assert!(near(curve.speed_at(13.0), 2.0) && curve.speed_at(20.0) == 0.5 && curve.speed_at(0.0) == 1.0);
        let before = curve.played_at(21.0);
        curve.forget_before(20.5);
        assert!(near(curve.played_at(21.0), before), "what was played stays counted");
        assert_eq!(curve.knots.len(), 1);
    }

    #[test]
    fn a_change_during_a_ramp_goes_on_from_the_speed_reached() {
        let mut curve = SpeedCurve::constant(0.0, 1.0);
        curve.change(1.0, 2.0, 1.0);
        curve.change(1.5, 1.0, 0.5);
        assert!(near(curve.speed_at(1.5), 1.5) && near(curve.speed_at(1.75), 1.25) && curve.speed_at(5.0) == 1.0);
        assert!(near(curve.played_at(2.0), 1.0 + 0.5 * 1.25 + 0.5 * 1.25));
    }

    #[test]
    fn many_small_changes_do_not_drift() {
        // A speed that follows a moving source, changed every frame: the position is the sum.
        let mut copy = run(0.0, 1000.0, SoundLoop::Off, None, 1.0);
        let mut expected = 0.0;
        let mut speed = 1.0;
        for frame in 0..6_000 {
            let at = 10.0 + f64::from(frame) / 60.0;
            let to = 1.0 + 0.1 * (f64::from(frame) / 40.0).sin();
            copy.change_speed(at, to, 1.0 / 60.0, at - 1.0);
            expected += (speed + to) / 2.0 / 60.0;
            speed = to;
        }
        assert!((copy.position_at(110.0).unwrap() - expected).abs() < 1e-6);
        assert!(copy.curve.knots.len() < 200, "old changes are forgotten");
    }

    #[test]
    fn a_faster_copy_ends_sooner_and_a_change_moves_its_end() {
        let mut copy = run(1.0, 5.0, SoundLoop::Off, None, 2.0);
        assert_eq!(copy.ends_at(), Some(12.0));
        assert_eq!(copy.position_at(11.0), Some(3.0));
        copy.change_speed(11.0, 0.5, 0.0, 0.0);
        assert_eq!(copy.ends_at(), Some(15.0));
        assert_eq!(copy.position_at(13.0), Some(4.0));
        assert_eq!(copy.position_at(15.0), None);
        // A stop, and the time it may play, are times of the timeline: the speed does not move them.
        let mut limited = run(0.0, 9.0, SoundLoop::Whole, Some(4.0), 2.0);
        limited.change_speed(11.0, 4.0, 1.0, 0.0);
        assert_eq!(limited.ends_at(), Some(14.0));
        limited.stop_at(12.5);
        assert_eq!(limited.ends_at(), Some(12.5));
    }

    #[test]
    fn a_loop_goes_round_at_any_speed() {
        let mut copy = run(0.0, 4.0, SoundLoop::Section { start: 1.0, end: 2.0 }, None, 2.0);
        assert_eq!(copy.position_at(10.5), Some(1.0));
        assert_eq!(copy.position_at(11.25), Some(1.5), "2.5 s played: once round and a half");
        copy.change_speed(11.25, 1.0, 0.0, 0.0);
        assert_eq!(copy.position_at(12.0), Some(1.25));
        assert_eq!(copy.ends_at(), None);
    }

    #[test]
    fn a_pause_keeps_the_speed_it_was_going_to() {
        let mut copy = run(0.0, 9.0, SoundLoop::Off, Some(8.0), 1.0);
        copy.change_speed(11.0, 2.0, 2.0, 0.0);
        let paused = copy.pause_at(12.0).unwrap();
        assert!(near(paused.position, 1.0 + 1.25) && paused.speed == 2.0 && paused.play_left == Some(6.0));
        let resumed = paused.resume_at(20.0);
        assert!(near(resumed.position_at(21.0).unwrap(), 4.25) && near(resumed.ends_at().unwrap(), 20.0 + 6.75 / 2.0));
    }

    #[test]
    fn a_timing_asked_for_tells_the_position_from_then_on() {
        let mut copy = run(0.5, 4.0, SoundLoop::Whole, None, 2.0);
        assert_eq!(copy.timing_at(11.0), copy.timing, "never changed: as it was started");
        copy.change_speed(11.0, 1.0, 0.0, 0.0);
        let timing = copy.timing_at(12.0);
        assert_eq!((timing.start_time, timing.offset, timing.speed), (12.0, 3.5, 1.0));
        assert_eq!(timing.position_or_start_at(13.0), copy.position_or_start_at(13.0));
    }

    fn timeline() -> Timeline {
        let mut timeline = Timeline::new();
        timeline.start_on_frames(ClockReading::frame(0.0));
        timeline.start_audio(ClockReading::audio(0.0, 100.0));
        timeline
    }

    #[test]
    fn the_browser_is_told_the_speed_times_the_timelines_rate() {
        let mut timeline = timeline();
        let zero = timeline.time_for_audio(100.0).unwrap();
        let mut curve = SpeedCurve::constant(zero, 1.0);
        assert_eq!(curve.events(&timeline, 100.0), Some((1.0, Vec::new())));
        curve.change(zero + 1.0, 2.0, 1.0);
        let (value, events) = curve.events(&timeline, 100.5).unwrap();
        assert_eq!((value, events), (1.0, vec![SpeedEvent::Set { value: 1.0, at: 101.0 }, SpeedEvent::Ramp { value: 2.0, at: 102.0 }]));
        // In the middle of the line: from the value it has then, to the same end.
        let (value, events) = curve.events(&timeline, 101.5).unwrap();
        assert_eq!((value, events), (1.5, vec![SpeedEvent::Set { value: 1.5, at: 101.5 }, SpeedEvent::Ramp { value: 2.0, at: 102.0 }]));
        assert_eq!(curve.events(&timeline, 103.0), Some((2.0, Vec::new())), "over");
        // The timeline changes its rate in the middle of the line.
        assert!(timeline.set_rate_at(2.0, ClockReading::audio(1_000.0, 101.0), 101.5));
        let (value, events) = curve.events(&timeline, 101.25).unwrap();
        assert_eq!(value, 1.25);
        assert_eq!(
            events,
            vec![
                SpeedEvent::Set { value: 1.25, at: 101.25 },
                SpeedEvent::Ramp { value: 1.5, at: 101.5 },
                SpeedEvent::Set { value: 3.0, at: 101.5 },
                SpeedEvent::Ramp { value: 4.0, at: 101.75 },
            ]
        );
    }

    #[test]
    fn a_rate_change_beside_the_speeds_own_changes_is_told_too() {
        let mut timeline = timeline();
        let zero = timeline.time_for_audio(100.0).unwrap();
        let mut curve = SpeedCurve::constant(zero, 2.0);
        curve.change(zero + 3.0, 1.0, 0.0);
        assert!(timeline.set_rate_at(0.5, ClockReading::audio(0.0, 100.0), 101.0));
        let (value, events) = curve.events(&timeline, 100.0).unwrap();
        assert_eq!(value, 2.0);
        assert_eq!(events, vec![SpeedEvent::Set { value: 1.0, at: 101.0 }, SpeedEvent::Set { value: 0.5, at: 105.0 }], "first the rate, then the speed at its timeline time");
        let steady = SpeedCurve::constant(zero, 2.0);
        assert_eq!(steady.events(&timeline, 100.0), Some((2.0, vec![SpeedEvent::Set { value: 1.0, at: 101.0 }])));
        assert_eq!(steady.events(&Timeline::new(), 0.0), None, "nothing maps before audio started");
    }
}
