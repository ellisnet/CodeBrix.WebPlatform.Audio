//! The engine: one `AudioContext`, the shared timeline on it, the mixing graph, and the per-frame
//! update that drives everything.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use codebrix_webplatform_types::timeline as platform;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{AddEventListenerOptions, AudioContext, AudioContextOptions, AudioNode, AudioScheduledSourceNode, GainNode};

use super::graph::{self, connect, EffectChain};
use super::js::{self, performance_now, IN_A_BROWSER};
use super::providers::Providers;
use super::sounds::{Copy, LoadedSound, PendingPlay};
use super::streams::StreamEntry;
use crate::analysis::AnalyzerOptions;
use crate::declick::{FadeWindow, GainLevel, GateStep, OutputGate};
use crate::effects::{Effect, EffectParam, ParamChange};
use crate::error::AudioError;
use crate::mixing::{CopyTracker, Fade, FadeCurve, LoadedSounds, MixState};
use crate::playback::LateStartPolicy;
use crate::spatial::Listener;
use crate::timeline::{ClockFit, ClockReading, Timeline, TimelineState};

/// How the audio context is asked to trade delay against smoothness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LatencyHint {
    /// The shortest delay the device manages (the default: sound answers actions quickly).
    #[default]
    Interactive,
    /// A balance.
    Balanced,
    /// Smooth playback first (music players).
    Playback,
}

/// What happens to the sound when the page is hidden (another tab, a minimised window).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WhenHidden {
    /// Sound pauses with the picture (the browser stops drawing frames) and both resume on
    /// return. The default.
    #[default]
    PauseWithPicture,
    /// Sound keeps playing (music-player pages); the timeline goes on with it.
    KeepPlaying,
}

/// What happens when the audio stops by itself after it had started (output device lost, a
/// phone call, the system taking the sound away).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OnInterruption {
    /// The timeline stops with the sound - the picture waits for it - and both go on when the
    /// browser lets the audio run again (tried again regularly, and at the next user action).
    /// The default.
    #[default]
    StopTimeline,
    /// The timeline carries on with frame time (the picture goes on, silent); when the audio runs
    /// again it takes over from the timeline's value and every sound is placed again.
    CarryOnWithFrameTime,
}

/// The output delay (the time between the audio clock and the sound reaching the ears) the
/// timeline takes off, so that it reports the time AS HEARD.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum OutputDelay {
    /// What the browser reports (`outputLatency` plus `baseLatency`, read regularly; 0 where a
    /// browser reports nothing). The default.
    #[default]
    Reported,
    /// A fixed delay, in seconds.
    Fixed(f64),
    /// None.
    Zero,
}

/// The engine's settings. Every field has a sensible default ([`EngineOptions::default`]).
#[derive(Clone, Debug, PartialEq)]
pub struct EngineOptions {
    /// The audio context's sample rate; None (the default) for the device's own.
    pub sample_rate: Option<f32>,
    /// Delay against smoothness.
    pub latency: LatencyHint,
    /// Start (unlock) the audio at the first click, tap or key on the page (listeners are
    /// attached on the window and removed once audio runs). Default on. Off: call
    /// [`AudioEngine::start`] from the application's own handler.
    pub start_on_first_action: bool,
    /// The page-hidden behaviour.
    pub when_hidden: WhenHidden,
    /// The interruption behaviour.
    pub on_interruption: OnInterruption,
    /// How often (seconds) the audio is asked to run again after an interruption.
    pub resume_retry_interval: f64,
    /// The output delay taken off the time as heard.
    pub output_delay: OutputDelay,
    /// How often (seconds) the reported output delay is read again.
    pub output_delay_check_interval: f64,
    /// The least change (seconds) of the reported delay that is taken over (each change moves the
    /// time as heard by that much).
    pub output_delay_threshold: f64,
    /// The application's calibration offset, in seconds: pictures are told a time this much
    /// LATER than the sound being heard (positive: what is drawn from the timeline happens
    /// earlier against the sound). If your picture is LATE against the sound by 80 ms, set
    /// +0.080. Sound is not moved by it. See [`AudioEngine::set_application_offset`].
    pub application_offset: f64,
    /// How fast a new application offset is taken over, in seconds of offset per second
    /// (default 0.2: a change of 50 ms is taken over in a quarter of a second, the time reported
    /// running 20 % faster or slower meanwhile - never jumping, never backwards; below 1). 0 takes
    /// it over at once - a jump of the time reported, counted as a move in
    /// [`AudioEngine::seek_count`].
    pub offset_glide: f64,
    /// The time (milliseconds of the main thread) the per-frame update may spend decoding streams
    /// and building analysis.
    pub decode_budget_ms: f64,
    /// The time (milliseconds) one slice of decoding a loaded Ogg/Vorbis sound may take before it
    /// lets the page run again.
    pub load_slice_ms: f64,
    /// The least time (seconds) ahead of the output a start is scheduled ("now" means now plus
    /// this).
    pub schedule_lead: f64,
    /// What to do with sounds asked for before audio started.
    pub late_starts: LateStartPolicy,
    /// The length (seconds) of the short fades that keep every cut of sounding audio, and every
    /// return after one, from clicking: mute and unmute, a stop, the release of a sound while it
    /// plays, the copy limit stopping the oldest copy, a timeline seek (out at the old position,
    /// in at the new), a stream stopped or closed, stop-all, a pause and resume, the hidden page,
    /// a stream the timeline waits for, a rate of 0, the engine dropped ([`crate::declick`]).
    /// Default 5 ms. The timeline is never moved by a fade.
    pub declick: f64,
    /// How long (seconds) a GLIDE takes: a moved source ([`AudioEngine::set_sound_position`],
    /// `OggStream::set_position`), the listener ([`AudioEngine::set_listener`]) and an effect
    /// parameter glided to a new value (`glide_*_effect_param`) move from where they are to the
    /// new value in a straight line over this time, from the first moment that can be scheduled
    /// (default 1/60: one frame at 60 Hz, so a value changed every frame moves smoothly instead
    /// of in steps; 0: at once).
    pub glide: f64,
    /// The longest time (seconds of real time) one stream opened with
    /// [`UnderrunPolicy::WaitForTrack`](crate::schedule::UnderrunPolicy::WaitForTrack) may hold the
    /// timeline in one stretch; after that it gives up waiting for good (it runs on, silent while
    /// starved, rejoining in position) and [`EngineEvent::StreamStoppedWaiting`] is reported - a
    /// stream nobody serves any more never stops everything for ever. Default 10 s; None: no
    /// limit.
    pub longest_wait: Option<f64>,
    /// The number of points of an equal-power fade curve.
    pub fade_curve_points: usize,
    /// Register the engine as the platform's clock and sound providers when it is made (and
    /// unregister it when it is dropped). Default on.
    pub register_providers: bool,
    /// The analyzer settings for streams and loaded sounds (the sample rate is set per source).
    pub analyzer: AnalyzerOptions,
    /// Loaded sounds longer than this (seconds) are not analysed (their samples would have to be
    /// copied out of the browser's buffer once).
    pub sound_analysis_limit: f64,
    /// How long (seconds) after its end a finished sound's nodes are let go.
    pub cleanup_margin: f64,
}

impl Default for EngineOptions {
    fn default() -> Self {
        EngineOptions {
            sample_rate: None,
            latency: LatencyHint::Interactive,
            start_on_first_action: true,
            when_hidden: WhenHidden::PauseWithPicture,
            on_interruption: OnInterruption::StopTimeline,
            resume_retry_interval: 1.0,
            output_delay: OutputDelay::Reported,
            output_delay_check_interval: 1.0,
            output_delay_threshold: 0.005,
            application_offset: 0.0,
            offset_glide: 0.2,
            decode_budget_ms: 4.0,
            load_slice_ms: 8.0,
            schedule_lead: 0.02,
            late_starts: LateStartPolicy::default(),
            declick: 0.005,
            glide: 1.0 / 60.0,
            longest_wait: Some(10.0),
            fade_curve_points: 64,
            register_providers: true,
            analyzer: AnalyzerOptions::new(48000),
            sound_analysis_limit: 60.0,
            cleanup_margin: 0.25,
        }
    }
}

/// Where the audio stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioStatus {
    /// The browser has not let the audio start yet (it waits for a click, tap or key). The
    /// timeline runs on frame time.
    NotStarted,
    /// Playing.
    Running,
    /// Paused by the application (or with the hidden page).
    Paused,
    /// The audio stopped by itself; see [`OnInterruption`].
    Interrupted,
    /// A stream asked the timeline to wait for it (its underrun policy).
    WaitingForStream,
    /// The audio context is closed (the engine is unusable).
    Closed,
}

