//! Building and steering the browser's audio nodes: parameter automation at exact audio-clock
//! times, effect chains, panners.

use wasm_bindgen::JsCast;
use web_sys::{AudioBuffer, AudioContext, AudioNode, AudioParam, BiquadFilterNode, BiquadFilterType, ConvolverNode, DelayNode, DistanceModelType, DynamicsCompressorNode, GainNode, OverSampleType, PannerNode, PanningModelType, StereoPannerNode, WaveShaperNode};

use super::js::{browser_error, nothing, IN_A_BROWSER};
use crate::effects::{checked, distortion_curve, Effect, EffectParam, FilterType, ImpulseResponse, Oversample, ParamChange, Reverb};
use crate::error::AudioError;
use crate::mixing::{Fade, FadeCurve};
use crate::spatial::{DistanceModel, PanningQuality, SpatialOptions, Vec3};

/// Cancels what is scheduled on `param` from audio-clock time `at` on, HOLDING the value it has at
/// `at` (`cancelAndHoldAtTime`, read by reflection: web-sys does not bind it; Chrome and Safari
/// have it). False where the browser lacks it: then only the plain cancel is done, and the caller
/// sets the value at `at` itself.
pub(crate) fn cancel_and_hold(param: &AudioParam, at: f64) -> bool {
    let target: &wasm_bindgen::JsValue = param.as_ref();
    let held = js_sys::Reflect::get(target, &wasm_bindgen::JsValue::from_str("cancelAndHoldAtTime"))
        .ok()
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        .is_some_and(|f| f.call1(target, &wasm_bindgen::JsValue::from_f64(at)).is_ok());
    if !held {
        let _ = param.cancel_scheduled_values(at);
    }
    held
}

/// Holds `param` at the value it has at audio-clock time `at` and cancels what comes after (where
/// the browser lacks `cancelAndHoldAtTime`: cancels, and sets the value it reads now at `at`).
fn hold_at(param: &AudioParam, at: f64) {
    if !cancel_and_hold(param, at) {
        let _ = param.set_value_at_time(param.value(), at);
    }
}

/// Fades `param` (a gain) out to 0 over `window` (audio-clock times), from `level` - the value it
/// has at the window's start, as the caller knows it: the de-click fade of a cut
/// ([`crate::declick`]). What is scheduled after the start is cancelled (an automation under way
/// held), and `level` is SET at the start: without an event there the browser's ramp would run
/// from the gain's last event - often when the node was made - and drop at once.
pub(crate) fn fade_out(param: &AudioParam, window: &crate::declick::FadeWindow, level: f32) {
    cancel_and_hold(param, window.start);
    let _ = param.set_value_at_time(level, window.start);
    if window.end > window.start {
        let _ = param.linear_ramp_to_value_at_time(0.0, window.end);
    } else {
        let _ = param.set_value_at_time(0.0, window.start);
    }
}

/// Fades `param` (a gain) in from 0 to `to` over `window` (audio-clock times): the de-click fade
/// of a return after a cut.
pub(crate) fn fade_in(param: &AudioParam, window: &crate::declick::FadeWindow, to: f32) {
    let _ = param.cancel_scheduled_values(window.start);
    let _ = param.set_value_at_time(0.0, window.start);
    if window.end > window.start {
        let _ = param.linear_ramp_to_value_at_time(to, window.end);
    } else {
        let _ = param.set_value_at_time(to, window.start);
    }
}

/// Moves `param` from `from` (its value at `start`, known to the caller: set there explicitly) to
/// `to` in a straight line over `seconds` from audio-clock time `start` (at once for 0).
fn ramp_between(param: &AudioParam, from: f32, to: f32, start: f64, seconds: f64) {
    cancel_and_hold(param, start);
    if seconds > 0.0 {
        let _ = param.set_value_at_time(from, start);
        let _ = param.linear_ramp_to_value_at_time(to, start + seconds);
    } else {
        let _ = param.set_value_at_time(to, start);
    }
}

