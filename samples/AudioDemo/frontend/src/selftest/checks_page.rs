//! Checks of what the pages were changed for after the first listening: the buzz made for looping (no hole at the
//! wrap), the three analysis sources with music and drums playing, and a raw stream that stops at once (where
//! finish_input lets what was pushed play out). Beat timing and the offset: checks_sync.rs; the other fixes:
//! checks_fixes.rs.

use codebrix_audio::browser::{PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::track::TrackState;

use super::capture::{rms, Block};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::{ensure_effect, TrackSource};
use crate::web;

/// The middle of a sorted copy (None when empty).
fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some(sorted[sorted.len() / 2])
}

/// The level of a recording over sliding windows of `window` samples (hop 96) inside each block: the smallest over
/// the median (1 for a steady level; a hole makes it small). Blocks are measured one by one (the page may miss one).
fn level_dip(blocks: &[Block], window: usize) -> (f64, usize) {
    let mut levels = Vec::new();
    for block in blocks {
        let mut from = 0;
        while from + window <= block.left.len() {
            levels.push(rms(&block.left[from..from + window]));
            from += 96;
        }
    }
    let smallest = levels.iter().cloned().fold(f64::INFINITY, f64::min);
    (smallest / median(&levels).unwrap_or(1.0).max(1e-12), levels.len())
}

/// The buzz of the positional page loops whole with no hole: buzz-seamless.flac (2 s, no fades) looped holds its
/// level through every wrap; buzz.flac (a fade at each end), looped the same way for contrast, drops at each wrap.
pub async fn looped_buzz(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    // Two periods of the 110 Hz fundamental: the level of the buzz over it is the same wherever it starts.
    let window = (2.0 * ctx.rate / 110.0).round() as usize;
    let mut found = Vec::new();
    for (name, file) in [("selftest-buzz-seamless", "buzz-seamless.flac"), ("selftest-buzz-faded", "buzz.flac")] {
        ensure_effect(engine, name, file, SoundOptions { looping: SoundLoop::Whole, ..SoundOptions::default() }).await?;
        let id = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
        web::sleep_ms(300.0).await;
        // 4.5 s: at least two wraps (one every 2 s).
        let blocks = rec.record(4.5).await;
        engine.stop(id, engine.now());
        web::sleep_ms(200.0).await;
        found.push((file, level_dip(&blocks, window), blocks.len()));
    }
    let (seamless, faded) = ((found[0].1).0, (found[1].1).0);
    verdict(
        seamless > 0.95 && faded < 0.6,
        format!(
            "looped whole, 4.5 s recorded each ({} and {} blocks), the smallest level over {window}-sample windows against the median: {} {seamless:.4} (no hole at the wraps), {} {faded:.4} (its fades make a hole at each wrap)",
            found[0].2, found[1].2, found[0].0, found[1].0
        ),
    )
}

/// The three choices of the Analysis page differ when music and drums play: everything heard, the group "music"
/// (music.ogg) and the group "effects" (a drum pattern) give different loudness and spectra.
pub async fn analysis_sources(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    for (name, file) in [("selftest-kick", "kick.flac"), ("selftest-snare", "snare.flac")] {
        ensure_effect(engine, name, file, SoundOptions::in_group("effects")).await?;
    }
    let music = open(engine, "music", TrackSource::Seekable("music.ogg".to_string()), StreamOptions { start_at: 15.0, ..StreamOptions::in_group("music") })?;
    wait_playing(&music, 5.0).await?;
    let at = engine.now() + 0.1;
    let mut drums = Vec::new();
    for k in 0..8 {
        drums.extend(engine.play_with("selftest-kick", at + k as f64 * 0.5, PlayOptions::default()));
        drums.extend(engine.play_with("selftest-snare", at + k as f64 * 0.5 + 0.25, PlayOptions::default()));
    }
    web::sleep_ms(300.0).await;
    let sources: [Option<&str>; 3] = [None, Some("music"), Some("effects")];
    let mut loudness = [0.0f64; 3];
    let mut spectra = [[0.0f64; 16]; 3];
    let mut frames = 0;
    let until = web::now_ms() + 2500.0;
    while web::now_ms() < until {
        web::next_frame().await;
        let now = engine.now();
        let readings: Vec<_> = sources.iter().map(|s| engine.analysis(now, *s, 0, 16)).collect();
        if readings.iter().all(Option::is_some) {
            frames += 1;
            for (k, reading) in readings.into_iter().flatten().enumerate() {
                loudness[k] += reading.loudness as f64;
                for (b, band) in reading.spectrum.iter().enumerate().take(16) {
                    spectra[k][b] += *band as f64;
                }
            }
        }
    }
    music.close();
    for id in drums {
        engine.stop(id, engine.now());
    }
    if frames == 0 {
        return Err("no frame gave an analysis for all three sources".to_string());
    }
    for k in 0..3 {
        loudness[k] /= frames as f64;
        for band in spectra[k].iter_mut() {
            *band /= frames as f64;
        }
    }
    let distance = |a: usize, b: usize| spectra[a].iter().zip(spectra[b].iter()).map(|(x, y)| (x - y).abs()).sum::<f64>();
    let (em, ee, me) = (distance(0, 1), distance(0, 2), distance(1, 2));
    verdict(
        em > 0.1 && ee > 0.1 && me > 0.1 && loudness[0] + 0.02 >= loudness[1].max(loudness[2]),
        format!(
            "music.ogg (group music) and a drum pattern (group effects) together, {frames} frames: mean loudness everything {:.3}, music {:.3}, effects {:.3}; spectra differ (sum of band differences): everything/music {em:.2}, everything/effects {ee:.2}, music/effects {me:.2}",
            loudness[0], loudness[1], loudness[2]
        ),
    )
}

