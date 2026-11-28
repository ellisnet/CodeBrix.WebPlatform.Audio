use std::sync::Arc;

use super::*;
use crate::test_files::*;

/// Decodes a whole file pushed in pieces of the given sizes (cycled), slices of `slice` frames.
fn decode_all(bytes: &[u8], piece_sizes: &[usize], slice: usize) -> (Vec<PcmPiece>, VorbisStreamDecoder) {
    let mut decoder = VorbisStreamDecoder::new();
    let mut pieces = Vec::new();
    let mut at = 0;
    let mut i = 0;
    while at < bytes.len() {
        let size = piece_sizes[i % piece_sizes.len()].min(bytes.len() - at);
        decoder.push_bytes(&bytes[at..at + size]);
        at += size;
        i += 1;
        loop {
            let decoded = decoder.decode(slice).unwrap();
            if let Some(piece) = decoded.piece {
                assert!(piece.frames() <= slice);
                pieces.push(piece);
            }
            if decoded.state != DecoderState::Ready {
                break;
            }
        }
    }
    decoder.end_of_bytes();
    loop {
        let decoded = decoder.decode(slice).unwrap();
        if let Some(piece) = decoded.piece {
            pieces.push(piece);
        }
        if decoded.state == DecoderState::Finished {
            break;
        }
    }
    (pieces, decoder)
}

fn joined(pieces: &[PcmPiece]) -> Vec<Vec<f32>> {
    let mut channels = vec![Vec::new(); pieces[0].channel_count()];
    for piece in pieces {
        for (all, more) in channels.iter_mut().zip(&piece.channels) {
            all.extend_from_slice(more);
        }
    }
    channels
}

fn assert_contiguous_from(pieces: &[PcmPiece], start: u64) {
    let mut position = start;
    for piece in pieces {
        assert_eq!(piece.position, position);
        position = piece.end_position();
    }
}

fn headers_of(bytes: &[u8]) -> Arc<VorbisHeaders> {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(bytes);
    decoder.decode(0).unwrap();
    decoder.headers().unwrap().clone()
}

#[test]
fn every_test_file_decodes_bit_for_bit_like_lewtons_own_reader() {
    for (name, bytes) in all_fixtures() {
        let (pieces, decoder) = decode_all(bytes, &[4096], usize::MAX);
        let expected = expected_frames(name);
        assert_contiguous_from(&pieces, 0);
        let ours = joined(&pieces);
        assert_eq!(ours[0].len(), expected, "{name}: length in samples");
        let reference = reference_decode(bytes);
        assert_eq!(ours.len(), reference.len(), "{name}: channels");
        for (mine, theirs) in ours.iter().zip(&reference) {
            assert!(theirs.len() >= expected, "{name}");
            assert!(mine[..] == theirs[..expected], "{name}: samples differ from OggStreamReader");
        }
        assert_eq!(decoder.corrections(), 0, "{name}");
        assert_eq!(decoder.end_position(), Some(expected as u64), "{name}");
        let headers = decoder.headers().unwrap();
        assert_eq!(headers.channels(), reference.len());
        assert!(headers.audio_start() > 0 && (headers.audio_start() as usize) < bytes.len());
    }
}

#[test]
fn pieces_of_awkward_sizes_and_thin_slices_give_the_same_samples() {
    for bytes in [SINE_MONO_44100, TONES_STEREO_48000, NOISE_STEREO_44100, SHORT_MONO_48000] {
        let (whole, _) = decode_all(bytes, &[usize::MAX], usize::MAX);
        let (thin, _) = decode_all(bytes, &[1, 7, 333, 2, 4096, 13], 100);
        assert_contiguous_from(&thin, 0);
        assert_eq!(joined(&thin), joined(&whole));
    }
}