/// Moves `param` to `value` in a straight line over `glide` seconds from audio-clock time `now`,
/// from wherever it is then (a glide still under way included) - a value changed every frame
/// moves smoothly instead of in steps. A glide of 0 sets it at `now`.
pub(crate) fn glide(param: &AudioParam, value: f32, now: f64, glide: f64) {
    hold_at(param, now);
    if glide > 0.0 {
        let _ = param.linear_ramp_to_value_at_time(value, now + glide);
    } else {
        let _ = param.set_value_at_time(value, now);
    }
}

/// An audio parameter the bindings do not offer as such (the listener's `positionX` and the
/// like), read by reflection; None where the browser has no such parameter.
pub(crate) fn param_property(target: &wasm_bindgen::JsValue, name: &str) -> Option<AudioParam> {
    js_sys::Reflect::get(target, &wasm_bindgen::JsValue::from_str(name)).ok().and_then(|v| v.dyn_into::<AudioParam>().ok())
}

/// Moves a panner to `p` (metres): its position parameters glide there over `seconds` from
/// audio-clock time `now` where the browser has them, else it is placed at once (`setPosition`).
pub(crate) fn glide_panner(panner: &PannerNode, p: Vec3, now: f64, seconds: f64) {
    if !IN_A_BROWSER {
        return;
    }
    let target: &wasm_bindgen::JsValue = panner.as_ref();
    if !glide_params(target, ["positionX", "positionY", "positionZ"], p, now, seconds) {
        panner.set_position(p[0], p[1], p[2]);
    }
}

/// Glides the three parameters `names` of `target` to `values`; false (nothing done) when the
/// browser lacks any of them.
pub(crate) fn glide_params(target: &wasm_bindgen::JsValue, names: [&str; 3], values: Vec3, now: f64, seconds: f64) -> bool {
    let params: Vec<AudioParam> = names.iter().filter_map(|n| param_property(target, n)).collect();
    if params.len() != 3 {
        return false;
    }
    for (param, value) in params.iter().zip(values) {
        glide(param, value as f32, now, seconds);
    }
    true
}

/// Changes `param` at audio-clock time `at` (seconds of the audio context) as `change` says,
/// from `from` (its value at that time: the caller knows it from what it scheduled before). A
/// ramp's duration is in TIMELINE seconds and runs `rate` times faster on the audio clock. Changes
/// scheduled after `at` are cancelled first, the value reached at `at` held (so a change during a
/// ramp goes on from where the ramp is, without a jump).
pub(crate) fn schedule(param: &AudioParam, change: ParamChange, from: f32, at: f64, rate: f64) -> Result<(), AudioError> {
    // Held (no snap back of a ramp in progress), and then the value at `at` set explicitly: where no
    // automation was scheduled, a hold inserts no event, and a ramp would otherwise start from the
    // moment it was asked for instead of from `at`.
    cancel_and_hold(param, at);
    match change {
        ParamChange::Set(value) => {
            param.set_value_at_time(value, at).map_err(browser_error)?;
        }
        ParamChange::Ramp { to, duration } => {
            let audio_duration = if rate > 0.0 { duration.max(0.0) / rate } else { duration.max(0.0) };
            param.set_value_at_time(from, at).map_err(browser_error)?;
            if audio_duration > 0.0 {
                param.linear_ramp_to_value_at_time(to, at + audio_duration).map_err(browser_error)?;
            } else {
                param.set_value_at_time(to, at).map_err(browser_error)?;
            }
        }
    }
    Ok(())
}

/// Carries out a [`Fade`] on `param` from audio-clock time `at` (its times taken relative to its
/// own start), the equal-power curve as a value curve of `points` points.
pub(crate) fn schedule_fade(param: &AudioParam, fade: &Fade, at: f64, rate: f64, points: usize) -> Result<(), AudioError> {
    let duration = (fade.end_time - fade.start_time).max(0.0);
    match fade.curve {
        FadeCurve::Linear => schedule(param, ParamChange::Ramp { to: fade.to, duration }, fade.from, at, rate),
        FadeCurve::EqualPower => {
            cancel_and_hold(param, at);
            let audio_duration = if rate > 0.0 { duration / rate } else { duration };
            if audio_duration <= 0.0 {
                param.set_value_at_time(fade.to, at).map_err(browser_error)?;
                return Ok(());
            }
            let mut values: Vec<f32> = fade.points(points).into_iter().map(|(_, v)| v).collect();
            // The value at `at` set (as for a ramp); a value curve may not overlap another event, so it
            // starts one moment later.
            param.set_value_at_time(fade.from, at).map_err(browser_error)?;
            let start = at + 1e-6;
            param.set_value_curve_at_time(&mut values, start, audio_duration).map_err(browser_error)?;
            Ok(())
        }
    }
}

