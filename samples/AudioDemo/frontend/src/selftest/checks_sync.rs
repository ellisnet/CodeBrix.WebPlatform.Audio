//! Beat timing and the calibration offset, against clicks at KNOWN times: the 2-second click track (click k at track
//! time 1 + 2k), the fast click track (k / 2) and the kicks of music.ogg (every half second from 00:10), each placed
//! on the timeline at a known time, so that every beat's own timeline time is known exactly.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use codebrix_audio::browser::{spawn_local, AudioEngine, StreamOptions};
use codebrix_audio::track::TrackStart;

use super::capture::{onsets, Block, Recorder, CLICK_THRESHOLD};
use super::checks_cuts::runs;
use super::{open, verdict, Ctx, Outcome};
use crate::demo::TrackSource;
use crate::web;

/// What a poller saw, frame by frame, of one source's analysis at the time as heard.
#[derive(Default)]
struct Seen {
    /// (time as heard, offset in use) at each rising edge of `beat`.
    flags: Vec<(f64, f64)>,
    /// Every distinct last_beat_at.
    stamps: Vec<f64>,
    /// (time as heard, next_beat_at) when a next beat was first announced.
    nexts: Vec<(f64, f64)>,
    /// (offset asked for, offset in use, context_time_for(now) - the context's current time + the output delay in
    /// use).
    mapping: Vec<(f64, f64, f64)>,
    /// The frames whose time as heard was earlier than the frame before's, and the largest step back.
    backwards: (u32, f64),
    frames: u32,
}

/// Polls `source`'s analysis every frame while `going` holds.
fn poll(engine: &AudioEngine, source: &str, going: Rc<Cell<bool>>, asked: Rc<Cell<f64>>) -> Rc<RefCell<Seen>> {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let (engine, source, out) = (engine.clone(), source.to_string(), seen.clone());
    spawn_local(async move {
        let mut was = false;
        let mut previous: Option<f64> = None;
        let context = engine.audio_context();
        while going.get() {
            web::next_frame().await;
            let now = engine.now();
            let mut s = out.borrow_mut();
            s.frames += 1;
            if let Some(p) = previous {
                if now < p {
                    s.backwards.0 += 1;
                    s.backwards.1 = s.backwards.1.max(p - now);
                }
            }
            previous = Some(now);
            if let Some(c) = engine.context_time_for(now) {
                s.mapping.push((asked.get(), engine.application_offset_in_use(), c - context.current_time() + engine.output_delay()));
            }
            if let Some(a) = engine.analysis(now, Some(&source), 0, 8) {
                if a.beat && !was {
                    s.flags.push((now, engine.application_offset_in_use()));
                }
                was = a.beat;
                if let Some(b) = a.last_beat_at {
                    if s.stamps.last().is_none_or(|l| (l - b).abs() > 0.05) {
                        s.stamps.push(b);
                    }
                }
                if let Some(n) = a.next_beat_at {
                    if n > now && s.nexts.last().is_none_or(|(_, l)| (l - n).abs() > 0.05) {
                        s.nexts.push((now, n));
                    }
                }
            }
        }
    });
    seen
}

/// The clicks heard in a recording: for each, its number k, its onset (first sample above CLICK_THRESHOLD) and the start of its
/// attack (the first sample above 0.002 in the 400 before the onset: an Ogg/Vorbis tick is preceded by the encoder's
/// pre-echo, a few milliseconds of faint sound that differs from tick to tick), both in samples from the sample its
/// timeline time `time(k)` maps to.
fn click_attacks(rec: &Recorder, blocks: &[Block], time: impl Fn(i64) -> f64, spacing: f64) -> Result<Vec<(i64, i64, i64)>, String> {
    let base = rec.sample_of(time(0)).ok_or("no mapping")?;
    let step = (spacing * rec.rate()).round() as i64;
    let mut found: Vec<(i64, i64, i64)> = Vec::new();
    for (first, samples) in runs(blocks) {
        for onset in onsets(&samples, first, CLICK_THRESHOLD, 2000) {
            let k = ((onset - base) as f64 / step as f64).round() as i64;
            if found.last().is_some_and(|(last, _, _)| *last == k) {
                continue;
            }
            let expected = rec.sample_of(time(k)).ok_or("no mapping")?;
            let at = (onset - first) as usize;
            let from = at.saturating_sub(400);
            let attack = (from..at).find(|i| samples[*i].abs() > 0.002).map_or(onset, |i| first + i as i64);
            found.push((k, onset - expected, attack - expected));
        }
    }
    Ok(found)
}

