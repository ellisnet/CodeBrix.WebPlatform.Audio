//! Push decoding of Ogg/Vorbis: bytes go in as they arrive (in pieces of any size, page
//! boundaries anywhere inside them), samples come out with exact positions, a slice at a time.
//!
//! HOW THE POSITIONS ARE EXACT. A Vorbis page's granule position is the sample position just
//! after the last packet that ends on the page, counted the way the specification counts (each
//! packet from the centre of the previous window to the centre of its own). lewton returns a
//! packet's samples in a different split (it returns the flat part before a long block's right
//! slope at once), so its running sample count is not the specification's at every packet; but
//! its output, concatenated, is the same sequence of samples. So the decoder anchors ONCE - on the
//! first page it decodes from (the start of the stream, or the first page after a seek or a gap) -
//! working back from that page's granule position with the block sizes of its packets
//! ([`ModeTable`](super::modes::ModeTable)), and from then on counts lewton's samples. Each page
//! end is checked against its granule position (and re-anchored, counted in
//! [`VorbisStreamDecoder::corrections`], should a stream ever disagree).
//!
//! THE START AND THE END. At the start of a stream the first packet only primes the decoder (it
//! returns nothing), and when the first audio page's granule position is smaller than what its
//! packets decode to, the surplus at the start is dropped (the specification's rule for streams
//! that begin part-way into their first block). At the end, nothing past the last page's granule
//! position is returned.
//!
//! POSITIONS COUNT FROM THE FILE'S FIRST SAMPLE. A stream whose first audio page's granule
//! position is LARGER than what its packets decode to begins at a later time (a recording cut out
//! of a live stream: its numbering goes on from the broadcast). As libvorbisfile and ffmpeg do,
//! the decoder takes that beginning as the stream's TIME ORIGIN and gives every position, the end
//! position and `discard_before` relative to it: position 0 is the first sample of the file, and
//! the end position is the track's length. For every other stream the origin is 0. A decoder that
//! starts on the first audio page works the origin out itself ([`time_origin`](VorbisStreamDecoder::time_origin));
//! one that starts in the middle is told it ([`with_time_origin`](VorbisStreamDecoder::with_time_origin),
//! which the seek planner's layout carries). After a seek (decoding from a page in the middle) the packet that
//! continues from the page before is dropped, the first whole packet primes the decoder (its
//! overlap with the dropped packet is discarded), and samples before the wanted position are
//! dropped, so the first sample returned is exactly the one asked for.
//!
//! ONE LOGICAL STREAM ONLY. A second stream (a chained file - one Ogg/Vorbis file appended to
//! another - or a multiplexed one) is refused with [`DecodeError::MultipleStreams`] when its first
//! page is met. The library is for files served by the application's backend; such files are not
//! chained.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;

use lewton::audio::{read_audio_packet_generic, PreviousWindowRight};
use ogg::reading::BasePacketReader;

use super::headers::{HeaderCollector, HeaderError, VorbisHeaders};
use crate::ogg_pages::{find_page, PageSearch};
use crate::pcm::PcmPiece;

/// Why decoding cannot go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The bytes are not an Ogg file (no page found where the file should start).
    NotOgg,
    /// The Ogg file does not carry Vorbis (Opus, FLAC, video, ...), or its headers are damaged.
    Header(HeaderError),
    /// A second logical stream was found (a chained or multiplexed file): not supported.
    MultipleStreams {
        /// The serial number of the stream being decoded.
        first: u32,
        /// The serial number of the other stream.
        other: u32,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::NotOgg => f.write_str("the bytes are not an Ogg file"),
            DecodeError::Header(error) => error.fmt(f),
            DecodeError::MultipleStreams { first, other } => write!(
                f,
                "the file holds more than one Ogg stream (serials {first:#010x} and {other:#010x}); chained and multiplexed files are not supported"
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<HeaderError> for DecodeError {
    fn from(error: HeaderError) -> Self {
        DecodeError::Header(error)
    }
}

/// Where the decoder stands after a call to [`VorbisStreamDecoder::decode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecoderState {
    /// More samples can be decoded from the bytes already given: call `decode` again (in this
    /// frame or the next).
    Ready,
    /// Everything given has been decoded: push more bytes.
    NeedMoreBytes,
    /// The end of the stream was reached (its last page, or the end of the bytes): nothing more
    /// will come.
    Finished,
}

/// The result of one slice of decoding.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    /// The samples decoded in this slice, if any: one contiguous piece with the exact position of
    /// its first sample.
    pub piece: Option<PcmPiece>,
    /// What to do next.
    pub state: DecoderState,
}

