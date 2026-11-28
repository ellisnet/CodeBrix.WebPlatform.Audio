//! The developer's own samples, as plain data paths into the library: a finished block of samples
//! becomes a SOUND like any decoded effect ([`SampleBlock`]), and samples pushed piece by piece
//! become a STREAM ([`RawSampleStream`]) that enters the same path as decoded Ogg/Vorbis
//! (processing hook, loops, resampling, exact scheduling, analysis - [`crate::pipeline`]).
//!
//! The PROCESSING HOOK ([`SampleProcessor`]) is the developer's own function, called on a
//! stream's samples (decoded or raw) as they are processed - the stream's schedule-ahead time
//! (about a third of a second by default) before they are heard - so a change of its parameters
//! is heard that much later, however much is held decoded ahead.
//!
//! A raw stream is fed in one of two ways: PUSHED ([`RawSampleStream`] behind the browser layer's
//! `RawStream::push`: the application hands samples over as far ahead as the stream asks), or
//! PULLED ([`SampleSource`]: the stream asks the application's source for the next samples only
//! the schedule-ahead time before they are heard, so a change the generator makes is heard as
//! soon as a hook's).
//!
//! The limit, stated: samples are produced ahead of the play position on the main thread, so this
//! is for sound rendered ahead (synthesised tones, rendered music), not for instruments that must
//! answer a key within milliseconds.

use std::fmt;

use crate::pcm::{deinterleave, PcmPiece};

/// Why samples were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleError {
    /// A sample rate of 0.
    ZeroRate,
    /// No channels, or more than [`MAX_CHANNELS`].
    ChannelCount(usize),
    /// The channels are not all of the same length.
    UnequalChannels,
    /// A sample that is not a finite number (NaN or infinite), at this channel and index.
    NotFinite {
        /// The channel.
        channel: usize,
        /// The sample's index in it.
        index: usize,
    },
}

impl fmt::Display for SampleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SampleError::ZeroRate => f.write_str("the sample rate is 0"),
            SampleError::ChannelCount(count) => write!(f, "{count} channels (1 to {MAX_CHANNELS} are allowed)"),
            SampleError::UnequalChannels => f.write_str("the channels are not all of the same length"),
            SampleError::NotFinite { channel, index } => write!(f, "sample {index} of channel {channel} is not a finite number"),
        }
    }
}

impl std::error::Error for SampleError {}

/// The most channels a block or stream may have (what browsers' audio buffers allow).
pub const MAX_CHANNELS: usize = 32;

fn check(sample_rate: u32, channels: &[Vec<f32>]) -> Result<(), SampleError> {
    if sample_rate == 0 {
        return Err(SampleError::ZeroRate);
    }
    if channels.is_empty() || channels.len() > MAX_CHANNELS {
        return Err(SampleError::ChannelCount(channels.len()));
    }
    let frames = channels[0].len();
    if channels.iter().any(|c| c.len() != frames) {
        return Err(SampleError::UnequalChannels);
    }
    for (channel, samples) in channels.iter().enumerate() {
        if let Some(index) = samples.iter().position(|v| !v.is_finite()) {
            return Err(SampleError::NotFinite { channel, index });
        }
    }
    Ok(())
}

/// A finished block of samples, to be registered as a sound (played any number of times, like a
/// decoded effect).
#[derive(Clone, Debug, PartialEq)]
pub struct SampleBlock {
    sample_rate: u32,
    channels: Vec<Vec<f32>>,
}

impl SampleBlock {
    /// A block from one vector per channel (planar), checked: a rate above 0, 1 to
    /// [`MAX_CHANNELS`] channels of equal length, finite samples.
    pub fn new(sample_rate: u32, channels: Vec<Vec<f32>>) -> Result<SampleBlock, SampleError> {
        check(sample_rate, &channels)?;
        Ok(SampleBlock { sample_rate, channels })
    }

