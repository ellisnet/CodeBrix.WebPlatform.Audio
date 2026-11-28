//! Cutting sound without a click, as plain decisions the browser layer carries out.
//!
//! Sound cut off at a sample that is not 0 clicks (a "pop"). So EVERY way the engine cuts sound
//! that is sounding fades it out over a few milliseconds first (the engine's `declick` option,
//! 5 ms by default), and every way sound comes back after a cut fades it in:
//!
//! - ONE SOUND OR STREAM is cut ([`cut_piece`]): a stop, a release of a loaded sound while it plays,
//!   the copy limit stopping the oldest copy, a timeline seek (the old position fades out, the new
//!   one fades in - [`fades_in_after`]), a stream stopped or closed, stop-all. The sound's own gain
//!   ramps to 0 from the cut over the fade, its buffers stop at the fade's end, and its nodes are
//!   let go after that.
//! - THE WHOLE OUTPUT is stopped by the browser's hard stop (the audio context's suspension, which
//!   the engine uses for a pause, a hidden page, a stream the timeline waits for and a rate of 0)
//!   ([`OutputGate`]): the output's gain ramps to 0 first and the suspension follows the ramp; when
//!   the output runs again it ramps back up. The same when the engine is dropped (the context is
//!   closed after the ramp), and after the browser stopped the sound by itself (it comes back
//!   faded in).
//!
//! THE TIMELINE IS NOT MOVED BY A FADE. The pause takes effect where the audio clock stops - the
//! suspension after the fade - and the timeline stands still from exactly there, so the sound and
//! the timeline stay together (resuming goes on from that same sample: no drift, however many
//! pauses). The sound faded out is the sound that was due then (nothing is moved or replayed); the
//! pause simply lands the fade's length (plus the moment the browser takes to suspend) after it
//! was asked for. Between the end of the fade and the suspension the output is silent while the
//! clock still runs (the engine asks for the suspension as soon as the fade has ended - a timer
//! on the audio clock): a few milliseconds of sound go unheard, which is inaudible, where a hard
//! stop is not.
//!
//! EVERY FADE STARTS FROM A LEVEL SET AT ITS START. A browser ramp
//! (`linearRampToValueAtTime`) runs from the parameter's PREVIOUS automation event; and setting
//! a gain's value, as a node is made, is such an event, at the moment it was made. Cancelling and
//! holding at the fade's start (`cancelAndHoldAtTime`) inserts an event only where automation is
//! under way then; on a gain that has sat at its level since it was made it inserts none, so the
//! ramp would run from the node's making - seconds earlier - and the level would drop almost to
//! 0 at the moment the fade is asked for: the very pop the fade is for (measured in Chrome: a step
//! of up to 15 times a steady tone's own largest step). So the browser layer sets the level the
//! gain has at the fade's start explicitly there, as the engine knows it ([`GainLevel`]).

/// A fade on the audio clock (seconds of the audio context): from `start` to `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FadeWindow {
    /// Where the fade begins (full level).
    pub start: f64,
    /// Where it ends (silence, for a fade out; full level, for a fade in).
    pub end: f64,
}

impl FadeWindow {
    /// A fade of `length` seconds from `start` (a length below 0 is 0).
    pub fn from(start: f64, length: f64) -> FadeWindow {
        FadeWindow { start, end: start + length.max(0.0) }
    }

    /// The level of a fade OUT at `time`: 1 before it, falling in a straight line to 0 at its end,
    /// 0 after.
    pub fn level_out(&self, time: f64) -> f64 {
        if time <= self.start {
            1.0
        } else if time >= self.end {
            0.0
        } else {
            (self.end - time) / (self.end - self.start)
        }
    }

    /// The level of a fade IN at `time`: 0 before it, rising to 1 at its end, 1 after.
    pub fn level_in(&self, time: f64) -> f64 {
        1.0 - self.level_out(time)
    }
}

/// What a de-click gain's level is, as the engine knows it (the gain of a stream's pieces, the
/// output's gate): what a fade out must start from (see the module's notes: the level is set
/// explicitly at the fade's start).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GainLevel {
    /// At 1 (the default, and after a fade in has ended).
    #[default]
    Full,
    /// At 0, waiting for a fade in still to be scheduled (a stream's gain after a cut, before the
    /// next piece).
    Silent,
    /// Rising from 0 to 1 over this window (0 before it).
    FadingIn(FadeWindow),
}

