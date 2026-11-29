//! Checks of the timeline: the start on the first action, how smoothly the time runs frame to frame, the platform's
//! providers and the seek count, pause and resume, the rate, timeline seeks, interruptions, the output delay, the
//! hidden page, the frame-loop helper, and dropping an engine.

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::{spawn_local, AudioEngine, AudioStatus, EngineEvent, EngineOptions, OggStream, PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::raw::SampleBlock;
use codebrix_audio::track::{TrackEvent, TrackStart, TrackState};
use codebrix_webplatform::timeline::{audio_provider, clock_provider, AnalysisRequest, TimelineState};
use wasm_bindgen::JsValue;

use super::capture::{frequency, join, onsets, sine_residual_parts};
use super::checks_mix::{ensure_impulse, IMPULSE};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::{ensure_effect, TrackSource};
use crate::web;

/// One frame's readings: the frame's timestamp, the engine's time for it, now(), the raw audio clock, and the
/// browser's getOutputTimestamp() (contextTime, performanceTime) when it has one.
#[derive(Clone, Copy)]
struct FrameReading {
    timestamp: f64,
    at_frame: f64,
    now: f64,
    raw: f64,
    stamp: Option<(f64, f64)>,
}

/// The audio context's getOutputTimestamp(), read by reflection (web-sys does not bind it): (contextTime in seconds,
/// performanceTime in milliseconds); None when the browser has none.
fn output_timestamp(context: &JsValue) -> Option<(f64, f64)> {
    let function = js_sys::Reflect::get(context, &JsValue::from_str("getOutputTimestamp")).ok().filter(|f| f.is_function())?;
    let function: js_sys::Function = function.into();
    let value = function.call0(context).ok()?;
    Some((web::number_property(&value, "contextTime")?, web::number_property(&value, "performanceTime")?))
}

/// Reads the clocks every frame until the flag is cleared.
fn sample_frames(engine: &AudioEngine) -> (Rc<RefCell<Vec<FrameReading>>>, Rc<RefCell<bool>>) {
    let readings = Rc::new(RefCell::new(Vec::new()));
    let going = Rc::new(RefCell::new(true));
    let (out, flag, engine) = (readings.clone(), going.clone(), engine.clone());
    spawn_local(async move {
        while *flag.borrow() {
            let timestamp = web::next_frame().await;
            let context: JsValue = engine.audio_context().into();
            let reading = FrameReading { timestamp, at_frame: engine.time_at_frame(timestamp), now: engine.now(), raw: engine.audio_context().current_time(), stamp: output_timestamp(&context) };
            out.borrow_mut().push(reading);
        }
    });
    (readings, going)
}

/// The median, the 95th percentile and the largest of the absolute values, in milliseconds.
fn spread(values: &[f64]) -> (f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut v: Vec<f64> = values.iter().map(|x| x.abs() * 1000.0).collect();
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v[v.len() - 1])
}

