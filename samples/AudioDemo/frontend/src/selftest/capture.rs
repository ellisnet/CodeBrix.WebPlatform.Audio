//! What the self-test hears: a recorder on the engine's output (the browser's script processor node, fed through
//! `AudioEngine::connect_output`), whose blocks carry the audio-context sample they belong to, and the measurements
//! made on what it recorded (onsets, continuity of a steady tone, levels, frequency).
//!
//! WHERE EACH BLOCK BELONGS comes from a PILOT recorded beside the sound: a third channel into the script processor
//! carries a sawtooth started at an exact audio-context sample (sample `n` of it is `(n mod PILOT_PERIOD) /
//! PILOT_PERIOD`, exact in 32-bit floats), so every recorded sample says which context sample it is - modulo the
//! pilot's period. The block's playback time (`AudioProcessingEvent.playbackTime`) only picks the period: the browser
//! computes it when the page handles the event, from the context's sample counter AT THAT MOMENT (Chrome), so it lies
//! a render quantum (128 samples) or more off whenever the page handles a block a little late - which it does now and
//! then, for stretches of time. Blocks whose pilot does not run through them in order (a buffer the browser reused
//! before the page read it) are left out and counted; so are blocks the page never got, and blocks it got twice.
//!
//! The reference click the recorder starts itself at an exact context sample, straight into its input (not through the
//! engine), checks the pilot once: it must be heard at the very sample the pilot says.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use codebrix_audio::browser::AudioEngine;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{AudioBufferSourceNode, AudioContext, AudioNode, AudioProcessingEvent, ChannelCountMode, ChannelMergerNode, ChannelSplitterNode, GainNode, ScriptProcessorNode};

use crate::web;

/// The level above which a tick of the click tracks (clicks-48k.ogg, clicks-2s-48k.ogg) counts as begun. A tick is a
/// 1 kHz tone of 30 ms whose first sample (0) is the tick's own sample: decoded, its first sample above this level is 2
/// samples later, for every tick of both files; the Ogg/Vorbis encoder's pre-echo before it stays below 0.06.
pub const CLICK_THRESHOLD: f32 = 0.15;

/// The recorder's block length, in samples.
const BLOCK: u32 = 4096;

/// The pilot's period, in samples (1.4 s at 48 kHz: far more than the playback time is ever off by).
const PILOT_PERIOD: i64 = 1 << 16;

/// One recorded block: the audio-context sample number of its first sample and the two channels.
#[derive(Clone, Debug)]
pub struct Block {
    /// The audio-context sample number (the context's time times its rate) of the block's first sample.
    pub first: i64,
    /// Left.
    pub left: Vec<f32>,
    /// Right.
    pub right: Vec<f32>,
}

type BlockSink = Box<dyn FnMut(&Block)>;

/// The context sample (modulo [`PILOT_PERIOD`]) of the first sample of a block, read from its pilot channel; None when
/// the pilot does not run through the block one sample at a time (a block not of one piece, or before the pilot
/// began). At most two samples may disagree (the pilot's wrap, where a start between two samples interpolates).
fn pilot_phase(pilot: &[f32]) -> Option<i64> {
    let phase = |j: usize| ((pilot[j] as f64 * PILOT_PERIOD as f64).round() as i64 - j as i64).rem_euclid(PILOT_PERIOD);
    let candidates = [phase(0), phase(1), phase(2)];
    let phase0 = if candidates[0] == candidates[1] || candidates[0] == candidates[2] { candidates[0] } else { candidates[1] };
    let disagree = (0..pilot.len()).filter(|j| phase(*j) != phase0).count();
    (disagree <= 2).then_some(phase0)
}

