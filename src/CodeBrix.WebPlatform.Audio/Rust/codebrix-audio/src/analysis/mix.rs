//! Several analyses (of the sounds heard at one moment) combined into one: the analysis of
//! "everything that is heard", or of a group of sounds.
//!
//! WHAT THE MIX IS. Each part is an analysis of one source with the gain it is heard at (its own
//! volume times its group's and the master's; 0 while muted). The combined analysis:
//! - WAVEFORM: the sum of the parts' waveforms, each times its gain, kept to -1..1.
//! - SPECTRUM and LOUDNESS: per band (and for the loudness), the parts' levels are turned back
//!   into amplitudes, scaled by their gains and added as powers (the sum for sources that are not
//!   correlated, which is the usual case), then mapped back to 0..1 on the same decibel scale. A
//!   level at the floor (0) adds nothing.
//! - BEAT: a beat when any part with a gain above 0 has one; the strength is the strongest; the
//!   last beat is the latest of the parts' last beats, the next the earliest of their next.
//!
//! What it does NOT include, by design (they happen inside the browser's audio engine, after the
//! samples this crate sees): fades in progress (the gain used is the one last set), panning and
//! positional attenuation, and the browser's built-in effects (filters, echo, reverb, compression,
//! distortion).

use super::Analysis;

/// The decibel scales the parts were made with (the analyzer's
/// [`spectrum_floor_db`](super::AnalyzerOptions::spectrum_floor_db) and
/// [`loudness_floor_db`](super::AnalyzerOptions::loudness_floor_db)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixScales {
    /// The decibels a spectrum band reads 0 at.
    pub spectrum_floor_db: f32,
    /// The decibels the loudness reads 0 at.
    pub loudness_floor_db: f32,
}

impl Default for MixScales {
    /// The analyzer's defaults: -80 dB and -60 dB.
    fn default() -> Self {
        MixScales { spectrum_floor_db: -80.0, loudness_floor_db: -60.0 }
    }
}

fn amplitude(unit: f32, floor: f32) -> f32 {
    if unit <= 0.0 {
        0.0
    } else {
        10f32.powf((unit * -floor + floor) / 20.0)
    }
}

fn unit(amplitude: f32, floor: f32) -> f32 {
    if amplitude <= 0.0 {
        return 0.0;
    }
    super::db_to_unit(20.0 * amplitude.log10(), floor)
}

fn power_sum(values: impl Iterator<Item = (f32, f32)>, floor: f32) -> f32 {
    let power: f32 = values.map(|(u, gain)| (amplitude(u, floor) * gain).powi(2)).sum();
    unit(power.sqrt(), floor)
}

/// The analysis of silence at `time`, with the lengths asked for.
pub fn silence(time: f64, waveform_samples: usize, spectrum_bands: usize) -> Analysis {
    Analysis { time, waveform: vec![0.0; waveform_samples], spectrum: vec![0.0; spectrum_bands], loudness: 0.0, beat: false, beat_strength: 0.0, last_beat_at: None, next_beat_at: None }
}

