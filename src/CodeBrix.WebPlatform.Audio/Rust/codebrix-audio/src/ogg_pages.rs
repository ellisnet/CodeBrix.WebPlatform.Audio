//! Finding Ogg pages in bytes that arrive in arbitrary pieces, or in a byte range that starts
//! anywhere inside a file.
//!
//! The `ogg` crate's own reader ([`ogg::PacketReader`]) needs a blocking `Read + Seek` source,
//! which a download is not. Its push-style layer is used instead: [`ogg::reading::PageParser`]
//! (which checks each page's CRC) and [`ogg::reading::BasePacketReader`] (which joins packets
//! across pages). What that layer leaves to the caller - finding where a page begins, and how long
//! it is - is done here: a page is recognised by its capture pattern "OggS", a stream structure
//! version of 0, a complete header and segment table, and a CRC that matches. A false capture
//! pattern inside packet data (possible after landing mid-page) fails the CRC and the search goes
//! on one byte later.

use ogg::reading::{OggPage, PageParser};

/// The capture pattern every Ogg page starts with.
pub const CAPTURE_PATTERN: &[u8; 4] = b"OggS";

/// The length of a page header before its segment table.
pub const PAGE_HEADER_LEN: usize = 27;

/// The longest possible page: the header, 255 segments, 255 bytes each.
pub const MAX_PAGE_LEN: usize = PAGE_HEADER_LEN + 255 + 255 * 255;

/// The granule position a page carries when no packet ends on it.
pub const NO_GRANULE: u64 = u64::MAX;

/// The largest granule position taken as real: 2^53 samples (more than 6000 years at 48 kHz; also
/// the largest whole number an f64 holds exactly).
pub const MAX_GRANULE: u64 = 1 << 53;

/// The header fields of one Ogg page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageHeader {
    /// The page's first packet continues a packet from the page before.
    pub continued: bool,
    /// The page is the first of its logical stream (beginning of stream).
    pub first_of_stream: bool,
    /// The page is the last of its logical stream (end of stream).
    pub last_of_stream: bool,
    /// The raw granule position (for Vorbis: the sample position after the last packet that ends
    /// on this page); [`NO_GRANULE`] when no packet ends on it.
    pub granule: u64,
    /// The serial number of the logical stream.
    pub serial: u32,
    /// The page's sequence number within its stream.
    pub sequence: u32,
    /// The length of the header with its segment table.
    pub header_len: usize,
    /// The length of the page's body (the packet data).
    pub body_len: usize,
}

impl PageHeader {
    /// The whole page's length in bytes.
    pub fn page_len(&self) -> usize {
        self.header_len + self.body_len
    }

    /// The granule position, or None when no packet ends on this page - and None for a value
    /// beyond [`MAX_GRANULE`], which no real stream reaches (a damaged or hostile page: taken as
    /// carrying no position, so no arithmetic is done with it).
    pub fn granule_position(&self) -> Option<u64> {
        if self.granule == NO_GRANULE || self.granule > MAX_GRANULE {
            None
        } else {
            Some(self.granule)
        }
    }
}

/// What lies at a position in some bytes, as far as a page header goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderAt {
    /// A complete page header and segment table (the body may still be missing).
    Header(PageHeader),
    /// The bytes end before the header and segment table are complete.
    NeedMoreBytes,
    /// Not a page header (no capture pattern, or a stream structure version other than 0).
    NotAPage,
}

/// Reads a page header at the start of `bytes`.
pub fn header_at(bytes: &[u8]) -> HeaderAt {
    let n = bytes.len().min(4);
    if bytes[..n] != CAPTURE_PATTERN[..n] {
        return HeaderAt::NotAPage;
    }
    if bytes.len() < 5 {
        return HeaderAt::NeedMoreBytes;
    }
    if bytes[4] != 0 {
        return HeaderAt::NotAPage;
    }
    if bytes.len() < PAGE_HEADER_LEN {
        return HeaderAt::NeedMoreBytes;
    }
    let segments = bytes[26] as usize;
    let header_len = PAGE_HEADER_LEN + segments;
    if bytes.len() < header_len {
        return HeaderAt::NeedMoreBytes;
    }
    let flags = bytes[5];
    let body_len = bytes[PAGE_HEADER_LEN..header_len].iter().map(|&s| s as usize).sum();
    HeaderAt::Header(PageHeader {
        continued: flags & 0x01 != 0,
        first_of_stream: flags & 0x02 != 0,
        last_of_stream: flags & 0x04 != 0,
        granule: u64::from_le_bytes(bytes[6..14].try_into().unwrap_or([0; 8])),
        serial: u32::from_le_bytes(bytes[14..18].try_into().unwrap_or([0; 4])),
        sequence: u32::from_le_bytes(bytes[18..22].try_into().unwrap_or([0; 4])),
        header_len,
        body_len,
    })
}

/// Checks a complete page (exactly `header.page_len()` bytes starting at its capture pattern)
/// with the `ogg` crate's parser, CRC included, and returns the parsed page to push into a
/// [`ogg::reading::BasePacketReader`]. None when the CRC (or anything else) does not match.
pub fn verify_page(page: &[u8], header: &PageHeader) -> Option<OggPage> {
    if page.len() < header.page_len() {
        return None;
    }
    let mut head = [0u8; PAGE_HEADER_LEN];
    head.copy_from_slice(&page[..PAGE_HEADER_LEN]);
    let (mut parser, segments) = PageParser::new(head).ok()?;
    let body_len = parser.parse_segments(page[PAGE_HEADER_LEN..PAGE_HEADER_LEN + segments].to_vec());
    if body_len != header.body_len {
        return None;
    }
    parser.parse_packet_data(page[header.header_len..header.page_len()].to_vec()).ok()
}