/// Each stamp's difference from its click's attack (the click's timeline time plus the attack's start, recorded;
/// clicks not recorded take the median attack).
fn against_attacks(stamps: &[f64], start: f64, first: f64, spacing: f64, attacks: &[(i64, i64, i64)], rate: f64) -> Vec<f64> {
    let mut offsets: Vec<i64> = attacks.iter().map(|(_, _, a)| *a).collect();
    offsets.sort_unstable();
    let typical = offsets.get(offsets.len() / 2).copied().unwrap_or(0);
    stamps
        .iter()
        .filter_map(|t| {
            let k = ((t - start - first) / spacing).round();
            let attack = attacks.iter().find(|(n, _, _)| *n == k as i64).map_or(typical, |(_, _, a)| *a);
            let d = t - (start + first + k * spacing) - attack as f64 / rate;
            (k >= 0.0 && d.abs() < spacing / 4.0).then_some(d)
        })
        .collect()
}

/// How long after its own beat's stamp each flag came (each flag paired with the nearest stamp: its own beat's): the
/// flag is true from the beat's own time on, never before it.
fn flag_after_stamp(flags: &[f64], stamps: &[f64]) -> Vec<f64> {
    flags.iter().filter_map(|f| stamps.iter().map(|s| f - s).min_by(|a, b| a.abs().total_cmp(&b.abs()))).collect()
}

/// Each time's difference from the nearest known beat (`first + k * spacing` after `start`), within half a spacing.
fn against(times: &[f64], start: f64, first: f64, spacing: f64) -> Vec<f64> {
    times
        .iter()
        .filter_map(|t| {
            let k = ((t - start - first) / spacing).round();
            let d = t - (start + first + k * spacing);
            (k >= 0.0 && d.abs() < spacing / 4.0).then_some(d)
        })
        .collect()
}

fn ms(values: &[f64]) -> String {
    let list: Vec<String> = values.iter().map(|v| format!("{:+.2}", v * 1000.0)).collect();
    format!("[{}]", list.join(", "))
}