#[test]
fn the_sample_rate_and_the_channel_layout_are_reported() {
    let (pieces, decoder) = decode_all(TONES_STEREO_48000, &[8192], usize::MAX);
    let headers = decoder.headers().unwrap();
    assert_eq!(headers.sample_rate(), 48000);
    assert_eq!(headers.channels(), 2);
    assert!(pieces.iter().all(|p| p.sample_rate == 48000));
    let channels = joined(&pieces);
    let frequency = |samples: &[f32]| {
        let crossings = samples.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        crossings as f64 / (samples.len() as f64 / 48000.0)
    };
    let left = frequency(&channels[0][4800..139200]);
    let right = frequency(&channels[1][4800..139200]);
    assert!((left - 440.0).abs() < 2.0, "left {left}");
    assert!((right - 660.0).abs() < 2.0, "right {right}");
}

#[test]
fn a_stream_whose_first_page_says_it_starts_part_way_in_drops_the_surplus_at_the_start() {
    let shifted = repack(SINE_MONO_44100, 1234, -100);
    let (pieces, decoder) = decode_all(&shifted, &[4096], usize::MAX);
    let reference = reference_decode(SINE_MONO_44100);
    let ours = joined(&pieces);
    assert_contiguous_from(&pieces, 0);
    assert_eq!(ours[0].len(), 88200 - 100);
    assert!(ours[0][..] == reference[0][100..88200]);
    assert_eq!(decoder.end_position(), Some(88100));
}

#[test]
fn a_file_cut_out_of_a_live_stream_counts_its_positions_from_its_own_first_sample() {
    // The cut file's packets are the original's from 29.6 s on, so every sample it decodes is the
    // original's sample at the same granule position: position p of the cut is the original's
    // position origin + p.
    let original = reference_decode(CLICKS_MONO_22050);
    let (pieces, decoder) = decode_all(CUT_CLICKS_MONO_22050, &[777, 4096], 1000);
    assert_eq!(decoder.time_origin(), Some(CUT_CLICKS_ORIGIN));
    assert_eq!(decoder.end_position(), Some(CUT_CLICKS_FRAMES));
    assert_contiguous_from(&pieces, 0);
    let ours = joined(&pieces);
    assert_eq!(ours[0].len() as u64, CUT_CLICKS_FRAMES);
    let at = CUT_CLICKS_ORIGIN as usize;
    assert!(ours[0][..] == original[0][at..at + CUT_CLICKS_FRAMES as usize], "the samples are the original's at the same granule positions");
}

#[test]
fn a_mid_stream_start_of_a_cut_file_counts_from_the_origin_it_is_given() {
    let bytes = CUT_CLICKS_MONO_22050;
    let headers = headers_of(bytes);
    let original = reference_decode(CLICKS_MONO_22050);
    let (start, header) = page_table(bytes)[6];
    let target = header.granule_position().unwrap() - CUT_CLICKS_ORIGIN + 1234;
    let mut decoder = VorbisStreamDecoder::mid_stream(headers, start as u64, target).with_time_origin(CUT_CLICKS_ORIGIN);
    decoder.push_bytes(&bytes[start..]);
    decoder.end_of_bytes();
    let mut pieces = Vec::new();
    while let Some(piece) = decoder.decode(1000).unwrap().piece {
        pieces.push(piece);
    }
    assert_contiguous_from(&pieces, target);
    assert_eq!(decoder.end_position(), Some(CUT_CLICKS_FRAMES));
    let ours = joined(&pieces);
    assert_eq!(ours[0].len() as u64, CUT_CLICKS_FRAMES - target);
    let at = (CUT_CLICKS_ORIGIN + target) as usize;
    assert!(ours[0][..] == original[0][at..(CUT_CLICKS_ORIGIN + CUT_CLICKS_FRAMES) as usize]);
}