/// Before and at the start of the audio. With `&click`, what is asked for before audio starts (a one-off whose time
/// passes, a loop, a stream) and the hand-over from frame time to the audio clock, around a real click.
pub async fn start(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    if !web::query_flag("click") {
        wait_for(5.0, || engine.audio_started()).await;
        return verdict(engine.audio_started(), format!("status {:?} without a user action (the browser's autoplay policy allows it); context at {} Hz", engine.status(), engine.sample_rate()));
    }
    let status_before = engine.status();
    let log_start = ctx.log_len();
    // Decoding before audio starts works (the context is suspended, not closed).
    ensure_effect(engine, "tick", "tick.flac", SoundOptions::default()).await?;
    let rate = engine.sample_rate();
    let tone: Vec<f32> = (0..(rate as usize / 2)).map(|i| (i as f32 * 300.0 * std::f32::consts::TAU / rate).sin() * 0.2).collect();
    engine.add_samples("pre-loop", SampleBlock::new(rate as u32, vec![tone]).map_err(|e| e.to_string())?, SoundOptions { looping: SoundLoop::Whole, ..SoundOptions::default() }).map_err(|e| e.to_string())?;
    let late = engine.play("tick", engine.now()).map_err(|e| e.to_string())?;
    let looped = engine.play_with("pre-loop", engine.now(), PlayOptions { volume: Some(0.3), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let stream = open(engine, "pre-stream", TrackSource::Seekable("ambient.ogg".to_string()), StreamOptions { volume: 0.3, ..StreamOptions::default() })?;
    let (readings, going) = sample_frames(engine);
    let t0 = engine.now();
    web::sleep_ms(1000.0).await;
    let ran_on_frames = engine.now() - t0;
    let status_waiting = engine.status();
    web::console_log("ACTION click");
    let started = wait_for(15.0, || engine.audio_started()).await;
    web::sleep_ms(1000.0).await;
    *going.borrow_mut() = false;
    let mut problems = Vec::new();
    if status_before != AudioStatus::NotStarted || status_waiting != AudioStatus::NotStarted {
        problems.push(format!("status before the click {status_before:?} / {status_waiting:?}, not NotStarted"));
    }
    if !(0.9..1.2).contains(&ran_on_frames) {
        problems.push(format!("the timeline ran {ran_on_frames:.3} s on frame time in 1 s"));
    }
    if !started {
        return Err(format!("audio never started after the click: {:?}", engine.status()));
    }
    // The hand-over: frame to frame, the time for each frame advances with the frame timestamps (no jump).
    let r = readings.borrow();
    let mut worst = (0.0f64, 0.0f64);
    for pair in r.windows(2) {
        let step = (pair[1].at_frame - pair[0].at_frame) - (pair[1].timestamp - pair[0].timestamp) / 1000.0;
        if step.abs() > worst.0.abs() {
            worst = (step, pair[1].now);
        }
    }
    if worst.0.abs() > 0.004 {
        problems.push(format!("the time for a frame jumped by {:.1} ms at timeline {:.3} around the start", worst.0 * 1000.0, worst.1));
    }
    let events = ctx.events_since(log_start);
    if !events.contains(&EngineEvent::AudioStarted) {
        problems.push(format!("no AudioStarted event: {events:?}"));
    }
    if !events.iter().any(|e| matches!(e, EngineEvent::SoundDropped { name } if name == "tick")) {
        problems.push(format!("the one-off asked for before the start was not dropped: {events:?}"));
    }
    let looping = engine.is_playing(looped);
    if !looping {
        problems.push("the loop asked for before the start does not play".to_string());
    }
    let stream_ok = wait_playing(&stream, 5.0).await.is_ok();
    if !stream_ok {
        problems.push(format!("the stream opened before the start does not play: {:?}", stream.state()));
    }
    engine.stop(looped, engine.now());
    stream.close();
    let _ = engine.is_playing(late);
    verdict(
        problems.is_empty(),
        format!(
            "status NotStarted before the click; the timeline ran {ran_on_frames:.3} s on frame time in 1 s; Running after a real mouse click (DevTools Input.dispatchMouseEvent); largest frame-to-frame jump of the time for a frame around the hand-over {:.2} ms over {} frames; AudioStarted; the late one-off dropped (SoundDropped tick); the loop asked for before plays: {looping}; the stream opened before plays: {stream_ok}{}",
            worst.0 * 1000.0,
            r.len(),
            if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }
        ),
    )
}

/// How smoothly the time runs from frame to frame (what a picture following it sees), against the raw audio clock.
pub async fn clock_smoothness(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (readings, going) = sample_frames(engine);
    web::sleep_ms(4000.0).await;
    *going.borrow_mut() = false;
    let r = readings.borrow();
    let rate = engine.rate();
    let (mut raw, mut at_frame, mut now, mut stamped, mut fitted) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The crate's own smoothing (the fit the engine applies to currentTime) applied to getOutputTimestamp's pairs
    // instead: what the engine's clock would be on that source.
    let mut fit = codebrix_audio::timeline::ClockFit::new();
    let mut last_fitted: Option<f64> = None;
    let mut backwards = 0;
    let mut worst = (0usize, 0.0f64);
    for (k, pair) in r.windows(2).enumerate() {
        let e = (pair[1].at_frame - pair[0].at_frame) - (pair[1].timestamp - pair[0].timestamp) / 1000.0 * rate;
        if e.abs() > worst.1.abs() {
            worst = (k, e);
        }
        let wall = (pair[1].timestamp - pair[0].timestamp) / 1000.0 * rate;
        raw.push((pair[1].raw - pair[0].raw) - wall);
        at_frame.push((pair[1].at_frame - pair[0].at_frame) - wall);
        now.push((pair[1].now - pair[0].now) - wall);
        // getOutputTimestamp's pair carried to the frame's timestamp (the way a picture would use it, unsmoothed).
        if let (Some((c0, p0)), Some((c1, p1))) = (pair[0].stamp, pair[1].stamp) {
            let at0 = c0 + (pair[0].timestamp - p0) / 1000.0;
            let at1 = c1 + (pair[1].timestamp - p1) / 1000.0;
            stamped.push((at1 - at0) * rate - wall);
            fit.observe(p1, c1);
            if let Some(at) = fit.audio_at(pair[1].timestamp) {
                if let Some(before) = last_fitted {
                    fitted.push((at - before) * rate - wall);
                }
                last_fitted = Some(at);
            }
        }
        if pair[1].at_frame < pair[0].at_frame {
            backwards += 1;
        }
    }
    let around: Vec<String> = r.iter().skip(worst.0.saturating_sub(2)).take(5).map(|f| format!("(ts {:.1}, frame {:.4}, now {:.4}, raw {:.4})", f.timestamp, f.at_frame, f.now, f.raw)).collect();
    let (r50, r95, rmax) = spread(&raw);
    let (f50, f95, fmax) = spread(&at_frame);
    let (n50, n95, nmax) = spread(&now);
    let output_timestamp = if stamped.is_empty() {
        "no getOutputTimestamp".to_string()
    } else {
        let (s50, s95, smax) = spread(&stamped);
        let (g50, g95, gmax) = spread(fitted.get(30..).unwrap_or(&[]));
        format!("getOutputTimestamp carried to the frame's timestamp, unsmoothed {s50:.3}/{s95:.3}/{smax:.3}, through the engine's fit {g50:.3}/{g95:.3}/{gmax:.3} (after its first 30 frames) over {} frames", stamped.len())
    };
    verdict(
        f95 < 1.0 && fmax < 4.0 && backwards == 0,
        format!(
            "{} frames; frame-to-frame step minus the frame interval, median/95%/largest in ms: raw AudioContext.currentTime {r50:.2}/{r95:.2}/{rmax:.2}, engine time_at_frame {f50:.3}/{f95:.3}/{fmax:.3}, engine now() {n50:.3}/{n95:.3}/{nmax:.3}; backward steps {backwards}; {output_timestamp}; around the largest step: {}",
            r.len(),
            around.join(" ")
        ),
    )
}

/// The platform's clock and sound providers are the engine, and the seek count follows the rules.
pub async fn providers(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let clock = clock_provider().ok_or("no clock provider registered")?;
    let sound = audio_provider().ok_or("no sound provider registered")?;
    let mut problems = Vec::new();
    let difference = (clock.now() - engine.now()).abs();
    if difference > 0.002 {
        problems.push(format!("the provider's now() differs from the engine's by {:.1} ms", difference * 1000.0));
    }
    if clock.state() != TimelineState::Running || (clock.rate() - 1.0).abs() > 1e-9 {
        problems.push(format!("state {:?} rate {}", clock.state(), clock.rate()));
    }
    let count = clock.seek_count();
    if count < 1 {
        problems.push(format!("seek count {count}: a provider that reports moves starts at 1"));
    }
    // A seek to the time the timeline reads changes nothing: a play asked for ahead survives and is heard at its
    // exact sample; the count stays.
    ensure_impulse(engine)?;
    let rec = ctx.rec()?;
    let at = engine.now() + 0.6;
    let id = engine.play(IMPULSE, at).map_err(|e| e.to_string())?;
    clock.seek(clock.now());
    let after_noop = clock.seek_count();
    let survived = engine.is_playing(id);
    let expected = rec.sample_of(at).ok_or("no mapping")?;
    let blocks = rec.record(1.2).await;
    let run = join(&blocks);
    let heard = onsets(&run.left, run.first, 0.3, 100);
    if after_noop != count {
        problems.push(format!("the seek count moved from {count} to {after_noop} for a seek to the current time"));
    }
    if !survived || heard.first() != Some(&expected) {
        problems.push(format!("the play asked for ahead: still playing {survived}, heard at {heard:?}, expected sample {expected}"));
    }
    // A real seek counts.
    clock.seek(clock.now() + 3.0);
    let after_real = clock.seek_count();
    if after_real != count + 1 {
        problems.push(format!("a real seek moved the count from {count} to {after_real}"));
    }
    let played = sound.play(IMPULSE, engine.now() + 0.1);
    let analysed = sound.analysis(engine.now(), &AnalysisRequest { source: None, waveform_samples: 16, spectrum_bands: 4 });
    if played.is_none() || analysed.is_none() {
        problems.push(format!("the sound provider: play {played:?}, analysis {}", analysed.is_some()));
    }
    verdict(problems.is_empty(), format!("provider now() within {:.3} ms of the engine's; seek count {count} at the start, {after_noop} after a seek to the current time (the play asked for ahead survived and was heard at sample {expected} exactly), {after_real} after a real seek; play by name and analysis through the sound provider work{}", difference * 1000.0, if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }))
}

