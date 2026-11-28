//! A continuous resampler: windowed-sinc interpolation whose state carries across pieces, so a
//! stream resampled piece by piece is sample for sample the stream resampled in one go - no
//! click at any join, whatever the piece sizes.
//!
//! WHY OUR OWN. The browser resamples an audio buffer whose rate differs from its audio context's
//! rate, but each buffer on its own: a stream queued as many buffers would get a filter edge at
//! every join. So streamed audio is resampled here, continuously, to the context's rate, and every
//! piece is then scheduled on an exact sample boundary (see [`crate::schedule`]).
//!
//! HOW. Output sample `j` lies at input time `j * input_rate / output_rate`, computed with integers
//! (never an accumulated floating-point step, so there is no drift over hours). Its value is the
//! sum of the input samples around that time, each weighted by a Kaiser-windowed sinc
//! (low-passed below the lower of the two Nyquist frequencies, so downsampling does not alias),
//! with the weights normalised to sum to 1. The kernel is tabulated finely and interpolated.
//! Input before the first sample counts as silence; [`Resampler::finish`] flushes the end with
//! silence after the last sample. Equal rates pass the samples through untouched.

use std::f64::consts::PI;
use std::fmt;

use crate::pcm::PcmPiece;

/// How many input samples on each side of an output sample are used: more is cleaner and costs
/// more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ResampleQuality {
    /// 8 on each side: cheap, for effects and voice.
    Fast,
    /// 16 on each side: the default, inaudible for music.
    #[default]
    Balanced,
    /// 32 on each side: the cleanest.
    Best,
}

impl ResampleQuality {
    /// Input samples used on each side of an output sample.
    pub fn half_width(self) -> usize {
        match self {
            ResampleQuality::Fast => 8,
            ResampleQuality::Balanced => 16,
            ResampleQuality::Best => 32,
        }
    }

    fn kaiser_beta(self) -> f64 {
        match self {
            ResampleQuality::Fast => 6.0,
            ResampleQuality::Balanced => 8.0,
            ResampleQuality::Best => 10.0,
        }
    }
}

/// Why a resampler cannot be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResampleError {
    /// A sample rate of 0.
    ZeroRate,
    /// No channels.
    NoChannels,
}

impl fmt::Display for ResampleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResampleError::ZeroRate => f.write_str("a sample rate of 0 cannot be resampled"),
            ResampleError::NoChannels => f.write_str("a resampler needs at least one channel"),
        }
    }
}

impl std::error::Error for ResampleError {}

const TABLE_STEPS: usize = 512;
/// The part of the lower Nyquist band that passes untouched (the rest is the filter's slope).
const PASSBAND: f64 = 0.95;

/// A resampler for one stream: any two rates, any number of channels.
#[derive(Clone, Debug)]
pub struct Resampler {
    input_rate: u32,
    output_rate: u32,
    channels: usize,
    half: usize,
    table: Vec<f32>,
    passthrough: bool,
    history: Vec<Vec<f32>>,
    history_start: u64,
    input_end: u64,
    next_output: u64,
    finished: bool,
}

impl Resampler {
    /// A resampler from `input_rate` to `output_rate` (samples per second) for `channels` channels.
    pub fn new(input_rate: u32, output_rate: u32, channels: usize, quality: ResampleQuality) -> Result<Resampler, ResampleError> {
        if input_rate == 0 || output_rate == 0 {
            return Err(ResampleError::ZeroRate);
        }
        if channels == 0 {
            return Err(ResampleError::NoChannels);
        }
        let half = quality.half_width();
        let cutoff = PASSBAND * (output_rate as f64 / input_rate as f64).min(1.0);
        let beta = quality.kaiser_beta();
        let i0_beta = bessel_i0(beta);
        let table = (0..=half * TABLE_STEPS + 1)
            .map(|m| {
                let x = m as f64 / TABLE_STEPS as f64;
                if x >= half as f64 {
                    return 0.0;
                }
                let r = x / half as f64;
                let window = bessel_i0(beta * (1.0 - r * r).sqrt()) / i0_beta;
                (cutoff * sinc(cutoff * x) * window) as f32
            })
            .collect();
        Ok(Resampler {
            input_rate,
            output_rate,
            channels,
            half,
            table,
            passthrough: input_rate == output_rate,
            history: vec![Vec::new(); channels],
            history_start: 0,
            input_end: 0,
            next_output: 0,
            finished: false,
        })
    }