#[test]
fn a_stream_whose_granules_are_shifted_up_keeps_its_samples_and_its_length() {
    // The same packets under a numbering that begins 10 s in: positions from 0, the length of the
    // file, the reference samples - and the start-trim and end-trim rules still hold.
    let shifted = repack(SINE_MONO_44100, 1234, 441_000);
    let (pieces, decoder) = decode_all(&shifted, &[4096], usize::MAX);
    assert_eq!(decoder.time_origin(), Some(441_000));
    assert_contiguous_from(&pieces, 0);
    let ours = joined(&pieces);
    assert_eq!(ours[0].len(), 88200);
    assert!(ours[0][..] == reference_decode(SINE_MONO_44100)[0][..88200]);
    assert_eq!(decoder.end_position(), Some(88200));
}

#[test]
fn a_stream_on_one_page_whose_granule_lies_beyond_its_samples_begins_later_and_is_not_trimmed() {
    // One page that is both the first and the last: a granule position below what its packets
    // decode to trims the end (the plain file: 960 samples); one above it can only mean a later
    // beginning (libvorbisfile reads it so too), and every sample is kept.
    let (plain, _) = decode_all(SHORT_MONO_48000, &[4096], usize::MAX);
    assert_eq!(joined(&plain)[0].len(), 960);
    let untrimmed = reference_decode(SHORT_MONO_48000);
    let shifted = repack(SHORT_MONO_48000, 5, 48_000);
    let (pieces, decoder) = decode_all(&shifted, &[4096], usize::MAX);
    assert_contiguous_from(&pieces, 0);
    assert!(untrimmed[0].len() > 960);
    assert_eq!(joined(&pieces), untrimmed);
    assert_eq!(decoder.end_position(), Some(untrimmed[0].len() as u64));
    assert_eq!(decoder.time_origin(), Some(48_960 - untrimmed[0].len() as u64));
}

#[test]
fn the_header_packets_parse_again_to_headers_that_decode_the_same() {
    use crate::test_memory::held_bytes;
    for (name, bytes) in all_fixtures() {
        let before = held_bytes();
        let headers = headers_of(bytes);
        let parsed_size = held_bytes() - before;
        let packets = headers.packets().clone();
        let started = std::time::Instant::now();
        let again = Arc::new(packets.parse().unwrap());
        let parse_time = started.elapsed();
        println!("{name}: parsed headers hold {parsed_size} bytes, their packets {} bytes; parsed again in {parse_time:?}", packets.bytes());
        assert!(packets.bytes() < 8 * 1024, "{name}");
        assert_eq!((again.sample_rate(), again.channels(), again.serial(), again.audio_start()), (headers.sample_rate(), headers.channels(), headers.serial(), headers.audio_start()));
        assert_eq!(again.comments(), headers.comments());
        assert_eq!(again.block_sizes(), headers.block_sizes());
        let start = headers.audio_start() as usize;
        let decode = |h: Arc<VorbisHeaders>| {
            let mut decoder = VorbisStreamDecoder::from_audio_start(h, 0);
            decoder.push_bytes(&bytes[start..]);
            decoder.end_of_bytes();
            let mut pieces = Vec::new();
            while let Some(piece) = decoder.decode(usize::MAX).unwrap().piece {
                pieces.push(piece);
            }
            joined(&pieces)
        };
        assert!(decode(again) == decode(headers), "{name}: the same samples");
    }
}

#[test]
fn the_end_of_stream_trims_to_the_last_granule_position() {
    let shortened = repack(SINE_MONO_22050, 99, 0);
    let (pieces, _) = decode_all(&shortened, &[4096], usize::MAX);
    assert_eq!(joined(&pieces)[0].len(), 22050);
}

