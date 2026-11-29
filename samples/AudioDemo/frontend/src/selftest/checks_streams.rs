//! Checks of streamed tracks: joins between scheduled pieces (with and without resampling), the exact sample after a
//! seek and what a seek costs in requests, whole-track and section loops across the wrap, a file served without
//! seeking, a file that changes between reads, both underrun policies against a slow server, a replay after the end,
//! a stream read in bounded parts (never far ahead of what plays, nothing asked for while paused), decoding speed in
//! WebAssembly, and a long stream (drift against the timeline, what is held).

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::{AudioStatus, StreamOptions};
use codebrix_audio::schedule::UnderrunPolicy;
use codebrix_audio::track::{SequentialReads, TrackEvent, TrackLoop, TrackStart, TrackState, DEFAULT_READ_SPAN};
use codebrix_audio::vorbis::{DecoderState, VorbisStreamDecoder};

use super::capture::{join, sine_residual_parts, worst_residual_at, Block};
use super::checks_timeline::click_offsets;
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::TrackSource;
use crate::generated::api::{requests, tracks};
use crate::web;

/// The backend's request log length now.
pub async fn requests_now() -> i32 {
    requests::requests(0).await.map(|r| r.len() as i32).unwrap_or(0)
}

/// The requests for tracks since number `since`: (ranged reads with an end, downloads to the end).
async fn requests_since(since: i32) -> (usize, usize, Vec<String>) {
    let seen = requests::requests(since).await.unwrap_or_default();
    let ranged = seen.iter().filter(|r| r.range.contains('-') && !r.range.ends_with('-')).count();
    let downloads = seen.iter().filter(|r| r.range.is_empty() || r.range.ends_with('-')).count();
    (ranged, downloads, seen.iter().map(|r| if r.range.is_empty() { "whole".to_string() } else { r.range.clone() }).collect())
}

/// The whole file decoded by the crate's decoder in the page (the reference samples), first channel.
async fn decode_all(file: &str) -> Result<(Vec<f32>, u32, f64), String> {
    let bytes = tracks::track_bytes(file).await.map_err(|e| e.message())?;
    let started = web::now_ms();
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&bytes);
    decoder.end_of_bytes();
    let mut samples = Vec::new();
    let mut rate = 0;
    loop {
        let decoded = decoder.decode(8192).map_err(|e| e.to_string())?;
        if let Some(piece) = decoded.piece {
            rate = piece.sample_rate;
            samples.extend_from_slice(&piece.channels[0]);
        }
        if decoded.state == DecoderState::Finished {
            break;
        }
    }
    Ok((samples, rate, web::now_ms() - started))
}

/// A steady tone streamed and recorded: no seam at any join between the scheduled pieces (and no drop in level).
pub async fn joins(ctx: &Ctx, file: &str, frequency: f64) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable(file.to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(600.0).await;
    let blocks = rec.record(6.0).await;
    let run = join(&blocks);
    let (buffers, _) = stream.scheduled_buffers();
    stream.close();
    let samples = &run.left[..];
    // Judged block by block (see capture::sine_residual_parts), and over the joined recording for the report.
    let (largest, median, peak, parts) = sine_residual_parts(&blocks, frequency, ctx.rate);
    let worst = worst_residual_at(samples, frequency, ctx.rate);
    // The level, one period at a time: a gap would show as a period far below the others.
    let period = (ctx.rate / frequency).ceil() as usize;
    let lowest = samples.chunks(period).filter(|c| c.len() == period).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(f32::MAX, f32::min);
    let source_rate = if file.contains("44k") { 44_100 } else { 48_000 };
    verdict(
        largest < 0.005 && (lowest as f64) > peak * 0.95,
        format!(
            "{file} ({source_rate} Hz source, context {} Hz{}): {:.1} s recorded ({parts} blocks; joined without a hole: {}), pieces of 0.1 s scheduled back to back; sine residual largest within a block {largest:.5} (median {median:.6}; a one-sample seam would be about {:.3}; in the joined recording the worst at sample {worst}); peak {peak:.4}, lowest period peak {lowest:.4}; {buffers} buffers held at the end",
            ctx.rate,
            if source_rate as f64 != ctx.rate { ", resampled by the crate" } else { ", no resampling" },
            samples.len() as f64 / ctx.rate,
            run.contiguous,
            peak * std::f64::consts::TAU * frequency / ctx.rate
        ),
    )
}

