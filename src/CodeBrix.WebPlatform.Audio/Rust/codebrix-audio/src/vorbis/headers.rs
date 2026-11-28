//! The three Vorbis header packets, parsed once and shared.
//!
//! The headers (identification, comment, setup) are at the start of every Ogg/Vorbis file and are
//! needed to decode any audio packet. They are the decoder set-up data the library keeps while a
//! track plays, so that decoding can start again at any position (a seek, a loop) without reading
//! the start of the file again. PARSED they take far more room than as bytes: lewton unpacks the
//! setup header's codebooks into lookup tables (about 180-420 KB for the encoder settings of the
//! test files, from 3-5 KB of header packets). So a track that is not playing (one that has ended
//! and waits for a replay) keeps only the packets, [`HeaderPackets`], and parses them again when
//! it plays.

use std::fmt;

use lewton::header::{read_header_comment, read_header_ident, read_header_setup, CommentHeader, IdentHeader, SetupHeader};

use super::modes::ModeTable;

/// The parsed Vorbis headers of one stream, with the stream's serial number and where its audio
/// begins in the file.
pub struct VorbisHeaders {
    pub(crate) ident: IdentHeader,
    pub(crate) setup: SetupHeader,
    pub(crate) modes: ModeTable,
    comment: CommentHeader,
    serial: u32,
    audio_start: u64,
    header_bytes: usize,
    packets: HeaderPackets,
}

/// The three header packets of a stream as bytes (a few kilobytes), with the stream's serial
/// number and where its audio begins: what [`VorbisHeaders`] are parsed from, kept by a track
/// that is not playing instead of the parsed headers (see the module documentation).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderPackets {
    ident: Vec<u8>,
    comment: Vec<u8>,
    setup: Vec<u8>,
    serial: u32,
    audio_start: u64,
}

impl HeaderPackets {
    /// The headers parsed again (the same as the ones these packets were taken from).
    pub fn parse(&self) -> Result<VorbisHeaders, HeaderError> {
        let mut collector = HeaderCollector::default();
        for packet in [&self.ident, &self.comment] {
            if collector.push(packet, self.serial, self.audio_start)?.is_some() {
                return Err(HeaderError::Malformed("the header packets are incomplete".to_string()));
            }
        }
        collector.push(&self.setup, self.serial, self.audio_start)?.ok_or_else(|| HeaderError::Malformed("the header packets are incomplete".to_string()))
    }

    /// The size of the three packets in bytes (about what keeping them costs).
    pub fn bytes(&self) -> usize {
        self.ident.len() + self.comment.len() + self.setup.len()
    }
}

impl fmt::Debug for VorbisHeaders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VorbisHeaders")
            .field("sample_rate", &self.sample_rate())
            .field("channels", &self.channels())
            .field("serial", &self.serial)
            .field("audio_start", &self.audio_start)
            .finish()
    }
}

impl VorbisHeaders {
    /// Samples per second (per channel).
    pub fn sample_rate(&self) -> u32 {
        self.ident.audio_sample_rate
    }

    /// The number of channels.
    pub fn channels(&self) -> usize {
        self.ident.audio_channels as usize
    }

    /// The nominal bit rate the encoder states, in bits per second (a hint; 0 or less when not
    /// stated).
    pub fn nominal_bitrate(&self) -> i32 {
        self.ident.bitrate_nominal
    }

    /// The encoder's vendor string.
    pub fn vendor(&self) -> &str {
        &self.comment.vendor
    }

    /// The comments ("tags"), as name and value pairs in file order (names as written; Vorbis
    /// compares them without regard to case).
    pub fn comments(&self) -> &[(String, String)] {
        &self.comment.comment_list
    }