    /// A block from interleaved samples (frame by frame); a trailing partial frame is dropped.
    pub fn from_interleaved(sample_rate: u32, channel_count: usize, samples: &[f32]) -> Result<SampleBlock, SampleError> {
        if channel_count == 0 || channel_count > MAX_CHANNELS {
            return Err(SampleError::ChannelCount(channel_count));
        }
        SampleBlock::new(sample_rate, deinterleave(samples, channel_count))
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The channels (planar).
    pub fn channels(&self) -> &[Vec<f32>] {
        &self.channels
    }

    /// The number of channels.
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    /// Samples per channel.
    pub fn frames(&self) -> usize {
        self.channels[0].len()
    }

    /// The length in seconds.
    pub fn duration_seconds(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }

    /// The memory the samples take, in bytes (what a decoded sound holds while it stays loaded).
    pub fn memory_bytes(&self) -> usize {
        self.frames() * self.channel_count() * std::mem::size_of::<f32>()
    }

    /// The block as a piece at position 0.
    pub fn into_piece(self) -> PcmPiece {
        PcmPiece::new(0, self.sample_rate, self.channels)
    }
}

/// The developer's own processing of a stream's samples as they are processed - the stream's
/// schedule-ahead time before they are heard: called once per piece, in order, with the piece's
/// track position and sample rate (after the loop cuts: what will be heard); it may change the
/// samples in place but not their number.
pub trait SampleProcessor {
    /// Processes one piece in place. `position` is the track position of its first sample.
    fn process(&mut self, position: u64, sample_rate: u32, channels: &mut [Vec<f32>]);
}

impl<F> SampleProcessor for F
where
    F: FnMut(u64, u32, &mut [Vec<f32>]),
{
    fn process(&mut self, position: u64, sample_rate: u32, channels: &mut [Vec<f32>]) {
        self(position, sample_rate, channels)
    }
}

/// The application's own source of a raw stream's samples, PULLED by the stream shortly before
/// they are heard (the schedule-ahead time): called with the stream position of the first sample
/// wanted, the stream's sample rate, and one vector per channel, each as long as the number of
/// samples wanted and filled with zeros. It writes its samples into them and returns how many it
/// wrote - fewer than asked (0 included) when it has no more: the stream then plays out what it
/// has and ends (as after `finish_input`).
pub trait SampleSource {
    /// Fills `channels` from stream position `position`; returns the samples written per channel.
    fn fill(&mut self, position: u64, sample_rate: u32, channels: &mut [Vec<f32>]) -> usize;
}

impl<F> SampleSource for F
where
    F: FnMut(u64, u32, &mut [Vec<f32>]) -> usize,
{
    fn fill(&mut self, position: u64, sample_rate: u32, channels: &mut [Vec<f32>]) -> usize {
        self(position, sample_rate, channels)
    }
}

/// Samples pushed piece by piece by the developer, given exact positions from the running count,
/// to be fed into a [`crate::pipeline::StreamPipeline`] like decoded pieces.
#[derive(Clone, Debug)]
pub struct RawSampleStream {
    sample_rate: u32,
    channel_count: usize,
    position: u64,
    ended: bool,
}

impl RawSampleStream {
    /// A stream at `sample_rate` with `channel_count` channels, starting at position 0.
    pub fn new(sample_rate: u32, channel_count: usize) -> Result<RawSampleStream, SampleError> {
        if sample_rate == 0 {
            return Err(SampleError::ZeroRate);
        }
        if channel_count == 0 || channel_count > MAX_CHANNELS {
            return Err(SampleError::ChannelCount(channel_count));
        }
        Ok(RawSampleStream { sample_rate, channel_count, position: 0, ended: false })
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The number of channels.
    pub fn channel_count(&self) -> usize {
        self.channel_count
    }

    /// The position the next piece will start at.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// True once [`finish_input`](Self::finish_input) was called.
    pub fn input_finished(&self) -> bool {
        self.ended
    }

    /// Turns the next samples (one vector per channel) into a piece at the running position.
    pub fn push(&mut self, channels: Vec<Vec<f32>>) -> Result<PcmPiece, SampleError> {
        check(self.sample_rate, &channels)?;
        if channels.len() != self.channel_count {
            return Err(SampleError::ChannelCount(channels.len()));
        }
        let piece = PcmPiece::new(self.position, self.sample_rate, channels);
        self.position = piece.end_position();
        Ok(piece)
    }

    /// As [`push`](Self::push), from interleaved samples.
    pub fn push_interleaved(&mut self, samples: &[f32]) -> Result<PcmPiece, SampleError> {
        self.push(deinterleave(samples, self.channel_count))
    }

    /// No more samples will come: what was pushed plays out, then the stream ends. (Not a stop:
    /// to silence a stream at once, stop it.)
    pub fn finish_input(&mut self) {
        self.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_checked_and_reports_its_size() {
        let block = SampleBlock::new(48000, vec![vec![0.0; 48000], vec![0.0; 48000]]).unwrap();
        assert_eq!(block.frames(), 48000);
        assert_eq!(block.duration_seconds(), 1.0);
        assert_eq!(block.memory_bytes(), 48000 * 2 * 4);
        assert_eq!(SampleBlock::new(0, vec![vec![0.0]]), Err(SampleError::ZeroRate));
        assert_eq!(SampleBlock::new(8000, vec![]), Err(SampleError::ChannelCount(0)));
        assert_eq!(SampleBlock::new(8000, vec![vec![0.0; 2], vec![0.0]]), Err(SampleError::UnequalChannels));
        assert_eq!(SampleBlock::new(8000, vec![vec![0.0, f32::NAN]]), Err(SampleError::NotFinite { channel: 0, index: 1 }));
    }

    #[test]
    fn interleaved_samples_become_channels() {
        let block = SampleBlock::from_interleaved(8000, 2, &[1.0, -1.0, 2.0, -2.0, 3.0]).unwrap();
        assert_eq!(block.channels(), &[vec![1.0, 2.0], vec![-1.0, -2.0]]);
        assert_eq!(block.into_piece().position, 0);
    }

    #[test]
    fn a_stream_gives_its_pieces_running_positions() {
        let mut stream = RawSampleStream::new(22050, 1).unwrap();
        let a = stream.push(vec![vec![0.1; 100]]).unwrap();
        let b = stream.push_interleaved(&[0.2; 50]).unwrap();
        assert_eq!((a.position, b.position, stream.position()), (0, 100, 150));
        assert_eq!(stream.push(vec![vec![0.0; 3], vec![0.0; 3]]), Err(SampleError::ChannelCount(2)));
        stream.finish_input();
        assert!(stream.input_finished());
    }

    #[test]
    fn a_closure_is_a_processor() {
        let mut gain = |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
            for channel in channels.iter_mut() {
                for v in channel.iter_mut() {
                    *v *= 0.5;
                }
            }
        };
        let mut samples = vec![vec![1.0, -1.0]];
        SampleProcessor::process(&mut gain, 0, 8000, &mut samples);
        assert_eq!(samples, vec![vec![0.5, -0.5]]);
    }
}