pub(crate) fn gain(context: &AudioContext, value: f32) -> Result<GainNode, AudioError> {
    if !IN_A_BROWSER {
        return Ok(nothing());
    }
    let node = context.create_gain().map_err(browser_error)?;
    set_level(&node, value);
    Ok(node)
}

/// Sets a gain node's level at once.
#[inline(always)]
pub(crate) fn set_level(node: &GainNode, value: f32) {
    if IN_A_BROWSER {
        node.gain().set_value(value);
    }
}

/// The parameter a gain node's level is changed by.
pub(crate) fn level_param(node: &GainNode) -> AudioParam {
    if !IN_A_BROWSER {
        return nothing();
    }
    node.gain()
}

/// The parameter a panner's left-right place is changed by, and the value it has now.
pub(crate) fn pan_param(node: &StereoPannerNode) -> (AudioParam, f32) {
    if !IN_A_BROWSER {
        return (nothing(), 0.0);
    }
    let param = node.pan();
    let value = param.value();
    (param, value)
}

pub(crate) fn connect(from: &AudioNode, to: &AudioNode) -> Result<(), AudioError> {
    if !IN_A_BROWSER {
        return Ok(());
    }
    from.connect_with_audio_node(to).map(|_| ()).map_err(browser_error)
}

/// Takes a node off everything it feeds.
#[inline(always)]
pub(crate) fn disconnect(node: &AudioNode) {
    if IN_A_BROWSER {
        let _ = node.disconnect();
    }
}

fn filter_type(kind: FilterType) -> BiquadFilterType {
    match kind {
        FilterType::LowPass => BiquadFilterType::Lowpass,
        FilterType::HighPass => BiquadFilterType::Highpass,
        FilterType::BandPass => BiquadFilterType::Bandpass,
        FilterType::LowShelf => BiquadFilterType::Lowshelf,
        FilterType::HighShelf => BiquadFilterType::Highshelf,
        FilterType::Peaking => BiquadFilterType::Peaking,
        FilterType::Notch => BiquadFilterType::Notch,
        FilterType::AllPass => BiquadFilterType::Allpass,
    }
}

/// The nodes of one effect.
enum Unit {
    Filter(BiquadFilterNode),
    Echo { input: GainNode, delay: DelayNode, feedback: GainNode, wet: GainNode, dry: GainNode, output: GainNode },
    Reverb { input: GainNode, wet: GainNode, dry: GainNode, output: GainNode, _convolver: ConvolverNode },
    Compressor(DynamicsCompressorNode),
    /// Two shapers, one heard at a time (its mix gain at 1): a glided change of the amount gives
    /// the other one the new curve and cross-fades to it ([`Distortion::glide_to`]).
    Distortion(Box<Distortion>),
}

/// The nodes of a distortion, and its cross-fades.
struct Distortion {
    input: GainNode,
    shapers: [WaveShaperNode; 2],
    mixes: [GainNode; 2],
    /// The shaper heard (or faded to).
    active: usize,
    /// The audio-clock time the last cross-fade ends at (its shaper faded out is not replaced
    /// before the audio clock has passed it).
    busy_until: f64,
    /// An amount glided to while a cross-fade was still under way (taken at the next tick).
    pending: Option<f32>,
    wet: GainNode,
    dry: GainNode,
    output: GainNode,
}

