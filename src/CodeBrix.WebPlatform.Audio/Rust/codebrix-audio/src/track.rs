//! One streamed track, end to end and still browser-free: the REQUEST PROTOCOL with the
//! application (which bytes to fetch, which to stream), the decoders of each loop pass, the seek
//! planner, and the [`StreamPipeline`] that turns the samples into exactly timed pieces.
//!
//! - [`OggTrack`]: an Ogg/Vorbis file the APPLICATION downloads. This crate never fetches: the
//!   track says what it needs as [`TrackRequest`]s ([`OggTrack::take_requests`]) and the
//!   application answers each one through its generated client functions, handing the bytes back
//!   ([`OggTrack::provide_range`], [`OggTrack::push_bytes`], [`OggTrack::end_of_bytes`]).
//! - [`RawTrack`]: samples the application makes itself, pushed piece by piece.
//!
//! Both are driven by one call per frame, `update(play_time, keep_going)`, which decodes (in
//! slices, while `keep_going` allows - the browser layer checks its time budget there), and
//! returns the pieces due for scheduling as [`TrackPiece`]s. The browser layer
//! (`codebrix_audio::browser`) owns these and turns the pieces into audio buffers; an application
//! normally uses them through it.
//!
//! # The request protocol
//!
//! | request | the application calls | then hands back |
//! |---|---|---|
//! | [`TrackRequest::FetchRange`] | `<name>_range(.., range)` (a CanSeek file) | [`OggTrack::provide_range`] with the `FilePart` |
//! | [`TrackRequest::StreamFrom`] | `<name>_stream_from(.., offset)`, or `<name>_stream(..)` when `offset` is 0 | the answer's ETag to [`OggTrack::stream_answered`], every piece to [`OggTrack::push_bytes`], then [`OggTrack::end_of_bytes`] |
//! | [`TrackRequest::Cancel`] | drops that download (stops reading its stream) | nothing |
//!
//! A FILE THAT CHANGES ON THE SERVER. Every answer's ETag is compared with the one the track
//! learned first (the ranged reads' through the seek planner, a download's through
//! [`OggTrack::stream_answered`]), across seeks, loop passes and downloads. A seek or a start
//! that meets a new ETag before any of its samples is decoded plans again from the start of the
//! file (twice at most); a download that meets one while the track plays fails the track with
//! [`SeekError::FileChanged`] ("the file changed between two requests") instead of decoding bytes
//! of another file at the old offsets.
//!
//! Requests carry an id; answers name it. An answer for a request that is no longer wanted (after
//! a seek, or a loop pass that is complete) is ignored, and [`OggTrack::push_bytes`] says so by
//! returning false, so the application can stop that download.
//!
//! A track whose file is NOT seekable (served without `[WireFile(CanSeek = true)]`) only ever
//! asks for `StreamFrom { offset: 0 }`: seeking, and every loop pass, stream the file from its
//! start again and decode up to the wanted sample (slow for a far target; nothing is kept - the
//! library discards a streamed track as it plays). A seekable file asks for ranges first (the
//! start of the file for the headers, its end for the length, and a few probes to find the page
//! to start from - see [`crate::seek`]), then reads on from the page found.
//!
//! READING ON IN BOUNDED PARTS. How a seekable file of known size is read on from there - for
//! playing in order, after a start, a seek or at each loop pass - is [`SequentialReads`]:
//! - [`SequentialReads::Spans`] (THE DEFAULT): ranged reads ([`TrackRequest::FetchRange`] with a
//!   [`ByteRange::Span`]) of `span` bytes, one after the other, ONE AT A TIME per pass, the next
//!   asked for only while fewer than `budget` bytes wait undecoded (or the decoder holds less
//!   than a whole page) - so never more than `budget` (or one page) plus one span is fetched
//!   ahead of the decoder, whatever the network does. The first read of a start, a seek or a
//!   pass asks for [`FIRST_READ_SPAN`] only and each one after it for twice the one before, so
//!   that playing begins as soon as on a download even on a slow connection. The spans cover
//!   the file from the page found to its last byte exactly (no gap, no overlap); a seek or a
//!   completed loop pass cancels the one outstanding ([`TrackRequest::Cancel`]). They are
//!   answered like any ranged read ([`OggTrack::provide_range`]).
//! - [`SequentialReads::OpenEnded`]: one open-ended download per pass
//!   ([`TrackRequest::StreamFrom`] from the page found), as before this setting existed. A
//!   browser does NOT hold such a download back while its reader does (measured in Chrome: the
//!   whole rest of a 10 MB file arrived 5 ms after it was asked for), so this downloads the rest
//!   of the file at once, again at every seek and loop pass. For an application that wants that.
//!
//! A file that is not seekable (or whose size is not known) is always read open-ended.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;

use crate::analysis::Analysis;
use crate::looping::{FeedEvent, LoopMode};
use crate::pcm::PcmPiece;
use crate::pipeline::{PipelineEvent, PipelineOptions, StreamPipeline};
use crate::raw::{RawSampleStream, SampleError, SampleProcessor, SampleSource};
use crate::resample::{ResampleError, ResampleQuality};
use crate::schedule::{BufferState, LedgerEvent, LedgerOptions, ScheduledPiece, UnderrunPolicy};
use crate::seek::{ByteRange, SeekError, SeekOptions, SeekPlan, SeekPlanner, SeekStep, SeekTarget, TrackLayout};
use crate::vorbis::{DecodeError, DecoderState, HeaderPackets, VorbisHeaders, VorbisStreamDecoder};

/// The id of one request; answers name it.
pub type RequestId = u64;

/// Something the application must do for a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackRequest {
    /// Fetch these bytes with a ranged read (`<name>_range`, a CanSeek file) and hand the answer
    /// to [`OggTrack::provide_range`] with this id.
    FetchRange {
        /// The request's id.
        id: RequestId,
        /// The bytes wanted (the same shapes as the platform client's `ByteRange`).
        range: ByteRange,
    },
    /// Stream the file from `offset` (`<name>_stream_from(.., offset)`; `<name>_stream(..)` when
    /// `offset` is 0) and hand every piece to [`OggTrack::push_bytes`] with this id, then call
    /// [`OggTrack::end_of_bytes`].
    StreamFrom {
        /// The request's id.
        id: RequestId,
        /// The offset in the file of the first byte wanted.
        offset: u64,
    },
    /// The download for this request is no longer needed: stop it.
    Cancel {
        /// The id of the request whose download can stop.
        id: RequestId,
    },
}

/// The size of one bounded read of [`SequentialReads::Spans`] by default (256 KiB), and the
/// default undecoded-bytes budget: a second or two of a loud stereo track at 160 kbit/s, more of a
/// quiet one, against the 4 s held decoded ahead by default.
pub const DEFAULT_READ_SPAN: u64 = 256 * 1024;

/// The first bounded read after a start, a seek or a loop pass's beginning asks for at most this
/// (16 KiB), and each one after it for twice the one before, up to the span: so that playing
/// begins as soon as on a download, also on a slow connection (a ranged answer is handed over
/// whole).
pub const FIRST_READ_SPAN: u64 = 16 * 1024;

/// The longest an Ogg page can be, in bytes (a 27-byte header, 255 lacing values, 255 segments
/// of 255 bytes).
pub const LONGEST_OGG_PAGE: u64 = 27 + 255 + 255 * 255;

/// The smallest span [`SequentialReads::Spans`] reads (smaller values are raised to it).
pub const SMALLEST_READ_SPAN: u64 = 4096;

/// How a SEEKABLE file of known size is read on from where its playing starts - after a start,
/// a seek, and at each loop pass (see the module documentation, READING ON IN BOUNDED PARTS). A
/// file that is not seekable, or whose size is not known, is always read
/// [`OpenEnded`](SequentialReads::OpenEnded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequentialReads {
    /// Bounded ranged reads (the default, [`DEFAULT_READ_SPAN`] for both numbers): spans of
    /// `span` bytes ([`TrackRequest::FetchRange`] with [`ByteRange::Span`]) - the first of a start,
    /// a seek or a loop pass [`FIRST_READ_SPAN`], each after it twice the one before up to
    /// `span` -, one outstanding at a time per pass, the next asked for only while fewer than `budget` bytes of the earlier ones
    /// wait undecoded - or while the decoder holds less than a whole Ogg page (a page can be up to
    /// [`LONGEST_OGG_PAGE`] bytes, more than a small budget). So at most `budget` (or one page,
    /// when that is longer) plus one span is ever fetched ahead of the decoder.
    Spans {
        /// The bytes one ranged read asks for (at least [`SMALLEST_READ_SPAN`]).
        span: u64,
        /// The undecoded bytes below which the next span is asked for.
        budget: u64,
    },
    /// One open-ended download per pass ([`TrackRequest::StreamFrom`]), answered with
    /// [`OggTrack::push_bytes`] and [`OggTrack::end_of_bytes`]. A browser fetches such a download
    /// at full speed whatever its reader does, so the rest of the file is downloaded at once.
    OpenEnded,
}

impl Default for SequentialReads {
    /// Spans of 256 KiB, the next asked for below 256 KiB undecoded.
    fn default() -> Self {
        SequentialReads::Spans { span: DEFAULT_READ_SPAN, budget: DEFAULT_READ_SPAN }
    }
}

/// The bounded reads of one pass: the file read on in spans ([`SequentialReads::Spans`]).
struct SpanReader {
    /// The offset of the next byte to ask for.
    next: u64,
    /// The size of the file (the last span ends there).
    end: u64,
    span: u64,
    budget: u64,
    /// The size of the next span (growing from [`FIRST_READ_SPAN`] to `span`).
    current: u64,
    /// The span asked for and not answered yet.
    outstanding: Option<RequestId>,
}

/// When a track's first sample is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrackStart {
    /// At this timeline time (seconds): the track is PLACED ON THE TIMELINE - the sample heard at
    /// timeline time `T` is the track's sample for `T` (its start position plus `T` minus this
    /// time). A time that has passed by the moment the first samples are ready makes the track
    /// join in position (the part already late is skipped) - or, under
    /// [`UnderrunPolicy::WaitForTrack`], the timeline waits for it. The placement holds across
    /// the start of audio (a track placed before the first click joins in position when audio
    /// starts, or waits for its time: see [`OggTrack::audio_started`]) and across timeline seeks
    /// ([`OggTrack::place_on_timeline`]).
    At(f64),
    /// As soon as the first samples are ready (plus [`TrackOptions::ready_lead`]). A track asked
    /// for before audio starts begins when audio starts; from its first sample on it is placed
    /// on the timeline like [`TrackStart::At`] that time.
    WhenReady,
}

