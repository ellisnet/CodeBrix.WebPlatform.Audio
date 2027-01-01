//! Checks of loaded sounds and the mixing graph: exact start times, the three effect formats and the decoder's
//! errors, the copy limit, groups, master, mute and fades, a cross-fade, pan, positional sound, the built-in effects,
//! the application's own samples and the analysis.

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::{spawn_local, AudioEngine, AudioStatus, PlayOptions, SoundOptions, SoundSource, StreamOptions};
use codebrix_audio::effects::{Compressor, Distortion, Echo, Effect, EffectParam, Filter, FilterType, ImpulseResponse, ParamChange, Reverb};
use codebrix_audio::mixing::{cross_fade as cross_fades, CopyLimit, Fade, WhenFull};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::raw::SampleBlock;
use codebrix_audio::spatial::{Listener, PanningQuality, SpatialOptions};
use codebrix_audio::timeline::TimelineState;
use codebrix_audio::AudioError;
use codebrix_webplatform::timeline::audio_provider;

use super::capture::{frequency, join, onsets, rms, sine_residual, tone_level};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::{ensure_effect, TrackSource};
use crate::generated::api::tracks;
use crate::web;

/// The name of the self-test's one-sample click (a single sample of 1.0, then silence).
pub const IMPULSE: &str = "selftest-impulse";

/// Registers the one-sample click at the context's rate (so that no resampling blurs it).
pub fn ensure_impulse(engine: &AudioEngine) -> Result<(), String> {
    if engine.sound_info(IMPULSE).is_some() {
        return Ok(());
    }
    let rate = engine.sample_rate() as u32;
    let mut samples = vec![0.0f32; 256];
    samples[0] = 1.0;
    let block = SampleBlock::new(rate, vec![samples]).map_err(|e| e.to_string())?;
    engine.add_samples(IMPULSE, block, SoundOptions { analysis: false, ..SoundOptions::default() }).map(|_| ()).map_err(|e| e.to_string())
}

/// A steady sine (peak 0.5) as a looping sound at the context's rate.
fn ensure_tone(engine: &AudioEngine, name: &str, frequency: f32, options: SoundOptions) -> Result<(), String> {
    ensure_tone_at(engine, name, frequency, 0.5, options)
}

/// A steady sine of peak `level` as a looping sound at the context's rate.
fn ensure_tone_at(engine: &AudioEngine, name: &str, frequency: f32, level: f32, options: SoundOptions) -> Result<(), String> {
    let rate = engine.sample_rate();
    // A whole number of periods in the block, so that the loop has no seam.
    let periods = (frequency).round() as usize;
    let length = (periods as f32 * rate / frequency).round() as usize;
    let tone: Vec<f32> = (0..length).map(|i| (i as f32 * frequency * std::f32::consts::TAU / rate).sin() * level).collect();
    let block = SampleBlock::new(rate as u32, vec![tone]).map_err(|e| e.to_string())?;
    engine.add_samples(name, block, SoundOptions { looping: SoundLoop::Whole, ..options }).map(|_| ()).map_err(|e| e.to_string())
}

/// Sounds started at exact timeline times start on exactly the audio-context sample the timeline maps them to (the
/// same sample a reference click started straight on the audio context lands on).
pub async fn exact_starts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    ensure_impulse(engine)?;
    let t = engine.now() + 0.5;
    let count = 8;
    for k in 0..count {
        engine.play(IMPULSE, t + k as f64 * 0.25).map_err(|e| e.to_string())?;
    }
    let first = rec.sample_of(t).ok_or("no mapping")?;
    // The reference: a click of -1 started straight on the context, 1000 samples after the first.
    let context = rec.context();
    let buffer = context.create_buffer(1, 1, rec.rate() as f32).map_err(|e| format!("{e:?}"))?;
    buffer.copy_to_channel(&[-1.0], 0).map_err(|e| format!("{e:?}"))?;
    let reference = context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
    reference.set_buffer(Some(&buffer));
    reference.connect_with_audio_node(rec.input()).map_err(|e| format!("{e:?}"))?;
    reference.start_with_when((first + 1000) as f64 / rec.rate()).map_err(|e| format!("{e:?}"))?;
    let run = join(&rec.record(3.2).await);
    let heard = onsets(&run.left, run.first, 0.3, 100);
    let engine_clicks: Vec<i64> = heard.iter().copied().filter(|s| run.left[(s - run.first) as usize] > 0.0).collect();
    let reference_clicks: Vec<i64> = heard.iter().copied().filter(|s| run.left[(s - run.first) as usize] < 0.0).collect();
    let expected: Vec<i64> = (0..count).filter_map(|k| rec.sample_of(t + k as f64 * 0.25)).collect();
    let errors: Vec<i64> = engine_clicks.iter().zip(&expected).map(|(h, e)| h - e).collect();
    let intervals: Vec<i64> = engine_clicks.windows(2).map(|w| w[1] - w[0]).collect();
    // Against the reference click (the same recording, so the recorder's own timing cancels out): exactly 1000
    // samples after the first click.
    let against_reference = reference_clicks.first().zip(engine_clicks.first()).map(|(r, e)| r - e);
    verdict(
        engine_clicks.len() == count && against_reference == Some(1000) && errors.windows(2).all(|w| w[0] == w[1]),
        format!(
            "{} clicks heard; against the timeline's samples (as the recorder places them) {errors:?}; the reference click started straight on the context 1000 samples after the first click's sample was heard {against_reference:?} samples after it; intervals {intervals:?} samples (0.25 s = {} samples); reference started at sample {} heard at {:?}",
            engine_clicks.len(),
            (0.25 * rec.rate()).round(),
            first + 1000,
            reference_clicks
        ),
    )
}