impl Distortion {
    /// The amount at once: the heard shaper's curve replaced (a cross-fade under way is ended).
    fn set_now(&mut self, effect: &crate::effects::Distortion, now: f64) {
        self.pending = None;
        let mut curve = distortion_curve(effect.amount, effect.curve_points);
        self.shapers[self.active].set_curve_opt_f32_slice(Some(&mut curve));
        if now < self.busy_until {
            glide(&self.mixes[self.active].gain(), 1.0, now, 0.0);
            glide(&self.mixes[1 - self.active].gain(), 0.0, now, 0.0);
            self.busy_until = now;
        }
    }

    /// Glides to `amount` over `seconds` from audio-clock time `now` (the first moment that can be
    /// scheduled), the audio clock reading `clock`: the shaper not heard gets the new curve and is
    /// cross-faded in. While a cross-fade is still under way - until the AUDIO CLOCK has passed its
    /// end, not merely the time scheduled from, which runs the schedule lead ahead of it - the
    /// amount waits (the latest one asked for is taken, at the next tick): a curve is never replaced
    /// while it is heard (its replacement takes effect at once, so a curve replaced during the fade
    /// out of its shaper steps).
    fn glide_to(&mut self, effect: &crate::effects::Distortion, now: f64, seconds: f64, clock: f64) {
        if clock < self.busy_until {
            self.pending = Some(effect.amount);
            return;
        }
        self.pending = None;
        let next = 1 - self.active;
        let mut curve = distortion_curve(effect.amount, effect.curve_points);
        self.shapers[next].set_curve_opt_f32_slice(Some(&mut curve));
        // The two mixes are at 0 and 1 (no cross-fade is under way): set there explicitly at the
        // start, so that each ramp runs from `now` (see crate::declick: a ramp runs from the
        // parameter's previous event).
        ramp_between(&self.mixes[next].gain(), 0.0, 1.0, now, seconds);
        ramp_between(&self.mixes[self.active].gain(), 1.0, 0.0, now, seconds);
        self.active = next;
        self.busy_until = now + seconds.max(0.0);
    }
}

impl Unit {
    fn input(&self) -> &AudioNode {
        match self {
            Unit::Filter(node) => node,
            Unit::Compressor(node) => node,
            Unit::Echo { input, .. } | Unit::Reverb { input, .. } => input,
            Unit::Distortion(d) => &d.input,
        }
    }

    fn output(&self) -> &AudioNode {
        match self {
            Unit::Filter(node) => node,
            Unit::Compressor(node) => node,
            Unit::Echo { output, .. } | Unit::Reverb { output, .. } => output,
            Unit::Distortion(d) => &d.output,
        }
    }

    fn param(&self, param: EffectParam) -> Option<AudioParam> {
        use EffectParam as P;
        Some(match (self, param) {
            (Unit::Filter(f), P::Frequency) => f.frequency(),
            (Unit::Filter(f), P::Q) => f.q(),
            (Unit::Filter(f), P::Gain) => f.gain(),
            (Unit::Echo { delay, .. }, P::Delay) => delay.delay_time(),
            (Unit::Echo { feedback, .. }, P::Feedback) => feedback.gain(),
            (Unit::Echo { wet, .. } | Unit::Reverb { wet, .. }, P::Wet) => wet.gain(),
            (Unit::Echo { dry, .. } | Unit::Reverb { dry, .. }, P::Dry) => dry.gain(),
            (Unit::Distortion(d), P::Wet) => d.wet.gain(),
            (Unit::Distortion(d), P::Dry) => d.dry.gain(),
            (Unit::Compressor(c), P::Threshold) => c.threshold(),
            (Unit::Compressor(c), P::Knee) => c.knee(),
            (Unit::Compressor(c), P::Ratio) => c.ratio(),
            (Unit::Compressor(c), P::Attack) => c.attack(),
            (Unit::Compressor(c), P::Release) => c.release(),
            _ => return None,
        })
    }

    fn disconnect(&self) {
        let nodes: Vec<&AudioNode> = match self {
            Unit::Filter(n) => vec![n],
            Unit::Compressor(n) => vec![n],
            Unit::Echo { input, delay, feedback, wet, dry, output } => vec![input, delay, feedback, wet, dry, output],
            Unit::Reverb { input, wet, dry, output, _convolver } => vec![input, wet, dry, output, _convolver],
            Unit::Distortion(d) => vec![&d.input, &d.shapers[0], &d.shapers[1], &d.mixes[0], &d.mixes[1], &d.wet, &d.dry, &d.output],
        };
        for node in nodes {
            let _ = node.disconnect();
        }
    }
}

