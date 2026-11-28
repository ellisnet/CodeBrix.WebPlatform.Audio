//! The browser's built-in effects, described as plain data: what an application attaches to a
//! sound or a group (an ordered chain, [`Effect`]), the parameters it can change at exact
//! timeline times ([`EffectParam`], [`ParamChange`]), and the numbers the browser layer hands to
//! the audio nodes (kept to their ranges here, so that every case is testable without a browser).
//!
//! | effect | browser node | parameters changeable at exact times |
//! |---|---|---|
//! | [`Filter`] | `BiquadFilterNode` (the [`FilterType`]s) | frequency, Q, gain |
//! | [`Echo`] | `DelayNode` with a feedback loop, wet and dry levels | delay, feedback, wet, dry |
//! | [`Reverb`] | `ConvolverNode` from an impulse response, wet and dry levels | wet, dry |
//! | [`Compressor`] | `DynamicsCompressorNode` | threshold, knee, ratio, attack, release |
//! | [`Distortion`] | two `WaveShaperNode`s with curves from [`distortion_curve`], wet and dry | wet, dry; the amount ([`EffectParam::Amount`]) at once or GLIDED (the browser cannot schedule a new curve: a glide cross-fades from the old curve to the new one) |
//!
//! Besides "at time T" ([`ParamChange`]), every parameter can be GLIDED to a new value: it moves
//! there in a straight line over a short time (the engine's `glide` option, one frame by default)
//! from wherever it is, so a parameter changed every frame (a sweep driven by the picture) moves
//! smoothly instead of in steps - the browser layer's `glide_*_effect_param` calls.
//!
//! The effects run on the browser's audio thread; nothing of them is in this crate's analysis
//! (see [`crate::analysis::mix`]).

use std::f32::consts::FRAC_1_SQRT_2;

/// The kinds of the browser's filter (`BiquadFilterNode.type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FilterType {
    /// Passes below the frequency (Q: the resonance at it). The default.
    #[default]
    LowPass,
    /// Passes above the frequency.
    HighPass,
    /// Passes a band around the frequency (Q: its narrowness).
    BandPass,
    /// Boosts or cuts below the frequency by `gain_db`.
    LowShelf,
    /// Boosts or cuts above the frequency by `gain_db`.
    HighShelf,
    /// Boosts or cuts a band around the frequency by `gain_db`.
    Peaking,
    /// Removes a band around the frequency.
    Notch,
    /// Passes everything, shifting the phase around the frequency.
    AllPass,
}

/// A filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    /// The kind.
    pub kind: FilterType,
    /// The frequency, in hertz.
    pub frequency: f32,
    /// The Q (resonance or narrowness).
    pub q: f32,
    /// The boost (positive) or cut, in decibels (shelves and peaking only).
    pub gain_db: f32,
}

impl Default for Filter {
    /// A low-pass at 1000 Hz, Q 0.7071 (no resonance), gain 0.
    fn default() -> Self {
        Filter { kind: FilterType::LowPass, frequency: 1000.0, q: FRAC_1_SQRT_2, gain_db: 0.0 }
    }
}

impl Filter {
    /// A filter of this kind at `frequency` hertz, with the other values at their defaults.
    pub fn new(kind: FilterType, frequency: f32) -> Filter {
        Filter { kind, frequency, ..Filter::default() }
    }
}

/// An echo: the sound again after `delay` seconds, each repeat `feedback` times the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    /// The time between repeats, in seconds (up to `max_delay`).
    pub delay: f64,
    /// How much of each repeat comes back (0..0.95; more would never die away).
    pub feedback: f32,
    /// The level of the repeats.
    pub wet: f32,
    /// The level of the sound itself.
    pub dry: f32,
    /// The longest delay the echo can be changed to later, in seconds (1 to 180).
    pub max_delay: f64,
}

impl Default for Echo {
    /// 0.3 s, feedback 0.35, wet 0.5, dry 1, at most 2 s.
    fn default() -> Self {
        Echo { delay: 0.3, feedback: 0.35, wet: 0.5, dry: 1.0, max_delay: 2.0 }
    }
}

/// Where a reverb's impulse response comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum ImpulseResponse {
    /// Samples given by the application: one vector per channel (1, 2 or 4 channels).
    Samples {
        /// Samples per second.
        sample_rate: u32,
        /// The channels.
        channels: Vec<Vec<f32>>,
    },
    /// A sound already loaded and registered under this name.
    Sound(String),
}

