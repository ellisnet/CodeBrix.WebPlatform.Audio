use super::*;
use crate::test_files::*;

mod timeline_events;

/// The whole file through the push decoder, one vector per channel (the exact samples a track
/// plays when no resampling is needed).
fn decoded_all(bytes: &[u8]) -> Vec<Vec<f32>> {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(bytes);
    decoder.end_of_bytes();
    let mut channels: Vec<Vec<f32>> = Vec::new();
    while let Some(piece) = decoder.decode(10_000).unwrap().piece {
        if channels.is_empty() {
            channels = vec![Vec::new(); piece.channel_count()];
        }
        for (all, more) in channels.iter_mut().zip(piece.channels) {
            all.extend(more);
        }
    }
    channels
}

/// Answers a track's requests from a file held in memory: the seek planner's ranges at once,
/// open-ended streams a chunk per call, and the bounded reads of playing in order
/// ([`SequentialReads::Spans`]) at most a chunk per call too (a shorter answer than asked for: the
/// track asks for the rest), so that a slow server is as slow either way.
struct Server<'a> {
    file: &'a [u8],
    chunk: usize,
    etag: String,
    streams: Vec<(RequestId, usize)>,
    ranges: usize,
    streamed_from: Vec<u64>,
    cancelled: Vec<RequestId>,
    /// The bounded reads asked for and not answered yet: (id, start, end).
    spans: Vec<(RequestId, u64, u64)>,
    /// Every bounded read asked for: (id, start, length).
    span_reads: Vec<(RequestId, u64, u64)>,
    /// Every bounded read's answer: (start, bytes given).
    span_answers: Vec<(u64, u64)>,
}

impl<'a> Server<'a> {
    fn new(file: &'a [u8], chunk: usize) -> Server<'a> {
        Server { file, chunk, etag: "\"v1\"".to_string(), streams: Vec::new(), ranges: 0, streamed_from: Vec::new(), cancelled: Vec::new(), spans: Vec::new(), span_reads: Vec::new(), span_answers: Vec::new() }
    }

    /// Where the bytes are read from on for playing in order: the offset of each pass's first
    /// download or first bounded read (a bounded read that does not follow on from the one
    /// before starts a new pass).
    fn read_from(&self) -> Vec<u64> {
        let mut starts = self.streamed_from.clone();
        let mut next: Option<u64> = None;
        for (_, start, length) in &self.span_reads {
            if next != Some(*start) && !self.span_answers.iter().any(|(s, n)| s + n == *start) {
                starts.push(*start);
            }
            next = Some(start + length);
        }
        starts
    }

    fn serve_ogg(&mut self, track: &mut OggTrack) {
        let total = self.file.len() as u64;
        // Ranged answers may raise more requests at once; answer until none is left.
        loop {
            let requests = track.take_requests();
            if requests.is_empty() {
                break;
            }
            for request in requests {
                match request {
                    TrackRequest::FetchRange { id, range: ByteRange::Span { start, length } } if track.span_pass(id).is_some() => {
                        self.span_reads.push((id, start, length));
                        self.spans.push((id, start, (start + length).min(total)));
                    }
                    TrackRequest::FetchRange { id, range } => {
                        self.ranges += 1;
                        let (start, end) = match range {
                            ByteRange::From { start } => (start, total),
                            ByteRange::Span { start, length } => (start, (start + length).min(total)),
                            ByteRange::Last { length } => (total.saturating_sub(length), total),
                        };
                        track.provide_range(id, start, &self.file[start as usize..end as usize], total, Some(&self.etag));
                    }
                    TrackRequest::StreamFrom { id, offset } => {
                        self.streamed_from.push(offset);
                        if track.stream_answered(id, Some(&self.etag)) {
                            self.streams.push((id, offset as usize));
                        }
                    }
                    TrackRequest::Cancel { id } => {
                        self.cancelled.push(id);
                        self.streams.retain(|(s, _)| *s != id);
                        self.spans.retain(|(s, _, _)| *s != id);
                    }
                }
            }
        }
        let chunk = self.chunk;
        let file = self.file;
        // The bounded reads asked for: a chunk of each now (the track asks for the rest itself).
        for (id, start, end) in std::mem::take(&mut self.spans) {
            let given = (end - start).min(chunk as u64);
            self.span_answers.push((start, given));
            track.provide_range(id, start, &file[start as usize..(start + given) as usize], total, Some(&self.etag));
        }
        self.streams.retain_mut(|(id, at)| {
            let end = (*at + chunk).min(file.len());
            let wanted = track.push_bytes(*id, &file[*at..end]);
            *at = end;
            if !wanted {
                return false;
            }
            if end == file.len() {
                track.end_of_bytes(*id);
                return false;
            }
            true
        });
    }
}

/// Runs a track from `from` to `until` (timeline seconds) in 20 ms frames, serving it, and returns
/// the samples of each generation in order of their start, checking that they join exactly.
fn run(track: &mut OggTrack, server: &mut Server, from: f64, until: f64) -> Vec<(u32, f64, Vec<Vec<f32>>)> {
    let mut out: Vec<(u32, f64, Vec<Vec<f32>>)> = Vec::new();
    let mut next_position: Vec<(u32, u64)> = Vec::new();
    let mut time = from;
    while time < until {
        server.serve_ogg(track);
        for TrackPiece { generation, piece } in track.update(time, &mut || true).unwrap() {
            match next_position.iter_mut().find(|(g, _)| *g == generation) {
                Some((_, position)) => {
                    assert_eq!(piece.samples.position, *position, "pieces join exactly");
                    *position = piece.samples.end_position();
                }
                None => next_position.push((generation, piece.samples.end_position())),
            }
            match out.iter_mut().find(|(g, _, _)| *g == generation) {
                Some((_, _, channels)) => {
                    for (all, more) in channels.iter_mut().zip(piece.samples.channels) {
                        all.extend(more);
                    }
                }
                None => out.push((generation, piece.time, piece.samples.channels)),
            }
        }
        time += 0.02;
    }
    out
}

fn options_without_resampling() -> TrackOptions {
    TrackOptions { analysis: false, ..TrackOptions::default() }
}

#[test]
fn a_file_that_cannot_seek_is_streamed_whole_and_plays_every_sample() {
    let reference = decoded_all(TONES_STEREO_48000);
    let mut track = OggTrack::new(options_without_resampling(), 48000, None, TrackStart::At(0.5), 0.0);
    let mut server = Server::new(TONES_STEREO_48000, 777);
    let out = run(&mut track, &mut server, 0.0, 4.0);
    assert_eq!(server.ranges, 0);
    assert_eq!(server.streamed_from, vec![0]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].1, 0.5, "the first sample is heard at the start time");
    assert_eq!(out[0].2, reference);
    let events = track.take_events();
    assert!(events.contains(&TrackEvent::Ready { sample_rate: 48000, channels: 2 }));
    assert!(events.contains(&TrackEvent::LengthKnown(3.0)));
    assert!(events.contains(&TrackEvent::Ended));
    assert_eq!(track.state(4.0), TrackState::Ended);
}

#[test]
fn a_seekable_file_learns_its_length_first_and_plays_the_same_samples() {
    let reference = decoded_all(SWEEPS_STEREO_32000);
    let size = SWEEPS_STEREO_32000.len() as u64;
    let mut track = OggTrack::new(options_without_resampling(), 32000, Some(size), TrackStart::At(0.0), 0.0);
    let mut server = Server::new(SWEEPS_STEREO_32000, 4096);
    server.serve_ogg(&mut track);
    assert!(server.ranges >= 2, "the start and the end of the file");
    assert_eq!(track.duration(), Some(2.0));
    assert_eq!(track.take_events().first(), Some(&TrackEvent::LengthKnown(2.0)));
    let out = run(&mut track, &mut server, 0.0, 3.0);
    assert_eq!(out[0].2, reference);
}

#[test]
fn the_size_can_come_with_the_first_answer() {
    let reference = decoded_all(SINE_MONO_22050);
    let mut track = OggTrack::new(options_without_resampling(), 22050, Some(0), TrackStart::At(0.0), 0.0);
    match track.requests.front() {
        Some(TrackRequest::FetchRange { range: ByteRange::Span { start: 0, .. }, .. }) => {}
        other => panic!("{other:?}"),
    }
    let mut server = Server::new(SINE_MONO_22050, 1000);
    let out = run(&mut track, &mut server, 0.0, 1.5);
    assert_eq!(out[0].2, reference);
}

/// Both ways of reading a seekable file on: bounded spans (the default) and one open-ended
/// download per pass.
const BOTH_READS: [SequentialReads; 2] = [SequentialReads::Spans { span: DEFAULT_READ_SPAN, budget: DEFAULT_READ_SPAN }, SequentialReads::OpenEnded];