struct State {
    /// The pilot's start sample (None until it is started).
    pilot_start: Option<i64>,
    /// The playback time (in samples) minus the block's first sample, as the reference click found it (None until
    /// measured): what picks the pilot's period for a block.
    latency: Option<i64>,
    /// The blocks kept (when keeping).
    blocks: Vec<Block>,
    keep: bool,
    /// Called with every block once the latency is known (a measurement that runs while recording).
    sink: Option<BlockSink>,
    /// The first sample after the last block taken, to see blocks the page missed or got twice.
    next_first: Option<i64>,
    /// Blocks the page did not receive (gaps in the recording).
    missed: u64,
    /// Blocks received twice, or out of order (left out).
    repeated: u64,
    /// Blocks whose pilot did not run through them in order (left out).
    broken: u64,
    /// How far each block's playback time put it from where its pilot does, in samples: how many blocks were so far
    /// off (a block that is where the playback time says is counted under 0).
    playback_error: BTreeMap<i64, u64>,
    /// While measuring the latency: the sample number the reference click was started at.
    reference: Option<i64>,
    /// The pilot's sample of the reference click, against the sample it was started at (Some(0) when they agree).
    reference_check: Option<i64>,
}

/// The recorder.
pub struct Recorder {
    context: AudioContext,
    rate: f64,
    node: ScriptProcessorNode,
    intake: GainNode,
    splitter: ChannelSplitterNode,
    merger: ChannelMergerNode,
    pilot: AudioBufferSourceNode,
    silent: GainNode,
    engine: AudioEngine,
    state: Rc<RefCell<State>>,
    _closure: Closure<dyn FnMut(AudioProcessingEvent)>,
}

