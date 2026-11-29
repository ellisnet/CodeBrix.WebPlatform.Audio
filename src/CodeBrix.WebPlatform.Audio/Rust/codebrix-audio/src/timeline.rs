//! The ONE continuous timeline pictures and sound share, as pure arithmetic: every clock reading
//! is passed in, so every case is testable without a browser.
//!
//! - Before audio has started (the browser keeps the audio clock stopped until the first click or
//!   tap), the timeline advances on browser frame time (performance time, in milliseconds).
//! - When audio starts, the audio clock takes over FROM THE SAME VALUE: no jump.
//! - Pause, resume, seek and rate re-anchor the timeline at the moment they happen, so it never
//!   jumps except by a seek. While stopped (paused, or interrupted - the audio stopped by itself)
//!   it stands still.
//! - The timeline time reported ([`Timeline::now`], [`Timeline::time_at_frame`]) is the time AS
//!   HEARD: the audio clock minus the output delay the browser reports (times the rate), plus an
//!   application offset (a calibration setting). Sound for timeline time `T` is put into the
//!   output at [`Timeline::audio_time_for`]`(T)`, and so is heard when [`Timeline::now`] reads `T`
//!   (plus the application offset); [`Timeline::time_for_audio`] is the inverse (the timeline time
//!   whose sound starts at an audio-clock time).
//! - THE APPLICATION OFFSET shifts what PICTURES are told "now" is, against the sound, and nothing
//!   else: with an offset of `s`, [`Timeline::now`] and [`Timeline::time_at_frame`] read `s`
//!   seconds LATER than the sound being heard, so whatever is drawn from them happens `s` earlier
//!   against the sound. If your picture is LATE against the sound by 80 ms, set +0.080. Sound is
//!   not moved by it: where sound for a timeline time is scheduled does not change. A new offset
//!   is taken over gradually ([`Timeline::aim_application_offset`],
//!   [`Timeline::step_application_offset`]) - the time reported runs a little faster or slower
//!   until it has, never jumping and never running backwards - and only while the timeline runs;
//!   so it is no move of the timeline and is not counted in [`Timeline::seek_count`]. Taken over
//!   at once ([`Timeline::set_application_offset`]) it is a jump, and is counted.
//! - The rate is how fast the timeline runs against real time (1 = real time); audio playback
//!   speed follows it (pitch shifts). On the audio clock a rate change can be made to take effect
//!   at an audio-clock time a little ahead ([`Timeline::set_rate_at`]): the browser layer changes
//!   the playing sound's speed at exactly that time too, so sound and timeline change together
//!   instead of at two moments a message's journey apart.
//!
//! - A STOPPED TIMELINE STANDS STILL, whatever happens meanwhile: a new output delay the browser
//!   reports is taken over a little at a time ([`Timeline::aim_output_delay`],
//!   [`Timeline::step_output_delay`]) only while the timeline runs, so that the time as heard
//!   neither jumps nor moves while paused.
//!
//! [`TimelineState`] is the platform's own type (`codebrix_webplatform::timeline::TimelineState`,
//! re-exported here), so the engine's state compares directly with what every provider and every
//! frame of the platform carries.

/// Where the timeline stands: the PLATFORM's type (`codebrix_webplatform::timeline::TimelineState`,
/// the same type under this crate's path). `NotStarted`: audio has not started and the timeline
/// runs on frame time; `Running`: on the audio clock (or carrying on with frame time after an
/// interruption); `Stopped`: paused by the application, or interrupted.
pub use codebrix_webplatform_types::timeline::TimelineState;

/// One reading of the clocks, taken together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClockReading {
    /// Performance time in milliseconds (the `performance.now()` scale, which animation-frame
    /// timestamps use).
    pub performance_ms: f64,
    /// The audio clock in seconds (the audio context's current time) read at that moment; None
    /// while there is no running audio clock.
    pub audio_time: Option<f64>,
}

impl ClockReading {
    /// A reading of performance time only (before audio starts).
    pub fn frame(performance_ms: f64) -> ClockReading {
        ClockReading { performance_ms, audio_time: None }
    }