/// How a streamed track loops, in seconds of the track.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TrackLoop {
    /// Plays once.
    #[default]
    Off,
    /// The whole track repeats.
    WholeTrack,
    /// The track plays from its start to `end`, then the part from `start` to `end` repeats (an
    /// intro that plays once, then a loop section).
    Section {
        /// The loop start, in seconds from the start of the track.
        start: f64,
        /// The loop end, in seconds (after `start`).
        end: f64,
    },
}

impl TrackLoop {
    /// The loop in samples of a track at `sample_rate`.
    pub fn to_mode(self, sample_rate: u32) -> LoopMode {
        let sample = |seconds: f64| (seconds.max(0.0) * sample_rate as f64).round() as u64;
        match self {
            TrackLoop::Off => LoopMode::Off,
            TrackLoop::WholeTrack => LoopMode::WholeTrack,
            TrackLoop::Section { start, end } => {
                let (start, end) = (sample(start), sample(end));
                if end > start {
                    LoopMode::Section { start, end }
                } else {
                    LoopMode::Off
                }
            }
        }
    }

    /// Where the track is after playing `elapsed` seconds from its start, with this loop
    /// (`duration` is the track's length when known; a whole-track loop of unknown length is
    /// taken not to have wrapped).
    ///
    /// ```
    /// use codebrix_audio::track::TrackLoop;
    ///
    /// let section = TrackLoop::Section { start: 10.0, end: 30.0 };
    /// assert_eq!(section.position_after(25.0, Some(40.0)), 25.0);
    /// assert_eq!(section.position_after(35.0, Some(40.0)), 15.0);
    /// assert_eq!(TrackLoop::WholeTrack.position_after(95.0, Some(40.0)), 15.0);
    /// ```
    pub fn position_after(self, elapsed: f64, duration: Option<f64>) -> f64 {
        let elapsed = elapsed.max(0.0);
        match self {
            TrackLoop::Off => elapsed,
            TrackLoop::WholeTrack => match duration {
                Some(d) if d > 0.0 => elapsed % d,
                _ => elapsed,
            },
            TrackLoop::Section { start, end } if end > start && elapsed >= end => start + (elapsed - end) % (end - start),
            TrackLoop::Section { .. } => elapsed,
        }
    }
}

/// A track's settings. Times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackOptions {
    /// How much to HOLD ahead of the play position: decoded audio for an Ogg/Vorbis track (the
    /// protection against a slow network), samples asked for from the application for a pushed
    /// raw track. Default 4 s.
    pub buffer_ahead: f64,
    /// How long before it is heard a piece is PROCESSED - the processing hook, the resampler,
    /// the analysis - and handed over for scheduling: a hook's (or a pulled source's) change is
    /// heard about this soon. Default 0.3 s ([`crate::schedule::DEFAULT_SCHEDULE_AHEAD`]); set it
    /// to `buffer_ahead` for the long value (the most protection against a stall of the page's
    /// main thread; a stall longer than this is an underrun).
    pub schedule_ahead: f64,
    /// What happens when the track runs out of samples.
    pub underrun: UnderrunPolicy,
    /// Under [`UnderrunPolicy::RunOn`], the least time between the play position and a late
    /// piece's first sample.
    pub start_margin: f64,
    /// Under [`UnderrunPolicy::WaitForTrack`], the queue length below which the timeline waits.
    pub wait_below: f64,
    /// Under [`UnderrunPolicy::WaitForTrack`], the queue length at which it may go on.
    pub resume_at: f64,
    /// The resampler's quality (to the output rate).
    pub quality: ResampleQuality,
    /// How the track loops.
    pub looping: TrackLoop,
    /// How long before the loop end the next pass is asked for (more than the buffer-ahead amount
    /// plus the time a seek takes).
    pub loop_lead: f64,
    /// Whether the track keeps the short window of samples analysis needs.
    pub analysis: bool,
    /// With [`TrackStart::WhenReady`]: how long after the first samples are ready the track is
    /// heard (time to schedule them).
    pub ready_lead: f64,
    /// How much audio one decoding slice produces at most.
    pub decode_slice: f64,
    /// For a seekable file played from its start: read the end of the file first (one small
    /// ranged read), so the track's length is known at once (and a whole-track loop can ask for
    /// the next pass early).
    pub learn_length: bool,
    /// The seek planner's range sizes.
    pub seek: SeekOptions,
}

impl Default for TrackOptions {
    /// 4 s held ahead, processed and handed over 0.3 s before due, run on after an underrun (20 ms margin; wait
    /// below 0.1 s and resume at 1 s under the waiting policy), balanced resampling, no loop, a
    /// loop lead of 8 s, analysis on, a ready lead of 0.1 s, slices of 0.1 s, the length learned
    /// first, the seek planner's default ranges.
    fn default() -> Self {
        let ledger = LedgerOptions::new(48000);
        TrackOptions {
            buffer_ahead: ledger.buffer_ahead,
            schedule_ahead: ledger.schedule_ahead,
            underrun: ledger.policy,
            start_margin: ledger.start_margin,
            wait_below: ledger.wait_below,
            resume_at: ledger.resume_at,
            quality: ResampleQuality::Balanced,
            looping: TrackLoop::Off,
            loop_lead: 8.0,
            analysis: true,
            ready_lead: 0.1,
            decode_slice: 0.1,
            learn_length: true,
            seek: SeekOptions::default(),
        }
    }
}

impl TrackOptions {
    fn pipeline_options(&self, output_rate: u32, source_rate: u32) -> PipelineOptions {
        let mut options = PipelineOptions::new(output_rate);
        options.ledger.buffer_ahead = self.buffer_ahead;
        options.ledger.schedule_ahead = self.schedule_ahead;
        options.ledger.policy = self.underrun;
        options.ledger.start_margin = self.start_margin;
        options.ledger.wait_below = self.wait_below;
        options.ledger.resume_at = self.resume_at;
        options.quality = self.quality;
        options.loop_mode = self.looping.to_mode(source_rate);
        options.loop_lead = self.loop_lead;
        if !self.analysis {
            options.analysis = None;
        }
        options
    }
}

/// Why a track cannot play.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackError {
    /// The bytes could not be decoded (not Ogg, not Vorbis, damaged, chained).
    Decode(DecodeError),
    /// A seek could not be planned.
    Seek(SeekError),
    /// The sample rates cannot be converted.
    Resample(ResampleError),
    /// Raw samples were refused.
    Samples(SampleError),
    /// A seekable track was answered without the size of the whole file.
    UnknownSize,
}

impl fmt::Display for TrackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrackError::Decode(error) => write!(f, "the track cannot be decoded: {error}"),
            TrackError::Seek(error) => write!(f, "the track cannot be positioned: {error}"),
            TrackError::Resample(error) => write!(f, "the track's sample rate cannot be converted: {error}"),
            TrackError::Samples(error) => write!(f, "the samples were refused: {error}"),
            TrackError::UnknownSize => f.write_str("the size of the file is not known, so it cannot be read in parts"),
        }
    }
}

impl std::error::Error for TrackError {}

/// Something that happened to a track, for the application to show or act on.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackEvent {
    /// The headers are read: the track's sample rate and channel count are known.
    Ready {
        /// Samples per second.
        sample_rate: u32,
        /// Channels.
        channels: usize,
    },
    /// The track's length is known, in seconds.
    LengthKnown(f64),
    /// The track ran out of samples at this timeline time (a slow download or decode).
    Underrun {
        /// The timeline time at which it went silent.
        at: f64,
    },
    /// Samples are queued again; `skipped` seconds were too late and were skipped.
    Recovered {
        /// Seconds of the track skipped.
        skipped: f64,
    },
    /// [`UnderrunPolicy::WaitForTrack`]: the timeline must wait for this track.
    TimelineMustWait,
    /// [`UnderrunPolicy::WaitForTrack`]: the timeline may go on.
    TimelineMayResume,
    /// A new pass of the loop began.
    LoopPassStarted {
        /// The number of the pass (1 for the first repeat).
        pass: u32,
    },
    /// The track has played to its end.
    Ended,
    /// The track stopped with an error.
    Failed(TrackError),
}

/// Where a track stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackState {
    /// Waiting for bytes or the first samples.
    Loading,
    /// Samples are queued at the play position.
    Playing,
    /// Out of samples (an underrun); silent until they arrive.
    Starved,
    /// The timeline is asked to wait for this track.
    Waiting,
    /// Played to its end, or stopped.
    Ended,
    /// Stopped by an error.
    Failed,
}

/// A piece due for scheduling: a [`ScheduledPiece`] and the GENERATION of the pipeline it comes
/// from (a seek starts a new generation; ids count again in each).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackPiece {
    /// The pipeline generation (0 for the first; one more after each seek).
    pub generation: u32,
    /// The piece, its samples at the output rate and its timeline time.
    pub piece: ScheduledPiece,
}

/// What a seek cuts: pieces of `generation` and earlier must not be heard from timeline time `at`
/// on (stop those playing at `at`, drop those that start later).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeekCut {
    /// The last generation of the old position.
    pub generation: u32,
    /// The timeline time from which the old position is no longer heard.
    pub at: f64,
}

/// The pipeline of a track and what it is built from, shared by both kinds of track.
struct Slot {
    options: TrackOptions,
    output_rate: u32,
    start: TrackStart,
    generation: u32,
    /// Source rate and channels, once known.
    format: Option<(u32, usize)>,
    start_position: u64,
    track_end: Option<u64>,
    pipeline: Option<StreamPipeline>,
    /// Samples not yet in the pipeline (before it exists, and those it has not taken yet: see
    /// [`FEED_PER_UPDATE`]), in order.
    waiting: VecDeque<(u32, PcmPiece)>,
    finished_passes: Vec<u32>,
    processor: Option<Box<dyn SampleProcessor>>,
    pre_wait: bool,
    /// Whether the timeline was last reported as having to wait for the track.
    reported_wait: bool,
    /// The start time of a generation whose pipeline was let go (it ended or failed).
    played_start: Option<f64>,
    /// The play time of the last update that fed the pipeline.
    last_feed: Option<f64>,
    /// The least time ahead (seconds) the pipeline processes and hands over, beyond the
    /// schedule-ahead time (the browser layer raises it while updates come far apart).
    least_ahead: f64,
}

