//! Analysis of the sound itself - waveform, spectrum bands, loudness and beats - from a short
//! window of decoded samples kept in a ring buffer of FIXED size, looked up by position (and so by
//! timeline time). Because samples are pushed as they are decoded and queued, AHEAD of the play
//! position, the analyzer answers for a time slightly ahead of what is heard as well, so a
//! visualizer can be exactly aligned (or lead on purpose).
//!
//! - WAVEFORM: the mono mix of the window around the time asked for, -1..1, at the number of
//!   points asked for.
//! - SPECTRUM: a Hann-windowed FFT ([`fft`], our own) of the window, in bands spaced evenly on a
//!   log-frequency scale from [`AnalyzerOptions::lowest_frequency`] to the Nyquist frequency, each
//!   band the strongest bin in it, in decibels mapped to 0..1 (a full-scale sine reads 0 dB).
//! - LOUDNESS: the RMS of the window, in decibels mapped to 0..1 (from
//!   [`AnalyzerOptions::loudness_floor_db`] to 0 dBFS).
//! - BEATS: onset detection by spectral flux (the summed rise of log-compressed magnitudes from
//!   one short frame to the next) against an ADAPTIVE threshold (the mean plus a multiple of the
//!   standard deviation of the recent flux), with peak picking and a shortest interval between
//!   beats. Each onset has a strength 0..1 (how far it clears the threshold). Onsets are found as
//!   samples arrive, so they too are known ahead of the play position.
//!
//! BEAT TIMING. An onset is STAMPED AT ITS OWN TIME - the start of its attack, found in the
//! samples to within about a millisecond (the frame the flux rose in is searched in steps of a
//! millisecond for the sharpest rise of energy) - not at the time it was detected. The detector
//! needs [`Analyzer::lookahead`] samples AFTER a moment to have found every beat near it (the
//! frame after the flux peak, plus the beat tolerance): [`Analyzer::analyse`] answers only for a
//! position whose answer is final (None before that), so an answer once given never changes. A
//! stream's analysis is fed ahead of what is heard by its process-ahead time (a quarter of a second
//! or more) and a loaded sound's is built for the whole sound, so the answer for the time being
//! heard is always final. `beat` is true when an onset lies AT the time asked for or up to
//! [`AnalyzerOptions::beat_tolerance`] (one frame at 60 Hz) BEFORE it - the platform's contract ("a
//! beat falls at, or within one frame of, this time") taken so that a picture polling every frame
//! sees each beat in the first frame at or after it: never early, at most one frame late. For exact
//! timing the analysis also gives [`Analysis::last_beat_at`] and [`Analysis::next_beat_at`], the
//! times of the nearest beats before and after, so a picture can flash or count down exactly on
//! time and measure its own lateness.
//!
//! WHICH MOMENT. The window of the waveform, spectrum and loudness is CENTRED on the time asked
//! for (half before, half after), not trailing it.
//!
//! The shape of [`Analysis`] is the platform's `timeline::AudioAnalysis` field for field, plus the
//! two beat times (which the platform's type has no place for).

pub mod block;
pub mod fft;
pub mod mix;

#[cfg(test)]
mod timing_tests;

use std::collections::VecDeque;

use fft::Fft;

/// The analyzer's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnalyzerOptions {
    /// The sample rate of the samples pushed.
    pub sample_rate: u32,
    /// The ring buffer's length in samples (mono): it must hold what is queued ahead of the play
    /// position plus half a window behind it. Fixed memory: 4 bytes per sample.
    pub capacity: usize,
    /// The window for the waveform, spectrum and loudness, in samples (a power of two).
    pub window: usize,
    /// The frame length for beat detection, in samples (a power of two).
    pub onset_frame: usize,
    /// The step between beat-detection frames, in samples.
    pub onset_hop: usize,
    /// How many standard deviations above the mean recent flux an onset must be.
    pub onset_sensitivity: f32,
    /// How many recent frames the adaptive threshold looks at.
    pub onset_history: usize,
    /// The shortest time between two beats, in seconds.
    pub min_beat_interval: f64,
    /// How long before the time asked for an onset may lie and still count as a beat there, in
    /// seconds (about one frame of the picture): a beat is answered from its own time for this
    /// long, never before it.
    pub beat_tolerance: f64,
    /// The lowest frequency of the spectrum bands, in hertz.
    pub lowest_frequency: f64,
    /// The decibels a spectrum band reads 0 at (0 dB reads 1).
    pub spectrum_floor_db: f32,
    /// The decibels the loudness reads 0 at (0 dBFS reads 1).
    pub loudness_floor_db: f32,
}