fn wet_dry(context: &AudioContext, middle: &AudioNode, wet_level: f32, dry_level: f32) -> Result<(GainNode, GainNode, GainNode, GainNode), AudioError> {
    let input = gain(context, 1.0)?;
    let wet = gain(context, wet_level)?;
    let dry = gain(context, dry_level)?;
    let output = gain(context, 1.0)?;
    connect(&input, &dry)?;
    connect(&dry, &output)?;
    connect(&input, middle)?;
    connect(&wet, &output)?;
    Ok((input, wet, dry, output))
}

/// An audio buffer from planar samples.
pub(crate) fn buffer_from(context: &AudioContext, sample_rate: u32, channels: &[Vec<f32>]) -> Result<AudioBuffer, AudioError> {
    let frames = channels.first().map_or(0, Vec::len);
    if channels.is_empty() || frames == 0 {
        return Err(AudioError::Empty);
    }
    if !IN_A_BROWSER {
        return Ok(nothing());
    }
    let buffer = context.create_buffer(channels.len() as u32, frames as u32, sample_rate as f32).map_err(browser_error)?;
    for (index, channel) in channels.iter().enumerate() {
        buffer.copy_to_channel(channel, index as i32).map_err(browser_error)?;
    }
    Ok(buffer)
}

/// An ordered chain of the browser's built-in effects between an input and an output node.
pub(crate) struct EffectChain {
    input: GainNode,
    output: GainNode,
    units: Vec<(Unit, Effect)>,
}

impl EffectChain {
    /// Builds the chain for `effects` (in order; an empty list passes the sound through).
    /// `sound_buffer` finds a loaded sound's buffer for a reverb's impulse response.
    pub(crate) fn build(context: &AudioContext, effects: &[Effect], sound_buffer: &dyn Fn(&str) -> Option<AudioBuffer>) -> Result<EffectChain, AudioError> {
        let input = gain(context, 1.0)?;
        let output = gain(context, 1.0)?;
        if !IN_A_BROWSER {
            // No nodes for the effects, but a sound a reverb names must be there, as in a browser.
            for effect in effects {
                match effect {
                    Effect::Reverb(Reverb { impulse: ImpulseResponse::Sound(name), .. }) if sound_buffer(name).is_none() => return Err(AudioError::UnknownSound(name.clone())),
                    _ => {}
                }
            }
            return Ok(EffectChain { input, output, units: Vec::new() });
        }
        let mut units = Vec::new();
        for effect in effects {
            let effect = checked(effect);
            let unit = match &effect {
                Effect::Filter(f) => {
                    let node = context.create_biquad_filter().map_err(browser_error)?;
                    node.set_type(filter_type(f.kind));
                    node.frequency().set_value(f.frequency);
                    node.q().set_value(f.q);
                    node.gain().set_value(f.gain_db);
                    Unit::Filter(node)
                }
                Effect::Echo(e) => {
                    let delay = context.create_delay_with_max_delay_time(e.max_delay).map_err(browser_error)?;
                    delay.delay_time().set_value(e.delay as f32);
                    let feedback = gain(context, e.feedback)?;
                    let (input, wet, dry, output) = wet_dry(context, &delay, e.wet, e.dry)?;
                    connect(&delay, &wet)?;
                    connect(&delay, &feedback)?;
                    connect(&feedback, &delay)?;
                    Unit::Echo { input, delay, feedback, wet, dry, output }
                }
                Effect::Reverb(r) => {
                    let convolver = context.create_convolver().map_err(browser_error)?;
                    convolver.set_normalize(r.normalize);
                    let impulse = match &r.impulse {
                        ImpulseResponse::Samples { sample_rate, channels } => buffer_from(context, *sample_rate, channels)?,
                        ImpulseResponse::Sound(name) => sound_buffer(name).ok_or_else(|| AudioError::UnknownSound(name.clone()))?,
                    };
                    convolver.set_buffer(Some(&impulse));
                    let (input, wet, dry, output) = wet_dry(context, &convolver, r.wet, r.dry)?;
                    connect(&convolver, &wet)?;
                    Unit::Reverb { input, wet, dry, output, _convolver: convolver }
                }
                Effect::Compressor(c) => {
                    let node = context.create_dynamics_compressor().map_err(browser_error)?;
                    node.threshold().set_value(c.threshold_db);
                    node.knee().set_value(c.knee_db);
                    node.ratio().set_value(c.ratio);
                    node.attack().set_value(c.attack);
                    node.release().set_value(c.release);
                    Unit::Compressor(node)
                }
                Effect::Distortion(d) => {
                    let shaper = || -> Result<WaveShaperNode, AudioError> {
                        let shaper = context.create_wave_shaper().map_err(browser_error)?;
                        let mut curve = distortion_curve(d.amount, d.curve_points);
                        shaper.set_curve_opt_f32_slice(Some(&mut curve));
                        shaper.set_oversample(match d.oversample {
                            Oversample::None => OverSampleType::None,
                            Oversample::Twice => OverSampleType::N2x,
                            Oversample::FourTimes => OverSampleType::N4x,
                        });
                        Ok(shaper)
                    };
                    let shapers = [shaper()?, shaper()?];
                    let mixes = [gain(context, 1.0)?, gain(context, 0.0)?];
                    let (input, wet, dry, output) = wet_dry(context, &shapers[0], d.wet, d.dry)?;
                    connect(&input, &shapers[1])?;
                    for (shaper, mix) in shapers.iter().zip(&mixes) {
                        connect(shaper, mix)?;
                        connect(mix, &wet)?;
                    }
                    Unit::Distortion(Box::new(Distortion { input, shapers, mixes, active: 0, busy_until: f64::NEG_INFINITY, pending: None, wet, dry, output }))
                }
            };
            units.push((unit, effect));
        }
        let mut previous: &AudioNode = &input;
        for (unit, _) in &units {
            connect(previous, unit.input())?;
            previous = unit.output();
        }
        connect(previous, &output)?;
        Ok(EffectChain { input, output, units })
    }