impl Slot {
    fn new(options: TrackOptions, output_rate: u32, start: TrackStart) -> Slot {
        Slot {
            options,
            output_rate,
            start,
            generation: 0,
            format: None,
            start_position: 0,
            track_end: None,
            pipeline: None,
            waiting: VecDeque::new(),
            finished_passes: Vec::new(),
            processor: None,
            pre_wait: false,
            reported_wait: false,
            played_start: None,
            last_feed: None,
            least_ahead: 0.0,
        }
    }

    /// Lets go of everything the generation held for playing - the pipeline with its resampler,
    /// ledger, loop feed and analysis ring, and samples waiting for it - once it has ended or
    /// failed. What a replay needs stays: the settings, the format, the length, the hook and the
    /// start time (for following a timeline seek).
    fn let_go(&mut self) {
        if let Some(mut pipeline) = self.pipeline.take() {
            self.played_start = Some(pipeline.ledger().start_time());
            if self.processor.is_none() {
                self.processor = pipeline.take_processor();
            }
        }
        self.waiting = VecDeque::new();
        self.finished_passes = Vec::new();
    }

    fn reset(&mut self, start: TrackStart, start_position: u64) {
        if let Some(mut pipeline) = self.pipeline.take() {
            if self.processor.is_none() {
                self.processor = pipeline.take_processor();
            }
        }
        self.played_start = None;
        self.last_feed = None;
        self.generation += 1;
        self.start = start;
        self.start_position = start_position;
        self.waiting.clear();
        self.finished_passes.clear();
        self.pre_wait = false;
    }

    fn current_pass(&self) -> u32 {
        self.pipeline.as_ref().map_or(0, |p| p.feed().pass())
    }

    fn set_track_end(&mut self, end: u64) {
        self.track_end = Some(end);
        if let Some(pipeline) = self.pipeline.as_mut() {
            pipeline.feed_mut().set_track_end(end);
        }
    }

    fn push(&mut self, pass: u32, piece: PcmPiece) {
        match self.pipeline.as_mut() {
            Some(pipeline) if self.waiting.is_empty() => pipeline.push(pass, piece),
            _ => self.waiting.push_back((pass, piece)),
        }
    }

    fn source_finished(&mut self, pass: u32) {
        match self.pipeline.as_mut() {
            Some(pipeline) if self.waiting.is_empty() => pipeline.source_finished(pass),
            _ => self.finished_passes.push(pass),
        }
    }

    /// Hands waiting samples to the pipeline at `play_time`: at most [`FEED_PER_UPDATE`] seconds of
    /// them, or twice the time since the last update when that is more (updates far apart - a
    /// hidden page's timer - still keep up); the ends of passes once nothing waits before them.
    fn feed_waiting(&mut self, play_time: f64) {
        let Some(pipeline) = self.pipeline.as_mut() else {
            return;
        };
        let since = self.last_feed.map_or(0.0, |last| (play_time - last).max(0.0));
        self.last_feed = Some(play_time);
        let limit = (FEED_PER_UPDATE.max(2.0 * since) * pipeline.source_rate() as f64).ceil() as usize;
        let mut moved = 0;
        while moved < limit {
            let Some((pass, piece)) = self.waiting.pop_front() else {
                break;
            };
            moved += piece.frames();
            pipeline.push(pass, piece);
        }
        if self.waiting.is_empty() {
            for pass in self.finished_passes.drain(..) {
                pipeline.source_finished(pass);
            }
        }
    }

    fn waiting_seconds(&self) -> f64 {
        let held: usize = self.waiting.iter().map(|(_, p)| p.frames()).sum();
        self.format.map_or(0.0, |(rate, _)| held as f64 / rate as f64)
    }

    /// Seconds held and processed ahead of `play_time` (samples waiting for the pipeline, held
    /// in it, and processed).
    fn queued_ahead(&self, play_time: f64) -> f64 {
        self.waiting_seconds() + self.pipeline.as_ref().map_or(0.0, |p| p.ahead(play_time))
    }

    /// Seconds processed (hook, resampler) ahead of `play_time`.
    fn processed_ahead(&self, play_time: f64) -> f64 {
        self.pipeline.as_ref().map_or(0.0, |p| p.ledger().queued_ahead(play_time))
    }

    /// Gives up waiting for good (see [`OggTrack::give_up_waiting`]).
    fn give_up_waiting(&mut self, play_time: f64, events: &mut Vec<TrackEvent>) {
        if self.options.underrun != UnderrunPolicy::WaitForTrack {
            return;
        }
        self.options.underrun = UnderrunPolicy::RunOn;
        self.pre_wait = false;
        if let Some(pipeline) = self.pipeline.as_mut() {
            pipeline.ledger_mut().give_up_waiting();
        }
        self.report_waiting(play_time, events);
    }

    fn wants_more(&self, play_time: f64) -> bool {
        match self.pipeline.as_ref() {
            Some(pipeline) => pipeline.wants_more(play_time) && self.queued_ahead(play_time) < self.options.buffer_ahead,
            None => self.queued_ahead(play_time) < self.options.buffer_ahead,
        }
    }

    /// Makes the pipeline once its format is known and it may start: at once for a fixed start
    /// time, at the first samples for a start when ready.
    fn ensure_pipeline(&mut self, play_time: f64) -> Result<(), TrackError> {
        if self.pipeline.is_some() {
            return Ok(());
        }
        let Some((rate, channels)) = self.format else {
            return Ok(());
        };
        let start_time = match self.start {
            TrackStart::At(time) => time,
            TrackStart::WhenReady if self.waiting.is_empty() && self.finished_passes.is_empty() => return Ok(()),
            TrackStart::WhenReady => play_time + self.options.ready_lead.max(0.0),
        };
        let options = self.options.pipeline_options(self.output_rate, rate);
        let mut pipeline = StreamPipeline::new(options, rate, channels, start_time, self.start_position, self.track_end).map_err(TrackError::Resample)?;
        pipeline.set_processor(self.processor.take());
        self.pipeline = Some(pipeline);
        self.feed_waiting(play_time);
        Ok(())
    }

    fn update(&mut self, play_time: f64, events: &mut Vec<TrackEvent>, mut feed: impl FnMut(FeedEvent)) -> Result<Vec<TrackPiece>, TrackError> {
        let made = self.pipeline.is_none();
        self.ensure_pipeline(play_time)?;
        if !made {
            self.feed_waiting(play_time);
        }
        let waiting_for_start = self.options.underrun == UnderrunPolicy::WaitForTrack
            && match (self.pipeline.as_ref(), self.start) {
                (None, TrackStart::At(time)) => play_time + self.options.wait_below >= time,
                _ => false,
            };
        self.pre_wait = waiting_for_start;
        let Some(pipeline) = self.pipeline.as_mut() else {
            self.report_waiting(play_time, events);
            return Ok(Vec::new());
        };
        let generation = self.generation;
        let upstream = self.waiting.iter().map(|(_, p)| p.frames()).sum::<usize>() as f64 / pipeline.source_rate() as f64;
        let pieces = pipeline.update_with(play_time, self.least_ahead, upstream).into_iter().map(|piece| TrackPiece { generation, piece }).collect();
        let rate = self.output_rate as f64;
        let start_time = pipeline.ledger().start_time();
        for event in pipeline.take_events() {
            match event {
                PipelineEvent::Feed(event) => feed(event),
                PipelineEvent::Ledger(LedgerEvent::Underrun { position }) => events.push(TrackEvent::Underrun { at: start_time + position as f64 / rate }),
                PipelineEvent::Ledger(LedgerEvent::Recovered { skipped, .. }) => events.push(TrackEvent::Recovered { skipped: skipped as f64 / rate }),
                // Waiting is reported from the track's own state below (before its pipeline exists
                // the track waits by itself; then the ledger does): one event per change.
                PipelineEvent::Ledger(LedgerEvent::TimelineMustWait | LedgerEvent::TimelineMayResume) => {}
                PipelineEvent::Ledger(LedgerEvent::Ended) => events.push(TrackEvent::Ended),
            }
        }
        self.report_waiting(play_time, events);
        Ok(pieces)
    }

    /// Reports a change of whether the timeline must wait for the track.
    fn report_waiting(&mut self, play_time: f64, events: &mut Vec<TrackEvent>) {
        let waits = self.waits(play_time);
        if waits != self.reported_wait {
            self.reported_wait = waits;
            events.push(if waits { TrackEvent::TimelineMustWait } else { TrackEvent::TimelineMayResume });
        }
    }

    /// Feed events raised while pushing (outside `update`).
    fn take_feed_events(&mut self) -> Vec<FeedEvent> {
        let Some(pipeline) = self.pipeline.as_mut() else {
            return Vec::new();
        };
        let mut feed = Vec::new();
        let mut rest = Vec::new();
        for event in pipeline.take_events() {
            match event {
                PipelineEvent::Feed(event) => feed.push(event),
                other => rest.push(other),
            }
        }
        // Ledger events only arise in `update`; keep any for it (none are expected here).
        debug_assert!(rest.is_empty());
        feed
    }

    fn waits(&self, play_time: f64) -> bool {
        self.pre_wait || self.pipeline.as_ref().is_some_and(|p| p.ledger().state(play_time) == BufferState::Waiting)
    }

    fn buffer_state(&self, play_time: f64) -> Option<BufferState> {
        self.pipeline.as_ref().map(|p| p.ledger().state(play_time))
    }

    fn analysis(&mut self, time: f64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        self.pipeline.as_mut()?.analysis(time, waveform_samples, spectrum_bands)
    }

    fn set_looping(&mut self, looping: TrackLoop) {
        self.options.looping = looping;
        if let (Some(pipeline), Some((rate, _))) = (self.pipeline.as_mut(), self.format) {
            pipeline.feed_mut().set_mode(looping.to_mode(rate));
        }
    }

    fn set_processor(&mut self, processor: Option<Box<dyn SampleProcessor>>) {
        match self.pipeline.as_mut() {
            Some(pipeline) => pipeline.set_processor(processor),
            None => self.processor = processor,
        }
    }