fn span(values: &[f64]) -> (f64, f64) {
    (values.iter().cloned().fold(f64::INFINITY, f64::min), values.iter().cloned().fold(f64::NEG_INFINITY, f64::max))
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

/// The 2-second click track: (F10) last_beat_at and next_beat_at stamp each tick where its decoded sound begins - the
/// Ogg/Vorbis encoder's pre-echo, within 4.5 ms before the tick's own sample, never after it - and the beat flag is
/// first seen at or just after that stamp, never before it; (F11) an offset of +100
/// and -100 ms, once its glide has finished, moves the time pictures are told against the audio clock by exactly the
/// offset, moves no sound (the clicks recorded during it land on the same samples), is not a timeline move
/// (seek_count unchanged), and the time as heard never runs backwards while it glides.
pub async fn two_second_clicks(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let start = engine.now() + 0.6;
    let stream = open(engine, "clicks-2s", TrackSource::Seekable("clicks-2s-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(start), ..StreamOptions::default() })?;
    let click_time = |k: i64| start + 1.0 + 2.0 * k as f64;
    let going = Rc::new(Cell::new(true));
    let asked = Rc::new(Cell::new(0.0f64));
    let seen = poll(engine, "clicks-2s", going.clone(), asked.clone());
    let seeks_before = engine.seek_count();
    // No offset: three clicks recorded.
    let recorded_before = click_attacks(rec, &rec.record(6.6).await, click_time, 2.0)?;
    // +100 ms: glided in 0.5 s; three clicks recorded while it is in use.
    engine.set_application_offset(0.1);
    asked.set(0.1);
    web::sleep_ms(800.0).await;
    let recorded_during = click_attacks(rec, &rec.record(5.2).await, click_time, 2.0)?;
    let before: Vec<i64> = recorded_before.iter().map(|(_, o, _)| *o).collect();
    let during: Vec<i64> = recorded_during.iter().map(|(_, o, _)| *o).collect();
    let attacks: Vec<(i64, i64, i64)> = recorded_before.iter().chain(recorded_during.iter()).copied().collect();
    let attack_offsets: Vec<i64> = attacks.iter().map(|(_, _, a)| *a).collect();
    // -100 ms: a glide of 200 ms of offset back (1 s): the time as heard must not run backwards.
    engine.set_application_offset(-0.1);
    asked.set(-0.1);
    web::sleep_ms(6000.0).await;
    engine.set_application_offset(0.0);
    asked.set(0.0);
    web::sleep_ms(800.0).await;
    let seeks_after = engine.seek_count();
    going.set(false);
    stream.close();
    let s = seen.borrow();
    let flag_times: Vec<f64> = s.flags.iter().map(|(t, _)| *t).collect();
    let flags = against_attacks(&flag_times, start, 1.0, 2.0, &attacks, ctx.rate);
    let stamps = against_attacks(&s.stamps, start, 1.0, 2.0, &attacks, ctx.rate);
    // Against the ticks' own times (the beat's sample in the recipe): a beat is stamped where its decoded sound begins,
    // which on these Ogg/Vorbis ticks is the encoder's pre-echo, a few milliseconds before the tick - never after it.
    let own = against(&s.stamps, start, 1.0, 2.0);
    let (own_min, own_max) = span(&own);
    let after = flag_after_stamp(&flag_times, &s.stamps);
    let (after_min, _) = span(&after);
    let next_times: Vec<f64> = s.nexts.iter().map(|(_, n)| *n).collect();
    let nexts = against_attacks(&next_times, start, 1.0, 2.0, &attacks, ctx.rate);
    // The mapping once each offset is fully in use: the change of context_time_for(now) - currentTime.
    let settled = |o: f64| -> Vec<f64> { s.mapping.iter().filter(|(a, u, _)| (*a - o).abs() < 1e-9 && (*u - o).abs() < 1e-6).map(|(_, _, m)| *m).collect() };
    let (m0, mp, mn) = (settled(0.0), settled(0.1), settled(-0.1));
    let (up, down) = (mean(&mp) - mean(&m0), mean(&mn) - mean(&m0));
    let (flag_min, flag_max) = span(&flags);
    let (stamp_min, stamp_max) = span(&stamps);
    let (next_min, next_max) = span(&nexts);
    let in_place = before.len() >= 3 && during.len() >= 2 && before.iter().chain(during.iter()).all(|p| (0..=2).contains(p));
    let ok = in_place
        && flags.len() >= 6
        && after_min >= -0.0005
        && own.len() >= 6
        && own_min >= -0.0045
        && own_max <= 0.0005
        && (nexts.is_empty() || (next_min - stamp_min).abs().max((next_max - stamp_max).abs()) <= 0.001)
        && !m0.is_empty()
        && !mp.is_empty()
        && !mn.is_empty()
        && (up - 0.1).abs() < 0.002
        && (down + 0.1).abs() < 0.002
        && seeks_after == seeks_before
        && s.backwards.0 == 0;
    verdict(
        ok,
        format!(
            "clicks recorded against the samples their timeline times map to: onsets {before:?} with no offset, {during:?} with +100 ms in use (the recipe's onset is 2 samples after the tick's own; no sound moved), attacks (where the pre-echo reaches 0.002) {attack_offsets:?} samples; beat flag first seen after the click's attack {} ms over {} clicks ({:+.2} .. {:+.2}), after its own beat's stamp at least {:+.2} ms; last_beat_at against the tick's own time {} ms ({:+.2} .. {:+.2}), against the attack {} ms ({:+.3} .. {:+.3}); next_beat_at against it, announced {} times ({:+.3} .. {:+.3} ms); context_time_for(now) - currentTime moved by {:+.2} ms for +100 ms and {:+.2} ms for -100 ms once glided ({} / {} / {} frames settled); seek count {seeks_before} -> {seeks_after}; the time as heard ran backwards in {} of {} frames (largest {:.3} ms)",
            ms(&flags), flags.len(), flag_min * 1000.0, flag_max * 1000.0, after_min * 1000.0,
            ms(&own), own_min * 1000.0, own_max * 1000.0,
            ms(&stamps), stamp_min * 1000.0, stamp_max * 1000.0,
            nexts.len(), next_min * 1000.0, next_max * 1000.0,
            up * 1000.0, down * 1000.0, m0.len(), mp.len(), mn.len(),
            s.backwards.0, s.frames, s.backwards.1 * 1000.0
        ),
    )
}

/// The fast click track (a click every half second) and the kicks of music.ogg (every half second from 00:10; heard
/// here from 00:15): last_beat_at stamps each click within 4.5 ms before its own time (the encoder's pre-echo), never
/// after it, and each kick within two milliseconds of its own (a kick shares its moment with the bass line's attack);
/// the flag is never seen before the beat's stamp.
pub async fn beat_stamps(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let mut lines = Vec::new();
    let mut ok = true;
    for (file, name, start_at, limit) in [("clicks-48k.ogg", "clicks", 0.0, 0.001), ("music.ogg", "music", 15.0, 0.002)] {
        let start = engine.now() + 0.6;
        let stream = open(engine, name, TrackSource::Seekable(file.to_string()), StreamOptions { start: TrackStart::At(start), start_at, ..StreamOptions::default() })?;
        let going = Rc::new(Cell::new(true));
        let seen = poll(engine, name, going.clone(), Rc::new(Cell::new(0.0)));
        let rec = ctx.rec()?;
        rec.begin();
        web::sleep_ms(4600.0).await;
        let blocks = rec.take();
        going.set(false);
        stream.close();
        let s = seen.borrow();
        let flag_times: Vec<f64> = s.flags.iter().map(|(t, _)| *t).collect();
        // The clicks against their recorded attacks (the Vorbis pre-echo, where a beat is stamped); the kicks
        // against their own time.
        let attacks = if name == "clicks" { click_attacks(rec, &blocks, |k| start + 0.5 * k as f64, 0.5)? } else { Vec::new() };
        let flags = if name == "clicks" { against_attacks(&flag_times, start, 0.0, 0.5, &attacks, ctx.rate) } else { against(&flag_times, start, 0.0, 0.5) };
        let stamps = if name == "clicks" { against_attacks(&s.stamps, start, 0.0, 0.5, &attacks, ctx.rate) } else { against(&s.stamps, start, 0.0, 0.5) };
        let own = against(&s.stamps, start, 0.0, 0.5);
        let others = s.stamps.len() - stamps.len();
        let (stamp_min, stamp_max) = span(&stamps);
        let worst = stamp_min.abs().max(stamp_max.abs());
        let (own_min, own_max) = span(&own);
        let after = flag_after_stamp(&flag_times, &s.stamps);
        let (after_min, _) = span(&after);
        // Clicks: within 4.5 ms before their own time (the pre-echo), never after; kicks: within the limit of theirs.
        let placed = if name == "clicks" { own_min >= -0.0045 && own_max <= 0.0005 } else { worst <= limit };
        ok &= own.len() >= 6 && placed && flags.len() >= 6 && after_min >= -0.0005;
        lines.push(format!(
            "{file}: last_beat_at against the beats' own times {} ms; against the recorded attacks {} ms (worst {:.2} ms, limit {:.0} for the kicks); {others} stamps elsewhere: {}; flag first seen {} ms after the beat, never before its stamp (at least {:+.2} ms after it)",
            ms(&own), ms(&stamps), worst * 1000.0, limit * 1000.0,
            if name == "music" { "the hats and snares between the kicks" } else { "none expected" },
            ms(&flags),
            after_min * 1000.0
        ));
        drop(s);
        web::sleep_ms(300.0).await;
    }
    verdict(ok, lines.join("; "))
}
