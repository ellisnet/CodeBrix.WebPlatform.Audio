//! Samples as plain data: [`PcmPiece`], a run of samples with the exact position of its first
//! sample, one `Vec<f32>` per channel.
//!
//! THE LAYOUT IS PLANAR (one vector per channel, never interleaved), because that is what both
//! ends of the pipeline use: lewton decodes into one vector per channel, and the browser's audio
//! buffers are filled one channel at a time. Samples are `f32`, nominally -1..1.

/// A run of samples: one vector per channel (all of the same length), and the position of the
/// first sample.
///
/// The POSITION counts samples per channel (a "frame" of a stereo piece is one sample of each
/// channel) from the start of the track, in the piece's own sample rate. Pieces that follow each
/// other without a gap have `next.position == previous.end_position()`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PcmPiece {
    /// The position of the first sample, in samples per channel from the start of the track.
    pub position: u64,
    /// Samples per second (per channel).
    pub sample_rate: u32,
    /// One vector per channel, all of the same length. Channel order is the source's (for
    /// Ogg/Vorbis the Vorbis order: mono; left, right; ...).
    pub channels: Vec<Vec<f32>>,
}

impl PcmPiece {
    /// A piece from its parts. The channels must all have the same length (not checked here; see
    /// [`PcmPiece::is_well_formed`]).
    pub fn new(position: u64, sample_rate: u32, channels: Vec<Vec<f32>>) -> PcmPiece {
        PcmPiece { position, sample_rate, channels }
    }

    /// The number of samples per channel.
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// The number of channels.
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    /// True when the piece holds no samples.
    pub fn is_empty(&self) -> bool {
        self.frames() == 0
    }

    /// The position just after the last sample (`position + frames`).
    pub fn end_position(&self) -> u64 {
        self.position + self.frames() as u64
    }

    /// The length in seconds.
    pub fn duration_seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames() as f64 / self.sample_rate as f64
        }
    }

    /// True when there is at least one channel, every channel has the same length and the sample
    /// rate is not zero.
    pub fn is_well_formed(&self) -> bool {
        let frames = self.frames();
        self.sample_rate > 0 && !self.channels.is_empty() && self.channels.iter().all(|c| c.len() == frames)
    }

    /// Removes the first `count` samples of every channel (all of them when `count` is larger), and
    /// moves the position on by the number removed.
    pub fn trim_front(&mut self, count: usize) {
        let count = count.min(self.frames());
        if count == 0 {
            return;
        }
        for channel in &mut self.channels {
            channel.drain(..count);
        }
        self.position += count as u64;
    }

    /// Keeps at most the first `count` samples of every channel.
    pub fn truncate(&mut self, count: usize) {
        for channel in &mut self.channels {
            channel.truncate(count);
        }
    }

    /// Keeps only the samples whose positions lie in `start..end` (positions in this piece's
    /// numbering); the piece may become empty.
    pub fn keep_positions(&mut self, start: u64, end: u64) {
        let end_position = self.end_position();
        if end <= self.position || start >= end_position || end <= start {
            self.truncate(0);
            self.position = self.position.max(start.min(end_position));
            return;
        }
        if end < end_position {
            self.truncate((end - self.position) as usize);
        }
        if start > self.position {
            self.trim_front((start - self.position) as usize);
        }
    }

    /// The samples interleaved (frame by frame), for callers that need that layout.
    pub fn interleaved(&self) -> Vec<f32> {
        let frames = self.frames();
        let count = self.channels.len();
        let mut out = Vec::with_capacity(frames * count);
        for i in 0..frames {
            for channel in &self.channels {
                out.push(channel[i]);
            }
        }
        out
    }

    /// The mono mix (the mean of the channels), one value per sample.
    pub fn mono_mix(&self) -> Vec<f32> {
        mono_mix(&self.channels)
    }
}

/// The mean of the channels, sample by sample (the channels of a piece; the shortest one decides
/// the length).
pub fn mono_mix(channels: &[Vec<f32>]) -> Vec<f32> {
    match channels.len() {
        0 => Vec::new(),
        1 => channels[0].clone(),
        count => {
            let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
            let scale = 1.0 / count as f32;
            (0..frames).map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale).collect()
        }
    }
}

/// Splits interleaved samples (frame by frame) into one vector per channel. Trailing samples that
/// do not make a whole frame are dropped. `channel_count` 0 gives no channels.
pub fn deinterleave(samples: &[f32], channel_count: usize) -> Vec<Vec<f32>> {
    if channel_count == 0 {
        return Vec::new();
    }
    let frames = samples.len() / channel_count;
    let mut channels = vec![Vec::with_capacity(frames); channel_count];
    for frame in samples.chunks_exact(channel_count) {
        for (channel, value) in channels.iter_mut().zip(frame) {
            channel.push(*value);
        }
    }
    channels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece() -> PcmPiece {
        PcmPiece::new(100, 48000, vec![vec![1.0, 2.0, 3.0, 4.0], vec![-1.0, -2.0, -3.0, -4.0]])
    }

    #[test]
    fn frames_and_end_position_count_samples_per_channel() {
        let p = piece();
        assert_eq!(p.frames(), 4);
        assert_eq!(p.channel_count(), 2);
        assert_eq!(p.end_position(), 104);
        assert!(p.is_well_formed());
    }

    #[test]
    fn trim_front_moves_the_position_on() {
        let mut p = piece();
        p.trim_front(3);
        assert_eq!(p.position, 103);
        assert_eq!(p.channels, vec![vec![4.0], vec![-4.0]]);
        p.trim_front(10);
        assert!(p.is_empty());
        assert_eq!(p.position, 104);
    }

    #[test]
    fn keep_positions_cuts_both_ends() {
        let mut p = piece();
        p.keep_positions(101, 103);
        assert_eq!(p.position, 101);
        assert_eq!(p.channels[0], vec![2.0, 3.0]);
        let mut q = piece();
        q.keep_positions(200, 300);
        assert!(q.is_empty());
    }

    #[test]
    fn interleave_and_deinterleave_are_inverse() {
        let p = piece();
        let flat = p.interleaved();
        assert_eq!(flat, vec![1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0]);
        assert_eq!(deinterleave(&flat, 2), p.channels);
    }

    #[test]
    fn mono_mix_is_the_mean_of_the_channels() {
        let p = PcmPiece::new(0, 8000, vec![vec![1.0, 0.0], vec![0.0, 1.0]]);
        assert_eq!(p.mono_mix(), vec![0.5, 0.5]);
    }

    #[test]
    fn a_piece_without_channels_or_rate_is_not_well_formed() {
        assert!(!PcmPiece::new(0, 0, vec![vec![0.0]]).is_well_formed());
        assert!(!PcmPiece::new(0, 8000, vec![]).is_well_formed());
        assert!(!PcmPiece::new(0, 8000, vec![vec![0.0], vec![]]).is_well_formed());
    }
}