    /// Moves the generation's timeline times by `by` (see [`OggTrack::shift_time`]).
    fn shift_time(&mut self, by: f64) {
        if !by.is_finite() {
            return;
        }
        if let Some(pipeline) = self.pipeline.as_mut() {
            pipeline.ledger_mut().shift(by);
        }
        if let TrackStart::At(time) = self.start {
            self.start = TrackStart::At(time + by);
        }
        if let Some(start) = self.played_start.as_mut() {
            *start += by;
        }
        if let Some(last) = self.last_feed.as_mut() {
            *last += by;
        }
    }

    /// The timeline time at which the track's first sample (of this generation) is heard.
    fn start_time(&self) -> Option<f64> {
        self.pipeline.as_ref().map(|p| p.ledger().start_time()).or(self.played_start)
    }
}

/// The most seconds of samples handed to a track's pipeline in one update (each second costs its
/// resampling, the processing hook and its analysis, on the page's main thread): samples that were
/// pushed before the pipeline could start - a raw stream's whole buffer-ahead, pushed at once - are
/// taken over the next frames instead of in one (at 60 frames a second, 15 seconds of samples per
/// second, far faster than they play).
pub const FEED_PER_UPDATE: f64 = 0.25;

/// The bytes of one loop pass and their decoder.
struct PassSource {
    /// The download's request ([`TrackRequest::StreamFrom`]), or the last span asked for.
    request: RequestId,
    decoder: VorbisStreamDecoder,
    skip_bytes: u64,
    bytes_ended: bool,
    finished: bool,
    /// Read in bounded spans instead of one download ([`SequentialReads::Spans`]).
    spans: Option<SpanReader>,
    /// The decoder asked for more bytes the last time it ran (what it holds is no whole page).
    starved: bool,
}

impl PassSource {
    /// The request whose bytes are still to come (to cancel), if any.
    fn outstanding(&self) -> Option<RequestId> {
        match &self.spans {
            Some(reader) => reader.outstanding,
            None => (!self.bytes_ended).then_some(self.request),
        }
    }
}

/// What a track that is not playing (it ended, failed or was stopped) keeps of its file for a
/// replay: the header packets as bytes instead of the parsed headers, and the layout's numbers.
struct Dormant {
    packets: HeaderPackets,
    comments: Vec<(String, String)>,
    /// The layout's total size, length, time origin and ETag, when it was known.
    layout: Option<(u64, u64, u64, Option<String>)>,
}

/// A seek being planned for a pass.
struct Planning {
    pass: u32,
    request: RequestId,
    target: SeekTarget,
    /// None while the first range (the start of the file) is out and the size is not yet known.
    planner: Option<SeekPlanner>,
    /// True once `request` has been handed out.
    sent: bool,
}

/// An Ogg/Vorbis track the application downloads for it. See the module documentation for the
/// request protocol.
///
/// ```
/// use codebrix_audio::track::{OggTrack, TrackOptions, TrackRequest, TrackStart};
///
/// let file: &[u8] = include_bytes!("../fixtures/ogg/mono-44100-q4-sine440-2s.ogg");
/// // A file served without CanSeek: one request, the whole file as a stream.
/// let mut track = OggTrack::new(TrackOptions::default(), 48000, None, TrackStart::At(0.0), 0.0);
/// let id = match track.take_requests()[..] {
///     [TrackRequest::StreamFrom { id, offset: 0 }] => id,
///     ref other => panic!("{other:?}"),
/// };
/// for piece in file.chunks(4096) {
///     assert!(track.push_bytes(id, piece));
/// }
/// track.end_of_bytes(id);
/// let mut heard = 0;
/// let mut time = 0.0;
/// while time < 3.0 {
///     for piece in track.update(time, &mut || true).unwrap() {
///         heard += piece.piece.samples.frames();
///     }
///     time += 0.05;
/// }
/// assert_eq!(heard, 96000, "two seconds at 48 kHz");
/// ```
pub struct OggTrack {
    slot: Slot,
    seekable: bool,
    total_size: Option<u64>,
    layout: Option<Arc<TrackLayout>>,
    headers: Option<Arc<VorbisHeaders>>,
    target: f64,
    sources: BTreeMap<u32, PassSource>,
    planning: Vec<Planning>,
    next_id: RequestId,
    requests: VecDeque<TrackRequest>,
    events: Vec<TrackEvent>,
    failed: bool,
    ended: bool,
    retries: u32,
    etag: Option<String>,
    dormant: Option<Dormant>,
    stopped: bool,
    /// Where the track is placed on the timeline (see [`OggTrack::timeline_placement`]).
    placement: Option<(f64, f64)>,
    /// How a seekable file is read on ([`SequentialReads`]).
    reads: SequentialReads,
}

impl OggTrack {
    /// A track played to an output (the audio context) at `output_rate`, from `target` seconds
    /// into the track, starting as `start` says. `seekable_size` is the size of the whole file in
    /// bytes for a file served with CanSeek (`Some(0)` when it is seekable but its size is not
    /// known yet: the first ranged answer tells it), or None for a file that can only be streamed
    /// from its start. The first requests are ready at once ([`take_requests`](Self::take_requests)).
    ///
    /// A seekable file is read on in bounded spans ([`SequentialReads::default`]);
    /// [`with_reads`](Self::with_reads) chooses another way from the first request on.
    pub fn new(options: TrackOptions, output_rate: u32, seekable_size: Option<u64>, start: TrackStart, target: f64) -> OggTrack {
        OggTrack::with_reads(options, output_rate, seekable_size, start, target, SequentialReads::default())
    }

    /// As [`new`](Self::new), reading a seekable file on as `reads` says (spans of other sizes,
    /// or one open-ended download per pass).
    pub fn with_reads(options: TrackOptions, output_rate: u32, seekable_size: Option<u64>, start: TrackStart, target: f64, reads: SequentialReads) -> OggTrack {
        let mut track = OggTrack {
            slot: Slot::new(options, output_rate, start),
            seekable: seekable_size.is_some(),
            total_size: seekable_size.filter(|size| *size > 0),
            layout: None,
            headers: None,
            target: target.max(0.0),
            sources: BTreeMap::new(),
            planning: Vec::new(),
            next_id: 1,
            requests: VecDeque::new(),
            events: Vec::new(),
            failed: false,
            ended: false,
            retries: 0,
            etag: None,
            dormant: None,
            stopped: false,
            placement: match start {
                TrackStart::At(time) => Some((time, target.max(0.0))),
                TrackStart::WhenReady => None,
            },
            reads: checked_reads(reads),
        };
        track.begin_main_pass();
        track
    }

    /// How a seekable file is read on, for every start, seek and loop pass FROM NOW ON (a read
    /// under way goes on as it was asked for). See [`SequentialReads`].
    pub fn set_sequential_reads(&mut self, reads: SequentialReads) {
        self.reads = checked_reads(reads);
    }

    /// How a seekable file is read on ([`SequentialReads`]).
    pub fn sequential_reads(&self) -> SequentialReads {
        self.reads
    }

    /// The size of the file when it is known and the file can be read in parts.
    fn known_size(&self) -> Option<u64> {
        if !self.seekable {
            return None;
        }
        self.layout.as_ref().map(|l| l.total_size).or(self.total_size).filter(|size| *size > 0)
    }

    /// Starts reading the bytes of `pass` from `offset` for `decoder`: in bounded spans when the
    /// file can be read in parts and the track reads so, else as one download.
    fn open_source(&mut self, pass: u32, decoder: VorbisStreamDecoder, skip_bytes: u64, offset: u64) {
        match (self.reads, self.known_size()) {
            (SequentialReads::Spans { span, budget }, Some(end)) => {
                let reader = SpanReader { next: offset.min(end), end, span, budget, current: span.min(FIRST_READ_SPAN), outstanding: None };
                // (Its request is the span asked for next; 0 is no request.)
                let mut source = PassSource { request: 0, decoder, skip_bytes, bytes_ended: false, finished: false, spans: Some(reader), starved: false };
                if offset >= end {
                    source.bytes_ended = true;
                    source.decoder.end_of_bytes();
                }
                self.sources.insert(pass, source);
                self.request_spans();
            }
            _ => {
                let id = self.new_id();
                self.sources.insert(pass, PassSource { request: id, decoder, skip_bytes, bytes_ended: false, finished: false, spans: None, starved: false });
                self.requests.push_back(TrackRequest::StreamFrom { id, offset });
            }
        }
    }

    /// Asks for the next span of every pass read in spans that has none outstanding, has bytes
    /// left to read and fewer than its budget waiting undecoded.
    fn request_spans(&mut self) {
        let wanted: Vec<u32> = self
            .sources
            .iter()
            .filter(|(_, s)| !s.finished && !s.bytes_ended && s.spans.as_ref().is_some_and(|r| r.outstanding.is_none() && r.next < r.end && (s.starved || (s.decoder.buffered_bytes() as u64) < r.budget)))
            .map(|(pass, _)| *pass)
            .collect();
        for pass in wanted {
            let id = self.new_id();
            let Some(source) = self.sources.get_mut(&pass) else {
                continue;
            };
            let Some(reader) = source.spans.as_mut() else {
                continue;
            };
            let length = reader.current.min(reader.end - reader.next);
            reader.current = (reader.current * 2).min(reader.span);
            reader.outstanding = Some(id);
            source.request = id;
            self.requests.push_back(TrackRequest::FetchRange { id, range: ByteRange::Span { start: reader.next, length } });
        }
    }

    /// The answer to a span of a pass read in spans (see [`provide_range`](Self::provide_range)).
    fn provide_span(&mut self, pass: u32, start: u64, bytes: &[u8], etag: Option<&str>) {
        // Answered: no longer outstanding (nothing to cancel, whatever follows).
        if let Some(reader) = self.sources.get_mut(&pass).and_then(|source| source.spans.as_mut()) {
            reader.outstanding = None;
        }
        if let Some(etag) = etag {
            match &self.etag {
                None => self.etag = Some(etag.to_string()),
                Some(known) if known == etag => {}
                Some(_) => {
                    self.file_changed(pass);
                    return;
                }
            }
        }
        let Some(source) = self.sources.get_mut(&pass) else {
            return;
        };
        let Some(reader) = source.spans.as_mut() else {
            return;
        };
        if start != reader.next {
            let expected = reader.next;
            self.fail(TrackError::Seek(SeekError::UnexpectedBytes(format!("a ranged read asked for bytes from {expected} was answered from {start}"))));
            return;
        }
        let left = reader.end - reader.next;
        if bytes.is_empty() && left > 0 {
            let expected = reader.next;
            self.fail(TrackError::Seek(SeekError::UnexpectedBytes(format!("a ranged read asked for bytes from {expected} was answered with none"))));
            return;
        }
        let taken = &bytes[..(bytes.len() as u64).min(left) as usize];
        reader.next += taken.len() as u64;
        let at_end = reader.next >= reader.end;
        let skip = source.skip_bytes.min(taken.len() as u64) as usize;
        source.skip_bytes -= skip as u64;
        source.decoder.push_bytes(&taken[skip..]);
        source.starved = false;
        if at_end {
            source.bytes_ended = true;
            source.decoder.end_of_bytes();
        }
        self.request_spans();
    }

