//! WHEN beats are reported, measured against onsets at exactly known sample positions: clicks,
//! kick-like low thumps and a "ding" with a soft attack. For each onset: the error of the position
//! the detector stamps it at, how many samples after the onset the detector had to be given before
//! it declared it, and the span of times around the onset at which `analyse` answers "beat".

use super::*;
use std::f64::consts::PI;

const RATE: u32 = 48000;

/// A small deterministic noise source.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Click,
    Kick,
    Ding,
}

/// The signal, and the exact sample positions of its onsets (the first sample of each attack).
fn signal(kind: Kind, seconds: f64) -> (Vec<f32>, Vec<u64>) {
    let frames = (seconds * RATE as f64) as usize;
    let mut noise = Noise(7);
    let mut out: Vec<f32> = (0..frames).map(|_| noise.next() * 0.003).collect();
    let every = match kind {
        Kind::Click | Kind::Kick => 0.5,
        Kind::Ding => 0.75,
    };
    let mut onsets = Vec::new();
    let mut t = 0.6;
    while t < seconds - 0.8 {
        // Off the hop grid on purpose: a fraction of a hop after a round time.
        let start = (t * RATE as f64) as usize + 97;
        onsets.push(start as u64);
        let length = (0.6 * RATE as f64) as usize;
        for i in 0..length.min(frames - start) {
            let s = i as f64 / RATE as f64;
            let value = match kind {
                Kind::Click => {
                    if i < 96 {
                        noise.next() as f64 * 0.8 * (-s / 0.0008).exp()
                    } else {
                        0.0
                    }
                }
                Kind::Kick => {
                    let attack = (s / 0.002).min(1.0);
                    let phase = 2.0 * PI * (50.0 * s + 100.0 * 0.03 * (1.0 - (-s / 0.03).exp()));
                    0.9 * attack * (-s / 0.12).exp() * phase.sin()
                }
                Kind::Ding => {
                    let attack = (s / 0.02).min(1.0);
                    let tone = (2.0 * PI * 880.0 * s).sin() + 0.5 * (2.0 * PI * 1760.0 * s).sin() + 0.25 * (2.0 * PI * 2640.0 * s).sin();
                    // Ended with a 20 ms fade (a cut-off tone would be an onset of its own).
                    let release = ((0.6 - s) / 0.02).clamp(0.0, 1.0);
                    0.45 * attack * release * (-s / 0.35).exp() * tone
                }
            };
            out[start + i] += value as f32;
        }
        t += every;
    }
    (out, onsets)
}

/// One true onset's numbers: the stamped position's error (ms; positive = stamped late), how far
/// past the onset the detector had been fed when it declared it (ms), and the span of `analyse`
/// times (ms from the onset) that answer "beat".
type Row = (f64, f64, Option<(f64, f64)>);

struct Measured {
    rows: Vec<Row>,
    missed: usize,
    extra: usize,
}

fn measure(kind: Kind) -> Measured {
    let (samples, truth) = signal(kind, 8.0);
    let mut options = AnalyzerOptions::new(RATE);
    options.capacity = 1 << 19;
    let mut analyzer = Analyzer::new(options).unwrap();
    // Fed in small pieces, as a stream is: note when each onset first appears.
    let piece = 128;
    let mut declared_at: Vec<(u64, u64)> = Vec::new();
    for (i, chunk) in samples.chunks(piece).enumerate() {
        let position = (i * piece) as u64;
        analyzer.push(position, &[chunk.to_vec()]);
        let fed_to = position + chunk.len() as u64;
        for onset in analyzer.onsets() {
            if !declared_at.iter().any(|(p, _)| *p == onset.position) {
                declared_at.push((onset.position, fed_to));
            }
        }
    }
    let ms = |samples: f64| samples * 1000.0 / RATE as f64;
    let tolerance = (0.08 * RATE as f64) as u64;
    let mut rows = Vec::new();
    let mut missed = 0;
    for &onset in &truth {
        let Some(&(found, fed_to)) = declared_at.iter().filter(|(p, _)| p.abs_diff(onset) <= tolerance).min_by_key(|(p, _)| p.abs_diff(onset)) else {
            missed += 1;
            continue;
        };
        // The times (1 ms apart, from 100 ms before to 100 ms after) at which analyse says "beat".
        let mut span: Option<(f64, f64)> = None;
        for step in -100i64..=100 {
            let at = (onset as i64 + step * RATE as i64 / 1000) as u64;
            if analyzer.analyse(at, 0, 0).is_some_and(|a| a.beat) {
                let t = step as f64;
                span = Some(span.map_or((t, t), |(a, _)| (a, t)));
            }
        }
        rows.push((ms(found as f64 - onset as f64), ms(fed_to as f64 - onset as f64), span));
    }
    let extras: Vec<i64> = declared_at.iter().filter(|(p, _)| !truth.iter().any(|t| t.abs_diff(*p) <= tolerance)).map(|(p, _)| truth.iter().map(|t| *p as i64 - *t as i64).min_by_key(|d| d.abs()).unwrap_or(0) * 1000 / RATE as i64).collect();
    if !extras.is_empty() {
        println!("{kind:?} extra onsets, ms from the nearest true onset: {extras:?}");
    }
    let extra = extras.len();
    Measured { rows, missed, extra }
}