/// The hook's first calls: (track position, rate, the first samples).
type HookLog = Rc<RefCell<Vec<(u64, u32, Vec<f32>)>>>;

fn logging_hook(log: &HookLog) -> Box<dyn codebrix_audio::raw::SampleProcessor> {
    let log = log.clone();
    Box::new(move |position: u64, rate: u32, channels: &mut [Vec<f32>]| {
        let mut l = log.borrow_mut();
        if l.len() < 4000 {
            l.push((position, rate, channels[0].iter().take(2048).copied().collect()));
        }
        // The platform's clock provider while the engine is busy (inside its update): the last value, no panic.
        let _ = codebrix_webplatform::timeline::clock_provider().map(|c| c.now());
    })
}

/// Compares what the hook was handed from track position `target` on with the reference decode.
fn compare_from(log: &HookLog, from_entry: usize, target: u64, reference: &[f32]) -> Result<String, String> {
    let l = log.borrow();
    // The first piece handed over near the target (pieces of the old position decoded ahead may still come before it).
    let first = l.iter().skip(from_entry).find(|(p, _, _)| p.abs_diff(target) < 48_000).ok_or_else(|| format!("no samples near {target} reached the hook"))?;
    if first.0 != target {
        return Err(format!("the first sample after the seek is at position {}, not {target}", first.0));
    }
    let expected = &reference[target as usize..(target as usize + first.2.len()).min(reference.len())];
    let difference = first.2.iter().zip(expected).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    if difference != 0.0 {
        return Err(format!("the samples after the seek differ from the whole-file decode by up to {difference}"));
    }
    Ok(format!("first sample at position {target} exactly, its first {} samples identical to the whole-file decode", first.2.len()))
}

/// A file cut out of a live stream (clicks-cut-48k.ogg: 20 s of clicks-48k.ogg from 01:00 on, its granule positions
/// beginning at 01:00): played as a track of its own - its length is its own 20 s, a start at 00:05 of it lands on its
/// sample 240000 exactly, and those samples are the original file's from 01:05 on, sample for sample.
pub async fn cut_file(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (cut, rate, _) = decode_all("clicks-cut-48k.ogg").await?;
    let (original, _, _) = decode_all("clicks-48k.ogg").await?;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let stream = open(engine, "cut", TrackSource::Seekable("clicks-cut-48k.ogg".to_string()), StreamOptions { start_at: 5.0, ..StreamOptions::default() })?;
    stream.set_processor(Some(logging_hook(&log)));
    let events = wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let duration = stream.duration();
    let position = stream.position();
    let landed = compare_from(&log, 0, 5 * rate as u64, &cut);
    let origin = 60 * rate as usize;
    let same_as_original = cut.len() == 20 * rate as usize && original.len() >= origin + cut.len() && cut[..] == original[origin..origin + cut.len()];
    stream.close();
    let length_event = events.iter().find_map(|e| match e {
        TrackEvent::LengthKnown(seconds) => Some(*seconds),
        _ => None,
    });
    verdict(
        duration == Some(20.0) && landed.is_ok() && same_as_original && position.is_some_and(|p| (5.0..6.5).contains(&p)),
        format!(
            "decoded in the page: {} samples = {:.3} s from position 0, identical to the original's samples from 01:00 on: {same_as_original}; streamed: length {duration:?} s (event {length_event:?}), a start at 00:05: {landed:?}; its position while playing {position:?}",
            cut.len(),
            cut.len() as f64 / rate as f64,
        ),
    )
}

