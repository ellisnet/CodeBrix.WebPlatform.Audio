use super::*;
use crate::pcm::PcmPiece;
use crate::test_files::*;
use crate::vorbis::DecoderState;

/// Runs a planner against a file held in memory, answering every range exactly.
fn run(planner: &mut SeekPlanner, file: &[u8]) -> Result<(Arc<TrackLayout>, SeekPlan), SeekError> {
    let total = file.len() as u64;
    let mut step = planner.start()?;
    loop {
        match step {
            SeekStep::Fetch(range) => {
                let (start, end) = match range {
                    ByteRange::From { start } => (start, total),
                    ByteRange::Span { start, length } => (start, (start + length).min(total)),
                    ByteRange::Last { length } => (total - length.min(total), total),
                };
                assert!(start < end, "an empty range was asked for: {range:?}");
                step = planner.provide(start, &file[start as usize..end as usize], Some("\"v1\""))?;
            }
            SeekStep::Ready { layout, plan } => return Ok((layout, plan)),
        }
    }
}

/// Decodes from the plan's offset to the end of the file.
fn play(file: &[u8], layout: &TrackLayout, plan: &SeekPlan, frames: usize) -> Option<PcmPiece> {
    let mut decoder = plan.decoder(layout)?;
    decoder.push_bytes(&file[plan.byte_offset()? as usize..]);
    decoder.end_of_bytes();
    let mut out: Option<PcmPiece> = None;
    while out.as_ref().map_or(0, |p| p.frames()) < frames {
        let decoded = decoder.decode(frames).unwrap();
        match decoded.piece {
            Some(piece) => match &mut out {
                None => out = Some(piece),
                Some(all) => {
                    assert_eq!(all.end_position(), piece.position);
                    for (a, b) in all.channels.iter_mut().zip(piece.channels) {
                        a.extend(b);
                    }
                }
            },
            None if decoded.state == DecoderState::Finished => break,
            None => {}
        }
    }
    out
}

#[test]
fn every_target_starts_on_its_exact_sample_with_the_reference_samples() {
    for (file, end) in [(CLICKS_MONO_22050, 75 * 22050u64), (MIX_STEREO_44100, 30 * 44100)] {
        let reference = reference_decode(file);
        let targets = [0, 1, 777, 2048, 4097, end / 7, end / 3, end / 2, end * 2 / 3, end - 50_000, end - 3000, end - 1];
        for target in targets {
            let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Sample(target));
            let (layout, plan) = run(&mut planner, file).unwrap();
            assert_eq!(layout.end_position, end);
            assert!(planner.requests() <= 14, "target {target}: {} requests", planner.requests());
            if let SeekPlan::FromPage { first_position, discard, target: t, .. } = plan {
                assert_eq!(t, target);
                assert_eq!(first_position + discard, target);
                assert!(discard < 3 * 44100, "target {target}: decoding starts {discard} samples early");
            }
            let wanted = 2000.min((end - target) as usize);
            let piece = play(file, &layout, &plan, wanted).unwrap();
            assert_eq!(piece.position, target, "target {target}");
            for (mine, theirs) in piece.channels.iter().zip(&reference) {
                let at = target as usize;
                assert!(mine[..wanted] == theirs[at..at + wanted], "target {target}: samples differ");
            }
        }
    }
}

#[test]
fn the_page_to_start_from_reports_where_decoding_from_it_begins() {
    let file = CLICKS_MONO_22050;
    let target = 40 * 22050 + 123;
    let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Sample(target));
    let (layout, plan) = run(&mut planner, file).unwrap();
    let SeekPlan::FromPage { byte_offset, first_position, .. } = plan else {
        panic!("expected a start from a page, got {plan:?}");
    };
    let mut decoder = VorbisStreamDecoder::mid_stream(layout.headers.clone(), byte_offset, 0);
    decoder.push_bytes(&file[byte_offset as usize..]);
    assert_eq!(decoder.decode(10).unwrap().piece.unwrap().position, first_position);
}

#[test]
fn a_target_at_or_after_the_end_has_nothing_to_play() {
    for target in [SeekTarget::Sample(75 * 22050), SeekTarget::Sample(u64::MAX), SeekTarget::Seconds(80.0)] {
        let mut planner = SeekPlanner::new(CLICKS_MONO_22050.len() as u64, target);
        let (_, plan) = run(&mut planner, CLICKS_MONO_22050).unwrap();
        assert_eq!(plan, SeekPlan::AtEnd);
        assert!(plan.byte_offset().is_none());
    }
}