    /// Where the sound goes in.
    pub(crate) fn input(&self) -> &AudioNode {
        &self.input
    }

    /// Where it comes out.
    pub(crate) fn output(&self) -> &AudioNode {
        &self.output
    }

    /// Prepares a change of parameter `param` of effect `index`: the browser's parameter, the change
    /// within the parameter's range, and the value it changes from. The new value is kept as the
    /// effect's own (the caller schedules the change).
    pub(crate) fn prepare_param(&mut self, index: usize, param: EffectParam, change: ParamChange) -> Result<(AudioParam, ParamChange, f32), AudioError> {
        let Some((unit, effect)) = self.units.get_mut(index) else {
            return Err(AudioError::UnknownName(format!("effect {index}")));
        };
        if !param.applies_to(effect) {
            return Err(AudioError::InvalidValue(format!("{param:?} is not a parameter of effect {index}")));
        }
        let max_delay = match effect {
            Effect::Echo(e) => e.max_delay,
            _ => 0.0,
        };
        let Some(audio_param) = unit.param(param) else {
            return Err(AudioError::InvalidValue(format!("{param:?} is not a parameter of effect {index}")));
        };
        let change = match change {
            ParamChange::Set(v) => ParamChange::Set(param.clamp(v, max_delay)),
            ParamChange::Ramp { to, duration } => ParamChange::Ramp { to: param.clamp(to, max_delay), duration },
        };
        let from = current_value(effect, param);
        let target = match change {
            ParamChange::Set(v) => v,
            ParamChange::Ramp { to, .. } => to,
        };
        store_value(effect, param, target);
        Ok((audio_param, change, from))
    }