/// Something that happened, for the application to show or act on ([`AudioEngine::take_events`]).
#[derive(Clone, Debug, PartialEq)]
pub enum EngineEvent {
    /// Audio has started (the first user action unlocked it); the audio clock took over.
    AudioStarted,
    /// The audio stopped by itself.
    AudioInterrupted,
    /// The audio runs again after an interruption.
    AudioResumed,
    /// The page was hidden.
    PageHidden,
    /// The page is visible again.
    PageVisible,
    /// A one-off sound asked for before audio started was too late when it did, and was dropped
    /// ([`LateStartPolicy`]).
    SoundDropped {
        /// The sound's name.
        name: String,
    },
    /// A stream held the timeline longer than [`EngineOptions::longest_wait`] and gave up
    /// waiting for good (it runs on through its underruns from now on).
    StreamStoppedWaiting {
        /// The stream's name.
        name: String,
    },
    /// Something failed outside any call that could return the error (a stream's piece could not
    /// be scheduled, ...).
    Problem(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Holds {
    paused: bool,
    hidden: bool,
    waiting: bool,
    /// The application set the rate to 0: the timeline stands still, like a pause.
    stood_still: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobKind {
    Suspend,
    Resume,
}

/// How often (seconds) the streams are fed while the page is hidden and the sound keeps playing.
const HIDDEN_FEED_INTERVAL: f64 = 0.25;

/// The most (seconds) the output delay taken off the time as heard moves per update when the
/// browser reports a new one, so that the time as heard never jumps.
const DELAY_SLEW_PER_UPDATE: f64 = 0.0005;

const FIRST_ACTION_EVENTS: [&str; 5] = ["pointerdown", "pointerup", "keydown", "touchend", "mousedown"];

/// A named group's nodes: its gain, then its effects, into the master.
pub(super) struct Group {
    pub(super) input: GainNode,
    chain: Option<EffectChain>,
}

pub(super) struct Inner {
    pub(super) context: AudioContext,
    pub(super) options: EngineOptions,
    pub(super) timeline: Timeline,
    pub(super) master: GainNode,
    /// The last node before the destination (after the master and its effects): the OUTPUT
    /// GATE's gain, faded before the browser's hard stop and after it ([`OutputGate`]).
    cut: GainNode,
    gate: OutputGate,
    /// The level of the gate's gain as scheduled (what a fade out of it starts from).
    gate_level: GainLevel,
    /// Nodes of sound that was cut, still sounding its fade: let go once the audio clock has
    /// passed the time given ([`Inner::retire`]).
    retiring: Vec<(f64, Box<dyn FnOnce()>)>,
    /// The performance time of the last update (for the application offset's glide).
    last_update_ms: Option<f64>,
    /// One silent sample, the buffer of the engine's audio-clock timers ([`Inner::wake_at`]).
    tick_buffer: Option<web_sys::AudioBuffer>,
    master_chain: Option<EffectChain>,
    pub(super) groups: BTreeMap<String, Group>,
    pub(super) mix: MixState,
    pub(super) sounds: BTreeMap<String, LoadedSound>,
    pub(super) memory: LoadedSounds,
    pub(super) copy_tracker: CopyTracker,
    pub(super) copies: BTreeMap<u64, Copy>,
    pub(super) pending: Vec<PendingPlay>,
    pub(super) next_sound_id: u64,
    pub(super) streams: BTreeMap<u64, StreamEntry>,
    pub(super) next_stream_id: u64,
    pub(super) events: Vec<EngineEvent>,
    pub(super) epoch: u64,
    followed: u64,
    pub(super) last_now: f64,
    pub(super) weak_self: Weak<RefCell<Inner>>,
    holds: Holds,
    page_hidden: bool,
    start_requested: bool,
    ever_started: bool,
    browser_interrupted: bool,
    job: Option<(JobKind, u64, f64)>,
    next_job: u64,
    last_resume_attempt: f64,
    last_delay_check: f64,
    first_action: Option<Closure<dyn FnMut(web_sys::Event)>>,
    visibility: Option<Closure<dyn FnMut(web_sys::Event)>>,
    providers: Option<Rc<Providers>>,
    taps: Vec<AudioNode>,
    /// Every parameter change asked for, in timeline terms (see [`Inner::apply`]).
    pub(super) automations: Vec<(web_sys::AudioParam, Fade)>,
    /// The smooth reading of the audio clock (see [`ClockFit`]).
    fit: RefCell<ClockFit>,
    /// The engine itself suspended the context (a pause, a hidden page, a waiting stream): its
    /// being suspended is no interruption.
    we_suspended: bool,
    /// The timer that keeps streams fed while the page is hidden and the sound keeps playing
    /// (the browser draws no frames then), and timers stopped since (let go at the next update).
    hidden_timer: Option<(i32, Closure<dyn FnMut()>)>,
    retired_timers: Vec<Closure<dyn FnMut()>>,
    closed: bool,
}

/// The audio engine: ONE audio context, the shared timeline, every sound and stream. A cheap
/// handle: clones share the same engine. Made once per page, normally at start-up (making it needs
/// no user action; the browser lets it play from the first click, tap or key).
///
/// The engine is DRIVEN once per animation frame: from the application's own frame loop with
/// [`tick`](Self::tick) (or [`update`](Self::update)), or by a loop of the engine's own that
/// [`run_frame_loop`](Self::run_frame_loop) starts - one or the other. Making the engine starts
/// no loop.
///
/// ```no_run
/// use codebrix_audio::browser::{AudioEngine, EngineOptions};
///
/// let engine = AudioEngine::new(EngineOptions::default()).expect("audio");
/// // The engine is now the platform's clock and sound provider; audio starts at the first click.
/// let frames = engine.run_frame_loop();
/// # drop(frames);
/// ```
#[derive(Clone)]
pub struct AudioEngine {
    pub(super) inner: Rc<RefCell<Inner>>,
}

impl AudioEngine {
    /// Makes the engine: the audio context (suspended until the browser allows sound), the master
    /// node, the first-action listeners (unless switched off), the page-visibility listener, and -
    /// unless switched off - the registration as the platform's clock and sound providers.
    ///
    /// Outside a browser it makes an engine with no audio context, which stays as a browser's is
    /// before the first user action: [`AudioStatus::NotStarted`], nothing sounding (the browser
    /// module's documentation, OUTSIDE A BROWSER).
    pub fn new(options: EngineOptions) -> Result<AudioEngine, AudioError> {
        if !IN_A_BROWSER {
            return AudioEngine::on_context(js::nothing(), options);
        }
        let context_options = AudioContextOptions::new();
        let hint = match options.latency {
            LatencyHint::Interactive => "interactive",
            LatencyHint::Balanced => "balanced",
            LatencyHint::Playback => "playback",
        };
        context_options.set_latency_hint(&wasm_bindgen::JsValue::from_str(hint));
        if let Some(rate) = options.sample_rate {
            context_options.set_sample_rate(rate);
        }
        let context = AudioContext::new_with_context_options(&context_options).map_err(|e| AudioError::NoAudio(js::describe(&e)))?;
        AudioEngine::on_context(context, options)
    }

    /// The engine on its audio context; outside a browser on [`js::nothing`] in the place of one.
    fn on_context(context: AudioContext, options: EngineOptions) -> Result<AudioEngine, AudioError> {
        let master = graph::gain(&context, 1.0)?;
        let cut = graph::gain(&context, 1.0)?;
        connect(&master, &cut)?;
        if IN_A_BROWSER {
            connect(&cut, &context.destination())?;
        }
        let gate = OutputGate::new(options.declick, options.schedule_lead);
        let mut timeline = Timeline::new();
        match options.output_delay {
            OutputDelay::Fixed(seconds) => timeline.set_output_delay(seconds),
            OutputDelay::Zero | OutputDelay::Reported => {}
        }
        timeline.set_application_offset(options.application_offset);
        let register = options.register_providers;
        let first_action = options.start_on_first_action;
        let inner = Rc::new(RefCell::new(Inner {
            context,
            options,
            timeline,
            master,
            cut,
            gate,
            gate_level: GainLevel::Full,
            retiring: Vec::new(),
            last_update_ms: None,
            tick_buffer: None,
            master_chain: None,
            groups: BTreeMap::new(),
            mix: MixState::new(),
            sounds: BTreeMap::new(),
            memory: LoadedSounds::new(),
            copy_tracker: CopyTracker::new(),
            copies: BTreeMap::new(),
            pending: Vec::new(),
            next_sound_id: 1,
            streams: BTreeMap::new(),
            next_stream_id: 1,
            events: Vec::new(),
            epoch: 0,
            followed: 0,
            last_now: 0.0,
            weak_self: Weak::new(),
            holds: Holds::default(),
            page_hidden: false,
            start_requested: false,
            ever_started: false,
            browser_interrupted: false,
            job: None,
            next_job: 1,
            last_resume_attempt: f64::NEG_INFINITY,
            last_delay_check: f64::NEG_INFINITY,
            first_action: None,
            visibility: None,
            providers: None,
            taps: Vec::new(),
            automations: Vec::new(),
            fit: RefCell::new(ClockFit::new()),
            we_suspended: false,
            hidden_timer: None,
            retired_timers: Vec::new(),
            closed: false,
        }));
        {
            let mut i = inner.borrow_mut();
            i.weak_self = Rc::downgrade(&inner);
            if first_action {
                i.attach_first_action();
            }
            i.attach_visibility();
            if register {
                let providers = Rc::new(Providers::new(Rc::downgrade(&inner)));
                platform::register_clock_provider(providers.clone());
                platform::register_audio_provider(providers.clone());
                i.providers = Some(providers);
            }
            i.timeline.start_on_frames(ClockReading::frame(performance_now()));
        }
        Ok(AudioEngine { inner })
    }

    /// The per-frame call, from the application's animation frame (`frame_timestamp_ms` is the
    /// requestAnimationFrame argument; performance.now() serves as well). It moves the timeline
    /// on, watches the audio's state, decodes streams in thin slices within
    /// [`EngineOptions::decode_budget_ms`], schedules what is due, lets go of what has played, and
    /// builds analysis. Never call it from inside a stream's processing hook ([`tick`](Self::tick)
    /// is the same call, skipped instead when the engine is busy).
    pub fn update(&self, frame_timestamp_ms: f64) {
        self.inner.borrow_mut().update(frame_timestamp_ms);
    }

    /// THE FRAME TICK, for an application that DRIVES the engine from a frame loop it already has
    /// (a canvas host's animation frame, a game loop): exactly what the engine's own loop
    /// ([`run_frame_loop`](Self::run_frame_loop)) does each frame - [`update`](Self::update) with
    /// the frame's timestamp, skipped (false) when the engine is busy (a call made from inside one
    /// of its own callbacks, such as a stream's processing hook) or closed, where `update` would
    /// panic or do nothing. True when the update ran.
    ///
    /// `frame_timestamp_ms` is the animation frame's timestamp (requestAnimationFrame's argument,
    /// on the performance-time scale; `performance.now()` serves as well). Call it ONCE PER FRAME,
    /// from ONE loop, for as long as the page plays sound - early in the frame, before the
    /// picture asks the timeline for the frame's time ([`time_at_frame`](Self::time_at_frame), or
    /// the platform's clock provider, which reads the same engine). The engine never starts a
    /// loop of its own ([`AudioEngine::new`] makes none): an application that ticks it does not
    /// call `run_frame_loop` as well, so that a page has one animation-frame loop. While the
    /// browser draws no frames (a hidden page) nothing ticks it; the engine does what the hidden
    /// page needs by itself ([`EngineOptions::when_hidden`]: with `KeepPlaying` it feeds its
    /// streams from a timer of its own).
    ///
    /// ```no_run
    /// use codebrix_audio::browser::{AudioEngine, EngineOptions};
    ///
    /// let engine = AudioEngine::new(EngineOptions::default()).expect("audio");
    /// // In the application's own animation-frame callback:
    /// let on_frame = move |timestamp_ms: f64| {
    ///     engine.tick(timestamp_ms);
    ///     let _draw_at = engine.time_at_frame(timestamp_ms);
    /// };
    /// # let _ = on_frame;
    /// ```
    pub fn tick(&self, frame_timestamp_ms: f64) -> bool {
        let Ok(mut i) = self.inner.try_borrow_mut() else {
            return false;
        };
        if i.closed {
            return false;
        }
        i.update(frame_timestamp_ms);
        true
    }

    /// Starts (unlocks) the audio. Call it from a user action (a click, tap or key handler): the
    /// browser lets audio start only from one. Does nothing once audio runs.
    pub fn start(&self) {
        self.inner.borrow_mut().user_action();
    }

    /// Attaches the "start on the first click, tap or key" listeners (they are attached at
    /// creation unless [`EngineOptions::start_on_first_action`] is off).
    pub fn start_on_first_user_action(&self) {
        self.inner.borrow_mut().attach_first_action();
    }

    /// Where the audio stands.
    pub fn status(&self) -> AudioStatus {
        self.inner.borrow().status()
    }

    /// True once audio has started (after the first user action).
    pub fn audio_started(&self) -> bool {
        self.inner.borrow().ever_started
    }

    /// The events since the last call, in order.
    pub fn take_events(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.inner.borrow_mut().events)
    }

    /// The audio context's sample rate (what streams are resampled to); outside a browser
    /// [`EngineOptions::sample_rate`], or 48000.
    pub fn sample_rate(&self) -> f32 {
        self.inner.borrow().sample_rate()
    }

    /// The timeline time now, AS HEARD (seconds).
    pub fn now(&self) -> f64 {
        self.inner.borrow().now()
    }

    /// The timeline time for an animation-frame timestamp (milliseconds).
    pub fn time_at_frame(&self, timestamp_ms: f64) -> f64 {
        self.inner.borrow().time_at_frame(timestamp_ms)
    }

    /// The timeline's state, as the platform's own type
    /// (`codebrix_webplatform::timeline::TimelineState`, which [`crate::timeline::TimelineState`]
    /// re-exports): it compares directly with a provider's or a frame's state.
    pub fn timeline_state(&self) -> TimelineState {
        self.inner.borrow().timeline.state()
    }

    /// The timeline's rate (1 = real time; sound plays at this speed, so pitch shifts). 0 while
    /// the application has set the rate to 0.
    pub fn rate(&self) -> f64 {
        self.inner.borrow().rate()
    }

    /// Pauses sound and timeline (the application's pause). Does nothing when already paused.
    pub fn pause(&self) {
        let mut i = self.inner.borrow_mut();
        if i.holds.paused {
            return;
        }
        i.holds.paused = true;
        i.settle();
    }

    /// Resumes after [`pause`](Self::pause). Does nothing when not paused.
    pub fn resume(&self) {
        let mut i = self.inner.borrow_mut();
        if !i.holds.paused {
            return;
        }
        i.holds.paused = false;
        i.settle();
    }

    /// Moves the timeline to `seconds`. A seek to the time the timeline reads now (within
    /// [`crate::timeline::SAME_TIME`], about one sample) changes nothing at all - so a clock that
    /// takes control and hands over the timeline's own time stops nothing. A real seek:
    /// - loaded sounds already SOUNDING stop;
    /// - loaded sounds and plays still waiting for a timeline time at or after the new position
    ///   are kept and placed again, so they are heard when the timeline reaches their time; those
    ///   the jump passed over are dropped ([`crate::playback::survives_seek`]);
    /// - every Ogg/Vorbis stream that follows the timeline (the default) is moved with it to its
    ///   new position by its placement on the timeline and joins when its bytes arrive (heard from
    ///   the first moment that can still be scheduled - the schedule lead after the seek, where
    ///   its old position's fade-out begins, so the two never sound together; bytes that arrive
    ///   later join further into the new position, in place) - one that has ended or failed too, when the new position is inside it again; a position before its
    ///   beginning waits for it, one past its end ends it; raw streams that follow it END (the
    ///   application opens a new one for the new position);
    /// - a stream opened with `follow_timeline_seek: false` carries on where it is, uncut and
    ///   without downloading again ([`StreamOptions::follow_timeline_seek`](super::StreamOptions::follow_timeline_seek)).
    ///
    /// Each real seek counts once in [`seek_count`](Self::seek_count).
    pub fn seek(&self, seconds: f64) {
        self.inner.borrow_mut().seek(seconds);
    }

    /// How many times the timeline has been MOVED since the engine was made, the making counted as
    /// the first (so it is at least 1; the platform's clock provider gives the same number): one
    /// more for every real [`seek`](Self::seek) and every change of the application offset (which
    /// moves the time reported). A seek to the time the timeline reads changes nothing and is not
    /// counted; pauses, resumes, rate changes and the hand-over from frame time to the audio clock
    /// are not moves. A follower that sees it change knows the timeline jumped.
    pub fn seek_count(&self) -> u64 {
        self.inner.borrow().moves()
    }

    /// Changes the timeline's rate from now (sound follows, pitch shifts). The rate it already has
    /// changes nothing. A rate of 0 (or below) makes the timeline STAND STILL, like a pause: the
    /// sound is suspended with it, and the next rate above 0 lets both go on from where they
    /// stood.
    pub fn set_rate(&self, rate: f64) {
        self.inner.borrow_mut().set_rate(rate);
    }

    /// The engine's audio context, for an application's own browser audio nodes (a recorder, a
    /// meter, a sound of its own kept in step with [`context_time_for`](Self::context_time_for)).
    /// Leave the context's state to the engine: suspending, resuming or closing it yourself is what
    /// the engine reads as the browser interrupting the sound. Outside a browser there is no
    /// context: what is given can be held, and calling anything on it panics.
    pub fn audio_context(&self) -> AudioContext {
        self.inner.borrow().context.clone()
    }

    /// The audio context's clock time at which sound for timeline time `time` must start to be
    /// heard at `time` (what the engine starts its own sounds at); None while nothing can be
    /// scheduled (before audio started, while stopped, at a rate of 0).
    pub fn context_time_for(&self, time: f64) -> Option<f64> {
        self.inner.borrow().timeline.audio_time_for(time)
    }

    /// Also sends everything heard (the master's output, after the master's effects) into `node`,
    /// an application's own node of [`audio_context`](Self::audio_context) - a recorder or a meter.
    /// What `node` does with it is not heard unless the application connects it onwards.
    pub fn connect_output(&self, node: &AudioNode) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        connect(&i.output_node(), node)?;
        i.taps.push(node.clone());
        Ok(())
    }

    /// Stops sending the output into `node` ([`connect_output`](Self::connect_output)).
    pub fn disconnect_output(&self, node: &AudioNode) {
        let mut i = self.inner.borrow_mut();
        let _ = i.output_node().disconnect_with_audio_node(node);
        i.taps.retain(|tap| tap != node);
    }

    /// The output delay in use (seconds): what the timeline takes off the audio clock so that
    /// [`now`](Self::now) is the time AS HEARD (by default what the browser reports; see
    /// [`set_output_delay`](Self::set_output_delay)). While a new one is being taken over, the
    /// part taken over so far.
    pub fn output_delay(&self) -> f64 {
        self.inner.borrow().timeline.output_delay()
    }

    /// The output delay the BROWSER reports for this device now (seconds: `outputLatency` plus
    /// `baseLatency`, 0 where it reports none), whatever [`EngineOptions::output_delay`] says - to
    /// show beside [`output_delay`](Self::output_delay) and
    /// [`application_offset`](Self::application_offset). The browser's figure can be wrong for a
    /// device (a wireless headset adds a delay of its own): the remedy is the application offset
    /// (a calibration), or a fixed delay of the application's own.
    pub fn reported_output_delay(&self) -> f64 {
        js::reported_output_delay(&self.inner.borrow().context)
    }

    /// Changes which output delay is taken off the time as heard ([`OutputDelay`]): what the
    /// browser reports (the default), a fixed figure of the application's own, or none - for a
    /// device whose reported figure is known to be wrong. The new figure is taken over a little
    /// at a time (half a millisecond per update) and only while the timeline runs, as a changed
    /// report is: the time as heard never jumps. Sound placed at a timeline time is not moved.
    pub fn set_output_delay(&self, delay: OutputDelay) {
        let mut i = self.inner.borrow_mut();
        let target = match delay {
            OutputDelay::Reported => js::reported_output_delay(&i.context),
            OutputDelay::Fixed(seconds) if seconds.is_finite() => seconds.max(0.0),
            OutputDelay::Fixed(_) => return,
            OutputDelay::Zero => 0.0,
        };
        i.options.output_delay = delay;
        if i.timeline.audio_started() {
            i.timeline.aim_output_delay(target);
        } else {
            // Before audio starts the delay is part of the hand-over: nothing moves.
            i.timeline.set_output_delay(target);
        }
    }

    /// Changes the application's calibration offset, in seconds: from now on pictures are told a
    /// time this much LATER than the sound being heard ([`now`](Self::now),
    /// [`time_at_frame`](Self::time_at_frame), the platform's clock provider, and so everything
    /// drawn from them and from [`analysis`](Self::analysis) at that time). Positive makes what
    /// is drawn happen EARLIER against the sound: if your picture is LATE against the sound by
    /// 80 ms, set +0.080. It is a CALIBRATION of "what is heard now", not a move of the content:
    /// no sound is moved, stopped or restarted, nothing scheduled is dropped, and sound placed at
    /// a timeline time is still heard when the (calibrated) timeline reads it plus the offset.
    /// The change is taken over GRADUALLY ([`EngineOptions::offset_glide`]: the time reported runs
    /// a little faster or slower until it has, never jumping or running backwards), so a follower
    /// (a graphics clock) sees time going by, not a seek, and [`seek_count`](Self::seek_count)
    /// does not change; while the timeline is stopped the change waits for it to run. With
    /// `offset_glide` 0 it is taken over at once: a jump, counted as a move.
    pub fn set_application_offset(&self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let mut i = self.inner.borrow_mut();
        i.options.application_offset = seconds;
        if i.options.offset_glide > 0.0 {
            i.timeline.aim_application_offset(seconds);
        } else {
            i.timeline.set_application_offset(seconds);
        }
    }

    /// The application's calibration offset last set (seconds); while it is being taken over,
    /// [`application_offset_in_use`](Self::application_offset_in_use) is the part taken over so
    /// far.
    pub fn application_offset(&self) -> f64 {
        self.inner.borrow().options.application_offset
    }

    /// The part of the application offset taken over so far (seconds).
    pub fn application_offset_in_use(&self) -> f64 {
        self.inner.borrow().timeline.application_offset()
    }

    /// Sets the master volume (and fades it): `change` at timeline time `at`.
    pub fn set_master_volume(&self, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let from = i.mix.master_gain();
        let target = target_of(change);
        i.mix.set_master(target);
        let gain = i.mix.master_gain();
        let node = graph::level_param(&i.master);
        i.apply(&node, scaled(change, gain), from, at)
    }

    /// Mutes or unmutes everything, at `at` (with a short ramp against clicks).
    pub fn set_master_muted(&self, muted: bool, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let from = i.mix.master_gain();
        i.mix.set_master_muted(muted);
        let to = i.mix.master_gain();
        let declick = i.options.declick;
        let node = graph::level_param(&i.master);
        i.apply(&node, ParamChange::Ramp { to, duration: declick }, from, at)
    }

    /// Sets a group's volume (the group is made on first use): `change` at timeline time `at`.
    pub fn set_group_volume(&self, group: &str, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let input = i.group_input(group)?;
        let from = i.mix.group_gain(group);
        i.mix.set_group_volume(group, target_of(change));
        let gain = i.mix.group_gain(group);
        let change = if i.mix.group(group).muted { ParamChange::Set(0.0) } else { scaled(change, gain) };
        i.apply(&graph::level_param(&input), change, from, at)
    }

    /// Mutes or unmutes a group at `at` (its volume is kept for unmuting).
    pub fn set_group_muted(&self, group: &str, muted: bool, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let input = i.group_input(group)?;
        let from = i.mix.group_gain(group);
        i.mix.set_group_muted(group, muted);
        let to = i.mix.group_gain(group);
        let declick = i.options.declick;
        i.apply(&graph::level_param(&input), ParamChange::Ramp { to, duration: declick }, from, at)
    }

    /// Runs a [`Fade`] on a group's volume (its times are timeline times); with
    /// [`crate::mixing::cross_fade`] two groups (music A and music B) cross-fade.
    pub fn fade_group(&self, group: &str, fade: Fade) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let input = i.group_input(group)?;
        i.mix.set_group_volume(group, fade.to);
        i.apply_fade(&graph::level_param(&input), &fade)
    }