/// A reverb, by convolution with an impulse response (a recording of a room's answer to a click).
#[derive(Clone, Debug, PartialEq)]
pub struct Reverb {
    /// The impulse response.
    pub impulse: ImpulseResponse,
    /// The level of the reverberation.
    pub wet: f32,
    /// The level of the sound itself.
    pub dry: f32,
    /// Let the browser scale the impulse response to a standard loudness (its default: on).
    pub normalize: bool,
}

impl Reverb {
    /// A reverb from an impulse response, wet 0.4, dry 1, normalised.
    pub fn new(impulse: ImpulseResponse) -> Reverb {
        Reverb { impulse, wet: 0.4, dry: 1.0, normalize: true }
    }
}

/// A compressor (evens out the level; above the threshold the level rises `ratio` times slower).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compressor {
    /// The level above which it compresses, in decibels (-100..0).
    pub threshold_db: f32,
    /// The width of the soft knee, in decibels (0..40).
    pub knee_db: f32,
    /// The ratio (1..20).
    pub ratio: f32,
    /// How fast it reacts, in seconds (0..1).
    pub attack: f32,
    /// How fast it lets go, in seconds (0..1).
    pub release: f32,
}

impl Default for Compressor {
    /// The browser's defaults: -24 dB, knee 30 dB, ratio 12, attack 0.003 s, release 0.25 s.
    fn default() -> Self {
        Compressor { threshold_db: -24.0, knee_db: 30.0, ratio: 12.0, attack: 0.003, release: 0.25 }
    }
}

/// How finely a distortion works (`WaveShaperNode.oversample`): more is cleaner and costs more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Oversample {
    /// No oversampling.
    None,
    /// Twice.
    Twice,
    /// Four times (the default).
    #[default]
    FourTimes,
}

/// A distortion (a wave-shaping curve).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    /// How strong, 0 (none) .. 1 (hard clipping).
    pub amount: f32,
    /// The level of the distorted sound.
    pub wet: f32,
    /// The level of the sound itself.
    pub dry: f32,
    /// Oversampling.
    pub oversample: Oversample,
    /// The number of points of the curve.
    pub curve_points: usize,
}

impl Default for Distortion {
    /// Amount 0.5, fully wet, no dry, four times oversampled, 2049 points.
    fn default() -> Self {
        Distortion { amount: 0.5, wet: 1.0, dry: 0.0, oversample: Oversample::FourTimes, curve_points: 2049 }
    }
}

/// One effect of a chain.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// A filter.
    Filter(Filter),
    /// An echo.
    Echo(Echo),
    /// A reverb.
    Reverb(Reverb),
    /// A compressor.
    Compressor(Compressor),
    /// A distortion.
    Distortion(Distortion),
}

/// A parameter of an effect in a chain, to change at an exact time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectParam {
    /// A filter's frequency (hertz).
    Frequency,
    /// A filter's Q.
    Q,
    /// A filter's gain (decibels).
    Gain,
    /// An echo's delay (seconds).
    Delay,
    /// An echo's feedback.
    Feedback,
    /// The wet level (echo, reverb, distortion).
    Wet,
    /// The dry level (echo, reverb, distortion).
    Dry,
    /// A compressor's threshold (decibels).
    Threshold,
    /// A compressor's knee (decibels).
    Knee,
    /// A compressor's ratio.
    Ratio,
    /// A compressor's attack (seconds).
    Attack,
    /// A compressor's release (seconds).
    Release,
    /// A distortion's amount, 0..1. Not a browser parameter: changed at once (whatever the time
    /// asked for) or glided (a cross-fade between the old and the new curve).
    Amount,
}

impl EffectParam {
    /// True when `effect` has this parameter.
    pub fn applies_to(self, effect: &Effect) -> bool {
        use EffectParam::*;
        match effect {
            Effect::Filter(_) => matches!(self, Frequency | Q | Gain),
            Effect::Echo(_) => matches!(self, Delay | Feedback | Wet | Dry),
            Effect::Reverb(_) => matches!(self, Wet | Dry),
            Effect::Distortion(_) => matches!(self, Wet | Dry | Amount),
            Effect::Compressor(_) => matches!(self, Threshold | Knee | Ratio | Attack | Release),
        }
    }

    /// The value kept to the parameter's range (`max_delay` for an echo's delay); not a number is
    /// taken as the low end.
    pub fn clamp(self, value: f32, max_delay: f64) -> f32 {
        let (low, high) = match self {
            EffectParam::Frequency => (10.0, 24_000.0),
            EffectParam::Q => (0.0001, 1000.0),
            EffectParam::Gain => (-40.0, 40.0),
            EffectParam::Delay => (0.0, max_delay as f32),
            EffectParam::Feedback => (0.0, 0.95),
            EffectParam::Wet | EffectParam::Dry => (0.0, 4.0),
            EffectParam::Threshold => (-100.0, 0.0),
            EffectParam::Knee => (0.0, 40.0),
            EffectParam::Ratio => (1.0, 20.0),
            EffectParam::Attack | EffectParam::Release => (0.0, 1.0),
            EffectParam::Amount => (0.0, 1.0),
        };
        if value.is_nan() {
            low
        } else {
            value.clamp(low, high)
        }
    }
}

