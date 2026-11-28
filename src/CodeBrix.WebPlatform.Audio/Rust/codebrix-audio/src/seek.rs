//! Seeking in an Ogg/Vorbis file over RANGED READS, as a pure state machine: the planner says
//! which bytes it wants ([`SeekStep::Fetch`]), the caller fetches them (a ranged request to the
//! backend) and hands them back ([`SeekPlanner::provide`]); the planner never does I/O.
//!
//! THE FIVE STEPS.
//! 1. The start of the file: the three Vorbis header packets (needed once to decode anything).
//! 2. The end of the file: the last page's granule position is the track's length in samples.
//! 3. A guess: a byte offset in proportion to the wanted position, between the first audio page
//!    and the end.
//! 4. Corrections: each fetched range is searched for pages (resynchronising on the capture
//!    pattern and checking every page's CRC, so landing in the middle of a page is harmless); the
//!    known pages bracket the target ever more closely (interpolation on their granule positions,
//!    then a short walk forward over the last gap) until the page to start from is known: the last
//!    page whose granule position lies at least one long block before the target.
//! 5. The plan ([`SeekPlan`]): the byte offset to stream from, the target sample, and how many
//!    samples the decoder drops before it so playback begins on the exact target sample.
//!
//! Steps 1 and 2 are needed once per file: the result, [`TrackLayout`], is kept (the parsed
//! headers - a few hundred kilobytes, see [`crate::vorbis::HeaderPackets`] - and a few numbers)
//! and handed to [`SeekPlanner::with_layout`] for every later seek of the same file
//! (a loop back to its loop start, a seek by the user), which then starts at step 3.
//!
//! POSITIONS COUNT FROM THE FILE'S FIRST SAMPLE. A file whose granule positions do not begin at 0
//! (a recording cut out of a live stream) has a TIME ORIGIN (see [`crate::vorbis`]): step 1 also
//! reads the first audio page to find it, and targets, plans and the layout's length are all
//! counted from it, as the decoders count (the granule positions of the pages, which the search
//! compares, stay in the file's own numbering inside the planner).
//!
//! Small and edge cases: a target at 0, or before the first page that can be started from, plans
//! a start from the first audio page; a target at or after the end plans [`SeekPlan::AtEnd`]; a
//! file small enough to arrive in the first range needs no other request. A file holding more than
//! one logical stream (chained or multiplexed) is refused with [`SeekError::MultipleStreams`], as
//! the decoder refuses it. A file that changed between requests (a different ETag) is refused
//! with [`SeekError::FileChanged`], so that the caller starts again.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use crate::ogg_pages::{pages_in, PageHeader};
use crate::vorbis::{DecodeError, DecoderState, HeaderError, VorbisHeaders, VorbisStreamDecoder};

/// Which bytes of a file to fetch. The same three shapes as the platform client's ranged requests:
/// from an offset to the end, a span, or the last bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ByteRange {
    /// From `start` to the end of the file.
    From {
        /// The first byte wanted.
        start: u64,
    },
    /// `length` bytes from `start` (fewer when the file ends first).
    Span {
        /// The first byte wanted.
        start: u64,
        /// How many bytes.
        length: u64,
    },
    /// The last `length` bytes of the file.
    Last {
        /// How many bytes.
        length: u64,
    },
}

/// What the planner learned about a file in steps 1 and 2; kept for later seeks of the same file.
#[derive(Clone, Debug)]
pub struct TrackLayout {
    /// The parsed Vorbis headers (with the offset of the first audio page).
    pub headers: Arc<VorbisHeaders>,
    /// The size of the whole file in bytes.
    pub total_size: u64,
    /// The position just after the track's last sample, counted from the time origin (the last
    /// page's granule position minus the origin): its length in samples.
    pub end_position: u64,
    /// The granule position the file's first sample has (0 for most files; larger for a
    /// recording cut out of a live stream). Every position the planner and the decoders give is
    /// counted from it.
    pub time_origin: u64,
    /// The ETag of the answers the layout was learned from (None when the server sent none): a
    /// later seek with this layout compares its answers with it, so a file replaced on the server
    /// between two seeks is noticed (and planned again) instead of read at the old file's offsets.
    pub etag: Option<String>,
}

impl TrackLayout {
    /// The track's length in seconds.
    pub fn duration_seconds(&self) -> f64 {
        self.end_position as f64 / self.headers.sample_rate() as f64
    }
}