/// A loaded sound's position (`sound_position`, `sound_timing`). A copy asked for "now" reports its REAL start (the
/// schedule lead after the time asked for) and waits at its offset until then; its click is heard where that start
/// says - measured against a copy placed exactly 0.25 s after it, in the same recording (the recorder's own timing
/// cancels out). A looping copy's position goes round its loop, stands still while the timeline is paused and goes
/// on after the resume; a play asked for while paused waits at its offset; a copy that has played out or was stopped
/// reports None.
pub async fn sound_position(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    ensure_impulse(engine)?;
    let rate = rec.rate();
    let mut problems = Vec::new();
    // 1. A click asked for "now": its real start, and where it is heard.
    rec.begin();
    web::sleep_ms(300.0).await;
    let asked = engine.now();
    let first = engine.play(IMPULSE, asked).map_err(|e| e.to_string())?;
    let timing = engine.sound_timing(first).ok_or("no timing for a copy just started")?;
    let waiting = engine.sound_position(first);
    let lead_ms = (timing.start_time - asked) * 1000.0;
    if waiting != Some(0.0) {
        problems.push(format!("before its start the copy reported {waiting:?}, not its offset 0"));
    }
    if lead_ms <= 0.0 {
        problems.push(format!("the real start was not after the time asked for ({lead_ms:.2} ms)"));
    }
    engine.play(IMPULSE, timing.start_time + 0.25).map_err(|e| e.to_string())?;
    web::sleep_ms(900.0).await;
    let ended = engine.sound_position(first);
    if ended.is_some() {
        problems.push(format!("the click that played out still reported {ended:?}"));
    }
    let run = join(&rec.take());
    let heard: Vec<i64> = onsets(&run.left, run.first, 0.3, 100).into_iter().filter(|s| run.left[(s - run.first) as usize] > 0.0).collect();
    let expected = (((timing.start_time + 0.25) * rate).round() - (timing.start_time * rate).round()) as i64;
    let apart = heard.windows(2).next().map(|w| w[1] - w[0]);
    if heard.len() != 2 || apart.is_none_or(|a| (a - expected).abs() > 1) {
        problems.push(format!("{} clicks heard, {apart:?} samples apart (expected {expected}: the copy asked for \"now\" started where its timing says)", heard.len()));
    }
    // 2. A looping copy: round its loop, still while paused, on after the resume.
    let tone = "selftest-position-tone";
    if engine.sound_info(tone).is_none() {
        ensure_tone_at(engine, tone, 440.0, 0.05, SoundOptions { analysis: false, ..SoundOptions::default() })?;
    }
    let length = engine.sound_info(tone).map_or(1.0, |i| i.duration);
    let id = engine.play_with(tone, engine.now(), PlayOptions { offset: Some(0.25), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let start = engine.sound_timing(id).ok_or("no timing for the looping copy")?.start_time;
    let mut readings = Vec::new();
    for _ in 0..8 {
        web::sleep_ms(200.0).await;
        let now = engine.now();
        readings.push((now, engine.sound_position(id)));
    }
    let worst_ms = readings.iter().filter_map(|(now, p)| p.map(|p| ((0.25 + (now - start)).rem_euclid(length) - p).abs() * 1000.0)).fold(0.0, f64::max);
    let wrapped = readings.windows(2).any(|w| matches!((w[0].1, w[1].1), (Some(a), Some(b)) if b < a));
    if readings.iter().any(|(_, p)| p.is_none()) || worst_ms > 1.0 || !wrapped {
        problems.push(format!("the looping copy (length {length:.3} s, offset 0.25): readings {readings:?}, worst against its arithmetic {worst_ms:.3} ms, went round its loop {wrapped}"));
    }
    engine.pause();
    let stopped = wait_for(3.0, || engine.status() == AudioStatus::Paused && engine.timeline_state() == TimelineState::Stopped).await;
    let paused_a = engine.sound_position(id);
    let asked_while_paused = engine.play_with(tone, engine.now(), PlayOptions { offset: Some(0.5), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let pending = engine.sound_position(asked_while_paused);
    web::sleep_ms(300.0).await;
    let paused_b = engine.sound_position(id);
    engine.resume();
    let running = wait_for(3.0, || engine.timeline_state() == TimelineState::Running).await;
    web::sleep_ms(300.0).await;
    let resumed = engine.sound_position(id);
    let pending_after = engine.sound_position(asked_while_paused);
    if !stopped || !running || paused_a.is_none() || paused_a != paused_b || resumed.is_none() || resumed == paused_b {
        problems.push(format!("pause (stopped {stopped}, running again {running}): {paused_a:?} then {paused_b:?} while paused, {resumed:?} 0.3 s after the resume"));
    }
    if pending != Some(0.5) || pending_after.is_none_or(|p| p == 0.5) {
        problems.push(format!("a play asked for while paused reported {pending:?} (its offset 0.5 expected), then {pending_after:?} after the resume"));
    }
    // 3. Stopped: None once its stop's fade is over (its nodes may still be held a moment).
    engine.stop(id, engine.now());
    engine.stop(asked_while_paused, engine.now());
    web::sleep_ms(100.0).await;
    let after_stop = engine.sound_position(id);
    let still_held = engine.is_playing(id);
    if after_stop.is_some() {
        problems.push(format!("the stopped copy still reported {after_stop:?}"));
    }
    let detail = format!(
        "asked for \"now\": the real start {lead_ms:.1} ms later, the copy waiting at {waiting:?} until then; the two clicks heard {apart:?} samples apart (expected {expected}), the one that played out at {ended:?}; the looping copy matched its arithmetic within {worst_ms:.3} ms and went round its loop ({wrapped}); paused {paused_a:?} / {paused_b:?}, resumed {resumed:?}; a play asked for while paused {pending:?} then {pending_after:?}; stopped {after_stop:?} (still held {still_held})"
    );
    if problems.is_empty() {
        Ok(detail)
    } else {
        Err(format!("{}; {detail}", problems.join("; ")))
    }
}

/// A copy's own speed (`set_sound_speed`): four clicks half a second apart, started at twice the speed and slowed
/// down to the recorded one along a line while they play, are heard when the speed says so; a tone at one and a half
/// times its speed is one and a half times as high, and has no step where a change every frame meets the next.
pub async fn sound_speed(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = rec.rate();
    let mut problems = Vec::new();
    let clicks = "selftest-four-clicks";
    if engine.sound_info(clicks).is_none() {
        // (Each click a few samples wide: one sample alone falls between two at twice the speed.)
        let mut samples = vec![0.0f32; (rate * 2.0) as usize];
        for k in 0..4 {
            let at = (rate * 0.5 * f64::from(k)) as usize;
            samples[at..at + 8].fill(0.9);
        }
        let block = SampleBlock::new(rate as u32, vec![samples]).map_err(|e| e.to_string())?;
        engine.add_samples(clicks, block, SoundOptions { analysis: false, ..SoundOptions::default() }).map_err(|e| e.to_string())?;
    }
    rec.begin();
    web::sleep_ms(200.0).await;
    let t = engine.now() + 0.3;
    let id = engine.play_with(clicks, t, PlayOptions { speed: Some(2.0), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    // 0.6 s played until 0.3, 0.3 s more along the line until 0.5, then as recorded.
    engine.set_sound_speed(id, ParamChange::Ramp { to: 1.0, duration: 0.2 }, t + 0.3).map_err(|e| e.to_string())?;
    web::sleep_ms(1_200.0).await;
    let (now, position, speed) = (engine.now(), engine.sound_position(id), engine.sound_speed(id));
    let expected_position = 0.9 + (now - t - 0.5);
    if position.is_none_or(|p| (p - expected_position).abs() > 0.002) || speed != Some(1.0) {
        problems.push(format!("{:.3} s after its start the copy reported {position:?} (expected {expected_position:.4}) at speed {speed:?}", now - t));
    }
    web::sleep_ms(700.0).await;
    let run = join(&rec.take());
    let heard = onsets(&run.left, run.first, 0.3, 200);
    let apart: Vec<f64> = heard.iter().map(|s| (s - heard[0]) as f64 / rate).collect();
    let expected = [0.0, 0.25, 0.6, 1.1];
    // (The browser changes a speed once in 128 samples.)
    let worst_ms = apart.iter().zip(expected).map(|(a, e)| (a - e).abs() * 1000.0).fold(0.0, f64::max);
    if apart.len() != 4 || worst_ms > 4.0 {
        problems.push(format!("the clicks were heard at {apart:?}, expected {expected:?}"));
    }
    ensure_tone(engine, "selftest-speed-tone", 500.0, SoundOptions::default())?;
    let id = engine.play_with("selftest-speed-tone", engine.now(), PlayOptions { speed: Some(1.5), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let steady = join(&rec.record(0.5).await);
    let pitch = frequency(&steady.left, rate);
    if (pitch - 750.0).abs() > 3.0 {
        problems.push(format!("500 Hz at speed 1.5 was heard at {pitch:.1} Hz"));
    }
    let step = |samples: &[f32]| samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let steady_step = step(&steady.left);
    rec.begin();
    for frame in 0..60 {
        web::next_frame().await;
        let to = 1.25 + 0.25 * (f64::from(frame) / 8.0).cos() as f32;
        engine.set_sound_speed(id, ParamChange::Ramp { to, duration: 1.0 / 60.0 }, engine.now()).map_err(|e| e.to_string())?;
    }
    let changing_step = step(&join(&rec.take()).left);
    engine.stop(id, engine.now());
    if changing_step > steady_step * 1.05 {
        problems.push(format!("while its speed changed every frame the tone had a step of {changing_step:.4} between two samples ({steady_step:.4} when steady at the highest speed)"));
    }
    verdict(
        problems.is_empty(),
        format!("clicks at {apart:?} (within {worst_ms:.2} ms); position {position:?}, expected {expected_position:.4}; 500 Hz at speed 1.5: {pitch:.1} Hz; largest step steady {steady_step:.4}, changing every frame {changing_step:.4}{}", if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }),
    )
}

/// FLAC, WAV and MP3 through the browser's decoder, Ogg/Vorbis through the crate's (in slices: the page keeps drawing
/// frames meanwhile), the error for bytes that are no sound; and where MP3 starts against FLAC.
pub async fn formats(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for (name, file) in [("beep-flac", "beep.flac"), ("beep-wav", "beep.wav"), ("beep-mp3", "beep.mp3")] {
        let started = web::now_ms();
        match ensure_effect(engine, name, file, SoundOptions::default()).await {
            Ok(info) => lines.push(format!("{file}: {} Hz, {} ch, {} frames = {:.4} s, {:?}, decoded in {:.0} ms", info.sample_rate, info.channels, info.frames, info.duration, info.source, web::now_ms() - started)),
            Err(error) => problems.push(error),
        }
    }
    // An Ogg/Vorbis file loaded whole: decoded by the crate in slices; the frames go on meanwhile.
    let bytes = tracks::track_bytes("ambient.ogg").await.map_err(|e| e.message())?;
    let gaps = Rc::new(RefCell::new(Vec::<f64>::new()));
    let going = Rc::new(RefCell::new(true));
    let (g, f) = (gaps.clone(), going.clone());
    spawn_local(async move {
        let mut last = web::next_frame().await;
        while *f.borrow() {
            let now = web::next_frame().await;
            g.borrow_mut().push(now - last);
            last = now;
        }
    });
    let started = web::now_ms();
    let loaded = engine.load_sound("ambient-loaded", &bytes, SoundOptions::default()).await;
    let took = web::now_ms() - started;
    *going.borrow_mut() = false;
    let longest = gaps.borrow().iter().cloned().fold(0.0, f64::max);
    match loaded {
        Ok(info) => {
            lines.push(format!("ambient.ogg (16 s stereo 48 kHz): {} frames, {:?}, decoded by the crate in {took:.0} ms; longest frame interval meanwhile {longest:.1} ms", info.frames, info.source));
            if info.source != SoundSource::OggVorbis || info.frames != 768_000 {
                problems.push(format!("ambient.ogg: {info:?}"));
            }
        }
        Err(error) => problems.push(format!("ambient.ogg: {error}")),
    }
    match engine.load_sound("not-a-sound", b"this is a line of text, not a sound file at all", SoundOptions::default()).await {
        Err(AudioError::BrowserCouldNotDecode(text)) => lines.push(format!("bytes that are no sound: BrowserCouldNotDecode(\"{text}\")")),
        other => problems.push(format!("bytes that are no sound gave {other:?}")),
    }
    // Where each format starts when asked for at an exact time (the same beep).
    let t = engine.now() + 0.4;
    engine.play("beep-flac", t).map_err(|e| e.to_string())?;
    engine.play("beep-mp3", t + 0.5).map_err(|e| e.to_string())?;
    engine.play("beep-wav", t + 1.0).map_err(|e| e.to_string())?;
    let run = join(&rec.record(2.0).await);
    let found = onsets(&run.left, run.first, 0.01, 4000);
    let expected = [rec.sample_of(t), rec.sample_of(t + 0.5), rec.sample_of(t + 1.0)];
    if found.len() == 3 {
        let off: Vec<i64> = found.iter().zip(expected.iter()).map(|(f, e)| f - e.unwrap_or(0)).collect();
        lines.push(format!("first audible sample after the asked time: FLAC +{} samples, MP3 +{} (MP3 is {:.2} ms late: its encoder's padding), WAV +{}", off[0], off[1], (off[1] - off[0]) as f64 * 1000.0 / ctx.rate, off[2]));
        if off[0] != off[2] {
            problems.push("FLAC and WAV should start alike".to_string());
        }
    } else {
        problems.push(format!("onsets {found:?}"));
    }
    let memory = engine.sound_memory();
    engine.release_sound("ambient-loaded");
    lines.push(format!("sound memory {} KB, after releasing ambient-loaded {} KB", memory / 1024, engine.sound_memory() / 1024));
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }))
}

/// The copy limit: the oldest copy stops (default), or a new one is refused.
pub async fn copy_limit(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    ensure_effect(engine, "chime-two", "chime.flac", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 2, when_full: WhenFull::StopOldest }), volume: 0.3, ..SoundOptions::default() }).await?;
    ensure_effect(engine, "chime-one", "chime.flac", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 1, when_full: WhenFull::IgnoreNew }), volume: 0.3, ..SoundOptions::default() }).await?;
    let t = engine.now() + 0.2;
    let a = engine.play("chime-two", t).map_err(|e| e.to_string())?;
    let b = engine.play("chime-two", t + 0.1).map_err(|e| e.to_string())?;
    let c = engine.play("chime-two", t + 0.2).map_err(|e| e.to_string())?;
    let first = engine.play("chime-one", t).map_err(|e| e.to_string())?;
    let refused = engine.play("chime-one", t + 0.1);
    let through_provider = audio_provider().and_then(|p| p.play("chime-one", t + 0.15));
    wait_for(2.0, || engine.now() > t + 0.5).await;
    let playing = (engine.is_playing(a), engine.is_playing(b), engine.is_playing(c), engine.is_playing(first));
    for id in [a, b, c, first] {
        engine.stop(id, engine.now());
    }
    verdict(
        playing == (false, true, true, true) && matches!(refused, Err(AudioError::CopyLimitReached(_))) && through_provider.is_some(),
        format!("limit 2, oldest stops: playing after the third start (first, second, third) = ({}, {}, {}); limit 1, new ones ignored: {refused:?}, through the platform's provider {through_provider:?} (an id that never plays)", playing.0, playing.1, playing.2),
    )
}