/// Where a decoder starts in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// From byte 0: the headers come first.
    FileStart,
    /// From the first audio page (the headers are already known): the start of the audio.
    AudioStart,
    /// From a page in the middle (the headers are already known).
    MidStream,
}

enum Queued {
    /// The packets that end on one page, with the page's granule position.
    Page { granule: Option<u64>, last_of_stream: bool, packets: VecDeque<Vec<u8>> },
    /// Pages were lost (damage or a hole): decoding starts again at the next page.
    Gap,
}

/// An Ogg/Vorbis decoder that is fed bytes as they arrive and decodes a slice at a time.
///
/// ```
/// use codebrix_audio::vorbis::{DecoderState, VorbisStreamDecoder};
///
/// let file = include_bytes!("../../fixtures/ogg/mono-44100-q4-sine440-2s.ogg");
/// let mut decoder = VorbisStreamDecoder::new();
/// let mut samples = 0;
/// for piece in file.chunks(1000) {
///     decoder.push_bytes(piece);
///     // Decode at most 20 ms of audio per call, as a frame loop would.
///     loop {
///         let decoded = decoder.decode_milliseconds(20.0).unwrap();
///         samples += decoded.piece.map_or(0, |p| p.frames());
///         if decoded.state != DecoderState::Ready {
///             break;
///         }
///     }
/// }
/// decoder.end_of_bytes();
/// while let Some(piece) = decoder.decode(usize::MAX).unwrap().piece {
///     samples += piece.frames();
/// }
/// assert_eq!(samples, 88200);
/// ```
pub struct VorbisStreamDecoder {
    start: Origin,
    headers: Option<Arc<VorbisHeaders>>,
    collector: HeaderCollector,
    serial: Option<u32>,
    buffer: Vec<u8>,
    consumed: usize,
    buffer_offset: u64,
    bytes_ended: bool,
    packets: BasePacketReader,
    pages_seen: u64,
    expected_sequence: Option<u32>,
    queue: VecDeque<Queued>,
    window: PreviousWindowRight,
    next_position: Option<i64>,
    anchor_at_stream_start: bool,
    origin: Option<u64>,
    discard_before: u64,
    end_position: Option<u64>,
    end_reached: bool,
    ready: VecDeque<PcmPiece>,
    corrections: u64,
    error: Option<DecodeError>,
}

impl Default for VorbisStreamDecoder {
    fn default() -> Self {
        VorbisStreamDecoder::new()
    }
}

impl VorbisStreamDecoder {
    /// A decoder for a whole file from its first byte: the headers are read from the bytes.
    pub fn new() -> VorbisStreamDecoder {
        VorbisStreamDecoder::with_start(Origin::FileStart, None, 0, 0)
    }

    /// A decoder for the audio of a stream whose headers are already known, fed from the first
    /// audio page ([`VorbisHeaders::audio_start`]) - for playing a track again from its start, or
    /// a loop, without reading the headers again. Samples before `discard_before` are dropped.
    pub fn from_audio_start(headers: Arc<VorbisHeaders>, discard_before: u64) -> VorbisStreamDecoder {
        let offset = headers.audio_start();
        VorbisStreamDecoder::with_start(Origin::AudioStart, Some(headers), offset, discard_before)
    }

    /// A decoder for a stream whose headers are already known, fed from `byte_offset` in the
    /// middle of the file (normally the start of a page chosen by the seek planner; bytes before
    /// the next page are skipped). Samples before `discard_before` are dropped, so the first sample
    /// returned is at that position (or at the first position the stream has after it).
    pub fn mid_stream(headers: Arc<VorbisHeaders>, byte_offset: u64, discard_before: u64) -> VorbisStreamDecoder {
        VorbisStreamDecoder::with_start(Origin::MidStream, Some(headers), byte_offset, discard_before)
    }