/// A seek lands on the exact sample (compared with the whole file decoded in the page), with few ranged reads; and a
/// second seek of the playing stream.
pub async fn seek_exact(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (reference, rate, _) = decode_all("clicks-48k.ogg").await?;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let since = requests_now().await;
    let asked = web::now_ms();
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start_at: 70.0, ..StreamOptions::default() })?;
    stream.set_processor(Some(logging_hook(&log)));
    wait_playing(&stream, 5.0).await?;
    let to_sound = web::now_ms() - asked;
    let (ranged, downloads, list) = requests_since(since).await;
    let first = compare_from(&log, 0, 70 * rate as u64, &reference);
    // A second seek, of the playing stream.
    let entries = log.borrow().len();
    let since = requests_now().await;
    let asked = web::now_ms();
    stream.seek(100.0);
    let landed = wait_for(5.0, || stream.position().is_some_and(|p| (p - 100.0).abs() < 0.5) && stream.state() == TrackState::Playing).await;
    let to_sound_2 = web::now_ms() - asked;
    web::sleep_ms(300.0).await;
    let (ranged_2, downloads_2, list_2) = requests_since(since).await;
    let second = compare_from(&log, entries, 100 * rate as u64, &reference);
    stream.close();
    match (first, second) {
        (Ok(a), Ok(b)) if landed => Ok(format!("start at 01:10: {a}; {ranged} ranged reads and {downloads} download ({list:?}), heard after {to_sound:.0} ms; seek to 01:40 while playing: {b}; {ranged_2} ranged reads and {downloads_2} download ({list_2:?}), heard after {to_sound_2:.0} ms")),
        (a, b) => Err(format!("start at 01:10: {a:?}; seek to 01:40 (landed {landed}): {b:?}; requests {list:?} / {list_2:?}")),
    }
}

/// A loop of a steady tone recorded across its wraps: residual and level, the passes, the requests.
async fn loop_check(ctx: &Ctx, looping: TrackLoop, seconds: f64) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let since = requests_now().await;
    let mut options = StreamOptions::default();
    options.track.looping = looping;
    let stream = open(engine, "loop", TrackSource::Seekable("loop500-48k.ogg".to_string()), options)?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let blocks = rec.record(seconds).await;
    let run = join(&blocks);
    let events = stream.take_events();
    let passes = events.iter().filter(|e| matches!(e, TrackEvent::LoopPassStarted { .. })).count();
    stream.close();
    let (ranged, downloads, list) = requests_since(since).await;
    let (largest, median, peak, parts) = sine_residual_parts(&blocks, 500.0, ctx.rate);
    let worst = worst_residual_at(&run.left, 500.0, ctx.rate);
    let period = (ctx.rate / 500.0).floor() as usize;
    let lowest = run.left.chunks(period).filter(|c| c.len() == period).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(f32::MAX, f32::min);
    verdict(
        passes >= 2 && largest < 0.005 && (lowest as f64) > peak * 0.95,
        format!("{looping:?} of a 4 s 500 Hz tone, {seconds} s recorded ({parts} blocks): {passes} loop passes, sine residual largest within a block {largest:.5} (median {median:.6}; in the joined recording the worst at sample {worst}) - no seam at the wraps -, lowest period peak {lowest:.4} of {peak:.4}; requests: {ranged} ranged reads, {downloads} downloads ({list:?}); nothing of the file is kept between passes"),
    )
}

/// The whole track loops without a seam.
pub async fn whole_loop(ctx: &Ctx) -> Outcome {
    loop_check(ctx, TrackLoop::WholeTrack, 10.0).await
}

/// An intro and a loop section: the section repeats without a seam.
pub async fn section_loop(ctx: &Ctx) -> Outcome {
    loop_check(ctx, TrackLoop::Section { start: 1.0, end: 3.0 }, 8.0).await
}

/// A file served without CanSeek: streamed from its start; a seek streams it again and decodes up to the sample; a
/// ranged read of it fails clearly.
pub async fn plain(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let since = requests_now().await;
    let stream = open(engine, "plain", TrackSource::Plain("music.ogg".to_string()), StreamOptions::default())?;
    stream.set_processor(Some(logging_hook(&log)));
    wait_playing(&stream, 5.0).await?;
    let duration_at_start = stream.duration();
    let entries = log.borrow().len();
    stream.seek(20.0);
    let landed = wait_for(8.0, || stream.position().is_some_and(|p| (p - 20.0).abs() < 0.5) && stream.state() == TrackState::Playing).await;
    web::sleep_ms(300.0).await;
    let first_after = log.borrow().iter().skip(entries).find(|(p, _, _)| *p >= 20 * 44_100 - 44_100).map(|(p, _, _)| *p);
    let (ranged, downloads, list) = requests_since(since).await;
    stream.close();
    // The same plain action asked for a part: the server answers the whole file, which the client refuses.
    let seekable_on_plain = engine.open_stream("refused", codebrix_audio::browser::StreamFile::Seekable { size: None }, StreamOptions::default()).map_err(|e| e.to_string())?;
    crate::demo::serve(seekable_on_plain.clone(), TrackSource::Plain("music.ogg".to_string()));
    let mut failure = None;
    wait_for(5.0, || {
        for event in seekable_on_plain.take_events() {
            if let TrackEvent::Failed(error) = event {
                failure = Some(error.to_string());
            }
        }
        failure.is_some()
    })
    .await;
    seekable_on_plain.close();
    verdict(
        landed && first_after == Some(20 * 44_100) && failure.as_deref().is_some_and(|f| f.contains("cannot send part")) && ranged == 0,
        format!("plain [WireFile]: plays from its start (length known at the start: {duration_at_start:?}); a seek to 00:20 streamed it again from its start ({downloads} downloads, {ranged} ranged reads: {list:?}) and the hook's first sample after it is at {first_after:?} (exactly 00:20 = {}); opened as seekable instead: {failure:?}", 20 * 44_100),
    )
}