impl GainLevel {
    /// The level at `time` (on the clock of the window).
    pub fn at(&self, time: f64) -> f64 {
        match self {
            GainLevel::Full => 1.0,
            GainLevel::Silent => 0.0,
            GainLevel::FadingIn(window) => window.level_in(time),
        }
    }
}

/// What happens to one piece of sound (a stream's buffer, a sound's copy) handed to the browser,
/// when its sound is cut at a time (both in the same clock's seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PieceCut {
    /// It is over before the cut: nothing to do.
    Untouched,
    /// It sounds at the cut (or begins during the fade): it plays on, faded, and stops at this
    /// time - the end of the fade.
    StopAt(f64),
    /// It would begin after the fade: it is dropped unheard.
    Drop,
}

/// What a cut at `at` with a fade of `fade` seconds does to a piece sounding from `start` to `end`
/// (see [`PieceCut`]).
///
/// ```
/// use codebrix_audio::declick::{cut_piece, PieceCut};
///
/// assert_eq!(cut_piece(0.0, 1.0, 2.0, 0.005), PieceCut::Untouched);
/// assert_eq!(cut_piece(1.5, 2.5, 2.0, 0.005), PieceCut::StopAt(2.005));
/// assert_eq!(cut_piece(2.002, 3.0, 2.0, 0.005), PieceCut::StopAt(2.005));
/// assert_eq!(cut_piece(2.5, 3.0, 2.0, 0.005), PieceCut::Drop);
/// ```
pub fn cut_piece(start: f64, end: f64, at: f64, fade: f64) -> PieceCut {
    let fade_end = at + fade.max(0.0);
    if end <= at {
        PieceCut::Untouched
    } else if start >= fade_end {
        PieceCut::Drop
    } else {
        PieceCut::StopAt(fade_end)
    }
}

/// Whether sound that begins at `start` after a cut at `cut` comes back faded in: yes when the
/// cut stopped something that was sounding and the new sound follows it closely (within
/// `window` seconds - what is heard as one continuous sound: a seek, a rejoin). The very first
/// start of a sound is never faded in (its own attack is kept).
pub fn fades_in_after(cut: Option<f64>, start: f64, window: f64) -> bool {
    cut.is_some_and(|cut| start >= cut && start - cut <= window.max(0.0))
}

/// Where the engine's output stands against the browser's hard stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GateState {
    /// Sounding (or never stopped).
    Open,
    /// Fading out before a suspension: the suspension may be asked for at `until` (audio clock).
    Closing {
        /// The end of the fade.
        until: f64,
    },
    /// Silent (the output's gain at 0): suspended, or stopped by the browser.
    Closed,
}

/// What the engine does to its output next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GateStep {
    /// Nothing (as it is).
    Nothing,
    /// Fade the output out over this window, then ask again when it has ended.
    FadeOut(FadeWindow),
    /// The fade has not ended yet: ask again at this audio-clock time.
    WaitUntil(f64),
    /// The fade has ended: suspend now.
    Suspend,
    /// Fade the output back in over this window (from where it stands); when the output was
    /// suspended, resume it right after scheduling the fade (the clock stands still while
    /// suspended, so the fade begins with the sound).
    FadeIn(FadeWindow),
    /// The browser stopped the sound without warning: set the output's gain to 0 now, so that it
    /// fades in when the sound comes back.
    Mute,
}

/// The output gate (see the module documentation): the decisions around the browser's hard stop,
/// browser-free.
///
/// ```
/// use codebrix_audio::declick::{GateStep, OutputGate};
///
/// let mut gate = OutputGate::new(0.005, 0.0);
/// // A pause at audio time 10.0: fade out first, the suspension after the fade.
/// let GateStep::FadeOut(fade) = gate.stop_wanted(10.0) else { panic!() };
/// assert_eq!(gate.stop_wanted(10.002), GateStep::WaitUntil(fade.end));
/// assert_eq!(gate.stop_wanted(10.005), GateStep::Suspend);
/// // Resumed: the fade in begins where the (suspended) clock stands.
/// let GateStep::FadeIn(fade_in) = gate.run_wanted(10.006) else { panic!() };
/// assert_eq!(fade_in.start, 10.006);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputGate {
    state: GateState,
    fade: f64,
    lead: f64,
}