    fn with_start(start: Origin, headers: Option<Arc<VorbisHeaders>>, offset: u64, discard_before: u64) -> VorbisStreamDecoder {
        let mut packets = BasePacketReader::new();
        if start != Origin::FileStart {
            // Tells the packet reader that the bytes do not begin with the stream's first page.
            packets.update_after_seek();
        }
        let serial = headers.as_ref().map(|h| h.serial());
        VorbisStreamDecoder {
            start,
            headers,
            collector: HeaderCollector::default(),
            serial,
            buffer: Vec::new(),
            consumed: 0,
            buffer_offset: offset,
            bytes_ended: false,
            packets,
            pages_seen: 0,
            expected_sequence: None,
            queue: VecDeque::new(),
            window: PreviousWindowRight::new(),
            next_position: None,
            anchor_at_stream_start: start != Origin::MidStream,
            origin: None,
            discard_before,
            end_position: None,
            end_reached: false,
            ready: VecDeque::new(),
            corrections: 0,
            error: None,
        }
    }

    /// The same decoder counting its positions from `origin` (a granule position of the file):
    /// for a decoder started in the middle of a stream whose numbering does not begin at 0, the
    /// origin a decoder from the start of the same file found ([`time_origin`](Self::time_origin);
    /// the seek planner keeps it in [`TrackLayout::time_origin`](crate::seek::TrackLayout::time_origin)
    /// and [`SeekPlan::decoder`](crate::seek::SeekPlan::decoder) passes it). A decoder that starts
    /// on the first audio page works its origin out itself and keeps that one.
    pub fn with_time_origin(mut self, origin: u64) -> VorbisStreamDecoder {
        self.origin = Some(origin);
        self
    }

    /// The granule position the decoder counts its positions from (see the module documentation):
    /// known once the first audio page has been decoded (0 for a stream whose numbering begins at
    /// 0), or as given with [`with_time_origin`](Self::with_time_origin). A decoder started in the
    /// middle without an origin, or one whose first audio page was lost, counts from 0.
    pub fn time_origin(&self) -> Option<u64> {
        self.origin
    }

    fn origin_or_zero(&self) -> i64 {
        self.origin.unwrap_or(0) as i64
    }