#[test]
fn a_seek_into_a_long_seekable_file_starts_on_the_exact_sample_with_few_requests() {
    let reference = decoded_all(CLICKS_MONO_22050);
    let size = CLICKS_MONO_22050.len() as u64;
    for reads in BOTH_READS {
        let mut track = OggTrack::with_reads(options_without_resampling(), 22050, Some(size), TrackStart::WhenReady, 42.5, reads);
        let mut server = Server::new(CLICKS_MONO_22050, 8192);
        let out = run(&mut track, &mut server, 10.0, 12.0);
        assert!(server.ranges < 12, "{reads:?}: {} ranged reads to plan", server.ranges);
        let from = server.read_from();
        assert_eq!(from.len(), 1, "{reads:?}: {from:?}");
        assert!(from[0] > size / 2, "{reads:?}: read from the middle, not the start");
        match reads {
            SequentialReads::Spans { .. } => assert!(server.streamed_from.is_empty() && !server.span_reads.is_empty(), "{reads:?}"),
            SequentialReads::OpenEnded => assert!(server.span_reads.is_empty(), "{reads:?}"),
        }
        let first = (42.5 * 22050.0) as usize;
        let heard = &out[0].2[0];
        assert!(heard.len() > 22050);
        assert_eq!(heard[..], reference[0][first..first + heard.len()], "{reads:?}");
        assert!((out[0].1 - (10.0 + track.options().ready_lead)).abs() < 0.03, "{reads:?}: heard as soon as ready: {}", out[0].1);
    }
}

#[test]
fn seeking_again_cancels_the_old_download_and_starts_a_new_generation() {
    let reference = decoded_all(CLICKS_MONO_22050);
    let size = CLICKS_MONO_22050.len() as u64;
    let mut track = OggTrack::with_reads(options_without_resampling(), 22050, Some(size), TrackStart::At(0.0), 0.0, SequentialReads::OpenEnded);
    let mut server = Server::new(CLICKS_MONO_22050, 256);
    run(&mut track, &mut server, 0.0, 1.0);
    let old_streams: Vec<RequestId> = server.streams.iter().map(|(id, _)| *id).collect();
    assert_eq!(old_streams.len(), 1);
    let cut = track.seek(60.0, TrackStart::At(1.5), 1.0);
    assert_eq!(cut, SeekCut { generation: 0, at: 1.5 });
    assert!(!track.push_bytes(old_streams[0], &[0; 10]), "the old download is no longer wanted");
    let out = run(&mut track, &mut server, 1.0, 3.0);
    assert!(server.cancelled.contains(&old_streams[0]));
    let new = out.iter().find(|(g, _, _)| *g == 1).expect("the new generation");
    assert_eq!(new.1, 1.5);
    let first = 60 * 22050;
    assert_eq!(new.2[0][..], reference[0][first..first + new.2[0].len()]);
}

#[test]
fn seeking_again_takes_back_or_cancels_the_outstanding_span_and_starts_a_new_generation() {
    let reference = decoded_all(CLICKS_MONO_22050);
    let size = CLICKS_MONO_22050.len() as u64;
    // A budget larger than the file: a span is always outstanding while the server is slow.
    let reads = SequentialReads::Spans { span: 4096, budget: 1 << 20 };
    for handed_out in [true, false] {
        let mut track = OggTrack::with_reads(options_without_resampling(), 22050, Some(size), TrackStart::At(0.0), 0.0, reads);
        let mut server = Server::new(CLICKS_MONO_22050, 256);
        run(&mut track, &mut server, 0.0, 1.0);
        // The outstanding span: handed out to the application (being fetched), or still waiting
        // to be taken.
        if handed_out {
            for request in track.take_requests() {
                if let TrackRequest::FetchRange { id, range: ByteRange::Span { start, length } } = request {
                    server.spans.push((id, start, (start + length).min(size)));
                }
            }
        }
        let outstanding: Vec<RequestId> = track.sources.values().filter_map(PassSource::outstanding).collect();
        assert_eq!(outstanding.len(), 1, "one span at a time");
        let cut = track.seek(60.0, TrackStart::At(1.5), 1.0);
        assert_eq!(cut, SeekCut { generation: 0, at: 1.5 });
        let waiting = track.requests.iter().any(|r| matches!(r, TrackRequest::FetchRange { id, .. } if *id == outstanding[0]));
        assert!(!waiting, "a span the application has not taken is taken back, never fetched");
        let cancelled = track.requests.iter().any(|r| *r == TrackRequest::Cancel { id: outstanding[0] });
        assert_eq!(cancelled, handed_out, "a span being fetched is cancelled");
        // A late answer to it changes nothing.
        let late = server.spans.first().copied();
        server.spans.clear();
        if let Some((id, start, end)) = late {
            track.provide_range(id, start, &CLICKS_MONO_22050[start as usize..end as usize], size, Some(&server.etag));
        }
        let out = run(&mut track, &mut server, 1.0, 3.0);
        let new = out.iter().find(|(g, _, _)| *g == 1).expect("the new generation");
        assert_eq!(new.1, 1.5);
        let first = 60 * 22050;
        assert_eq!(new.2[0][..], reference[0][first..first + new.2[0].len()], "handed out {handed_out}");
    }
}

/// What a run gives: each generation's start time and its samples.
type Heard = Vec<(u32, f64, Vec<Vec<f32>>)>;

/// Runs a track read in spans to its end, answering each span whole one frame after it was asked
/// for; checks at every frame that at most one span per pass is outstanding and that no more than
/// the budget plus one span is ever held undecoded or on the way. The spans asked for, in order.
fn spans_to_the_end(file: &[u8], rate: u32, reads: SequentialReads, looping: TrackLoop, until: f64) -> (Vec<(u64, u64)>, Heard) {
    let SequentialReads::Spans { span, budget } = reads else { panic!("spans only") };
    let size = file.len() as u64;
    let options = TrackOptions { looping, loop_lead: 1.0, ..options_without_resampling() };
    // Placed a second ahead, so that the first span (answered a frame after it is asked for)
    // is not late.
    let mut track = OggTrack::with_reads(options, rate, Some(size), TrackStart::At(1.0), 0.0, reads);
    let mut waiting: Vec<(RequestId, u64, u64)> = Vec::new();
    let mut asked: Vec<(u64, u64)> = Vec::new();
    let mut out: Heard = Vec::new();
    let mut largest_held = 0;
    let mut time = 0.0;
    while time < until {
        // Last frame's spans arrive whole.
        for (id, start, length) in std::mem::take(&mut waiting) {
            let end = (start + length).min(size);
            track.provide_range(id, start, &file[start as usize..end as usize], size, Some("\"v1\""));
        }
        loop {
            let requests = track.take_requests();
            if requests.is_empty() {
                break;
            }
            for request in requests {
                match request {
                    TrackRequest::FetchRange { id, range: ByteRange::Span { start, length } } if track.span_pass(id).is_some() => {
                        assert!(length <= span, "a span asks for at most {span} bytes: {length}");
                        asked.push((start, length));
                        waiting.push((id, start, length));
                    }
                    TrackRequest::FetchRange { id, range } => {
                        let (start, end) = match range {
                            ByteRange::From { start } => (start, size),
                            ByteRange::Span { start, length } => (start, (start + length).min(size)),
                            ByteRange::Last { length } => (size.saturating_sub(length), size),
                        };
                        track.provide_range(id, start, &file[start as usize..end as usize], size, Some("\"v1\""));
                    }
                    TrackRequest::StreamFrom { .. } => panic!("a seekable file of known size is read in spans"),
                    TrackRequest::Cancel { id } => waiting.retain(|(w, _, _)| *w != id),
                }
            }
        }
        // Every span on the way is the one outstanding span of a pass: one at a time per pass.
        let outstanding: Vec<RequestId> = track.sources.values().filter_map(|s| s.spans.as_ref().and_then(|r| r.outstanding)).collect();
        assert!(waiting.iter().all(|(id, _, _)| outstanding.contains(id)), "at {time:.2} s: {waiting:?} against {outstanding:?}");
        for source in track.sources.values() {
            let on_the_way: u64 = waiting.iter().filter(|(id, _, _)| source.spans.as_ref().is_some_and(|r| r.outstanding == Some(*id))).map(|(_, _, length)| *length).sum();
            let held = source.decoder.buffered_bytes() as u64 + on_the_way;
            let bound = budget.max(LONGEST_OGG_PAGE) + span;
            assert!(held <= bound, "at {time:.2} s: {held} bytes undecoded or on the way, budget {budget} (or one page) + span {span}");
            largest_held = largest_held.max(held);
        }
        for TrackPiece { generation, piece } in track.update(time, &mut || true).unwrap() {
            match out.iter_mut().find(|(g, _, _)| *g == generation) {
                Some((_, _, channels)) => {
                    for (all, more) in channels.iter_mut().zip(piece.samples.channels) {
                        all.extend(more);
                    }
                }
                None => out.push((generation, piece.time, piece.samples.channels)),
            }
        }
        time += 0.02;
    }
    if budget >= LONGEST_OGG_PAGE {
        assert!(largest_held <= budget + span, "{largest_held} bytes held, budget {budget} + span {span}");
    }
    (asked, out)
}