impl AnalyzerOptions {
    /// The defaults for a sample rate: about 11 s of ring (at 48 kHz), a 2048-sample window,
    /// 1024-sample onset frames every 256 samples, a threshold of mean + 1.5 deviations over the
    /// last 64 frames, beats at least 0.1 s apart and within 1/60 s of the time asked, bands from
    /// 30 Hz, a spectrum floor of -80 dB and a loudness floor of -60 dB.
    pub fn new(sample_rate: u32) -> AnalyzerOptions {
        AnalyzerOptions {
            sample_rate,
            capacity: 1 << 19,
            window: 2048,
            onset_frame: 1024,
            onset_hop: 256,
            onset_sensitivity: 1.5,
            onset_history: 64,
            min_beat_interval: 0.1,
            beat_tolerance: 1.0 / 60.0,
            lowest_frequency: 30.0,
            spectrum_floor_db: -80.0,
            loudness_floor_db: -60.0,
        }
    }
}

/// The sound at one moment, as plain numbers (field for field the platform's `AudioAnalysis`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// The time this describes, in seconds (the position over the sample rate, unless the caller
    /// set a timeline time).
    pub time: f64,
    /// The mono waveform of the window around the time, -1..1.
    pub waveform: Vec<f32>,
    /// The spectrum bands, 0..1, low to high.
    pub spectrum: Vec<f32>,
    /// The loudness, 0..1.
    pub loudness: f32,
    /// A beat falls at this time or within the beat tolerance (one frame) before it.
    pub beat: bool,
    /// The strongest beat there, 0..1 (0 when there is none).
    pub beat_strength: f32,
    /// The time (same clock as [`time`](Self::time)) of the latest beat at or before this time,
    /// among the samples still held; None when none is held. `time - last_beat_at` is how long
    /// ago the last beat was.
    pub last_beat_at: Option<f64>,
    /// The time of the first beat after this time, among the samples analysed so far; None when
    /// none is known yet (a stream is analysed only its process-ahead time ahead of what is heard;
    /// a loaded sound to its end). `next_beat_at - time` is the time left until it: a countdown,
    /// or a flash drawn exactly on it.
    pub next_beat_at: Option<f64>,
}

impl Analysis {
    /// The same analysis for the same moment on another clock: `time` becomes `time` and the beat
    /// times move with it (the analyzers count in positions; the engine answers in timeline time).
    pub fn retimed(self, time: f64) -> Analysis {
        self.retimed_at_speed(time, 1.0)
    }

    /// As [`retimed`](Self::retimed), for a sound that runs at `speed` (above 0) on that clock: its
    /// beats lie that much closer together.
    pub fn retimed_at_speed(mut self, time: f64, speed: f64) -> Analysis {
        let from = self.time;
        self.time = time;
        self.last_beat_at = self.last_beat_at.map(|t| time + (t - from) / speed);
        self.next_beat_at = self.next_beat_at.map(|t| time + (t - from) / speed);
        self
    }
}

/// One detected onset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onset {
    /// Its position (samples).
    pub position: u64,
    /// Its strength, 0..1.
    pub strength: f32,
}

/// The analyzer of one sound or mix. See the module documentation.
#[derive(Clone, Debug)]
pub struct Analyzer {
    options: AnalyzerOptions,
    ring: Vec<f32>,
    end: u64,
    filled: usize,
    window_fft: Fft,
    hann: Vec<f32>,
    onset_fft: Fft,
    onset_hann: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    frame: Vec<f32>,
    magnitudes: Vec<f32>,
    previous_magnitudes: Vec<f32>,
    has_previous: bool,
    next_frame: u64,
    flux_history: VecDeque<f32>,
    candidate: Option<(u64, f32, f32)>,
    last_flux: f32,
    onsets: VecDeque<Onset>,
    finished: bool,
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32).collect()
}

