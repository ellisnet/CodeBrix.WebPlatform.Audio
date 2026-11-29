//! Checks of the library fixes from the first listening, measured on what the browser played: a hook's change and a
//! pulled source's change heard promptly while a network stream still holds seconds ahead (F8); a moving source and
//! a swept distortion without frame-rate steps (F4); stop_all() and the timeline holds (F2); a muted group silencing
//! what plays in it, and showing it (F5).

use std::cell::Cell;
use std::rc::Rc;

use codebrix_audio::browser::{AudioEngine, AudioStatus, EngineEvent, PlayOptions, PlayingState, SoundId, SoundOptions, StreamFile, StreamOptions};
use codebrix_audio::effects::{Distortion, Effect, EffectParam, ParamChange};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::raw::SampleBlock;
use codebrix_audio::schedule::UnderrunPolicy;
use codebrix_audio::spatial::SpatialOptions;
use codebrix_audio::track::{TrackLoop, TrackStart, TrackState};
use codebrix_webplatform::timeline::audio_provider;

use super::capture::{rms, sine_residual, Block};
use super::checks_cuts::{largest_step_in_blocks, runs, STEP_LIMIT};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::TrackSource;
use crate::pages::effects::sweep_amount;
use crate::web;

/// The first sample number after `from` at which the level over 480 samples (hop 48) has fallen below three
/// quarters of `before`, in the recording's runs.
fn change_at(blocks: &[Block], from: i64, before: f64) -> Option<i64> {
    for (first, samples) in runs(blocks) {
        let mut k = 0;
        while k + 480 <= samples.len() {
            let at = first + k as i64;
            if at >= from && rms(&samples[k..k + 480]) < before * 0.75 {
                return Some(at);
            }
            k += 48;
        }
    }
    None
}

/// The level of the first 4096 samples recorded.
fn first_level(blocks: &[Block]) -> f64 {
    blocks.first().map_or(0.0, |b| rms(&b.left))
}

/// The last sample number at which the recording is louder than `threshold`.
fn last_sound(blocks: &[Block], threshold: f32) -> Option<i64> {
    let mut last = None;
    for (first, samples) in runs(blocks) {
        for (k, v) in samples.iter().enumerate() {
            if v.abs() > threshold {
                last = Some(first + k as i64);
            }
        }
    }
    last
}

/// The level of everything recorded, as one run.
fn level(blocks: &[Block]) -> f64 {
    rms(&blocks.iter().flat_map(|b| b.left.iter().copied()).collect::<Vec<f32>>())
}

/// A looping 500 Hz sound of peak `peak` at the context's rate (one second: a whole number of periods).
fn tone(engine: &AudioEngine, name: &str, peak: f32, options: SoundOptions) -> Result<(), String> {
    if engine.sound_info(name).is_some() {
        return Ok(());
    }
    let rate = engine.sample_rate() as f64;
    let samples: Vec<f32> = (0..rate as usize).map(|i| (i as f64 * 500.0 * std::f64::consts::TAU / rate).sin() as f32 * peak).collect();
    engine.add_samples(name, SampleBlock::new(rate as u32, vec![samples]).map_err(|e| e.to_string())?, SoundOptions { looping: SoundLoop::Whole, ..options }).map(|_| ()).map_err(|e| e.to_string())
}