#[test]
fn spans_hold_no_more_than_the_budget_and_one_span_and_cover_the_file_exactly() {
    let reference = decoded_all(MIX_STEREO_44100);
    let size = MIX_STEREO_44100.len() as u64;
    for reads in [SequentialReads::Spans { span: 4096, budget: 8192 }, SequentialReads::Spans { span: 20_000, budget: 4096 }, SequentialReads::default()] {
        let (asked, out) = spans_to_the_end(MIX_STEREO_44100, 44100, reads, TrackLoop::Off, 32.0);
        // From the audio start found by the planner to the file's last byte: no gap, no overlap.
        let first = asked[0].0;
        let mut next = first;
        for (start, length) in &asked {
            assert_eq!(*start, next, "{reads:?}: each span starts where the last one ended");
            next = start + length;
        }
        assert_eq!(next, size, "{reads:?}: the last span ends at the file's end");
        assert!(asked.len() > 1 || matches!(reads, SequentialReads::Spans { span, .. } if span >= size));
        assert_eq!(out.len(), 1);
        assert!(out[0].2 == reference, "{reads:?}: every sample, in order");
    }
}

#[test]
fn a_loop_read_in_spans_is_still_gapless_and_each_pass_reads_from_its_loop_start() {
    let reference = decoded_all(TONES_STEREO_48000);
    let (asked, out) = spans_to_the_end(TONES_STEREO_48000, 48000, SequentialReads::Spans { span: 4096, budget: 4096 }, TrackLoop::Section { start: 1.0, end: 2.5 }, 7.5);
    assert_eq!(out.len(), 1, "one continuous generation");
    let (start, end) = (48000usize, 120000usize);
    let mut expected: Vec<Vec<f32>> = reference.iter().map(|c| c[..end].to_vec()).collect();
    for _ in 0..4 {
        for (e, c) in expected.iter_mut().zip(&reference) {
            e.extend_from_slice(&c[start..end]);
        }
    }
    let heard = &out[0].2;
    assert!(heard[0].len() > end + 2 * (end - start), "at least two repeats: {}", heard[0].len());
    for (h, e) in heard.iter().zip(&expected) {
        assert!(h[..] == e[..h.len()], "the repeats join without a seam");
    }
    // A pass that starts again: a span that does not follow on from the one before, after the
    // first pass's start.
    let restarts = asked.windows(2).filter(|w| w[1].0 != w[0].0 + w[0].1).count();
    assert!(restarts >= 2, "each repeat reads from its loop start: {asked:?}");
}

#[test]
fn a_loop_section_of_a_seekable_file_repeats_gaplessly_without_keeping_anything() {
    let reference = decoded_all(TONES_STEREO_48000);
    let size = TONES_STEREO_48000.len() as u64;
    let options = TrackOptions { looping: TrackLoop::Section { start: 1.0, end: 2.5 }, loop_lead: 1.0, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 48000, Some(size), TrackStart::At(0.5), 0.0);
    let mut server = Server::new(TONES_STEREO_48000, 2048);
    let out = run(&mut track, &mut server, 0.0, 6.5);
    assert_eq!(out.len(), 1, "one continuous generation");
    let (start, end) = (48000usize, 120000usize);
    let mut expected: Vec<Vec<f32>> = reference.iter().map(|c| c[..end].to_vec()).collect();
    for _ in 0..4 {
        for (e, c) in expected.iter_mut().zip(&reference) {
            e.extend_from_slice(&c[start..end]);
        }
    }
    let heard = &out[0].2;
    assert!(heard[0].len() > end + 2 * (end - start), "at least two repeats: {}", heard[0].len());
    for (h, e) in heard.iter().zip(&expected) {
        assert!(h[..] == e[..h.len()], "the repeats join without a seam");
    }
    let from = server.read_from();
    assert!(from.len() >= 3, "each pass reads again: {from:?}");
    assert!(from[1..].iter().all(|o| *o > 0), "a repeat seeks to the loop start");
    assert!(track.take_events().contains(&TrackEvent::LoopPassStarted { pass: 1 }));
}

#[test]
fn a_whole_track_loop_of_a_file_that_cannot_seek_streams_it_again_from_the_start() {
    let reference = decoded_all(SINE_MONO_22050);
    let options = TrackOptions { looping: TrackLoop::WholeTrack, loop_lead: 0.5, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 22050, None, TrackStart::At(0.5), 0.0);
    let mut server = Server::new(SINE_MONO_22050, 1500);
    let out = run(&mut track, &mut server, 0.0, 3.0);
    let heard = &out[0].2[0];
    assert!(heard.len() > 22050 + 11025);
    let mut twice = reference[0].clone();
    twice.extend_from_slice(&reference[0]);
    twice.extend_from_slice(&reference[0]);
    assert!(heard[..] == twice[..heard.len()]);
    assert!(server.streamed_from.iter().all(|o| *o == 0));
    assert!(server.streamed_from.len() >= 2);
}

#[test]
fn a_late_track_joins_in_position_under_the_default_policy() {
    let reference = decoded_all(SINE_MONO_44100);
    let mut track = OggTrack::new(options_without_resampling(), 44100, None, TrackStart::At(0.0), 0.0);
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    // Nothing is served until 0.6 s: the first 0.6 s are late and skipped.
    let mut time = 0.0;
    while time < 0.6 {
        track.update(time, &mut || true).unwrap();
        time += 0.02;
    }
    let out = run(&mut track, &mut server, time, 3.0);
    let first = out[0].1;
    assert!(first >= 0.6, "{first}");
    let position = (first * 44100.0).round() as usize;
    assert_eq!(out[0].2[0][..1000], reference[0][position..position + 1000]);
}

#[test]
fn under_the_waiting_policy_the_timeline_waits_until_enough_is_queued() {
    let options = TrackOptions { underrun: UnderrunPolicy::WaitForTrack, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 44100, None, TrackStart::At(0.0), 0.0);
    track.update(0.0, &mut || true).unwrap();
    assert!(track.wants_timeline_to_wait(0.0));
    assert_eq!(track.take_events(), vec![TrackEvent::TimelineMustWait]);
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    server.serve_ogg(&mut track);
    server.serve_ogg(&mut track);
    // The timeline stands at 0 while the track fills.
    let mut pieces = Vec::new();
    for _ in 0..5 {
        pieces.extend(track.update(0.0, &mut || true).unwrap());
    }
    assert!(!track.wants_timeline_to_wait(0.0));
    assert_eq!(pieces[0].piece.time, 0.0, "nothing was skipped");
    assert!(track.take_events().contains(&TrackEvent::TimelineMayResume));
}

#[test]
fn decoding_stops_when_the_budget_says_so() {
    let mut track = OggTrack::new(options_without_resampling(), 22050, None, TrackStart::At(0.0), 0.0);
    let mut server = Server::new(CLICKS_MONO_22050, 1 << 22);
    server.serve_ogg(&mut track);
    server.serve_ogg(&mut track);
    let mut calls = 0;
    track.update(0.0, &mut || {
        calls += 1;
        calls < 3
    })
    .unwrap();
    let queued = track.queued_ahead(0.0);
    assert!(queued > 0.0 && queued < 1.0, "a few slices only: {queued}");
}

#[test]
fn a_file_that_changes_between_reads_is_planned_again() {
    let size = CLICKS_MONO_22050.len() as u64;
    let mut track = OggTrack::new(options_without_resampling(), 22050, Some(size), TrackStart::WhenReady, 30.0);
    let mut server = Server::new(CLICKS_MONO_22050, 8192);
    // The first answer comes with one ETag, the rest with another.
    let first = track.take_requests();
    let TrackRequest::FetchRange { id, range: ByteRange::Span { start: 0, length } } = first[0] else { panic!("{first:?}") };
    track.provide_range(id, 0, &CLICKS_MONO_22050[..length as usize], size, Some("\"old\""));
    let out = run(&mut track, &mut server, 0.0, 1.0);
    assert!(!out.is_empty());
    assert!(!track.take_events().iter().any(|e| matches!(e, TrackEvent::Failed(_))));
}