    /// The group's settings (volume, mute).
    pub fn group(&self, group: &str) -> crate::mixing::GroupSettings {
        self.inner.borrow().mix.group(group)
    }

    /// Puts an ordered chain of the browser's built-in effects on a group (replacing any chain it
    /// had; an empty list removes it). A reverb may name a loaded sound as its impulse response.
    pub fn set_group_effects(&self, group: &str, effects: &[Effect]) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        i.group_input(group)?;
        let chain = if effects.is_empty() { None } else { Some(i.build_chain(effects)?) };
        let master: AudioNode = i.master.clone().into();
        let group_entry = i.groups.get_mut(group).ok_or_else(|| AudioError::UnknownName(group.to_string()))?;
        graph::disconnect(&group_entry.input);
        if let Some(old) = group_entry.chain.take() {
            old.disconnect();
        }
        match &chain {
            Some(c) => {
                connect(&group_entry.input, c.input())?;
                connect(c.output(), &master)?;
            }
            None => connect(&group_entry.input, &master)?,
        }
        group_entry.chain = chain;
        Ok(())
    }

    /// Changes a parameter of effect `index` of a group's chain: `change` at timeline time `at`.
    pub fn set_group_effect_param(&self, group: &str, index: usize, param: EffectParam, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let now = i.cut_start();
        let chain = i.groups.get_mut(group).and_then(|g| g.chain.as_mut()).ok_or_else(|| AudioError::UnknownName(format!("effects of group {group}")))?;
        if let Some(done) = chain.amount_change(index, param, change, now) {
            return done;
        }
        let (audio_param, change, from) = chain.prepare_param(index, param, change)?;
        i.apply(&audio_param, change, from, at)
    }

    /// GLIDES parameter `param` of effect `index` of a group's chain to `to`: from wherever it is,
    /// in a straight line over [`EngineOptions::glide`] (one frame by default), from the first
    /// moment that can be scheduled - for a value changed every frame (a sweep). A distortion's
    /// amount ([`EffectParam::Amount`]) cross-fades from the old curve to the new one.
    pub fn glide_group_effect_param(&self, group: &str, index: usize, param: EffectParam, to: f32) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let (now, seconds, clock) = (i.cut_start(), i.options.glide.max(0.0), i.audio_clock());
        let chain = i.groups.get_mut(group).and_then(|g| g.chain.as_mut()).ok_or_else(|| AudioError::UnknownName(format!("effects of group {group}")))?;
        let glided = chain.glide_param(index, param, to, now, seconds, clock)?;
        i.forget_automation(glided);
        Ok(())
    }

    /// Puts an ordered chain of effects on the master (everything heard).
    pub fn set_master_effects(&self, effects: &[Effect]) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let chain = if effects.is_empty() { None } else { Some(i.build_chain(effects)?) };
        let gate: AudioNode = i.cut.clone().into();
        graph::disconnect(&i.master);
        if let Some(old) = i.master_chain.take() {
            old.disconnect();
        }
        match &chain {
            Some(c) => {
                connect(&i.master, c.input())?;
                connect(c.output(), &gate)?;
            }
            None => connect(&i.master, &gate)?,
        }
        i.master_chain = chain;
        // (The application's taps hang off the output gate, after the master's effects: they
        // stay connected.)
        Ok(())
    }

    /// Changes a parameter of effect `index` of the master chain.
    pub fn set_master_effect_param(&self, index: usize, param: EffectParam, change: ParamChange, at: f64) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let now = i.cut_start();
        let chain = i.master_chain.as_mut().ok_or_else(|| AudioError::UnknownName("master effects".to_string()))?;
        if let Some(done) = chain.amount_change(index, param, change, now) {
            return done;
        }
        let (audio_param, change, from) = chain.prepare_param(index, param, change)?;
        i.apply(&audio_param, change, from, at)
    }

    /// GLIDES parameter `param` of effect `index` of the master chain to `to` (see
    /// [`glide_group_effect_param`](Self::glide_group_effect_param)).
    pub fn glide_master_effect_param(&self, index: usize, param: EffectParam, to: f32) -> Result<(), AudioError> {
        let mut i = self.inner.borrow_mut();
        let (now, seconds, clock) = (i.cut_start(), i.options.glide.max(0.0), i.audio_clock());
        let chain = i.master_chain.as_mut().ok_or_else(|| AudioError::UnknownName("master effects".to_string()))?;
        let glided = chain.glide_param(index, param, to, now, seconds, clock)?;
        i.forget_automation(glided);
        Ok(())
    }

    /// Places the listener (positional sound): position, facing and up, in metres, right-handed,
    /// +Y up, -Z forward (a camera's position, forward and up fit unchanged). The listener GLIDES
    /// there over [`EngineOptions::glide`] (one frame by default), so a listener moved
    /// every frame (a camera) moves smoothly; where the browser lacks the listener's position
    /// parameters it is placed at once.
    pub fn set_listener(&self, listener: Listener) -> Result<(), AudioError> {
        let checked = listener.checked().ok_or_else(|| AudioError::InvalidValue("the listener's forward and up directions must have a length and must not lie along each other".to_string()))?;
        if !IN_A_BROWSER {
            return Ok(());
        }
        let i = self.inner.borrow();
        let l = i.context.listener();
        let target: &wasm_bindgen::JsValue = l.as_ref();
        let (now, glide) = (i.cut_start(), i.options.glide.max(0.0));
        let glided = graph::glide_params(target, ["positionX", "positionY", "positionZ"], checked.position, now, glide)
            && graph::glide_params(target, ["forwardX", "forwardY", "forwardZ"], checked.forward, now, glide)
            && graph::glide_params(target, ["upX", "upY", "upZ"], checked.up, now, glide);
        if !glided {
            l.set_position(checked.position[0], checked.position[1], checked.position[2]);
            l.set_orientation(checked.forward[0], checked.forward[1], checked.forward[2], checked.up[0], checked.up[1], checked.up[2]);
        }
        Ok(())
    }

    /// Starts its own animation-frame loop that calls [`tick`](Self::tick) every frame, for an
    /// application that has no frame loop of its own. The loop runs until the returned handle is
    /// dropped. An application with a frame loop of its own ticks the engine there instead, and
    /// does not call this (two loops would update the engine twice a frame).
    pub fn run_frame_loop(&self) -> super::FrameLoop {
        super::FrameLoop::start(self.clone())
    }
}