impl Recorder {
    /// Makes the recorder, connects the engine's output to it, starts its pilot and measures its latency (a reference
    /// click a quarter of a second ahead). Err when the browser refuses a node or the reference click is never
    /// recorded.
    pub async fn start(engine: &AudioEngine) -> Result<Recorder, String> {
        let context = engine.audio_context();
        let rate = context.sample_rate() as f64;
        let e = |e: wasm_bindgen::JsValue| format!("{e:?}");
        // The sound (two channels; a mono sound such as the reference click is spread to both) and the pilot, into one
        // three-channel input: intake -> splitter -> merger inputs 0 and 1; pilot -> merger input 2.
        let node = context.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BLOCK, 3, 1).map_err(e)?;
        let intake = context.create_gain().map_err(e)?;
        intake.set_channel_count(2);
        intake.set_channel_count_mode(ChannelCountMode::Explicit);
        let splitter = context.create_channel_splitter_with_number_of_outputs(2).map_err(e)?;
        let merger = context.create_channel_merger_with_number_of_inputs(3).map_err(e)?;
        intake.connect_with_audio_node(&splitter).map_err(e)?;
        splitter.connect_with_audio_node_and_output_and_input(&merger, 0, 0).map_err(e)?;
        splitter.connect_with_audio_node_and_output_and_input(&merger, 1, 1).map_err(e)?;
        merger.connect_with_audio_node(&node).map_err(e)?;
        // The processor runs only while its output is pulled: into the destination through a gain of 0.
        let silent = context.create_gain().map_err(e)?;
        silent.gain().set_value(0.0);
        node.connect_with_audio_node(&silent).map_err(e)?;
        silent.connect_with_audio_node(&context.destination()).map_err(e)?;
        // The pilot: one period of the sawtooth, looped, from an exact sample a moment ahead.
        let saw: Vec<f32> = (0..PILOT_PERIOD).map(|n| (n as f64 / PILOT_PERIOD as f64) as f32).collect();
        let buffer = context.create_buffer(1, PILOT_PERIOD as u32, rate as f32).map_err(e)?;
        buffer.copy_to_channel(&saw, 0).map_err(e)?;
        let pilot = context.create_buffer_source().map_err(e)?;
        pilot.set_buffer(Some(&buffer));
        pilot.set_loop(true);
        pilot.connect_with_audio_node_and_output_and_input(&merger, 0, 2).map_err(e)?;
        let pilot_start = ((context.current_time() + 0.05) * rate).ceil() as i64;
        pilot.start_with_when(pilot_start as f64 / rate).map_err(e)?;
        let state = Rc::new(RefCell::new(State {
            pilot_start: Some(pilot_start),
            latency: None,
            blocks: Vec::new(),
            keep: false,
            sink: None,
            next_first: None,
            missed: 0,
            repeated: 0,
            broken: 0,
            playback_error: BTreeMap::new(),
            reference: None,
            reference_check: None,
        }));
        let shared = state.clone();
        let closure = Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |event: AudioProcessingEvent| {
            let Ok(input) = event.input_buffer() else {
                return;
            };
            let playback = (event.playback_time() * rate).round() as i64;
            let left = input.get_channel_data(0).unwrap_or_default();
            let right = input.get_channel_data(1).unwrap_or_default();
            let pilot = input.get_channel_data(2).unwrap_or_default();
            let mut s = shared.borrow_mut();
            let (Some(start), Some(phase)) = (s.pilot_start, (pilot.len() == left.len() && !pilot.is_empty()).then(|| pilot_phase(&pilot)).flatten()) else {
                if s.latency.is_some() {
                    s.broken += 1;
                }
                return;
            };
            let Some(latency) = s.latency else {
                // Before the latency is known: the block holding the reference click (started at an exact sample)
                // says where blocks are against their playback time, and checks the pilot.
                if let Some(reference) = s.reference {
                    if let Some(index) = left.iter().position(|v| *v > 0.5) {
                        let first = reference - index as i64;
                        s.latency = Some(playback - first);
                        s.reference_check = Some((start + phase - first).rem_euclid(PILOT_PERIOD));
                        s.next_first = Some(first + left.len() as i64);
                    }
                }
                return;
            };
            // The context sample of the block's first sample: the one of the pilot's phase nearest to where the
            // playback time puts it.
            let estimate = playback - latency;
            let off = (start + phase - estimate).rem_euclid(PILOT_PERIOD);
            let off = if off >= PILOT_PERIOD / 2 { off - PILOT_PERIOD } else { off };
            let first = estimate + off;
            *s.playback_error.entry(-off).or_insert(0) += 1;
            if let Some(next) = s.next_first {
                if first < next {
                    s.repeated += 1;
                    return;
                }
                if first > next {
                    s.missed += ((first - next) as f64 / BLOCK as f64).round().max(1.0) as u64;
                }
            }
            s.next_first = Some(first + left.len() as i64);
            let block = Block { first, left, right };
            if let Some(sink) = s.sink.as_mut() {
                sink(&block);
            }
            if s.keep {
                s.blocks.push(block);
            }
        });
        node.set_onaudioprocess(Some(closure.as_ref().unchecked_ref()));
        engine.connect_output(intake.as_ref()).map_err(|e| e.to_string())?;
        let recorder = Recorder { context, rate, node, intake, splitter, merger, pilot, silent, engine: engine.clone(), state, _closure: closure };
        recorder.measure_latency().await?;
        Ok(recorder)
    }

    async fn measure_latency(&self) -> Result<(), String> {
        let at = ((self.context.current_time() + 0.25) * self.rate).ceil() as i64;
        let buffer = self.context.create_buffer(1, 1, self.rate as f32).map_err(|e| format!("{e:?}"))?;
        buffer.copy_to_channel(&[1.0], 0).map_err(|e| format!("{e:?}"))?;
        let click = self.context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
        click.set_buffer(Some(&buffer));
        click.connect_with_audio_node(&self.intake).map_err(|e| format!("{e:?}"))?;
        self.state.borrow_mut().reference = Some(at);
        click.start_with_when(at as f64 / self.rate).map_err(|e| format!("{e:?}"))?;
        for _ in 0..60 {
            web::sleep_ms(50.0).await;
            if self.state.borrow().latency.is_some() {
                let _ = click.disconnect();
                return match self.reference_check() {
                    Some(0) => Ok(()),
                    other => Err(format!("the pilot put the reference click {other:?} samples (modulo {PILOT_PERIOD}) from the sample it was started at")),
                };
            }
        }
        Err("the recorder never heard its reference click (is the audio running?)".to_string())
    }

    /// The recorder's latency, in samples (a block's playback time minus its first sample, as the reference click
    /// found it).
    pub fn latency(&self) -> i64 {
        self.state.borrow().latency.unwrap_or(0)
    }

    /// The pilot's sample of the reference click against the sample it was started at (Some(0): they agree).
    pub fn reference_check(&self) -> Option<i64> {
        self.state.borrow().reference_check
    }

    /// The audio context's sample rate.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// The audio context.
    pub fn context(&self) -> &AudioContext {
        &self.context
    }

    /// The node reference sounds of the self-test go into (straight into the recording, not through the engine).
    pub fn input(&self) -> &AudioNode {
        self.intake.as_ref()
    }

    /// What the recorder left out and how its blocks' playback times lay against their pilot, as text for a report.
    pub fn summary(&self) -> String {
        let s = self.state.borrow();
        let errors: Vec<String> = s.playback_error.iter().map(|(off, n)| format!("{off:+}: {n}")).collect();
        format!(
            "{} blocks missed, {} received twice (left out), {} not of one piece (left out); each block's playback time against where its pilot puts it, samples: blocks {{{}}}",
            s.missed,
            s.repeated,
            s.broken,
            errors.join(", ")
        )
    }

    /// Records for `seconds` (wall time) and gives the blocks.
    pub async fn record(&self, seconds: f64) -> Vec<Block> {
        {
            let mut s = self.state.borrow_mut();
            s.blocks.clear();
            s.keep = true;
        }
        web::sleep_ms(seconds * 1000.0).await;
        let mut s = self.state.borrow_mut();
        s.keep = false;
        std::mem::take(&mut s.blocks)
    }

    /// Starts keeping what is recorded (for something done while it records); [`take`](Self::take) gives it.
    pub fn begin(&self) {
        let mut s = self.state.borrow_mut();
        s.blocks.clear();
        s.keep = true;
    }

    /// Stops keeping and gives what was recorded since [`begin`](Self::begin).
    pub fn take(&self) -> Vec<Block> {
        let mut s = self.state.borrow_mut();
        s.keep = false;
        std::mem::take(&mut s.blocks)
    }

    /// Hands every block to `sink` from now on (a measurement over a long time, nothing kept); None stops it.
    pub fn set_sink(&self, sink: Option<BlockSink>) {
        self.state.borrow_mut().sink = sink;
    }

    /// The audio-context sample number of a timeline time (where the engine starts its sound for it).
    pub fn sample_of(&self, timeline_time: f64) -> Option<i64> {
        self.engine.context_time_for(timeline_time).map(|t| (t * self.rate).round() as i64)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.engine.disconnect_output(self.intake.as_ref());
        self.node.set_onaudioprocess(None);
        let source: &web_sys::AudioScheduledSourceNode = &self.pilot;
        let _ = source.stop();
        let _ = self.pilot.disconnect();
        let _ = self.intake.disconnect();
        let _ = self.splitter.disconnect();
        let _ = self.merger.disconnect();
        let _ = self.node.disconnect();
        let _ = self.silent.disconnect();
    }
}