/// Finds the onsets of the click track in a recording and their offsets from where the timeline says each click
/// belongs (click k of the track at timeline time `t0 + k / 2`, the track started at `t0`).
pub fn click_offsets(ctx: &Ctx, samples: &[f32], first: i64, t0: f64) -> Result<Vec<i64>, String> {
    let rec = ctx.rec()?;
    let base = rec.sample_of(t0).ok_or("no mapping")?;
    let half = (rec.rate() / 2.0).round() as i64;
    let mut offsets = Vec::new();
    for onset in onsets(samples, first, super::capture::CLICK_THRESHOLD, 2000) {
        let k = ((onset - base) as f64 / half as f64).round() as i64;
        let expected = rec.sample_of(t0 + k as f64 * 0.5).ok_or("no mapping")?;
        offsets.push(onset - expected);
    }
    Ok(offsets)
}

/// How many samples after the context sample the timeline maps a time to the reference click is started.
const REFERENCE_AFTER: i64 = 1000;

/// Where a click of the engine's, due at timeline time `at`, is heard against a reference click started straight on
/// the context (into the recorder, not through the engine) [`REFERENCE_AFTER`] samples after the context sample the
/// timeline maps `at` to. Both are in one recording, a few milliseconds apart, so the recorder's own timing (its
/// latency, the times it gives its blocks, blocks it missed elsewhere) cancels out: the result is how far the
/// engine's click lies from where the timeline puts it, in samples, plus a constant of the click's own shape. `next`
/// gives the timeline time of a click still to come; a recording whose two clicks do not lie about the expected
/// distance apart (a block missed between them) is made again for the next one, `tries` times in all.
async fn against_reference(ctx: &Ctx, next: &dyn Fn() -> f64, tries: usize) -> Result<i64, String> {
    let rec = ctx.rec()?;
    let mut seen = Vec::new();
    for _ in 0..tries.max(1) {
        let at = next();
        let sample = rec.sample_of(at).ok_or("no mapping")?;
        let context = rec.context();
        let buffer = context.create_buffer(1, 1, rec.rate() as f32).map_err(|e| format!("{e:?}"))?;
        buffer.copy_to_channel(&[-1.0], 0).map_err(|e| format!("{e:?}"))?;
        let reference = context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
        reference.set_buffer(Some(&buffer));
        reference.connect_with_audio_node(rec.input()).map_err(|e| format!("{e:?}"))?;
        reference.start_with_when((sample + REFERENCE_AFTER) as f64 / rec.rate()).map_err(|e| format!("{e:?}"))?;
        let wait = (at - ctx.engine.now()).max(0.0) + 0.35;
        let run = join(&rec.record(wait).await);
        let _ = reference.disconnect();
        let heard = onsets(&run.left, run.first, super::capture::CLICK_THRESHOLD, 100);
        let value = |s: i64| run.left.get((s - run.first) as usize).copied().unwrap_or(0.0);
        let found = heard.iter().copied().find(|s| value(*s) < -0.5).and_then(|r| heard.iter().copied().filter(|s| *s < r && value(*s) > 0.0).last().map(|c| (r, c)));
        if let Some((r, c)) = found {
            let offset = r - REFERENCE_AFTER - c;
            if offset.abs() < 200 {
                return Ok(-offset);
            }
            seen.push(offset);
        }
    }
    Err(format!("the click and its reference were not found together in the recording (offsets seen {seen:?})"))
}