    /// Changes a distortion's amount at once (the browser cannot schedule a new curve);
    /// `now` is the audio clock (a cross-fade under way is ended).
    pub(crate) fn set_distortion_amount(&mut self, index: usize, amount: f32, now: f64) -> Result<(), AudioError> {
        match self.units.get_mut(index) {
            Some((Unit::Distortion(nodes), Effect::Distortion(d))) => {
                d.amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
                nodes.set_now(d, now);
                Ok(())
            }
            Some(_) => Err(AudioError::InvalidValue(format!("effect {index} is not a distortion"))),
            None => Err(AudioError::UnknownName(format!("effect {index}"))),
        }
    }

    /// A change of [`EffectParam::Amount`] (a distortion's amount, which no browser parameter
    /// carries) asked for "at a time": carried out at once. None for any other parameter (the
    /// caller schedules it).
    pub(crate) fn amount_change(&mut self, index: usize, param: EffectParam, change: ParamChange, now: f64) -> Option<Result<(), AudioError>> {
        if !IN_A_BROWSER {
            return Some(Ok(()));
        }
        if param != EffectParam::Amount {
            return None;
        }
        let to = match change {
            ParamChange::Set(v) => v,
            ParamChange::Ramp { to, .. } => to,
        };
        Some(self.set_distortion_amount(index, to, now))
    }

    /// GLIDES parameter `param` of effect `index` to `to` over `seconds` from audio-clock time
    /// `now`, from wherever it is (a browser parameter in a straight line; a distortion's amount
    /// as a cross-fade between the old and the new curve); the audio clock reads `clock`. Returns
    /// the browser parameter glided (None for the amount), whose changes kept in timeline terms
    /// the caller drops.
    pub(crate) fn glide_param(&mut self, index: usize, param: EffectParam, to: f32, now: f64, seconds: f64, clock: f64) -> Result<Option<AudioParam>, AudioError> {
        if !IN_A_BROWSER {
            return Ok(None);
        }
        let Some((unit, effect)) = self.units.get_mut(index) else {
            return Err(AudioError::UnknownName(format!("effect {index}")));
        };
        if !param.applies_to(effect) {
            return Err(AudioError::InvalidValue(format!("{param:?} is not a parameter of effect {index}")));
        }
        let max_delay = match effect {
            Effect::Echo(e) => e.max_delay,
            _ => 0.0,
        };
        let to = param.clamp(to, max_delay);
        if param == EffectParam::Amount {
            if let (Unit::Distortion(nodes), Effect::Distortion(d)) = (unit, effect) {
                d.amount = to;
                nodes.glide_to(d, now, seconds, clock);
            }
            return Ok(None);
        }
        let Some(audio_param) = unit.param(param) else {
            return Err(AudioError::InvalidValue(format!("{param:?} is not a parameter of effect {index}")));
        };
        store_value(effect, param, to);
        glide(&audio_param, to, now, seconds);
        Ok(Some(audio_param))
    }

    /// Takes over a distortion amount that waited for a cross-fade to end (call it every frame;
    /// `clock`: the audio clock now).
    pub(crate) fn tick(&mut self, now: f64, seconds: f64, clock: f64) {
        for (unit, effect) in &mut self.units {
            if let (Unit::Distortion(nodes), Effect::Distortion(d)) = (unit, effect) {
                if let Some(amount) = nodes.pending {
                    if clock >= nodes.busy_until {
                        d.amount = amount;
                        nodes.glide_to(d, now, seconds, clock);
                    }
                }
            }
        }
    }

    /// Disconnects every node.
    pub(crate) fn disconnect(&self) {
        disconnect(&self.input);
        for (unit, _) in &self.units {
            unit.disconnect();
        }
        disconnect(&self.output);
    }
}