/// The blocks joined into one run of samples (left channel), with the sample number of its first sample; samples of
/// blocks the page missed are left out (the run then has a hole, which `contiguous` reports).
pub struct Run {
    /// The sample number of `samples[0]`.
    pub first: i64,
    /// Left channel.
    pub left: Vec<f32>,
    /// Right channel.
    pub right: Vec<f32>,
    /// False when blocks were missed inside the run.
    pub contiguous: bool,
}

/// Joins recorded blocks.
pub fn join(blocks: &[Block]) -> Run {
    let first = blocks.first().map_or(0, |b| b.first);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut contiguous = true;
    let mut expected = first;
    for block in blocks {
        if block.first != expected {
            contiguous = false;
        }
        left.extend_from_slice(&block.left);
        right.extend_from_slice(&block.right);
        expected = block.first + block.left.len() as i64;
    }
    Run { first, left, right, contiguous }
}

impl Run {
    /// The samples from sample number `from` to `to` (left channel; clipped to the run).
    pub fn span(&self, from: i64, to: i64) -> &[f32] {
        let a = (from - self.first).clamp(0, self.left.len() as i64) as usize;
        let b = (to - self.first).clamp(0, self.left.len() as i64) as usize;
        &self.left[a..b.max(a)]
    }

}

/// Quiet samples that must have been recorded before the FIRST onset of a recording (see [`onsets`]): more than any
/// stretch below the threshold inside a sounding tick or tone (a 1 kHz tick crosses zero every 24 samples), fewer than
/// lie between a recording's start and a click just after it.
pub const RECORDED_QUIET: usize = 100;