/// Where playback starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekPlan {
    /// Decode from the first audio page (the start of the track), dropping the samples before
    /// `target`. Make the decoder with [`VorbisStreamDecoder::from_audio_start`] and stream the
    /// file from `byte_offset`.
    FromAudioStart {
        /// Where to stream from (the first audio page).
        byte_offset: u64,
        /// The target sample: the first one playback gives.
        target: u64,
    },
    /// Decode from a page in the middle. Make the decoder with
    /// [`VorbisStreamDecoder::mid_stream`]`(headers, byte_offset, target)`, counting from the
    /// layout's [`time_origin`](TrackLayout::time_origin) (or let [`SeekPlan::decoder`] make it),
    /// and stream the file from `byte_offset`.
    FromPage {
        /// Where to stream from (the start of the page).
        byte_offset: u64,
        /// The target sample: the first one playback gives.
        target: u64,
        /// The position of the first sample decoding from that page yields.
        first_position: u64,
        /// The samples the decoder drops before the target (`target - first_position`).
        discard: u64,
    },
    /// The target is at or after the end of the track: nothing to play.
    AtEnd,
}

impl SeekPlan {
    /// The byte offset to stream from; None for [`SeekPlan::AtEnd`].
    pub fn byte_offset(&self) -> Option<u64> {
        match self {
            SeekPlan::FromAudioStart { byte_offset, .. } | SeekPlan::FromPage { byte_offset, .. } => Some(*byte_offset),
            SeekPlan::AtEnd => None,
        }
    }

    /// The decoder to feed with the bytes from [`byte_offset`](Self::byte_offset) on; None for
    /// [`SeekPlan::AtEnd`].
    pub fn decoder(&self, layout: &TrackLayout) -> Option<VorbisStreamDecoder> {
        match *self {
            SeekPlan::FromAudioStart { target, .. } => Some(VorbisStreamDecoder::from_audio_start(layout.headers.clone(), target)),
            SeekPlan::FromPage { byte_offset, target, .. } => Some(VorbisStreamDecoder::mid_stream(layout.headers.clone(), byte_offset, target).with_time_origin(layout.time_origin)),
            SeekPlan::AtEnd => None,
        }
    }
}

/// What to do next.
#[derive(Clone, Debug)]
pub enum SeekStep {
    /// Fetch these bytes and hand them to [`SeekPlanner::provide`].
    Fetch(ByteRange),
    /// The plan is ready.
    Ready {
        /// What is known about the file (keep it for the next seek).
        layout: Arc<TrackLayout>,
        /// Where to start.
        plan: SeekPlan,
    },
}

/// Where to seek to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeekTarget {
    /// A sample position (per channel) in the track's sample rate.
    Sample(u64),
    /// A time in seconds from the start of the track (turned into a sample once the sample rate is
    /// known).
    Seconds(f64),
}

/// Why a seek cannot be planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeekError {
    /// The file is not an Ogg file.
    NotOgg,
    /// The file is not Ogg/Vorbis, or its headers are damaged.
    Header(HeaderError),
    /// The file holds more than one logical stream (chained or multiplexed): not supported.
    MultipleStreams,
    /// The file changed between two requests (its ETag differs): start the seek again.
    FileChanged,
    /// The bytes handed back are not those asked for (the text says how).
    UnexpectedBytes(String),
    /// No audio page could be found in the file.
    NoAudio,
    /// The planner asked for more ranges than its limit without finding the page (a damaged file).
    TooManyRequests,
}

impl fmt::Display for SeekError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeekError::NotOgg => f.write_str("the file is not an Ogg file"),
            SeekError::Header(error) => error.fmt(f),
            SeekError::MultipleStreams => f.write_str("the file holds more than one Ogg stream (chained or multiplexed); not supported"),
            SeekError::FileChanged => f.write_str("the file changed between two requests"),
            SeekError::UnexpectedBytes(what) => write!(f, "the bytes handed back are not those asked for: {what}"),
            SeekError::NoAudio => f.write_str("no audio page was found in the file"),
            SeekError::TooManyRequests => f.write_str("too many requests without finding the page to start from"),
        }
    }
}

impl std::error::Error for SeekError {}