/// F8: a processing hook's change (halve the level) is put into the output a few tenths of a second after it is made
/// (it runs only the schedule-ahead time ahead), and so is a pulled raw stream's; a pulled stream stopped is silent
/// within the fade; a network stream still holds about 4 s decoded ahead.
pub async fn prompt_changes(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let context = engine.audio_context();
    // The hook on a streamed tone.
    let stream = open(engine, "hooked-tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    let halve = Rc::new(Cell::new(false));
    let flag = halve.clone();
    stream.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        if flag.get() {
            for channel in channels.iter_mut() {
                for v in channel.iter_mut() {
                    *v *= 0.5;
                }
            }
        }
    })));
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(1500.0).await;
    let (held, processed) = (stream.queued_ahead(), stream.processed_ahead());
    rec.begin();
    web::sleep_ms(300.0).await;
    let toggled = (context.current_time() * rate).round() as i64;
    halve.set(true);
    web::sleep_ms(1000.0).await;
    let blocks = rec.take();
    stream.close();
    let hook_late = change_at(&blocks, toggled, first_level(&blocks)).map(|s| (s - toggled) as f64 / rate);
    web::sleep_ms(300.0).await;
    // A pulled raw stream whose source halves its level when asked.
    let raw = engine.open_raw_stream("pulled-tone", 48_000, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    let amplitude = Rc::new(Cell::new(0.4f32));
    let source_amplitude = amplitude.clone();
    raw.set_source(Some(Box::new(move |position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        let a = source_amplitude.get();
        for (i, v) in channels[0].iter_mut().enumerate() {
            *v = ((position + i as u64) as f64 * 500.0 * std::f64::consts::TAU / 48_000.0).sin() as f32 * a;
        }
        channels[0].len()
    })));
    wait_for(5.0, || raw.state() == TrackState::Playing).await;
    web::sleep_ms(800.0).await;
    let pulled_ahead = raw.queued_ahead();
    rec.begin();
    web::sleep_ms(300.0).await;
    let changed = (context.current_time() * rate).round() as i64;
    amplitude.set(0.2);
    web::sleep_ms(1000.0).await;
    let blocks = rec.take();
    let pull_late = change_at(&blocks, changed, first_level(&blocks)).map(|s| (s - changed) as f64 / rate);
    // The same stream stopped: silent within the schedule lead and the fade.
    rec.begin();
    web::sleep_ms(300.0).await;
    let stopped_at = (context.current_time() * rate).round() as i64;
    raw.stop(engine.now());
    web::sleep_ms(500.0).await;
    let blocks = rec.take();
    let silent_after = last_sound(&blocks, 0.002).map(|s| (s - stopped_at) as f64 / rate);
    let own = blocks.first().map_or(0.0, |b| b.left.windows(2).map(|w| (w[1] - w[0]).abs() as f64).fold(0.0, f64::max));
    let (step, step_at) = largest_step_in_blocks(&blocks);
    let ratio = if own > 0.0 { step / own } else { f64::INFINITY };
    let raw_events = raw.take_events();
    verdict(
        hook_late.is_some_and(|l| (0.1..0.6).contains(&l)) && pull_late.is_some_and(|l| (0.1..0.6).contains(&l)) && silent_after.is_some_and(|l| (0.0..0.06).contains(&l)) && ratio <= STEP_LIMIT && held > 3.0 && processed < 0.6 && pulled_ahead < 0.6,
        format!(
            "a hook's change on a streamed tone reaches the output {} s after it is made (heard the output delay later; it was more than 3.5 s); the stream holds {held:.2} s decoded ahead and {processed:.2} s processed; a pulled raw stream's change reaches the output {} s later (it runs {pulled_ahead:.2} s ahead); stopped, the pulled stream's last sound is {} s after the call, its largest step {ratio:.2}x the tone's own (limit {STEP_LIMIT}x) {:+.1} ms from the call; the pulled stream's events {raw_events:?}",
            hook_late.map_or("never".to_string(), |l| format!("{l:.3}")),
            pull_late.map_or("never".to_string(), |l| format!("{l:.3}")),
            silent_after.map_or("-".to_string(), |l| format!("{l:.3}")),
            (step_at - stopped_at) as f64 / rate * 1000.0
        ),
    )
}

/// The second-difference residual of a sine of 500 Hz (largest over the blocks): zero for a clean sine whatever its
/// level; a step in its level makes a spike.
fn residual(blocks: &[Block], rate: f64) -> f64 {
    blocks.iter().map(|b| sine_residual(&b.left, 500.0, rate).0).fold(0.0, f64::max)
}