/// The value a change ends at.
pub(super) fn target_of(change: ParamChange) -> f32 {
    match change {
        ParamChange::Set(v) => v,
        ParamChange::Ramp { to, .. } => to,
    }
}

/// The same change, ending at `value` instead (the volume after group and mute rules).
pub(super) fn scaled(change: ParamChange, value: f32) -> ParamChange {
    match change {
        ParamChange::Set(_) => ParamChange::Set(value),
        ParamChange::Ramp { duration, .. } => ParamChange::Ramp { to: value, duration },
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.detach_first_action();
        if let (Some(window), Some((id, _))) = (js::window(), self.hidden_timer.as_ref()) {
            window.clear_interval_with_handle(*id);
        }
        if let (Some(window), Some(closure)) = (js::window(), self.visibility.take()) {
            if let Some(document) = window.document() {
                let _ = document.remove_event_listener_with_callback_and_bool("visibilitychange", closure.as_ref().unchecked_ref(), false);
            }
        }
        // (What was cut and is still fading needs no letting go: the context is closed after the
        // output's own fade, which takes everything with it.)
        if let Some(ours) = self.providers.take() {
            let ours_clock: Rc<dyn platform::ClockProvider> = ours.clone();
            if platform::clock_provider().is_some_and(|p| Rc::ptr_eq(&p, &ours_clock)) {
                platform::unregister_clock_provider();
            }
            let ours_audio: Rc<dyn platform::AudioProvider> = ours;
            if platform::audio_provider().is_some_and(|p| Rc::ptr_eq(&p, &ours_audio)) {
                platform::unregister_audio_provider();
            }
        }
        // The output fades out before the context is closed (a hard stop would click).
        if js::context_state(&self.context) == "running" && self.options.declick > 0.0 {
            let start = self.audio_clock() + self.options.schedule_lead.max(0.0);
            graph::fade_out(&self.cut.gain(), &FadeWindow::from(start, self.options.declick), self.gate_level.at(start) as f32);
            let context = self.context.clone();
            let close = Closure::once_into_js(move || {
                let _ = context.close();
            });
            let wait_ms = ((self.options.schedule_lead.max(0.0) + self.options.declick) * 1000.0).ceil() as i32 + 20;
            if let Some(window) = js::window() {
                if window.set_timeout_with_callback_and_timeout_and_arguments_0(close.unchecked_ref(), wait_ms).is_ok() {
                    return;
                }
            }
        }
        if IN_A_BROWSER {
            let _ = self.context.close();
        }
    }
}