#[test]
fn a_target_at_zero_starts_from_the_first_audio_page() {
    let mut planner = SeekPlanner::new(MIX_STEREO_44100.len() as u64, SeekTarget::Seconds(0.0));
    let (layout, plan) = run(&mut planner, MIX_STEREO_44100).unwrap();
    assert_eq!(plan, SeekPlan::FromAudioStart { byte_offset: layout.headers.audio_start(), target: 0 });
    assert!((layout.duration_seconds() - 30.0).abs() < 1e-9);
}

#[test]
fn a_tiny_file_arrives_in_the_first_range_and_needs_no_other_request_than_its_end() {
    let file = SHORT_MONO_48000;
    let reference = reference_decode(file);
    let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Sample(500));
    let (layout, plan) = run(&mut planner, file).unwrap();
    assert_eq!(layout.end_position, 960);
    assert!(planner.requests() <= 2);
    let piece = play(file, &layout, &plan, 460).unwrap();
    assert_eq!(piece.position, 500);
    assert_eq!(piece.frames(), 460);
    assert!(piece.channels[0][..] == reference[0][500..960]);
}

#[test]
fn a_known_layout_skips_the_first_two_steps() {
    let file = CLICKS_MONO_22050;
    let mut first = SeekPlanner::new(file.len() as u64, SeekTarget::Seconds(10.0));
    let (layout, _) = run(&mut first, file).unwrap();
    let mut again = SeekPlanner::with_layout(layout.clone(), SeekTarget::Seconds(60.0));
    let (_, plan) = run(&mut again, file).unwrap();
    assert!(again.requests() < first.requests());
    let piece = play(file, &layout, &plan, 10).unwrap();
    assert_eq!(piece.position, 60 * 22050);
}

#[test]
fn small_ranges_still_find_the_page() {
    let options = SeekOptions { head_bytes: 512, tail_bytes: 256, probe_bytes: 300, max_requests: 400 };
    let target = 51 * 22050;
    let mut planner = SeekPlanner::with_options(CLICKS_MONO_22050.len() as u64, SeekTarget::Sample(target), options);
    let (layout, plan) = run(&mut planner, CLICKS_MONO_22050).unwrap();
    assert_eq!(play(CLICKS_MONO_22050, &layout, &plan, 10).unwrap().position, target);
}

#[test]
fn a_chained_file_is_refused() {
    let mut chained = SINE_MONO_44100.to_vec();
    chained.extend_from_slice(&repack(SINE_MONO_22050, 9, 0));
    let mut planner = SeekPlanner::new(chained.len() as u64, SeekTarget::Seconds(1.0));
    assert_eq!(run(&mut planner, &chained).unwrap_err(), SeekError::MultipleStreams);
}

#[test]
fn a_file_that_changes_between_requests_is_refused() {
    let file = CLICKS_MONO_22050;
    let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Seconds(30.0));
    let SeekStep::Fetch(ByteRange::Span { start, length }) = planner.start().unwrap() else {
        panic!("the start of the file comes first");
    };
    let step = planner.provide(start, &file[start as usize..(start + length) as usize], Some("\"a\"")).unwrap();
    let SeekStep::Fetch(ByteRange::Last { length }) = step else {
        panic!("the end of the file comes second");
    };
    let total = file.len() as u64;
    let result = planner.provide(total - length, &file[(total - length) as usize..], Some("\"b\""));
    assert_eq!(result.unwrap_err(), SeekError::FileChanged);
}

#[test]
fn bytes_that_are_not_ogg_are_refused() {
    let file = vec![0x49u8; 50_000];
    let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Seconds(1.0));
    assert_eq!(run(&mut planner, &file).unwrap_err(), SeekError::NotOgg);
}

#[test]
fn bytes_from_the_wrong_place_are_refused() {
    let mut planner = SeekPlanner::new(CLICKS_MONO_22050.len() as u64, SeekTarget::Seconds(1.0));
    planner.start().unwrap();
    assert!(matches!(planner.provide(10, &CLICKS_MONO_22050[10..100], None), Err(SeekError::UnexpectedBytes(_))));
}

#[test]
fn a_file_replaced_between_two_seeks_is_refused_by_the_second() {
    let file = CLICKS_MONO_22050;
    let mut first = SeekPlanner::new(file.len() as u64, SeekTarget::Seconds(10.0));
    let (layout, _) = run(&mut first, file).unwrap();
    assert_eq!(layout.etag.as_deref(), Some("\"v1\""));
    // The second seek reuses what the first learned; the server now answers for another file.
    let mut second = SeekPlanner::with_layout(layout, SeekTarget::Seconds(50.0));
    let SeekStep::Fetch(range) = second.start().unwrap() else {
        panic!("a probe comes first");
    };
    let (start, end) = match range {
        ByteRange::Span { start, length } => (start, start + length),
        other => panic!("{other:?}"),
    };
    let result = second.provide(start, &file[start as usize..end.min(file.len() as u64) as usize], Some("\"v2\""));
    assert_eq!(result.unwrap_err(), SeekError::FileChanged);
}