    fn new_id(&mut self) -> RequestId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Starts pass 0 at `self.target`.
    fn begin_main_pass(&mut self) {
        let target = self.target;
        if self.seekable && (target > 0.0 || self.slot.options.learn_length || self.layout.is_some()) {
            self.plan(0, SeekTarget::Seconds(target));
        } else {
            self.stream_whole_file(0, None);
        }
    }

    /// Streams the file from its first byte for `pass`; with known headers the decoder starts
    /// at the audio, dropping what lies before `discard_before` (else the feed drops it).
    fn stream_whole_file(&mut self, pass: u32, discard_before: Option<u64>) {
        let (decoder, skip_bytes) = match (&self.headers, discard_before) {
            (Some(headers), Some(position)) => (VorbisStreamDecoder::from_audio_start(headers.clone(), position), headers.audio_start()),
            _ => (VorbisStreamDecoder::new(), 0),
        };
        self.open_source(pass, decoder, skip_bytes, 0);
    }

    fn plan(&mut self, pass: u32, target: SeekTarget) {
        // A start at (or within the first block of) the track needs no search once the layout is
        // known.
        if let (Some(layout), SeekTarget::Sample(sample)) = (&self.layout, target) {
            if sample < layout.headers.block_sizes().1 as u64 {
                let plan = SeekPlan::FromAudioStart { byte_offset: layout.headers.audio_start(), target: sample };
                let layout = layout.clone();
                self.start_from_plan(pass, &layout, plan);
                return;
            }
        }
        let id = self.new_id();
        let planner = match (&self.layout, self.total_size) {
            (Some(layout), _) => Some(SeekPlanner::with_layout(layout.clone(), target)),
            (None, Some(size)) => Some(SeekPlanner::with_options(size, target, self.slot.options.seek)),
            (None, None) => None,
        };
        match planner {
            Some(mut planner) => {
                let step = planner.start();
                self.planning.push(Planning { pass, request: id, target, planner: Some(planner), sent: false });
                self.after_step(id, step);
            }
            None => {
                // The size comes with the first answer: ask for the start of the file.
                self.planning.push(Planning { pass, request: id, target, planner: None, sent: true });
                self.requests.push_back(TrackRequest::FetchRange { id, range: ByteRange::Span { start: 0, length: self.slot.options.seek.head_bytes.max(1) } });
            }
        }
    }

    fn after_step(&mut self, id: RequestId, step: Result<SeekStep, SeekError>) {
        let Some(index) = self.planning.iter().position(|p| p.request == id) else {
            return;
        };
        match step {
            Ok(SeekStep::Fetch(range)) => {
                let next = if self.planning[index].sent { self.new_id() } else { id };
                self.planning[index].request = next;
                self.planning[index].sent = true;
                self.requests.push_back(TrackRequest::FetchRange { id: next, range });
            }
            Ok(SeekStep::Ready { layout, plan }) => {
                let planning = self.planning.remove(index);
                if self.layout.is_none() {
                    self.events.push(TrackEvent::LengthKnown(layout.duration_seconds()));
                }
                if self.etag.is_none() {
                    self.etag = layout.etag.clone();
                }
                self.layout = Some(layout.clone());
                self.headers = Some(layout.headers.clone());
                self.start_from_plan(planning.pass, &layout, plan);
            }
            Err(SeekError::FileChanged) if self.retries < 2 && self.nothing_decoded(self.planning[index].pass) => {
                // The file changed under us before anything of it was decoded: forget what was
                // learned and plan again. (While it plays - a loop pass - the track fails instead.)
                self.retries += 1;
                let planning = self.planning.remove(index);
                self.forget_file();
                self.plan(planning.pass, planning.target);
            }
            Err(error) => self.fail(TrackError::Seek(error)),
        }
    }

    /// Lets go of everything playing needs once the track has ended, failed or been stopped: the
    /// pipeline (decoded audio, resampler, ledger, analysis ring), the downloads, and the parsed
    /// headers, which are kept as their packets (a few kilobytes) for a replay.
    fn rest(&mut self) {
        self.cancel_all();
        self.slot.let_go();
        if let Some(headers) = self.headers.take() {
            let layout = self.layout.take().map(|l| (l.total_size, l.end_position, l.time_origin, l.etag.clone()));
            self.dormant = Some(Dormant { packets: headers.packets().clone(), comments: headers.comments().to_vec(), layout });
        }
        self.layout = None;
    }

    /// Parses the headers of a resting track again (a replay). False when that fails (it cannot,
    /// for packets that were parsed before).
    fn wake(&mut self) -> bool {
        let Some(dormant) = self.dormant.take() else {
            return true;
        };
        match dormant.packets.parse() {
            Ok(headers) => {
                let headers = Arc::new(headers);
                self.layout = dormant.layout.map(|(total_size, end_position, time_origin, etag)| Arc::new(TrackLayout { headers: headers.clone(), total_size, end_position, time_origin, etag }));
                self.headers = Some(headers);
                true
            }
            Err(error) => {
                self.fail(TrackError::Decode(DecodeError::Header(error)));
                false
            }
        }
    }

    /// Forgets what was learned about the file (it changed on the server).
    fn forget_file(&mut self) {
        self.layout = None;
        self.headers = None;
        self.total_size = None;
        self.etag = None;
    }

    fn start_from_plan(&mut self, pass: u32, layout: &Arc<TrackLayout>, plan: SeekPlan) {
        if pass == 0 {
            self.note_format(&layout.headers);
            self.slot.set_track_end(layout.end_position);
        }
        match (plan.decoder(layout), plan.byte_offset()) {
            (Some(decoder), Some(offset)) => self.open_source(pass, decoder, 0, offset),
            _ => {
                // At or after the end: nothing to play from there. A track that ends so (a start
                // or a seek past its end) rests like one that played to its end, and keeps its
                // place on the timeline (its start), so that a seek back brings it back.
                self.slot.source_finished(pass);
                if pass == 0 && self.slot.pipeline.is_none() {
                    self.ended = true;
                    self.events.push(TrackEvent::Ended);
                    self.rest();
                }
            }
        }
    }

    fn note_format(&mut self, headers: &Arc<VorbisHeaders>) {
        if self.slot.format.is_none() {
            let rate = headers.sample_rate();
            self.slot.format = Some((rate, headers.channels()));
            self.slot.start_position = (self.target * rate as f64).round() as u64;
            self.events.push(TrackEvent::Ready { sample_rate: rate, channels: headers.channels() });
        }
        if self.headers.is_none() {
            self.headers = Some(headers.clone());
        }
    }

    fn fail(&mut self, error: TrackError) {
        if self.failed {
            return;
        }
        self.failed = true;
        self.rest();
        self.events.push(TrackEvent::Failed(error));
    }

    fn cancel_all(&mut self) {
        for planning in self.planning.drain(..) {
            if planning.sent {
                self.requests.push_back(TrackRequest::Cancel { id: planning.request });
            }
        }
        for (_, source) in std::mem::take(&mut self.sources) {
            if let Some(id) = source.outstanding() {
                self.withdraw(id, source.spans.is_some());
            }
        }
    }

    /// The requests to act on, in order (each is handed out once).
    pub fn take_requests(&mut self) -> Vec<TrackRequest> {
        self.requests.drain(..).collect()
    }

    /// The number of requests waiting to be taken.
    pub fn pending_requests(&self) -> usize {
        self.requests.len()
    }

    /// The bytes given for stream request `id` and not yet decoded; None when that request is
    /// not (or no longer) wanted.
    pub fn pending_bytes(&self, id: RequestId) -> Option<usize> {
        self.sources.values().find(|s| s.request == id && !s.finished).map(|s| s.decoder.buffered_bytes())
    }

    /// The events since the last call, in order.
    pub fn take_events(&mut self) -> Vec<TrackEvent> {
        std::mem::take(&mut self.events)
    }

    /// The answer to a [`TrackRequest::FetchRange`]: the bytes, the offset of the first one in
    /// the file, the size of the whole file and the answer's ETag (the platform client's
    /// `FilePart` fields). An answer to a request no longer wanted is ignored.
    ///
    /// The bounded reads of a pass read in spans ([`SequentialReads::Spans`]) are answered here
    /// too: an answer that does not begin at the byte asked for, or brings no bytes before the
    /// file's end, fails the track; bytes past the file's end are ignored; an ETag other than the
    /// one the track knows is a file that changed (see the module documentation).
    pub fn provide_range(&mut self, id: RequestId, start: u64, bytes: &[u8], total_size: u64, etag: Option<&str>) {
        if let Some(pass) = self.span_pass(id) {
            self.provide_span(pass, start, bytes, etag);
            return;
        }
        let Some(index) = self.planning.iter().position(|p| p.request == id) else {
            return;
        };
        if total_size > 0 && self.total_size.is_none() {
            self.total_size = Some(total_size);
        }
        let step = match self.planning[index].planner.as_mut() {
            Some(planner) => planner.provide(start, bytes, etag),
            None => {
                let Some(size) = self.total_size else {
                    self.fail(TrackError::UnknownSize);
                    return;
                };
                let mut planner = SeekPlanner::with_options(size, self.planning[index].target, self.slot.options.seek);
                // Its first step asks for the start of the file, which this answer holds.
                let step = match planner.start() {
                    Ok(SeekStep::Fetch(ByteRange::Span { start: 0, .. })) if start == 0 => planner.provide(0, bytes, etag),
                    other => other,
                };
                self.planning[index].planner = Some(planner);
                step
            }
        };
        self.after_step(id, step);
    }

    /// The answer to a [`TrackRequest::FetchRange`] failed (the request could not be made): the
    /// track fails with a plain message. (A server that ignored the range should be reported the
    /// same way.)
    pub fn range_failed(&mut self, id: RequestId, reason: &str) {
        if self.planning.iter().any(|p| p.request == id) || self.span_pass(id).is_some() {
            self.fail(TrackError::Seek(SeekError::UnexpectedBytes(reason.to_string())));
        }
    }