/// The frames of one render quantum: the browser renders, and changes a buffer's playback rate, in
/// blocks of this many samples.
const RENDER_QUANTUM: f64 = 128.0;

impl Inner {
    /// The audio clock (seconds); it stands at 0 outside a browser.
    pub(super) fn audio_clock(&self) -> f64 {
        if !IN_A_BROWSER {
            return 0.0;
        }
        self.context.current_time()
    }

    /// The audio context's sample rate; outside a browser the one asked for, or a usual device's.
    pub(super) fn sample_rate(&self) -> f32 {
        if !IN_A_BROWSER {
            return self.options.sample_rate.unwrap_or(48_000.0);
        }
        self.context.sample_rate()
    }

    /// Both clocks, read together. While the audio runs, the audio clock is the SMOOTH reading of
    /// [`ClockFit`] (`currentTime` reaches the page in device-callback steps; a picture following
    /// it would judder); while it is stopped, the clock as it stands.
    pub(super) fn reading(&self) -> ClockReading {
        let performance = performance_now();
        let raw = self.audio_clock();
        let mut fit = self.fit.borrow_mut();
        if js::context_state(&self.context) == "running" {
            fit.observe(performance, raw);
            ClockReading::audio(performance, fit.audio_at(performance).unwrap_or(raw))
        } else {
            fit.reset();
            ClockReading::audio(performance, raw)
        }
    }

    /// Nothing holds the timeline for a stream any more (every stream was stopped): the timeline
    /// may go on at once.
    pub(super) fn holds_waiting_released(&mut self) {
        self.holds.waiting = false;
        for entry in self.streams.values_mut() {
            entry.waiting_since = None;
        }
    }

    /// True while a timer of the engine's own feeds the streams (the page is hidden and the sound
    /// keeps playing: updates come four times a second).
    pub(super) fn feeding_from_timer(&self) -> bool {
        self.hidden_timer.is_some()
    }

    /// The timeline's moves, the engine's making counted as the first.
    pub(super) fn moves(&self) -> u64 {
        1 + self.timeline.seek_count()
    }

    /// The rate as the application sees it (0 while it has the timeline standing still).
    pub(super) fn rate(&self) -> f64 {
        if self.holds.stood_still {
            0.0
        } else {
            self.timeline.rate()
        }
    }

    pub(super) fn now(&self) -> f64 {
        self.timeline.now(self.reading())
    }

    pub(super) fn time_at_frame(&self, timestamp_ms: f64) -> f64 {
        self.timeline.time_at_frame(timestamp_ms, self.reading())
    }

    /// The timeline time of the sound being put into the output now: what scheduling counts from.
    pub(super) fn output_time(&self) -> f64 {
        self.timeline.output_time(self.reading())
    }

    /// True while sound can be scheduled on the audio clock.
    pub(super) fn can_schedule(&self) -> bool {
        self.timeline.audio_started() && self.timeline.state() == TimelineState::Running
    }

    /// Changes `param` as `change` says at timeline time `at` (from `from`, its value then). The
    /// change is KEPT in timeline terms: it is scheduled now when the timeline maps to the audio
    /// clock, else when it next does (before audio starts, while paused), and placed again whenever
    /// that mapping changes (a seek, a rate change, a resumption), so it happens at its timeline
    /// time whatever happens in between.
    pub(super) fn apply(&mut self, param: &web_sys::AudioParam, change: ParamChange, from: f32, at: f64) -> Result<(), AudioError> {
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        let at = if at.is_finite() { at.max(earliest) } else { earliest };
        let fade = match change {
            ParamChange::Set(value) => Fade { start_time: at, end_time: at, from: value, to: value, curve: FadeCurve::Linear },
            ParamChange::Ramp { to, duration } => Fade::linear(at, duration.max(0.0), from, to),
        };
        self.automate(param, fade, earliest)
    }