#[test]
fn a_file_replaced_between_the_ranged_reads_and_the_download_is_planned_again() {
    let size = CLICKS_MONO_22050.len() as u64;
    let reference = decoded_all(CLICKS_MONO_22050);
    let mut track = OggTrack::new(options_without_resampling(), 22050, Some(size), TrackStart::WhenReady, 30.0);
    let mut server = Server::new(CLICKS_MONO_22050, 8192);
    // The ranged reads are answered with one ETag; the download (and everything after) with
    // another: the start has decoded nothing, so it is planned again from the start of the file.
    loop {
        let requests = track.take_requests();
        let reading_on = match requests[0] {
            TrackRequest::StreamFrom { .. } => true,
            TrackRequest::FetchRange { id, .. } => track.span_pass(id).is_some(),
            TrackRequest::Cancel { .. } => false,
        };
        // The download (or the first bounded read) goes to the server, which answers with the
        // new ETag.
        let TrackRequest::FetchRange { id, range } = requests[0] else {
            assert!(reading_on, "{requests:?}");
            track.requests.extend(requests);
            break;
        };
        if reading_on {
            track.requests.extend(requests);
            break;
        }
        let (start, end) = match range {
            ByteRange::From { start } => (start, size),
            ByteRange::Span { start, length } => (start, (start + length).min(size)),
            ByteRange::Last { length } => (size - length.min(size), size),
        };
        track.provide_range(id, start, &CLICKS_MONO_22050[start as usize..end as usize], size, Some("\"old\""));
    }
    let out = run(&mut track, &mut server, 0.0, 1.5);
    let events = track.take_events();
    assert!(!events.iter().any(|e| matches!(e, TrackEvent::Failed(_))), "{events:?}");
    assert!(server.ranges >= 2, "planned again with ranged reads: {}", server.ranges);
    let first = 30 * 22050;
    assert!(out[0].2[0][..] == reference[0][first..first + out[0].2[0].len()]);
}

#[test]
fn a_file_that_changes_between_two_downloads_while_it_plays_fails_with_a_plain_message() {
    for seekable in [false, true] {
        let options = TrackOptions { looping: TrackLoop::WholeTrack, loop_lead: 0.5, ..options_without_resampling() };
        let size = seekable.then_some(SINE_MONO_22050.len() as u64);
        let mut track = OggTrack::new(options, 22050, size, TrackStart::At(0.5), 0.0);
        let mut server = Server::new(SINE_MONO_22050, 1500);
        run(&mut track, &mut server, 0.0, 0.8);
        // Replaced on the server while the first pass plays: the next pass's answers differ.
        server.etag = "\"new\"".to_string();
        let mut time = 0.8;
        let mut failed = None;
        while time < 3.0 && failed.is_none() {
            server.serve_ogg(&mut track);
            let _ = track.update(time, &mut || true);
            failed = track.take_events().into_iter().find_map(|e| match e {
                TrackEvent::Failed(error) => Some(error),
                _ => None,
            });
            time += 0.02;
        }
        let error = failed.unwrap_or_else(|| panic!("seekable {seekable}: the change is reported"));
        assert_eq!(error, TrackError::Seek(SeekError::FileChanged), "seekable {seekable}");
        assert_eq!(error.to_string(), "the track cannot be positioned: the file changed between two requests");
        assert_eq!(track.state(time), TrackState::Failed);
    }
}

#[test]
fn a_download_answered_with_the_same_etag_is_taken_and_one_without_an_etag_too() {
    let mut track = OggTrack::new(options_without_resampling(), 22050, None, TrackStart::At(0.0), 0.0);
    let TrackRequest::StreamFrom { id, .. } = track.take_requests()[0] else { panic!() };
    assert!(track.stream_answered(id, None));
    assert!(track.stream_answered(id, Some("\"a\"")));
    assert!(track.stream_answered(id, Some("\"a\"")));
    assert!(!track.stream_answered(id + 100, Some("\"a\"")), "a request that was never made");
}

#[test]
fn bytes_that_are_not_ogg_fail_with_a_plain_message() {
    let mut track = OggTrack::new(options_without_resampling(), 48000, None, TrackStart::At(0.0), 0.0);
    let id = match track.take_requests()[0] {
        TrackRequest::StreamFrom { id, .. } => id,
        other => panic!("{other:?}"),
    };
    track.push_bytes(id, b"RIFF\x24\0\0\0WAVEfmt this is not an ogg file at all, it goes on for a while");
    track.end_of_bytes(id);
    let error = track.update(0.0, &mut || true).unwrap_err();
    assert!(error.to_string().starts_with("the track cannot be decoded"), "{error}");
    assert_eq!(track.state(0.0), TrackState::Failed);
}

#[test]
fn resampling_to_the_output_rate_keeps_the_length() {
    let mut track = OggTrack::new(TrackOptions::default(), 48000, None, TrackStart::At(0.5), 0.0);
    let mut server = Server::new(SINE_MONO_44100, 3000);
    let out = run(&mut track, &mut server, 0.0, 3.0);
    assert_eq!(out[0].2[0].len(), 96000);
    assert!(track.analysis(50.0, 8, 4).is_none(), "never decoded");
}

#[test]
fn analysis_is_there_slightly_ahead_of_the_play_position() {
    let mut track = OggTrack::new(TrackOptions::default(), 44100, None, TrackStart::At(0.0), 0.0);
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    run(&mut track, &mut server, 0.0, 0.5);
    // Processed (and so analysed) the schedule-ahead time ahead of the last update; held (decoded,
    // not yet processed) further.
    let ahead = track.analysis(0.68, 16, 8).expect("processed ahead");
    assert!(ahead.loudness > 0.5);
    assert_eq!(ahead.time, 0.68);
    assert!(track.analysis(1.5, 16, 8).is_none(), "held, not processed yet");
    assert!(track.queued_ahead(0.5) > 1.0, "held ahead (the rest of the two-second file)");
}

#[test]
fn a_raw_track_takes_the_same_path_through_the_hook() {
    let mut track = RawTrack::new(TrackOptions::default(), 48000, 48000, 2, TrackStart::WhenReady).unwrap();
    track.set_processor(Some(Box::new(|_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for v in channels[1].iter_mut() {
            *v = 0.0;
        }
    })));
    assert!(track.update(0.0).unwrap().is_empty(), "nothing before the first samples");
    track.push_interleaved(&[0.5; 9600]).unwrap();
    let pieces = track.update(2.0).unwrap();
    assert_eq!(pieces[0].piece.time, 2.0 + track.slot.options.ready_lead);
    assert!(pieces[0].piece.samples.channels[1].iter().all(|v| *v == 0.0));
    assert!(pieces[0].piece.samples.channels[0].iter().all(|v| *v == 0.5));
    assert!(track.wants_seconds(2.0) < 4.0);
    assert!(track.push(vec![vec![0.0; 3]]).is_err(), "one channel of two");
    track.finish_input();
    assert_eq!(track.wants_seconds(2.0), 0.0);
}

#[test]
fn a_track_asked_for_before_audio_starts_takes_the_start_it_is_given_later() {
    let mut track = OggTrack::new(options_without_resampling(), 44100, None, TrackStart::At(0.0), 0.0);
    track.set_start(TrackStart::At(7.0));
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    let out = run(&mut track, &mut server, 6.5, 7.5);
    assert_eq!(out[0].1, 7.0);
}

#[test]
fn loop_positions_wrap_as_the_loop_does() {
    let section = TrackLoop::Section { start: 2.0, end: 5.0 };
    assert_eq!(section.position_after(1.0, None), 1.0);
    assert_eq!(section.position_after(5.5, None), 2.5);
    assert_eq!(section.position_after(9.0, None), 3.0);
    assert_eq!(TrackLoop::WholeTrack.position_after(9.0, None), 9.0);
    assert_eq!(TrackLoop::Off.position_after(9.0, Some(4.0)), 9.0);
    assert_eq!(TrackLoop::Section { start: 3.0, end: 3.0 }.to_mode(1000), LoopMode::Off);
}

/// Feeds a track in 20 ms frames for `seconds`, serving it, and gives the largest piece handed out
/// (frames) and the events.
fn largest_piece_and_events(track: &mut OggTrack, server: &mut Server, seconds: f64) -> (usize, Vec<TrackEvent>) {
    let mut largest = 0;
    let mut events = Vec::new();
    let mut time = 0.0;
    while time < seconds {
        server.serve_ogg(track);
        if let Ok(pieces) = track.update(time, &mut || true) {
            for piece in pieces {
                largest = largest.max(piece.piece.samples.frames());
            }
        }
        events.extend(track.take_events());
        time += 0.02;
    }
    (largest, events)
}

#[test]
fn a_stream_whose_positions_begin_far_above_zero_plays_at_once_without_a_silence_buffer() {
    // A recording cut out of a live stream: its granule positions begin 10 s in.
    let file = repack(SINE_MONO_44100, 77, 10 * 44100);
    let mut track = OggTrack::new(options_without_resampling(), 44100, None, TrackStart::At(0.0), 0.0);
    let mut server = Server::new(&file, 4096);
    let (largest, events) = largest_piece_and_events(&mut track, &mut server, 3.0);
    assert!(largest < 44100, "no piece of a second or more of invented silence (largest {largest} frames)");
    assert!(events.contains(&TrackEvent::Ended), "it plays its 2 s and ends: {events:?}");
    assert!(events.contains(&TrackEvent::LengthKnown(2.0)), "its length is its own 2 s: {events:?}");
}