/// Combines `parts` (each an analysis and the gain it is heard at) into the analysis at `time`
/// with `waveform_samples` and `spectrum_bands` values (see the module documentation). With no
/// parts (nothing heard) it is [`silence`].
///
/// ```
/// use codebrix_audio::analysis::mix::{mix, MixScales};
/// use codebrix_audio::analysis::Analysis;
///
/// let a = Analysis { waveform: vec![0.5, -0.5], spectrum: vec![0.5], loudness: 0.5, ..Default::default() };
/// let b = Analysis { waveform: vec![0.25, 0.25], spectrum: vec![0.0], loudness: 0.0, beat: true, beat_strength: 0.4, ..Default::default() };
/// let both = mix(&[(a, 1.0), (b, 1.0)], 3.0, 2, 1, MixScales::default());
/// assert_eq!(both.waveform, vec![0.75, -0.25]);
/// assert!((both.spectrum[0] - 0.5).abs() < 1e-5, "a band at the floor adds nothing");
/// assert!(both.beat && both.beat_strength == 0.4);
/// ```
pub fn mix(parts: &[(Analysis, f32)], time: f64, waveform_samples: usize, spectrum_bands: usize, scales: MixScales) -> Analysis {
    let heard: Vec<&(Analysis, f32)> = parts.iter().filter(|(_, gain)| gain.is_finite() && *gain > 0.0).collect();
    if heard.is_empty() {
        return silence(time, waveform_samples, spectrum_bands);
    }
    let waveform = (0..waveform_samples)
        .map(|i| heard.iter().map(|(a, gain)| a.waveform.get(i).copied().unwrap_or(0.0) * gain).sum::<f32>().clamp(-1.0, 1.0))
        .collect();
    let spectrum = (0..spectrum_bands).map(|b| power_sum(heard.iter().map(|(a, gain)| (a.spectrum.get(b).copied().unwrap_or(0.0), *gain)), scales.spectrum_floor_db)).collect();
    let loudness = power_sum(heard.iter().map(|(a, gain)| (a.loudness, *gain)), scales.loudness_floor_db);
    let beat_strength = heard.iter().filter(|(a, _)| a.beat).map(|(a, _)| a.beat_strength).fold(None, |best: Option<f32>, s| Some(best.map_or(s, |b| b.max(s))));
    let last_beat_at = heard.iter().filter_map(|(a, _)| a.last_beat_at).fold(None, |best: Option<f64>, t| Some(best.map_or(t, |b| b.max(t))));
    let next_beat_at = heard.iter().filter_map(|(a, _)| a.next_beat_at).fold(None, |best: Option<f64>, t| Some(best.map_or(t, |b| b.min(t))));
    Analysis { time, waveform, spectrum, loudness, beat: beat_strength.is_some(), beat_strength: beat_strength.unwrap_or(0.0), last_beat_at, next_beat_at }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(level: f32) -> Analysis {
        Analysis { waveform: vec![0.6, -0.6], spectrum: vec![level, 0.0], loudness: level, ..Default::default() }
    }

    #[test]
    fn nothing_heard_is_silence() {
        let none = mix(&[], 2.0, 3, 2, MixScales::default());
        assert_eq!(none, silence(2.0, 3, 2));
        let muted = mix(&[(part(0.9), 0.0)], 2.0, 3, 2, MixScales::default());
        assert_eq!(muted.loudness, 0.0);
    }

    #[test]
    fn one_part_at_full_gain_is_unchanged() {
        let one = mix(&[(part(0.7), 1.0)], 1.0, 2, 2, MixScales::default());
        assert!((one.loudness - 0.7).abs() < 1e-5);
        assert!((one.spectrum[0] - 0.7).abs() < 1e-5);
        assert_eq!(one.spectrum[1], 0.0);
        assert_eq!(one.waveform, vec![0.6, -0.6]);
    }

    #[test]
    fn two_equal_parts_add_three_decibels() {
        let scales = MixScales::default();
        let two = mix(&[(part(0.5), 1.0), (part(0.5), 1.0)], 1.0, 2, 1, scales);
        let three_db = 3.0103 / -scales.loudness_floor_db;
        assert!((two.loudness - (0.5 + three_db)).abs() < 1e-4, "{}", two.loudness);
        assert_eq!(two.waveform, vec![1.0, -1.0], "kept to -1..1");
    }

    #[test]
    fn a_gain_lowers_the_level_by_its_decibels() {
        let scales = MixScales::default();
        let half = mix(&[(part(0.8), 0.5)], 1.0, 0, 1, scales);
        let minus_six = 6.0206 / -scales.loudness_floor_db;
        assert!((half.loudness - (0.8 - minus_six)).abs() < 1e-4);
    }

    #[test]
    fn the_strongest_beat_counts() {
        let mut a = part(0.5);
        a.beat = true;
        a.beat_strength = 0.3;
        let mut b = part(0.5);
        b.beat = true;
        b.beat_strength = 0.8;
        let both = mix(&[(a, 1.0), (b, 0.2)], 0.0, 0, 0, MixScales::default());
        assert!(both.beat);
        assert_eq!(both.beat_strength, 0.8);
    }
}