fn current_value(effect: &Effect, param: EffectParam) -> f32 {
    use EffectParam as P;
    match (effect, param) {
        (Effect::Filter(f), P::Frequency) => f.frequency,
        (Effect::Filter(f), P::Q) => f.q,
        (Effect::Filter(f), P::Gain) => f.gain_db,
        (Effect::Echo(e), P::Delay) => e.delay as f32,
        (Effect::Echo(e), P::Feedback) => e.feedback,
        (Effect::Echo(e), P::Wet) => e.wet,
        (Effect::Echo(e), P::Dry) => e.dry,
        (Effect::Reverb(r), P::Wet) => r.wet,
        (Effect::Reverb(r), P::Dry) => r.dry,
        (Effect::Distortion(d), P::Wet) => d.wet,
        (Effect::Distortion(d), P::Dry) => d.dry,
        (Effect::Distortion(d), P::Amount) => d.amount,
        (Effect::Compressor(c), P::Threshold) => c.threshold_db,
        (Effect::Compressor(c), P::Knee) => c.knee_db,
        (Effect::Compressor(c), P::Ratio) => c.ratio,
        (Effect::Compressor(c), P::Attack) => c.attack,
        (Effect::Compressor(c), P::Release) => c.release,
        _ => 0.0,
    }
}

fn store_value(effect: &mut Effect, param: EffectParam, value: f32) {
    use EffectParam as P;
    match (effect, param) {
        (Effect::Filter(f), P::Frequency) => f.frequency = value,
        (Effect::Filter(f), P::Q) => f.q = value,
        (Effect::Filter(f), P::Gain) => f.gain_db = value,
        (Effect::Echo(e), P::Delay) => e.delay = value as f64,
        (Effect::Echo(e), P::Feedback) => e.feedback = value,
        (Effect::Echo(e), P::Wet) => e.wet = value,
        (Effect::Echo(e), P::Dry) => e.dry = value,
        (Effect::Reverb(r), P::Wet) => r.wet = value,
        (Effect::Reverb(r), P::Dry) => r.dry = value,
        (Effect::Distortion(d), P::Wet) => d.wet = value,
        (Effect::Distortion(d), P::Dry) => d.dry = value,
        (Effect::Distortion(d), P::Amount) => d.amount = value,
        (Effect::Compressor(c), P::Threshold) => c.threshold_db = value,
        (Effect::Compressor(c), P::Knee) => c.knee_db = value,
        (Effect::Compressor(c), P::Ratio) => c.ratio = value,
        (Effect::Compressor(c), P::Attack) => c.attack = value,
        (Effect::Compressor(c), P::Release) => c.release = value,
        _ => {}
    }
}

/// How a sound is placed: left-right, or in space.
pub(crate) enum Placement {
    Stereo(StereoPannerNode),
    Spatial(PannerNode),
}

impl Placement {
    pub(crate) fn node(&self) -> &AudioNode {
        match self {
            Placement::Stereo(n) => n,
            Placement::Spatial(n) => n,
        }
    }

    pub(crate) fn disconnect(&self) {
        disconnect(self.node());
    }
}

pub(crate) fn stereo(context: &AudioContext, pan: f32) -> Result<Placement, AudioError> {
    if !IN_A_BROWSER {
        return Ok(Placement::Stereo(nothing()));
    }
    let node = context.create_stereo_panner().map_err(browser_error)?;
    node.pan().set_value(crate::mixing::clamp_pan(pan));
    Ok(Placement::Stereo(node))
}

pub(crate) fn spatial(context: &AudioContext, options: &SpatialOptions, position: Vec3) -> Result<Placement, AudioError> {
    if !IN_A_BROWSER {
        return Ok(Placement::Spatial(nothing()));
    }
    let o = options.checked();
    let node = context.create_panner().map_err(browser_error)?;
    node.set_panning_model(match o.quality {
        PanningQuality::EqualPower => PanningModelType::Equalpower,
        PanningQuality::HeadModelled => PanningModelType::Hrtf,
    });
    node.set_distance_model(match o.distance_model {
        DistanceModel::Linear => DistanceModelType::Linear,
        DistanceModel::Inverse => DistanceModelType::Inverse,
        DistanceModel::Exponential => DistanceModelType::Exponential,
    });
    node.set_ref_distance(o.ref_distance);
    node.set_max_distance(o.max_distance);
    node.set_rolloff_factor(o.rolloff);
    node.set_cone_inner_angle(o.cone_inner_angle);
    node.set_cone_outer_angle(o.cone_outer_angle);
    node.set_cone_outer_gain(o.cone_outer_gain);
    let p = crate::spatial::checked_position(position);
    node.set_position(p[0], p[1], p[2]);
    Ok(Placement::Spatial(node))
}