/// How a parameter (or a volume) changes at a timeline time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamChange {
    /// Jumps to the value at the time.
    Set(f32),
    /// Moves in a straight line from its value at the time to `to`, over `duration` seconds.
    Ramp {
        /// The value at the end.
        to: f32,
        /// How long, in timeline seconds.
        duration: f64,
    },
}

/// The longest effects tail kept after a sound has played, in seconds.
pub const MAX_TAIL: f64 = 30.0;

/// How long a chain of effects goes on sounding after its sound has ended, in seconds: an echo
/// repeats until its feedback has brought it below a thousandth (-60 dB), a reverb rings for its
/// impulse response's length (`sound_length` gives the length of a loaded sound used as one);
/// filters, the compressor and the distortion add nothing. The chain is kept that long before it is
/// let go, so the tail is heard. At most [`MAX_TAIL`].
///
/// ```
/// use codebrix_audio::effects::{effects_tail, Echo, Effect, Filter, FilterType};
///
/// let echo = Effect::Echo(Echo { delay: 0.25, feedback: 0.5, ..Echo::default() });
/// let tail = effects_tail(&[Effect::Filter(Filter::new(FilterType::LowPass, 800.0)), echo], &|_| None);
/// assert!((tail - 0.25 * 11.0).abs() < 1e-9);
/// ```
pub fn effects_tail(effects: &[Effect], sound_length: &dyn Fn(&str) -> Option<f64>) -> f64 {
    let mut tail = 0.0;
    for effect in effects {
        tail += match checked(effect) {
            Effect::Echo(e) => {
                let feedback = e.feedback.clamp(0.0, 0.999) as f64;
                let repeats = if feedback <= 0.0 { 1.0 } else { ((0.001f64).ln() / feedback.ln()).ceil().max(0.0) + 1.0 };
                e.delay * repeats
            }
            Effect::Reverb(r) => match &r.impulse {
                ImpulseResponse::Samples { sample_rate, channels } => channels.first().map_or(0, Vec::len) as f64 / (*sample_rate).max(1) as f64,
                ImpulseResponse::Sound(name) => sound_length(name).unwrap_or(0.0),
            },
            _ => 0.0,
        };
    }
    tail.min(MAX_TAIL)
}

/// The value of an effect kept to the ranges the browser accepts (see [`EffectParam::clamp`]).
pub fn checked(effect: &Effect) -> Effect {
    use EffectParam as P;
    match effect {
        Effect::Filter(f) => Effect::Filter(Filter { kind: f.kind, frequency: P::Frequency.clamp(f.frequency, 0.0), q: P::Q.clamp(f.q, 0.0), gain_db: P::Gain.clamp(f.gain_db, 0.0) }),
        Effect::Echo(e) => {
            let max_delay = if e.max_delay.is_finite() { e.max_delay.clamp(1.0, 180.0) } else { 2.0 };
            Effect::Echo(Echo { delay: P::Delay.clamp(e.delay as f32, max_delay) as f64, feedback: P::Feedback.clamp(e.feedback, 0.0), wet: P::Wet.clamp(e.wet, 0.0), dry: P::Dry.clamp(e.dry, 0.0), max_delay })
        }
        Effect::Reverb(r) => Effect::Reverb(Reverb { impulse: r.impulse.clone(), wet: P::Wet.clamp(r.wet, 0.0), dry: P::Dry.clamp(r.dry, 0.0), normalize: r.normalize }),
        Effect::Compressor(c) => Effect::Compressor(Compressor {
            threshold_db: P::Threshold.clamp(c.threshold_db, 0.0),
            knee_db: P::Knee.clamp(c.knee_db, 0.0),
            ratio: P::Ratio.clamp(c.ratio, 0.0),
            attack: P::Attack.clamp(c.attack, 0.0),
            release: P::Release.clamp(c.release, 0.0),
        }),
        Effect::Distortion(d) => Effect::Distortion(Distortion {
            amount: if d.amount.is_finite() { d.amount.clamp(0.0, 1.0) } else { 0.0 },
            wet: P::Wet.clamp(d.wet, 0.0),
            dry: P::Dry.clamp(d.dry, 0.0),
            oversample: d.oversample,
            curve_points: d.curve_points.clamp(3, 65_537),
        }),
    }
}

