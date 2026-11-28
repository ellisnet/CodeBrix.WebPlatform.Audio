//! The block size of each Vorbis audio packet, read without decoding it.
//!
//! Exact sample positions need each packet's block size and window flags: lewton returns a
//! packet's samples in a different split from the one the Vorbis specification (and so the
//! granule positions) counts in - see [`PacketShape`]. lewton keeps the list of modes (which says
//! whether a mode uses the short or the long block) private to the crate, so the list is read here
//! from the setup header, the way libavcodec's Vorbis parser does it: the modes are the last field
//! of the setup header, so they are read BACKWARDS from its framing bit, without parsing the
//! codebooks, floors and residues before them. Every packet of every test file is checked against
//! lewton's own `get_decoded_sample_count`.

/// The mode list of a Vorbis stream: for each mode, whether it uses the long block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeTable {
    long_block: Vec<bool>,
    mode_bits: u32,
    short_size: usize,
    long_size: usize,
}

/// The block shape of one audio packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketShape {
    /// The packet's block size in samples (the short or the long block size).
    pub block_size: usize,
    /// The packet uses the long block.
    pub long: bool,
    /// For a long block: the window flag for the next block (true when the next block is long).
    /// Always true for a short block.
    pub next_long: bool,
    /// For a long block: the window flag for the previous block. Always true for a short block.
    pub previous_long: bool,
}

impl ModeTable {
    /// Reads the mode list from the setup header packet (the third Vorbis header). `short_size`
    /// and `long_size` are the two block sizes in samples (from the identification header).
    /// None when the packet is not a setup header or no consistent mode list is found.
    pub fn from_setup_packet(packet: &[u8], short_size: usize, long_size: usize) -> Option<ModeTable> {
        if packet.len() < 7 || packet[0] != 5 || &packet[1..7] != b"vorbis" {
            return None;
        }
        let mut reader = BackwardBits::new(packet);
        // The framing bit is the last bit set in the packet (only padding follows it).
        loop {
            if reader.remaining() <= 97 {
                return None;
            }
            if reader.bit()? {
                break;
            }
        }
        let after_framing = reader.position();
        // Walk back over candidate mode entries (41 bits each: mapping 8, transform type 16,
        // window type 16 - both always 0 - and the block flag), noting every count at which the
        // 6-bit field just before says "count - 1".
        let mut count = 0usize;
        let mut best = None;
        while reader.remaining() >= 97 {
            let mapping = reader.bits(8)?;
            let transform = reader.bits(16)?;
            let window = reader.bits(16)?;
            if mapping > 63 || transform != 0 || window != 0 {
                break;
            }
            reader.bits(1)?;
            count += 1;
            if count > 64 {
                break;
            }
            let mut peek = reader.clone();
            if peek.bits(6)? as usize + 1 == count {
                best = Some(count);
            }
        }
        let count = best?;
        let mut reader = BackwardBits::new(packet);
        reader.seek(after_framing);
        let mut long_block = vec![false; count];
        for flag in long_block.iter_mut().rev() {
            reader.bits(40)?;
            *flag = reader.bit()?;
        }
        Some(ModeTable { long_block, mode_bits: ilog(count as u32 - 1), short_size, long_size })
    }

    /// The number of modes.
    pub fn mode_count(&self) -> usize {
        self.long_block.len()
    }

    /// The short block size in samples.
    pub fn short_size(&self) -> usize {
        self.short_size
    }

    /// The long block size in samples.
    pub fn long_size(&self) -> usize {
        self.long_size
    }

    /// The shape of an audio packet, from its first bits. None for a header packet, an empty
    /// packet or a mode number the stream does not have.
    pub fn shape(&self, packet: &[u8]) -> Option<PacketShape> {
        let mut bits = ForwardBits { bytes: packet, at: 0 };
        if bits.bit()? {
            return None;
        }
        let mode = bits.bits(self.mode_bits)? as usize;
        let long = *self.long_block.get(mode)?;
        if long {
            let previous_long = bits.bit()?;
            let next_long = bits.bit()?;
            Some(PacketShape { block_size: self.long_size, long, previous_long, next_long })
        } else {
            Some(PacketShape { block_size: self.short_size, long, previous_long: true, next_long: true })
        }
    }

    /// The number of samples lewton returns for a packet of this shape (when it is not the first
    /// packet after a reset): from the start of the current window's left slope to the start of its
    /// right slope.
    pub fn lewton_count(&self, shape: &PacketShape) -> usize {
        let n = shape.block_size;
        let left_start = if shape.previous_long || !shape.long { 0 } else { (n - self.short_size) / 4 };
        let right_start = self.right_slope_start(shape);
        right_start - left_start
    }

