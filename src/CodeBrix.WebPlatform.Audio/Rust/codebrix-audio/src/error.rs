//! The crate's error type: what went wrong, in plain words fit to show (or to log).

use std::fmt;

use crate::raw::SampleError;
use crate::track::TrackError;
use crate::vorbis::DecodeError;

/// Why an audio operation failed.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioError {
    /// The browser offers no audio (no Web Audio, or it refused to make an audio context).
    NoAudio(String),
    /// The browser could not decode the file (MP3, WAV, FLAC, ... through its own decoder).
    BrowserCouldNotDecode(String),
    /// The Ogg file could not be decoded by this crate.
    Decode(DecodeError),
    /// An Ogg file that carries something other than Vorbis (Opus, FLAC inside Ogg, video).
    UnsupportedOgg(&'static str),
    /// The samples were refused.
    Samples(SampleError),
    /// A streamed track failed.
    Track(TrackError),
    /// No sound has this name.
    UnknownSound(String),
    /// The sound's copy limit ignores new copies, and as many as it allows are playing.
    CopyLimitReached(String),
    /// No group, stream or effect chain has this name or index.
    UnknownName(String),
    /// A value the browser refuses (the text says which).
    InvalidValue(String),
    /// The browser refused an operation (the text is what it said).
    Browser(String),
    /// The file is empty.
    Empty,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::NoAudio(why) => write!(f, "this browser offers no audio output ({why})"),
            AudioError::BrowserCouldNotDecode(why) => write!(f, "the browser could not decode this sound file; use FLAC, WAV, MP3 or Ogg/Vorbis ({why})"),
            AudioError::Decode(error) => write!(f, "the Ogg/Vorbis file could not be decoded: {error}"),
            AudioError::UnsupportedOgg(what) => write!(f, "this Ogg file carries {what}, which is not supported; only Ogg/Vorbis is"),
            AudioError::Samples(error) => write!(f, "the samples were refused: {error}"),
            AudioError::Track(error) => error.fmt(f),
            AudioError::UnknownSound(name) => write!(f, "no sound is registered under the name \"{name}\""),
            AudioError::CopyLimitReached(name) => write!(f, "\"{name}\" already plays as many copies as its limit allows"),
            AudioError::UnknownName(name) => write!(f, "nothing is known under \"{name}\""),
            AudioError::InvalidValue(what) => write!(f, "the value is not usable: {what}"),
            AudioError::Browser(what) => write!(f, "the browser refused: {what}"),
            AudioError::Empty => f.write_str("the sound file is empty"),
        }
    }
}

impl std::error::Error for AudioError {}

impl From<DecodeError> for AudioError {
    fn from(error: DecodeError) -> Self {
        AudioError::Decode(error)
    }
}

impl From<SampleError> for AudioError {
    fn from(error: SampleError) -> Self {
        AudioError::Samples(error)
    }
}

impl From<TrackError> for AudioError {
    fn from(error: TrackError) -> Self {
        AudioError::Track(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_plain() {
        assert_eq!(AudioError::UnknownSound("hit".to_string()).to_string(), "no sound is registered under the name \"hit\"");
        assert!(AudioError::UnsupportedOgg("Opus").to_string().contains("only Ogg/Vorbis"));
        assert!(AudioError::from(SampleError::ZeroRate).to_string().ends_with("the sample rate is 0"));
    }
}
