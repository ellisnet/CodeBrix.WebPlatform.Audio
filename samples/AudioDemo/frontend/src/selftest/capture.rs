//! What the self-test hears: a recorder on the engine's output (the browser's script processor node, fed through
//! `AudioEngine::connect_output`), whose blocks carry the audio-context time they belong to, and the measurements
//! made on what it recorded (onsets, continuity of a steady tone, levels, frequency).
//!
//! The recorder's blocks reach the page a fixed number of samples after they were played (the script processor's
//! own buffering). That latency is measured once with a reference click the recorder starts itself, at an exact
//! audio-context sample, straight into the recorder (not through the engine); from then on every recorded sample has
//! an exact audio-context sample number.

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::AudioEngine;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{AudioContext, AudioNode, AudioProcessingEvent, GainNode, ScriptProcessorNode};

use crate::web;

/// The level above which a tick of the click tracks (clicks-48k.ogg, clicks-2s-48k.ogg) counts as begun. A tick is a
/// 1 kHz tone of 30 ms whose first sample (0) is the tick's own sample: decoded, its first sample above this level is 2
/// samples later, for every tick of both files; the Ogg/Vorbis encoder's pre-echo before it stays below 0.06.
pub const CLICK_THRESHOLD: f32 = 0.15;

/// The recorder's block length, in samples.
const BLOCK: u32 = 4096;

/// One recorded block: the audio-context sample number of its first sample (once the latency is known) and the two
/// channels.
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

struct State {
    /// The recorder's latency in samples (None until measured).
    latency: Option<i64>,
    /// The blocks kept (when keeping).
    blocks: Vec<Block>,
    keep: bool,
    /// Called with every block once the latency is known (a measurement that runs while recording).
    sink: Option<BlockSink>,
    /// The playback time (in samples) of the last block, to see blocks the page missed.
    last_playback: Option<i64>,
    /// Blocks the page did not receive (gaps in the recording).
    missed: u64,
    /// While measuring the latency: the sample number the reference click was started at.
    reference: Option<i64>,
}

/// The recorder.
pub struct Recorder {
    context: AudioContext,
    rate: f64,
    node: ScriptProcessorNode,
    silent: GainNode,
    engine: AudioEngine,
    state: Rc<RefCell<State>>,
    _closure: Closure<dyn FnMut(AudioProcessingEvent)>,
}

impl Recorder {
    /// Makes the recorder, connects the engine's output to it, and measures its latency (a reference click a fifth of
    /// a second ahead). Err when the browser refuses a node or the reference click is never recorded.
    pub async fn start(engine: &AudioEngine) -> Result<Recorder, String> {
        let context = engine.audio_context();
        let rate = context.sample_rate() as f64;
        let node = context.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BLOCK, 2, 1).map_err(|e| format!("{e:?}"))?;
        // The processor runs only while its output is pulled: into the destination through a gain of 0.
        let silent = context.create_gain().map_err(|e| format!("{e:?}"))?;
        silent.gain().set_value(0.0);
        node.connect_with_audio_node(&silent).map_err(|e| format!("{e:?}"))?;
        silent.connect_with_audio_node(&context.destination()).map_err(|e| format!("{e:?}"))?;
        let state = Rc::new(RefCell::new(State { latency: None, blocks: Vec::new(), keep: false, sink: None, last_playback: None, missed: 0, reference: None }));
        let shared = state.clone();
        let closure = Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |event: AudioProcessingEvent| {
            let Ok(input) = event.input_buffer() else {
                return;
            };
            let playback = (event.playback_time() * rate).round() as i64;
            let left = input.get_channel_data(0).unwrap_or_default();
            let right = if input.number_of_channels() > 1 { input.get_channel_data(1).unwrap_or_default() } else { left.clone() };
            let mut s = shared.borrow_mut();
            if let Some(last) = s.last_playback {
                let step = playback - last;
                if step > BLOCK as i64 {
                    s.missed += ((step - BLOCK as i64) / BLOCK as i64).max(1) as u64;
                }
            }
            s.last_playback = Some(playback);
            if s.latency.is_none() {
                if let Some(reference) = s.reference {
                    if let Some(index) = left.iter().position(|v| *v > 0.5) {
                        s.latency = Some(playback + index as i64 - reference);
                    }
                }
                return;
            }
            let block = Block { first: playback - s.latency.unwrap_or(0), left, right };
            if let Some(sink) = s.sink.as_mut() {
                sink(&block);
            }
            if s.keep {
                s.blocks.push(block);
            }
        });
        node.set_onaudioprocess(Some(closure.as_ref().unchecked_ref()));
        engine.connect_output(node.as_ref()).map_err(|e| e.to_string())?;
        let recorder = Recorder { context, rate, node, silent, engine: engine.clone(), state, _closure: closure };
        recorder.measure_latency().await?;
        Ok(recorder)
    }

    async fn measure_latency(&self) -> Result<(), String> {
        let at = ((self.context.current_time() + 0.2) * self.rate).ceil() as i64;
        let buffer = self.context.create_buffer(1, 1, self.rate as f32).map_err(|e| format!("{e:?}"))?;
        buffer.copy_to_channel(&[1.0], 0).map_err(|e| format!("{e:?}"))?;
        let click = self.context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
        click.set_buffer(Some(&buffer));
        click.connect_with_audio_node(&self.node).map_err(|e| format!("{e:?}"))?;
        self.state.borrow_mut().reference = Some(at);
        click.start_with_when(at as f64 / self.rate).map_err(|e| format!("{e:?}"))?;
        for _ in 0..60 {
            web::sleep_ms(50.0).await;
            if self.state.borrow().latency.is_some() {
                let _ = click.disconnect();
                return Ok(());
            }
        }
        Err("the recorder never heard its reference click (is the audio running?)".to_string())
    }

    /// The recorder's latency, in samples.
    pub fn latency(&self) -> i64 {
        self.state.borrow().latency.unwrap_or(0)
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
        self.node.as_ref()
    }

    /// The blocks the page did not receive so far.
    pub fn missed(&self) -> u64 {
        self.state.borrow().missed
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
        self.engine.disconnect_output(self.node.as_ref());
        self.node.set_onaudioprocess(None);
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

/// The sample numbers at which the signal rises above `threshold` (in absolute value) after at least `quiet` samples
/// below it: the onsets of clicks.
pub fn onsets(samples: &[f32], first: i64, threshold: f32, quiet: usize) -> Vec<i64> {
    let mut found = Vec::new();
    let mut below = quiet;
    for (k, v) in samples.iter().enumerate() {
        if v.abs() > threshold {
            if below >= quiet {
                found.push(first + k as i64);
            }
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