#[test]
fn a_file_cut_out_of_a_live_stream_plays_as_a_track_of_its_own_length() {
    // The cut file (its pages say 29.6 s and on), seekable and not: its length is its own, it
    // plays from its first sample, and a seek by time is counted from that sample.
    let file = CUT_CLICKS_MONO_22050;
    let cut = decoded_all(file);
    assert_eq!(cut[0].len() as u64, CUT_CLICKS_FRAMES);
    let length = CUT_CLICKS_FRAMES as f64 / 22050.0;
    for seekable in [false, true] {
        let size = seekable.then_some(file.len() as u64);
        let mut track = OggTrack::new(options_without_resampling(), 22050, size, TrackStart::At(0.5), 0.0);
        let mut server = Server::new(file, 4096);
        let out = run(&mut track, &mut server, 0.0, 1.0);
        assert_eq!(out[0].1, 0.5, "seekable {seekable}: its first sample at its start time");
        assert!(out[0].2[0][..] == cut[0][..out[0].2[0].len()], "seekable {seekable}: from the first sample");
        if seekable {
            assert_eq!(track.duration(), Some(length), "the length is known first for a seekable file");
        }
        track.seek(4.0, TrackStart::At(1.5), 1.0);
        let out = run(&mut track, &mut server, 1.0, 12.0);
        let after = out.iter().find(|(g, _, _)| *g == 1).expect("the new generation");
        assert_eq!(after.1, 1.5);
        let first = 4 * 22050;
        assert_eq!(after.2[0].len(), cut[0].len() - first, "seekable {seekable}: 00:04 to its end");
        assert!(after.2[0][..] == cut[0][first..], "seekable {seekable}: 00:04 of the file, exactly");
        assert_eq!(track.duration(), Some(length), "seekable {seekable}");
        assert_eq!(track.state(12.0), TrackState::Ended);
    }
}

#[test]
fn a_loop_section_of_a_file_cut_out_of_a_live_stream_is_counted_from_its_first_sample() {
    let file = CUT_CLICKS_MONO_22050;
    let cut = decoded_all(file);
    for seekable in [false, true] {
        let options = TrackOptions { looping: TrackLoop::Section { start: 2.0, end: 3.0 }, loop_lead: 0.5, ..options_without_resampling() };
        let size = seekable.then_some(file.len() as u64);
        let mut track = OggTrack::new(options, 22050, size, TrackStart::At(0.5), 0.0);
        let mut server = Server::new(file, 4096);
        let out = run(&mut track, &mut server, 0.0, 6.5);
        assert_eq!(out.len(), 1, "seekable {seekable}: one continuous generation");
        let (start, end) = (2 * 22050usize, 3 * 22050usize);
        let mut expected = cut[0][..end].to_vec();
        for _ in 0..4 {
            expected.extend_from_slice(&cut[0][start..end]);
        }
        let heard = &out[0].2[0];
        assert!(heard.len() > end + 2 * (end - start), "seekable {seekable}: at least two repeats: {}", heard.len());
        assert!(heard[..] == expected[..heard.len()], "seekable {seekable}: the loop is 00:02-00:03 of the file, without a seam");
    }
}

#[test]
fn a_hostile_granule_position_is_survived() {
    // 2^36 samples: filling that gap with silence would ask for 256 GB.
    for shift in [1i64 << 36, 1i64 << 60] {
        let file = repack(SINE_MONO_44100, 77, shift);
        let mut track = OggTrack::new(options_without_resampling(), 44100, None, TrackStart::At(0.0), 0.0);
        let mut server = Server::new(&file, 4096);
        let (largest, _) = largest_piece_and_events(&mut track, &mut server, 1.0);
        assert!(largest < 44100, "shift {shift}: largest piece {largest} frames");
    }
}

#[test]
fn a_loop_section_beyond_the_end_of_the_file_plays_the_file_once_and_ends() {
    for seekable in [false, true] {
        let mut options = options_without_resampling();
        options.looping = TrackLoop::Section { start: 5.0, end: 6.0 };
        let size = seekable.then_some(SINE_MONO_44100.len() as u64);
        let mut track = OggTrack::new(options, 44100, size, TrackStart::At(0.0), 0.0);
        let mut server = Server::new(SINE_MONO_44100, 1 << 20);
        let (_, events) = largest_piece_and_events(&mut track, &mut server, 20.0);
        let passes = events.iter().filter(|e| matches!(e, TrackEvent::LoopPassStarted { .. })).count();
        assert!(events.contains(&TrackEvent::Ended), "seekable {seekable}: {events:?}");
        assert!(passes <= 1, "seekable {seekable}: {passes} passes");
        assert!(server.streamed_from.len() <= 2, "seekable {seekable}: downloads {:?}", server.streamed_from);
    }
}

#[test]
fn a_loop_section_that_runs_past_the_end_ends_its_passes_at_the_end_of_the_file() {
    let mut options = options_without_resampling();
    options.looping = TrackLoop::Section { start: 1.0, end: 9.0 };
    let mut track = OggTrack::new(options, 44100, Some(SINE_MONO_44100.len() as u64), TrackStart::At(0.0), 0.0);
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    let (_, events) = largest_piece_and_events(&mut track, &mut server, 8.0);
    let passes = events.iter().filter(|e| matches!(e, TrackEvent::LoopPassStarted { .. })).count();
    // 2 s file, section 1 s .. its end: a pass a second after the first two seconds.
    assert!(passes >= 4, "{passes} passes: {events:?}");
    assert!(!events.contains(&TrackEvent::Ended));
}

#[test]
fn a_track_that_has_ended_asks_again_when_it_is_moved_back() {
    let mut track = OggTrack::new(options_without_resampling(), 44100, Some(SINE_MONO_44100.len() as u64), TrackStart::At(0.0), 0.0);
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    let (_, events) = largest_piece_and_events(&mut track, &mut server, 3.0);
    assert!(events.contains(&TrackEvent::Ended));
    track.seek(0.5, TrackStart::At(3.1), 3.0);
    assert!(track.pending_requests() > 0, "a replay asks for bytes again");
}

#[test]
fn a_track_that_has_ended_holds_only_what_a_replay_needs() {
    // What one Ogg/Vorbis track keeps (the default options: analysis on, its 2 MB ring included),
    // while it plays and once it has ended; then a replay plays the same samples again.
    use crate::test_memory::held_bytes;
    let reference = decoded_all(TONES_STEREO_48000);
    for seekable in [false, true] {
        let before = held_bytes();
        let size = seekable.then_some(TONES_STEREO_48000.len() as u64);
        let mut track = OggTrack::new(TrackOptions::default(), 48000, size, TrackStart::At(0.5), 0.0);
        let mut server = Server::new(TONES_STEREO_48000, 4096);
        let mut playing = 0;
        let mut time = 0.0;
        while time < 4.0 {
            server.serve_ogg(&mut track);
            drop(track.update(time, &mut || true).unwrap());
            if (time - 1.5).abs() < 0.01 {
                playing = held_bytes() - before;
            }
            time += 0.02;
        }
        assert_eq!(track.state(4.0), TrackState::Ended);
        track.take_events();
        let ended = held_bytes() - before;
        println!("seekable {seekable}: one track holds {playing} bytes while it plays, {ended} bytes once it has ended");
        assert!(playing > 1_000_000, "seekable {seekable}: the analysis ring and the decoded audio ahead ({playing})");
        assert!(ended < 16 * 1024, "seekable {seekable}: an ended track holds {ended} bytes");
        assert_eq!(track.comments(), headers_of_file(TONES_STEREO_48000).comments().to_vec(), "its comments are still known");
        // A replay after the end still plays the same samples.
        track.seek(1.0, TrackStart::At(5.0), 4.0);
        let out = run(&mut track, &mut server, 4.0, 7.0);
        let replay = out.iter().find(|(g, _, _)| *g == 1).expect("the replay");
        assert_eq!(replay.1, 5.0);
        assert!(replay.2[0][..] == reference[0][48000..48000 + replay.2[0].len()], "seekable {seekable}");
        assert_eq!(replay.2[0].len(), 96000);
    }
}


fn headers_of_file(bytes: &[u8]) -> Arc<VorbisHeaders> {
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(bytes);
    let _ = decoder.decode(0);
    decoder.headers().cloned().unwrap()
}