    /// The answer to [`TrackRequest::StreamFrom`] `id` has arrived, with this ETag (the platform
    /// client's `ByteStream::etag`; None when the server sent none): call it before the first
    /// [`push_bytes`](Self::push_bytes) of that download. The ETag is compared with the one the
    /// track learned from earlier answers (see the module documentation). False when the
    /// download is not wanted: it is no longer asked for, or the file changed - then the track
    /// plans again (a start or seek with nothing decoded yet) or fails with
    /// [`SeekError::FileChanged`] (the events say which); stop the download.
    pub fn stream_answered(&mut self, id: RequestId, etag: Option<&str>) -> bool {
        let Some((&pass, _)) = self.sources.iter().find(|(_, s)| s.request == id && !s.finished && s.spans.is_none()) else {
            return false;
        };
        let Some(etag) = etag else {
            return true;
        };
        match &self.etag {
            None => {
                self.etag = Some(etag.to_string());
                true
            }
            Some(known) if known == etag => true,
            Some(_) => {
                self.file_changed(pass);
                false
            }
        }
    }

    /// True while nothing of the current generation has been decoded for `pass` (a start or a
    /// seek still being prepared).
    fn nothing_decoded(&self, pass: u32) -> bool {
        pass == 0 && self.slot.pipeline.is_none() && self.slot.waiting.is_empty()
    }

    /// A download for `pass` met another ETag than the track knows.
    fn file_changed(&mut self, pass: u32) {
        if self.seekable && self.nothing_decoded(pass) && self.retries < 2 {
            // A start (or a seek) that has not decoded anything: plan again from the start of the
            // file, as a ranged read that meets a new ETag does.
            self.retries += 1;
            if let Some(source) = self.sources.remove(&pass) {
                if let Some(id) = source.outstanding() {
                    self.withdraw(id, source.spans.is_some());
                }
            }
            self.forget_file();
            self.plan(0, SeekTarget::Seconds(self.target));
        } else {
            self.fail(TrackError::Seek(SeekError::FileChanged));
        }
    }

    /// The next piece of the stream asked for by [`TrackRequest::StreamFrom`] `id`, in the order
    /// the bytes arrive (pieces of any size). False when that request is no longer wanted: the
    /// application can stop the download.
    pub fn push_bytes(&mut self, id: RequestId, bytes: &[u8]) -> bool {
        let Some(source) = self.sources.values_mut().find(|s| s.request == id && s.spans.is_none()) else {
            return false;
        };
        let skip = (source.skip_bytes.min(bytes.len() as u64)) as usize;
        source.skip_bytes -= skip as u64;
        source.decoder.push_bytes(&bytes[skip..]);
        true
    }

    /// The stream of request `id` has ended (all its bytes were pushed, or the download stopped).
    pub fn end_of_bytes(&mut self, id: RequestId) {
        if let Some(source) = self.sources.values_mut().find(|s| s.request == id && s.spans.is_none()) {
            source.bytes_ended = true;
            source.decoder.end_of_bytes();
        }
    }

    /// The per-frame call: decodes (a slice at a time, while there is room in the buffer ahead
    /// and `keep_going` returns true), and returns the pieces due for scheduling at timeline time
    /// `play_time` (the time being heard). Events and requests that arise are collected.
    pub fn update(&mut self, play_time: f64, keep_going: &mut dyn FnMut() -> bool) -> Result<Vec<TrackPiece>, TrackError> {
        if self.failed || self.ended {
            return Ok(Vec::new());
        }
        if let Err(error) = self.decode(play_time, keep_going) {
            self.fail(error.clone());
            return Err(error);
        }
        // What was decoded made room for the next bounded read.
        self.request_spans();
        let mut feed_events = Vec::new();
        let mut events = Vec::new();
        let pieces = match self.slot.update(play_time, &mut events, |event| feed_events.push(event)) {
            Ok(pieces) => pieces,
            Err(error) => {
                self.fail(error.clone());
                return Err(error);
            }
        };
        let ended = events.contains(&TrackEvent::Ended);
        self.events.extend(events);
        if self.placement.is_none() {
            // A start when ready: placed from the moment its first samples are given their time.
            self.placement = self.slot.start_time().map(|time| (time, self.target));
        }
        self.handle_feed(feed_events);
        if ended {
            // Played to its end: only what a replay (a seek) needs is kept.
            self.ended = true;
            self.rest();
        }
        Ok(pieces)
    }

    fn decode(&mut self, play_time: f64, keep_going: &mut dyn FnMut() -> bool) -> Result<(), TrackError> {
        let mut first = true;
        loop {
            if !first && !keep_going() {
                return Ok(());
            }
            first = false;
            self.slot.ensure_pipeline(play_time)?;
            if !self.slot.wants_more(play_time) {
                return Ok(());
            }
            let pass = self.slot.current_pass();
            let slice = self.slot.format.map_or(4096, |(rate, _)| ((self.slot.options.decode_slice.max(0.001) * rate as f64) as usize).max(64));
            let Some(source) = self.sources.get_mut(&pass) else {
                return Ok(());
            };
            if source.finished {
                return Ok(());
            }
            let decoded = source.decoder.decode_while(slice, keep_going).map_err(TrackError::Decode)?;
            // What it holds is no whole page: a pass read in spans asks for the next one whatever
            // its budget (a page may be longer than the budget).
            source.starved = decoded.state == DecoderState::NeedMoreBytes;
            let end_position = source.decoder.end_position();
            if decoded.state == DecoderState::Finished {
                source.finished = true;
            }
            let headers = source.decoder.headers().cloned();
            if let Some(headers) = headers {
                self.note_format(&headers);
            }
            if let Some(piece) = decoded.piece {
                self.slot.push(pass, piece);
            }
            if decoded.state == DecoderState::Finished {
                if let Some(end) = end_position {
                    if self.slot.track_end.is_none() {
                        if let Some((rate, _)) = self.slot.format {
                            self.events.push(TrackEvent::LengthKnown(end as f64 / rate as f64));
                        }
                        self.slot.set_track_end(end);
                    }
                }
                self.slot.source_finished(pass);
            }
            let feed = self.slot.take_feed_events();
            self.handle_feed(feed);
            if decoded.state == DecoderState::NeedMoreBytes {
                return Ok(());
            }
        }
    }

    fn handle_feed(&mut self, events: Vec<FeedEvent>) {
        for event in events {
            match event {
                FeedEvent::RequestLoopStart { track_position, pass } => self.begin_loop_pass(pass, track_position),
                FeedEvent::PassComplete { pass } => {
                    if let Some(source) = self.sources.remove(&pass) {
                        if let Some(id) = source.outstanding() {
                            self.withdraw(id, source.spans.is_some());
                        }
                    }
                    if let Some(index) = self.planning.iter().position(|p| p.pass == pass) {
                        let planning = self.planning.remove(index);
                        self.requests.push_back(TrackRequest::Cancel { id: planning.request });
                    }
                }
                FeedEvent::PassStarted { pass, .. } if pass > 0 => self.events.push(TrackEvent::LoopPassStarted { pass }),
                FeedEvent::PassStarted { .. } | FeedEvent::TrackEnded { .. } => {}
            }
        }
    }

    fn begin_loop_pass(&mut self, pass: u32, track_position: u64) {
        if self.sources.contains_key(&pass) || self.planning.iter().any(|p| p.pass == pass) {
            return;
        }
        if self.seekable && (self.layout.is_some() || self.total_size.is_some()) {
            self.plan(pass, SeekTarget::Sample(track_position));
        } else {
            self.stream_whole_file(pass, Some(track_position));
        }
    }

    /// Moves the track to `target` seconds of the track, heard from `start`; `play_time` is the
    /// timeline time being heard now (the application's own seek of the track: a user's seek, a
    /// replay). Every download under way is cancelled (requests follow). This PLACES the track
    /// on the timeline anew: it begins at `start` from `target` (for a start when ready, at the
    /// time its first samples are heard), and timeline seeks keep that placement
    /// ([`place_on_timeline`](Self::place_on_timeline)). Returns what the browser layer must cut
    /// of the old position. A stopped track ([`stop`](Self::stop)) is not moved (nothing is
    /// asked for).
    pub fn seek(&mut self, target: f64, start: TrackStart, play_time: f64) -> SeekCut {
        if !self.stopped {
            self.placement = match start {
                TrackStart::At(time) => Some((time, target.max(0.0))),
                TrackStart::WhenReady => None,
            };
        }
        self.move_to(target, start, play_time)
    }

    /// The seek itself, the placement left as it is.
    fn move_to(&mut self, target: f64, start: TrackStart, play_time: f64) -> SeekCut {
        let cut = SeekCut {
            generation: self.slot.generation,
            at: match start {
                TrackStart::At(time) => time.max(play_time),
                TrackStart::WhenReady => play_time,
            },
        };
        if self.stopped {
            return cut;
        }
        self.cancel_all();
        self.target = target.max(0.0);
        self.failed = false;
        self.ended = false;
        self.retries = 0;
        if !self.wake() {
            return cut;
        }
        let position = self.slot.format.map_or(0, |(rate, _)| (self.target * rate as f64).round() as u64);
        self.slot.reset(start, position);
        match (&self.layout, self.slot.format) {
            (Some(_), Some((rate, _))) => self.plan(0, SeekTarget::Sample((self.target * rate as f64).round() as u64)),
            _ if self.seekable => self.plan(0, SeekTarget::Seconds(self.target)),
            _ if self.slot.format.is_some() && self.slot.track_end.is_some_and(|end| position >= end) => {
                // At or past the known end of a file that can only be streamed from its start:
                // nothing to download, it has ended (as a seekable file's plan says at once).
                self.ended = true;
                self.events.push(TrackEvent::Ended);
                self.rest();
            }
            _ => {
                let discard = self.slot.format.map(|_| position);
                self.stream_whole_file(0, discard);
            }
        }
        cut
    }

    /// Changes the start of a track whose first samples are not scheduled yet (and its
    /// placement on the timeline with it). No effect once playing.
    pub fn set_start(&mut self, start: TrackStart) {
        if self.slot.pipeline.is_none() {
            self.slot.start = start;
            self.placement = match start {
                TrackStart::At(time) => Some((time, self.target)),
                TrackStart::WhenReady => None,
            };
        }
    }