impl Analyzer {
    /// An analyzer with these settings. None when the window or the onset frame is not a power of
    /// two of at least 4, the ring cannot hold a window, or the sample rate is 0.
    pub fn new(options: AnalyzerOptions) -> Option<Analyzer> {
        if options.window < 4 || options.onset_frame < 4 {
            return None;
        }
        let window_fft = Fft::new(options.window)?;
        let onset_fft = Fft::new(options.onset_frame)?;
        if options.sample_rate == 0 || options.capacity < options.window.max(options.onset_frame) * 2 || options.onset_hop == 0 {
            return None;
        }
        let largest = options.window.max(options.onset_frame);
        Some(Analyzer {
            ring: vec![0.0; options.capacity],
            end: 0,
            filled: 0,
            hann: hann(options.window),
            onset_hann: hann(options.onset_frame),
            re: vec![0.0; largest],
            im: vec![0.0; largest],
            frame: vec![0.0; largest],
            magnitudes: vec![0.0; largest / 2 + 1],
            previous_magnitudes: vec![0.0; options.onset_frame / 2 + 1],
            has_previous: false,
            next_frame: 0,
            flux_history: VecDeque::with_capacity(options.onset_history),
            candidate: None,
            last_flux: 0.0,
            onsets: VecDeque::new(),
            finished: false,
            window_fft,
            onset_fft,
            options,
        })
    }

    /// The settings.
    pub fn options(&self) -> &AnalyzerOptions {
        &self.options
    }

    /// The positions held: from the oldest sample kept to just after the newest.
    pub fn held(&self) -> (u64, u64) {
        (self.end - self.filled as u64, self.end)
    }

    /// The onsets found and still held, oldest first.
    pub fn onsets(&self) -> impl Iterator<Item = &Onset> {
        self.onsets.iter()
    }

    /// Forgets everything (after a seek: positions start again).
    pub fn clear(&mut self) {
        self.end = 0;
        self.filled = 0;
        self.has_previous = false;
        self.next_frame = 0;
        self.flux_history.clear();
        self.candidate = None;
        self.last_flux = 0.0;
        self.onsets.clear();
        self.finished = false;
    }

    /// How many samples AFTER a position the analyzer must have been given before its answer for
    /// that position is final (every beat near it found): one onset frame, two hops and the beat
    /// tolerance - about 50 ms at the defaults. [`analyse`](Self::analyse) answers only then (or
    /// after [`finish`](Self::finish)).
    pub fn lookahead(&self) -> u64 {
        let tolerance = (self.options.beat_tolerance.max(0.0) * self.options.sample_rate as f64).round() as u64;
        (self.options.onset_frame + 2 * self.options.onset_hop) as u64 + tolerance
    }

    /// No more samples will come (the end of a stream): silence is added after the last sample so
    /// that every beat is found, and the last positions can be analysed.
    pub fn finish(&mut self) {
        if self.finished || self.filled == 0 {
            return;
        }
        let pad = self.lookahead() as usize + self.options.window;
        let end = self.end;
        self.push(end, &[vec![0.0; pad]]);
        self.finished = true;
    }

    /// Adds samples (one vector per channel; mixed to mono) whose first sample is at `position`.
    /// Samples before the newest position held are ignored; a short gap is filled with silence; a
    /// gap longer than the ring starts the analyzer again at `position`.
    pub fn push(&mut self, position: u64, channels: &[Vec<f32>]) {
        let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
        if frames == 0 || self.finished {
            return;
        }
        if self.filled == 0 {
            self.end = position;
            self.next_frame = position;
        }
        if position > self.end {
            let gap = position - self.end;
            if gap as usize >= self.options.capacity {
                self.clear();
                self.end = position;
                self.next_frame = position;
            } else {
                for _ in 0..gap {
                    self.write(0.0);
                }
            }
        }
        let skip = self.end.saturating_sub(position) as usize;
        let scale = 1.0 / channels.len() as f32;
        for i in skip..frames {
            let value = channels.iter().map(|c| c[i]).sum::<f32>() * scale;
            self.write(value);
        }
        self.detect_onsets();
    }