/// A file whose entity tag changes between reads (the server's file replaced): the track fails with a clear message
/// instead of decoding a mixture.
pub async fn changing(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "changing", TrackSource::Changing("music.ogg".to_string()), StreamOptions { start_at: 30.0, ..StreamOptions::default() })?;
    let mut failure = None;
    let mut events = Vec::new();
    wait_for(8.0, || {
        for event in stream.take_events() {
            if let TrackEvent::Failed(error) = &event {
                failure = Some(error.to_string());
            }
            events.push(event);
        }
        failure.is_some()
    })
    .await;
    stream.close();
    verdict(failure.as_deref().is_some_and(|f| f.contains("changed")), format!("a seekable file with a new ETag in every answer: {failure:?} (events {events:?})"))
}

/// A slow server (downloads at 1000 bytes a second, the track needs about 1850): under the default policy the
/// timeline runs on, the track goes silent and rejoins in position.
pub async fn underrun_run_on(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), StreamOptions::default())?;
    let mut events = Vec::new();
    let mut statuses = Vec::new();
    let started = web::now_ms();
    let n0 = engine.now();
    wait_for(30.0, || {
        events.extend(stream.take_events());
        statuses.push(engine.status());
        events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })) && events.iter().any(|e| matches!(e, TrackEvent::Recovered { .. }))
    })
    .await;
    let wall = (web::now_ms() - started) / 1000.0;
    let advanced = engine.now() - n0;
    stream.close();
    let underruns = events.iter().filter(|e| matches!(e, TrackEvent::Underrun { .. })).count();
    let recovered: Vec<String> = events.iter().filter_map(|e| if let TrackEvent::Recovered { skipped } = e { Some(format!("{skipped:.2} s")) } else { None }).collect();
    let always_running = statuses.iter().all(|s| *s == AudioStatus::Running);
    verdict(
        underruns > 0 && !recovered.is_empty() && always_running && (advanced - wall).abs() < 0.2,
        format!("{underruns} underruns, recovered skipping {recovered:?}; the engine stayed Running ({always_running}) and the timeline advanced {advanced:.2} s in {wall:.2} s"),
    )
}

