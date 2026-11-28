//! Telling the file formats apart from a file's first bytes.
//!
//! Ogg files (the "OggS" capture pattern at the very start) are decoded by this crate; every other
//! file (MP3, WAV, FLAC, ...) is handed to the browser's own decoder. [`sniff`] makes that choice;
//! [`ogg_codec`] then says what an Ogg file carries, because this crate decodes Vorbis only (Ogg
//! files carrying Opus or FLAC are refused with a clear reason rather than decoded wrongly).

/// The number of bytes [`sniff`] needs to decide.
pub const SNIFF_BYTES: usize = 4;

/// The number of bytes [`ogg_codec`] needs to decide: the first page's header and the start of its
/// first packet (a first page of an Ogg stream is always longer than this).
pub const OGG_CODEC_BYTES: usize = 36;

/// Which decoder a file goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerFormat {
    /// An Ogg file: decoded by this crate (when it carries Vorbis).
    Ogg,
    /// Anything else: handed to the browser's decoder (MP3, WAV, FLAC and whatever else the
    /// browser reads).
    Other,
}

/// The result of looking at a file's first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sniffed {
    /// The format is known.
    Format(ContainerFormat),
    /// Fewer than [`SNIFF_BYTES`] bytes were given and they are the start of "OggS": give more.
    NeedMoreBytes,
}

/// What a file is, from its first bytes: [`ContainerFormat::Ogg`] when it starts with the Ogg
/// capture pattern "OggS", otherwise [`ContainerFormat::Other`]. With fewer than
/// [`SNIFF_BYTES`] bytes that could still be "OggS", the answer is [`Sniffed::NeedMoreBytes`]
/// (an empty slice included); a short slice that already differs is `Other`.
pub fn sniff(first_bytes: &[u8]) -> Sniffed {
    let capture = b"OggS";
    let n = first_bytes.len().min(capture.len());
    if first_bytes[..n] != capture[..n] {
        return Sniffed::Format(ContainerFormat::Other);
    }
    if n < capture.len() {
        Sniffed::NeedMoreBytes
    } else {
        Sniffed::Format(ContainerFormat::Ogg)
    }
}

/// What the first stream of an Ogg file carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OggCodec {
    /// Vorbis: decoded by this crate.
    Vorbis,
    /// Opus: not supported (refused).
    Opus,
    /// FLAC inside Ogg: not supported (refused; plain FLAC files go to the browser).
    Flac,
    /// Something else, or not a well-formed first page.
    Unknown,
    /// Fewer than [`OGG_CODEC_BYTES`] bytes were given.
    NeedMoreBytes,
}

/// What the first stream of an Ogg file carries, from the first bytes of the file (the first
/// page's header and the start of its first packet). Bytes that are not an Ogg file give
/// [`OggCodec::Unknown`].
pub fn ogg_codec(first_bytes: &[u8]) -> OggCodec {
    match sniff(first_bytes) {
        Sniffed::NeedMoreBytes => return OggCodec::NeedMoreBytes,
        Sniffed::Format(ContainerFormat::Other) => return OggCodec::Unknown,
        Sniffed::Format(ContainerFormat::Ogg) => {}
    }
    if first_bytes.len() < 27 {
        return OggCodec::NeedMoreBytes;
    }
    let segments = first_bytes[26] as usize;
    let packet_start = 27 + segments;
    if first_bytes.len() < packet_start + 8 {
        return OggCodec::NeedMoreBytes;
    }
    let packet = &first_bytes[packet_start..];
    if packet.len() >= 7 && packet[0] == 1 && &packet[1..7] == b"vorbis" {
        OggCodec::Vorbis
    } else if packet.starts_with(b"OpusHead") {
        OggCodec::Opus
    } else if packet.len() >= 5 && packet[0] == 0x7f && &packet[1..5] == b"FLAC" {
        OggCodec::Flac
    } else {
        OggCodec::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogg_is_recognised_by_its_capture_pattern() {
        assert_eq!(sniff(b"OggS\0\x02"), Sniffed::Format(ContainerFormat::Ogg));
    }

    #[test]
    fn other_files_go_to_the_browser() {
        assert_eq!(sniff(b"fLaC\0\0"), Sniffed::Format(ContainerFormat::Other));
        assert_eq!(sniff(b"RIFF....WAVE"), Sniffed::Format(ContainerFormat::Other));
        assert_eq!(sniff(b"ID3\x04"), Sniffed::Format(ContainerFormat::Other));
        assert_eq!(sniff(&[0xff, 0xfb, 0x90, 0x00]), Sniffed::Format(ContainerFormat::Other));
        assert_eq!(sniff(b"X"), Sniffed::Format(ContainerFormat::Other));
    }

    #[test]
    fn a_short_start_of_the_capture_pattern_needs_more_bytes() {
        assert_eq!(sniff(b""), Sniffed::NeedMoreBytes);
        assert_eq!(sniff(b"Og"), Sniffed::NeedMoreBytes);
        assert_eq!(sniff(b"Ogx"), Sniffed::Format(ContainerFormat::Other));
    }

    #[test]
    fn the_codec_of_the_fixture_files_is_vorbis() {
        let bytes = include_bytes!("../fixtures/ogg/mono-44100-q4-sine440-2s.ogg");
        assert_eq!(ogg_codec(bytes), OggCodec::Vorbis);
        assert_eq!(ogg_codec(&bytes[..20]), OggCodec::NeedMoreBytes);
    }

    #[test]
    fn opus_and_flac_inside_ogg_are_named() {
        let mut page = b"OggS\0\x02".to_vec();
        page.resize(26, 0);
        page.push(1);
        page.push(19);
        let mut opus = page.clone();
        opus.extend_from_slice(b"OpusHead\x01\x02");
        assert_eq!(ogg_codec(&opus), OggCodec::Opus);
        let mut flac = page.clone();
        flac.extend_from_slice(b"\x7fFLAC\x01\x00\x00\x01");
        assert_eq!(ogg_codec(&flac), OggCodec::Flac);
        let mut other = page;
        other.extend_from_slice(b"\x80theora\x03");
        assert_eq!(ogg_codec(&other), OggCodec::Unknown);
        assert_eq!(ogg_codec(b"RIFF0000WAVEfmt "), OggCodec::Unknown);
    }
}