/// How much the planner asks for at each step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeekOptions {
    /// The first range from the start of the file (doubled while the headers are incomplete).
    pub head_bytes: u64,
    /// The range from the end of the file (quadrupled while no page with a position is in it).
    pub tail_bytes: u64,
    /// The range of each guess or correction.
    pub probe_bytes: u64,
    /// The most ranges one seek may ask for.
    pub max_requests: usize,
}

impl Default for SeekOptions {
    fn default() -> Self {
        SeekOptions { head_bytes: 16 * 1024, tail_bytes: 64 * 1024, probe_bytes: 16 * 1024, max_requests: 48 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Head,
    Tail,
    Probe,
    Done,
}

/// The seek planner for one seek. See the module documentation for the steps.
///
/// ```
/// use codebrix_audio::seek::{ByteRange, SeekPlanner, SeekStep, SeekTarget};
///
/// let file: &[u8] = include_bytes!("../fixtures/ogg/mono-22050-q0-clicks-75s.ogg");
/// let total = file.len() as u64;
/// let mut planner = SeekPlanner::new(total, SeekTarget::Seconds(42.5));
/// let mut step = planner.start().unwrap();
/// let (layout, plan) = loop {
///     match step {
///         SeekStep::Fetch(range) => {
///             // The caller performs the ranged request; here, a slice of the file.
///             let (start, end) = match range {
///                 ByteRange::From { start } => (start, total),
///                 ByteRange::Span { start, length } => (start, (start + length).min(total)),
///                 ByteRange::Last { length } => (total.saturating_sub(length), total),
///             };
///             step = planner.provide(start, &file[start as usize..end as usize], None).unwrap();
///         }
///         SeekStep::Ready { layout, plan } => break (layout, plan),
///     }
/// };
/// let mut decoder = plan.decoder(&layout).unwrap();
/// decoder.push_bytes(&file[plan.byte_offset().unwrap() as usize..]);
/// let first = decoder.decode(100).unwrap().piece.unwrap();
/// assert_eq!(first.position, (42.5 * 22050.0) as u64);
/// ```
pub struct SeekPlanner {
    options: SeekOptions,
    total_size: u64,
    target: SeekTarget,
    target_sample: u64,
    stage: Stage,
    layout: Option<Arc<TrackLayout>>,
    head: Vec<u8>,
    tail_length: u64,
    chunks: Vec<(u64, Vec<u8>)>,
    pages: BTreeMap<u64, PageHeader>,
    unusable: Vec<u64>,
    pending: Option<ByteRange>,
    requests: usize,
    etag: Option<String>,
    serial: Option<u32>,
}

impl SeekPlanner {
    /// A planner for a file of `total_size` bytes that knows nothing about it yet (it starts with
    /// step 1).
    pub fn new(total_size: u64, target: SeekTarget) -> SeekPlanner {
        SeekPlanner::with_options(total_size, target, SeekOptions::default())
    }

    /// As [`new`](Self::new), with the range sizes given.
    pub fn with_options(total_size: u64, target: SeekTarget, options: SeekOptions) -> SeekPlanner {
        SeekPlanner {
            options,
            total_size,
            target,
            target_sample: 0,
            stage: Stage::Head,
            layout: None,
            head: Vec::new(),
            tail_length: options.tail_bytes,
            chunks: Vec::new(),
            pages: BTreeMap::new(),
            unusable: Vec::new(),
            pending: None,
            requests: 0,
            etag: None,
            serial: None,
        }
    }

    /// A planner for a file whose layout an earlier seek learned: it starts with step 3.
    pub fn with_layout(layout: Arc<TrackLayout>, target: SeekTarget) -> SeekPlanner {
        let mut planner = SeekPlanner::new(layout.total_size, target);
        planner.serial = Some(layout.headers.serial());
        planner.etag = layout.etag.clone();
        planner.layout = Some(layout);
        planner.stage = Stage::Probe;
        planner
    }

    /// The number of ranges asked for so far.
    pub fn requests(&self) -> usize {
        self.requests
    }

    /// The first step.
    pub fn start(&mut self) -> Result<SeekStep, SeekError> {
        self.advance()
    }

    /// Takes the bytes of the range asked for: `start` is the offset in the file of the first
    /// byte (the platform client's `FilePart::start`), `etag` the answer's ETag when it has one.
    /// Returns the next step.
    pub fn provide(&mut self, start: u64, bytes: &[u8], etag: Option<&str>) -> Result<SeekStep, SeekError> {
        if let Some(etag) = etag {
            match &self.etag {
                None => self.etag = Some(etag.to_string()),
                Some(known) if known != etag => return Err(SeekError::FileChanged),
                Some(_) => {}
            }
        }
        if self.pending.take().is_none() {
            return Err(SeekError::UnexpectedBytes("no range was asked for".to_string()));
        }
        if start + bytes.len() as u64 > self.total_size {
            return Err(SeekError::UnexpectedBytes(format!("bytes {start}..{} run past the end of the file ({})", start + bytes.len() as u64, self.total_size)));
        }
        match self.stage {
            Stage::Head => {
                if start != self.head.len() as u64 {
                    return Err(SeekError::UnexpectedBytes(format!("expected bytes from {}, got from {start}", self.head.len())));
                }
                self.head.extend_from_slice(bytes);
                self.chunks.push((start, bytes.to_vec()));
            }
            Stage::Tail => {
                if start + bytes.len() as u64 != self.total_size {
                    return Err(SeekError::UnexpectedBytes("the end of the file was asked for".to_string()));
                }
                self.take_tail(start, bytes)?;
            }
            Stage::Probe => {
                self.record_pages(start, bytes)?;
                self.chunks.push((start, bytes.to_vec()));
            }
            Stage::Done => return Err(SeekError::UnexpectedBytes("the plan is already made".to_string())),
        }
        self.advance()
    }

    fn fetch(&mut self, range: ByteRange) -> Result<SeekStep, SeekError> {
        self.requests += 1;
        if self.requests > self.options.max_requests {
            return Err(SeekError::TooManyRequests);
        }
        self.pending = Some(range);
        Ok(SeekStep::Fetch(range))
    }

    fn advance(&mut self) -> Result<SeekStep, SeekError> {
        loop {
            match self.stage {
                Stage::Head => {
                    if let Some(step) = self.read_head()? {
                        return Ok(step);
                    }
                }
                Stage::Tail => {
                    let length = self.tail_length.min(self.total_size);
                    return self.fetch(ByteRange::Last { length });
                }
                Stage::Probe => return self.probe(),
                Stage::Done => return Err(SeekError::UnexpectedBytes("the plan is already made".to_string())),
            }
        }
    }

    /// Step 1. Some(step) to ask for bytes; None when the headers are read and the stage moved on.
    fn read_head(&mut self) -> Result<Option<SeekStep>, SeekError> {
        if !self.head.is_empty() {
            let mut decoder = VorbisStreamDecoder::new();
            decoder.push_bytes(&self.head);
            let complete = self.head.len() as u64 >= self.total_size;
            if complete {
                decoder.end_of_bytes();
            }
            match decoder.decode(0) {
                Err(DecodeError::NotOgg) => return Err(SeekError::NotOgg),
                Err(DecodeError::Header(error)) => return Err(SeekError::Header(error)),
                Err(DecodeError::MultipleStreams { .. }) => return Err(SeekError::MultipleStreams),
                Ok(_) => {}
            }
            if let Some(headers) = decoder.headers().cloned() {
                // The first audio page gives the time origin: decode on until the decoder knows it
                // (one or two packets), or the bytes run out.
                while decoder.time_origin().is_none() {
                    match decoder.decode(1) {
                        Ok(decoded) if decoded.state == DecoderState::Ready => {}
                        Ok(_) => break,
                        Err(DecodeError::MultipleStreams { .. }) => return Err(SeekError::MultipleStreams),
                        Err(DecodeError::NotOgg) => return Err(SeekError::NotOgg),
                        Err(DecodeError::Header(error)) => return Err(SeekError::Header(error)),
                    }
                }
                if decoder.time_origin().is_some() || complete {
                    self.serial = Some(headers.serial());
                    self.record_pages(0, &self.head.clone())?;
                    let time_origin = decoder.time_origin().unwrap_or(0);
                    self.layout = Some(Arc::new(TrackLayout { headers, total_size: self.total_size, end_position: 0, time_origin, etag: self.etag.clone() }));
                    self.stage = Stage::Tail;
                    return Ok(None);
                }
            }
            if complete {
                return Err(SeekError::Header(HeaderError::Malformed("the file ends before its headers do".to_string())));
            }
        }
        let have = self.head.len() as u64;
        let length = if have == 0 { self.options.head_bytes } else { have };
        let length = length.min(self.total_size - have).max(1);
        self.fetch(ByteRange::Span { start: have, length }).map(Some)
    }

    /// Step 2: the last page with a granule position in the tail.
    fn take_tail(&mut self, start: u64, bytes: &[u8]) -> Result<(), SeekError> {
        self.record_pages(start, bytes)?;
        self.chunks.push((start, bytes.to_vec()));
        let audio_start = self.layout.as_ref().map_or(0, |l| l.headers.audio_start());
        let last = self.pages.range(start.max(audio_start)..).rev().find_map(|(_, h)| h.granule_position());
        match last {
            Some(last_granule) => {
                let layout = self.layout.as_ref().ok_or(SeekError::NoAudio)?;
                let mut layout = TrackLayout::clone(layout);
                layout.end_position = last_granule.saturating_sub(layout.time_origin);
                self.layout = Some(Arc::new(layout));
                self.stage = Stage::Probe;
            }
            None if start <= audio_start => return Err(SeekError::NoAudio),
            None => self.tail_length = self.tail_length.saturating_mul(4),
        }
        Ok(())
    }

    fn record_pages(&mut self, start: u64, bytes: &[u8]) -> Result<(), SeekError> {
        for (offset, header) in pages_in(bytes) {
            let offset = start + offset as u64;
            if let Some(serial) = self.serial {
                if header.serial != serial || (header.first_of_stream && offset != 0) {
                    return Err(SeekError::MultipleStreams);
                }
            }
            self.pages.insert(offset, header);
        }
        Ok(())
    }

    /// Steps 3 to 5.
    fn probe(&mut self) -> Result<SeekStep, SeekError> {
        let layout = self.layout.clone().ok_or(SeekError::NoAudio)?;
        let headers = &layout.headers;
        self.target_sample = match self.target {
            SeekTarget::Sample(sample) => sample,
            SeekTarget::Seconds(seconds) => (seconds.max(0.0) * headers.sample_rate() as f64).round() as u64,
        };
        let target = self.target_sample;
        if target >= layout.end_position {
            return Ok(self.ready(layout, SeekPlan::AtEnd));
        }
        let audio_start = headers.audio_start();
        // The pages' granule positions are in the file's own numbering: the threshold is too.
        let threshold = (target + layout.time_origin).checked_sub(headers.block_sizes().1 as u64).filter(|t| *t >= layout.time_origin);
        loop {
            // The best page to start from: the last known one at or before the threshold.
            let low = threshold.and_then(|threshold| {
                self.pages
                    .range(audio_start..)
                    .rev()
                    .find(|(offset, h)| !h.last_of_stream && !self.unusable.contains(offset) && h.granule_position().is_some_and(|g| g <= threshold))
                    .map(|(offset, h)| (*offset, *h))
            });
            // Walk forward from it over known pages to the first page past the threshold. Fetched
            // bytes with no page in them up to the next known page are damage (a page whose CRC
            // fails): the walk steps over them, as the decoder does, instead of asking for ever
            // more bytes at a place where no page will ever be found.
            let mut at = low.map_or(audio_start, |(offset, h)| offset + h.page_len() as u64);
            let walked_to = loop {
                match self.pages.get(&at) {
                    Some(h) if h.granule_position().is_none() && !h.last_of_stream => at += h.page_len() as u64,
                    Some(_) => break None,
                    None if at >= self.total_size => break None,
                    None => match self.damage_ends_at(at) {
                        Some(next) => at = next,
                        None => break Some(at),
                    },
                }
            };
            if let Some(unknown) = walked_to {
                return self.fetch_toward(unknown, low, threshold.unwrap_or(layout.time_origin), &layout);
            }
            let Some((offset, _)) = low else {
                return Ok(self.ready(layout.clone(), SeekPlan::FromAudioStart { byte_offset: audio_start, target }));
            };
            match self.first_position_from(offset, at, &layout) {
                Some(first) if first <= target => {
                    let plan = SeekPlan::FromPage { byte_offset: offset, target, first_position: first, discard: target - first };
                    return Ok(self.ready(layout.clone(), plan));
                }
                _ => self.unusable.push(offset),
            }
        }
    }

    /// Asks for the bytes at `unknown` (the end of the known run after the best page), or - when
    /// the gap to the nearest known page past the threshold is wide - for a guess in proportion.
    fn fetch_toward(&mut self, unknown: u64, low: Option<(u64, PageHeader)>, threshold: u64, layout: &TrackLayout) -> Result<SeekStep, SeekError> {
        // A probe holds at least two whole pages of the largest size seen, so that it always finds
        // one wherever it lands.
        let largest_page = self.pages.values().map(|h| h.page_len() as u64).max().unwrap_or(0);
        let probe = self.options.probe_bytes.max(3 * largest_page);
        let file_end = layout.end_position + layout.time_origin;
        let (low_offset, low_granule) = low.map_or((layout.headers.audio_start(), layout.time_origin), |(o, h)| (o, h.granule_position().unwrap_or(layout.time_origin)));
        let high = self
            .pages
            .range(unknown..)
            .find(|(_, h)| h.granule_position().is_some_and(|g| g > threshold))
            .map(|(o, h)| (*o, h.granule_position().unwrap_or(file_end)));
        let (high_offset, high_granule) = high.unwrap_or((self.total_size, file_end));
        let gap = high_offset.saturating_sub(unknown);
        if gap > probe && high_granule > low_granule {
            let fraction = (threshold.saturating_sub(low_granule)) as f64 / (high_granule - low_granule) as f64;
            let guess = low_offset as f64 + fraction * (high_offset - low_offset) as f64 - probe as f64 / 2.0;
            let guess = (guess.max(unknown as f64) as u64).min(high_offset.saturating_sub(probe));
            let guess_known = self.chunks.iter().any(|(start, bytes)| *start <= guess && guess < start + bytes.len() as u64);
            if guess > unknown && !guess_known {
                let length = probe.min(self.total_size - guess);
                return self.fetch(ByteRange::Span { start: guess, length });
            }
        }
        // A short walk forward. A page longer than one probe is fetched whole on the next request.
        let longest = self.chunks.iter().filter(|(start, _)| *start == unknown).map(|(_, b)| b.len() as u64).max().unwrap_or(0);
        let length = if longest > 0 { (longest * 2).max(crate::ogg_pages::MAX_PAGE_LEN as u64) } else { probe };
        let length = length.min(self.total_size - unknown);
        if longest >= self.total_size - unknown {
            // Everything to the end is known and holds no page there: the run ends at the file's
            // end.
            self.pages.insert(unknown, PageHeader { continued: false, first_of_stream: false, last_of_stream: true, granule: u64::MAX, serial: 0, sequence: 0, header_len: 0, body_len: 0 });
            return self.probe();
        }
        self.fetch(ByteRange::Span { start: unknown, length })
    }

    /// When the bytes from `at` up to the next known page have been fetched and hold no page (a
    /// damaged one), that next page's offset.
    fn damage_ends_at(&self, at: u64) -> Option<u64> {
        let (&next, _) = self.pages.range(at + 1..).next()?;
        let bytes = self.cached(at, next)?;
        pages_in(&bytes).is_empty().then_some(next)
    }

    /// Where decoding from the page at `offset` starts giving samples, from the cached bytes
    /// `offset..until` (and the page that starts at `until`).
    fn first_position_from(&self, offset: u64, until: u64, layout: &TrackLayout) -> Option<u64> {
        let end = self.pages.get(&until).map_or(until, |h| until + h.page_len() as u64);
        let bytes = self.cached(offset, end)?;
        let mut decoder = VorbisStreamDecoder::mid_stream(layout.headers.clone(), offset, 0).with_time_origin(layout.time_origin);
        decoder.push_bytes(&bytes);
        decoder.end_of_bytes();
        decoder.decode(1).ok()?.piece.map(|p| p.position)
    }

    /// The cached bytes `start..end`, joined from the fetched ranges; None when a part is missing.
    fn cached(&self, start: u64, end: u64) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity((end - start) as usize);
        let mut at = start;
        while at < end {
            let (chunk_start, bytes) = self.chunks.iter().filter(|(s, b)| *s <= at && at < s + b.len() as u64).max_by_key(|(s, b)| s + b.len() as u64)?;
            let from = (at - chunk_start) as usize;
            let to = ((end - chunk_start) as usize).min(bytes.len());
            out.extend_from_slice(&bytes[from..to]);
            at = chunk_start + to as u64;
        }
        Some(out)
    }

    fn ready(&mut self, layout: Arc<TrackLayout>, plan: SeekPlan) -> SeekStep {
        self.stage = Stage::Done;
        self.chunks.clear();
        self.head.clear();
        SeekStep::Ready { layout, plan }
    }
}

#[cfg(test)]
mod tests;
