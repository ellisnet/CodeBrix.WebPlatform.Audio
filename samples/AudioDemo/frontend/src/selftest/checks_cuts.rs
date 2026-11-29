//! Cuts without a click: every way the engine cuts sound that is sounding (and every way it brings it back), recorded
//! on a steady 500 Hz tone and measured as the largest sample-to-sample step of the recording against the tone's own
//! largest step. A cut at a sample that is not 0 is a step of up to the tone's whole level (about fifteen times its
//! own largest step at 500 Hz); a faded cut adds almost nothing to the tone's own step.

use codebrix_audio::browser::{AudioEngine, AudioStatus, PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::mixing::{CopyLimit, WhenFull};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::raw::SampleBlock;

use super::capture::{rms, Block};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::TrackSource;
use crate::web;

/// A cut may make the recording's largest step at most this many times the tone's own largest step.
pub const STEP_LIMIT: f64 = 2.0;

/// The tone's frequency.
const TONE: f64 = 500.0;

/// The recording split into runs of samples that follow each other (split where the page missed a block or the
/// context was suspended): the sample number of each run's first sample, and its left channel.
pub fn runs(blocks: &[Block]) -> Vec<(i64, Vec<f32>)> {
    let mut found: Vec<(i64, Vec<f32>)> = Vec::new();
    for block in blocks {
        match found.last_mut() {
            Some((first, samples)) if *first + samples.len() as i64 == block.first => samples.extend_from_slice(&block.left),
            _ => found.push((block.first, block.left.clone())),
        }
    }
    found
}

/// The largest sample-to-sample step INSIDE each recorded block, and the sample number where it is. What the recorder
/// guarantees is a block's own samples: between two blocks its times can be off (a block of the wrong moment joined to
/// the one before would read as a step). A cut lies inside a block but for one sample in 4096.
pub fn largest_step_in_blocks(blocks: &[Block]) -> (f64, i64) {
    let runs: Vec<(i64, Vec<f32>)> = blocks.iter().map(|b| (b.first, b.left.clone())).collect();
    largest_step(&runs)
}

/// The largest sample-to-sample step inside the runs, and the sample number where it is.
pub fn largest_step(runs: &[(i64, Vec<f32>)]) -> (f64, i64) {
    let mut worst = (0.0f64, 0i64);
    for (first, samples) in runs {
        for (k, pair) in samples.windows(2).enumerate() {
            let step = (pair[1] - pair[0]).abs() as f64;
            if step > worst.0 {
                worst = (step, first + k as i64 + 1);
            }
        }
    }
    worst
}

/// The tone's own largest step: that of the first 4096 samples recorded (the steady tone before the cut).
fn own_step(blocks: &[Block]) -> f64 {
    blocks.first().map_or(0.0, |b| b.left.windows(2).map(|w| (w[1] - w[0]).abs() as f64).fold(0.0, f64::max))
}

/// A looping 500 Hz sound of peak 0.5 (a whole number of periods, so the loop has no seam).
fn tone_sound(engine: &AudioEngine, name: &str, options: SoundOptions) -> Result<(), String> {
    let rate = engine.sample_rate();
    let length = (TONE as f32 * rate / TONE as f32).round() as usize;
    let tone: Vec<f32> = (0..length).map(|i| (i as f64 * TONE * std::f64::consts::TAU / rate as f64).sin() as f32 * 0.5).collect();
    let block = SampleBlock::new(rate as u32, vec![tone]).map_err(|e| e.to_string())?;
    engine.add_samples(name, block, SoundOptions { looping: SoundLoop::Whole, ..options }).map(|_| ()).map_err(|e| e.to_string())
}

/// What one cut gave: its name, the ratio of the largest step to the tone's own, the level at the end (0 after a
/// stop), and a note.
struct Cut {
    name: &'static str,
    ratio: f64,
    own: f64,
    after: f64,
    note: String,
}

impl Cut {
    fn line(&self) -> String {
        format!("{}: largest step {:.2}x the tone's own ({:.4}), level at the end {:.4}{}", self.name, self.ratio, self.own, self.after, self.note)
    }
}

/// Measures one recording: the largest step against the tone's own (where it lies against `call`, the context
/// sample when the cut was asked for, and the samples around it), and the level of its last 0.1 s.
fn measure(name: &'static str, blocks: &[Block], rate: f64, call: i64, note: String) -> Cut {
    let own = own_step(blocks);
    let all = runs(blocks);
    let (largest, at) = largest_step_in_blocks(blocks);
    let around: Vec<String> = all
        .iter()
        .find(|(first, samples)| at >= *first && at < first + samples.len() as i64)
        .map(|(first, samples)| {
            let k = (at - first) as usize;
            samples[k.saturating_sub(3)..(k + 3).min(samples.len())].iter().map(|v| format!("{v:.3}")).collect()
        })
        .unwrap_or_default();
    let runs_note = if all.len() > 1 { format!(", {} runs", all.len()) } else { String::new() };
    let note = format!("{note}, the largest step {:+.1} ms from the call [{}]{runs_note}", (at - call) as f64 / rate * 1000.0, around.join(" "));
    let tail: Vec<f32> = all.last().map(|(_, s)| s[s.len().saturating_sub((0.1 * rate) as usize)..].to_vec()).unwrap_or_default();
    Cut { name, ratio: if own > 0.0 { largest / own } else { f64::INFINITY }, own, after: rms(&tail), note }
}

/// Every cut and return of loaded sounds and streams (pause and resume, stop, release, the copy limit, a timeline
/// seek, a stream's stop and close, a rate of 0 and back, stop_all) on a steady tone: no step larger than
/// [`STEP_LIMIT`] times the tone's own; a paused timeline stands still; a stopped sound is silent afterwards.
pub async fn cuts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let mut cuts: Vec<Cut> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    tone_sound(engine, "cut-tone", SoundOptions::default())?;
    tone_sound(engine, "cut-tone-one", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 1, when_full: WhenFull::StopOldest }), ..SoundOptions::default() })?;

    // Pause and resume, a stream and a loaded sound (each its own run): the timeline must stand still meanwhile.
    for stream_kind in [true, false] {
        let stream = if stream_kind { Some(open(engine, "cut-stream", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?) } else { None };
        let sound = if stream_kind { None } else { Some(engine.play("cut-tone", engine.now()).map_err(|e| e.to_string())?) };
        if let Some(s) = &stream {
            wait_playing(s, 5.0).await?;
        }
        web::sleep_ms(400.0).await;
        rec.begin();
        web::sleep_ms(250.0).await;
        let call = (engine.audio_context().current_time() * rate).round() as i64;
        engine.pause();
        web::sleep_ms(300.0).await;
        let (n0, s0) = (engine.now(), engine.status());
        web::sleep_ms(400.0).await;
        let n1 = engine.now();
        engine.resume();
        web::sleep_ms(500.0).await;
        let blocks = rec.take();
        let still = (n1 - n0).abs() < 1e-9;
        if !still || s0 != AudioStatus::Paused {
            problems.push(format!("{} pause: status {s0:?}, the timeline moved {:.6} s while paused", if stream_kind { "stream" } else { "sound" }, n1 - n0));
        }
        let cut = measure(if stream_kind { "stream pause/resume" } else { "sound pause/resume" }, &blocks, rate, call, format!(", the timeline moved {:.3} ms while paused", (n1 - n0) * 1000.0));
        // The tone goes on after the resume: its level at the end is the tone's.
        if cut.after < 0.05 {
            problems.push(format!("{}: no tone after the resume", cut.name));
        }
        cuts.push(cut);
        if let Some(s) = stream {
            s.close();
        }
        if let Some(id) = sound {
            engine.stop(id, engine.now());
        }
        web::sleep_ms(300.0).await;
    }

    // Stop of a copy; release of a loaded sound while it plays; the copy limit stopping the oldest.
    for (name, how) in [("sound stop", 0), ("release while playing", 1), ("copy limit stops the oldest", 2)] {
        let sound = if how == 2 { "cut-tone-one" } else { "cut-tone" };
        if engine.sound_info(sound).is_none() {
            tone_sound(engine, sound, SoundOptions::default())?;
        }
        let id = engine.play(sound, engine.now()).map_err(|e| e.to_string())?;
        web::sleep_ms(400.0).await;
        rec.begin();
        web::sleep_ms(250.0).await;
        let call = (engine.audio_context().current_time() * rate).round() as i64;
        match how {
            0 => engine.stop(id, engine.now()),
            1 => {
                engine.release_sound(sound);
            }
            _ => {
                // A second copy (silent, so that only the first one's end is heard) makes the limit stop the first.
                let second = engine.play_with(sound, engine.now(), PlayOptions { volume: Some(0.0), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
                web::sleep_ms(400.0).await;
                engine.stop(second, engine.now());
            }
        }
        web::sleep_ms(400.0).await;
        let blocks = rec.take();
        let cut = measure(name, &blocks, rate, call, String::new());
        if cut.after > 0.001 {
            problems.push(format!("{name}: still sounding ({:.4})", cut.after));
        }
        cuts.push(cut);
        engine.stop(id, engine.now());
        web::sleep_ms(300.0).await;
    }
    tone_sound(engine, "cut-tone", SoundOptions::default())?;

    // A timeline seek (the stream's old position out, the new one in); a stream's stop; its close; a rate of 0 and
    // back; stop_all() on a sound and a stream together.
    for (name, how) in [("timeline seek", 0), ("stream stop", 1), ("stream close", 2), ("rate 0 and back", 3), ("stop_all", 4)] {
        let stream = open(engine, "cut-stream", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
        wait_playing(&stream, 5.0).await?;
        let sound = if how == 4 { Some(engine.play_with("cut-tone", engine.now(), PlayOptions { volume: Some(0.5), ..PlayOptions::default() }).map_err(|e| e.to_string())?) } else { None };
        web::sleep_ms(400.0).await;
        rec.begin();
        web::sleep_ms(250.0).await;
        let seeks = engine.seek_count();
        let call = (engine.audio_context().current_time() * rate).round() as i64;
        let mut note = String::new();
        let mut rejoin_events = Vec::new();
        let mut rejoin = String::new();
        let mut target = 0.0;
        match how {
            0 => {
                target = engine.now() + 3.0;
                engine.seek(target);
                rejoin_events = wait_playing(&stream, 3.0).await.unwrap_or_default();
                rejoin = format!("; at the rejoin {:.3} s decoded ahead, {} requests so far", stream.queued_ahead(), stream.requests_made());
                web::sleep_ms(300.0).await;
            }
            1 => stream.stop(engine.now()),
            2 => stream.close(),
            3 => {
                engine.set_rate(0.0);
                web::sleep_ms(400.0).await;
                engine.set_rate(1.0);
                web::sleep_ms(300.0).await;
            }
            _ => {
                let stopped = engine.stop_all();
                note = format!(", stop_all() stopped {stopped}");
            }
        }
        web::sleep_ms(400.0).await;
        let blocks = rec.take();
        if how == 0 {
            // A stream that runs dry after the seek stops where its samples end (an underrun is not de-clicked):
            // its events say whether it did.
            rejoin_events.extend(stream.take_events());
            let underruns = rejoin_events.iter().filter(|e| matches!(e, codebrix_audio::track::TrackEvent::Underrun { .. })).count();
            let when: Vec<String> = rejoin_events
                .iter()
                .filter_map(|e| match e {
                    codebrix_audio::track::TrackEvent::Underrun { at } => Some(format!("underrun {:+.1} ms", (at - target) * 1000.0)),
                    codebrix_audio::track::TrackEvent::Recovered { skipped } => Some(format!("recovered skipping {:.1} ms", skipped * 1000.0)),
                    _ => None,
                })
                .collect();
            note = format!(", seek count {} -> {}, underruns after it {underruns} [{}] (against the seek's target time){rejoin}", seeks, engine.seek_count(), when.join(", "));
        }
        let cut = measure(name, &blocks, rate, call, note);
        let returns = matches!(how, 0 | 3);
        if returns && cut.after < 0.05 {
            problems.push(format!("{name}: no tone after the return"));
        }
        if !returns && cut.after > 0.001 {
            problems.push(format!("{name}: still sounding ({:.4})", cut.after));
        }
        cuts.push(cut);
        stream.close();
        if let Some(id) = sound {
            engine.stop(id, engine.now());
        }
        web::sleep_ms(300.0).await;
    }
    for cut in &cuts {
        if cut.ratio > STEP_LIMIT {
            problems.push(format!("{}: a step {:.2}x the tone's own", cut.name, cut.ratio));
        }
    }
    let lines: Vec<String> = cuts.iter().map(Cut::line).collect();
    verdict(
        problems.is_empty(),
        format!("limit {STEP_LIMIT}x the tone's own largest step; {}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }),
    )
}

/// The page hidden and shown again (with &hide; the default: the sound pauses with the picture) on a steady
/// streamed tone: the cut and the return without a step.
pub async fn hidden_cut(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    if web::query_value("when-hidden").as_deref() == Some("keep-playing") {
        // The sound goes on while hidden: there is no cut. (Nor could the recorder judge one: its processor runs on
        // the page's main thread, which the browser throttles while the page is hidden.)
        return Ok("mode keep playing: no cut while hidden (the sound goes on; the page hidden check measures it)".to_string());
    }
    let rec = ctx.rec()?;
    let stream = open(engine, "cut-stream", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(400.0).await;
    rec.begin();
    web::sleep_ms(250.0).await;
    let call = (engine.audio_context().current_time() * ctx.rate).round() as i64;
    web::console_log("ACTION hide");
    let hidden = wait_for(10.0, || web::window().document().is_some_and(|d| d.hidden())).await;
    web::sleep_ms(1500.0).await;
    web::console_log("ACTION show");
    let visible = wait_for(10.0, || web::window().document().is_some_and(|d| !d.hidden())).await;
    wait_for(5.0, || engine.status() == AudioStatus::Running).await;
    web::sleep_ms(600.0).await;
    let blocks = rec.take();
    stream.close();
    let cut = measure("page hidden and shown", &blocks, ctx.rate, call, String::new());
    verdict(hidden && visible && cut.ratio <= STEP_LIMIT && cut.after > 0.05, format!("hidden {hidden}, visible again {visible}; {} (limit {STEP_LIMIT}x)", cut.line()))
}