    /// The first comment of that name (compared without regard to ASCII case).
    pub fn comment(&self, name: &str) -> Option<&str> {
        self.comment.comment_list.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// The serial number of the Ogg stream the headers came from.
    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// The byte offset in the file of the first page after the headers (the first audio page).
    /// Decoding from the start of the audio, without the headers, begins there.
    pub fn audio_start(&self) -> u64 {
        self.audio_start
    }

    /// The size of the three header packets, in bytes (about what keeping them costs).
    pub fn header_bytes(&self) -> usize {
        self.header_bytes
    }

    /// The short and the long block size, in samples.
    pub fn block_sizes(&self) -> (usize, usize) {
        (self.modes.short_size(), self.modes.long_size())
    }

    /// The header packets these headers were parsed from, as bytes (see [`HeaderPackets`]).
    pub fn packets(&self) -> &HeaderPackets {
        &self.packets
    }
}

/// Why the headers could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderError {
    /// The first packet is not a Vorbis identification header (another codec, or not Ogg at all).
    NotVorbis,
    /// A header packet is damaged or not what the specification allows; the text says which.
    Malformed(String),
}

impl fmt::Display for HeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeaderError::NotVorbis => f.write_str("the stream is not Ogg/Vorbis"),
            HeaderError::Malformed(what) => write!(f, "a Vorbis header is malformed: {what}"),
        }
    }
}

/// Collects the three header packets in order and parses them.
#[derive(Default)]
pub(crate) struct HeaderCollector {
    ident: Option<IdentHeader>,
    ident_packet: Option<Vec<u8>>,
    comment: Option<CommentHeader>,
    comment_packet: Option<Vec<u8>>,
    bytes: usize,
}

impl HeaderCollector {
    /// Takes the next header packet. Returns the finished headers after the third. `serial` is the
    /// stream's serial and `audio_start` the offset of the page after the one the setup header
    /// ended on.
    pub(crate) fn push(&mut self, packet: &[u8], serial: u32, audio_start: u64) -> Result<Option<VorbisHeaders>, HeaderError> {
        self.bytes += packet.len();
        if self.ident.is_none() {
            if packet.len() < 7 || packet[0] != 1 || &packet[1..7] != b"vorbis" {
                return Err(HeaderError::NotVorbis);
            }
            let ident = read_header_ident(packet).map_err(|e| HeaderError::Malformed(format!("identification header: {e}")))?;
            self.ident = Some(ident);
            self.ident_packet = Some(packet.to_vec());
            return Ok(None);
        }
        if self.comment.is_none() {
            // lewton reserves the lengths the packet CLAIMS before it reads them: a damaged length
            // would ask for gigabytes and end the whole page. Every claim is checked first.
            if !comment_lengths_fit(packet) {
                return Err(HeaderError::Malformed("comment header: a length runs past the end of the packet".to_string()));
            }
            let comment = read_header_comment(packet).map_err(|e| HeaderError::Malformed(format!("comment header: {e}")))?;
            self.comment = Some(comment);
            self.comment_packet = Some(packet.to_vec());
            return Ok(None);
        }
        if let Err(what) = setup_claims_fit(packet) {
            return Err(HeaderError::Malformed(format!("setup header: {what}")));
        }
        let ident = self.ident.take().ok_or(HeaderError::NotVorbis)?;
        let setup = read_header_setup(packet, ident.audio_channels, (ident.blocksize_0, ident.blocksize_1))
            .map_err(|e| HeaderError::Malformed(format!("setup header: {e}")))?;
        let modes = ModeTable::from_setup_packet(packet, 1 << ident.blocksize_0, 1 << ident.blocksize_1)
            .ok_or_else(|| HeaderError::Malformed("setup header: its mode list cannot be read".to_string()))?;
        let comment = self.comment.take().unwrap_or_else(|| CommentHeader { vendor: String::new(), comment_list: Vec::new() });
        let packets = HeaderPackets {
            ident: self.ident_packet.take().unwrap_or_default(),
            comment: self.comment_packet.take().unwrap_or_default(),
            setup: packet.to_vec(),
            serial,
            audio_start,
        };
        Ok(Some(VorbisHeaders { ident, setup, modes, comment, serial, audio_start, header_bytes: self.bytes, packets }))
    }
}