    /// Where the track is PLACED on the timeline: (the timeline time it begins at, its position
    /// in seconds then). A track placed at a timeline time ([`TrackStart::At`]) is placed from
    /// the moment it is opened (or sought by the application); one that begins when ready, from
    /// the moment its first samples are given their time. None until then. It stays the same
    /// through timeline seeks, its end and failures; only the application's own seek
    /// ([`seek`](Self::seek)) places it anew.
    pub fn timeline_placement(&self) -> Option<(f64, f64)> {
        self.placement
    }

    /// The track's position (seconds, loops taken into account) for timeline time `time` by its
    /// placement ([`timeline_placement`](Self::timeline_placement)); None before it begins (or
    /// while it is not placed yet). The position may lie past the track's end.
    pub fn position_at(&self, time: f64) -> Option<f64> {
        let (begins, position) = self.placement?;
        if time < begins {
            return None;
        }
        Some(self.slot.options.looping.position_after(position + (time - begins), self.duration()))
    }

    /// Places the track again by its placement after the timeline moved (a timeline seek), or
    /// after its mapping to the audio clock changed (the audio clock taking over again after
    /// carrying on with frame time). `from` is the first timeline time that can still be heard
    /// (at the new position), `play_time` the timeline time being put out now. The track is
    /// moved (a seek: its downloads are cancelled, its requests follow) so that the sample heard
    /// at each timeline time from `from` on is its sample for that time: from its position for
    /// `from` when the timeline is inside the track - also after it ENDED (played out, or sought
    /// past its end) or FAILED: it plays again -, waiting for its beginning when that lies ahead,
    /// or ended at once when `from` lies past its end. The placement itself does not change.
    /// False, and nothing done, for a track that is not placed yet (it begins when ready, see
    /// [`TrackStart::WhenReady`]) or was stopped.
    pub fn place_on_timeline(&mut self, from: f64, play_time: f64) -> bool {
        if self.stopped {
            return false;
        }
        let Some((begins, position)) = self.placement else {
            return false;
        };
        let (target, start) = match self.position_at(from) {
            Some(here) => (here, from),
            None => (position, begins),
        };
        self.move_to(target, TrackStart::At(start), play_time);
        true
    }

    /// Audio has started (the first user action) while the track was waiting for it; `from` and
    /// `play_time` as for [`place_on_timeline`](Self::place_on_timeline). A track placed at a
    /// timeline time ([`TrackStart::At`]) KEEPS ITS PLACE: when the timeline - which ran on frame
    /// time until now - has passed its beginning, it is moved into position (a seek, through the
    /// request protocol), so that the sample heard at timeline time `T` is its sample for `T`;
    /// when its beginning is still ahead, it waits for it (nothing is asked for again). A track
    /// that begins when ready begins now (when its first samples are ready). Nothing changes for
    /// a track that already plays, has ended, failed or was stopped.
    pub fn audio_started(&mut self, from: f64, play_time: f64) {
        if self.slot.pipeline.is_some() || self.ended || self.failed || self.stopped {
            return;
        }
        if self.placement.is_some_and(|(begins, _)| begins < from) {
            self.place_on_timeline(from, play_time);
        }
    }

    /// Moves every timeline time of the track by `by` seconds and nothing else: the timeline
    /// jumped by `by` and the track carries on where it is (it does not follow the timeline's
    /// seek). What it hands out from then on keeps its place on the audio clock, joined to what
    /// was handed out before; no download is cut.
    pub fn shift_time(&mut self, by: f64) {
        self.slot.shift_time(by);
        if let Some((begins, _)) = self.placement.as_mut() {
            if by.is_finite() {
                *begins += by;
            }
        }
    }

    /// Stops the track: every download is cancelled and nothing more is scheduled. A stopped
    /// track stays stopped: neither a seek nor a timeline move brings it back.
    pub fn stop(&mut self) {
        self.ended = true;
        self.stopped = true;
        self.rest();
    }

    /// True once [`stop`](Self::stop) was called.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Changes how the track loops, from now on.
    pub fn set_looping(&mut self, looping: TrackLoop) {
        self.slot.set_looping(looping);
    }

    /// Sets the processing hook (the developer's function on the samples as they are processed,
    /// the schedule-ahead time before they are heard); None removes it.
    pub fn set_processor(&mut self, processor: Option<Box<dyn SampleProcessor>>) {
        self.slot.set_processor(processor);
    }

    /// The settings.
    pub fn options(&self) -> &TrackOptions {
        &self.slot.options
    }

    /// The track's sample rate and channel count, once its headers are read.
    pub fn format(&self) -> Option<(u32, usize)> {
        self.slot.format
    }

    /// The track's length in seconds, when known (a seekable file's end is read first; otherwise
    /// it is known once the whole file has been decoded).
    pub fn duration(&self) -> Option<f64> {
        let (rate, _) = self.slot.format?;
        self.slot.track_end.map(|end| end as f64 / rate as f64)
    }

    /// The parsed headers, once read, while the track plays (a track that has ended, failed or
    /// been stopped keeps only their packets, and parses them again when it plays again).
    pub fn headers(&self) -> Option<&Arc<VorbisHeaders>> {
        self.headers.as_ref()
    }

    /// The headers' comments (title, artist, ...), once read (also after the track has ended).
    pub fn comments(&self) -> Vec<(String, String)> {
        match (&self.headers, &self.dormant) {
            (Some(headers), _) => headers.comments().to_vec(),
            (None, Some(dormant)) => dormant.comments.clone(),
            (None, None) => Vec::new(),
        }
    }

    /// The current pipeline generation (see [`TrackPiece::generation`]).
    pub fn generation(&self) -> u32 {
        self.slot.generation
    }

    /// The timeline time at which this generation's first sample is heard, once known.
    pub fn start_time(&self) -> Option<f64> {
        self.slot.start_time()
    }

    /// The position in the track (seconds) the track started from (its last seek target).
    pub fn start_target(&self) -> f64 {
        self.target
    }

    /// Where the track stands at timeline time `play_time`.
    pub fn state(&self, play_time: f64) -> TrackState {
        if self.failed {
            return TrackState::Failed;
        }
        if self.ended {
            return TrackState::Ended;
        }
        if self.slot.waits(play_time) {
            return TrackState::Waiting;
        }
        match self.slot.buffer_state(play_time) {
            None => TrackState::Loading,
            Some(_) if self.slot.start_time().is_some_and(|start| play_time < start) => TrackState::Loading,
            Some(BufferState::Playing) => TrackState::Playing,
            Some(BufferState::Starved) => TrackState::Starved,
            Some(BufferState::Waiting) => TrackState::Waiting,
            Some(BufferState::Ended) => TrackState::Ended,
        }
    }

    /// True while the timeline must wait for this track ([`UnderrunPolicy::WaitForTrack`]).
    pub fn wants_timeline_to_wait(&self, play_time: f64) -> bool {
        !self.failed && !self.ended && self.slot.waits(play_time)
    }

    /// Seconds decoded ahead of `play_time`: held (decoded, not yet processed) and processed
    /// together - the buffer-ahead amount once the download keeps up.
    pub fn queued_ahead(&self, play_time: f64) -> f64 {
        self.slot.queued_ahead(play_time)
    }

    /// Seconds processed (through the hook and the resampler, analysed, handed over or about to
    /// be) ahead of `play_time`: about the schedule-ahead time.
    pub fn processed_ahead(&self, play_time: f64) -> f64 {
        self.slot.processed_ahead(play_time)
    }

    /// Processes and hands over at least `seconds` ahead, beyond the schedule-ahead time (0 for
    /// none): the browser layer raises it while its updates come far apart (a hidden page's
    /// timer), so that nothing runs dry between two of them.
    pub fn set_least_ahead(&mut self, seconds: f64) {
        self.slot.least_ahead = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    }

    /// Stops waiting for good: under [`UnderrunPolicy::WaitForTrack`] the track no longer asks the
    /// timeline to wait (a [`TrackEvent::TimelineMayResume`] when it was asking), and from then
    /// on runs on through an underrun like [`UnderrunPolicy::RunOn`] - silent, rejoining in
    /// position. The browser layer calls it when one stream has held the timeline longer than
    /// its limit (a stream nobody serves any more must not stop everything for ever).
    pub fn give_up_waiting(&mut self, play_time: f64) {
        let mut events = Vec::new();
        self.slot.give_up_waiting(play_time, &mut events);
        self.events.extend(events);
    }

    /// The track's sound at timeline time `time` (may be slightly ahead of what is heard); None
    /// when analysis is off or that time is not processed (and analysed) yet.
    pub fn analysis(&mut self, time: f64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        self.slot.analysis(time, waveform_samples, spectrum_bands)
    }

    /// The number of requests (ranged reads and streams) asked for so far (a measure of what a
    /// seek costs).
    pub fn requests_made(&self) -> u64 {
        self.next_id - 1
    }

    /// No longer wants request `id`: a bounded read (`span`) not handed out yet is taken back from
    /// the requests waiting to be taken (it is never fetched); any other is cancelled.
    fn withdraw(&mut self, id: RequestId, span: bool) {
        if span {
            let before = self.requests.len();
            self.requests.retain(|r| !matches!(r, TrackRequest::FetchRange { id: waiting, .. } if *waiting == id));
            if self.requests.len() < before {
                return;
            }
        }
        self.requests.push_back(TrackRequest::Cancel { id });
    }

    /// The pass whose outstanding span is request `id`.
    fn span_pass(&self, id: RequestId) -> Option<u32> {
        self.sources.iter().find(|(_, s)| s.spans.as_ref().is_some_and(|r| r.outstanding == Some(id))).map(|(pass, _)| *pass)
    }
}

/// `reads` with its numbers made usable: a span of at least [`SMALLEST_READ_SPAN`], a budget of
/// at least one byte.
fn checked_reads(reads: SequentialReads) -> SequentialReads {
    match reads {
        SequentialReads::Spans { span, budget } => SequentialReads::Spans { span: span.max(SMALLEST_READ_SPAN), budget: budget.max(1) },
        SequentialReads::OpenEnded => SequentialReads::OpenEnded,
    }
}