    /// Runs a [`Fade`] on `param` (its times are timeline times), kept and placed again as
    /// [`apply`](Self::apply) says.
    pub(super) fn apply_fade(&mut self, param: &web_sys::AudioParam, fade: &Fade) -> Result<(), AudioError> {
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        self.automate(param, *fade, earliest)
    }

    /// The level `param` has at timeline time `time` as scheduled through [`apply`](Self::apply)
    /// (the latest change begun by then), or `otherwise` when none has begun.
    pub(super) fn level_at(&self, param: &web_sys::AudioParam, time: f64, otherwise: f32) -> f32 {
        self.automations.iter().filter(|(p, f)| p == param && f.start_time <= time).max_by(|a, b| a.1.start_time.total_cmp(&b.1.start_time)).map_or(otherwise, |(_, f)| f.value_at(time))
    }

    fn automate(&mut self, param: &web_sys::AudioParam, mut fade: Fade, earliest: f64) -> Result<(), AudioError> {
        if !IN_A_BROWSER {
            return Ok(());
        }
        // It starts from the value the parameter really has then (a fade still under way), not the
        // value last asked for.
        if let Some(value) = self.automations.iter().filter(|(p, f)| p == param && f.start_time <= fade.start_time).max_by(|a, b| a.1.start_time.total_cmp(&b.1.start_time)).map(|(_, f)| f.value_at(fade.start_time)) {
            if fade.curve == FadeCurve::Linear && fade.end_time > fade.start_time {
                fade.from = value;
            }
        }
        // A change replaces what was asked for the same parameter from its time on.
        self.automations.retain(|(p, f)| p != param || f.start_time < fade.start_time);
        let issued = self.issue(param, &fade, earliest);
        self.automations.push((param.clone(), fade));
        issued
    }

    /// Schedules what is still to come of `fade` from timeline time `earliest` on (the first moment
    /// that can still be scheduled, read ONCE by the caller: a change asked for "now" is at exactly
    /// that time), if the timeline maps to the audio clock now.
    fn issue(&self, param: &web_sys::AudioParam, fade: &Fade, earliest: f64) -> Result<(), AudioError> {
        let Some(part) = crate::mixing::remaining_fade(fade, earliest) else {
            return Ok(());
        };
        let Some(audio_at) = self.timeline.audio_time_for(part.start_time) else {
            return Ok(());
        };
        let audio_at = audio_at.max(self.audio_clock());
        graph::schedule_fade(param, &part, audio_at, self.timeline.rate(), self.options.fade_curve_points)
    }

    /// Places every kept change again on the timeline's current mapping (after it changed): each
    /// parameter's schedule is cancelled from now on, holding its value, and what is still to come
    /// is scheduled again. Changes long over are let go.
    fn replace_automation(&mut self) {
        let earliest = self.output_time() + self.options.schedule_lead.max(0.0);
        self.automations.retain(|(_, f)| f.end_time >= earliest - 1.0);
        if self.timeline.audio_time_for(earliest).is_none() {
            return;
        }
        let now = self.audio_clock();
        let mut done: Vec<web_sys::AudioParam> = Vec::new();
        let mut problems = Vec::new();
        for (param, _) in &self.automations {
            if done.contains(param) {
                continue;
            }
            graph::cancel_and_hold(param, now);
            let mut list: Vec<Fade> = self.automations.iter().filter(|(p, _)| p == param).map(|(_, f)| *f).collect();
            list.sort_by(|a, b| a.start_time.total_cmp(&b.start_time));
            for fade in list {
                if let Err(error) = self.issue(param, &fade, earliest) {
                    problems.push(error.to_string());
                }
            }
            done.push(param.clone());
        }
        for problem in problems {
            self.events.push(EngineEvent::Problem(problem));
        }
    }

    pub(super) fn build_chain(&self, effects: &[Effect]) -> Result<EffectChain, AudioError> {
        let lookup = |name: &str| self.sounds.get(name).map(|s| s.buffer.clone());
        EffectChain::build(&self.context, effects, &lookup)
    }

    /// The last node before the destination - the output gate, after the master and the
    /// master's effects: what the application's taps are fed from (so a recorder hears every
    /// fade).
    pub(super) fn output_node(&self) -> AudioNode {
        self.cut.clone().into()
    }

    /// Keeps `release` (the letting go of a cut sound's nodes) until the audio clock has passed
    /// `after` (the end of its fade) by a margin.
    pub(super) fn retire(&mut self, after: f64, release: Box<dyn FnOnce()>) {
        self.retiring.push((after, release));
    }

    /// A parameter that was glided: its changes kept in timeline terms are dropped (they would
    /// otherwise be placed again over the glide when the timeline's mapping changes).
    pub(super) fn forget_automation(&mut self, param: Option<web_sys::AudioParam>) {
        if let Some(param) = param {
            self.automations.retain(|(p, _)| p != &param);
        }
    }

    /// Takes over distortion amounts that waited for a cross-fade (every frame).
    fn tick_chains(&mut self) {
        let (now, seconds, clock) = (self.cut_start(), self.options.glide.max(0.0), self.audio_clock());
        if let Some(chain) = self.master_chain.as_mut() {
            chain.tick(now, seconds, clock);
        }
        for group in self.groups.values_mut() {
            if let Some(chain) = group.chain.as_mut() {
                chain.tick(now, seconds, clock);
            }
        }
        for copy in self.copies.values_mut() {
            copy.tick_chain(now, seconds, clock);
        }
        for entry in self.streams.values_mut() {
            entry.tick_chain(now, seconds, clock);
        }
    }