impl OutputGate {
    /// An open gate with fades of `fade` seconds, each begun `lead` seconds after the audio-clock
    /// reading it is asked with while the clock runs (the first moment that can still be
    /// scheduled: the page's view of the audio clock lags what is rendered).
    pub fn new(fade: f64, lead: f64) -> OutputGate {
        let finite = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
        OutputGate { state: GateState::Open, fade: finite(fade), lead: finite(lead) }
    }

    /// Where it stands.
    pub fn state(&self) -> GateState {
        self.state
    }

    /// The engine wants the output stopped (it will suspend the context) and the audio clock reads
    /// `audio_now`.
    pub fn stop_wanted(&mut self, audio_now: f64) -> GateStep {
        match self.state {
            GateState::Open => {
                let window = FadeWindow::from(audio_now + self.lead, self.fade);
                self.state = GateState::Closing { until: window.end };
                GateStep::FadeOut(window)
            }
            GateState::Closing { until } if audio_now < until => GateStep::WaitUntil(until),
            GateState::Closing { .. } => {
                self.state = GateState::Closed;
                GateStep::Suspend
            }
            GateState::Closed => GateStep::Nothing,
        }
    }

    /// The engine wants the output running (it will resume the context if it is not running) and
    /// the audio clock reads `audio_now`. From a fade still under way (the clock runs) the output
    /// goes back up from the first moment that can be scheduled; from silence (suspended: the
    /// clock stands still) the fade in begins where the clock stands, with the sound.
    pub fn run_wanted(&mut self, audio_now: f64) -> GateStep {
        match self.state {
            GateState::Open => GateStep::Nothing,
            GateState::Closing { .. } => {
                self.state = GateState::Open;
                GateStep::FadeIn(FadeWindow::from(audio_now + self.lead, self.fade))
            }
            GateState::Closed => {
                self.state = GateState::Open;
                GateStep::FadeIn(FadeWindow::from(audio_now, self.fade))
            }
        }
    }