    /// How many samples further lewton's output has gone after this packet than the position the
    /// specification counts to (the window centre): non-zero only for a long block followed by a
    /// short one, whose flat part before the right slope lewton returns at once.
    pub fn lewton_lead(&self, shape: &PacketShape) -> usize {
        self.right_slope_start(shape) - shape.block_size / 2
    }

    /// The number of samples the specification counts for a packet, given the block size of the
    /// packet before it: from the centre of the previous window to the centre of this one.
    pub fn spec_count(&self, previous_block: usize, shape: &PacketShape) -> usize {
        previous_block / 4 + shape.block_size / 4
    }

    fn right_slope_start(&self, shape: &PacketShape) -> usize {
        let n = shape.block_size;
        if shape.next_long || !shape.long {
            n / 2
        } else {
            (n * 3 - self.short_size) / 4
        }
    }
}

fn ilog(value: u32) -> u32 {
    32 - value.leading_zeros()
}

/// Reads a packet's bits from its end towards its start (the bit order of the Vorbis packing,
/// reversed), so that a field read back yields its value with the right significance.
#[derive(Clone)]
struct BackwardBits<'a> {
    bytes: &'a [u8],
    /// Bits read so far, counted from the end.
    read: usize,
}

impl<'a> BackwardBits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        BackwardBits { bytes, read: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() * 8 - self.read
    }

    fn position(&self) -> usize {
        self.read
    }

    fn seek(&mut self, read: usize) {
        self.read = read;
    }

    fn bit(&mut self) -> Option<bool> {
        if self.remaining() == 0 {
            return None;
        }
        let index = self.bytes.len() * 8 - 1 - self.read;
        self.read += 1;
        Some(self.bytes[index / 8] >> (index % 8) & 1 == 1)
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..count {
            value = (value << 1) | self.bit()? as u32;
        }
        Some(value)
    }
}

/// Reads a packet's bits in the Vorbis order (least significant bit of each byte first).
struct ForwardBits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl ForwardBits<'_> {
    fn bit(&mut self) -> Option<bool> {
        let byte = *self.bytes.get(self.at / 8)?;
        let value = byte >> (self.at % 8) & 1 == 1;
        self.at += 1;
        Some(value)
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        let mut value = 0u32;
        for i in 0..count {
            value |= (self.bit()? as u32) << i;
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_files::{all_fixtures, packets_of};
    use lewton::audio::get_decoded_sample_count;
    use lewton::header::{read_header_ident, read_header_setup};

    #[test]
    fn the_modes_give_lewtons_own_count_for_every_packet_of_every_test_file() {
        for (name, bytes) in all_fixtures() {
            let packets = packets_of(bytes);
            let ident = read_header_ident(&packets[0]).unwrap();
            let setup = read_header_setup(&packets[2], ident.audio_channels, (ident.blocksize_0, ident.blocksize_1)).unwrap();
            let table = ModeTable::from_setup_packet(&packets[2], 1 << ident.blocksize_0, 1 << ident.blocksize_1)
                .unwrap_or_else(|| panic!("{name}: no mode table"));
            assert!(table.mode_count() >= 1, "{name}");
            let mut long_then_short = 0;
            for packet in &packets[3..] {
                let shape = table.shape(packet).unwrap_or_else(|| panic!("{name}: no shape"));
                let lewton = get_decoded_sample_count(&ident, &setup, packet).unwrap();
                assert_eq!(table.lewton_count(&shape), lewton, "{name}");
                if shape.long && !shape.next_long {
                    long_then_short += 1;
                }
            }
            if name.contains("mix") {
                assert!(long_then_short > 0, "{name}: the test file should switch block sizes");
            }
        }
    }

    #[test]
    fn header_packets_have_no_shape_and_a_non_setup_packet_has_no_table() {
        let packets = packets_of(include_bytes!("../../fixtures/ogg/mono-44100-q4-sine440-2s.ogg"));
        assert!(ModeTable::from_setup_packet(&packets[0], 256, 2048).is_none());
        let table = ModeTable::from_setup_packet(&packets[2], 256, 2048).unwrap();
        assert!(table.shape(&packets[0]).is_none());
        assert!(table.shape(&[]).is_none());
    }

    #[test]
    fn the_counts_follow_the_window_arithmetic() {
        let table = ModeTable { long_block: vec![false, true], mode_bits: 1, short_size: 256, long_size: 2048 };
        let short = PacketShape { block_size: 256, long: false, previous_long: true, next_long: true };
        let long_into_short = PacketShape { block_size: 2048, long: true, previous_long: false, next_long: false };
        assert_eq!(table.lewton_count(&short), 128);
        assert_eq!(table.lewton_count(&long_into_short), 1472 - 448);
        assert_eq!(table.lewton_lead(&long_into_short), 1472 - 1024);
        assert_eq!(table.lewton_lead(&short), 0);
        assert_eq!(table.spec_count(256, &long_into_short), 64 + 512);
    }
}