    fn write(&mut self, value: f32) {
        let capacity = self.options.capacity;
        self.ring[(self.end % capacity as u64) as usize] = value;
        self.end += 1;
        self.filled = (self.filled + 1).min(capacity);
    }

    fn sample(&self, position: u64) -> f32 {
        self.ring[(position % self.options.capacity as u64) as usize]
    }

    fn holds(&self, start: u64, length: usize) -> bool {
        let (first, end) = self.held();
        start >= first && start + length as u64 <= end
    }

    fn detect_onsets(&mut self) {
        let n = self.options.onset_frame;
        let bins = n / 2 + 1;
        while self.next_frame + n as u64 <= self.end {
            let start = self.next_frame;
            self.next_frame += self.options.onset_hop as u64;
            if !self.holds(start, n) {
                continue;
            }
            for i in 0..n {
                self.frame[i] = self.sample(start + i as u64) * self.onset_hann[i];
            }
            let (re, im) = (&mut self.re[..n], &mut self.im[..n]);
            self.onset_fft.magnitudes(&self.frame[..n], re, im, &mut self.magnitudes[..bins]);
            let mut flux = 0.0f32;
            for k in 0..bins {
                let now = (1.0 + 100.0 * self.magnitudes[k] / n as f32).ln();
                if self.has_previous {
                    flux += (now - self.previous_magnitudes[k]).max(0.0);
                }
                self.previous_magnitudes[k] = now;
            }
            flux /= bins as f32;
            let had_previous = self.has_previous;
            self.has_previous = true;
            if !had_previous {
                continue;
            }
            self.consider(start + n as u64 / 2, flux);
        }
        let (first, _) = self.held();
        while self.onsets.front().is_some_and(|o| o.position < first) {
            self.onsets.pop_front();
        }
    }

    /// Peak picking: a frame is an onset when its flux clears the adaptive threshold and is not
    /// smaller than the frame before nor than the frame after.
    fn consider(&mut self, position: u64, flux: f32) {
        let threshold = {
            let count = self.flux_history.len().max(1) as f32;
            let mean = self.flux_history.iter().sum::<f32>() / count;
            let variance = self.flux_history.iter().map(|f| (f - mean) * (f - mean)).sum::<f32>() / count;
            mean + self.options.onset_sensitivity * variance.sqrt() + 0.002
        };
        if let Some((candidate_position, candidate_flux, candidate_threshold)) = self.candidate.take() {
            if candidate_flux >= flux {
                let spacing = (self.options.min_beat_interval * self.options.sample_rate as f64) as u64;
                let position = self.attack_start(candidate_position);
                let far_enough = self.onsets.back().is_none_or(|last| position >= last.position + spacing);
                if far_enough {
                    let strength = (1.0 - candidate_threshold / candidate_flux).clamp(0.0, 1.0);
                    self.onsets.push_back(Onset { position, strength });
                }
            }
        }
        if flux > threshold && flux >= self.last_flux {
            self.candidate = Some((position, flux, threshold));
        }
        self.last_flux = flux;
        if self.flux_history.len() == self.options.onset_history {
            self.flux_history.pop_front();
        }
        self.flux_history.push_back(flux);
    }