/// True when every length the comment header claims (the vendor string, the comment count, each
/// comment) fits in what is left of the packet - checked before lewton reads it, because lewton
/// reserves each claimed length before reading it.
fn comment_lengths_fit(packet: &[u8]) -> bool {
    let u32_at = |i: usize| packet.get(i..i.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let mut at = 7;
    let Some(vendor) = u32_at(at) else {
        return false;
    };
    at += 4;
    if vendor > packet.len().saturating_sub(at) {
        return false;
    }
    at += vendor;
    let Some(count) = u32_at(at) else {
        return false;
    };
    at += 4;
    // Each comment takes at least its 4-byte length.
    if count > packet.len().saturating_sub(at) / 4 {
        return false;
    }
    for _ in 0..count {
        let Some(length) = u32_at(at) else {
            return false;
        };
        at += 4;
        if length > packet.len().saturating_sub(at) {
            return false;
        }
        at += length;
    }
    true
}

/// The Vorbis bit packing: least significant bit first.
struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    fn remaining(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.position)
    }

    fn read(&mut self, count: u32) -> Option<u64> {
        if count as usize > self.remaining() {
            return None;
        }
        let mut value = 0u64;
        for k in 0..count as usize {
            let bit = self.position + k;
            if self.data[bit / 8] >> (bit % 8) & 1 == 1 {
                value |= 1 << k;
            }
        }
        self.position += count as usize;
        Some(value)
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        if count > self.remaining() as u64 {
            return None;
        }
        self.position += count as usize;
        Some(())
    }
}

/// The number of bits needed to write `value` (the specification's ilog).
fn ilog(value: u64) -> u32 {
    64 - value.leading_zeros()
}

/// The specification's lookup1_values: the largest r with r^dimensions <= entries.
fn lookup1_values(entries: u64, dimensions: u64) -> u64 {
    if dimensions == 0 {
        return 0;
    }
    let mut r = (entries as f64).powf(1.0 / dimensions as f64).floor() as u64;
    let fits = |r: u64| (0..dimensions).try_fold(1u64, |acc, _| acc.checked_mul(r)).is_some_and(|p| p <= entries);
    while r > 0 && !fits(r) {
        r -= 1;
    }
    while fits(r + 1) {
        r += 1;
    }
    r
}