#[test]
fn samples_pushed_before_a_raw_track_starts_are_taken_over_several_updates() {
    // Four seconds pushed at once before the first update (a raw stream fills its buffer-ahead):
    // the first update takes a quarter of a second of them into the pipeline (resampling, hook,
    // analysis), not all four - no long frame - and every sample still plays, in order.
    let mut track = RawTrack::new(TrackOptions::default(), 48000, 44100, 1, TrackStart::At(0.2)).unwrap();
    for k in 0..40u32 {
        track.push(vec![(0..4410).map(|i| ((k * 4410 + i) as f32 * 0.01).sin()).collect()]).unwrap();
    }
    assert!(track.wants_seconds(0.0) < 0.01, "full: {}", track.wants_seconds(0.0));
    let mut pieces = track.update(0.0).unwrap();
    let fed = track.slot.pipeline.as_ref().map(|p| p.ledger().queued_ahead(0.0)).unwrap();
    assert!(fed <= FEED_PER_UPDATE + 0.11, "the first update took {fed} s into the pipeline");
    assert!(track.wants_seconds(0.0) < 0.01, "what waits still counts as queued");
    track.finish_input();
    let mut frames = 0;
    let mut next = None;
    let mut time = 1.0 / 60.0;
    while time < 5.0 {
        pieces.extend(track.update(time).unwrap());
        for piece in pieces.drain(..) {
            if let Some(next) = next {
                assert_eq!(piece.piece.samples.position, next);
            }
            next = Some(piece.piece.samples.end_position());
            frames += piece.piece.samples.frames();
        }
        time += 1.0 / 60.0;
    }
    assert!((frames as i64 - 4 * 48000).abs() <= 1, "every sample plays: {frames}");
    assert_eq!(track.state(5.0), TrackState::Ended);
}

#[test]
fn a_track_shifted_in_time_carries_on_joined_without_a_new_download() {
    // The timeline jumps 10 s ahead and the track is not to follow: its times move by 10 s, its
    // samples go on from where they were, and nothing is fetched again.
    let reference = decoded_all(CLICKS_MONO_22050);
    let mut track = OggTrack::new(options_without_resampling(), 22050, Some(CLICKS_MONO_22050.len() as u64), TrackStart::At(0.5), 0.0);
    let mut server = Server::new(CLICKS_MONO_22050, 8192);
    let mut heard: Vec<(f64, PcmPiece)> = Vec::new();
    let mut time = 0.0;
    while time < 2.0 {
        server.serve_ogg(&mut track);
        heard.extend(track.update(time, &mut || true).unwrap().into_iter().map(|p| (p.piece.time, p.piece.samples)));
        time += 0.02;
    }
    let streams = server.streamed_from.len();
    track.shift_time(10.0);
    time += 10.0;
    while time < 14.0 {
        server.serve_ogg(&mut track);
        heard.extend(track.update(time, &mut || true).unwrap().into_iter().map(|p| (p.piece.time, p.piece.samples)));
        time += 0.02;
    }
    assert_eq!(server.streamed_from.len(), streams, "no new download");
    assert_eq!(track.generation(), 0, "the same generation");
    let mut position = 0;
    for (k, (time, samples)) in heard.iter().enumerate() {
        assert_eq!(samples.position, position, "piece {k} joins");
        let expected = 0.5 + position as f64 / 22050.0 + if *time > 5.0 { 10.0 } else { 0.0 };
        assert!((time - expected).abs() < 1e-9, "piece {k} at {time}, expected {expected}");
        assert!(samples.channels[0][..] == reference[0][position as usize..position as usize + samples.frames()]);
        position = samples.end_position();
    }
    assert!(heard.iter().any(|(t, _)| *t > 10.0), "it went on after the shift");
}

#[test]
fn under_the_waiting_policy_a_track_whose_bytes_are_late_stops_the_timeline_before_its_start() {
    // The headers have come, the audio not yet: close to its start time the timeline is asked to
    // wait (not only once the start has passed), so the track begins on time with nothing skipped.
    let options = TrackOptions { underrun: UnderrunPolicy::WaitForTrack, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 44100, None, TrackStart::At(1.0), 0.0);
    let TrackRequest::StreamFrom { id, .. } = track.take_requests()[0] else { panic!() };
    let file = SINE_MONO_44100;
    let headers_end = headers_of_file(file).audio_start() as usize;
    assert!(track.push_bytes(id, &file[..headers_end]));
    track.update(0.5, &mut || true).unwrap();
    assert!(!track.wants_timeline_to_wait(0.5), "half a second before its start nothing waits yet");
    track.update(0.95, &mut || true).unwrap();
    assert!(track.wants_timeline_to_wait(0.95), "close to its start with nothing queued, the timeline waits");
    assert_eq!(track.take_events().iter().filter(|e| **e == TrackEvent::TimelineMustWait).count(), 1);
    // The rest arrives while the timeline stands at 0.95.
    assert!(track.push_bytes(id, &file[headers_end..]));
    track.end_of_bytes(id);
    let mut pieces = Vec::new();
    for _ in 0..5 {
        pieces.extend(track.update(0.95, &mut || true).unwrap());
    }
    assert!(!track.wants_timeline_to_wait(0.95));
    assert!(track.take_events().contains(&TrackEvent::TimelineMayResume));
    assert_eq!(pieces[0].piece.time, 1.0, "it begins on time");
    assert_eq!(pieces[0].piece.samples.position, 0, "nothing was skipped");
}

/// The time (timeline seconds) of the first sample of `pieces` (in order) at or after `from`
/// whose value is 0 in channel 0, given each piece's time and the output rate.
fn first_silent_sample(pieces: &[(f64, Vec<f32>)], from: f64, rate: f64) -> Option<f64> {
    pieces.iter().find_map(|(time, samples)| samples.iter().enumerate().map(|(i, v)| (time + i as f64 / rate, *v)).find(|(t, v)| *t >= from && *v == 0.0).map(|(t, _)| t))
}

/// F8: a hook's change is heard the schedule-ahead time after it is made, however much is held
/// decoded ahead (4 s by default): the hook runs as the samples are processed, not as they are
/// decoded.
#[test]
fn a_hook_change_is_heard_within_the_schedule_ahead_time() {
    use std::cell::Cell;
    use std::rc::Rc;
    let mut track = OggTrack::new(options_without_resampling(), 22050, None, TrackStart::At(0.0), 0.0);
    let gain = Rc::new(Cell::new(1.0f32));
    let hook_gain = gain.clone();
    track.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for channel in channels.iter_mut() {
            for v in channel.iter_mut() {
                *v *= hook_gain.get();
            }
        }
    })));
    let mut server = Server::new(CLICKS_MONO_22050, 1 << 20);
    let mut heard: Vec<(f64, Vec<f32>)> = Vec::new();
    let mut time = 0.0;
    let changed_at = 2.0;
    let rate = 22050.0;
    while time < 4.0 {
        if time >= changed_at {
            gain.set(0.0);
        }
        server.serve_ogg(&mut track);
        for piece in track.update(time, &mut || true).unwrap() {
            heard.push((piece.piece.time, piece.piece.samples.channels[0].clone()));
        }
        if time > 1.0 {
            assert!(track.queued_ahead(time) > 3.0, "held ahead as before: {}", track.queued_ahead(time));
            assert!(track.processed_ahead(time) < 0.4, "processed only shortly ahead: {}", track.processed_ahead(time));
        }
        time += 1.0 / 60.0;
    }
    let silent_from = first_silent_sample(&heard, changed_at - 0.5, rate).expect("the change is heard");
    let lag = silent_from - changed_at;
    println!("hook change at {changed_at} s heard from {silent_from:.3} s: {:.0} ms later (schedule-ahead {:.0} ms)", lag * 1000.0, crate::schedule::DEFAULT_SCHEDULE_AHEAD * 1000.0);
    assert!(lag > 0.0 && lag <= crate::schedule::DEFAULT_SCHEDULE_AHEAD + 0.12, "{lag}");
    // The long value is still there: processed as far ahead as held, the change waits for it.
    let mut options = options_without_resampling();
    options.schedule_ahead = options.buffer_ahead;
    let mut track = OggTrack::new(options, 22050, None, TrackStart::At(0.0), 0.0);
    let gain = Rc::new(Cell::new(1.0f32));
    let hook_gain = gain.clone();
    track.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for v in channels[0].iter_mut() {
            *v *= hook_gain.get();
        }
    })));
    let mut server = Server::new(CLICKS_MONO_22050, 1 << 20);
    let mut heard: Vec<(f64, Vec<f32>)> = Vec::new();
    let mut time = 0.0;
    while time < 7.0 {
        if time >= changed_at {
            gain.set(0.0);
        }
        server.serve_ogg(&mut track);
        for piece in track.update(time, &mut || true).unwrap() {
            heard.push((piece.piece.time, piece.piece.samples.channels[0].clone()));
        }
        time += 1.0 / 60.0;
    }
    let silent_from = first_silent_sample(&heard, changed_at - 0.5, rate).expect("the change is heard");
    assert!(silent_from - changed_at > 3.5, "the long schedule-ahead time: {}", silent_from - changed_at);
}