    /// A reading of both clocks.
    pub fn audio(performance_ms: f64, audio_time: f64) -> ClockReading {
        ClockReading { performance_ms, audio_time: Some(audio_time) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Frames,
    Audio,
}

/// The timeline. All times in seconds unless named otherwise.
#[derive(Clone, Debug)]
pub struct Timeline {
    state: TimelineState,
    source: Source,
    paused: bool,
    interrupted: bool,
    rate: f64,
    /// As-heard timeline time at the anchor.
    heard_base: f64,
    /// The source clock's reading at the anchor (seconds: performance time / 1000, or audio time).
    reference_base: f64,
    output_delay: f64,
    offset: f64,
    started: bool,
    fallen_back: bool,
    seeks: u64,
    /// A rate change still to come: the new rate, and the audio-clock time it takes effect at.
    rate_change: Option<(f64, f64)>,
    /// The output delay the timeline is moving toward, a little at each step while it runs.
    delay_target: Option<f64>,
    /// The application offset the timeline is moving toward, a little at each step while it runs.
    offset_target: Option<f64>,
}

/// The most (seconds) the audio clock may have moved on after the timeline was stopped for the stopped
/// timeline to move with it ([`Timeline::hold_reference`]).
pub const HOLD_CATCH_UP: f64 = 0.1;

/// A seek to within this many seconds (a millisecond) of the timeline's current time is no seek at all
/// ([`Timeline::seek`]): a clock that takes control of the timeline and hands over its own time, which is the
/// timeline's, moves nothing. (Not one sample: the time read a moment earlier differs from the time the seek reads by
/// what passed in between, and browsers coarsen their performance clock to a tenth of a millisecond or more.)
pub const SAME_TIME: f64 = 0.001;

impl Default for Timeline {
    fn default() -> Self {
        Timeline::new()
    }
}

impl Timeline {
    /// A timeline at 0, not started, at rate 1; it starts advancing on frame time with the first
    /// reading it is given (see [`Timeline::start_on_frames`]).
    pub fn new() -> Timeline {
        Timeline {
            state: TimelineState::NotStarted,
            source: Source::Frames,
            paused: false,
            interrupted: false,
            rate: 1.0,
            heard_base: 0.0,
            reference_base: 0.0,
            output_delay: 0.0,
            offset: 0.0,
            started: false,
            fallen_back: false,
            seeks: 0,
            rate_change: None,
            delay_target: None,
            offset_target: None,
        }
    }

    /// Where the timeline stands.
    pub fn state(&self) -> TimelineState {
        self.state
    }

    /// True once the audio clock has taken over (and not fallen back to frame time since; see
    /// [`Timeline::run_on_frames`]).
    pub fn audio_started(&self) -> bool {
        self.source == Source::Audio
    }

    /// True while the timeline runs on frame time after the audio had started (an interruption
    /// handled by carrying on; see [`Timeline::run_on_frames`]).
    pub fn is_running_on_frames(&self) -> bool {
        self.fallen_back
    }

    /// True while the application has it paused.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// True while the audio has stopped by itself (and the timeline with it).
    pub fn is_interrupted(&self) -> bool {
        self.interrupted
    }

    /// The rate against real time: the one asked for last (a change still to come included; see
    /// [`rate_change`](Self::rate_change)).
    pub fn rate(&self) -> f64 {
        self.rate_change.map_or(self.rate, |(rate, _)| rate)
    }

    /// The rate in effect until a change still to come takes effect (the same as
    /// [`rate`](Self::rate) when none is).
    pub fn rate_before_change(&self) -> f64 {
        self.rate
    }

    /// A rate change asked for with [`set_rate_at`](Self::set_rate_at) whose audio-clock time
    /// may not have come yet: (the new rate, that time). Sound started meanwhile changes its
    /// speed at that time too.
    pub fn rate_change(&self) -> Option<(f64, f64)> {
        self.rate_change
    }

    /// The output delay in use, in seconds.
    pub fn output_delay(&self) -> f64 {
        self.output_delay
    }

    /// The application offset in use, in seconds (while a new one is being taken over, the part
    /// taken over so far; [`application_offset_target`](Self::application_offset_target) is
    /// where it is going).
    pub fn application_offset(&self) -> f64 {
        self.offset
    }

    /// The application offset aimed at and not yet reached, if any.
    pub fn application_offset_target(&self) -> Option<f64> {
        self.offset_target
    }

    /// Starts the frame-time phase at the timeline's current value, at this reading. Called with the
    /// first frame; the timeline does not advance before it.
    pub fn start_on_frames(&mut self, reading: ClockReading) {
        if !self.started {
            self.started = true;
            self.reference_base = reading.performance_ms / 1000.0;
        }
    }

    fn running(&self) -> bool {
        self.started && !self.paused && !self.interrupted
    }

    fn reference_of(&self, reading: &ClockReading) -> f64 {
        match self.source {
            Source::Frames => reading.performance_ms / 1000.0,
            Source::Audio => reading.audio_time.unwrap_or(self.reference_base),
        }
    }

    fn heard_at_reference(&self, reference: f64) -> f64 {
        if !self.running() {
            return self.heard_base;
        }
        match self.rate_change {
            Some((rate, at)) if reference >= at => self.heard_base + (at - self.reference_base) * self.rate + (reference - at) * rate,
            _ => self.heard_base + (reference - self.reference_base) * self.rate,
        }
    }

    /// The anchor moves to a rate change whose time `reference` has reached (nothing changes in
    /// what the timeline reads: the change was already counted from its time).
    fn take_due_change(&mut self, reference: f64) {
        if let Some((rate, at)) = self.rate_change {
            if reference >= at && self.source == Source::Audio {
                if self.running() {
                    self.heard_base += (at - self.reference_base) * self.rate;
                }
                self.reference_base = at;
                self.rate = rate;
                self.rate_change = None;
            }
        }
    }

    /// Takes over a rate change whose audio-clock time this reading has reached (what the timeline
    /// reads does not change; the change simply stops being one still to come). The engine calls
    /// it every frame.
    pub fn settle_rate_change(&mut self, reading: ClockReading) {
        if self.source == Source::Audio {
            let reference = self.reference_of(&reading);
            self.take_due_change(reference);
        }
    }

    /// Applies a change still to come at once (the clock it was timed on is left).
    fn take_change_now(&mut self) {
        if let Some((rate, _)) = self.rate_change.take() {
            self.rate = rate;
        }
    }

    /// The timeline time now, AS HEARD.
    pub fn now(&self, reading: ClockReading) -> f64 {
        self.heard_at_reference(self.reference_of(&reading))
    }

    /// The timeline time of the sound being put into the output now (as heard plus the output
    /// delay, without the application offset): what scheduling counts from.
    pub fn output_time(&self, reading: ClockReading) -> f64 {
        if self.source == Source::Audio && self.running() && self.rate_change.is_some() {
            // What is put out now is heard the output delay later, at the rate in effect then.
            return self.heard_at_reference(self.reference_of(&reading) + self.output_delay) - self.offset;
        }
        self.now(reading) + self.delay_term() - self.offset
    }

    fn delay_term(&self) -> f64 {
        if self.source == Source::Audio {
            self.output_delay * self.rate
        } else {
            0.0
        }
    }

    /// The timeline time (as heard) that a browser animation-frame timestamp (milliseconds, the
    /// performance-time scale) corresponds to. On the audio clock the reading relates the two
    /// clocks: the audio time at the frame is `audio_time + (timestamp - performance_ms) / 1000`.
    pub fn time_at_frame(&self, timestamp_ms: f64, reading: ClockReading) -> f64 {
        let reference = match self.source {
            Source::Frames => timestamp_ms / 1000.0,
            Source::Audio => match reading.audio_time {
                Some(audio) => audio + (timestamp_ms - reading.performance_ms) / 1000.0,
                None => self.reference_base,
            },
        };
        self.heard_at_reference(reference)
    }

    /// The audio-clock time at which sound for timeline time `time` must be started so that it is
    /// heard at `time` (plus the application offset); None before the audio clock has taken over,
    /// or while stopped (nothing is scheduled then), or at a rate of 0.
    pub fn audio_time_for(&self, time: f64) -> Option<f64> {
        if self.source != Source::Audio || !self.running() || self.rate <= 0.0 {
            return None;
        }
        if let Some((rate, at)) = self.rate_change {
            // Sound for a time heard after the change: from the change on, at the new rate.
            let heard = time + self.offset;
            let heard_at_change = self.heard_base + (at - self.reference_base) * self.rate;
            let reference = if heard >= heard_at_change && rate > 0.0 { at + (heard - heard_at_change) / rate } else { self.reference_base + (heard - self.heard_base) / self.rate };
            return Some(reference - self.output_delay);
        }
        let heard = time - self.delay_term() + self.offset;
        Some(self.reference_base + (heard - self.heard_base) / self.rate)
    }

    /// The timeline time whose sound starts at audio-clock time `audio`: the inverse of
    /// [`audio_time_for`](Self::audio_time_for) (also across a rate change still to come). What
    /// begins "at the first moment that can still be scheduled" (an audio-clock time a little
    /// ahead) begins at this timeline time - not at [`output_time`](Self::output_time), the time
    /// being put out now, which the browser's audio thread has already passed. None when
    /// [`audio_time_for`](Self::audio_time_for) gives None.
    pub fn time_for_audio(&self, audio: f64) -> Option<f64> {
        if self.source != Source::Audio || !self.running() || self.rate <= 0.0 {
            return None;
        }
        if let Some((rate, at)) = self.rate_change {
            let reference = audio + self.output_delay;
            let heard_at_change = self.heard_base + (at - self.reference_base) * self.rate;
            let heard = if reference >= at && rate > 0.0 { heard_at_change + (reference - at) * rate } else { self.heard_base + (reference - self.reference_base) * self.rate };
            return Some(heard - self.offset);
        }
        Some(self.heard_base + (audio - self.reference_base) * self.rate + self.delay_term() - self.offset)
    }

    fn reanchor(&mut self, reading: &ClockReading) {
        let reference = self.reference_of(reading);
        self.take_due_change(reference);
        self.heard_base = self.heard_at_reference(reference);
        self.reference_base = reference;
    }

    /// The audio clock has started (after the first user action): it takes over from the current
    /// value with no jump. The reading must carry the audio time. Ignored when already on audio.
    pub fn start_audio(&mut self, reading: ClockReading) {
        let Some(audio_time) = reading.audio_time else {
            return;
        };
        if self.source == Source::Audio {
            return;
        }
        self.start_on_frames(reading);
        let heard = self.now(reading);
        self.source = Source::Audio;
        self.fallen_back = false;
        self.heard_base = heard;
        self.reference_base = audio_time;
        self.update_state();
    }

    /// The audio clock stopped by itself, and the application chose to carry on: the timeline goes
    /// on from its current value on frame time (as before audio started, but reported as
    /// running), until [`start_audio`](Self::start_audio) hands it back to the audio clock - again
    /// from the same value, with no jump. Sound already scheduled on the audio clock no longer
    /// lines up with the timeline after such a stretch; the caller schedules it again. Ignored
    /// when the timeline is not on the audio clock.
    pub fn run_on_frames(&mut self, reading: ClockReading) {
        if self.source != Source::Audio {
            return;
        }
        let heard = self.now(reading);
        self.take_change_now();
        self.source = Source::Frames;
        self.fallen_back = true;
        self.heard_base = heard;
        self.reference_base = reading.performance_ms / 1000.0;
        self.update_state();
    }

    /// Pauses (the application's pause): the timeline stands still from this reading.
    pub fn pause(&mut self, reading: ClockReading) {
        if self.paused {
            return;
        }
        self.reanchor(&reading);
        self.paused = true;
        self.update_state();
    }

    /// Resumes after a pause, from the value it stood at.
    ///
    /// On the audio clock the clock stood still with the timeline (the pause is the audio context's
    /// suspension), so the timeline goes on from the clock value it was stopped at
    /// ([`hold_reference`](Self::hold_reference)), NOT from this reading: the browser may have
    /// rendered for a while before the resumption is seen, and that sound is heard - re-anchoring at
    /// the later reading would put the picture behind the sound by that much on every pause. On
    /// frame time the timeline goes on from this reading.
    pub fn resume(&mut self, reading: ClockReading) {
        if !self.paused {
            return;
        }
        self.paused = false;
        if self.source == Source::Frames && !self.interrupted {
            self.reference_base = self.reference_of(&reading);
        }
        self.update_state();
    }

    /// While stopped on the audio clock: the audio clock's value now (it stands still while the
    /// audio context is suspended) is where the timeline stopped and goes on from. The engine calls
    /// it whenever it sees the context stopped: a clock that moved on a little (at most
    /// [`HOLD_CATCH_UP`]) after the pause was taken (the suspension takes effect a moment later,
    /// and what was rendered meanwhile is heard) moves the stopped timeline with it, so that sound
    /// and timeline still agree. Changes nothing while running or on frame time.
    pub fn hold_reference(&mut self, reading: ClockReading) {
        if self.source == Source::Audio && !self.running() {
            if let Some(audio) = reading.audio_time {
                self.take_due_change(audio);
                // A little (what the suspension lagged by) moves the timeline; a long stretch is a
                // context that ran while the timeline was already stopped (audio started while
                // paused), when nothing was heard.
                let moved_on = audio - self.reference_base;
                if moved_on > 0.0 && moved_on <= HOLD_CATCH_UP {
                    self.heard_base += moved_on * self.rate;
                }
                self.reference_base = audio;
            }
        }
    }

    /// The audio stopped by itself (device lost, phone call): the timeline stops, and the picture
    /// waits for the sound.
    pub fn interrupt(&mut self, reading: ClockReading) {
        if self.interrupted {
            return;
        }
        self.reanchor(&reading);
        self.interrupted = true;
        self.update_state();
    }

    /// The audio runs again after an interruption: the timeline goes on from where it stopped.
    pub fn end_interruption(&mut self, reading: ClockReading) {
        if !self.interrupted {
            return;
        }
        self.interrupted = false;
        // As for resume: on the audio clock the timeline goes on from the clock value it stopped at.
        if self.source == Source::Frames && !self.paused {
            self.reference_base = self.reference_of(&reading);
        }
        self.update_state();
    }

    /// Moves the timeline to `time` (as heard) at this reading; it goes on from there at its rate
    /// (or stands there while stopped). True when it moved: a `time` within [`SAME_TIME`] of the
    /// time it reads now (or one that is not a finite number) changes nothing and is not counted
    /// ([`seek_count`](Self::seek_count)).
    pub fn seek(&mut self, time: f64, reading: ClockReading) -> bool {
        if !time.is_finite() || (time - self.now(reading)).abs() <= SAME_TIME {
            return false;
        }
        let reference = self.reference_of(&reading);
        self.take_due_change(reference);
        self.heard_base = time;
        self.reference_base = reference;
        self.seeks += 1;
        true
    }

    /// How many times the timeline has been MOVED: by a seek, or by an application offset taken
    /// over at once (which makes the time reported jump by the change) - jumps that are not time
    /// simply going by. Pauses, resumes, rate changes, the hand-over from frame time to the audio
    /// clock, the output delay and an application offset taken over gradually (a little at a time,
    /// no jump) and seeks that change nothing are not counted.
    pub fn seek_count(&self) -> u64 {
        self.seeks
    }

    /// Changes the rate from this reading on, without a jump. Negative rates are taken as 0. True
    /// when the rate changed (the rate it already has, or a rate that is not a finite number,
    /// changes nothing).
    pub fn set_rate(&mut self, rate: f64, reading: ClockReading) -> bool {
        if !rate.is_finite() || rate.max(0.0) == self.rate() {
            return false;
        }
        self.reanchor(&reading);
        // A change still to come is replaced by this one, at once.
        self.rate_change = None;
        self.rate = rate.max(0.0);
        true
    }

    /// Changes the rate at audio-clock time `at` (a little ahead of this reading): until then the
    /// timeline runs at the rate it has, from then at `rate`, without a jump - so that sound whose
    /// speed is changed at that same audio-clock time ([`rate_change`](Self::rate_change)) and the
    /// timeline change together. A change asked for before an earlier one took effect replaces
    /// it. On frame time, for an `at` that is not ahead of the reading, or a rate of 0 or less, the
    /// rate changes at once ([`set_rate`](Self::set_rate)). True when the rate changed.
    pub fn set_rate_at(&mut self, rate: f64, reading: ClockReading, at: f64) -> bool {
        if !rate.is_finite() || !at.is_finite() || rate.max(0.0) == self.rate() {
            return false;
        }
        let reference = self.reference_of(&reading);
        if self.source != Source::Audio || rate <= 0.0 || at <= reference {
            return self.set_rate(rate, reading);
        }
        self.reanchor(&reading);
        self.rate_change = None;
        if rate == self.rate {
            // Back to the rate in effect before a change that had not come yet: it never happens.
            return true;
        }
        self.rate_change = Some((rate, at));
        true
    }

    /// The output delay the browser reports, in seconds (0 where it reports none), taken over AT
    /// ONCE (a delay aimed at before is forgotten). Sound already scheduled stays where it is, so
    /// on the audio clock the time as heard moves by the change - also while stopped: for a delay
    /// that changes while the timeline may be stopped, use [`aim_output_delay`](Self::aim_output_delay).
    /// On frame time (before audio starts) nothing moves: it is part of the hand-over.
    pub fn set_output_delay(&mut self, seconds: f64) {
        let seconds = seconds.max(0.0);
        if !seconds.is_finite() {
            return;
        }
        self.delay_target = None;
        self.shift_output_delay(seconds);
    }

    fn shift_output_delay(&mut self, seconds: f64) {
        if self.source == Source::Audio {
            self.heard_base -= (seconds - self.output_delay) * self.rate;
        }
        self.output_delay = seconds;
    }

    /// A newly reported output delay, to be taken over a little at a time by
    /// [`step_output_delay`](Self::step_output_delay) (so that the time as heard never jumps).
    /// It replaces a delay aimed at before; nothing moves yet.
    pub fn aim_output_delay(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.delay_target = Some(seconds.max(0.0));
        }
    }

    /// The output delay aimed at and not yet reached, if any.
    pub fn output_delay_target(&self) -> Option<f64> {
        self.delay_target
    }

    /// Moves the output delay at most `max_step` seconds toward the one aimed at
    /// ([`aim_output_delay`](Self::aim_output_delay)); the time as heard moves by the same amount
    /// (times the rate). ONLY WHILE THE TIMELINE RUNS on the audio clock: a stopped timeline stands
    /// still - the delay aimed at is kept, and taken over in the same small steps once it runs
    /// again. True while some of the change is still to come.
    pub fn step_output_delay(&mut self, max_step: f64) -> bool {
        let Some(target) = self.delay_target else {
            return false;
        };
        if self.source != Source::Audio || !self.running() {
            return true;
        }
        let max_step = max_step.abs();
        if (target - self.output_delay).abs() <= max_step {
            self.shift_output_delay(target);
            self.delay_target = None;
            return false;
        }
        let next = self.output_delay + (target - self.output_delay).clamp(-max_step, max_step);
        self.shift_output_delay(next);
        true
    }

    /// The application's offset, in seconds, added to the time reported (a calibration setting:
    /// positive tells pictures a LATER time, so they run ahead of the sound), taken over AT ONCE:
    /// the reported time jumps by the change, which counts as a move ([`seek_count`](Self::seek_count)).
    /// An offset aimed at before is forgotten. For a change while the application runs, use
    /// [`aim_application_offset`](Self::aim_application_offset) (no jump).
    pub fn set_application_offset(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        self.offset_target = None;
        if seconds == self.offset {
            return;
        }
        self.shift_offset(seconds);
        self.seeks += 1;
    }

    fn shift_offset(&mut self, seconds: f64) {
        self.heard_base += seconds - self.offset;
        self.offset = seconds;
    }

    /// A new application offset, to be taken over a little at a time by
    /// [`step_application_offset`](Self::step_application_offset): the time reported never jumps,
    /// so this is no move of the timeline. It replaces an offset aimed at before; nothing moves
    /// yet.
    pub fn aim_application_offset(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        self.offset_target = if seconds == self.offset { None } else { Some(seconds) };
    }

    /// Moves the application offset at most `max_step` seconds toward the one aimed at; the time
    /// reported moves by the same amount. ONLY WHILE THE TIMELINE RUNS (a stopped timeline stands
    /// still; the change waits for it to run). A step smaller than the time that passed since the
    /// last step keeps the time reported running forwards. True while some of the change is still
    /// to come.
    pub fn step_application_offset(&mut self, max_step: f64) -> bool {
        let Some(target) = self.offset_target else {
            return false;
        };
        if !self.running() {
            return true;
        }
        let max_step = max_step.abs();
        if (target - self.offset).abs() <= max_step {
            self.shift_offset(target);
            self.offset_target = None;
            return false;
        }
        let next = self.offset + (target - self.offset).clamp(-max_step, max_step);
        self.shift_offset(next);
        true
    }

    fn update_state(&mut self) {
        self.state = if self.paused || self.interrupted {
            TimelineState::Stopped
        } else if self.source == Source::Audio || self.fallen_back {
            TimelineState::Running
        } else {
            TimelineState::NotStarted
        };
    }
}

/// A smooth reading of the audio clock against performance time.
///
/// The audio context's `currentTime` reaches the page in steps of the audio device's callback
/// (commonly 10 ms, 20-40 ms with some sound servers), so a time read from it at each animation
/// frame moves in uneven jumps - and a picture that follows it judders, even though the sound is
/// exact. The fit keeps the clocks' offset (`currentTime` minus performance time): it follows the
/// upper edge of the recent readings (the moments just after a callback, when `currentTime` is
/// fresh) - leaving out a reading more than [`ClockFit::OUTLIER`] above the readings' median (a
/// clock that lurched once, as it may while the audio device starts) - and moves toward it by at
/// most [`ClockFit::SLEW`] of the time that passes, so the clock it gives runs smoothly and never
/// backwards. A difference larger than [`ClockFit::SNAP`] (the clock jumped: a new device) is taken
/// over at once.
#[derive(Clone, Debug, Default)]
pub struct ClockFit {
    readings: std::collections::VecDeque<(f64, f64)>,
    offset: Option<f64>,
    last_seconds: f64,
}

impl ClockFit {
    /// How long readings are kept for the upper edge, in seconds.
    pub const WINDOW: f64 = 0.5;
    /// How fast the offset may change: seconds of offset per second of time (2 %: a third of a
    /// millisecond per 60 Hz frame).
    pub const SLEW: f64 = 0.02;
    /// A difference (seconds) between the fit and the readings above which the readings are taken
    /// over at once.
    pub const SNAP: f64 = 0.1;
    /// How far (seconds) above the median of the recent readings one may lie before it is left out
    /// of the upper edge.
    pub const OUTLIER: f64 = 0.03;