    /// Where the attack of an onset detected in the frame centred on `centre` begins: the
    /// sharpest rise of energy, in blocks of about a millisecond, over that frame and the hop
    /// before it (each block against the mean of the eight before it), then the first sample of
    /// that block that stands clearly above what came before. `centre` itself when no rise
    /// stands out (a change of timbre more than of level).
    fn attack_start(&self, centre: u64) -> u64 {
        let n = self.options.onset_frame as u64;
        let hop = self.options.onset_hop as u64;
        let block = (self.options.sample_rate as u64 / 1000).max(8);
        let (first, end) = self.held();
        let from = centre.saturating_sub(n / 2 + hop).max(first);
        let to = (centre + n / 2).min(end);
        let history = 8u64;
        let begin = from.saturating_sub(history * block).max(first);
        let mut energies: Vec<(u64, f64)> = Vec::new();
        let mut at = begin;
        while at + block <= to {
            let energy: f64 = (at..at + block).map(|p| (self.sample(p) as f64).powi(2)).sum::<f64>() / block as f64;
            energies.push((at, energy));
            at += block;
        }
        let floor = 1e-10;
        let mut best: Option<(usize, f64)> = None;
        for (j, &(start, energy)) in energies.iter().enumerate() {
            if start < from || j == 0 {
                continue;
            }
            let before = &energies[j.saturating_sub(history as usize)..j];
            let mean = before.iter().map(|(_, e)| e).sum::<f64>() / before.len() as f64;
            let ratio = (energy + floor) / (mean + floor);
            if best.is_none_or(|(_, r)| ratio > r) {
                best = Some((j, ratio));
            }
        }
        let Some((j, ratio)) = best else {
            return centre;
        };
        // Less than a doubling of the level (+3 dB) stands out from nothing.
        if ratio < 2.0 {
            return centre;
        }
        let before = &energies[j.saturating_sub(history as usize)..j];
        let level_before = (before.iter().map(|(_, e)| e).sum::<f64>() / before.len() as f64).sqrt();
        let (start, energy) = energies[j];
        let threshold = (level_before * 4.0).min(energy.sqrt() * 0.5);
        // The first sample of the block (or of the half block before it, which a sample at the
        // very start of the block may belong to) that stands clearly above what came before.
        let search_from = start.saturating_sub(block / 2).max(first);
        (search_from..start + block).find(|&p| (self.sample(p) as f64).abs() > threshold).unwrap_or(start)
    }