/// F8: a raw track PULLS its samples from the application's source only the schedule-ahead time
/// before they are heard: a change of what the source makes is heard about that soon; positions
/// run on without a gap; a source that runs out ends the track after what it gave.
#[test]
fn a_pulled_raw_track_asks_for_its_samples_just_in_time() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    let mut track = RawTrack::new(TrackOptions::default(), 48000, 48000, 1, TrackStart::At(0.5)).unwrap();
    let level = Rc::new(Cell::new(0.5f32));
    let asked: Rc<RefCell<Vec<(u64, usize)>>> = Rc::new(RefCell::new(Vec::new()));
    let (source_level, source_asked) = (level.clone(), asked.clone());
    let total = 48000 * 5;
    track.set_source(Some(Box::new(move |position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        let frames = channels[0].len().min(total - position as usize);
        source_asked.borrow_mut().push((position, frames));
        for v in channels[0][..frames].iter_mut() {
            *v = source_level.get();
        }
        frames
    })));
    assert_eq!(track.wants_seconds(0.0), 0.0, "a pulled track asks nobody to push");
    assert_eq!(track.wants_until(0.0), None);
    let mut heard: Vec<(f64, Vec<f32>)> = Vec::new();
    let mut time = 0.0;
    let changed_at = 2.0;
    let mut ended = false;
    while time < 6.5 {
        if time >= changed_at {
            level.set(0.0);
        }
        for piece in track.update(time).unwrap() {
            heard.push((piece.piece.time, piece.piece.samples.channels[0].clone()));
        }
        if time > 0.6 && time < 5.0 {
            let ahead = track.queued_ahead(time);
            assert!(ahead < 0.45, "pulled only shortly ahead: {ahead} at {time}");
        }
        ended |= track.take_events().contains(&TrackEvent::Ended);
        time += 1.0 / 60.0;
    }
    assert_eq!(heard[0].0, 0.5, "starts at its time");
    let positions = asked.borrow();
    assert_eq!(positions[0].0, 0);
    for pair in positions.windows(2) {
        assert_eq!(pair[1].0, pair[0].0 + pair[0].1 as u64, "asked for in order, without a gap");
    }
    let silent_from = first_silent_sample(&heard, 1.0, 48000.0).unwrap();
    let lag = silent_from - changed_at;
    println!("pulled source changed at {changed_at} s heard from {silent_from:.3} s: {:.0} ms later", lag * 1000.0);
    assert!(lag > 0.0 && lag <= crate::schedule::DEFAULT_SCHEDULE_AHEAD + 0.07, "{lag}");
    let heard_frames: usize = heard.iter().map(|(_, s)| s.len()).sum();
    assert_eq!(heard_frames, total, "everything the source gave, once");
    assert!(ended && track.input_finished());
}

/// A pushed raw track says how far ahead it wants samples, and how far it has them.
#[test]
fn a_pushed_raw_track_says_how_far_ahead_to_push() {
    let options = TrackOptions { buffer_ahead: 0.5, ..TrackOptions::default() };
    let mut track = RawTrack::new(options, 48000, 48000, 1, TrackStart::At(1.0)).unwrap();
    assert_eq!(track.wants_until(0.0), Some(0.5));
    track.push(vec![vec![0.1; 12000]]).unwrap();
    assert!((track.queued_ahead(1.0) - 0.25).abs() < 1e-9);
    assert!((track.pushed_until(1.0) - 1.25).abs() < 1e-9);
    assert!((track.wants_seconds(1.0) - 0.25).abs() < 1e-9);
    track.finish_input();
    assert_eq!(track.wants_until(1.0), None);
    assert_eq!(track.wants_seconds(1.0), 0.0);
}

/// F2: a stream that would hold the timeline gives up waiting when told to (the engine's limit):
/// the timeline may resume, and from then on the stream runs on through its underruns.
#[test]
fn a_waiting_track_can_give_up_waiting_for_good() {
    let options = TrackOptions { underrun: UnderrunPolicy::WaitForTrack, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 22050, Some(CLICKS_MONO_22050.len() as u64), TrackStart::At(0.0), 0.0);
    let mut server = Server::new(CLICKS_MONO_22050, 256);
    // Served too slowly: the track asks the timeline to wait (the timeline then stands still).
    let mut time = 0.0;
    while !track.wants_timeline_to_wait(time) && time < 10.0 {
        server.serve_ogg(&mut track);
        let _ = track.update(time, &mut || true);
        time += 0.02;
    }
    assert!(track.wants_timeline_to_wait(time));
    assert!(track.take_events().contains(&TrackEvent::TimelineMustWait));
    track.give_up_waiting(time);
    assert!(!track.wants_timeline_to_wait(time));
    assert!(track.take_events().contains(&TrackEvent::TimelineMayResume));
    // The timeline runs on; the slow stream starves and rejoins instead of stopping it again.
    let mut underruns = 0;
    for _ in 0..200 {
        server.serve_ogg(&mut track);
        let _ = track.update(time, &mut || true);
        assert!(!track.wants_timeline_to_wait(time));
        underruns += track.take_events().iter().filter(|e| matches!(e, TrackEvent::Underrun { .. })).count();
        time += 0.02;
    }
    assert!(underruns > 0);
}


