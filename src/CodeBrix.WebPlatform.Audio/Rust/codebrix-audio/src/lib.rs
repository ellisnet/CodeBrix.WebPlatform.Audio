//! # codebrix-audio
//!
//! Sound for CodeBrix.WebPlatform frontends: pre-recorded files (FLAC, WAV, MP3 through the
//! browser's decoder; Ogg/Vorbis always through this crate's own) and the application's own
//! samples, played through the browser's Web Audio engine at exact times on ONE timeline shared
//! with the picture, with streaming and seeking of long tracks, gapless loops, mixing groups and
//! fades, positional sound, the browser's built-in effects and analysis for visualizers.
//!
//! TWO PARTS.
//!
//! - [`browser`] (see its documentation for the API by task): the engine - one audio context, the
//!   shared timeline on it, loaded sounds, streams, the mixing graph - registered as the platform's
//!   clock and sound providers (`codebrix_webplatform::timeline`). No JavaScript of ours: web-sys
//!   only. It compiles for every target; outside a browser its engine plays nothing.
//! - Everything else is browser-free plain Rust, tested on the host. Every decision the engine
//!   makes that can be made without a browser is made here:
//!
//! - [`format`](mod@format): which decoder a file goes to, from its first bytes (Ogg here; MP3,
//!   WAV, FLAC and the rest to the browser).
//! - [`vorbis`]: Ogg/Vorbis PUSH decoding with lewton - bytes in as they arrive, samples out with
//!   exact sample positions, a slice at a time ([`vorbis::VorbisStreamDecoder`]).
//! - [`ogg_pages`]: finding and checking Ogg pages in bytes that start anywhere.
//! - [`seek`]: the seek planner over ranged reads, as a state machine with no I/O
//!   ([`seek::SeekPlanner`]): it asks for byte ranges, the caller fetches them.
//! - [`track`]: one streamed track end to end - the REQUEST PROTOCOL with the application
//!   ([`track::TrackRequest`]: fetch a range, stream from an offset, cancel), the decoders of each
//!   loop pass, seeking, and the pipeline.
//! - [`resample`]: a continuous windowed-sinc resampler whose state carries across pieces.
//! - [`schedule`]: the scheduling ledger - exact start positions from the running sample count,
//!   buffering ahead, discard as played, underruns and their two policies.
//! - [`looping`]: whole-track loops and loop sections for streamed tracks, with the "request the
//!   start early" event.
//! - [`timeline`]: the ONE continuous timeline as pure arithmetic (frame time before audio starts,
//!   the hand-over to the audio clock, pause, resume, seek, rate, time as heard).
//! - [`analysis`]: waveform, spectrum, loudness and beats from a short window of decoded
//!   samples, with its own FFT ([`analysis::fft`]); a whole sound's analysis
//!   ([`analysis::block`]); several analyses combined into what is heard ([`analysis::mix`]).
//! - [`raw`]: the developer's own samples - a finished block as a sound, or a stream pushed piece
//!   by piece - and the processing hook.
//! - [`pipeline`]: one streamed track's path: processing hook, loop cuts, resampler, ledger and
//!   analysis, fed by the decoder or by raw samples.
//! - [`mixing`]: mixing state as plain logic (groups, volumes, mute, master, the copy limit,
//!   fades, pan), for the browser's audio nodes to carry out.
//! - [`playback`]: the timing of a loaded sound's copies (loops, ends, late starts).
//! - [`speed`]: the speed of one playing copy (pitch follows speed), changed while it plays.
//! - [`effects`]: the browser's built-in effects as data, and their parameters.
//! - [`declick`]: cutting sound without a click - the fades every cut and every return gets, and
//!   the output gate around the browser's hard stop (the pause), without moving the timeline.
//! - [`spatial`]: positional sound as numbers (right-handed, +Y up, -Z forward, metres).
//! - [`pcm`]: [`pcm::PcmPiece`], the one sample type (planar `f32`, one vector per channel).
//! - [`error`]: [`AudioError`], every failure in plain words.
//!
//! The crate never fetches: the application downloads (with the platform's generated client) and
//! hands over the bytes.

#![warn(missing_docs)]

pub mod analysis;
pub mod browser;
pub mod declick;
pub mod effects;
pub mod error;
pub mod format;
pub mod looping;
pub mod mixing;
pub mod ogg_pages;
pub mod pcm;
pub mod pipeline;
mod platform;
pub mod playback;
pub mod raw;
pub mod resample;
pub mod schedule;
pub mod seek;
pub mod spatial;
pub mod speed;
pub mod timeline;
pub mod track;
pub mod vorbis;

#[cfg(test)]
mod test_files;

#[cfg(test)]
mod test_memory;

pub use error::AudioError;
pub use pcm::PcmPiece;