/// A verified page found in some bytes.
pub struct FoundPage {
    /// Where the page starts in the bytes searched.
    pub start: usize,
    /// Its header fields.
    pub header: PageHeader,
    /// The parsed page, CRC checked, ready for a packet reader.
    pub page: OggPage,
}

/// The result of searching some bytes for the next page.
pub enum PageSearch {
    /// A verified page.
    Found(FoundPage),
    /// No complete verified page yet. Everything before `keep_from` can be dropped: it holds no
    /// page start that more bytes could complete.
    NeedMoreBytes {
        /// The first byte that must be kept for the next search.
        keep_from: usize,
    },
}

/// Searches `bytes` from `from` for the next verified page.
///
/// `complete` says that no more bytes will follow these (the end of a file, or the end of a byte
/// range that will not be extended): a candidate page whose claimed length runs past the end is
/// then rejected and the search goes on, instead of waiting for bytes that will never come.
pub fn find_page(bytes: &[u8], from: usize, complete: bool) -> PageSearch {
    let mut at = from;
    while at < bytes.len() {
        let Some(offset) = find_capture(&bytes[at..]) else {
            // Keep the last three bytes: they may be the start of a capture pattern.
            return PageSearch::NeedMoreBytes { keep_from: bytes.len().saturating_sub(3).max(at) };
        };
        let start = at + offset;
        match header_at(&bytes[start..]) {
            HeaderAt::NotAPage => at = start + 1,
            HeaderAt::NeedMoreBytes => {
                if complete {
                    at = start + 1;
                } else {
                    return PageSearch::NeedMoreBytes { keep_from: start };
                }
            }
            HeaderAt::Header(header) => {
                if bytes.len() - start < header.page_len() {
                    if complete {
                        at = start + 1;
                        continue;
                    }
                    return PageSearch::NeedMoreBytes { keep_from: start };
                }
                match verify_page(&bytes[start..start + header.page_len()], &header) {
                    Some(page) => return PageSearch::Found(FoundPage { start, header, page }),
                    None => at = start + 1,
                }
            }
        }
    }
    PageSearch::NeedMoreBytes { keep_from: bytes.len().saturating_sub(3).max(from.min(bytes.len())) }
}

/// Every verified page in a complete run of bytes, in order, with its offset in the run. Bytes
/// between pages (a run that starts mid-page, or damage) are skipped.
pub fn pages_in(bytes: &[u8]) -> Vec<(usize, PageHeader)> {
    let mut pages = Vec::new();
    let mut at = 0;
    while let PageSearch::Found(found) = find_page(bytes, at, true) {
        at = found.start + found.header.page_len();
        pages.push((found.start, found.header));
    }
    pages
}

fn find_capture(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == CAPTURE_PATTERN)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINE: &[u8] = include_bytes!("../fixtures/ogg/mono-44100-q4-sine440-2s.ogg");
    const LONG: &[u8] = include_bytes!("../fixtures/ogg/mono-22050-q0-clicks-75s.ogg");

    #[test]
    fn the_pages_of_a_file_follow_each_other_exactly() {
        let pages = pages_in(LONG);
        assert!(pages.len() > 50);
        let mut expected_start = 0;
        for (i, (start, header)) in pages.iter().enumerate() {
            assert_eq!(*start, expected_start);
            assert_eq!(header.sequence as usize, i);
            expected_start = start + header.page_len();
        }
        assert_eq!(expected_start, LONG.len());
        assert!(pages[0].1.first_of_stream);
        assert!(pages.last().unwrap().1.last_of_stream);
        assert_eq!(pages.last().unwrap().1.granule_position(), Some(75 * 22050));
    }

    #[test]
    fn a_search_from_inside_a_page_finds_the_next_page() {
        let pages = pages_in(LONG);
        let (second_start, _) = pages[10];
        let (third_start, _) = pages[11];
        let from = second_start + 5;
        match find_page(LONG, from, true) {
            PageSearch::Found(found) => assert_eq!(found.start, third_start),
            PageSearch::NeedMoreBytes { .. } => panic!("no page found"),
        }
    }

    #[test]
    fn a_damaged_page_fails_its_crc_and_is_skipped() {
        let pages = pages_in(LONG);
        let mut damaged = LONG.to_vec();
        let (start, header) = pages[5];
        damaged[start + header.header_len + 10] ^= 0x55;
        let found = pages_in(&damaged);
        assert_eq!(found.len(), pages.len() - 1);
        assert!(found.iter().all(|(s, _)| *s != start));
    }

    #[test]
    fn a_false_capture_pattern_is_not_a_page() {
        let mut bytes = b"junkOggS\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\x05abcde".to_vec();
        bytes.extend_from_slice(SINE);
        match find_page(&bytes, 0, false) {
            PageSearch::Found(found) => assert_eq!(found.start, bytes.len() - SINE.len()),
            PageSearch::NeedMoreBytes { .. } => panic!("no page found"),
        }
    }

    #[test]
    fn an_incomplete_page_asks_for_more_bytes_and_keeps_its_start() {
        let pages = pages_in(SINE);
        let (start, header) = pages[1];
        let cut = &SINE[..start + header.page_len() - 1];
        match find_page(cut, start, false) {
            PageSearch::NeedMoreBytes { keep_from } => assert_eq!(keep_from, start),
            PageSearch::Found(_) => panic!("an incomplete page was accepted"),
        }
        assert_eq!(header_at(&SINE[start..start + 10]), HeaderAt::NeedMoreBytes);
        assert_eq!(header_at(b"OggS\x01"), HeaderAt::NotAPage);
    }
}