    /// The input sample rate.
    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }

    /// The output sample rate.
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// The number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Input samples (per channel) taken so far.
    pub fn input_position(&self) -> u64 {
        self.input_end
    }

    /// Output samples (per channel) given so far.
    pub fn output_position(&self) -> u64 {
        self.next_output
    }

    /// The output position at which the input position `input` lies (rounded up): where a source
    /// position lands in the output.
    pub fn output_position_for(&self, input: u64) -> u64 {
        ((input as u128 * self.output_rate as u128).div_ceil(self.input_rate as u128)) as u64
    }

    /// Starts a new stream: forgets every sample taken (after a seek, or for another track).
    pub fn reset(&mut self) {
        for channel in &mut self.history {
            channel.clear();
        }
        self.history_start = 0;
        self.input_end = 0;
        self.next_output = 0;
        self.finished = false;
    }

    /// Takes the next input samples (one vector per channel, all the same length) and returns every
    /// output sample that can now be computed. Output lags input by the filter's reach
    /// ([`ResampleQuality::half_width`] input samples); [`finish`](Self::finish) gives the rest.
    pub fn process(&mut self, input: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let frames = input.first().map_or(0, Vec::len);
        if self.passthrough {
            self.input_end += frames as u64;
            self.next_output += frames as u64;
            return (0..self.channels).map(|c| input.get(c).cloned().unwrap_or_else(|| vec![0.0; frames])).collect();
        }
        for (c, channel) in self.history.iter_mut().enumerate() {
            match input.get(c) {
                Some(samples) => channel.extend_from_slice(&samples[..frames.min(samples.len())]),
                None => channel.resize(channel.len() + frames, 0.0),
            }
        }
        self.input_end += frames as u64;
        self.produce()
    }

    /// Resamples a piece: as [`process`](Self::process), with the output's position the output
    /// position before the call (in the output rate).
    pub fn process_piece(&mut self, piece: &PcmPiece) -> PcmPiece {
        let position = self.next_output;
        let channels = self.process(&piece.channels);
        PcmPiece::new(position, self.output_rate, channels)
    }

    /// Says that the input has ended and returns the remaining output (the input followed by
    /// silence): in all, `output_position_for(input_position)` samples.
    pub fn finish(&mut self) -> Vec<Vec<f32>> {
        self.finished = true;
        if self.passthrough {
            return vec![Vec::new(); self.channels];
        }
        self.produce()
    }

    fn produce(&mut self) -> Vec<Vec<f32>> {
        let mut out = vec![Vec::new(); self.channels];
        let half = self.half as i64;
        let input_rate = self.input_rate as u128;
        let output_rate = self.output_rate as u128;
        let total = self.output_position_for(self.input_end);
        loop {
            let j = self.next_output;
            let numerator = j as u128 * input_rate;
            let base = (numerator / output_rate) as i64;
            let frac = (numerator % output_rate) as f64 / output_rate as f64;
            if self.finished {
                if j >= total {
                    break;
                }
            } else if base + half >= self.input_end as i64 {
                break;
            }
            let mut weights = [0f32; 64];
            let taps = (2 * half) as usize;
            let mut weight_sum = 0f32;
            for (k, weight) in weights.iter_mut().take(taps).enumerate() {
                // Tap i = base - half + 1 + k lies at distance x = t - i from the output time.
                let x = frac + (half - 1 - k as i64) as f64;
                *weight = self.kernel(x.abs());
                weight_sum += *weight;
            }
            let scale = if weight_sum.abs() > 1e-6 { 1.0 / weight_sum } else { 1.0 };
            let first = base - half + 1;
            for (c, channel) in self.history.iter().enumerate() {
                let mut sum = 0f32;
                for (k, weight) in weights.iter().take(taps).enumerate() {
                    let index = first + k as i64 - self.history_start as i64;
                    if index >= 0 {
                        if let Some(sample) = channel.get(index as usize) {
                            sum += sample * weight;
                        }
                    }
                }
                out[c].push(sum * scale);
            }
            self.next_output += 1;
        }
        // Keep only what the next output still needs.
        let needed_from = {
            let numerator = self.next_output as u128 * input_rate;
            ((numerator / output_rate) as i64 - half + 1).max(0) as u64
        };
        if needed_from > self.history_start {
            let drop = ((needed_from - self.history_start) as usize).min(self.history[0].len());
            for channel in &mut self.history {
                channel.drain(..drop);
            }
            self.history_start += drop as u64;
        }
        out
    }

    fn kernel(&self, x: f64) -> f32 {
        let position = x * TABLE_STEPS as f64;
        let index = position as usize;
        if index + 1 >= self.table.len() {
            return 0.0;
        }
        let t = (position - index as f64) as f32;
        self.table[index] * (1.0 - t) + self.table[index + 1] * t
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The modified Bessel function of the first kind, order 0 (its power series).
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..64 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, frequency: f64, frames: usize, phase: f64) -> Vec<f32> {
        (0..frames).map(|i| (0.8 * (2.0 * PI * frequency * i as f64 / rate as f64 + phase).sin()) as f32).collect()
    }

    fn piecewise(resampler: &mut Resampler, input: &[Vec<f32>], sizes: &[usize]) -> Vec<Vec<f32>> {
        let mut out = vec![Vec::new(); input.len()];
        let mut at = 0;
        let mut i = 0;
        let frames = input[0].len();
        while at < frames {
            let size = sizes[i % sizes.len()].min(frames - at);
            let piece: Vec<Vec<f32>> = input.iter().map(|c| c[at..at + size].to_vec()).collect();
            for (o, p) in out.iter_mut().zip(resampler.process(&piece)) {
                o.extend(p);
            }
            at += size;
            i += 1;
        }
        for (o, p) in out.iter_mut().zip(resampler.finish()) {
            o.extend(p);
        }
        out
    }

    const AWKWARD: &[usize] = &[1, 7, 333, 2, 4096, 13, 64, 1000, 3];

    #[test]
    fn pieces_of_awkward_sizes_give_exactly_the_output_of_one_go() {
        for (from, to) in [(44100, 48000), (48000, 44100), (22050, 48000), (32000, 44100), (44100, 47999), (8000, 96000)] {
            let input = vec![tone(from, 1000.0, from as usize / 2, 0.0), tone(from, 1500.0, from as usize / 2, 1.0)];
            let mut one = Resampler::new(from, to, 2, ResampleQuality::Balanced).unwrap();
            let whole = piecewise(&mut one, &input, &[usize::MAX]);
            let mut many = Resampler::new(from, to, 2, ResampleQuality::Balanced).unwrap();
            let pieces = piecewise(&mut many, &input, AWKWARD);
            assert_eq!(whole, pieces, "{from} -> {to}");
            assert_eq!(whole[0].len() as u64, one.output_position_for(input[0].len() as u64));
        }
    }

    #[test]
    fn a_steady_tone_stays_a_clean_continuous_tone_across_every_join() {
        let (from, to, frequency) = (44100u32, 48000u32, 1000.0);
        let input = vec![tone(from, frequency, 44100, 0.0)];
        let mut resampler = Resampler::new(from, to, 1, ResampleQuality::Balanced).unwrap();
        let out = piecewise(&mut resampler, &input, AWKWARD);
        let ideal = tone(to, frequency, out[0].len(), 0.0);
        let edge = 64;
        let body = &out[0][edge..out[0].len() - edge];
        let error = body.iter().zip(&ideal[edge..]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(error < 2e-3, "largest error {error}");
        let step = body.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let allowed = (0.8 * 2.0 * PI * frequency / to as f64 * 1.01) as f32;
        assert!(step <= allowed, "largest step {step}, allowed {allowed}");
    }

    #[test]
    fn equal_rates_pass_the_samples_through_untouched() {
        let input = vec![tone(48000, 440.0, 1000, 0.0)];
        let mut resampler = Resampler::new(48000, 48000, 1, ResampleQuality::Fast).unwrap();
        assert_eq!(piecewise(&mut resampler, &input, AWKWARD), input);
    }

    #[test]
    fn a_constant_stays_constant_away_from_the_ends() {
        let input = vec![vec![0.5f32; 20000]];
        let mut resampler = Resampler::new(44100, 48000, 1, ResampleQuality::Best).unwrap();
        let out = piecewise(&mut resampler, &input, &[999]);
        for value in &out[0][100..out[0].len() - 100] {
            assert!((value - 0.5).abs() < 1e-4, "{value}");
        }
    }

    #[test]
    fn downsampling_removes_what_lies_above_the_new_nyquist_frequency() {
        let input = vec![tone(48000, 15000.0, 48000, 0.0)];
        let mut resampler = Resampler::new(48000, 22050, 1, ResampleQuality::Balanced).unwrap();
        let out = piecewise(&mut resampler, &input, &[4096]);
        let body = &out[0][200..out[0].len() - 200];
        let rms = (body.iter().map(|v| v * v).sum::<f32>() / body.len() as f32).sqrt();
        assert!(rms < 0.01, "rms {rms}");
    }

    #[test]
    fn reset_starts_a_fresh_stream() {
        let input = vec![tone(32000, 700.0, 5000, 0.0)];
        let mut resampler = Resampler::new(32000, 48000, 1, ResampleQuality::Fast).unwrap();
        let first = piecewise(&mut resampler, &input, &[100]);
        resampler.reset();
        assert_eq!(resampler.output_position(), 0);
        let second = piecewise(&mut resampler, &input, &[100]);
        assert_eq!(first, second);
    }

    #[test]
    fn a_piece_keeps_its_output_position() {
        let mut resampler = Resampler::new(22050, 44100, 1, ResampleQuality::Fast).unwrap();
        let a = resampler.process_piece(&PcmPiece::new(0, 22050, vec![vec![0.1; 1000]]));
        let b = resampler.process_piece(&PcmPiece::new(1000, 22050, vec![vec![0.1; 1000]]));
        assert_eq!(a.position, 0);
        assert_eq!(b.position, a.end_position());
        assert_eq!(b.sample_rate, 44100);
    }

    #[test]
    fn zero_rates_and_no_channels_are_refused() {
        assert_eq!(Resampler::new(0, 48000, 1, ResampleQuality::Fast).unwrap_err(), ResampleError::ZeroRate);
        assert_eq!(Resampler::new(48000, 44100, 0, ResampleQuality::Fast).unwrap_err(), ResampleError::NoChannels);
    }
}