/// The same slow server under the waiting policy: the timeline waits for the track (status WaitingForStream).
pub async fn underrun_wait(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let mut options = StreamOptions::default();
    options.track.underrun = UnderrunPolicy::WaitForTrack;
    let stream = open(engine, "slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), options)?;
    let mut events = Vec::new();
    let mut waited = false;
    let started = web::now_ms();
    let n0 = engine.now();
    wait_for(30.0, || {
        events.extend(stream.take_events());
        waited |= engine.status() == AudioStatus::WaitingForStream;
        waited && events.iter().any(|e| matches!(e, TrackEvent::TimelineMayResume)) && engine.status() == AudioStatus::Running
    })
    .await;
    let wall = (web::now_ms() - started) / 1000.0;
    let advanced = engine.now() - n0;
    stream.close();
    wait_for(3.0, || engine.status() == AudioStatus::Running).await;
    let must = events.iter().filter(|e| matches!(e, TrackEvent::TimelineMustWait)).count();
    let may = events.iter().filter(|e| matches!(e, TrackEvent::TimelineMayResume)).count();
    verdict(waited && must > 0 && may > 0 && advanced < wall, format!("status WaitingForStream seen: {waited}; TimelineMustWait {must}, TimelineMayResume {may}; the timeline advanced {advanced:.2} s in {wall:.2} s (it waited); running again: {:?}", engine.status()))
}

/// A track that has played to its end plays again when it is moved back (its request loop is still there).
pub async fn replay(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "once", TrackSource::Seekable("loop500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    let mut events = Vec::new();
    let ended = wait_for(8.0, || {
        events.extend(stream.take_events());
        events.contains(&TrackEvent::Ended)
    })
    .await;
    stream.seek(1.0);
    let again = wait_for(5.0, || stream.state() == TrackState::Playing && stream.position().is_some_and(|p| p >= 1.0 && p < 3.0)).await;
    let position = stream.position();
    stream.close();
    verdict(ended && again, format!("played to its end ({ended}), then seek(1.0): playing again at {position:?}"))
}

/// How fast the crate's Ogg/Vorbis decoder runs in this browser's WebAssembly.
pub async fn decoding_speed(_ctx: &Ctx) -> Outcome {
    let mut lines = Vec::new();
    for (file, seconds, what) in [("music.ogg", 120.0, "44.1 kHz stereo q4"), ("tone500-48k.ogg", 150.0, "48 kHz mono q4")] {
        let (_, _, ms) = decode_all(file).await?;
        lines.push(format!("{file} ({what}, {seconds} s): decoded in {ms:.0} ms = {:.0}x real time", seconds * 1000.0 / ms));
    }
    // The engine's way: slices of a 4 ms time budget (EngineOptions::decode_budget_ms).
    let bytes = tracks::track_bytes("music.ogg").await.map_err(|e| e.message())?;
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&bytes);
    decoder.end_of_bytes();
    let mut audio = 0.0;
    let mut slices = 0;
    let mut longest = 0.0f64;
    while slices < 200 {
        let started = web::now_ms();
        let deadline = started + 4.0;
        let decoded = decoder.decode_while(usize::MAX, &mut || web::now_ms() < deadline).map_err(|e| e.to_string())?;
        longest = longest.max(web::now_ms() - started);
        if let Some(piece) = decoded.piece {
            audio += piece.duration_seconds();
        }
        slices += 1;
        if decoded.state == DecoderState::Finished {
            break;
        }
    }
    lines.push(format!("in slices of a 4 ms budget: {:.3} s of 44.1 kHz stereo audio per slice on average ({slices} slices; the longest slice took {longest:.2} ms), i.e. one slice per 60 Hz frame decodes {:.0}x what plays in that frame", audio / slices as f64, audio / slices as f64 * 60.0));
    web::sleep_ms(10.0).await;
    Ok(lines.join("; "))
}

/// The bytes a request's Range header asks for, in a file of `size` bytes ("bytes=a-b", "bytes=-n", "bytes=a-", or
/// none: the whole file).
fn asked_bytes(range: &str, size: u64) -> u64 {
    let Some(spec) = range.strip_prefix("bytes=") else {
        return size;
    };
    match spec.split_once('-') {
        Some(("", n)) => n.parse().unwrap_or(0),
        Some((a, "")) => size.saturating_sub(a.parse().unwrap_or(0)),
        Some((a, b)) => b.parse::<u64>().unwrap_or(0).saturating_sub(a.parse().unwrap_or(0)) + 1,
        None => size,
    }
}

/// A seekable track is READ IN BOUNDED PARTS (the backend's own request log, never the browser's tools): by default
/// no open-ended download is asked for at all; with parts of 32 KiB and a budget of 32 KiB, what has been asked for
/// stays within what has played, the 4 s held decoded ahead, one part and the budget (plus the seek planner's first
/// reads) at every moment; while the engine is paused nothing is asked for, and after the resume the reads follow on
/// from the last one (nothing is planned or downloaded again) and the position goes on from where it stood.
pub async fn read_by_parts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let file = "music.ogg";
    let size = tracks::track_bytes(file).await.map_err(|e| e.message())?.len() as u64;
    let ours = |r: &crate::generated::models::SeenRequest| r.path.contains(file);
    let mut problems = Vec::new();
    // 1. The defaults: bounded parts only.
    let since = requests_now().await;
    let stream = open(engine, "parts", TrackSource::Seekable(file.to_string()), StreamOptions::default())?;
    let default_reads = stream.sequential_reads();
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(2000.0).await;
    stream.close();
    let seen: Vec<String> = requests::requests(since).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    let open_ended = seen.iter().filter(|r| r.is_empty() || r.ends_with('-')).count();
    let default_bytes: u64 = seen.iter().map(|r| asked_bytes(r, size)).sum();
    if default_reads != (SequentialReads::Spans { span: DEFAULT_READ_SPAN, budget: DEFAULT_READ_SPAN }) || open_ended > 0 {
        problems.push(format!("the defaults: {default_reads:?}, {open_ended} open-ended downloads among {seen:?}"));
    }
    web::sleep_ms(300.0).await;
    // 2. Small parts: what is asked for follows what plays.
    let (span, budget) = (32_768u64, 32_768u64);
    let since = requests_now().await;
    let stream = open(engine, "parts", TrackSource::Seekable(file.to_string()), StreamOptions { max_pending_bytes: budget as usize, ..StreamOptions::default() })?;
    stream.set_sequential_reads(SequentialReads::Spans { span, budget });
    wait_playing(&stream, 5.0).await?;
    let duration = stream.duration().unwrap_or(120.0);
    let per_second = size as f64 / duration;
    let mut readings = Vec::new();
    let mut worst_margin = f64::MAX;
    for _ in 0..8 {
        web::sleep_ms(1000.0).await;
        let position = stream.position().unwrap_or(0.0);
        let asked: u64 = requests::requests(since).await.unwrap_or_default().iter().filter(|r| ours(r)).map(|r| asked_bytes(&r.range, size)).sum();
        // The planner's first reads (the head and the end of the file), what has played and is held decoded ahead
        // (4 s, and a second for the piece being decoded), one part and the budget.
        let allowed = 16_384.0 + 65_536.0 + (position + 5.0) * per_second + (span + budget) as f64;
        worst_margin = worst_margin.min(allowed - asked as f64);
        readings.push(format!("{position:.1}s:{}KiB", asked / 1024));
    }
    if worst_margin < 0.0 {
        problems.push(format!("more asked for than allowed (by {:.0} bytes): {readings:?}", -worst_margin));
    }
    // 3. The engine paused: nothing asked for; resumed: the reads follow on, the position goes on.
    let before_pause = requests_now().await;
    engine.pause();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
    let paused_at = stream.position().unwrap_or(0.0);
    let settled = requests_now().await;
    web::sleep_ms(1500.0).await;
    let during = requests::requests(settled).await.unwrap_or_default().into_iter().filter(|r| ours(r)).count();
    engine.resume();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Running).await;
    web::sleep_ms(3000.0).await;
    let resumed_at = stream.position().unwrap_or(0.0);
    let all: Vec<String> = requests::requests(since).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    let after: Vec<String> = requests::requests(before_pause).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    stream.close();
    // Every read but the head (from byte 0) and the end ("bytes=-n") follows on from the one before it (a start at 0
    // needs no probes).
    let bounds = |r: &str| r.strip_prefix("bytes=").and_then(|s| s.split_once('-')).and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)));
    let parts: Vec<(u64, u64)> = all.iter().filter_map(|r| bounds(r)).filter(|(a, _)| *a > 0).collect();
    let follows_on = parts.windows(2).all(|w| w[1].0 == w[0].1 + 1);
    if during > 0 || !follows_on || after.iter().any(|r| r == "bytes=0-16383" || r.starts_with("bytes=-")) || resumed_at <= paused_at || resumed_at > paused_at + 4.0 {
        problems.push(format!("pause: {during} requests while paused; position {paused_at:.2} s at the pause, {resumed_at:.2} s 3 s after the resume; reads after the pause {after:?}; every part follows on from the one before: {follows_on}"));
    }
    let detail = format!(
        "defaults {default_reads:?}: {} reads, {} KiB asked for in 2 s of playing, {open_ended} open-ended; parts of {} KiB (budget {} KiB) of a {} KiB file ({per_second:.0} bytes a second): asked for by position {readings:?}, the least room left {:.0} bytes; {during} requests while paused, position {paused_at:.2} s -> {resumed_at:.2} s, {} reads after the pause, all following on: {follows_on}",
        seen.len(),
        default_bytes / 1024,
        span / 1024,
        budget / 1024,
        size / 1024,
        worst_margin,
        after.len(),
    );
    if problems.is_empty() {
        Ok(detail)
    } else {
        Err(format!("{}; {detail}", problems.join("; ")))
    }
}