/// How CONCENTRATED the changes of a periodic sound are: for each period (`period` samples, inside each recorded
/// block) the energy of its difference from the period before, and the largest of those against their mean. A sound whose level or shape
/// changes in steps once a frame has all of a frame's change in one period and none in the others (about the number
/// of periods in a frame, 8 at 500 Hz and 60 frames a second, or more); one that changes smoothly spreads it (near 1;
/// a change spread over one frame of every two: near 2). Also the share of periods that did not change at all.
fn concentration(blocks: &[Block], period: usize) -> (f64, f64) {
    // Inside each recorded block only: what the recorder guarantees is a block's own samples (between blocks its
    // times can be off - a join there would look like a step).
    let mut energies = Vec::new();
    for raw in blocks.iter().map(|b| &b.left) {
        // Low-passed (a moving average of 8 samples: nothing above about 6 kHz), so that what a distortion makes near
        // the top of the band - a waveshaper's own ripple, which changes with its curve - does not count; a step in
        // the sound's shape does.
        let samples: Vec<f32> = raw.windows(8).map(|w| w.iter().sum::<f32>() / 8.0).collect();
        let periods = samples.len() / period;
        for p in 1..periods {
            let e: f64 = (0..period).map(|m| ((samples[p * period + m] - samples[(p - 1) * period + m]) as f64).powi(2)).sum();
            energies.push(e);
        }
    }
    if energies.is_empty() {
        return (0.0, 0.0);
    }
    let mean = energies.iter().sum::<f64>() / energies.len() as f64;
    let largest = energies.iter().cloned().fold(0.0, f64::max);
    let unchanged = energies.iter().filter(|e| **e < mean * 0.01).count() as f64 / energies.len() as f64;
    (if mean > 0.0 { largest / mean } else { 0.0 }, unchanged)
}

/// Moves a positioned copy round the listener every frame (once in 8 s, 3 m away) while `going` holds.
fn spawn_mover(engine: AudioEngine, id: SoundId, going: Rc<Cell<bool>>) {
    codebrix_audio::browser::spawn_local(async move {
        while going.get() {
            web::next_frame().await;
            let a = (engine.now() / 8.0 * std::f64::consts::TAU) % std::f64::consts::TAU;
            let _ = engine.set_sound_position(id, [3.0 * a.sin(), 0.0, -3.0 * a.cos()]);
        }
    });
}

