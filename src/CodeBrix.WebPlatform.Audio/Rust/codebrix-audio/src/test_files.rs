//! The test audio files and two helpers on them, for the crate's own tests only.

use std::io::Cursor;

use lewton::inside_ogg::OggStreamReader;
use ogg::PacketReader;

/// Two seconds of a 440 Hz sine, mono, 44.1 kHz, quality 4.
pub const SINE_MONO_44100: &[u8] = include_bytes!("../fixtures/ogg/mono-44100-q4-sine440-2s.ogg");
/// One second of a 1000 Hz sine, mono, 22.05 kHz, quality 0.
pub const SINE_MONO_22050: &[u8] = include_bytes!("../fixtures/ogg/mono-22050-q0-sine1000-1s.ogg");
/// 960 samples of an 880 Hz sine, mono, 48 kHz: the audio fits on one page.
pub const SHORT_MONO_48000: &[u8] = include_bytes!("../fixtures/ogg/mono-48000-q4-short-960samples.ogg");
/// 75 seconds of a quiet 330 Hz tone with a click every half second, mono, 22.05 kHz, quality 0.
pub const CLICKS_MONO_22050: &[u8] = include_bytes!("../fixtures/ogg/mono-22050-q0-clicks-75s.ogg");
/// Three seconds, 440 Hz on the left and 660 Hz on the right, 48 kHz, quality 6.
pub const TONES_STEREO_48000: &[u8] = include_bytes!("../fixtures/ogg/stereo-48000-q6-left440-right660-3s.ogg");
/// Two seconds of two sweeps, stereo, 32 kHz, quality 10.
pub const SWEEPS_STEREO_32000: &[u8] = include_bytes!("../fixtures/ogg/stereo-32000-q10-sweeps-2s.ogg");
/// One and a half seconds of white noise, stereo, 44.1 kHz, quality 2.
pub const NOISE_STEREO_44100: &[u8] = include_bytes!("../fixtures/ogg/stereo-44100-q2-noise-1.5s.ogg");
/// Thirty seconds of chords with noise bursts, stereo, 44.1 kHz, quality 5.
pub const MIX_STEREO_44100: &[u8] = include_bytes!("../fixtures/ogg/stereo-44100-q5-mix-30s.ogg");
/// About ten seconds cut out of [`CLICKS_MONO_22050`] from 30 s on (ffmpeg, stream copy, the
/// original timestamps kept): a file whose granule positions begin far above 0, as a recording
/// cut out of a live stream does.
pub const CUT_CLICKS_MONO_22050: &[u8] = include_bytes!("../fixtures/ogg/mono-22050-q0-clicks-cut-from-30s.ogg");
/// The granule position the first sample of [`CUT_CLICKS_MONO_22050`] has (its time origin):
/// ffprobe's `start_pts` of the file (652800) plus the 512 samples its first packet covers, which
/// only primes the decoder (so ffmpeg's own decoder gives no sample for them either).
pub const CUT_CLICKS_ORIGIN: u64 = 653_312;
/// The length of [`CUT_CLICKS_MONO_22050`] in samples: its last granule position (882176) minus
/// its time origin - what ffmpeg's own decoder gives for the file (228864 samples).
pub const CUT_CLICKS_FRAMES: u64 = 228_864;

/// Every test file, with its name.
pub fn all_fixtures() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("mono-44100-q4-sine440-2s", SINE_MONO_44100),
        ("mono-22050-q0-sine1000-1s", SINE_MONO_22050),
        ("mono-48000-q4-short-960samples", SHORT_MONO_48000),
        ("mono-22050-q0-clicks-75s", CLICKS_MONO_22050),
        ("stereo-48000-q6-left440-right660-3s", TONES_STEREO_48000),
        ("stereo-32000-q10-sweeps-2s", SWEEPS_STEREO_32000),
        ("stereo-44100-q2-noise-1.5s", NOISE_STEREO_44100),
        ("stereo-44100-q5-mix-30s", MIX_STEREO_44100),
    ]
}

/// Every packet of a file, headers first, read with the `ogg` crate's blocking reader.
pub fn packets_of(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut reader = PacketReader::new(Cursor::new(bytes.to_vec()));
    let mut packets = Vec::new();
    while let Some(packet) = reader.read_packet().unwrap() {
        packets.push(packet.data);
    }
    packets
}

/// The whole file decoded by lewton's own blocking reader (the reference), one vector per
/// channel.
pub fn reference_decode(bytes: &[u8]) -> Vec<Vec<f32>> {
    let mut reader = OggStreamReader::new(Cursor::new(bytes.to_vec())).unwrap();
    let mut channels = vec![Vec::new(); reader.ident_hdr.audio_channels as usize];
    while let Some(packet) = reader.read_dec_packet_generic::<Vec<Vec<f32>>>().unwrap() {
        for (all, more) in channels.iter_mut().zip(packet) {
            all.extend(more);
        }
    }
    channels
}

/// The file's packets written again into new pages with the `ogg` crate's writer, under another
/// serial number and with every audio page's granule position moved by `granule_shift` (the
/// header pages keep 0). Page breaks stay where they were.
pub fn repack(bytes: &[u8], serial: u32, granule_shift: i64) -> Vec<u8> {
    use ogg::writing::{PacketWriteEndInfo, PacketWriter};
    let mut reader = PacketReader::new(Cursor::new(bytes.to_vec()));
    let mut out = Vec::new();
    {
        let mut writer = PacketWriter::new(&mut out);
        while let Some(packet) = reader.read_packet().unwrap() {
            let info = if packet.last_in_stream() {
                PacketWriteEndInfo::EndStream
            } else if packet.last_in_page() {
                PacketWriteEndInfo::EndPage
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            let granule = packet.absgp_page();
            let granule = if granule == 0 || granule == u64::MAX { granule } else { (granule as i64 + granule_shift).max(0) as u64 };
            writer.write_packet(packet.data.clone().into_boxed_slice(), serial, info, granule).unwrap();
        }
    }
    out
}

/// The positions and lengths of every page of a file.
pub fn page_table(bytes: &[u8]) -> Vec<(usize, crate::ogg_pages::PageHeader)> {
    crate::ogg_pages::pages_in(bytes)
}

/// The fixture lengths in samples per channel, as the encoder wrote them.
pub fn expected_frames(name: &str) -> usize {
    match name {
        "mono-44100-q4-sine440-2s" => 88200,
        "mono-22050-q0-sine1000-1s" => 22050,
        "mono-48000-q4-short-960samples" => 960,
        "mono-22050-q0-clicks-75s" => 75 * 22050,
        "stereo-48000-q6-left440-right660-3s" => 144000,
        "stereo-32000-q10-sweeps-2s" => 64000,
        "stereo-44100-q2-noise-1.5s" => 66150,
        "stereo-44100-q5-mix-30s" => 30 * 44100,
        _ => panic!("unknown fixture {name}"),
    }
}