    /// An empty fit (it takes the first reading as it is).
    pub fn new() -> ClockFit {
        ClockFit::default()
    }

    /// Forgets every reading (the clock stopped; the next reading is taken as it is).
    pub fn reset(&mut self) {
        self.readings.clear();
        self.offset = None;
    }

    /// Takes one reading of both clocks (performance time in milliseconds, the audio clock in
    /// seconds) while the audio clock runs.
    pub fn observe(&mut self, performance_ms: f64, audio_time: f64) {
        let seconds = performance_ms / 1000.0;
        let offset = audio_time - seconds;
        while self.readings.front().is_some_and(|(t, _)| seconds - t > ClockFit::WINDOW) {
            self.readings.pop_front();
        }
        self.readings.push_back((seconds, offset));
        let mut sorted: Vec<f64> = self.readings.iter().map(|(_, o)| *o).collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let edge = sorted.iter().copied().filter(|o| *o <= median + ClockFit::OUTLIER).fold(f64::NEG_INFINITY, f64::max);
        self.offset = Some(match self.offset {
            Some(current) if (edge - current).abs() <= ClockFit::SNAP => {
                let step = ClockFit::SLEW * (seconds - self.last_seconds).max(0.0);
                current + (edge - current).clamp(-step, step)
            }
            _ => edge,
        });
        self.last_seconds = seconds.max(self.last_seconds);
    }