/// Checks what the setup header's codebooks CLAIM before lewton reserves it: lewton makes room for
/// `entries * dimensions` values of each codebook with a lookup table before it reads them, so a
/// damaged count would ask for up to 2^40 of them. Every codebook is walked as the specification
/// lays it out; a claim the packet cannot hold (more lookup values than its bits could carry, or a
/// value table larger than four values for every bit of the packet) is refused. Err says which.
fn setup_claims_fit(packet: &[u8]) -> Result<(), String> {
    const SHORT: &str = "it ends inside a codebook";
    if packet.len() < 8 || packet[0] != 5 || &packet[1..7] != b"vorbis" {
        return Err("it is not a setup header".to_string());
    }
    let packet_bits = packet.len() as u64 * 8;
    let mut bits = Bits { data: &packet[7..], position: 0 };
    let count = bits.read(8).ok_or(SHORT)? + 1;
    for book in 0..count {
        if bits.read(24).ok_or(SHORT)? != 0x564342 {
            return Err(format!("codebook {book} has no sync pattern"));
        }
        let dimensions = bits.read(16).ok_or(SHORT)?;
        let entries = bits.read(24).ok_or(SHORT)?;
        let ordered = bits.read(1).ok_or(SHORT)? == 1;
        if !ordered {
            let sparse = bits.read(1).ok_or(SHORT)? == 1;
            for _ in 0..entries {
                if !sparse || bits.read(1).ok_or(SHORT)? == 1 {
                    bits.skip(5).ok_or(SHORT)?;
                }
            }
        } else {
            let mut length = bits.read(5).ok_or(SHORT)? + 1;
            let mut entry = 0u64;
            while entry < entries {
                let number = bits.read(ilog(entries - entry)).ok_or(SHORT)?;
                entry += number;
                length += 1;
                if entry > entries || length > 33 {
                    return Err(format!("codebook {book} has more lengths than entries"));
                }
            }
        }
        let lookup = bits.read(4).ok_or(SHORT)?;
        match lookup {
            0 => {}
            1 | 2 => {
                bits.skip(64).ok_or(SHORT)?;
                let value_bits = bits.read(4).ok_or(SHORT)? + 1;
                bits.skip(1).ok_or(SHORT)?;
                let values = if lookup == 1 { lookup1_values(entries, dimensions) } else { entries.saturating_mul(dimensions) };
                if values.saturating_mul(value_bits) > bits.remaining() as u64 {
                    return Err(format!("codebook {book} claims more lookup values than the packet holds"));
                }
                if entries.saturating_mul(dimensions) > packet_bits.saturating_mul(4) {
                    return Err(format!("codebook {book} claims a value table of {entries} x {dimensions}, more than the packet could describe"));
                }
                bits.skip(values * value_bits).ok_or(SHORT)?;
            }
            other => return Err(format!("codebook {book} has the unknown lookup type {other}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_files::{all_fixtures, packets_of};

    #[test]
    fn the_checks_accept_every_test_file() {
        for (name, bytes) in all_fixtures() {
            let packets = packets_of(bytes);
            assert!(comment_lengths_fit(&packets[1]), "{name}: comment header");
            assert_eq!(setup_claims_fit(&packets[2]), Ok(()), "{name}: setup header");
        }
    }

    #[test]
    fn a_comment_length_past_the_packet_is_refused_before_lewton_reserves_it() {
        let packets = packets_of(crate::test_files::SINE_MONO_44100);
        let mut comment = packets[1].clone();
        // The comment count, just after the vendor string, made huge.
        let vendor = u32::from_le_bytes([comment[7], comment[8], comment[9], comment[10]]) as usize;
        let at = 11 + vendor;
        comment[at..at + 4].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        assert!(!comment_lengths_fit(&comment));
        let mut collector = HeaderCollector::default();
        collector.push(&packets[0], 1, 0).unwrap();
        assert!(matches!(collector.push(&comment, 1, 0), Err(HeaderError::Malformed(_))));
        let mut vendor_damaged = packets[1].clone();
        vendor_damaged[7..11].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!comment_lengths_fit(&vendor_damaged));
        assert!(!comment_lengths_fit(&packets[1][..9]));
    }

    #[test]
    fn a_codebook_claiming_a_huge_value_table_is_refused_before_lewton_reserves_it() {
        let packets = packets_of(crate::test_files::SINE_MONO_44100);
        let mut setup = packets[2].clone();
        // The first codebook's dimensions (16 bits after the count byte and the 24-bit sync) and
        // entries (the next 24 bits) set to their largest values: lookup tables of 2^40 values.
        let start = 7 * 8 + 8 + 24;
        for k in 0..40 {
            let bit = start + k;
            setup[bit / 8] |= 1 << (bit % 8);
        }
        assert!(setup_claims_fit(&setup).is_err());
        let mut collector = HeaderCollector::default();
        collector.push(&packets[0], 1, 0).unwrap();
        collector.push(&packets[1], 1, 0).unwrap();
        assert!(matches!(collector.push(&setup, 1, 0), Err(HeaderError::Malformed(_))));
        assert!(setup_claims_fit(&setup[..20]).is_err());
    }

    #[test]
    fn lookup1_values_is_the_largest_whole_root() {
        assert_eq!(lookup1_values(81, 4), 3);
        assert_eq!(lookup1_values(80, 4), 2);
        assert_eq!(lookup1_values(1 << 24, 1), 1 << 24);
        assert_eq!(lookup1_values(5, 0), 0);
    }
}