/// The timeline time of the next click at least 0.4 s after `now` of a click every half second from `t0 + offset`.
fn next_click(now: f64, t0: f64, offset: f64) -> f64 {
    let k = ((now + 0.4 - t0 - offset) / 0.5).ceil().max(0.0);
    t0 + offset + k * 0.5
}

/// A loaded sound of half a second at the context's rate with a click (0.8) at its start: looped, it clicks every
/// half second on the context's own samples, whatever the timeline does around it.
const TICK_LOOP: &str = "selftest-tick-loop";

fn ensure_tick_loop(engine: &AudioEngine) -> Result<(), String> {
    if engine.sound_info(TICK_LOOP).is_some() {
        return Ok(());
    }
    let rate = engine.sample_rate() as u32;
    let mut samples = vec![0.0f32; rate as usize / 2];
    samples[0] = 0.8;
    let block = SampleBlock::new(rate, vec![samples]).map_err(|e| e.to_string())?;
    engine.add_samples(TICK_LOOP, block, SoundOptions { analysis: false, looping: SoundLoop::Whole, ..SoundOptions::default() }).map(|_| ()).map_err(|e| e.to_string())
}

/// Many pauses and resumes: the sound and the timeline stay together (a few ms lost per cycle would show), and a
/// loaded sound asked for across a pause starts on its sample. Measured three ways, none of which trusts the
/// recorder's own block times: a streamed click track and a looped loaded click (one copy that plays across every
/// pause) against reference clicks started straight on the context for the same timeline times (see
/// [`against_reference`]), before and after the cycles; and the timeline's arithmetic against the audio context's
/// clock - the context time the timeline maps one far timeline time to, read before each pause and after each
/// resume, which must not move (the context's clock stands still while it is suspended, as the timeline does).
pub async fn pause_resume(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    ctx.rec()?;
    ensure_tick_loop(engine)?;
    let t0 = engine.now() + 1.5;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
    // The looped click a quarter of a second after each click of the track.
    let ticks = engine.play_with(TICK_LOOP, t0 + 0.25, PlayOptions::default()).map_err(|e| e.to_string())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(500.0).await;
    // The next click of the track (offset 0) or of the looped click (offset 0.25) at least 0.4 s ahead.
    let next_track = || next_click(engine.now(), t0, 0.0);
    let next_tick = || next_click(engine.now(), t0, 0.25);
    let stream_before = against_reference(ctx, &next_track, 3).await.map_err(|e| format!("the click track before: {e}"))?;
    let ticks_before = against_reference(ctx, &next_tick, 3).await.map_err(|e| format!("the looped click before: {e}"))?;
    let far = t0 + 1000.0;
    let mapped = |engine: &AudioEngine| engine.context_time_for(far).map(|c| (c * ctx.rate).round() as i64);
    let reference_mapping = mapped(engine).ok_or("no mapping")?;
    let mut mapping_moves = Vec::new();
    let cycles = 10;
    let mut pause_ms = Vec::new();
    for _ in 0..cycles {
        let before = mapped(engine).ok_or("no mapping before a pause")?;
        let asked = web::now_ms();
        engine.pause();
        wait_for(3.0, || engine.status() == AudioStatus::Paused && engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
        pause_ms.push(web::now_ms() - asked);
        web::sleep_ms(200.0).await;
        engine.resume();
        wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Running).await;
        web::sleep_ms(300.0).await;
        let after = mapped(engine).ok_or("no mapping after a resume")?;
        mapping_moves.push(after - before);
    }
    let mapping_drift = mapped(engine).ok_or("no mapping")? - reference_mapping;
    let stream_after = against_reference(ctx, &next_track, 3).await.map_err(|e| format!("the click track after: {e}"))?;
    let ticks_after = against_reference(ctx, &next_tick, 3).await.map_err(|e| format!("the looped click after: {e}"))?;
    let ticks_playing = engine.is_playing(ticks);
    engine.stop(ticks, engine.now());
    stream.close();
    web::sleep_ms(300.0).await;
    // A loaded sound asked for, then a pause before it is due: it is placed again and starts on its sample.
    ensure_impulse(engine)?;
    let at = engine.now() + 0.8;
    engine.play(IMPULSE, at).map_err(|e| e.to_string())?;
    engine.pause();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
    web::sleep_ms(300.0).await;
    engine.resume();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Running).await;
    let across = against_reference(ctx, &|| at, 1).await.map_err(|e| format!("the sound asked for across a pause: {e}"))?;
    let (stream_drift, ticks_drift) = (stream_after - stream_before, ticks_after - ticks_before);
    pause_ms.sort_by(f64::total_cmp);
    verdict(
        stream_drift == 0 && ticks_drift == 0 && mapping_drift == 0 && mapping_moves.iter().all(|m| *m == 0) && ticks_playing && across == 0,
        format!(
            "{cycles} pause/resume cycles at {} Hz: against reference clicks started straight on the context (the recorder's own timing cancels out), the click track {stream_before} -> {stream_after} samples (drift {stream_drift}), a looped loaded click that played across every pause {ticks_before} -> {ticks_after} (drift {ticks_drift}, still playing {ticks_playing}); the audio-context sample the timeline maps one far time to moved by {mapping_moves:?} per cycle, {mapping_drift} in all; a pause took {:.0}-{:.0} ms to take effect; a sound asked for across a pause heard {across} samples from where the timeline puts it",
            ctx.rate,
            pause_ms.first().copied().unwrap_or(0.0),
            pause_ms.last().copied().unwrap_or(0.0),
        ),
    )
}