    /// The audio clock at `performance_ms` by the fit; None before the first reading.
    pub fn audio_at(&self, performance_ms: f64) -> Option<f64> {
        self.offset.map(|offset| performance_ms / 1000.0 + offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn started_on_frames(at_ms: f64) -> Timeline {
        let mut timeline = Timeline::new();
        timeline.start_on_frames(ClockReading::frame(at_ms));
        timeline
    }

    #[test]
    fn before_audio_the_timeline_runs_on_frame_time() {
        let timeline = started_on_frames(1000.0);
        assert_eq!(timeline.state(), TimelineState::NotStarted);
        assert!(close(timeline.now(ClockReading::frame(1000.0)), 0.0));
        assert!(close(timeline.now(ClockReading::frame(3500.0)), 2.5));
        assert!(close(timeline.time_at_frame(2000.0, ClockReading::frame(5000.0)), 1.0));
        assert!(timeline.audio_time_for(1.0).is_none());
    }

    #[test]
    fn the_audio_clock_takes_over_from_the_same_value_without_a_jump() {
        let mut timeline = started_on_frames(1000.0);
        timeline.set_output_delay(0.15);
        let before = timeline.now(ClockReading::frame(4000.0));
        timeline.start_audio(ClockReading::audio(4000.0, 0.02));
        assert_eq!(timeline.state(), TimelineState::Running);
        assert!(close(timeline.now(ClockReading::audio(4000.0, 0.02)), before));
        assert!(close(timeline.now(ClockReading::audio(5000.0, 1.02)), before + 1.0));
        // A frame stamped half a second after the reading.
        assert!(close(timeline.time_at_frame(4500.0, ClockReading::audio(4000.0, 0.02)), before + 0.5));
    }

    #[test]
    fn sound_scheduled_for_a_time_is_heard_when_the_timeline_reads_that_time() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        timeline.set_output_delay(0.2);
        let at = timeline.audio_time_for(5.0).unwrap();
        // Heard at `at` + the delay: the timeline then reads 5.
        let heard_at = at + 0.2;
        assert!(close(timeline.now(ClockReading::audio(0.0, heard_at)), 5.0));
        timeline.set_application_offset(0.05);
        let heard_at = timeline.audio_time_for(5.0).unwrap() + 0.2;
        assert!(close(timeline.now(ClockReading::audio(0.0, heard_at)), 5.05));
    }

    #[test]
    fn pause_holds_the_value_and_resume_goes_on_from_it() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.pause(ClockReading::audio(0.0, 3.0));
        assert_eq!(timeline.state(), TimelineState::Stopped);
        assert!(close(timeline.now(ClockReading::audio(0.0, 9.0)), 3.0));
        assert!(timeline.audio_time_for(4.0).is_none());
        // The pause is a suspension: the audio clock stood at 3.0 and goes on from there.
        timeline.resume(ClockReading::audio(0.0, 3.0));
        assert_eq!(timeline.state(), TimelineState::Running);
        assert!(close(timeline.now(ClockReading::audio(0.0, 4.0)), 4.0));
    }

