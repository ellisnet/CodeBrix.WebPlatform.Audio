//! Ogg/Vorbis decoding with lewton: the headers ([`VorbisHeaders`]), the push decoder
//! ([`VorbisStreamDecoder`]) and the block-size reading that makes its sample positions exact.
//!
//! WHAT WAS FOUND IN THE VENDORED SOURCES. lewton 0.10.2's packet-level API is public and needs no
//! reader: `header::read_header_ident`, `read_header_comment` and `read_header_setup` parse the
//! three header packets, and `audio::read_audio_packet_generic` decodes one audio packet given the
//! headers and the right half of the previous window (`audio::PreviousWindowRight`). Its file
//! reader `inside_ogg::OggStreamReader` (behind its `ogg` feature) and its seek
//! (`seek_absgp_pg`) need a blocking `Read + Seek` source, as does the `ogg` crate's
//! `PacketReader` (`seek_absgp` reads backwards and forwards through the source). A download is
//! neither, so this crate uses the `ogg` crate's push layer (`reading::PageParser`,
//! `reading::BasePacketReader`, which the async reader of that crate is built on and which are
//! public without its `async` feature), finds the pages itself ([`crate::ogg_pages`]), and seeks
//! with its own planner over ranged reads ([`crate::seek`]). lewton keeps a setup header's mode
//! list private (`SetupHeader::modes` is `pub(crate)`), so the block size of each packet is read
//! by [`ModeTable`] from the setup packet itself. OggStreamReader trims the end of a stream but
//! not its start, and does not trim the end of a stream whose audio fits on one page; the push
//! decoder does both.

mod decoder;
mod headers;
mod modes;

pub use decoder::{DecodeError, Decoded, DecoderState, VorbisStreamDecoder};
pub use headers::{HeaderError, HeaderPackets, VorbisHeaders};
pub use modes::{ModeTable, PacketShape};