/// The sample numbers at which the signal rises above `threshold` (in absolute value) after at least `quiet` samples
/// below it: the onsets of clicks. Before the first onset the quiet must have been RECORDED - at least
/// [`RECORDED_QUIET`] samples of it (or `quiet`, when that is fewer): a recording that begins INSIDE a click (it starts
/// at any moment) holds no onset of it, its first sample above the threshold is wherever the recording began
/// (measured: a first click "342 samples late", the rest exact); one that begins just before a click holds that
/// click's onset.
pub fn onsets(samples: &[f32], first: i64, threshold: f32, quiet: usize) -> Vec<i64> {
    let mut found = Vec::new();
    let mut below = 0;
    let mut heard = false;
    for (k, v) in samples.iter().enumerate() {
        if v.abs() > threshold {
            if below >= if heard { quiet } else { quiet.min(RECORDED_QUIET) } {
                found.push(first + k as i64);
            }
            heard = true;
            below = 0;
        } else {
            below += 1;
        }
    }
    found
}

/// The continuity of a steady sine of `frequency` Hz at `rate`: the largest and the median of
/// |x[n+1] + x[n-1] - 2 cos(w) x[n]| over the samples (zero for a perfect sine whatever its level and phase; a gap,
/// a step or a click at a join makes it large), and the sine's peak level.
pub fn sine_residual(samples: &[f32], frequency: f64, rate: f64) -> (f64, f64, f64) {
    if samples.len() < 3 {
        return (0.0, 0.0, 0.0);
    }
    let c = 2.0 * (std::f64::consts::TAU * frequency / rate).cos();
    let mut residuals: Vec<f64> = samples.windows(3).map(|w| (w[2] as f64 + w[0] as f64 - c * w[1] as f64).abs()).collect();
    let peak = samples.iter().fold(0.0f64, |m, v| m.max(v.abs() as f64));
    let largest = residuals.iter().cloned().fold(0.0, f64::max);
    let middle = residuals.len() / 2;
    residuals.select_nth_unstable_by(middle, |a, b| a.total_cmp(b));
    (largest, residuals[middle], peak)
}

/// The continuity of a steady sine judged block by block (see [`sine_residual`]): what the recorder guarantees is
/// each block's own samples; between blocks the page may have missed one, or (in a context the browser resamples
/// to the device's rate) been handed blocks whose times do not join. The largest residual of all blocks, the median
/// of the first, the peak, and the number of blocks. A seam at a join of the engine's pieces lies inside a block
/// for most joins (pieces of 0.1 s, blocks of 4096 samples).
pub fn sine_residual_parts(blocks: &[Block], frequency: f64, rate: f64) -> (f64, f64, f64, usize) {
    let mut largest = 0.0f64;
    let mut median = 0.0;
    let mut peak = 0.0f64;
    for (k, block) in blocks.iter().enumerate() {
        let (l, m, p) = sine_residual(&block.left, frequency, rate);
        largest = largest.max(l);
        peak = peak.max(p);
        if k == 0 {
            median = m;
        }
    }
    (largest, median, peak, blocks.len())
}

/// The index of the largest residual (where a seam would be), for a report.
pub fn worst_residual_at(samples: &[f32], frequency: f64, rate: f64) -> usize {
    let c = 2.0 * (std::f64::consts::TAU * frequency / rate).cos();
    samples.windows(3).map(|w| (w[2] as f64 + w[0] as f64 - c * w[1] as f64).abs()).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(k, _)| k + 1)
}

/// The root-mean-square level.
pub fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The frequency of a steady tone from its rising zero crossings.
pub fn frequency(samples: &[f32], rate: f64) -> f64 {
    let crossings: Vec<f64> = samples.windows(2).enumerate().filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0).map(|(k, w)| k as f64 + (-w[0] as f64) / ((w[1] - w[0]) as f64)).collect();
    if crossings.len() < 2 {
        return 0.0;
    }
    (crossings.len() - 1) as f64 * rate / (crossings[crossings.len() - 1] - crossings[0])
}

/// The amplitude of the component at `frequency` (a Goertzel filter over the samples).
pub fn tone_level(samples: &[f32], frequency: f64, rate: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let w = std::f64::consts::TAU * frequency / rate;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in samples.iter().enumerate() {
        re += *v as f64 * (w * n as f64).cos();
        im -= *v as f64 * (w * n as f64).sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f64
}