/// A track of samples the application makes itself (synthesised or rendered sound): the same
/// path as a decoded track (processing hook, resampling, exact scheduling, analysis).
///
/// The samples are made ahead of the play position on the main thread, so this is for sound
/// rendered ahead, not for an instrument that must answer a key within milliseconds. Two ways to
/// feed it:
/// - PUSH: hand samples over with [`push`](Self::push) while [`wants_seconds`](Self::wants_seconds)
///   is above 0 - up to the buffer-ahead time ([`wants_until`](Self::wants_until)) ahead of what
///   is heard. What was pushed is heard before anything pushed later, so a change of what the
///   application makes is heard only after what it pushed ahead (lower
///   [`TrackOptions::buffer_ahead`] to push less far ahead).
/// - PULL: give it a [`SampleSource`] ([`set_source`](Self::set_source)); the track asks it for
///   the next samples only the schedule-ahead time before they are heard, so a change is heard
///   about that soon.
///
/// [`finish_input`](Self::finish_input) says no more samples will come (what was given plays
/// out); [`stop`](Self::stop) silences it.
///
/// ```
/// use codebrix_audio::track::{RawTrack, TrackOptions, TrackStart};
///
/// let mut track = RawTrack::new(TrackOptions::default(), 48000, 24000, 1, TrackStart::At(1.0)).unwrap();
/// assert!(track.wants_seconds(0.0) > 3.9);
/// track.push(vec![vec![0.1; 24000]]).unwrap();
/// track.finish_input();
/// // Pieces are processed and handed over the schedule-ahead time (0.3 s) before they are due.
/// let mut pieces = track.update(0.75).unwrap();
/// assert_eq!(pieces[0].piece.time, 1.0);
/// // Updated every frame (a tenth of a second here) as it plays.
/// for frame in 1..14 {
///     pieces.extend(track.update(0.75 + frame as f64 * 0.1).unwrap());
/// }
/// assert_eq!(pieces.iter().map(|p| p.piece.samples.frames()).sum::<usize>(), 48000, "one second at 48 kHz");
/// ```
pub struct RawTrack {
    slot: Slot,
    stream: RawSampleStream,
    source: Option<Box<dyn SampleSource>>,
    events: Vec<TrackEvent>,
    ended: bool,
}

/// How much more than the schedule-ahead time (seconds) a pulled source is asked for ahead, so
/// that what is processed in an update reaches the schedule-ahead time.
const PULL_MARGIN: f64 = 0.05;

impl RawTrack {
    /// A track of samples at `sample_rate` with `channels` channels, played to an output at
    /// `output_rate`, starting as `start` says. (Loop settings in `options` are not used: the
    /// application makes its own samples, so it repeats them itself.)
    pub fn new(mut options: TrackOptions, output_rate: u32, sample_rate: u32, channels: usize, start: TrackStart) -> Result<RawTrack, TrackError> {
        options.looping = TrackLoop::Off;
        let stream = RawSampleStream::new(sample_rate, channels).map_err(TrackError::Samples)?;
        let mut slot = Slot::new(options, output_rate, start);
        slot.format = Some((sample_rate, channels));
        Ok(RawTrack { slot, stream, source: None, events: Vec::new(), ended: false })
    }

    /// Sets (or, with None, removes) the PULLED source of the track's samples: from the next
    /// update on, the track asks it for its samples the schedule-ahead time before they are
    /// heard (see [`SampleSource`]). Use it instead of pushing.
    pub fn set_source(&mut self, source: Option<Box<dyn SampleSource>>) {
        self.source = source;
    }

    /// Asks the pulled source for what the schedule-ahead time (plus a margin) needs.
    fn pull(&mut self, play_time: f64) -> Result<(), TrackError> {
        if self.stream.input_finished() || self.ended {
            return Ok(());
        }
        let Some(source) = self.source.as_mut() else {
            return Ok(());
        };
        let ahead = self.slot.options.schedule_ahead.max(self.slot.least_ahead) + PULL_MARGIN;
        // Before its start, nothing is wanted until the start comes within reach.
        let from = match (self.slot.start_time(), self.slot.start) {
            (Some(start), _) | (None, TrackStart::At(start)) => play_time.max(start),
            (None, TrackStart::WhenReady) => play_time,
        };
        let have = self.slot.queued_ahead(from);
        let want = ahead - have - (from - play_time);
        if want <= 0.0 {
            return Ok(());
        }
        let rate = self.stream.sample_rate();
        let frames = (want * rate as f64).ceil() as usize;
        let mut channels = vec![vec![0.0f32; frames]; self.stream.channel_count()];
        let written = source.fill(self.stream.position(), rate, &mut channels).min(frames);
        if written > 0 {
            for channel in &mut channels {
                channel.truncate(written);
            }
            self.push(channels)?;
        }
        if written < frames {
            self.finish_input();
        }
        Ok(())
    }

    /// The next samples, one vector per channel.
    pub fn push(&mut self, channels: Vec<Vec<f32>>) -> Result<(), TrackError> {
        let piece = self.stream.push(channels).map_err(TrackError::Samples)?;
        self.slot.push(0, piece);
        Ok(())
    }

    /// The next samples, interleaved (frame by frame).
    pub fn push_interleaved(&mut self, samples: &[f32]) -> Result<(), TrackError> {
        let piece = self.stream.push_interleaved(samples).map_err(TrackError::Samples)?;
        self.slot.push(0, piece);
        Ok(())
    }

    /// No more samples will come: what was given plays out, then the track ends. NOT a stop (to
    /// silence it at once, [`stop`](Self::stop) it).
    pub fn finish_input(&mut self) {
        if !self.stream.input_finished() {
            self.stream.finish_input();
            self.slot.source_finished(0);
        }
    }

    /// True once [`finish_input`](Self::finish_input) was called (or the pulled source ran out).
    pub fn input_finished(&self) -> bool {
        self.stream.input_finished()
    }

    /// How many seconds of samples the track can take now (the buffer-ahead amount minus what is
    /// queued ahead of `play_time`); 0 when it is full, its input is finished, it has ended, or
    /// it pulls its samples from a source.
    pub fn wants_seconds(&self, play_time: f64) -> f64 {
        if self.stream.input_finished() || self.ended || self.source.is_some() {
            return 0.0;
        }
        (self.slot.options.buffer_ahead - self.slot.queued_ahead(play_time)).max(0.0)
    }

    /// The timeline time up to which the track wants samples pushed: `play_time` plus the
    /// buffer-ahead amount (None when it wants none: input finished, ended, or pulled). Push
    /// until [`pushed_until`](Self::pushed_until) reaches it.
    pub fn wants_until(&self, play_time: f64) -> Option<f64> {
        if self.stream.input_finished() || self.ended || self.source.is_some() {
            return None;
        }
        Some(play_time + self.slot.options.buffer_ahead)
    }

    /// The timeline time up to which samples have been given (pushed or pulled): `play_time`
    /// plus what is queued ahead of it.
    pub fn pushed_until(&self, play_time: f64) -> f64 {
        play_time + self.slot.queued_ahead(play_time)
    }

    /// Seconds given and not yet heard at `play_time` (held and processed together).
    pub fn queued_ahead(&self, play_time: f64) -> f64 {
        self.slot.queued_ahead(play_time)
    }

    /// Processes and hands over at least `seconds` ahead (see [`OggTrack::set_least_ahead`]).
    pub fn set_least_ahead(&mut self, seconds: f64) {
        self.slot.least_ahead = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    }

    /// Stops waiting for good (see [`OggTrack::give_up_waiting`]).
    pub fn give_up_waiting(&mut self, play_time: f64) {
        let mut events = Vec::new();
        self.slot.give_up_waiting(play_time, &mut events);
        self.events.extend(events);
    }

    /// The per-frame call: the pieces due for scheduling at `play_time` (a pulled source is asked
    /// for its samples first).
    pub fn update(&mut self, play_time: f64) -> Result<Vec<TrackPiece>, TrackError> {
        if self.ended {
            return Ok(Vec::new());
        }
        self.pull(play_time)?;
        let mut events = Vec::new();
        let pieces = self.slot.update(play_time, &mut events, |_| {})?;
        if events.contains(&TrackEvent::Ended) {
            self.ended = true;
            self.slot.let_go();
        }
        self.events.extend(events);
        Ok(pieces)
    }

    /// The events since the last call, in order.
    pub fn take_events(&mut self) -> Vec<TrackEvent> {
        std::mem::take(&mut self.events)
    }

    /// Sets the processing hook; None removes it.
    pub fn set_processor(&mut self, processor: Option<Box<dyn SampleProcessor>>) {
        self.slot.set_processor(processor);
    }

    /// Changes the start while nothing is scheduled yet.
    pub fn set_start(&mut self, start: TrackStart) {
        if self.slot.pipeline.is_none() {
            self.slot.start = start;
        }
    }

    /// Moves every timeline time of the track by `by` seconds (see [`OggTrack::shift_time`]).
    pub fn shift_time(&mut self, by: f64) {
        self.slot.shift_time(by);
    }

    /// Stops the track: nothing more is scheduled (the browser layer silences what was handed
    /// over, with a short fade).
    pub fn stop(&mut self) {
        self.ended = true;
        self.source = None;
        self.slot.let_go();
    }

    /// The sample rate and channel count.
    pub fn format(&self) -> (u32, usize) {
        (self.stream.sample_rate(), self.stream.channel_count())
    }

    /// The current pipeline generation.
    pub fn generation(&self) -> u32 {
        self.slot.generation
    }

    /// Where the track stands at `play_time`.
    pub fn state(&self, play_time: f64) -> TrackState {
        if self.ended {
            return TrackState::Ended;
        }
        if self.slot.waits(play_time) {
            return TrackState::Waiting;
        }
        match self.slot.buffer_state(play_time) {
            None => TrackState::Loading,
            Some(_) if self.slot.start_time().is_some_and(|start| play_time < start) => TrackState::Loading,
            Some(BufferState::Playing) => TrackState::Playing,
            Some(BufferState::Starved) => TrackState::Starved,
            Some(BufferState::Waiting) => TrackState::Waiting,
            Some(BufferState::Ended) => TrackState::Ended,
        }
    }

    /// True while the timeline must wait for this track.
    pub fn wants_timeline_to_wait(&self, play_time: f64) -> bool {
        !self.ended && self.slot.waits(play_time)
    }

    /// The timeline time of the first sample, once scheduled.
    pub fn start_time(&self) -> Option<f64> {
        self.slot.start_time()
    }

    /// The track's sound at timeline time `time`.
    pub fn analysis(&mut self, time: f64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        self.slot.analysis(time, waveform_samples, spectrum_bands)
    }
}

#[cfg(test)]
mod tests;