/// A raw stream stops at once on stop() (the Own samples page's Stop), where finish_input() - "no more samples" - lets the
/// seconds already pushed ahead play out.
pub async fn raw_stop(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let mut levels = Vec::new();
    for stop in [true, false] {
        let stream = engine.open_raw_stream(if stop { "raw-stop" } else { "raw-end" }, 44_100, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
        // As the page does: push while the stream wants more (its buffer-ahead amount).
        let mut n: u64 = 0;
        let ahead = stream.wants_seconds();
        while stream.wants_seconds() > 0.1 {
            let piece: Vec<f32> = (0..4410).map(|i| ((n + i) as f64 * 300.0 * std::f64::consts::TAU / 44_100.0).sin() as f32 * 0.4).collect();
            n += 4410;
            stream.push(vec![piece]).map_err(|e| e.to_string())?;
        }
        wait_for(5.0, || stream.state() == TrackState::Playing).await;
        web::sleep_ms(500.0).await;
        let before = rms(&rec.record(0.3).await.iter().flat_map(|b| b.left.iter().copied()).collect::<Vec<f32>>());
        if stop {
            stream.stop(engine.now());
        } else {
            stream.finish_input();
        }
        web::sleep_ms(250.0).await;
        let after = rms(&rec.record(0.5).await.iter().flat_map(|b| b.left.iter().copied()).collect::<Vec<f32>>());
        stream.stop(engine.now());
        web::sleep_ms(300.0).await;
        levels.push((ahead, n as f64 / 44_100.0, before, after));
    }
    let (stopped, ended) = (levels[0], levels[1]);
    verdict(
        stopped.3 < 0.001 && stopped.2 > 0.05 && ended.3 > 0.05,
        format!(
            "{:.1} s pushed ahead (the stream wanted {:.2} s at the start); level before {:.4}; 0.25-0.75 s after stop(): {:.5} (stopped at once); the same after finish_input() instead: {:.4} (the pushed seconds play out)",
            stopped.1, stopped.0, stopped.2, stopped.3, ended.3
        ),
    )
}

/// The Analysis page's CLICK marker (lit from the click track's KNOWN times) stops when a track that does not loop has
/// ended: the fast click track (150 s, not looped) is lit for its last click and dark after its end; the 2-second track
/// (looped whole) goes on; nothing before the first click. (The page also stops it when the stream says Ended.)
pub fn click_marker_ends(_ctx: &Ctx) -> Outcome {
    use crate::pages::analysis::KnownClicks;
    let mark = 0.1;
    let fast = KnownClicks { start: 100.0, first: 0.0, spacing: 0.5, loops: false };
    let two = KnownClicks { start: 100.0, first: 1.0, spacing: 2.0, loops: true };
    let cases = [
        ("fast, its last click (149.5 s)", fast.lit_at(100.0 + 149.5 + 0.01, mark, Some(150.0)), true),
        ("fast, where a click would be after its end (150.0 s)", fast.lit_at(100.0 + 150.0 + 0.01, mark, Some(150.0)), false),
        ("fast, long after its end", fast.lit_at(100.0 + 200.0 + 0.01, mark, Some(150.0)), false),
        ("fast, between two clicks", fast.lit_at(100.0 + 10.3, mark, Some(150.0)), false),
        ("fast, before the track", fast.lit_at(99.0, mark, Some(150.0)), false),
        ("2-second, looped past its length (121 s)", two.lit_at(100.0 + 121.0 + 0.01, mark, Some(120.0)), true),
    ];
    let wrong: Vec<&str> = cases.iter().filter(|(_, got, want)| got != want).map(|(name, _, _)| *name).collect();
    let lines: Vec<String> = cases.iter().map(|(name, got, _)| format!("{name}: {}", if *got { "lit" } else { "dark" })).collect();
    verdict(wrong.is_empty(), format!("{}{}", lines.join("; "), if wrong.is_empty() { String::new() } else { format!("; WRONG: {}", wrong.join(", ")) }))
}