/// The rate: the sound follows (pitch shifts), the timeline runs that much faster; rate 0 stands still.
pub async fn rate(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for rate in [2.0, 0.5, 1.0] {
        engine.set_rate(rate);
        web::sleep_ms(800.0).await;
        let (n0, w0) = (engine.now(), web::now_ms());
        let run = join(&rec.record(1.0).await);
        let speed = (engine.now() - n0) / ((web::now_ms() - w0) / 1000.0);
        let heard = frequency(&run.left[run.left.len() / 4..], ctx.rate);
        // The joins between the stream's pieces at this rate (each piece is played faster or slower by the browser on
        // its own): a steady tone's residual, block by block, as in the joins check.
        let blocks = rec.record(2.0).await;
        let (largest, median, _, parts) = sine_residual_parts(&blocks, 500.0 * rate, ctx.rate);
        lines.push(format!("rate {rate}: tone {heard:.1} Hz, timeline {speed:.3}x real time, joins over 2 s ({parts} blocks): sine residual largest within a block {largest:.5} (median {median:.6})"));
        if (heard - 500.0 * rate).abs() > 500.0 * rate * 0.01 || (speed - rate).abs() > 0.05 * rate || largest > 0.005 {
            problems.push(format!("rate {rate}"));
        }
    }
    engine.set_rate(0.0);
    let asked = engine.now();
    let still = wait_for(3.0, || engine.status() == AudioStatus::Paused).await;
    // The sound fades out first (the schedule lead and the de-click fade) and the timeline stops where the audio
    // clock does, at the suspension that follows: from then on it stands still.
    let landed = wait_for(1.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
    let n0 = engine.now();
    let landing = n0 - asked;
    web::sleep_ms(600.0).await;
    let moved = engine.now() - n0;
    let reported = engine.rate();
    engine.set_rate(1.0);
    let back = wait_for(3.0, || engine.status() == AudioStatus::Running).await;
    lines.push(format!("rate 0: status Paused {still}, the timeline stopped {:.1} ms after it was asked for (the fade before the suspension) {landed}, then moved {:.1} ms in 0.6 s, rate() {reported}; back to 1: Running {back}", landing * 1000.0, moved * 1000.0));
    if !still || !landed || landing > 0.1 || moved.abs() > 0.002 || !back || reported != 0.0 {
        problems.push("rate 0".to_string());
    }
    stream.close();
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join(", ")) }))
}

/// A stream's position() and the timeline's now() read at ONE moment: (now, position, the reads it took, and how far
/// apart (in samples) the two now() reads around position() lay in the reads that were thrown away). Each reads the
/// clocks itself, and the browser's performance clock - which the engine's smooth reading of the audio clock runs on
/// - moves in steps (a tenth of a millisecond in Chrome, about 5 samples at 48 kHz): position() read on one side of a
/// step and now() on the other would put the track a step away from where it is. Read until now() is the same before
/// and after position() (the same step); None when it never was.
fn same_moment(engine: &AudioEngine, stream: &OggStream, rate: f64) -> Option<(f64, f64, usize, Vec<i64>)> {
    let mut apart = Vec::new();
    for tries in 1..=50 {
        let a = engine.now();
        let position = stream.position()?;
        let b = engine.now();
        if a == b {
            return Some((a, position, tries, apart));
        }
        apart.push(((b - a) * rate).round() as i64);
    }
    None
}