fn report(kind: Kind, m: &Measured) {
    let errors: Vec<f64> = m.rows.iter().map(|r| r.0).collect();
    let latencies: Vec<f64> = m.rows.iter().map(|r| r.1).collect();
    let max_abs = errors.iter().fold(0.0f64, |a, e| a.max(e.abs()));
    let mean = errors.iter().sum::<f64>() / errors.len().max(1) as f64;
    let latency_max = latencies.iter().fold(0.0f64, |a, l| a.max(*l));
    let spans: Vec<String> = m.rows.iter().take(4).map(|r| r.2.map_or("none".to_string(), |(a, b)| format!("{a:+.0}..{b:+.0}"))).collect();
    println!("{kind:?}: {} onsets, missed {}, extra {}; stamp error mean {mean:+.2} ms, worst {max_abs:.2} ms; declared after {latency_max:.1} ms of audio past the onset (worst); beat spans (ms from onset) {}", m.rows.len(), m.missed, m.extra, spans.join(" "));
}

/// The numbers are printed (`-- --nocapture`); the checks: every onset found and nothing else,
/// each stamped within 2 ms of its true position, declared within the analyzer's lookahead, and
/// "beat" answered from the onset's own time (never before it) for the beat tolerance (one frame
/// at 60 Hz).
#[test]
fn beats_are_stamped_at_their_onsets_and_answered_around_them() {
    let lookahead_ms = {
        let analyzer = Analyzer::new(AnalyzerOptions::new(RATE)).unwrap();
        analyzer.lookahead() as f64 * 1000.0 / RATE as f64
    };
    for kind in [Kind::Click, Kind::Kick, Kind::Ding] {
        let m = measure(kind);
        report(kind, &m);
        assert_eq!((m.missed, m.extra), (0, 0), "{kind:?}");
        for &(error, declared_after, span) in &m.rows {
            assert!(error.abs() <= 2.0, "{kind:?}: stamped {error} ms off");
            assert!(declared_after <= lookahead_ms, "{kind:?}: declared {declared_after} ms after the onset");
            let (from, to) = span.expect("a beat answered around the onset");
            assert!((0.0..=2.0).contains(&from) && (15.0..=18.0).contains(&to), "{kind:?}: beat answered from {from} to {to} ms");
        }
    }
}

/// The beat times the analysis gives are the onsets' own: before a click the next beat is the
/// click, after it the last beat is; an answer is given only once it is final.
#[test]
fn the_nearest_beats_are_given_at_their_exact_times() {
    let (samples, truth) = signal(Kind::Click, 4.0);
    let mut analyzer = Analyzer::new(AnalyzerOptions::new(RATE)).unwrap();
    let onset = truth[1];
    let at = onset - RATE as u64 / 10;
    // Fed up to just short of what the answer for `at` needs: no answer yet.
    let need = at + analyzer.lookahead();
    analyzer.push(0, &[samples[..need as usize - 1].to_vec()]);
    assert!(analyzer.analyse(at, 0, 0).is_none(), "not final yet");
    analyzer.push(need - 1, &[samples[need as usize - 1..].to_vec()]);
    let before = analyzer.analyse(at, 0, 0).unwrap();
    let rate = RATE as f64;
    assert!(!before.beat);
    assert!((before.next_beat_at.unwrap() - onset as f64 / rate).abs() < 0.002, "{:?}", before.next_beat_at);
    assert!((before.last_beat_at.unwrap() - truth[0] as f64 / rate).abs() < 0.002);
    let after = analyzer.analyse(onset + RATE as u64 / 20, 0, 0).unwrap();
    assert!((after.last_beat_at.unwrap() - onset as f64 / rate).abs() < 0.002);
    // On another clock (the engine's timeline): the beat times move with the time.
    let moved = before.clone().retimed(before.time + 100.0);
    assert!((moved.next_beat_at.unwrap() - before.next_beat_at.unwrap() - 100.0).abs() < 1e-9);
}