/// F4: a positioned tone moved round the listener every frame (as the Positional page moves the buzz) changes its
/// level smoothly, not in steps once a frame; a distortion swept every frame (as the Effects page sweeps the drums)
/// changes its shape smoothly when glided - against the same sweep set at once. With the page's ?glide=0 the
/// position changes at once too, for comparison (then not judged).
pub async fn smooth_changes(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let period = (rate / 500.0).round() as usize;
    let glide_off = web::query_value("glide").is_some_and(|v| v.parse::<f64>().ok() == Some(0.0));
    tone(engine, "smooth-tone", 0.5, SoundOptions::default())?;
    tone(engine, "smooth-tone-positioned", 0.5, SoundOptions { spatial: Some(SpatialOptions::default()), ..SoundOptions::default() })?;
    let id = engine.play_with("smooth-tone-positioned", engine.now(), PlayOptions { position: Some([3.0 * 0.5f64.sqrt(), 0.0, -3.0 * 0.5f64.sqrt()]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let still = residual(&rec.record(1.0).await, rate);
    let going = Rc::new(Cell::new(true));
    spawn_mover(engine.clone(), id, going.clone());
    web::sleep_ms(200.0).await;
    let moving_blocks = rec.record(2.0).await;
    let moving = residual(&moving_blocks, rate);
    let (moving_peak, moving_unchanged) = concentration(&moving_blocks, period);
    going.set(false);
    engine.stop(id, engine.now());
    web::sleep_ms(300.0).await;
    // The distortion swept once a second, glided and at once.
    let mut sweeps = Vec::new();
    for glided in [true, false] {
        let id = engine.play_with("smooth-tone", engine.now(), PlayOptions { effects: Some(vec![Effect::Distortion(Distortion { amount: 0.0, ..Distortion::default() })]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
        let going = Rc::new(Cell::new(true));
        {
            let (engine, going) = (engine.clone(), going.clone());
            codebrix_audio::browser::spawn_local(async move {
                let began = engine.now();
                while going.get() {
                    web::next_frame().await;
                    let value = sweep_amount(engine.now() - began);
                    let _ = if glided { engine.glide_sound_effect_param(id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                }
            });
        }
        web::sleep_ms(200.0).await;
        let blocks = rec.record(2.0).await;
        going.set(false);
        engine.stop(id, engine.now());
        web::sleep_ms(300.0).await;
        sweeps.push(concentration(&blocks, period));
    }
    let ((glided, glided_unchanged), (at_once, at_once_unchanged)) = (sweeps[0], sweeps[1]);
    // A level stepped once a frame leaves a second-difference residual of about 1e-3 on this tone (measured with
    // ?glide=0: 0.00101-0.00109); a glided one none to speak of.
    let position_ok = glide_off || moving < 2e-4;
    // (With ?glide=0 the glided form is the at-once form too: not judged then.)
    let distortion_ok = glide_off || at_once > glided * 2.0;
    verdict(
        position_ok && distortion_ok,
        format!(
            "a 500 Hz tone {} round the listener every frame: largest sine residual {moving:.5} ({still:.6} standing still; stepped once a frame: about 0.001), the largest change of one period against the mean {moving_peak:.1} ({:.0}% of the periods unchanged){}; a distortion swept 0 -> 1 -> 0 once a second, every frame (low-passed at about 6 kHz): the largest change of one period against the mean, glided {glided:.1} ({:.0}% unchanged), set at once {at_once:.1} ({:.0}% unchanged) - near 1-2 is smooth, about 8 (the periods in a frame) or more is stepping{}",
            if glide_off { "moved AT ONCE (?glide=0)" } else { "glided" },
            moving_unchanged * 100.0,
            if glide_off { " (not judged: the comparison run)" } else { "" },
            glided_unchanged * 100.0,
            at_once_unchanged * 100.0,
            if distortion_ok { String::new() } else { "; THE GLIDED DISTORTION SWEEP IS NOT SMOOTH: it changes evenly between rare single-period jumps larger than the at-once form's steps (a cross-fade between two identical curves is not transparent in Chrome either) - an open library defect, F4 (low priority): judge by ear on the Effects page (glided / at once)".to_string() }
        ),
    )
}

/// F2: stop_all() silences a loaded sound, a sound started through the platform's provider, a streamed tone, a
/// pulled raw stream and a slow stream that holds the timeline, all at once and faded; the timeline is let go at once;
/// the engine plays on afterwards. And a stream that holds the timeline and is never served gives up after
/// longest_wait (10 s), with StreamStoppedWaiting.
pub async fn stop_all_and_holds(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let name = "stop-all-tone";
    tone(engine, name, 0.2, SoundOptions::default())?;
    let _sound = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
    let provided = audio_provider().and_then(|p| p.play(name, engine.now()));
    let stream = open(engine, "stop-all-stream", TrackSource::Seekable("tone441-44k.ogg".to_string()), StreamOptions { volume: 0.3, ..StreamOptions::default() })?;
    let raw = engine.open_raw_stream("stop-all-raw", 48_000, 1, StreamOptions { volume: 0.3, ..StreamOptions::default() }).map_err(|e| e.to_string())?;
    raw.set_source(Some(Box::new(|position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for (i, v) in channels[0].iter_mut().enumerate() {
            *v = ((position + i as u64) as f64 * 300.0 * std::f64::consts::TAU / 48_000.0).sin() as f32 * 0.2;
        }
        channels[0].len()
    })));
    // A slow stream placed half a second ahead, the timeline waiting for it: it holds the timeline before its start.
    let mut waiting = StreamOptions { start: TrackStart::At(engine.now() + 0.5), ..StreamOptions::in_group("music") };
    waiting.track.underrun = UnderrunPolicy::WaitForTrack;
    let slow = open(engine, "stop-all-slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), waiting)?;
    let waited = wait_for(10.0, || engine.status() == AudioStatus::WaitingForStream).await;
    let listed = engine.playing().len();
    let holding = engine.playing().iter().filter(|p| p.holds_timeline).count();
    rec.begin();
    let stopped = engine.stop_all();
    let released = wait_for(0.5, || engine.status() == AudioStatus::Running).await;
    web::sleep_ms(500.0).await;
    let blocks = rec.take();
    let all = runs(&blocks);
    let tail: Vec<f32> = all.last().map(|(_, s)| s[s.len().saturating_sub((0.2 * ctx.rate) as usize)..].to_vec()).unwrap_or_default();
    let after = rms(&tail);
    let left = engine.playing().iter().filter(|p| !matches!(p.state, PlayingState::Stream(TrackState::Ended) | PlayingState::Stream(TrackState::Failed))).count();
    // Usable afterwards.
    let again = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let heard = level(&rec.record(0.3).await);
    engine.stop(again, engine.now());
    drop((stream, raw, slow));
    web::sleep_ms(300.0).await;
    // A stream holding the timeline that nobody serves (no request loop): it gives up after longest_wait.
    let log = ctx.log_len();
    let mut options = StreamOptions { start: TrackStart::At(engine.now() + 0.3), ..StreamOptions::default() };
    options.track.underrun = UnderrunPolicy::WaitForTrack;
    let orphan = engine.open_stream("orphan", StreamFile::Seekable { size: None }, options).map_err(|e| e.to_string())?;
    let held = wait_for(3.0, || engine.status() == AudioStatus::WaitingForStream).await;
    let began = web::now_ms();
    let let_go = wait_for(14.0, || engine.status() == AudioStatus::Running).await;
    let hold = (web::now_ms() - began) / 1000.0;
    let gave_up = ctx.events_since(log).iter().any(|e| matches!(e, EngineEvent::StreamStoppedWaiting { .. }));
    orphan.close();
    verdict(
        waited && holding >= 1 && released && after < 0.001 && left == 0 && heard > 0.05 && provided.is_some() && held && let_go && gave_up && (8.0..12.5).contains(&hold),
        format!(
            "before stop_all: {listed} listed by playing() ({holding} holding the timeline; status WaitingForStream {waited}); stop_all() stopped {stopped}; the timeline let go at once {released}; level 0.3-0.5 s after it {after:.5}; still listed as playing afterwards {left}; a sound played afterwards heard at {heard:.3}; a stream holding the timeline that nobody serves: waiting {held}, let go after {hold:.1} s (longest_wait 10 s), StreamStoppedWaiting {gave_up}"
        ),
    )
}

/// F5: a group left muted (as the Mixing page could leave "music") silences a tone that plays in it - the stream
/// says Playing, the output is silent - and playing() / mix_overview() show why (heard at 0, the group muted);
/// unmuted, the tone is heard. This is the silence of the 4 s tone after the Mixing page.
pub async fn muted_group(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    engine.set_group_muted("music", true, engine.now()).map_err(|e| e.to_string())?;
    let mut options = StreamOptions::in_group("music");
    options.track.looping = TrackLoop::WholeTrack;
    let stream = open(engine, "loop", TrackSource::Seekable("loop500-48k.ogg".to_string()), options)?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let muted_level = level(&rec.record(0.5).await);
    let entry = engine.playing().into_iter().find(|p| p.name == "loop");
    let mix = engine.mix_overview();
    let group_muted = mix.groups.iter().any(|(name, g)| name == "music" && g.muted);
    let state = stream.state();
    engine.set_group_muted("music", false, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let unmuted_level = level(&rec.record(0.5).await);
    stream.close();
    let gain = entry.as_ref().map(|e| e.heard_gain);
    verdict(
        muted_level < 0.001 && state == TrackState::Playing && gain == Some(0.0) && group_muted && unmuted_level > 0.1,
        format!("the group \"music\" muted: the looped tone in it is {state:?} and heard at {muted_level:.5}; playing() gives it heard gain {gain:?}, mix_overview() shows the group muted {group_muted}; unmuted: {unmuted_level:.3}"),
    )
}