#[test]
fn starting_on_any_page_in_the_middle_gives_the_reference_samples_at_their_positions() {
    for bytes in [CLICKS_MONO_22050, MIX_STEREO_44100] {
        let headers = headers_of(bytes);
        let reference = reference_decode(bytes);
        let pages = page_table(bytes);
        for &(start, header) in pages.iter().filter(|(start, h)| *start as u64 >= headers.audio_start() && !h.last_of_stream) {
            let mut decoder = VorbisStreamDecoder::mid_stream(headers.clone(), start as u64, 0);
            decoder.push_bytes(&bytes[start..]);
            decoder.end_of_bytes();
            let first = decoder.decode(4000).unwrap().piece.unwrap();
            let at = first.position as usize;
            assert!(at as u64 <= header.granule_position().unwrap() + 2048);
            for (mine, theirs) in first.channels.iter().zip(&reference) {
                assert!(mine[..] == theirs[at..at + mine.len()], "page at byte {start}: samples differ at position {at}");
            }
        }
    }
}

#[test]
fn a_mid_stream_start_drops_everything_before_the_wanted_sample() {
    let bytes = CLICKS_MONO_22050;
    let headers = headers_of(bytes);
    let reference = reference_decode(bytes);
    let pages = page_table(bytes);
    let (start, header) = pages[30];
    let target = header.granule_position().unwrap() + 3000;
    let mut decoder = VorbisStreamDecoder::mid_stream(headers, start as u64, target);
    for piece in bytes[start..].chunks(500) {
        decoder.push_bytes(piece);
    }
    decoder.end_of_bytes();
    let mut pieces = Vec::new();
    while let Some(piece) = decoder.decode(1000).unwrap().piece {
        pieces.push(piece);
    }
    assert_contiguous_from(&pieces, target);
    let ours = joined(&pieces);
    assert_eq!(ours[0].len() as u64, 75 * 22050 - target);
    assert!(ours[0][..] == reference[0][target as usize..75 * 22050]);
}

#[test]
fn from_the_audio_start_with_known_headers_gives_the_whole_track_again() {
    let headers = headers_of(TONES_STEREO_48000);
    let start = headers.audio_start() as usize;
    let mut decoder = VorbisStreamDecoder::from_audio_start(headers, 0);
    decoder.push_bytes(&TONES_STEREO_48000[start..]);
    decoder.end_of_bytes();
    let mut pieces = Vec::new();
    while let Some(piece) = decoder.decode(usize::MAX).unwrap().piece {
        pieces.push(piece);
    }
    let (whole, _) = decode_all(TONES_STEREO_48000, &[4096], usize::MAX);
    assert_eq!(joined(&pieces), joined(&whole));
}

#[test]
fn a_damaged_page_leaves_a_gap_and_decoding_goes_on_in_position() {
    let pages = page_table(CLICKS_MONO_22050);
    let (start, header) = pages[20];
    let mut damaged = CLICKS_MONO_22050.to_vec();
    damaged[start + header.header_len + 100] ^= 0xff;
    let (pieces, _) = decode_all(&damaged, &[4096], usize::MAX);
    let reference = reference_decode(CLICKS_MONO_22050);
    let breaks = pieces.windows(2).filter(|w| w[0].end_position() != w[1].position).count();
    assert_eq!(breaks, 1);
    for piece in &pieces {
        let at = piece.position as usize;
        assert!(piece.channels[0][..] == reference[0][at..at + piece.frames()], "at {at}");
    }
    assert_eq!(pieces.last().unwrap().end_position(), 75 * 22050);
}

#[test]
fn a_second_logical_stream_is_refused() {
    let other = repack(SINE_MONO_22050, 7, 0);
    let pages = page_table(SINE_MONO_44100);
    let header_end = pages[2].0;
    let mut muxed = SINE_MONO_44100[..header_end].to_vec();
    let other_pages = page_table(&other);
    muxed.extend_from_slice(&other[..other_pages[0].1.page_len()]);
    muxed.extend_from_slice(&SINE_MONO_44100[header_end..]);
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&muxed);
    let mut result = Ok(());
    for _ in 0..100 {
        match decoder.decode(usize::MAX) {
            Err(error) => {
                result = Err(error);
                break;
            }
            Ok(decoded) if decoded.state == DecoderState::Ready => {}
            Ok(_) => break,
        }
    }
    assert_eq!(result, Err(DecodeError::MultipleStreams { first: 0, other: 7 }));
    assert!(decoder.decode(10).is_err(), "the error stays");
}

