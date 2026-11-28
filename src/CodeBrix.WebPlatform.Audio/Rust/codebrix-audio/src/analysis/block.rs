//! Analysis of a whole decoded sound (a loaded effect or a finished block of raw samples), so that
//! a sound that is playing can be analysed at any moment of its playback, exactly as a streamed
//! track is.
//!
//! The sound's mono mix is pushed through an [`Analyzer`] whose ring holds the WHOLE sound (plus a
//! window of silence before and after it, so the first and last samples can be asked for too). The
//! push - which finds the beats - is done in steps ([`BlockAnalysis::build`]), a slice per frame,
//! so a long sound never stalls a frame; positions already pushed can be analysed at once.
//! Memory: 4 bytes per sample of the mono mix while building (the mix waiting to be pushed) and 4
//! bytes per sample of the ring afterwards.

use super::{Analysis, Analyzer, AnalyzerOptions};
use crate::pcm::mono_mix;

/// The analysis of one whole sound. See the module documentation.
///
/// ```
/// use codebrix_audio::analysis::block::BlockAnalysis;
/// use codebrix_audio::analysis::AnalyzerOptions;
///
/// // One second of a loud 1 kHz tone at 8 kHz.
/// let tone: Vec<f32> = (0..8000).map(|i| (i as f32 * std::f32::consts::TAU / 8.0).sin()).collect();
/// let mut block = BlockAnalysis::new(AnalyzerOptions::new(8000), &[tone]).unwrap();
/// while !block.build(4096) {}
/// let half_way = block.analyse(4000, 16, 8).unwrap();
/// assert!(half_way.loudness > 0.9);
/// assert!(block.analyse(8000, 16, 8).is_none(), "past the end");
/// ```
#[derive(Clone, Debug)]
pub struct BlockAnalysis {
    analyzer: Analyzer,
    pad: u64,
    frames: u64,
    pending: Vec<f32>,
    pushed: usize,
    tail_pushed: bool,
}

impl BlockAnalysis {
    /// Prepares the analysis of a sound given as one vector per channel, with the analyzer
    /// settings `options` (whose `sample_rate` must be the sound's, and whose `capacity` is
    /// replaced: the ring holds the whole sound). Nothing is analysed until [`build`](Self::build)
    /// is called. None when the settings are not usable (see [`Analyzer::new`]) or the sound is
    /// empty.
    pub fn new(mut options: AnalyzerOptions, channels: &[Vec<f32>]) -> Option<BlockAnalysis> {
        let mono = mono_mix(channels);
        if mono.is_empty() {
            return None;
        }
        let pad = options.window.max(options.onset_frame) as u64;
        // The ring holds the sound, the silence before it, and the silence the analyzer adds after
        // it when it is finished (its lookahead and a window).
        let tolerance = (options.beat_tolerance.max(0.0) * options.sample_rate as f64).round() as usize;
        let tail = options.onset_frame + 2 * options.onset_hop + tolerance + options.window;
        options.capacity = mono.len() + pad as usize + tail.max(pad as usize);
        let mut analyzer = Analyzer::new(options)?;
        analyzer.push(0, &[vec![0.0; pad as usize]]);
        Some(BlockAnalysis { analyzer, pad, frames: mono.len() as u64, pending: mono, pushed: 0, tail_pushed: false })
    }

    /// Pushes up to `max_frames` more samples into the analyzer; true once the whole sound is in.
    /// Call it again (in the next frame) until it returns true.
    pub fn build(&mut self, max_frames: usize) -> bool {
        if self.tail_pushed {
            return true;
        }
        let end = (self.pushed + max_frames.max(1)).min(self.pending.len());
        if end > self.pushed {
            let piece = self.pending[self.pushed..end].to_vec();
            self.analyzer.push(self.pad + self.pushed as u64, &[piece]);
            self.pushed = end;
        }
        if self.pushed == self.pending.len() {
            self.analyzer.finish();
            self.tail_pushed = true;
            self.pending = Vec::new();
        }
        self.tail_pushed
    }