/// The wave-shaping curve of a distortion of `amount` (0..1) with `points` points over the input
/// range -1..1: `y = (1 + k) x / (1 + k |x|)` with `k = 2 amount / (1 - amount)` - a straight
/// line at 0, a growing soft saturation, and hard clipping towards 1. Odd-symmetric, and 1 at 1.
///
/// ```
/// use codebrix_audio::effects::distortion_curve;
///
/// let clean = distortion_curve(0.0, 5);
/// assert_eq!(clean, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
/// let driven = distortion_curve(0.8, 5);
/// assert!(driven[3] > 0.9, "a half-level input comes out near full level");
/// ```
pub fn distortion_curve(amount: f32, points: usize) -> Vec<f32> {
    let points = points.max(3);
    let amount = if amount.is_finite() { amount.clamp(0.0, 0.999) } else { 0.0 };
    let k = 2.0 * amount / (1.0 - amount);
    (0..points)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f32 / (points - 1) as f32;
            (1.0 + k) * x / (1.0 + k * x.abs())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_belong_to_their_effects() {
        let filter = Effect::Filter(Filter::default());
        assert!(EffectParam::Frequency.applies_to(&filter));
        assert!(!EffectParam::Wet.applies_to(&filter));
        let echo = Effect::Echo(Echo::default());
        assert!(EffectParam::Feedback.applies_to(&echo));
        assert!(!EffectParam::Ratio.applies_to(&echo));
        assert!(EffectParam::Wet.applies_to(&Effect::Distortion(Distortion::default())));
        assert!(EffectParam::Amount.applies_to(&Effect::Distortion(Distortion::default())));
        assert!(!EffectParam::Amount.applies_to(&filter));
        assert_eq!(EffectParam::Amount.clamp(1.5, 0.0), 1.0);
    }

    #[test]
    fn values_are_kept_to_what_the_browser_accepts() {
        assert_eq!(EffectParam::Feedback.clamp(1.5, 0.0), 0.95);
        assert_eq!(EffectParam::Delay.clamp(5.0, 2.0), 2.0);
        assert_eq!(EffectParam::Ratio.clamp(f32::NAN, 0.0), 1.0);
        let Effect::Echo(echo) = checked(&Effect::Echo(Echo { delay: 9.0, max_delay: 500.0, ..Echo::default() })) else { unreachable!() };
        assert_eq!((echo.delay, echo.max_delay), (9.0, 180.0));
        let Effect::Distortion(d) = checked(&Effect::Distortion(Distortion { amount: 3.0, curve_points: 1, ..Distortion::default() })) else { unreachable!() };
        assert_eq!((d.amount, d.curve_points), (1.0, 3));
    }

    #[test]
    fn the_distortion_curve_is_odd_and_ends_at_full_level() {
        for amount in [0.0, 0.3, 0.9, 1.0] {
            let curve = distortion_curve(amount, 101);
            assert_eq!(curve.len(), 101);
            assert!((curve[100] - 1.0).abs() < 1e-5 && (curve[0] + 1.0).abs() < 1e-5);
            assert!(curve[50].abs() < 1e-6);
            for i in 0..50 {
                assert!((curve[i] + curve[100 - i]).abs() < 1e-5);
                assert!(curve[i] <= curve[i + 1], "rising");
            }
        }
        assert!(distortion_curve(0.9, 101)[75] > distortion_curve(0.3, 101)[75], "stronger means louder at half level");
    }

    #[test]
    fn an_effects_tail_lasts_as_long_as_the_echo_and_the_reverb_ring() {
        let none = |_: &str| None;
        assert_eq!(effects_tail(&[], &none), 0.0);
        assert_eq!(effects_tail(&[Effect::Compressor(Compressor::default()), Effect::Distortion(Distortion::default())], &none), 0.0);
        let room = ImpulseResponse::Samples { sample_rate: 48000, channels: vec![vec![0.0; 96000]] };
        assert_eq!(effects_tail(&[Effect::Reverb(Reverb::new(room))], &none), 2.0);
        let hall = Effect::Reverb(Reverb::new(ImpulseResponse::Sound("hall".to_string())));
        assert_eq!(effects_tail(&[hall], &|name: &str| (name == "hall").then_some(3.5)), 3.5);
        let no_feedback = Effect::Echo(Echo { delay: 0.4, feedback: 0.0, ..Echo::default() });
        assert!((effects_tail(&[no_feedback], &none) - 0.4).abs() < 1e-6);
        let endless = Effect::Echo(Echo { delay: 1.0, feedback: 2.0, max_delay: 2.0, ..Echo::default() });
        assert_eq!(effects_tail(&[endless], &none), MAX_TAIL);
    }
}