#[test]
fn bytes_that_are_not_ogg_are_refused() {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0");
    assert_eq!(decoder.decode(100), Err(DecodeError::NotOgg));
    let mut short = VorbisStreamDecoder::new();
    short.push_bytes(b"Og");
    assert_eq!(short.decode(100).unwrap().state, DecoderState::NeedMoreBytes);
}

#[test]
fn an_ogg_file_of_another_codec_is_refused_as_not_vorbis() {
    use ogg::writing::{PacketWriteEndInfo, PacketWriter};
    let mut bytes = Vec::new();
    {
        let mut writer = PacketWriter::new(&mut bytes);
        let head = b"OpusHead\x01\x02\x38\x01\x80\xbb\0\0\0\0\0".to_vec().into_boxed_slice();
        writer.write_packet(head, 5, PacketWriteEndInfo::EndPage, 0).unwrap();
    }
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&bytes);
    assert_eq!(decoder.decode(100), Err(DecodeError::Header(HeaderError::NotVorbis)));
}

#[test]
fn the_callers_budget_stops_the_slice_after_a_packet() {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(MIX_STEREO_44100);
    decoder.decode(0).unwrap();
    let mut calls = 0;
    let decoded = decoder
        .decode_while(usize::MAX, &mut || {
            calls += 1;
            calls < 3
        })
        .unwrap();
    assert_eq!(calls, 3);
    assert_eq!(decoded.state, DecoderState::Ready);
    assert!(decoded.piece.map_or(0, |p| p.frames()) < 44100);
    let ms = decoder.decode_milliseconds(10.0).unwrap();
    assert_eq!(ms.piece.unwrap().frames(), 441);
}

#[test]
fn the_headers_are_reported() {
    let headers = headers_of(SWEEPS_STEREO_32000);
    assert_eq!(headers.sample_rate(), 32000);
    assert_eq!(headers.channels(), 2);
    assert!(!headers.vendor().is_empty(), "{}", headers.vendor());
    assert!(headers.header_bytes() > 0);
    let (short, long) = headers.block_sizes();
    assert!(short < long);
}

/// The decoding speed on this machine, as a multiple of real time: the push decoder, and lewton's
/// own reader for comparison. A measurement, not a check; run it by hand, optimised, from the
/// crate set's folder:
///     cargo test --offline --release --manifest-path ../codebrix-audio/Cargo.toml -- --ignored --nocapture decoding_speed
#[test]
#[ignore = "a measurement, not a check: run it by hand in release"]
fn decoding_speed_against_real_time() {
    use std::time::Instant;
    for (name, bytes) in [("stereo-44100-q5-mix-30s", MIX_STEREO_44100), ("stereo-48000-q6-left440-right660-3s", TONES_STEREO_48000), ("mono-22050-q0-clicks-75s", CLICKS_MONO_22050)] {
        let rounds = 5;
        let started = Instant::now();
        let mut audio_seconds = 0.0;
        for _ in 0..rounds {
            let mut decoder = VorbisStreamDecoder::new();
            decoder.push_bytes(bytes);
            decoder.end_of_bytes();
            let mut frames = 0;
            while let Some(piece) = decoder.decode(4096).unwrap().piece {
                frames += piece.frames();
            }
            audio_seconds += frames as f64 / decoder.headers().unwrap().sample_rate() as f64;
        }
        let ours = audio_seconds / started.elapsed().as_secs_f64();
        let started = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(reference_decode(bytes));
        }
        let theirs = audio_seconds / started.elapsed().as_secs_f64();
        println!("{name}: push decoder {ours:.0} x real time; lewton's OggStreamReader {theirs:.0} x real time");
    }
}