    /// Gives the decoder the next bytes of the file, in the order they arrive. Cheap: the work is
    /// done by [`decode`](Self::decode).
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        if self.bytes_ended {
            return;
        }
        self.buffer.extend_from_slice(bytes);
    }

    /// Says that no more bytes will come (the download is complete, or was stopped). The decoder
    /// then decodes what it has and finishes.
    pub fn end_of_bytes(&mut self) {
        self.bytes_ended = true;
    }

    /// The headers, once they have been read (at once for a decoder made with known headers).
    pub fn headers(&self) -> Option<&Arc<VorbisHeaders>> {
        self.headers.as_ref()
    }

    /// The position of the next sample [`decode`](Self::decode) will return, once known
    /// (counted from the time origin).
    pub fn position(&self) -> Option<u64> {
        if let Some(first) = self.ready.front() {
            return Some(first.position);
        }
        let origin = self.origin_or_zero();
        self.next_position.map(|p| (p - origin).max(0) as u64).map(|p| p.max(self.discard_before))
    }

    /// The position just after the stream's last sample, once its last page has been read
    /// (counted from the time origin: the track's length in samples).
    pub fn end_position(&self) -> Option<u64> {
        self.end_position.map(|end| end.saturating_sub(self.origin.unwrap_or(0)))
    }

    /// The number of bytes given but not yet turned into pages.
    pub fn buffered_bytes(&self) -> usize {
        self.buffer.len() - self.consumed
    }

    /// How often a page's granule position disagreed with the decoder's own count and the count
    /// was corrected (0 for every well-formed stream).
    pub fn corrections(&self) -> u64 {
        self.corrections
    }

    /// Decodes for about `milliseconds` of AUDIO (not of time spent): at most that many
    /// milliseconds of samples at the stream's sample rate are returned. Before the headers are
    /// known it decodes them and returns no samples.
    pub fn decode_milliseconds(&mut self, milliseconds: f64) -> Result<Decoded, DecodeError> {
        let rate = self.headers.as_ref().map_or(48_000, |h| h.sample_rate()) as f64;
        let frames = (milliseconds.max(0.0) * rate / 1000.0).floor() as usize;
        self.decode(frames.max(1))
    }

    /// Decodes until at most `max_frames` samples (per channel) are ready, and returns them as one
    /// contiguous piece (fewer when the bytes run out, a gap in the stream ends the piece, or the
    /// stream ends). Samples decoded beyond `max_frames` are kept for the next call, so the slice
    /// never returns more than asked.
    pub fn decode(&mut self, max_frames: usize) -> Result<Decoded, DecodeError> {
        self.decode_while(max_frames, &mut || true)
    }

    /// As [`decode`](Self::decode), and also stops after any packet when `keep_going` returns
    /// false: the caller's own time budget (for example a check of the browser's clock).
    pub fn decode_while(&mut self, max_frames: usize, keep_going: &mut dyn FnMut() -> bool) -> Result<Decoded, DecodeError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let result = self.decode_inner(max_frames, keep_going);
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        result
    }

    fn decode_inner(&mut self, max_frames: usize, keep_going: &mut dyn FnMut() -> bool) -> Result<Decoded, DecodeError> {
        let mut out_of_bytes = false;
        while (self.ready_frames() < max_frames || self.headers.is_none()) && !self.ready_has_break() {
            if self.decode_next_packet() {
                if !keep_going() {
                    break;
                }
                continue;
            }
            if self.end_reached {
                break;
            }
            if !self.read_next_page()? {
                out_of_bytes = true;
                break;
            }
        }
        let piece = self.take_ready(max_frames);
        let state = if !self.ready.is_empty() || self.has_queued_packets() {
            DecoderState::Ready
        } else if self.end_reached || (out_of_bytes && self.bytes_ended) {
            DecoderState::Finished
        } else if out_of_bytes {
            DecoderState::NeedMoreBytes
        } else {
            DecoderState::Ready
        };
        Ok(Decoded { piece, state })
    }

    fn ready_frames(&self) -> usize {
        self.ready.front().map_or(0, |first| {
            let mut frames = 0;
            let mut position = first.position;
            for piece in &self.ready {
                if piece.position != position {
                    break;
                }
                frames += piece.frames();
                position = piece.end_position();
            }
            frames
        })
    }

    fn ready_has_break(&self) -> bool {
        self.ready.iter().zip(self.ready.iter().skip(1)).any(|(a, b)| a.end_position() != b.position)
    }

    fn take_ready(&mut self, max_frames: usize) -> Option<PcmPiece> {
        let first = self.ready.pop_front()?;
        let mut piece = first;
        while piece.frames() < max_frames {
            match self.ready.front() {
                Some(next) if next.position == piece.end_position() => {
                    let next = self.ready.pop_front().unwrap_or_default();
                    for (channel, more) in piece.channels.iter_mut().zip(next.channels) {
                        channel.extend(more);
                    }
                }
                _ => break,
            }
        }
        if piece.frames() > max_frames {
            let mut rest = piece.clone();
            rest.trim_front(max_frames);
            piece.truncate(max_frames);
            self.ready.push_front(rest);
        }
        if piece.is_empty() {
            None
        } else {
            Some(piece)
        }
    }

    fn has_queued_packets(&self) -> bool {
        self.queue.iter().any(|q| match q {
            Queued::Page { packets, .. } => !packets.is_empty(),
            Queued::Gap => true,
        })
    }

    /// Decodes the next queued packet (or handles a queued gap or page start). False when nothing
    /// is queued.
    fn decode_next_packet(&mut self) -> bool {
        loop {
            let Some(front) = self.queue.front_mut() else {
                return false;
            };
            match front {
                Queued::Gap => {
                    self.queue.pop_front();
                    self.restart_after_gap();
                    return true;
                }
                Queued::Page { granule, last_of_stream, packets } => {
                    let granule = *granule;
                    let last_of_stream = *last_of_stream;
                    if self.next_position.is_none() {
                        let packets: Vec<Vec<u8>> = packets.drain(..).collect();
                        self.queue.pop_front();
                        self.anchor(granule, last_of_stream, packets);
                        return true;
                    }
                    match packets.pop_front() {
                        Some(packet) => {
                            let last_on_page = packets.is_empty();
                            if !self.decode_packet(&packet) {
                                // A damaged packet: drop the rest of its page and start again
                                // from the next one.
                                self.queue.pop_front();
                                self.restart_after_gap();
                                return true;
                            }
                            if last_on_page {
                                self.queue.pop_front();
                                self.page_finished(granule, last_of_stream, &packet);
                            }
                            return true;
                        }
                        None => {
                            self.queue.pop_front();
                            if last_of_stream {
                                self.end_reached = true;
                            }
                        }
                    }
                }
            }
        }
    }

    fn restart_after_gap(&mut self) {
        self.window = PreviousWindowRight::new();
        self.next_position = None;
        self.anchor_at_stream_start = false;
    }

    /// Starts counting on a page: works back from its granule position to the end position of its
    /// first packet, which primes the decoder; then decodes the rest of the page.
    fn anchor(&mut self, granule: Option<u64>, last_of_stream: bool, packets: Vec<Vec<u8>>) {
        let Some(headers) = self.headers.clone() else {
            return;
        };
        let modes = &headers.modes;
        let shaped: Vec<(Vec<u8>, _)> = packets.into_iter().filter_map(|p| modes.shape(&p).map(|s| (p, s))).collect();
        let (Some(granule), Some(first)) = (granule, shaped.first()) else {
            if last_of_stream {
                self.end_reached = true;
            }
            return;
        };
        if last_of_stream {
            self.end_position = Some(granule);
        }
        let mut later = 0i64;
        for pair in shaped.windows(2) {
            later += modes.spec_count(pair[0].1.block_size, &pair[1].1) as i64;
        }
        // The last page's granule position is the trimmed end, not where its packets end, so a
        // stream whose audio starts on its last page and decodes to more than that granule
        // position starts at 0 (the specification's reading: the end is trimmed); one that decodes
        // to less begins at a later time (the time origin below). Reached mid-stream with no page
        // before it, the last page is placed as if untrimmed (the seek planner never starts there).
        let first_end = if last_of_stream && self.anchor_at_stream_start { (granule as i64 - later).max(0) } else { granule as i64 - later };
        // At the start of a stream the first packet's end is the stream's beginning: a negative
        // value means the first samples are to be dropped (the start-trim rule), which the emit
        // step does (positions below the origin are never returned); a positive one is a stream
        // that begins at a later time, whose beginning becomes the time origin.
        if self.anchor_at_stream_start {
            self.origin = Some(first_end.max(0) as u64);
        } else if self.origin.is_none() {
            self.origin = Some(0);
        }
        self.next_position = Some(first_end + modes.lewton_lead(&first.1) as i64);
        self.anchor_at_stream_start = false;
        self.window = PreviousWindowRight::new();
        // The first packet only primes the decoder: lewton returns no samples for it.
        let _primed: Result<Vec<Vec<f32>>, _> = read_audio_packet_generic(&headers.ident, &headers.setup, &first.0, &mut self.window);
        let rest: VecDeque<Vec<u8>> = shaped.into_iter().skip(1).map(|(p, _)| p).collect();
        if rest.is_empty() {
            if last_of_stream {
                self.end_reached = true;
            }
            return;
        }
        // The remaining packets of this page are decoded normally, before any later page.
        self.queue.push_front(Queued::Page { granule: Some(granule), last_of_stream, packets: rest });
    }

    /// Decodes one packet and returns its samples to the ready list. False for a damaged packet.
    fn decode_packet(&mut self, packet: &[u8]) -> bool {
        let Some(headers) = self.headers.clone() else {
            return true;
        };
        let known = headers.modes.shape(packet).is_some();
        let decoded: Result<Vec<Vec<f32>>, _> = read_audio_packet_generic(&headers.ident, &headers.setup, packet, &mut self.window);
        let channels = match decoded {
            Ok(channels) => channels,
            // Not an audio packet (an empty packet, or a header where audio belongs): skipped.
            Err(_) if !known => return true,
            Err(_) => return false,
        };
        // A packet lewton decodes is never dropped, even one whose mode the mode table read from
        // the setup header does not know (that table is read with a heuristic; should it ever be
        // wrong, the positions are put right again at the end of the page from its granule
        // position, and no sound is lost).
        let frames = channels.first().map_or(0, Vec::len);
        let Some(position) = self.next_position else {
            return true;
        };
        self.next_position = Some(position + frames as i64);
        self.emit(position, headers.sample_rate(), channels);
        true
    }

    fn page_finished(&mut self, granule: Option<u64>, last_of_stream: bool, last_packet: &[u8]) {
        if let (Some(granule), Some(headers), Some(next)) = (granule, self.headers.as_ref(), self.next_position) {
            if let Some(shape) = headers.modes.shape(last_packet) {
                let expected = granule as i64 + headers.modes.lewton_lead(&shape) as i64;
                if expected != next && !last_of_stream {
                    self.corrections += 1;
                    self.next_position = Some(expected);
                }
            }
            if last_of_stream {
                self.end_position = Some(granule);
            }
        }
        if last_of_stream {
            self.end_reached = true;
        }
    }

    fn emit(&mut self, position: i64, sample_rate: u32, mut channels: Vec<Vec<f32>>) {
        let frames = channels.first().map_or(0, Vec::len) as i64;
        // Positions inside the decoder are the file's granule numbering; what is returned counts
        // from the time origin.
        let origin = self.origin_or_zero();
        let low = origin + self.discard_before as i64;
        let high = self.end_position.map_or(i64::MAX, |e| e as i64);
        let start = position.max(low);
        let end = (position + frames).min(high);
        if end <= start {
            return;
        }
        let skip = (start - position) as usize;
        let keep = (end - start) as usize;
        for channel in &mut channels {
            channel.drain(..skip);
            channel.truncate(keep);
        }
        self.ready.push_back(PcmPiece::new((start - origin) as u64, sample_rate, channels));
    }

    /// Reads the next page from the buffer into the queue. False when no complete page is there.
    fn read_next_page(&mut self) -> Result<bool, DecodeError> {
        let found = match find_page(&self.buffer, self.consumed, self.bytes_ended) {
            PageSearch::Found(found) => found,
            PageSearch::NeedMoreBytes { keep_from } => {
                // A file must start with a page at its very first byte.
                if self.start == Origin::FileStart && self.pages_seen == 0 && (keep_from > 0 || (self.bytes_ended && !self.buffer.is_empty())) {
                    return Err(DecodeError::NotOgg);
                }
                self.consumed = keep_from;
                self.compact();
                return Ok(false);
            }
        };
        let header = found.header;
        let page_end = found.start + header.page_len();
        let page_offset = self.buffer_offset + found.start as u64;
        if self.start == Origin::FileStart && self.pages_seen == 0 && page_offset != 0 {
            return Err(DecodeError::NotOgg);
        }
        self.consumed = page_end;
        let end_offset = self.buffer_offset + page_end as u64;
        match self.serial {
            None => self.serial = Some(header.serial),
            Some(serial) if serial != header.serial => {
                return Err(DecodeError::MultipleStreams { first: serial, other: header.serial });
            }
            Some(_) => {}
        }
        if header.first_of_stream && self.pages_seen > 0 {
            let serial = self.serial.unwrap_or(header.serial);
            return Err(DecodeError::MultipleStreams { first: serial, other: header.serial });
        }
        self.pages_seen += 1;
        let gap = matches!(self.expected_sequence, Some(expected) if expected != header.sequence);
        self.expected_sequence = Some(header.sequence.wrapping_add(1));
        if gap {
            self.packets.update_after_seek();
            self.queue.push_back(Queued::Gap);
        }
        if self.packets.push_page(found.page).is_err() {
            // A page that does not fit the one before (a packet continued where none was open):
            // treated as a gap.
            self.packets.update_after_seek();
            self.queue.push_back(Queued::Gap);
            return Ok(true);
        }
        let mut packets = VecDeque::new();
        while let Some(packet) = self.packets.read_packet() {
            packets.push_back(packet.data);
        }
        if self.headers.is_none() {
            let serial = header.serial;
            while let Some(packet) = packets.pop_front() {
                if let Some(headers) = self.collector.push(&packet, serial, end_offset)? {
                    self.headers = Some(Arc::new(headers));
                    break;
                }
            }
            if self.headers.is_none() {
                return Ok(true);
            }
        }
        if header.last_of_stream {
            // Known before any of the page's samples are returned, so the end is trimmed exactly.
            if let Some(granule) = header.granule_position() {
                self.end_position = Some(granule);
            }
        }
        if !packets.is_empty() || header.last_of_stream {
            self.queue.push_back(Queued::Page { granule: header.granule_position(), last_of_stream: header.last_of_stream, packets });
        }
        self.compact();
        Ok(true)
    }

    fn compact(&mut self) {
        if self.consumed > 0 && (self.consumed >= 65536 || self.consumed * 2 >= self.buffer.len()) {
            self.buffer.drain(..self.consumed);
            self.buffer_offset += self.consumed as u64;
            self.consumed = 0;
        }
    }
}

#[cfg(test)]
mod tests;