/// A long stream of the click track: every click against where the timeline puts it (drift), and what is held
/// (decoded ahead, buffers in the browser) as it goes.
pub async fn long_stream(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let seconds = if ctx.quick { 30.0 } else { 130.0 };
    let t0 = engine.now() + 1.5;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
    wait_playing(&stream, 5.0).await?;
    let blocks: Rc<RefCell<Vec<Block>>> = Rc::new(RefCell::new(Vec::new()));
    let found: Rc<RefCell<Vec<i64>>> = Rc::new(RefCell::new(Vec::new()));
    // The clicks found as the blocks arrive (only the onsets are kept: the recording is not), as capture::onsets finds
    // them: the stream may already be sounding when the recording begins (it is Playing once its first sound is
    // heard), and the first block handed over can begin inside a click - its first sample above the threshold is then
    // no onset (measured: a first click "184 samples late", the rest at 3).
    {
        let (found, blocks) = (found.clone(), blocks.clone());
        let mut below = 0usize;
        let mut heard = false;
        rec.set_sink(Some(Box::new(move |block: &Block| {
            for (k, v) in block.left.iter().enumerate() {
                if v.abs() > super::capture::CLICK_THRESHOLD {
                    if below >= if heard { 2000 } else { super::capture::RECORDED_QUIET } {
                        found.borrow_mut().push(block.first + k as i64);
                    }
                    heard = true;
                    below = 0;
                } else {
                    below += 1;
                }
            }
            let mut b = blocks.borrow_mut();
            if b.is_empty() {
                b.push(Block { first: block.first, left: Vec::new(), right: Vec::new() });
            }
        })));
    }
    let mut samples = Vec::new();
    let started = web::now_ms();
    let mut max_buffers = 0;
    let mut max_queued: f64 = 0.0;
    let mut min_queued = f64::MAX;
    let mut worst_position = 0.0f64;
    let update_max_before = *dioxus::prelude::ReadableExt::peek(&ctx.demo.update_max_ms);
    while (web::now_ms() - started) / 1000.0 < seconds {
        web::sleep_ms(1000.0).await;
        let (buffers, frames) = stream.scheduled_buffers();
        let queued = stream.queued_ahead();
        max_buffers = max_buffers.max(buffers);
        max_queued = max_queued.max(queued);
        min_queued = min_queued.min(queued);
        // The track position heard against the timeline's: the same at every moment.
        if let Some(position) = stream.position() {
            worst_position = worst_position.max((position - (engine.now() - t0)).abs());
        }
        samples.push(format!("{:.0}s:{buffers}/{frames}/{queued:.1}", (web::now_ms() - started) / 1000.0));
    }
    rec.set_sink(None);
    let update_max = *dioxus::prelude::ReadableExt::peek(&ctx.demo.update_max_ms);
    stream.close();
    // Every click against where the timeline puts it (click k of the track at t0 + k / 2).
    let onsets = found.borrow().clone();
    let base = rec.sample_of(t0).ok_or("no mapping")?;
    let half = (ctx.rate / 2.0).round() as i64;
    let offsets: Vec<i64> = onsets.iter().map(|s| (s - base) - ((s - base) as f64 / half as f64).round() as i64 * half).collect();
    let _ = click_offsets;
    if offsets.len() < 10 {
        return Err(format!("only {} clicks found", offsets.len()));
    }
    let first_ten: f64 = offsets[..10].iter().sum::<i64>() as f64 / 10.0;
    let last_ten: f64 = offsets[offsets.len() - 10..].iter().sum::<i64>() as f64 / 10.0;
    let spread = offsets.iter().max().unwrap_or(&0) - offsets.iter().min().unwrap_or(&0);
    let mut sorted = offsets.clone();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    let unlike: Vec<String> = offsets.iter().enumerate().filter(|(_, o)| **o != median).map(|(k, o)| format!("click {k}: {o}")).collect();
    verdict(
        (last_ten - first_ten).abs() <= 1.0 && spread <= 3 && max_buffers < 40 && worst_position < 0.005,
        format!(
            "{seconds} s streamed: {} clicks, each against its timeline sample: {first_ten:.1} samples at the start, {last_ten:.1} at the end (drift {:.1} samples), spread {spread} samples (every click at {median} but [{}]); track position against the timeline within {:.2} ms; held: at most {max_buffers} buffers in the browser, {min_queued:.2}-{max_queued:.2} s decoded ahead; longest engine update {:.2} ms (before this check {update_max_before:.2}); samples t:buffers/frames/queued {}",
            offsets.len(),
            last_ten - first_ten,
            unlike.join(", "),
            worst_position * 1000.0,
            update_max,
            samples.iter().step_by(10).cloned().collect::<Vec<_>>().join(" ")
        ),
    )
}