/// Groups, the master, mute and fades, measured on what is heard: a steady tone streamed in the group "music".
pub async fn mixing(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::in_group("music"))?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let level = |run: &super::capture::Run| rms(&run.left);
    let full = level(&join(&rec.record(0.4).await));
    let mut lines = vec![format!("tone level {full:.4}")];
    let mut problems = Vec::new();
    let step = |what: &str, got: f64, want: f64, lines: &mut Vec<String>, problems: &mut Vec<String>| {
        lines.push(format!("{what}: {:.3} of full (expected {want:.3})", got / full));
        if (got / full - want).abs() > 0.02 {
            problems.push(what.to_string());
        }
    };
    engine.set_group_volume("music", ParamChange::Set(0.5), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("group 0.5", level(&join(&rec.record(0.4).await)), 0.5, &mut lines, &mut problems);
    engine.set_group_muted("music", true, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("group muted", level(&join(&rec.record(0.4).await)), 0.0, &mut lines, &mut problems);
    engine.set_group_muted("music", false, engine.now()).map_err(|e| e.to_string())?;
    engine.set_master_volume(ParamChange::Set(0.5), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("unmuted, master 0.5", level(&join(&rec.record(0.4).await)), 0.25, &mut lines, &mut problems);
    engine.set_master_volume(ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    engine.set_group_volume("music", ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    // A change at an exact time: the level halves at the sample the timeline maps the time to (within a period).
    let at = engine.now() + 0.4;
    engine.set_group_volume("music", ParamChange::Set(0.5), at).map_err(|e| e.to_string())?;
    let expected = rec.sample_of(at).ok_or("no mapping")?;
    let run = join(&rec.record(1.0).await);
    let period = (ctx.rate / 500.0).round() as i64;
    let mut changed_at = None;
    let mut s = expected - 20 * period;
    while s < expected + 20 * period {
        let peak = run.span(s, s + period).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let before = run.span(expected - 40 * period, expected - 30 * period).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak < before * 0.75 {
            changed_at = Some(s);
            break;
        }
        s += period / 8;
    }
    // The first period-long window wholly at the lower level begins where the change is (to within the few
    // samples near a zero crossing that are low either way).
    match changed_at {
        Some(c) => lines.push(format!("a volume change at an exact time: the first period wholly at the new level begins {} samples from the change's sample (a period is {period})", c - expected)),
        None => problems.push("the timed change was not seen".to_string()),
    }
    if changed_at.is_some_and(|c| (c - expected).abs() > period / 4) {
        problems.push("timed change late or early".to_string());
    }
    engine.set_group_volume("music", ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    // A fade of the group over one second: half way, about half the level; at the end, silence.
    let start = engine.now() + 0.3;
    engine.fade_group("music", Fade::linear(start, 1.0, 1.0, 0.0)).map_err(|e| e.to_string())?;
    let first = rec.sample_of(start).ok_or("no mapping")?;
    let run = join(&rec.record(1.6).await);
    let rate = ctx.rate as i64;
    let middle = rms(run.span(first + rate / 2 - 2400, first + rate / 2 + 2400)) / full;
    let end = rms(run.span(first + rate + 2400, first + rate + 7200)) / full;
    lines.push(format!("a linear group fade 1 -> 0 over 1 s: {middle:.3} of full half way, {end:.4} after it"));
    if (middle - 0.5).abs() > 0.05 || end > 0.01 {
        problems.push("fade".to_string());
    }
    stream.close();
    engine.set_group_volume("music", ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join(", ")) }))
}

/// A cross-fade between two streamed tracks (500 Hz and 441 Hz tones), equal power: each tone's level at the start,
/// the middle and the end.
pub async fn cross_fade(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let a = open(engine, "tone-a", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    let b = open(engine, "tone-b", TrackSource::Seekable("tone441-44k.ogg".to_string()), StreamOptions { volume: 0.0, ..StreamOptions::default() })?;
    wait_playing(&a, 5.0).await?;
    wait_playing(&b, 5.0).await?;
    web::sleep_ms(300.0).await;
    let start = engine.now() + 0.4;
    let (out, into) = cross_fades(start, 2.0, 1.0, 1.0);
    a.fade(out).map_err(|e| e.to_string())?;
    b.fade(into).map_err(|e| e.to_string())?;
    let first = rec.sample_of(start).ok_or("no mapping")?;
    let run = join(&rec.record(3.0).await);
    let rate = ctx.rate as i64;
    let window = |at: i64| run.span(at - 4800, at + 4800);
    let levels = |at: i64| (tone_level(window(at), 500.0, ctx.rate), tone_level(window(at), 441.0, ctx.rate));
    let (a0, b0) = levels(first - 6000);
    let (a1, b1) = levels(first + rate);
    let (a2, b2) = levels(first + 2 * rate + 6000);
    a.close();
    b.close();
    let full = a0.max(1e-9);
    verdict(
        b0 / full < 0.05 && (a1 / full - 0.707).abs() < 0.07 && (b1 / full - 0.707).abs() < 0.1 && a2 / full < 0.05 && (b2 / full - 1.0).abs() < 0.1,
        format!("levels of the 500 Hz / 441 Hz tones (of the first's full level): before {:.3}/{:.3}, half way {:.3}/{:.3} (equal power: 0.707 each), after {:.3}/{:.3}", a0 / full, b0 / full, a1 / full, b1 / full, a2 / full, b2 / full),
    )
}

/// Left-right pan of a stream, set and ramped.
pub async fn pan(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions { pan: -1.0, ..StreamOptions::default() })?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let left = join(&rec.record(0.4).await);
    let (l1, r1) = (rms(&left.left), rms(&left.right));
    stream.set_pan(ParamChange::Ramp { to: 1.0, duration: 0.5 }, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(800.0).await;
    let right = join(&rec.record(0.4).await);
    let (l2, r2) = (rms(&right.left), rms(&right.right));
    stream.close();
    verdict(r1 < l1 * 0.01 && l2 < r2 * 0.01, format!("pan -1: left {l1:.4}, right {r1:.5}; after a ramp to +1: left {l2:.5}, right {r2:.4}"))
}

/// Positional sound: the listener at the origin looking along -Z; a looping mono tone placed right, left, in front
/// near and far; the head-modelled mode too.
pub async fn positional(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    engine.set_listener(Listener::looking_at([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0])).map_err(|e| e.to_string())?;
    ensure_tone(engine, "pos-tone", 500.0, SoundOptions { spatial: Some(SpatialOptions::default()), volume: 0.5, ..SoundOptions::default() })?;
    let id = engine.play_with("pos-tone", engine.now(), PlayOptions { position: Some([3.0, 0.0, 0.0]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let measure = async |position: [f64; 3]| -> Result<(f64, f64), String> {
        engine.set_sound_position(id, position).map_err(|e| e.to_string())?;
        web::sleep_ms(150.0).await;
        let run = join(&rec.record(0.3).await);
        Ok((rms(&run.left), rms(&run.right)))
    };
    let right = measure([3.0, 0.0, 0.0]).await?;
    let left = measure([-3.0, 0.0, 0.0]).await?;
    let near = measure([0.0, 0.0, -1.0]).await?;
    let far = measure([0.0, 0.0, -6.0]).await?;
    engine.stop(id, engine.now());
    let mut hrtf_options = SpatialOptions::default();
    hrtf_options.quality = PanningQuality::HeadModelled;
    engine.set_sound_options("pos-tone", SoundOptions { spatial: Some(hrtf_options), volume: 0.5, looping: SoundLoop::Whole, ..SoundOptions::default() }).map_err(|e| e.to_string())?;
    let hrtf = engine.play_with("pos-tone", engine.now(), PlayOptions { position: Some([2.0, 0.0, -1.0]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let run = join(&rec.record(0.3).await);
    let head = (rms(&run.left), rms(&run.right));
    engine.stop(hrtf, engine.now());
    verdict(
        right.1 > right.0 * 3.0 && left.0 > left.1 * 3.0 && (near.0 - near.1).abs() < near.0 * 0.05 && near.0 > far.0 * 3.0 && head.1 > head.0,
        format!(
            "levels left/right: at +X {:.4}/{:.4}, at -X {:.4}/{:.4}, ahead at 1 m {:.4}/{:.4}, ahead at 6 m {:.4}/{:.4} (inverse distance: 1/6 expected beyond the 1 m reference); head-modelled at (2, 0, -1) {:.4}/{:.4}",
            right.0, right.1, left.0, left.1, near.0, near.1, far.0, far.1, head.0, head.1
        ),
    )
}

/// The browser's built-in effects on a sound and on a group, each measured.
pub async fn effects(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    ensure_effect(engine, "buzz", "buzz.flac", SoundOptions::default()).await?;
    // A low-pass filter, then a ramp of its frequency at an exact time: the 880 Hz harmonic against the 110 Hz one.
    let harmonic = |run: &super::capture::Run| {
        let s = &run.left[run.left.len() / 4..run.left.len() * 3 / 4];
        tone_level(s, 880.0, rate) / tone_level(s, 110.0, rate).max(1e-9)
    };
    let dry = engine.play("buzz", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let dry_ratio = harmonic(&join(&rec.record(0.6).await));
    engine.stop(dry, engine.now());
    web::sleep_ms(1200.0).await;
    let filtered = engine.play_with("buzz", engine.now(), PlayOptions { effects: Some(vec![Effect::Filter(Filter::new(FilterType::LowPass, 300.0))]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let low_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.set_sound_effect_param(filtered, 0, EffectParam::Frequency, ParamChange::Ramp { to: 8000.0, duration: 0.2 }, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let opened_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.stop(filtered, engine.now());
    lines.push(format!("low-pass 300 Hz on a 110 Hz buzz: 880 Hz harmonic at {:.3} of the fundamental (dry {:.3}); after a ramp of the cut-off to 8 kHz {:.3}", low_ratio, dry_ratio, opened_ratio));
    // A second-order low-pass at 300 Hz passes about (300/880)^2 = 0.12 of the 880 Hz harmonic.
    if !(low_ratio < dry_ratio * 0.2 && opened_ratio > dry_ratio * 0.7) {
        problems.push("filter".to_string());
    }
    // An echo on a click: repeats 0.25 s apart, each at the feedback's level.
    ensure_impulse(engine)?;
    web::sleep_ms(1200.0).await;
    let echo = Echo { delay: 0.25, feedback: 0.5, wet: 1.0, dry: 1.0, ..Echo::default() };
    let t = engine.now() + 0.3;
    engine.play_with(IMPULSE, t, PlayOptions { effects: Some(vec![Effect::Echo(echo)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let first = rec.sample_of(t).ok_or("no mapping")?;
    let run = join(&rec.record(1.5).await);
    let heard = onsets(&run.left, run.first, 0.05, 2000);
    let peaks: Vec<f32> = heard.iter().map(|s| run.span(*s, *s + 4).iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
    let delays: Vec<i64> = heard.iter().map(|s| s - first).collect();
    lines.push(format!("echo 0.25 s, feedback 0.5: clicks at {delays:?} samples from the start (0.25 s = {} samples), levels {peaks:.3?}", (0.25 * rate).round()));
    // The first repeat is exactly the delay; each repeat after it goes once more round the feedback loop, which in
    // Chrome adds one render quantum (128 samples) per round.
    let step = (0.25 * rate).round() as i64;
    if heard.len() < 3 || delays[1] != step || (delays[2] - 2 * step).abs() > 128 || (peaks[2] / peaks[1] - 0.5).abs() > 0.05 {
        problems.push("echo".to_string());
    }
    // A reverb from a generated impulse response (a second of decaying noise): a click gets a tail.
    let rate_u = rate as u32;
    let mut seed = 12345u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    let response: Vec<Vec<f32>> = (0..2).map(|_| (0..rate_u).map(|i| noise() * (-(i as f32) / rate as f32 * 6.0).exp()).collect()).collect();
    let reverb = Reverb { wet: 1.0, dry: 0.0, ..Reverb::new(ImpulseResponse::Samples { sample_rate: rate_u, channels: response }) };
    let t = engine.now() + 0.3;
    engine.play_with(IMPULSE, t, PlayOptions { effects: Some(vec![Effect::Reverb(reverb)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let first = rec.sample_of(t).ok_or("no mapping")?;
    let run = join(&rec.record(1.4).await);
    let tail = rms(run.span(first + (0.1 * rate) as i64, first + (0.5 * rate) as i64));
    let before = rms(run.span(first - (0.2 * rate) as i64, first - 100));
    lines.push(format!("reverb from a generated 1 s response: tail level {tail:.5} 0.1-0.5 s after a click (before it {before:.5})"));
    if tail < 0.001 || before > 0.0001 {
        problems.push("reverb".to_string());
    }
    // A compressor on a loud tone, and a distortion on a steady one.
    ensure_tone(engine, "fx-tone", 500.0, SoundOptions { volume: 1.0, ..SoundOptions::default() })?;
    let plain = engine.play("fx-tone", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let plain_run = join(&rec.record(0.3).await);
    engine.stop(plain, engine.now());
    let plain_level = rms(&plain_run.left);
    let plain_residual = sine_residual(&plain_run.left, 500.0, rate).0;
    web::sleep_ms(200.0).await;
    // The compressor narrows the difference between a loud and a quiet tone (the browser's compressor adds its
    // own make-up gain, so the levels themselves may rise).
    // (A copy's volume is applied after its effects, so the two levels are two sounds.)
    ensure_tone_at(engine, "fx-tone-quiet", 500.0, 0.05, SoundOptions::default())?;
    let quiet = engine.play("fx-tone-quiet", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let quiet_level = rms(&join(&rec.record(0.3).await).left);
    engine.stop(quiet, engine.now());
    web::sleep_ms(200.0).await;
    let compressor = Compressor { threshold_db: -40.0, ratio: 12.0, ..Compressor::default() };
    let mut squeezed_levels = Vec::new();
    for name in ["fx-tone", "fx-tone-quiet"] {
        let squeezed = engine.play_with(name, engine.now(), PlayOptions { effects: Some(vec![Effect::Compressor(compressor)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
        web::sleep_ms(500.0).await;
        squeezed_levels.push(rms(&join(&rec.record(0.3).await).left));
        engine.stop(squeezed, engine.now());
        web::sleep_ms(300.0).await;
    }
    let squeezed_level = squeezed_levels[0] / squeezed_levels[1].max(1e-9);
    let plain_ratio = plain_level / quiet_level.max(1e-9);
    let distortion = Distortion { amount: 1.0, wet: 1.0, dry: 0.0, ..Distortion::default() };
    let broken = engine.play_with("fx-tone", engine.now(), PlayOptions { effects: Some(vec![Effect::Distortion(distortion)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let broken_residual = sine_residual(&join(&rec.record(0.3).await).left, 500.0, rate).0;
    engine.set_sound_distortion(broken, 0, 0.0).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let mended_residual = sine_residual(&join(&rec.record(0.3).await).left, 500.0, rate).0;
    engine.stop(broken, engine.now());
    lines.push(format!("compressor (-40 dB, 12:1): a tone ten times louder than another comes out {squeezed_level:.2} times louder (without it {plain_ratio:.2}); distortion amount 1: largest sine residual {broken_residual:.4} against {plain_residual:.5} clean, {mended_residual:.4} after setting the amount to 0"));
    if squeezed_level > plain_ratio * 0.5 || broken_residual < plain_residual * 20.0 {
        problems.push("compressor or distortion".to_string());
    }
    // A chain on a group.
    engine.set_group_effects("fx", &[Effect::Filter(Filter::new(FilterType::LowPass, 300.0))]).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let grouped = engine.play_with("buzz", engine.now(), PlayOptions { group: Some("fx".to_string()), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let group_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.stop(grouped, engine.now());
    engine.set_group_effects("fx", &[]).map_err(|e| e.to_string())?;
    lines.push(format!("the same low-pass on the group \"fx\": 880 Hz harmonic at {group_ratio:.3} of the fundamental"));
    if group_ratio > dry_ratio * 0.2 {
        problems.push("group effects".to_string());
    }
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join(", ")) }))
}

/// The application's own samples: a finished block as a sound, a stream pushed piece by piece (a steady tone at
/// 44.1 kHz, resampled; its joins measured), and the processing hook.
pub async fn raw(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    // A block: a 440 Hz tone of a second.
    let block: Vec<f32> = (0..rate as usize).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.4).collect();
    engine.add_samples("synth-tone", SampleBlock::new(rate as u32, vec![block]).map_err(|e| e.to_string())?, SoundOptions::default()).map_err(|e| e.to_string())?;
    let id = engine.play("synth-tone", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let run = join(&rec.record(0.5).await);
    let block_frequency = super::capture::frequency(&run.left, rate);
    engine.stop(id, engine.now());
    web::sleep_ms(300.0).await;
    // A stream pushed piece by piece: 500 Hz at 44.1 kHz, a tenth of a second at a time, with a hook that halves it.
    let stream = engine.open_raw_stream("synth", 44_100, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    let calls = Rc::new(RefCell::new(0u32));
    let counted = calls.clone();
    stream.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        *counted.borrow_mut() += 1;
        for v in channels[0].iter_mut() {
            *v *= 0.5;
        }
    })));
    let feeding = Rc::new(RefCell::new(true));
    let (feeder, going) = (stream.clone(), feeding.clone());
    spawn_local(async move {
        let mut n: u64 = 0;
        while *going.borrow() {
            while feeder.wants_seconds() > 0.1 {
                let piece: Vec<f32> = (0..4410).map(|i| ((n + i) as f64 * 500.0 * std::f64::consts::TAU / 44_100.0).sin() as f32 * 0.5).collect();
                n += 4410;
                if feeder.push(vec![piece]).is_err() {
                    break;
                }
            }
            web::next_frame().await;
        }
        feeder.finish_input();
    });
    wait_for(5.0, || stream.state() == codebrix_audio::track::TrackState::Playing).await;
    web::sleep_ms(500.0).await;
    let blocks = rec.record(4.0).await;
    *feeding.borrow_mut() = false;
    let (largest, median, peak, _) = super::capture::sine_residual_parts(&blocks, 500.0, rate);
    web::sleep_ms(200.0).await;
    stream.close();
    // The hook halves 0.5: heard at 0.25 x the panner's 0.707.
    let expected_peak = 0.25 * std::f64::consts::FRAC_1_SQRT_2;
    verdict(
        (block_frequency - 440.0).abs() < 1.0 && largest < 0.005 && (peak - expected_peak).abs() < 0.01 && *calls.borrow() > 0,
        format!(
            "a block as a sound: {block_frequency:.2} Hz heard; a stream pushed in 0.1 s pieces at 44.1 kHz (resampled to {rate} Hz), 4 s recorded: largest sine residual {largest:.5} (median {median:.6}) - no seam at any join -, peak {peak:.4} after the hook halved it (expected {expected_peak:.4}), hook called {} times",
            calls.borrow()
        ),
    )
}

/// Analysis without a canvas: beats on the click track (two a second), levels and spectrum while music plays, the
/// same through the platform's sound provider.
pub async fn analysis(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let clicks = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&clicks, 5.0).await?;
    // Beats counted by their stamps (last_beat_at: every beat, exactly), and the one-frame flag as a page polling once
    // a frame sees it (a late frame can miss one).
    let mut stamps: Vec<f64> = Vec::new();
    let mut flags = 0;
    let mut was = false;
    let mut loudest = 0.0f32;
    let mut frames = 0;
    let until = web::now_ms() + 4000.0;
    while web::now_ms() < until {
        web::next_frame().await;
        if let Some(a) = engine.analysis(engine.now(), Some("clicks"), 0, 8) {
            if a.beat && !was {
                flags += 1;
            }
            was = a.beat;
            if let Some(b) = a.last_beat_at {
                if stamps.last().is_none_or(|l| (l - b).abs() > 0.05) {
                    stamps.push(b);
                }
            }
            loudest = loudest.max(a.loudness);
            frames += 1;
        }
    }
    clicks.close();
    // The first stamp seen may be of a beat before the poll began.
    let beats = stamps.len();
    let music = open(engine, "music", TrackSource::Seekable("music.ogg".to_string()), StreamOptions { start_at: 15.0, ..StreamOptions::default() })?;
    wait_playing(&music, 5.0).await?;
    web::sleep_ms(500.0).await;
    let at = engine.now() + 0.02;
    let everything = engine.analysis(at, None, 64, 16);
    let provider = audio_provider().and_then(|p| p.analysis(at, &codebrix_webplatform::timeline::AnalysisRequest { source: None, waveform_samples: 64, spectrum_bands: 16 }));
    music.close();
    let (Some(e), Some(p)) = (everything, provider) else {
        return Err("no analysis for everything heard".to_string());
    };
    let bands = e.spectrum.iter().filter(|v| **v > 0.05).count();
    verdict(
        (7..=9).contains(&beats) && flags + 2 >= beats && e.loudness > 0.1 && bands >= 4 && e.waveform.len() == 64 && (p.loudness - e.loudness).abs() < 1e-6,
        format!("click track (2 clicks a second): {beats} beats stamped in 4 s ({flags} seen by the one-frame flag) over {frames} frames, loudness up to {loudest:.3}; music at 00:15: loudness {:.3}, {bands} of 16 spectrum bands above 0.05, waveform of {} samples; the platform's sound provider gives the same", e.loudness, e.waveform.len()),
    )
}