/// A timeline seek: a stream that follows the timeline rejoins at its new position; a raw stream ends; the seek
/// count counts it; a seek to the current time changes nothing.
pub async fn timeline_seek(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(1000.0).await;
    let raw = engine.open_raw_stream("raw", 48_000, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    raw.push(vec![vec![0.0; 48_000]]).map_err(|e| e.to_string())?;
    // The clicks before the jump, against where position() puts them (the same reference as after the jump), both
    // read at one moment.
    let (then, position_then, tries_then, apart_then) = same_moment(engine, &stream, ctx.rate).ok_or("position() and now() never read at one moment")?;
    let heard_before = match ctx.rec() {
        Ok(rec) => {
            let run = join(&rec.record(1.2).await);
            click_offsets(ctx, &run.left, run.first, then - position_then).unwrap_or_default()
        }
        Err(_) => Vec::new(),
    };
    let count = engine.seek_count();
    let (from, position, tries_from, apart_from) = same_moment(engine, &stream, ctx.rate).ok_or("position() and now() never read at one moment")?;
    let asked = web::now_ms();
    engine.seek(from + 20.0);
    // Where the track should be heard now: moved with the timeline (its old position plus the jump plus what has
    // played since).
    let expected = |now: f64| position + 20.0 + (now - from - 20.0);
    let rejoined = wait_for(5.0, || stream.state() == TrackState::Playing && stream.position().is_some_and(|p| (p - expected(engine.now())).abs() < 0.05)).await;
    let took = web::now_ms() - asked;
    let after = stream.position().unwrap_or(0.0);
    let off_by = after - expected(engine.now());
    // What is heard: the clicks against where the timeline puts them (the track was at `position` at `from`, so
    // its click k belongs at timeline from - position + k / 2, before and after the jump alike).
    let heard = match ctx.rec() {
        Ok(rec) => {
            web::sleep_ms(300.0).await;
            let run = join(&rec.record(2.0).await);
            click_offsets(ctx, &run.left, run.first, from - position).unwrap_or_default()
        }
        Err(_) => Vec::new(),
    };
    let raw_ended = wait_for(2.0, || raw.state() == TrackState::Ended).await;
    let counted = engine.seek_count();
    engine.seek(engine.now());
    let noop = engine.seek_count();
    stream.close();
    raw.close();
    // The stream moved with the timeline: its clicks after the jump lie where they lay before it, against the same
    // reference (now() minus position(), read at one moment): within a sample (a click's time falls between two
    // samples differently on the timeline's mapping before and after the jump).
    let before = heard_before.first().copied();
    let moved_with = before.is_some_and(|b| heard_before.iter().chain(heard.iter()).all(|o| (o - b).abs() <= 1));
    verdict(
        rejoined && raw_ended && counted == count + 1 && noop == counted && !heard.is_empty() && moved_with,
        format!("the stream was at {position:.2} s; the timeline moved 20 s ahead; playing again in position after {took:.0} ms (its position() {:.1} ms from where the timeline puts it); the clicks against where position() puts them: {heard_before:?} samples before the jump, {heard:?} after it (position() and now() read at one moment, in {tries_then} and {tries_from} reads; the reads thrown away had now() {apart_then:?} and {apart_from:?} samples apart around position()); the raw stream ended: {raw_ended}; seek count {count} -> {counted} (real seek) -> {noop} (seek to the current time)", off_by * 1000.0),
    )
}

/// The engine's status and the timeline's time at every animation frame until the flag is cleared. The engine
/// changes its status in its update, once a frame, and asks for the audio again at once after an interruption, so the
/// status may read Interrupted for only a frame or two: a poll every few milliseconds can fall on either side of it,
/// a reading every frame cannot.
fn sample_status(engine: &AudioEngine) -> (Rc<RefCell<Vec<(AudioStatus, f64)>>>, Rc<RefCell<bool>>) {
    let readings = Rc::new(RefCell::new(Vec::new()));
    let going = Rc::new(RefCell::new(true));
    let (out, flag, engine) = (readings.clone(), going.clone(), engine.clone());
    spawn_local(async move {
        while *flag.borrow() {
            web::next_frame().await;
            out.borrow_mut().push((engine.status(), engine.now()));
        }
    });
    (readings, going)
}

/// The audio stopped by itself (here: the context suspended behind the engine's back): the engine reports an
/// interruption, the timeline stops with the audio clock (the context sample it maps a far timeline time to is the
/// same before and after), and the engine gets the audio running again by itself.
pub async fn interruption(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let log = ctx.log_len();
    let context = engine.audio_context();
    let (readings, going) = sample_status(engine);
    web::sleep_ms(100.0).await;
    let far = engine.now() + 1000.0;
    let mapped_before = engine.context_time_for(far);
    let (n0, c0, w0) = (engine.now(), context.current_time(), web::now_ms());
    let promise = context.suspend().map_err(|e| format!("{e:?}"))?;
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    let asked = web::now_ms();
    let seen = |r: &Rc<RefCell<Vec<(AudioStatus, f64)>>>| r.borrow().iter().any(|(status, _)| *status == AudioStatus::Interrupted);
    let interrupted = wait_for(3.0, || engine.status() == AudioStatus::Interrupted || seen(&readings)).await;
    let resumed = wait_for(6.0, || engine.status() == AudioStatus::Running).await;
    let took = web::now_ms() - asked;
    web::sleep_ms(200.0).await;
    *going.borrow_mut() = false;
    let mapped_after = engine.context_time_for(far);
    let (n1, c1, w1) = (engine.now(), context.current_time(), web::now_ms());
    let events = ctx.events_since(log);
    let reported = events.contains(&EngineEvent::AudioInterrupted) && events.contains(&EngineEvent::AudioResumed);
    // While it was interrupted the timeline stood still: every frame that read Interrupted read the same time.
    let during: Vec<f64> = readings.borrow().iter().filter(|(status, _)| *status == AudioStatus::Interrupted).map(|(_, now)| *now).collect();
    let moved = during.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - during.iter().cloned().fold(f64::INFINITY, f64::min);
    let moved = if during.is_empty() { 0.0 } else { moved };
    let shift = match (mapped_before, mapped_after) {
        (Some(a), Some(b)) => Some(((b - a) * ctx.rate).round() as i64),
        _ => None,
    };
    verdict(
        interrupted && resumed && reported && moved.abs() < 0.002 && shift.is_some_and(|s| s.abs() <= 1),
        format!(
            "status Interrupted {interrupted} ({} frames read it; the timeline moved {:.1} ms over them), running again by itself after {took:.0} ms {resumed}; events {events:?}; the context sample a far timeline time maps to moved by {shift:?} samples (the timeline stood still with the audio clock); over the check the timeline advanced {:.1} ms, the audio clock {:.1} ms, the wall clock {:.1} ms",
            during.len(),
            moved * 1000.0,
            (n1 - n0) * 1000.0,
            (c1 - c0) * 1000.0,
            w1 - w0
        ),
    )
}

/// What the browser reports as the output delay, and what the engine takes off.
pub async fn output_delay(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let context: JsValue = engine.audio_context().into();
    let output = web::number_property(&context, "outputLatency");
    let base = web::number_property(&context, "baseLatency");
    Ok(format!("outputLatency {:?} s, baseLatency {:?} s, taken off the time as heard {:.4} s", output, base, engine.output_delay()))
}

/// The page hidden (the driver opens another tab in front) and shown again.
pub async fn hidden(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let keep = web::query_value("when-hidden").as_deref() == Some("keep-playing");
    let log = ctx.log_len();
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    let n0 = engine.now();
    let w0 = web::now_ms();
    web::console_log("ACTION hide");
    let hidden = wait_for(10.0, || web::window().document().is_some_and(|d| d.hidden())).await;
    let paused = wait_for(5.0, || engine.status() == AudioStatus::Paused).await;
    web::sleep_ms(4000.0).await;
    let status_hidden = engine.status();
    let n1 = engine.now();
    let w1 = web::now_ms();
    web::console_log("ACTION show");
    let visible = wait_for(10.0, || web::window().document().is_some_and(|d| !d.hidden())).await;
    let running = wait_for(5.0, || engine.status() == AudioStatus::Running).await;
    web::sleep_ms(500.0).await;
    let track_events = stream.take_events();
    let underruns = track_events.iter().filter(|e| matches!(e, TrackEvent::Underrun { .. })).count();
    stream.close();
    let events = ctx.events_since(log);
    let advanced = n1 - n0;
    let wall = (w1 - w0) / 1000.0;
    if !hidden {
        return Err("the page could not be hidden in this browser (document.hidden stayed false after the driver opened another tab in front)".to_string());
    }
    let ok = if keep { status_hidden == AudioStatus::Running && underruns == 0 && advanced > wall * 0.8 } else { paused && status_hidden == AudioStatus::Paused && advanced < 0.5 };
    verdict(
        ok && visible && running,
        format!(
            "mode {}: hidden {hidden}, status while hidden {status_hidden:?}, the timeline advanced {advanced:.2} s in {wall:.2} s, stream underruns while hidden {underruns}; visible again {visible}, Running {running}; events {events:?}",
            if keep { "keep playing" } else { "pause with the picture" }
        ),
    )
}

/// The engine's own frame loop runs while its handle is kept and stops when it is dropped (the driver counts page
/// exceptions: a closure called after it was dropped would be one).
pub async fn frame_loop(ctx: &Ctx) -> Outcome {
    let frames = ctx.engine.run_frame_loop();
    web::sleep_ms(300.0).await;
    drop(frames);
    web::sleep_ms(300.0).await;
    Ok("started, ran 300 ms beside the page's own loop, dropped; no exception in the page (the driver's EXCEPTIONS count is the proof)".to_string())
}

/// A second engine registers itself (replacing the first); dropping it unregisters it. Run last: the page's engine is
/// no longer registered afterwards.
pub async fn drop_engine(_ctx: &Ctx) -> Outcome {
    let second = AudioEngine::new(EngineOptions { start_on_first_action: false, ..EngineOptions::default() }).map_err(|e| e.to_string())?;
    let registered = clock_provider().is_some() && audio_provider().is_some();
    let second_now = second.now();
    let provider_now = clock_provider().map_or(f64::NAN, |c| c.now());
    drop(second);
    let gone = clock_provider().is_none() && audio_provider().is_none();
    verdict(registered && gone, format!("a second engine registered (its time {second_now:.3}, the provider's {provider_now:.3}), and dropping its only handle unregistered both providers: {gone}"))
}

/// ONE stream and ONE looping copy paused and resumed, the engine running on (a game's pause of its music): while
/// paused each stands still (its position does not move), the stream asks the backend for nothing (its request log)
/// and nothing of either is heard; after the resume each goes on from the very sample it was paused at, the pause's
/// length later - every click heard after the resume lies where the clicks before the pause lay, moved by the pause's
/// length (one recording across it all, so the recorder's timing is the same for both).
pub async fn pause_one(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    ensure_tick_loop(engine)?;
    let mut problems = Vec::new();
    let mut lines = Vec::new();
    // A length that is no whole number of click intervals (0.5 s): a click resumed in the wrong place shows.
    let length = 1.1;
    for which in ["stream", "copy"] {
        let t0 = engine.now() + 1.0;
        let mut stream = None;
        let mut copy = None;
        match which {
            "stream" => {
                let s = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
                wait_playing(&s, 5.0).await?;
                stream = Some(s);
            }
            _ => copy = Some(engine.play_with(TICK_LOOP, t0, PlayOptions::default()).map_err(|e| e.to_string())?),
        }
        let position = || match (&stream, copy) {
            (Some(s), _) => s.position(),
            (None, Some(id)) => engine.sound_position(id),
            _ => None,
        };
        rec.begin();
        wait_for(3.0, || engine.now() > t0 + 1.3).await;
        // Paused between two clicks, a moment ahead.
        let pause_at = engine.now() + 0.2;
        let paused = match (&stream, copy) {
            (Some(s), _) => s.pause(pause_at),
            (None, Some(id)) => engine.pause_sound(id, pause_at),
            _ => false,
        };
        wait_for(2.0, || engine.now() > pause_at + 0.05).await;
        let since = super::checks_streams::requests_now().await;
        let still_a = position();
        web::sleep_ms(500.0).await;
        let still_b = position();
        let asked = crate::generated::api::requests::requests(since).await.unwrap_or_default().iter().filter(|r| r.path.contains("clicks-48k")).count();
        let resume_at = pause_at + length;
        let resumed = match (&stream, copy) {
            (Some(s), _) => s.resume(resume_at),
            (None, Some(id)) => engine.resume_sound(id, resume_at),
            _ => false,
        };
        wait_for(4.0, || engine.now() > resume_at + 1.6).await;
        let after = position();
        let run = join(&rec.take());
        if let Some(s) = &stream {
            s.close();
        }
        if let Some(id) = copy {
            engine.stop(id, engine.now());
        }
        let pause_sample = rec.sample_of(pause_at).ok_or("no mapping")?;
        let resume_sample = rec.sample_of(resume_at).ok_or("no mapping")?;
        let margin = (0.05 * ctx.rate) as i64;
        let cut = |from: i64, to: i64| -> (Vec<f32>, i64) {
            let a = (from - run.first).clamp(0, run.left.len() as i64) as usize;
            let b = (to - run.first).clamp(0, run.left.len() as i64) as usize;
            (run.left[a..b].to_vec(), run.first + a as i64)
        };
        let (before, before_first) = cut(run.first, pause_sample - margin);
        let (during, during_first) = cut(pause_sample + margin, resume_sample - margin);
        let (later, later_first) = cut(resume_sample + margin, run.first + run.left.len() as i64);
        let offsets_before = click_offsets(ctx, &before, before_first, t0)?;
        let offsets_after = click_offsets(ctx, &later, later_first, t0 + length)?;
        let heard_during = onsets(&during, during_first, super::capture::CLICK_THRESHOLD, 2000).len();
        let reference = offsets_before.first().copied();
        let in_place = reference.is_some_and(|r| offsets_after.len() >= 2 && offsets_after.iter().all(|o| (o - r).abs() <= 3));
        let stood_still = still_a.is_some() && still_a == still_b;
        let went_on = match (still_b, after) {
            (Some(b), Some(a)) => a > b,
            _ => false,
        };
        lines.push(format!(
            "{which}: paused {paused}, position {still_a:?} then {still_b:?} 0.5 s later, {after:?} 1.6 s after the resume; requests while paused {asked}; clicks heard while paused {heard_during}; clicks against where they belong {offsets_before:?} before the pause, {offsets_after:?} after the resume (moved by the pause's {length} s)"
        ));
        if !paused || !resumed || !stood_still || !went_on || asked > 0 || heard_during > 0 || !in_place || offsets_before.len() < 2 {
            problems.push(which);
        }
        web::sleep_ms(300.0).await;
    }
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join(", ")) }))
}