    /// True once the whole sound has been pushed.
    pub fn is_built(&self) -> bool {
        self.tail_pushed
    }

    /// The sound's length in samples per channel.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The sound's sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.analyzer.options().sample_rate
    }

    /// The memory held, in bytes (the ring, and the mono mix while it is still being pushed).
    pub fn memory_bytes(&self) -> usize {
        (self.analyzer.options().capacity + self.pending.len()) * std::mem::size_of::<f32>()
    }

    /// The sound at sample `position` of the sound (0 = its first sample); None past its end, or
    /// while that part has not been pushed yet. The analysis's `time` is the position in seconds
    /// (the caller sets the timeline time).
    pub fn analyse(&mut self, position: u64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        if position >= self.frames {
            return None;
        }
        let analysis = self.analyzer.analyse(self.pad + position, waveform_samples, spectrum_bands)?;
        Some(analysis.retimed(position as f64 / self.sample_rate() as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clicks(rate: u32, seconds: f64, every: f64) -> Vec<f32> {
        let frames = (rate as f64 * seconds) as usize;
        let spacing = (rate as f64 * every) as usize;
        (0..frames).map(|i| if i % spacing < 40 && i > spacing / 2 { 0.9 } else { 0.001 * ((i as f32) * 0.3).sin() }).collect()
    }

    #[test]
    fn the_first_and_last_samples_can_be_analysed() {
        let sound = vec![vec![0.5f32; 3000], vec![0.5f32; 3000]];
        let mut block = BlockAnalysis::new(AnalyzerOptions::new(22050), &sound).unwrap();
        assert!(block.build(usize::MAX));
        assert!(block.analyse(0, 4, 4).is_some());
        assert!(block.analyse(2999, 4, 4).is_some());
        assert!(block.analyse(3000, 4, 4).is_none());
        assert_eq!(block.frames(), 3000);
    }

    #[test]
    fn building_in_slices_gives_the_same_answers_as_in_one_go() {
        let sound = vec![clicks(22050, 3.0, 0.5)];
        let mut whole = BlockAnalysis::new(AnalyzerOptions::new(22050), &sound).unwrap();
        whole.build(usize::MAX);
        let mut sliced = BlockAnalysis::new(AnalyzerOptions::new(22050), &sound).unwrap();
        let mut steps = 0;
        while !sliced.build(1000) {
            steps += 1;
        }
        assert!(steps > 60);
        for position in (0..66150).step_by(2205) {
            assert_eq!(whole.analyse(position, 8, 8), sliced.analyse(position, 8, 8), "{position}");
        }
    }

    #[test]
    fn a_part_already_pushed_answers_before_the_rest_is_in() {
        let sound = vec![clicks(22050, 3.0, 0.5)];
        let mut block = BlockAnalysis::new(AnalyzerOptions::new(22050), &sound).unwrap();
        block.build(30000);
        assert!(!block.is_built());
        assert!(block.analyse(10000, 4, 4).is_some());
        assert!(block.analyse(50000, 4, 4).is_none(), "not pushed yet");
        let building = block.memory_bytes();
        while !block.build(30000) {}
        assert!(block.memory_bytes() < building, "the mono mix is let go once pushed");
    }

    #[test]
    fn beats_are_found_where_the_clicks_are() {
        let rate = 22050;
        let sound = vec![clicks(rate, 4.0, 0.5)];
        let mut block = BlockAnalysis::new(AnalyzerOptions::new(rate), &sound).unwrap();
        while !block.build(4096) {}
        let near_click = (0..40).filter_map(|i| block.analyse((1.5 * rate as f64) as u64 - 600 + i * 30, 0, 0)).any(|a| a.beat);
        assert!(near_click);
        assert!(!block.analyse((1.75 * rate as f64) as u64, 0, 0).unwrap().beat);
    }

    #[test]
    fn an_empty_sound_has_no_analysis() {
        assert!(BlockAnalysis::new(AnalyzerOptions::new(8000), &[Vec::new()]).is_none());
    }
}