/// A track read in spans, its planning answered, with its first span asked for: (track, span id,
/// span start, span length).
fn first_span(reads: SequentialReads) -> (OggTrack, RequestId, u64, u64) {
    let file = MIX_STEREO_44100;
    let size = file.len() as u64;
    let mut track = OggTrack::with_reads(options_without_resampling(), 44100, Some(size), TrackStart::At(1.0), 0.0, reads);
    loop {
        for request in track.take_requests() {
            match request {
                TrackRequest::FetchRange { id, range: ByteRange::Span { start, length } } if track.span_pass(id).is_some() => return (track, id, start, length),
                TrackRequest::FetchRange { id, range } => {
                    let (start, end) = match range {
                        ByteRange::From { start } => (start, size),
                        ByteRange::Span { start, length } => (start, (start + length).min(size)),
                        ByteRange::Last { length } => (size.saturating_sub(length), size),
                    };
                    track.provide_range(id, start, &file[start as usize..end as usize], size, Some("\"v1\""));
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn a_span_answered_from_another_byte_or_with_nothing_fails_the_track_plainly() {
    let size = MIX_STEREO_44100.len() as u64;
    let (mut track, id, start, _) = first_span(SequentialReads::default());
    track.provide_range(id, start + 1, &MIX_STEREO_44100[start as usize + 1..start as usize + 100], size, Some("\"v1\""));
    assert_eq!(track.state(0.0), TrackState::Failed);
    let failed = track.take_events().into_iter().find_map(|e| match e {
        TrackEvent::Failed(error) => Some(error.to_string()),
        _ => None,
    });
    assert!(failed.as_deref().is_some_and(|m| m.contains(&format!("bytes from {start} was answered from {}", start + 1))), "{failed:?}");
    let (mut track, id, start, _) = first_span(SequentialReads::default());
    track.provide_range(id, start, &[], size, Some("\"v1\""));
    assert_eq!(track.state(0.0), TrackState::Failed, "an empty answer before the end");
    let (mut track, id, _, _) = first_span(SequentialReads::default());
    track.range_failed(id, "the server said no");
    assert_eq!(track.state(0.0), TrackState::Failed, "a span that could not be read");
}

#[test]
fn a_span_answered_with_another_etag_plans_again_before_anything_is_decoded() {
    let size = MIX_STEREO_44100.len() as u64;
    let (mut track, id, start, length) = first_span(SequentialReads::default());
    track.provide_range(id, start, &MIX_STEREO_44100[start as usize..(start + length) as usize], size, Some("\"v2\""));
    let requests = track.take_requests();
    assert!(matches!(requests.first(), Some(TrackRequest::FetchRange { range: ByteRange::Span { start: 0, .. }, .. })), "planned again from the start of the file: {requests:?}");
    assert_ne!(track.state(0.0), TrackState::Failed);
}

#[test]
fn bytes_past_the_end_are_ignored_and_the_last_span_ends_the_bytes() {
    let file = MIX_STEREO_44100;
    let size = file.len() as u64;
    // An answer that brings more than was asked for, past the file's end (a server that ignores
    // the length and adds bytes): only the file's bytes count, and they are all in.
    let (mut track, id, start, _) = first_span(SequentialReads::Spans { span: size, budget: size });
    let mut answer = file[start as usize..].to_vec();
    answer.extend_from_slice(&[0u8; 5000]);
    track.provide_range(id, start, &answer, size, Some("\"v1\""));
    let source = track.sources.values().next().expect("the pass");
    assert!(source.bytes_ended, "the last byte arrived: the bytes have ended");
    assert_eq!(source.outstanding(), None);
    assert!(track.take_requests().is_empty(), "nothing more is asked for");
}

#[test]
fn the_way_of_reading_can_change_for_what_is_read_next() {
    let size = CLICKS_MONO_22050.len() as u64;
    let mut track = OggTrack::with_reads(options_without_resampling(), 22050, Some(size), TrackStart::WhenReady, 10.0, SequentialReads::OpenEnded);
    assert_eq!(track.sequential_reads(), SequentialReads::OpenEnded);
    let mut server = Server::new(CLICKS_MONO_22050, 4096);
    run(&mut track, &mut server, 0.0, 0.5);
    assert_eq!((server.streamed_from.len(), server.span_reads.len()), (1, 0));
    // Spans from the next seek on (a span smaller than allowed is raised to the least).
    track.set_sequential_reads(SequentialReads::Spans { span: 10, budget: 0 });
    assert_eq!(track.sequential_reads(), SequentialReads::Spans { span: SMALLEST_READ_SPAN, budget: 1 });
    track.seek(40.0, TrackStart::WhenReady, 0.5);
    run(&mut track, &mut server, 0.5, 1.5);
    assert_eq!(server.streamed_from.len(), 1, "no new open-ended download");
    assert!(!server.span_reads.is_empty() && server.span_reads.iter().all(|(_, _, length)| *length <= SMALLEST_READ_SPAN));
}

#[test]
fn a_file_that_cannot_seek_is_read_open_ended_whatever_the_setting() {
    let mut track = OggTrack::with_reads(options_without_resampling(), 22050, None, TrackStart::At(0.0), 0.0, SequentialReads::default());
    assert!(matches!(track.take_requests()[..], [TrackRequest::StreamFrom { offset: 0, .. }]));
}

#[test]
fn the_last_span_is_cut_at_the_files_end() {
    let size = SINE_MONO_44100.len() as u64;
    let options = options_without_resampling();
    let mut track = OggTrack::with_reads(options, 44100, Some(size), TrackStart::At(1.0), 0.0, SequentialReads::Spans { span: 1 << 20, budget: 1 << 20 });
    let mut server = Server::new(SINE_MONO_44100, 1 << 20);
    run(&mut track, &mut server, 0.0, 0.5);
    let (_, start, length) = *server.span_reads.last().expect("a span");
    assert_eq!(start + length, size, "{:?}", server.span_reads);
}

#[test]
fn spans_begin_small_and_double_up_to_their_size_at_every_start() {
    let reads = SequentialReads::Spans { span: 100_000, budget: 1 << 20 };
    let (asked, _) = spans_to_the_end(MIX_STEREO_44100, 44100, reads, TrackLoop::Off, 3.0);
    let lengths: Vec<u64> = asked.iter().map(|(_, length)| *length).take(5).collect();
    assert_eq!(lengths, vec![FIRST_READ_SPAN, 2 * FIRST_READ_SPAN, 4 * FIRST_READ_SPAN, 100_000, 100_000]);
}

/// A stream PAUSED as the browser layer pauses one (`OggStream::pause` / `resume`): played to
/// timeline time `pause_at`, then what it had handed over is cut there - the part heard from
/// `pause_at` on kept (`ScheduledPiece::heard_from`) -, nothing is updated, served or asked for
/// for `length` seconds, then the track and what was kept move by that length
/// (`OggTrack::shift_time`, `ScheduledPiece::moved_by`) and it plays on to `until`. Gives every
/// sample heard, in order (one vector per channel), and the time the kept part is heard from.
fn paused_and_resumed(track: &mut OggTrack, server: &mut Server, pause_at: f64, length: f64, until: f64) -> (Vec<Vec<f32>>, f64) {
    let mut heard: Vec<Vec<f32>> = Vec::new();
    let mut handed: Vec<TrackPiece> = Vec::new();
    let mut time = 0.0;
    while time < pause_at {
        server.serve_ogg(track);
        handed.extend(track.update(time, &mut || true).unwrap());
        time += 0.02;
    }
    // The pause: what was heard before it, and what is kept.
    let mut kept: Vec<TrackPiece> = Vec::new();
    for piece in &handed {
        let rate = piece.piece.samples.sample_rate as f64;
        let before = (((pause_at - piece.piece.time) * rate).round().max(0.0) as usize).min(piece.piece.samples.frames());
        if heard.is_empty() {
            heard = vec![Vec::new(); piece.piece.samples.channel_count()];
        }
        for (all, channel) in heard.iter_mut().zip(&piece.piece.samples.channels) {
            all.extend_from_slice(&channel[..before]);
        }
        if let Some(rest) = piece.piece.heard_from(pause_at) {
            kept.push(TrackPiece { generation: piece.generation, piece: rest });
        }
    }
    // Paused: nothing updated, served or asked for.
    let resume_at = pause_at + length;
    track.shift_time(length);
    let kept: Vec<TrackPiece> = kept.into_iter().map(|p| TrackPiece { generation: p.generation, piece: p.piece.moved_by(length) }).collect();
    let resumed_from = kept.first().map_or(f64::NAN, |p| p.piece.time);
    let mut next_time: Option<f64> = None;
    for piece in &kept {
        if let Some(expected) = next_time {
            assert!((piece.piece.time - expected).abs() < 1e-9, "the kept pieces follow on");
        }
        next_time = Some(piece.piece.time + piece.piece.samples.duration_seconds());
        for (all, channel) in heard.iter_mut().zip(&piece.piece.samples.channels) {
            all.extend_from_slice(channel);
        }
    }
    let mut time = resume_at;
    while time < until {
        server.serve_ogg(track);
        for piece in track.update(time, &mut || true).unwrap() {
            if let Some(expected) = next_time {
                assert!((piece.piece.time - expected).abs() < 1e-6, "after the resume the pieces follow on from the kept ones: {} against {expected}", piece.piece.time);
            }
            next_time = Some(piece.piece.time + piece.piece.samples.duration_seconds());
            for (all, channel) in heard.iter_mut().zip(&piece.piece.samples.channels) {
                all.extend_from_slice(&channel[..]);
            }
        }
        time += 0.02;
    }
    (heard, resumed_from)
}

#[test]
fn a_paused_stream_goes_on_from_the_exact_sample_without_asking_again() {
    let reference = decoded_all(CLICKS_MONO_22050);
    let size = CLICKS_MONO_22050.len() as u64;
    for reads in BOTH_READS {
        let mut track = OggTrack::with_reads(options_without_resampling(), 22050, Some(size), TrackStart::At(0.5), 0.0, reads);
        let mut server = Server::new(CLICKS_MONO_22050, 8192);
        let (heard, resumed_from) = paused_and_resumed(&mut track, &mut server, 3.217, 1.5, 9.0);
        assert!((resumed_from - 4.717).abs() < 1.0 / 22050.0, "{reads:?}: the sample paused at is heard at the resume: {resumed_from}");
        assert!(heard[0].len() > 7 * 22050, "{reads:?}: {}", heard[0].len());
        assert!(heard[0][..] == reference[0][..heard[0].len()], "{reads:?}: every sample once, in order, across the pause");
        let starts = server.read_from();
        assert_eq!(starts.len(), 1, "{reads:?}: read on from where it was, nothing planned or downloaded again: {starts:?}");
        assert_eq!(server.cancelled.len(), 0, "{reads:?}: nothing cancelled");
    }
}

#[test]
fn a_loop_paused_just_before_its_wrap_is_still_gapless() {
    let reference = decoded_all(TONES_STEREO_48000);
    let size = TONES_STEREO_48000.len() as u64;
    let options = TrackOptions { looping: TrackLoop::Section { start: 1.0, end: 2.5 }, loop_lead: 1.0, ..options_without_resampling() };
    let mut track = OggTrack::new(options, 48000, Some(size), TrackStart::At(0.5), 0.0);
    let mut server = Server::new(TONES_STEREO_48000, 2048);
    // Track time 2.49 s: 10 ms before the section's end.
    let (heard, _) = paused_and_resumed(&mut track, &mut server, 2.99, 0.8, 7.5);
    let (start, end) = (48000usize, 120000usize);
    let mut expected: Vec<Vec<f32>> = reference.iter().map(|c| c[..end].to_vec()).collect();
    for _ in 0..4 {
        for (e, c) in expected.iter_mut().zip(&reference) {
            e.extend_from_slice(&c[start..end]);
        }
    }
    assert!(heard[0].len() > end + 2 * (end - start), "{}", heard[0].len());
    for (h, e) in heard.iter().zip(&expected) {
        assert!(h[..] == e[..h.len()], "the repeats join without a seam across the pause");
    }
}