    /// Lets go of what was cut and has faded out.
    fn retire_due(&mut self) {
        let now = self.audio_clock();
        let margin = 0.05;
        let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.retiring).into_iter().partition(|(after, _)| now > after + margin);
        self.retiring = keep;
        for (_, release) in due {
            release();
        }
    }

    /// The audio-clock time a cut asked for now begins its fade at: the first moment that can
    /// still be scheduled (the main thread's view of the audio clock lags what is rendered).
    pub(super) fn cut_start(&self) -> f64 {
        self.audio_clock() + self.options.schedule_lead.max(0.0)
    }

    /// The engine runs its settling again at audio-clock time `at` (the end of the output's fade
    /// before a suspension): a silent buffer source of its own, ended at `at`, and a timer as a
    /// fallback. Frames call it too; this only makes it prompt.
    fn wake_at(&mut self, at: f64) {
        let weak = self.weak_self.clone();
        let wake = move || {
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut i) = inner.try_borrow_mut() {
                    i.settle();
                }
            }
        };
        if self.tick_buffer.is_none() {
            self.tick_buffer = graph::buffer_from(&self.context, self.sample_rate() as u32, &[vec![0.0]]).ok();
        }
        if let (Some(buffer), Ok(node)) = (self.tick_buffer.as_ref(), self.context.create_buffer_source()) {
            node.set_buffer(Some(buffer));
            node.set_loop(true);
            let ended = Closure::once_into_js(wake.clone());
            AudioScheduledSourceNode::set_onended(&node, Some(ended.unchecked_ref()));
            if connect(&node, &self.master).is_ok() && node.start().is_ok() {
                let _ = AudioScheduledSourceNode::stop_with_when(&node, at);
            }
        }
        if let Some(window) = js::window() {
            let ms = ((at - self.audio_clock()).max(0.0) * 1000.0).ceil() as i32 + 2;
            let timer = Closure::once_into_js(wake);
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(timer.unchecked_ref(), ms);
        }
    }

    /// The input node of a group (made on first use, at the group's gain, into the master).
    pub(super) fn group_input(&mut self, name: &str) -> Result<GainNode, AudioError> {
        if let Some(group) = self.groups.get(name) {
            return Ok(group.input.clone());
        }
        let input = graph::gain(&self.context, self.mix.group_gain(name))?;
        connect(&input, &self.master)?;
        self.groups.insert(name.to_string(), Group { input: input.clone(), chain: None });
        Ok(input)
    }

    /// Where a sound of `group` connects to.
    pub(super) fn destination_for(&mut self, group: Option<&str>) -> Result<AudioNode, AudioError> {
        match group {
            Some(name) => Ok(self.group_input(name)?.into()),
            None => Ok(self.master.clone().into()),
        }
    }

    pub(super) fn status(&self) -> AudioStatus {
        if self.closed {
            return AudioStatus::Closed;
        }
        if !self.ever_started {
            return AudioStatus::NotStarted;
        }
        if self.browser_interrupted {
            return AudioStatus::Interrupted;
        }
        if self.holds.paused || self.holds.hidden || self.holds.stood_still {
            return AudioStatus::Paused;
        }
        if self.holds.waiting {
            return AudioStatus::WaitingForStream;
        }
        AudioStatus::Running
    }

    fn pause_wanted(&self) -> bool {
        self.holds.paused || self.holds.hidden || self.holds.stood_still
    }

    fn want_running(&self) -> bool {
        self.start_requested && !self.pause_wanted() && !self.holds.waiting
    }

    pub(super) fn update(&mut self, frame_ms: f64) {
        if self.closed {
            return;
        }
        let started_at = performance_now();
        self.retired_timers.clear();
        self.timeline.start_on_frames(ClockReading::frame(frame_ms.min(started_at)));
        self.check_visibility();
        self.check_output_delay(started_at);
        self.slew_output_delay();
        self.glide_application_offset(started_at);
        let reading = self.reading();
        self.timeline.settle_rate_change(reading);
        if self.timeline.audio_started() {
            let out = self.output_time();
            self.limit_waiting(out, started_at);
            self.holds.waiting = self.streams.values().any(|s| s.wants_timeline_to_wait(out));
        }
        self.settle();
        self.retire_due();
        self.tick_chains();
        self.start_pending();
        let deadline = started_at + self.options.decode_budget_ms.max(0.0);
        self.update_streams(deadline);
        self.update_copies();
        self.build_analysis(deadline);
        self.last_now = self.now();
    }

    /// Starts the jobs the holds call for, then takes over what the context's state says.
    pub(super) fn settle(&mut self) {
        self.reconcile();
        self.observe();
    }

    fn reconcile(&mut self) {
        if self.closed {
            return;
        }
        let now_ms = performance_now();
        if let Some((_, _, since)) = self.job {
            if now_ms - since < 3000.0 {
                return;
            }
            self.job = None;
        }
        let running = js::context_state(&self.context) == "running";
        let want = self.want_running();
        if running && !want && self.ever_started {
            // The browser's suspension is a hard stop: the output fades out first, and the
            // suspension follows the fade (the timeline stops where the audio clock does).
            match self.gate.stop_wanted(self.audio_clock()) {
                GateStep::FadeOut(window) => {
                    graph::fade_out(&self.cut.gain(), &window, self.gate_level.at(window.start) as f32);
                    self.gate_level = GainLevel::Silent;
                    self.wake_at(window.end);
                }
                GateStep::Suspend => self.begin_job(JobKind::Suspend),
                _ => {}
            }
        } else if running && want {
            // Wanted running again before the suspension came: back up from where the fade is.
            if let GateStep::FadeIn(window) = self.gate.run_wanted(self.audio_clock()) {
                graph::glide(&self.cut.gain(), 1.0, window.start, window.end - window.start);
                self.gate_level = GainLevel::FadingIn(window);
            }
        } else if !running && want && self.may_resume(now_ms) {
            self.last_resume_attempt = now_ms;
            self.prepare_resume();
            self.begin_job(JobKind::Resume);
        }
    }

    /// Before the context is resumed: an output that was faded out (or stopped by the browser)
    /// fades back in from the moment the audio clock goes on (it stands still while suspended).
    fn prepare_resume(&mut self) {
        if let GateStep::FadeIn(window) = self.gate.run_wanted(self.audio_clock()) {
            graph::fade_in(&self.cut.gain(), &window, 1.0);
            self.gate_level = GainLevel::FadingIn(window);
        }
    }

    /// Takes over a little more of a new application offset ([`EngineOptions::offset_glide`]
    /// seconds of it per second since the last update).
    fn glide_application_offset(&mut self, now_ms: f64) {
        let since = self.last_update_ms.map_or(0.0, |last| ((now_ms - last) / 1000.0).max(0.0));
        self.last_update_ms = Some(now_ms);
        let rate = self.options.offset_glide.clamp(0.0, 0.95);
        if self.timeline.application_offset_target().is_some() {
            // A gap between updates (a hidden page's timer) is not taken in one go.
            self.timeline.step_application_offset(rate * since.min(0.1));
        }
    }

    /// A stream that has held the timeline longer than [`EngineOptions::longest_wait`] gives up
    /// waiting ([`EngineEvent::StreamStoppedWaiting`]).
    fn limit_waiting(&mut self, play_time: f64, now_ms: f64) {
        let limit = self.options.longest_wait;
        let mut gave_up = Vec::new();
        for entry in self.streams.values_mut() {
            if !entry.wants_timeline_to_wait(play_time) {
                entry.waiting_since = None;
                continue;
            }
            let Some(limit) = limit else {
                continue;
            };
            let since = *entry.waiting_since.get_or_insert(now_ms);
            if now_ms - since > limit.max(0.0) * 1000.0 {
                entry.give_up_waiting(play_time);
                entry.waiting_since = None;
                gave_up.push(entry.name.clone());
            }
        }
        for name in gave_up {
            self.events.push(EngineEvent::StreamStoppedWaiting { name });
        }
    }

    /// Whether the context, not running while it should, is to be resumed now: at once when the
    /// engine suspended it itself (a pause, a hidden page, a waiting stream - a quick resume is no
    /// interruption) or before the audio ever ran (the first start); after the browser stopped it
    /// (an interruption, reported first), only every [`EngineOptions::resume_retry_interval`].
    fn may_resume(&self, now_ms: f64) -> bool {
        if self.we_suspended || !self.ever_started {
            return true;
        }
        self.browser_interrupted && now_ms - self.last_resume_attempt >= self.options.resume_retry_interval.max(0.05) * 1000.0
    }

    fn begin_job(&mut self, kind: JobKind) {
        let promise = match kind {
            JobKind::Suspend => self.context.suspend(),
            JobKind::Resume => self.context.resume(),
        };
        let Ok(promise) = promise else {
            return;
        };
        let id = self.next_job;
        self.next_job += 1;
        self.job = Some((kind, id, performance_now()));
        self.we_suspended = kind == JobKind::Suspend;
        let weak = self.weak_self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = js::wait(promise).await;
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut i) = inner.try_borrow_mut() {
                    if i.job.is_some_and(|(_, j, _)| j == id) {
                        i.job = None;
                    }
                    i.settle();
                }
            }
        });
    }

    /// Takes over what the context's state says: audio started or back, paused, interrupted.
    fn observe(&mut self) {
        let state = js::context_state(&self.context);
        let reading = self.reading();
        // A job whose end shows in the context's state is over, whether or not the settling of its
        // promise has been seen yet: a job left standing would hide an interruption (a Resume job
        // makes a suspension read as our own resuming) and hold the next job back for its timeout.
        if matches!((self.job, state.as_str()), (Some((JobKind::Resume, _, _)), "running") | (Some((JobKind::Suspend, _, _)), "suspended")) {
            self.job = None;
        }
        if state == "closed" {
            self.closed = true;
            return;
        }
        if state == "running" {
            self.start_requested = true;
            self.we_suspended = false;
            if !self.timeline.audio_started() {
                let carried_on = self.timeline.is_running_on_frames();
                // The reported output delay is part of the hand-over, so that it does not move the
                // time as heard on the next frame.
                if self.options.output_delay == OutputDelay::Reported {
                    self.timeline.set_output_delay(js::reported_output_delay(&self.context));
                    self.last_delay_check = reading.performance_ms;
                }
                self.timeline.start_audio(reading);
                self.epoch += 1;
                if !self.ever_started {
                    self.ever_started = true;
                    self.events.push(EngineEvent::AudioStarted);
                    self.on_audio_started();
                } else if carried_on {
                    self.browser_interrupted = false;
                    self.events.push(EngineEvent::AudioResumed);
                    let now = self.timeline.now(reading);
                    self.reposition_everything(now, 0.0);
                }
                self.detach_first_action();
            }
            if self.browser_interrupted {
                self.browser_interrupted = false;
                self.events.push(EngineEvent::AudioResumed);
                self.detach_first_action();
            }
            if self.timeline.is_paused() && !self.pause_wanted() {
                self.timeline.resume(reading);
                self.epoch += 1;
            }
            if self.timeline.is_interrupted() && !self.holds.waiting {
                self.timeline.end_interruption(reading);
                self.epoch += 1;
            }
            return;
        }
        // Not running: suspended (by us, or by the browser), or "interrupted".
        if !self.timeline.audio_started() {
            // Before audio (or while carrying on without it): the holds act on frame time at once.
            let frames = ClockReading::frame(reading.performance_ms);
            if self.pause_wanted() && !self.timeline.is_paused() {
                self.timeline.pause(frames);
            } else if !self.pause_wanted() && self.timeline.is_paused() {
                self.timeline.resume(frames);
            }
            return;
        }
        if self.pause_wanted() && !self.timeline.is_paused() {
            self.timeline.pause(reading);
            self.epoch += 1;
        }
        if self.holds.waiting && !self.timeline.is_interrupted() {
            self.timeline.interrupt(reading);
            self.epoch += 1;
        }
        // The clock stands still while the context is suspended: the timeline goes on from that
        // value when it runs again.
        self.timeline.hold_reference(reading);
        let resuming = matches!(self.job, Some((JobKind::Resume, _, _)));
        if self.want_running() && !resuming && !self.we_suspended && !self.browser_interrupted {
            // Nobody asked for this: the audio stopped by itself. (It comes back faded in.)
            if self.gate.stopped_by_browser() == GateStep::Mute {
                let at = self.audio_clock();
                let gain = self.cut.gain();
                let _ = gain.cancel_scheduled_values(at);
                let _ = gain.set_value_at_time(0.0, at);
                self.gate_level = GainLevel::Silent;
            }
            self.browser_interrupted = true;
            self.events.push(EngineEvent::AudioInterrupted);
            match self.options.on_interruption {
                OnInterruption::StopTimeline => self.timeline.interrupt(reading),
                OnInterruption::CarryOnWithFrameTime => self.timeline.run_on_frames(reading),
            }
            self.epoch += 1;
            self.attach_first_action();
        }
    }

    pub(super) fn user_action(&mut self) {
        // (There is no visitor outside a browser, and nothing to start.)
        if self.closed || !IN_A_BROWSER {
            return;
        }
        self.start_requested = true;
        // Never sound while the application (or the hidden page) holds the audio paused.
        if js::context_state(&self.context) != "running" && !self.pause_wanted() {
            // Called inside the user's action: the browser allows the audio to start here.
            self.last_resume_attempt = performance_now();
            self.prepare_resume();
            self.begin_job(JobKind::Resume);
        }
    }

    fn attach_first_action(&mut self) {
        if self.first_action.is_some() {
            return;
        }
        let Some(window) = js::window() else {
            return;
        };
        let weak = self.weak_self.clone();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event: web_sys::Event| {
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut i) = inner.try_borrow_mut() {
                    i.user_action();
                }
            }
        });
        let options = AddEventListenerOptions::new();
        options.set_capture(true);
        options.set_passive(true);
        for kind in FIRST_ACTION_EVENTS {
            let _ = window.add_event_listener_with_callback_and_add_event_listener_options(kind, closure.as_ref().unchecked_ref(), &options);
        }
        self.first_action = Some(closure);
    }

    fn detach_first_action(&mut self) {
        let Some(closure) = self.first_action.take() else {
            return;
        };
        if let Some(window) = js::window() {
            for kind in FIRST_ACTION_EVENTS {
                let _ = window.remove_event_listener_with_callback_and_bool(kind, closure.as_ref().unchecked_ref(), true);
            }
        }
        // Never called from inside the listener itself, so it can go now.
        drop(closure);
    }

    fn attach_visibility(&mut self) {
        let Some(document) = js::window().and_then(|w| w.document()) else {
            return;
        };
        let weak = self.weak_self.clone();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |_event: web_sys::Event| {
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut i) = inner.try_borrow_mut() {
                    i.check_visibility();
                    i.settle();
                }
            }
        });
        let _ = document.add_event_listener_with_callback_and_bool("visibilitychange", closure.as_ref().unchecked_ref(), false);
        self.visibility = Some(closure);
    }

    fn check_visibility(&mut self) {
        let hidden = js::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
        if hidden != self.page_hidden {
            self.page_hidden = hidden;
            self.events.push(if hidden { EngineEvent::PageHidden } else { EngineEvent::PageVisible });
        }
        self.holds.hidden = hidden && self.options.when_hidden == WhenHidden::PauseWithPicture;
        // Kept playing while hidden: the browser draws no frames, so a timer feeds the streams.
        let keep_feeding = hidden && self.options.when_hidden == WhenHidden::KeepPlaying;
        if keep_feeding && self.hidden_timer.is_none() {
            self.start_hidden_timer();
        } else if !keep_feeding {
            if let Some((id, closure)) = self.hidden_timer.take() {
                if let Some(window) = js::window() {
                    window.clear_interval_with_handle(id);
                }
                // It may be the timer that is running now: let go of it at the next update.
                self.retired_timers.push(closure);
            }
        }
    }

    fn start_hidden_timer(&mut self) {
        let Some(window) = js::window() else {
            return;
        };
        let weak = self.weak_self.clone();
        let closure = Closure::<dyn FnMut()>::new(move || {
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut i) = inner.try_borrow_mut() {
                    i.update(performance_now());
                }
            }
        });
        let interval = (HIDDEN_FEED_INTERVAL * 1000.0) as i32;
        if let Ok(id) = window.set_interval_with_callback_and_timeout_and_arguments_0(closure.as_ref().unchecked_ref(), interval) {
            self.hidden_timer = Some((id, closure));
        }
    }

    fn check_output_delay(&mut self, now_ms: f64) {
        if self.options.output_delay != OutputDelay::Reported || !self.timeline.audio_started() || self.timeline.state() != TimelineState::Running {
            return;
        }
        if now_ms - self.last_delay_check < self.options.output_delay_check_interval.max(0.0) * 1000.0 {
            return;
        }
        self.last_delay_check = now_ms;
        let reported = js::reported_output_delay(&self.context);
        if (reported - self.timeline.output_delay()).abs() > self.options.output_delay_threshold.max(0.0) {
            self.timeline.aim_output_delay(reported);
        }
    }

    /// Moves the output delay a little toward a newly reported one (each change moves the time as
    /// heard by that much, so it is spread over many updates instead of one jump) - only while the
    /// timeline runs: a paused or interrupted timeline stands still, and the rest of the change
    /// is taken over, in the same small steps, once it runs again ([`Timeline::step_output_delay`]).
    fn slew_output_delay(&mut self) {
        self.timeline.step_output_delay(DELAY_SLEW_PER_UPDATE);
    }

    fn seek(&mut self, seconds: f64) {
        let reading = self.reading();
        let before = self.timeline.now(reading);
        // A seek that does not move the timeline (to the time it reads, within about a sample)
        // changes nothing: nothing is stopped, dropped or counted.
        if !self.timeline.seek(seconds, reading) {
            return;
        }
        self.epoch += 1;
        // Plays still waiting to be started: those for a time the jump passed over are dropped,
        // the others wait on.
        self.pending.retain(|play| crate::playback::survives_seek(play.at, false, seconds));
        self.reposition_everything(before, seconds - before);
        self.follow_timeline();
        self.mark_followed();
    }

    fn set_rate(&mut self, rate: f64) {
        if rate.is_nan() {
            return;
        }
        if rate <= 0.0 {
            // Rate 0: the timeline stands still, like a pause (the sound is suspended with it).
            if !self.holds.stood_still {
                self.holds.stood_still = true;
                self.settle();
            }
            return;
        }
        let was_still = self.holds.stood_still;
        self.holds.stood_still = false;
        let reading = self.reading();
        // On the audio clock the change is timed a little ahead, on a render-quantum boundary (the
        // browser changes a playing buffer's speed only there): the timeline and every playing
        // sound change at that same audio-clock sample, instead of the sound changing whenever
        // the message reaches the audio thread.
        let sample_rate = self.sample_rate() as f64;
        let ahead = self.audio_clock().max(reading.audio_time.unwrap_or(0.0)) + self.options.schedule_lead.max(0.0);
        let at = (ahead * sample_rate / RENDER_QUANTUM).ceil() * RENDER_QUANTUM / sample_rate;
        if self.timeline.set_rate_at(rate, reading, at) {
            self.epoch += 1;
            self.follow_timeline();
        }
        if was_still {
            self.settle();
        }
    }

    /// After the timeline jumped by `jump` (from `before`): loaded sounds that sound stop, those
    /// waiting for a time at or after the new position are kept (the caller places them again),
    /// streams are moved.
    fn reposition_everything(&mut self, before: f64, jump: f64) {
        let after = before + jump;
        let context = self.context.clone();
        if jump == 0.0 {
            // The timeline did not move (the audio clock took it over again after carrying on with
            // frame time): every loaded sound goes on from where it is now, placed on the new
            // mapping.
            let at = self.output_time() + self.options.schedule_lead.max(0.0);
            let mut over = Vec::new();
            let mut problems = Vec::new();
            for (id, copy) in self.copies.iter_mut() {
                // (A paused copy stands outside the timeline.)
                if copy.waits_to_start(&context) || copy.paused.is_some() {
                    continue;
                }
                match copy.restart_at(&context, &self.timeline, at) {
                    Ok(true) => {}
                    Ok(false) => over.push(*id),
                    Err(error) => {
                        problems.push(error.to_string());
                        over.push(*id);
                    }
                }
            }
            for id in over {
                self.discard_copy(id);
            }
            for problem in problems {
                self.events.push(EngineEvent::Problem(problem));
            }
        } else {
            // Those sounding fade out over the de-click time (the new position's sound fades in).
            let ids: Vec<u64> = self.copies.iter().filter(|(_, copy)| copy.paused.is_none() && !crate::playback::survives_seek(copy.run.timing.start_time, !copy.waits_to_start(&context), after)).map(|(id, _)| *id).collect();
            for id in ids {
                self.cut_copy(id);
            }
        }
        let ids: Vec<u64> = self.streams.keys().copied().collect();
        for id in ids {
            if let Some(mut entry) = self.streams.remove(&id) {
                entry.reposition(self, before, after);
                self.streams.insert(id, entry);
            }
        }
    }

    /// Keeps every scheduled source in step with the timeline (after a rate change or a resume).
    pub(super) fn follow_timeline(&mut self) {
        self.replace_automation();
        let context = self.context.clone();
        for copy in self.copies.values_mut() {
            if let Err(error) = copy.source_follow(&context, &self.timeline) {
                self.events.push(EngineEvent::Problem(error.to_string()));
            }
        }
        for entry in self.streams.values_mut() {
            if let Err(error) = entry.follow(&context, &self.timeline) {
                self.events.push(EngineEvent::Problem(error.to_string()));
            }
        }
    }

    pub(super) fn followed_epoch(&self) -> u64 {
        self.followed
    }

    pub(super) fn mark_followed(&mut self) {
        self.followed = self.epoch;
    }
}