    /// The sound at `position`: the window centred on it must be held, and the samples the beat
    /// detection needs after it ([`lookahead`](Self::lookahead)) must have arrived, so that the
    /// answer is final (None otherwise - too far behind, or not decoded far enough yet).
    /// `waveform_samples` and `spectrum_bands` say how many values to return (0 for none).
    pub fn analyse(&mut self, position: u64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        let n = self.options.window;
        let start = position.checked_sub(n as u64 / 2)?;
        if !self.holds(start, n) {
            return None;
        }
        if !self.finished && position + self.lookahead() > self.end {
            return None;
        }
        for i in 0..n {
            self.frame[i] = self.sample(start + i as u64);
        }
        let waveform = (0..waveform_samples)
            .map(|i| {
                if waveform_samples == 1 {
                    return self.frame[n / 2];
                }
                let x = i as f64 * (n - 1) as f64 / (waveform_samples - 1) as f64;
                let k = x.floor() as usize;
                let t = (x - k as f64) as f32;
                let next = self.frame[(k + 1).min(n - 1)];
                self.frame[k] * (1.0 - t) + next * t
            })
            .collect();
        let rms = (self.frame[..n].iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
        let loudness = db_to_unit(20.0 * rms.max(1e-12).log10(), self.options.loudness_floor_db);
        let spectrum = if spectrum_bands == 0 {
            Vec::new()
        } else {
            for i in 0..n {
                self.frame[i] *= self.hann[i];
            }
            let bins = n / 2 + 1;
            let (re, im) = (&mut self.re[..n], &mut self.im[..n]);
            self.window_fft.magnitudes(&self.frame[..n], re, im, &mut self.magnitudes[..bins]);
            self.bands(spectrum_bands)
        };
        let tolerance = (self.options.beat_tolerance * self.options.sample_rate as f64).round() as u64;
        let beat_strength = self
            .onsets
            .iter()
            .filter(|o| o.position <= position && position - o.position <= tolerance)
            .map(|o| o.strength)
            .fold(None, |best: Option<f32>, s| Some(best.map_or(s, |b| b.max(s))));
        let rate = self.options.sample_rate as f64;
        let last_beat_at = self.onsets.iter().rev().find(|o| o.position <= position).map(|o| o.position as f64 / rate);
        let next_beat_at = self.onsets.iter().find(|o| o.position > position).map(|o| o.position as f64 / rate);
        Some(Analysis {
            time: position as f64 / rate,
            waveform,
            spectrum,
            loudness,
            beat: beat_strength.is_some(),
            beat_strength: beat_strength.unwrap_or(0.0),
            last_beat_at,
            next_beat_at,
        })
    }

    fn bands(&self, count: usize) -> Vec<f32> {
        let n = self.options.window;
        let rate = self.options.sample_rate as f64;
        let bin_width = rate / n as f64;
        let nyquist = rate / 2.0;
        let low = self.options.lowest_frequency.clamp(bin_width, nyquist / 2.0);
        // A full-scale sine through the Hann window peaks at n/4.
        let full_scale = n as f32 / 4.0;
        (0..count)
            .map(|b| {
                let from = low * (nyquist / low).powf(b as f64 / count as f64);
                let to = low * (nyquist / low).powf((b + 1) as f64 / count as f64);
                let first = (from / bin_width).ceil() as usize;
                let last = ((to / bin_width).floor() as usize).min(n / 2);
                let magnitude = if first <= last {
                    self.magnitudes[first..=last].iter().copied().fold(0.0, f32::max)
                } else {
                    let centre = ((from * to).sqrt() / bin_width).round() as usize;
                    self.magnitudes[centre.min(n / 2)]
                };
                db_to_unit(20.0 * (magnitude / full_scale).max(1e-12).log10(), self.options.spectrum_floor_db)
            })
            .collect()
    }
}

pub(crate) fn db_to_unit(db: f32, floor: f32) -> f32 {
    ((db - floor) / -floor).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn sine(rate: u32, frequency: f64, amplitude: f64, frames: usize) -> Vec<f32> {
        (0..frames).map(|i| (amplitude * (2.0 * PI * frequency * i as f64 / rate as f64).sin()) as f32).collect()
    }

    fn analyzer(rate: u32) -> Analyzer {
        let mut options = AnalyzerOptions::new(rate);
        options.capacity = 1 << 17;
        Analyzer::new(options).unwrap()
    }

    #[test]
    fn a_full_scale_sine_is_loud_and_silence_is_quiet() {
        let mut a = analyzer(48000);
        a.push(0, &[sine(48000, 1000.0, 1.0, 8192)]);
        let loud = a.analyse(4096, 0, 0).unwrap();
        assert!(loud.loudness > 0.9, "{}", loud.loudness);
        let mut b = analyzer(48000);
        b.push(0, &[vec![0.0; 8192]]);
        assert_eq!(b.analyse(4096, 0, 0).unwrap().loudness, 0.0);
        let mut c = analyzer(48000);
        c.push(0, &[sine(48000, 1000.0, 0.01, 8192)]);
        let quiet = c.analyse(4096, 0, 0).unwrap().loudness;
        assert!(quiet > 0.1 && quiet < 0.4, "{quiet}");
    }

    #[test]
    fn the_spectrum_peaks_in_the_band_of_the_tone() {
        let mut a = analyzer(44100);
        a.push(0, &[sine(44100, 2000.0, 0.5, 8192)]);
        let analysis = a.analyse(4096, 0, 32).unwrap();
        let (peak, _) = analysis.spectrum.iter().enumerate().fold((0, 0.0f32), |best, (i, &v)| if v > best.1 { (i, v) } else { best });
        let low = 30.0f64;
        let nyquist = 22050.0f64;
        let from = low * (nyquist / low).powf(peak as f64 / 32.0);
        let to = low * (nyquist / low).powf((peak + 1) as f64 / 32.0);
        assert!(from <= 2000.0 && 2000.0 <= to * 1.05, "peak band {peak}: {from}..{to}");
        assert!(analysis.spectrum[peak] > 0.85);
        assert!(analysis.spectrum[2] < 0.3);
    }

    #[test]
    fn the_waveform_is_the_mono_mix_of_the_window() {
        let mut a = analyzer(8000);
        let left = vec![0.5f32; 6000];
        let right = vec![-0.25f32; 6000];
        a.push(100, &[left, right]);
        let analysis = a.analyse(2148, 16, 0).unwrap();
        assert_eq!(analysis.waveform.len(), 16);
        assert!(analysis.waveform.iter().all(|v| (v - 0.125).abs() < 1e-6));
        assert_eq!(analysis.time, 2148.0 / 8000.0);
    }

    #[test]
    fn clicks_are_found_as_beats_at_their_positions() {
        let rate = 44100;
        let mut signal = vec![0.0f32; rate as usize * 3];
        let clicks: Vec<usize> = (0..6).map(|i| 11025 + i * 22050).collect();
        for &c in &clicks {
            for i in 0..400 {
                signal[c + i] = (0.8 * (2.0 * PI * 3000.0 * i as f64 / rate as f64).sin()) as f32;
            }
        }
        let mut a = analyzer(rate);
        for (i, piece) in signal.chunks(1000).enumerate() {
            a.push(i as u64 * 1000, &[piece.to_vec()]);
        }
        let onsets: Vec<Onset> = a.onsets().copied().collect();
        assert_eq!(onsets.len(), clicks.len(), "{onsets:?}");
        for (onset, &click) in onsets.iter().zip(&clicks) {
            assert!(onset.position.abs_diff(click as u64) < 700, "{onset:?} vs {click}");
            assert!(onset.strength > 0.5);
        }
        let at_beat = a.analyse(onsets[2].position, 0, 0).unwrap();
        assert!(at_beat.beat && at_beat.beat_strength > 0.5);
        let between = a.analyse(onsets[2].position + 5000, 0, 0).unwrap();
        assert!(!between.beat && between.beat_strength == 0.0);
    }

    #[test]
    fn a_steady_tone_has_no_beats() {
        let mut a = analyzer(44100);
        let tone = sine(44100, 440.0, 0.5, 88200);
        for (i, piece) in tone.chunks(4096).enumerate() {
            a.push(i as u64 * 4096, &[piece.to_vec()]);
        }
        let late: Vec<_> = a.onsets().filter(|o| o.position > 4096).collect();
        assert!(late.is_empty(), "{late:?}");
    }

    #[test]
    fn the_ring_answers_ahead_and_forgets_far_behind_with_fixed_memory() {
        let mut options = AnalyzerOptions::new(8000);
        options.capacity = 16384;
        let mut a = Analyzer::new(options).unwrap();
        for i in 0..20u64 {
            a.push(i * 2000, &[vec![0.1; 2000]]);
        }
        assert_eq!(a.held(), (40000 - 16384, 40000));
        assert!(a.analyse(10000, 0, 0).is_none(), "long gone");
        assert!(a.analyse(39000, 0, 0).is_none(), "not decoded that far yet");
        assert!(a.analyse(38000, 0, 0).is_some());
        assert_eq!(a.ring.len(), 16384);
    }

    #[test]
    fn gaps_are_silence_and_overlaps_are_ignored() {
        let mut a = analyzer(8000);
        a.push(0, &[vec![1.0; 3000]]);
        a.push(2000, &[vec![5.0; 2000]]);
        assert_eq!(a.held().1, 4000);
        a.push(5000, &[vec![1.0; 3000]]);
        assert_eq!(a.held().1, 8000);
        let analysis = a.analyse(4500, 1024, 0).unwrap();
        assert!(analysis.waveform.contains(&0.0));
        assert!(analysis.waveform.iter().all(|v| *v <= 5.0));
    }

    #[test]
    fn bad_settings_are_refused() {
        let mut options = AnalyzerOptions::new(48000);
        options.window = 1000;
        assert!(Analyzer::new(options).is_none());
        let mut options = AnalyzerOptions::new(0);
        options.capacity = 1 << 16;
        assert!(Analyzer::new(options).is_none());
    }
}