#[test]
fn a_file_cut_out_of_a_live_stream_is_planned_from_its_own_first_sample() {
    // Its pages say 29.6 s and on; targets, plans and the length count from its first sample.
    let file = CUT_CLICKS_MONO_22050;
    let original = reference_decode(CLICKS_MONO_22050);
    let end = CUT_CLICKS_FRAMES;
    for target in [0, 1, 1500, 2048, 4097, end / 3, end / 2, end - 5000, end - 1] {
        let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Sample(target));
        let (layout, plan) = run(&mut planner, file).unwrap();
        assert_eq!(layout.time_origin, CUT_CLICKS_ORIGIN);
        assert_eq!(layout.end_position, end);
        assert!((layout.duration_seconds() - end as f64 / 22050.0).abs() < 1e-9);
        assert!(planner.requests() <= 14, "target {target}: {} requests", planner.requests());
        if let SeekPlan::FromPage { first_position, discard, .. } = plan {
            assert_eq!(first_position + discard, target);
            assert!(discard < 3 * 22050, "target {target}: decoding starts {discard} samples early");
        }
        let wanted = 2000.min((end - target) as usize);
        let piece = play(file, &layout, &plan, wanted).unwrap();
        assert_eq!(piece.position, target, "target {target}");
        let at = (CUT_CLICKS_ORIGIN + target) as usize;
        assert!(piece.channels[0][..wanted] == original[0][at..at + wanted], "target {target}: samples differ");
    }
    // In seconds, and at or past its own end.
    let mut planner = SeekPlanner::new(file.len() as u64, SeekTarget::Seconds(5.0));
    let (layout, plan) = run(&mut planner, file).unwrap();
    assert_eq!(play(file, &layout, &plan, 10).unwrap().position, 5 * 22050);
    let mut planner = SeekPlanner::with_layout(layout.clone(), SeekTarget::Seconds(10.38));
    assert_eq!(run(&mut planner, file).unwrap().1, SeekPlan::AtEnd);
    let mut planner = SeekPlanner::with_layout(layout, SeekTarget::Seconds(10.37));
    assert!(matches!(run(&mut planner, file).unwrap().1, SeekPlan::FromPage { .. }));
}

#[test]
fn a_damaged_page_right_after_the_page_to_start_from_costs_no_more_than_a_probe() {
    let file = CLICKS_MONO_22050;
    let target = 30 * 22050u64;
    let fetch = |bytes: &[u8]| {
        let total = bytes.len() as u64;
        let mut planner = SeekPlanner::new(total, SeekTarget::Sample(target));
        let mut step = planner.start().unwrap();
        let mut fetched = 0u64;
        loop {
            match step {
                SeekStep::Fetch(range) => {
                    let (start, end) = match range {
                        ByteRange::From { start } => (start, total),
                        ByteRange::Span { start, length } => (start, (start + length).min(total)),
                        ByteRange::Last { length } => (total.saturating_sub(length), total),
                    };
                    fetched += end - start;
                    step = planner.provide(start, &bytes[start as usize..end as usize], None).unwrap();
                }
                SeekStep::Ready { layout, plan } => return (fetched, layout, plan),
            }
        }
    };
    let (clean, _, _) = fetch(file);
    // Damage the page after the one the clean plan starts from (its CRC then fails).
    let pages = page_table(file);
    let threshold = target - 2048;
    let low = pages.iter().rposition(|(_, h)| h.granule_position().is_some_and(|g| g <= threshold)).unwrap();
    let (next_start, next_header) = pages[low + 1];
    let mut damaged = file.to_vec();
    damaged[next_start + next_header.header_len + 3] ^= 0x40;
    let (fetched, layout, plan) = fetch(&damaged);
    let probe = SeekOptions::default().probe_bytes;
    assert!(fetched <= clean + 2 * probe, "{fetched} bytes fetched with the damage, {clean} without");
    // Playback begins where decoding the damaged file from its start first gives a sample at or
    // after the target (the target lies in the damaged page: its samples are lost either way).
    let piece = play(&damaged, &layout, &plan, 100).unwrap();
    let mut whole = VorbisStreamDecoder::new();
    whole.push_bytes(&damaged);
    whole.end_of_bytes();
    let first_after = loop {
        let piece = whole.decode(4096).unwrap().piece.unwrap();
        if piece.end_position() > target {
            break piece.position.max(target);
        }
    };
    assert_eq!(piece.position, first_after);
}