    #[test]
    fn a_pause_before_audio_starts_holds_frame_time_too() {
        let mut timeline = started_on_frames(0.0);
        timeline.pause(ClockReading::frame(2000.0));
        assert!(close(timeline.now(ClockReading::frame(8000.0)), 2.0));
        timeline.start_audio(ClockReading::audio(9000.0, 0.5));
        assert_eq!(timeline.state(), TimelineState::Stopped);
        assert!(close(timeline.now(ClockReading::audio(9000.0, 3.0)), 2.0));
        // The engine suspends the context (the timeline is paused); its clock stops at 4.0.
        timeline.hold_reference(ClockReading::audio(9000.0, 4.0));
        timeline.resume(ClockReading::audio(9000.0, 4.0));
        assert!(close(timeline.now(ClockReading::audio(9000.0, 5.0)), 3.0));
    }

    #[test]
    fn an_interruption_stops_the_timeline_until_the_audio_runs_again() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.interrupt(ClockReading::audio(0.0, 2.0));
        assert!(timeline.is_interrupted());
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.0)), 2.0));
        // The clock stood still while interrupted.
        timeline.end_interruption(ClockReading::audio(0.0, 2.0));
        assert!(close(timeline.now(ClockReading::audio(0.0, 3.0)), 3.0));
    }

    #[test]
    fn seek_jumps_and_rate_changes_without_a_jump() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.seek(60.0, ClockReading::audio(0.0, 1.0));
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.0)), 61.0));
        timeline.set_rate(2.0, ClockReading::audio(0.0, 2.0));
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.0)), 61.0));
        assert!(close(timeline.now(ClockReading::audio(0.0, 3.0)), 63.0));
        assert!(close(timeline.audio_time_for(65.0).unwrap(), 4.0));
    }

    #[test]
    fn a_new_output_delay_moves_the_time_as_heard_but_not_the_scheduled_sound() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        let scheduled = timeline.audio_time_for(5.0).unwrap();
        timeline.set_output_delay(0.1);
        assert!(close(timeline.audio_time_for(5.0).unwrap(), scheduled));
        assert!(close(timeline.now(ClockReading::audio(0.0, 1.0)), 0.9));
    }

    #[test]
    fn a_stopped_timeline_stands_still_while_a_new_output_delay_waits_for_it_to_run() {
        // The browser reports 30 ms, then (just before a pause) 42.5 ms: the change is taken over
        // half a millisecond per update while running - and not at all while paused.
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.set_output_delay(0.03);
        timeline.aim_output_delay(0.0425);
        assert!(timeline.step_output_delay(0.0005));
        assert!(close(timeline.output_delay(), 0.0305));
        timeline.pause(ClockReading::audio(0.0, 2.0));
        timeline.hold_reference(ClockReading::audio(0.0, 2.0));
        let paused_at = timeline.now(ClockReading::audio(0.0, 2.0));
        for _ in 0..100 {
            assert!(timeline.step_output_delay(0.0005), "still to come");
            assert!(close(timeline.now(ClockReading::audio(0.0, 2.0)), paused_at), "a paused timeline does not move");
        }
        assert!(close(timeline.output_delay(), 0.0305));
        assert_eq!(timeline.output_delay_target(), Some(0.0425));
        // Interrupted: the same.
        timeline.resume(ClockReading::audio(0.0, 2.0));
        timeline.interrupt(ClockReading::audio(0.0, 2.5));
        let interrupted_at = timeline.now(ClockReading::audio(0.0, 2.5));
        assert!(timeline.step_output_delay(0.0005));
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.5)), interrupted_at));
        timeline.end_interruption(ClockReading::audio(0.0, 2.5));
        // Running again: the rest arrives in steps of at most half a millisecond, no jump.
        let mut previous = timeline.now(ClockReading::audio(0.0, 2.5));
        let mut steps = 0;
        while timeline.step_output_delay(0.0005) {
            let now = timeline.now(ClockReading::audio(0.0, 2.5));
            assert!((now - previous).abs() <= 0.0005 + 1e-12, "step {steps}: {}", now - previous);
            previous = now;
            steps += 1;
        }
        assert_eq!(steps, 23);
        assert!(close(timeline.output_delay(), 0.0425));
        assert_eq!(timeline.output_delay_target(), None);
        // Before audio starts nothing is stepped either; a delay set at once forgets the aim.
        let mut frames = started_on_frames(0.0);
        frames.aim_output_delay(0.05);
        assert!(frames.step_output_delay(0.0005));
        assert!(close(frames.output_delay(), 0.0));
        frames.set_output_delay(0.02);
        assert_eq!(frames.output_delay_target(), None);
        assert!(!frames.step_output_delay(0.0005));
    }

    #[test]
    fn carrying_on_after_an_interruption_runs_on_frame_time_and_hands_back_without_a_jump() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(1000.0, 0.0));
        timeline.set_output_delay(0.1);
        // The audio clock stops at 2.0 (its reading freezes); the frames go on.
        let at_stop = timeline.now(ClockReading::audio(3000.0, 2.0));
        timeline.run_on_frames(ClockReading::audio(3000.0, 2.0));
        assert!(timeline.is_running_on_frames());
        assert_eq!(timeline.state(), TimelineState::Running);
        assert!(!timeline.audio_started());
        assert!(timeline.audio_time_for(5.0).is_none());
        assert!(close(timeline.now(ClockReading::audio(3000.0, 2.0)), at_stop));
        assert!(close(timeline.now(ClockReading::audio(5500.0, 2.0)), at_stop + 2.5));
        // The audio runs again with its clock at 2.0: no jump on the hand-back.
        timeline.start_audio(ClockReading::audio(5500.0, 2.0));
        assert!(!timeline.is_running_on_frames());
        assert!(close(timeline.now(ClockReading::audio(5500.0, 2.0)), at_stop + 2.5));
        assert!(close(timeline.now(ClockReading::audio(6500.0, 3.0)), at_stop + 3.5));
    }

    #[test]
    fn a_seek_to_the_time_it_reads_changes_nothing_and_is_not_counted() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        let reading = ClockReading::audio(0.0, 12.5);
        let now = timeline.now(reading);
        assert!(!timeline.seek(now, reading));
        assert!(!timeline.seek(now + SAME_TIME * 0.5, reading));
        assert!(!timeline.seek(f64::NAN, reading));
        assert_eq!(timeline.seek_count(), 0);
        assert!(close(timeline.now(ClockReading::audio(0.0, 13.5)), now + 1.0));
        assert!(timeline.seek(now + 0.01, reading));
        assert!(timeline.seek(3.0, reading));
        assert_eq!(timeline.seek_count(), 2);
    }

    #[test]
    fn the_time_for_an_audio_clock_time_is_the_inverse_of_its_audio_time() {
        let mut timeline = started_on_frames(0.0);
        assert!(timeline.time_for_audio(1.0).is_none(), "before the audio clock");
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        timeline.set_output_delay(0.05);
        timeline.set_application_offset(0.012);
        for rate in [1.0, 2.0, 0.5] {
            timeline.set_rate(rate, ClockReading::audio(500.0, 10.5));
            for time in [0.3, 0.75, 4.0] {
                let audio = timeline.audio_time_for(time).unwrap();
                assert!(close(timeline.time_for_audio(audio).unwrap(), time), "rate {rate}, time {time}");
            }
        }
        // The time being put out now, against the audio clock read at the same moment, and what is
        // put out 20 ms of the audio clock later (as many timeline seconds as the rate makes them).
        let reading = ClockReading::audio(600.0, 10.6);
        let put_out = timeline.output_time(reading);
        assert!(close(timeline.time_for_audio(10.6).unwrap(), put_out));
        assert!(close(timeline.time_for_audio(10.62).unwrap(), put_out + 0.02 * timeline.rate()));
        // Across a rate change still to come: before it at the old rate, after it at the new one.
        timeline.set_rate(1.0, ClockReading::audio(700.0, 10.7));
        assert!(timeline.set_rate_at(2.0, ClockReading::audio(800.0, 10.8), 10.82));
        for audio in [10.81, 10.83, 11.5] {
            let time = timeline.time_for_audio(audio).unwrap();
            assert!(close(timeline.audio_time_for(time).unwrap(), audio), "audio {audio}");
        }
        timeline.pause(ClockReading::audio(900.0, 10.9));
        assert!(timeline.time_for_audio(11.0).is_none(), "paused: nothing is scheduled");
    }

    #[test]
    fn a_rate_change_timed_on_the_audio_clock_takes_effect_there_without_a_jump() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        timeline.set_output_delay(0.05);
        // At audio 11.0 (timeline 0.95 as heard) a change to rate 2 is asked for, to take effect at 11.02.
        assert!(timeline.set_rate_at(2.0, ClockReading::audio(1000.0, 11.0), 11.02));
        assert_eq!(timeline.rate(), 2.0);
        assert_eq!(timeline.rate_before_change(), 1.0);
        assert_eq!(timeline.rate_change(), Some((2.0, 11.02)));
        // Until then it runs at 1, from then at 2: no jump at the change.
        assert!(close(timeline.now(ClockReading::audio(1010.0, 11.01)), 0.96));
        assert!(close(timeline.now(ClockReading::audio(1020.0, 11.02)), 0.97));
        assert!(close(timeline.now(ClockReading::audio(1030.0, 11.03)), 0.99));
        // Sound for a time heard before the change is placed at rate 1, after it at rate 2 (heard
        // the output delay after it is put out).
        assert!(close(timeline.audio_time_for(0.96).unwrap(), 11.01 - 0.05));
        assert!(close(timeline.audio_time_for(1.01).unwrap(), 11.04 - 0.05));
        // A pause after the change anchors there; the change is taken over, the time unchanged.
        timeline.pause(ClockReading::audio(1100.0, 11.10));
        assert!(close(timeline.now(ClockReading::audio(1200.0, 11.10)), 1.13));
        assert_eq!(timeline.rate_change(), None);
        assert_eq!(timeline.rate_before_change(), 2.0);
        timeline.resume(ClockReading::audio(1300.0, 11.10));
        assert!(close(timeline.now(ClockReading::audio(1400.0, 11.20)), 1.33));
        assert_eq!(timeline.seek_count(), 0, "a rate change is no seek");
        // Taken over without a pause too, once a reading reaches it.
        let mut again = started_on_frames(0.0);
        again.start_audio(ClockReading::audio(0.0, 10.0));
        again.set_rate_at(2.0, ClockReading::audio(0.0, 10.0), 10.02);
        again.settle_rate_change(ClockReading::audio(0.0, 10.01));
        assert_eq!(again.rate_change(), Some((2.0, 10.02)), "not yet");
        again.settle_rate_change(ClockReading::audio(0.0, 10.05));
        assert_eq!(again.rate_change(), None);
        assert!(close(again.now(ClockReading::audio(0.0, 10.05)), 0.08));
    }

    #[test]
    fn a_rate_change_asked_for_before_the_last_one_took_effect_replaces_it() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        timeline.set_rate_at(2.0, ClockReading::audio(0.0, 10.0), 10.02);
        timeline.set_rate_at(0.5, ClockReading::audio(10.0, 10.01), 10.03);
        assert_eq!(timeline.rate_change(), Some((0.5, 10.03)));
        assert!(close(timeline.now(ClockReading::audio(0.0, 10.03)), 0.03), "rate 2 never took effect");
        assert!(close(timeline.now(ClockReading::audio(0.0, 10.05)), 0.04));
        // Back to the rate in effect before it took effect: no change at all.
        assert!(timeline.set_rate_at(1.0, ClockReading::audio(0.0, 10.02), 10.04));
        assert_eq!(timeline.rate_change(), None);
        assert!(close(timeline.now(ClockReading::audio(0.0, 10.10)), 0.10));
        // On frame time, or for a time already past, the change is made at once.
        assert!(timeline.set_rate_at(3.0, ClockReading::audio(0.0, 10.10), 10.05));
        assert_eq!(timeline.rate_change(), None);
        assert!(close(timeline.now(ClockReading::audio(0.0, 10.20)), 0.40));
    }

    #[test]
    fn a_pause_before_a_rate_change_keeps_it_for_when_the_clock_gets_there() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 10.0));
        timeline.set_rate_at(2.0, ClockReading::audio(0.0, 10.0), 10.02);
        // Paused at 10.01 (the context's clock stands still there), resumed later from it.
        timeline.pause(ClockReading::audio(0.0, 10.01));
        timeline.hold_reference(ClockReading::audio(500.0, 10.01));
        assert!(close(timeline.now(ClockReading::audio(500.0, 10.01)), 0.01));
        timeline.resume(ClockReading::audio(900.0, 10.01));
        assert_eq!(timeline.rate_change(), Some((2.0, 10.02)));
        assert!(close(timeline.now(ClockReading::audio(910.0, 10.02)), 0.02));
        assert!(close(timeline.now(ClockReading::audio(920.0, 10.03)), 0.04));
    }

    #[test]
    fn pauses_rates_and_the_hand_over_are_not_seeks() {
        let mut timeline = started_on_frames(0.0);
        timeline.pause(ClockReading::frame(500.0));
        timeline.resume(ClockReading::frame(900.0));
        timeline.start_audio(ClockReading::audio(1000.0, 0.0));
        assert!(timeline.set_rate(2.0, ClockReading::audio(1000.0, 1.0)));
        assert!(!timeline.set_rate(2.0, ClockReading::audio(1000.0, 1.5)));
        assert!(!timeline.set_rate(f64::INFINITY, ClockReading::audio(1000.0, 1.5)));
        assert!(close(timeline.rate(), 2.0));
        timeline.pause(ClockReading::audio(1000.0, 2.0));
        timeline.pause(ClockReading::audio(1000.0, 2.5));
        timeline.resume(ClockReading::audio(1000.0, 3.0));
        timeline.resume(ClockReading::audio(1000.0, 3.5));
        assert_eq!(timeline.seek_count(), 0);
        // A new application offset moves the time reported: a move; the same offset is none.
        timeline.set_application_offset(0.02);
        timeline.set_application_offset(0.02);
        assert_eq!(timeline.seek_count(), 1);
    }

    #[test]
    fn a_new_application_offset_glides_tells_pictures_a_later_time_and_leaves_the_sound_alone() {
        // Pictures LATE against the sound by 80 ms: +0.080 tells them a time 80 ms later.
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        timeline.set_output_delay(0.05);
        let at = |t: f64| ClockReading::audio(0.0, t);
        let scheduled = timeline.audio_time_for(5.0).unwrap();
        let moves = timeline.seek_count();
        timeline.aim_application_offset(0.08);
        assert_eq!(timeline.application_offset_target(), Some(0.08));
        // 60 updates a second, at most 2 ms of offset each: the time reported runs at 1.12 times
        // real time until it has taken the offset over - never jumping, never backwards.
        let mut previous = timeline.now(at(1.0));
        let mut clock = 1.0;
        let mut updates = 0;
        while timeline.step_application_offset(0.002) {
            clock += 1.0 / 60.0;
            let now = timeline.now(at(clock));
            assert!(now > previous && now - previous <= 1.0 / 60.0 + 0.002 + 1e-9, "{}", now - previous);
            previous = now;
            updates += 1;
        }
        assert_eq!(updates, 39);
        assert!(close(timeline.application_offset(), 0.08));
        // Heard now is the sound for (clock - delay); pictures are told 80 ms later than that.
        clock += 0.5;
        assert!(close(timeline.now(at(clock)), clock - 0.05 + 0.08));
        assert!(close(timeline.time_at_frame(0.0, at(clock)), clock - 0.05 + 0.08));
        // The sound did not move, nothing was counted as a move.
        assert!(close(timeline.audio_time_for(5.0).unwrap(), scheduled));
        assert!(close(timeline.output_time(at(clock)), clock));
        assert_eq!(timeline.seek_count(), moves);
        // Negative the other way: -0.05 back (a step smaller than a frame keeps it going forwards).
        timeline.aim_application_offset(-0.05);
        let mut previous = timeline.now(at(clock));
        while timeline.step_application_offset(0.002) {
            clock += 1.0 / 60.0;
            let now = timeline.now(at(clock));
            assert!(now > previous, "never backwards");
            previous = now;
        }
        assert!(close(timeline.now(at(clock)), clock - 0.05 - 0.05));
        // A paused timeline stands still: the change waits for it to run.
        timeline.pause(at(clock));
        let paused = timeline.now(at(clock));
        timeline.aim_application_offset(0.1);
        for _ in 0..50 {
            assert!(timeline.step_application_offset(0.002));
            assert!(close(timeline.now(at(clock)), paused));
        }
        timeline.resume(at(clock));
        while timeline.step_application_offset(0.002) {}
        assert!(close(timeline.now(at(clock)), paused + 0.15));
        assert_eq!(timeline.seek_count(), moves);
        // At once: a jump, counted; an offset aimed at before is forgotten.
        timeline.aim_application_offset(0.3);
        timeline.set_application_offset(0.0);
        assert_eq!(timeline.application_offset_target(), None);
        assert_eq!(timeline.seek_count(), moves + 1);
        assert!(close(timeline.now(at(clock)), clock - 0.05));
    }

    #[test]
    fn nothing_moves_before_the_first_frame() {
        let timeline = Timeline::new();
        assert!(close(timeline.now(ClockReading::frame(123456.0)), 0.0));
    }

    #[test]
    fn resume_goes_on_from_the_frozen_clock_so_no_sound_is_lost_from_the_timeline() {
        // The reviewer's case: the audio clock freezes at each pause; the engine sees the resumption
        // 16 ms after the clock ran again. A copy started at timeline 0 = audio 0 is heard at audio
        // time c with content c; the timeline must read the same.
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        let mut audio = 0.0;
        for _ in 0..10 {
            audio += 3.0;
            timeline.pause(ClockReading::audio(0.0, audio));
            timeline.hold_reference(ClockReading::audio(0.0, audio));
            let seen_running_at = audio + 0.016;
            timeline.resume(ClockReading::audio(0.0, seen_running_at));
            audio = seen_running_at;
        }
        // Paused time does not pass on the audio clock (it was frozen), so the copy and the
        // timeline agree to the sample.
        assert!(close(timeline.now(ClockReading::audio(0.0, audio)), audio));
        timeline.interrupt(ClockReading::audio(0.0, audio));
        timeline.end_interruption(ClockReading::audio(0.0, audio + 0.02));
        assert!(close(timeline.now(ClockReading::audio(0.0, audio + 0.02)), audio + 0.02));
    }

    #[test]
    fn a_clock_that_moved_on_before_it_stopped_is_held_where_it_stood() {
        let mut timeline = started_on_frames(0.0);
        timeline.start_audio(ClockReading::audio(0.0, 0.0));
        // Paused when the clock read 2.0; it actually stopped at 2.01 (what was rendered until then
        // is heard): the stopped timeline stands at 2.01 and goes on from there.
        timeline.pause(ClockReading::audio(0.0, 2.0));
        timeline.hold_reference(ClockReading::audio(0.0, 2.01));
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.01)), 2.01));
        timeline.resume(ClockReading::audio(0.0, 2.03));
        assert!(close(timeline.now(ClockReading::audio(0.0, 2.01)), 2.01));
        assert!(close(timeline.now(ClockReading::audio(0.0, 3.01)), 3.01));
        // Sound scheduled for timeline T is still heard when the timeline reads T.
        assert!(close(timeline.audio_time_for(4.0).unwrap(), 4.0));
        // On frame time the reading is taken as it is.
        let mut frames = started_on_frames(0.0);
        frames.pause(ClockReading::frame(1000.0));
        frames.hold_reference(ClockReading::frame(1500.0));
        frames.resume(ClockReading::frame(4000.0));
        assert!(close(frames.now(ClockReading::frame(5000.0)), 2.0));
    }

    #[test]
    fn the_clock_fit_runs_smoothly_through_a_clock_that_moves_in_steps() {
        // currentTime advances in 10 ms steps (a device callback); frames come every 16.7 ms.
        let mut fit = ClockFit::new();
        let mut previous: Option<f64> = None;
        let mut worst = 0.0f64;
        for frame in 0..600 {
            let performance_ms = 1000.0 + frame as f64 * 1000.0 / 60.0;
            let real = (performance_ms - 1000.0) / 1000.0 + 5.0;
            let stepped = (real * 100.0).floor() / 100.0;
            fit.observe(performance_ms, stepped);
            let smooth = fit.audio_at(performance_ms).unwrap();
            if let Some(p) = previous {
                worst = worst.max(((smooth - p) - 1.0 / 60.0).abs());
                assert!(smooth > p, "never backwards");
            }
            previous = Some(smooth);
            if frame > 120 {
                assert!((smooth - real).abs() < 0.011, "within a step of the real clock at frame {frame}");
            }
        }
        // The raw steps vary by 10 ms against a 16.7 ms frame; the fit by well under a millisecond.
        assert!(worst < 0.001, "worst frame-to-frame error {worst}");
    }

    #[test]
    fn the_clock_fit_takes_a_jump_over_at_once_and_starts_again_after_a_reset() {
        let mut fit = ClockFit::new();
        assert!(fit.audio_at(0.0).is_none());
        fit.observe(1000.0, 10.0);
        assert!(close(fit.audio_at(1500.0).unwrap(), 10.5));
        // A jump far beyond the snap limit, kept up (a new device): taken over once it is the median.
        for k in 0..10 {
            fit.observe(1600.0 + k as f64 * 10.0, 20.0 + k as f64 * 0.01);
        }
        assert!(close(fit.audio_at(1690.0).unwrap(), 20.09));
        fit.reset();
        fit.observe(2000.0, 1.0);
        assert!(close(fit.audio_at(2000.0).unwrap(), 1.0));
    }

    #[test]
    fn one_reading_that_lurched_ahead_does_not_move_the_fit() {
        let mut fit = ClockFit::new();
        let mut previous: Option<f64> = None;
        for frame in 0..120 {
            let performance_ms = frame as f64 * 1000.0 / 60.0;
            let real = performance_ms / 1000.0;
            // One reading 40 ms ahead of the clock (a lurch at the device's start).
            let reading = if frame == 10 { real + 0.04 } else { (real * 100.0).floor() / 100.0 };
            fit.observe(performance_ms, reading);
            let smooth = fit.audio_at(performance_ms).unwrap();
            if let Some(p) = previous {
                let step = smooth - p;
                assert!(step > 0.0 && (step - 1.0 / 60.0).abs() < 0.0005, "frame {frame}: step {step}");
            }
            previous = Some(smooth);
        }
    }
}