    /// The browser stopped the sound by itself (an interruption, no warning).
    pub fn stopped_by_browser(&mut self) -> GateStep {
        match self.state {
            GateState::Closed => GateStep::Nothing,
            _ => {
                self.state = GateState::Closed;
                GateStep::Mute
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{ClockReading, Timeline};

    #[test]
    fn a_gain_level_is_full_silent_or_where_its_fade_in_has_reached() {
        let w = FadeWindow::from(2.0, 0.005);
        assert_eq!(GainLevel::default().at(5.0), 1.0);
        assert_eq!(GainLevel::Silent.at(5.0), 0.0);
        let rising = GainLevel::FadingIn(w);
        assert_eq!(rising.at(1.9), 0.0, "before the fade in");
        assert!((rising.at(2.0025) - 0.5).abs() < 1e-9, "half way");
        assert_eq!(rising.at(2.006), 1.0, "after it");
    }

    #[test]
    fn a_piece_is_left_faded_or_dropped_by_where_it_lies() {
        let d = 0.005;
        assert_eq!(cut_piece(0.0, 0.5, 0.5, d), PieceCut::Untouched, "ends exactly at the cut");
        assert_eq!(cut_piece(0.0, 0.6, 0.5, d), PieceCut::StopAt(0.505));
        assert_eq!(cut_piece(0.5, 0.6, 0.5, d), PieceCut::StopAt(0.505), "begins at the cut");
        assert_eq!(cut_piece(0.505, 0.6, 0.5, d), PieceCut::Drop, "begins after the fade");
        assert_eq!(cut_piece(0.0, 0.6, 0.5, 0.0), PieceCut::StopAt(0.5), "no fade: a plain stop");
    }

    #[test]
    fn a_fade_falls_and_rises_in_a_straight_line() {
        let w = FadeWindow::from(1.0, 0.004);
        assert_eq!((w.level_out(0.9), w.level_out(1.01)), (1.0, 0.0));
        assert!((w.level_out(1.002) - 0.5).abs() < 1e-9);
        assert!((w.level_in(1.001) - 0.25).abs() < 1e-9);
        assert_eq!(FadeWindow::from(1.0, -1.0).end, 1.0);
    }

    #[test]
    fn only_sound_that_follows_a_cut_closely_fades_in() {
        assert!(!fades_in_after(None, 3.0, 0.5), "a first start keeps its attack");
        assert!(fades_in_after(Some(2.9), 3.0, 0.5));
        assert!(!fades_in_after(Some(1.0), 3.0, 0.5));
        assert!(!fades_in_after(Some(3.5), 3.0, 0.5));
    }

    #[test]
    fn the_gate_fades_before_the_suspension_and_after_it() {
        let mut gate = OutputGate::new(0.005, 0.02);
        assert_eq!(gate.run_wanted(0.0), GateStep::Nothing, "open: nothing to fade in (a first start)");
        let GateStep::FadeOut(out) = gate.stop_wanted(1.0) else { panic!() };
        assert!((out.start - 1.02).abs() < 1e-12 && (out.end - 1.025).abs() < 1e-12, "{out:?}");
        assert_eq!(gate.stop_wanted(1.021), GateStep::WaitUntil(out.end));
        // Wanted running again before the fade ended: it fades back in, nothing is suspended.
        let GateStep::FadeIn(back) = gate.run_wanted(1.022) else { panic!() };
        assert!((back.start - 1.042).abs() < 1e-12);
        assert_eq!(gate.state(), GateState::Open);
        // The browser stops the sound without warning: muted, faded in when it returns.
        assert_eq!(gate.stopped_by_browser(), GateStep::Mute);
        assert_eq!(gate.stopped_by_browser(), GateStep::Nothing);
        assert!(matches!(gate.run_wanted(2.0), GateStep::FadeIn(_)));
        // No fade at all: the suspension is at once.
        let mut hard = OutputGate::new(0.0, 0.0);
        assert!(matches!(hard.stop_wanted(1.0), GateStep::FadeOut(_)));
        assert_eq!(hard.stop_wanted(1.0), GateStep::Suspend);
    }

    /// F1's hard constraint: ten pauses and resumes, each faded out before the suspension and in
    /// after it, move the timeline against the sound by NOTHING: the sound for every timeline time
    /// is heard when the timeline reads that time, before and after; a paused timeline stands
    /// still; and the sound faded out at each pause is the sound that was due there.
    #[test]
    fn ten_faded_pauses_move_the_timeline_against_the_sound_by_nothing() {
        let fade = 0.005;
        let mut timeline = Timeline::new();
        timeline.start_on_frames(ClockReading::frame(0.0));
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.set_output_delay(0.04);
        let mut gate = OutputGate::new(fade, 0.02);
        let mut clock = 0.0f64;
        // A sound placed at timeline time 30: where the browser was told to start it.
        let scheduled = timeline.audio_time_for(30.0).unwrap();
        for cycle in 0..10 {
            clock += 1.3;
            // The pause is asked for: the fade first.
            let GateStep::FadeOut(window) = gate.stop_wanted(clock) else { panic!() };
            // The sound faded out is the sound due then: the timeline still runs through the fade,
            // on the same mapping as the sound.
            let heard_at_fade = timeline.now(ClockReading::audio(0.0, window.start));
            let heard_at_end = timeline.now(ClockReading::audio(0.0, window.end));
            assert!((heard_at_end - heard_at_fade - fade).abs() < 1e-12, "cycle {cycle}");
            // The timer comes a little after the fade's end (0..3 ms); the suspension follows.
            let late = (cycle as f64) * 0.0003;
            clock = window.end + late;
            assert_eq!(gate.stop_wanted(clock), GateStep::Suspend);
            // The browser suspends a moment later still; the clock stops there.
            clock += 0.0012;
            let reading = ClockReading::audio(0.0, clock);
            timeline.pause(reading);
            timeline.hold_reference(reading);
            let paused = timeline.now(reading);
            // Paused: standing still (the clock does not move while suspended).
            for _ in 0..5 {
                assert_eq!(timeline.now(ClockReading::audio(0.0, clock)), paused);
            }
            // Resumed: the fade in begins at the clock where it stood; the timeline goes on from it.
            let GateStep::FadeIn(window_in) = gate.run_wanted(clock) else { panic!() };
            assert_eq!(window_in.start, clock);
            timeline.resume(ClockReading::audio(0.0, clock));
            assert_eq!(timeline.now(ClockReading::audio(0.0, clock)), paused);
        }
        // The sound placed before all this is still exactly where the timeline puts it.
        assert!((timeline.audio_time_for(30.0).unwrap() - scheduled).abs() < 1e-12);
        let heard = timeline.now(ClockReading::audio(0.0, scheduled + 0.04));
        assert!((heard - 30.0).abs() < 1e-12, "drift {}", heard - 30.0);
    }
}
