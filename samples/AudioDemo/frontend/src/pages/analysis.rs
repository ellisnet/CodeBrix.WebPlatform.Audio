//! Analysis shown without a canvas: the waveform as text, the spectrum and the loudness as meter elements, the beat
//! as a flash - all updated every frame from the engine's analysis at the time being heard, of everything heard, the
//! music group or the effects group. For judging how late the beat flash is: a click track whose clicks are at known
//! times, a marker lit at those times beside the flash, the measured lateness of each flash, and the application's
//! calibration offset on a slider.

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::{OggStream, OutputDelay, SoundOptions, StreamOptions};
use codebrix_audio::track::{TrackLoop, TrackStart, TrackState};
use dioxus::prelude::*;

use crate::demo::{ensure_effect, use_demo, use_on_stop_everything, use_page_audio, TrackSource};
use crate::ui::{Bar, Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};
use crate::web;

/// A waveform of -1..1 values as one line of block characters.
fn wave_text(waveform: &[f32]) -> String {
    const LEVELS: [char; 8] = ['\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];
    waveform.iter().map(|v| LEVELS[(((v.clamp(-1.0, 1.0) + 1.0) / 2.0) * 7.0).round() as usize]).collect()
}

/// What the analysis reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// Everything heard.
    Everything,
    /// The group "music" (the tracks of this page).
    Music,
    /// The group "effects" (the drum pattern of this page).
    Effects,
}

impl Source {
    /// The name the engine's analysis takes (None: everything heard).
    pub fn name(self) -> Option<&'static str> {
        match self {
            Source::Everything => None,
            Source::Music => Some("music"),
            Source::Effects => Some("effects"),
        }
    }

    /// The label of its radio button.
    pub fn label(self) -> &'static str {
        match self {
            Source::Everything => "Everything heard",
            Source::Music => "The music group",
            Source::Effects => "The effects group",
        }
    }

    /// The id of its radio button.
    pub fn id(self) -> &'static str {
        match self {
            Source::Everything => "source-everything",
            Source::Music => "source-music",
            Source::Effects => "source-effects",
        }
    }
}

/// A click track whose clicks are at known places: placed on the timeline at `start`, click k is at track time
/// `first + k * spacing`, so at timeline time `start + first + k * spacing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnownClicks {
    /// The timeline time the track was placed at (its sample 0 is heard then, with no offset set).
    pub start: f64,
    /// The track time of the first click.
    pub first: f64,
    /// The time between clicks.
    pub spacing: f64,
    /// The track loops (its clicks go on for ever); otherwise they end with the track.
    pub loops: bool,
}

impl KnownClicks {
    /// The click nearest to timeline time `time`: its number and timeline time (None before the first).
    pub fn nearest(&self, time: f64) -> Option<(u64, f64)> {
        let k = ((time - self.start - self.first) / self.spacing).round();
        (k >= 0.0).then(|| (k as u64, self.start + self.first + k * self.spacing))
    }

    /// Whether the marker of the known clicks is lit at timeline time `time`: for `mark` seconds from each click, and -
    /// for a track that does not loop - only for clicks inside the track (`length`, its length in seconds, when known):
    /// the marker stops when the track has ended.
    pub fn lit_at(&self, time: f64, mark: f64, length: Option<f64>) -> bool {
        let Some((k, at)) = self.nearest(time - mark / 2.0) else {
            return false;
        };
        let inside = self.loops || length.is_none_or(|l| self.first + k as f64 * self.spacing < l);
        inside && time >= at && time < at + mark
    }
}

/// One measured flag: the click's number, the flag's lateness against the click's timeline time, and the offset in
/// use then (all in seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flagged {
    /// Which click.
    pub click: u64,
    /// The timeline time the page first saw beat = true, minus the click's own timeline time.
    pub late: f64,
    /// The application offset in use then.
    pub offset: f64,
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    Some(if sorted.len() % 2 == 0 { (sorted[middle - 1] + sorted[middle]) / 2.0 } else { sorted[middle] })
}

/// How long the known-time marker stays lit after a click, in seconds.
const MARK: f64 = 0.1;

/// The page.
#[component]
pub fn Analysis() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let page = use_page_audio("analysis");
    let engine = page.engine().clone();
    let mut stream = use_signal(|| None::<OggStream>);
    let mut known = use_signal(|| None::<KnownClicks>);
    let mut drums = use_signal(|| false);
    let mut source = use_signal(|| Source::Everything);
    let mut beats = use_signal(|| 0u64);
    let mut was_beat = use_signal(|| false);
    let flagged = use_hook(|| Rc::new(RefCell::new(Vec::<Flagged>::new())));
    let stamped = use_hook(|| Rc::new(RefCell::new(Vec::<(u64, f64)>::new())));
    let mut note = use_signal(String::new);
    use_on_stop_everything(move || {
        stream.set(None);
        known.set(None);
        drums.set(false);
    });
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file) in [("kick", "kick.flac"), ("snare", "snare.flac")] {
                if let Err(error) = ensure_effect(&engine, name, file, SoundOptions::in_group("effects")).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
    // The drum pattern in the group "effects": a kick every half second and a snare between, scheduled half a second
    // ahead every frame (as the metronome of "Exact times" is), for as long as it is switched on.
    let drummer = page.clone();
    use_future(move || {
        let page = drummer.clone();
        async move {
            let mut next: Option<f64> = None;
            loop {
                web::next_frame().await;
                if !drums() {
                    next = None;
                    continue;
                }
                let now = page.engine().now();
                let mut at = next.unwrap_or(now + 0.1);
                while at < now + 0.5 {
                    let _ = page.play("kick", at);
                    let _ = page.play("snare", at + 0.25);
                    at += 0.5;
                }
                next = Some(at);
            }
        }
    });
    let at = engine.now();
    let analysis = engine.analysis(at, source().name(), 48, 16);
    let beat_now = analysis.as_ref().is_some_and(|a| a.beat);
    let offset_in_use = engine.application_offset_in_use();
    if beat_now && !*was_beat.peek() {
        *beats.write() += 1;
        // The flag's figure: the first frame that sees beat = true near a known click.
        if let Some(clicks) = *known.peek() {
            if let Some((click, time)) = clicks.nearest(at) {
                let late = at - time;
                let mut list = flagged.borrow_mut();
                if late.abs() < clicks.spacing / 2.0 && list.last().is_none_or(|f| f.click != click) {
                    list.push(Flagged { click, late, offset: offset_in_use });
                    if web::query_flag("log-beats") {
                        web::console_log(&format!("BEAT click {click} flagged {:.1} ms after its timeline time, offset in use {:.1} ms, {:.1} ms after it is heard", late * 1000.0, offset_in_use * 1000.0, (late - offset_in_use) * 1000.0));
                    }
                }
            }
        }
    }
    if beat_now != *was_beat.peek() {
        was_beat.set(beat_now);
    }
    // The stamp's figure: the time the detector gives the latest beat (last_beat_at), against the click's own time.
    let last_beat = analysis.as_ref().and_then(|a| a.last_beat_at);
    if let (Some(clicks), Some(beat)) = (*known.peek(), last_beat) {
        if let Some((click, time)) = clicks.nearest(beat) {
            let mut list = stamped.borrow_mut();
            if (beat - time).abs() < clicks.spacing / 2.0 && list.last().is_none_or(|(k, _)| *k != click) {
                list.push((click, beat - time));
                if web::query_flag("log-beats") {
                    web::console_log(&format!("STAMP click {click} last_beat_at {:+.2} ms from its timeline time", (beat - time) * 1000.0));
                }
            }
        }
    }
    let mut play = {
        let page = page.clone();
        let (flagged, stamped) = (flagged.clone(), stamped.clone());
        move |file: &str, name: &str, clicks: Option<(f64, f64)>, looping: TrackLoop| {
            if let Some(old) = stream.peek().as_ref() {
                old.close();
            }
            // Placed on the timeline half a second from now, so that where each click falls is known.
            let start = page.engine().now() + 0.5;
            let mut options = StreamOptions { start: TrackStart::At(start), ..StreamOptions::in_group("music") };
            options.track.looping = looping;
            match page.open_track(name, TrackSource::Seekable(file.to_string()), options) {
                Ok(s) => {
                    stream.set(Some(s));
                    let loops = !matches!(looping, TrackLoop::Off);
                    known.set(clicks.map(|(first, spacing)| KnownClicks { start, first, spacing, loops }));
                    flagged.borrow_mut().clear();
                    stamped.borrow_mut().clear();
                }
                Err(error) => note.set(format!("Error: {error}")),
            }
        }
    };
    let (mut p2, mut p3) = (play.clone(), play.clone());
    let stopper = page.clone();
    let (slider, reset, delay_choice, delay_fixed) = (demo.clone(), demo.clone(), demo.clone(), demo.clone());
    let (restart, restart_reset) = (flagged.clone(), flagged.clone());
    // BEAT is timed from the detector's stamp: lit for a tenth of a second from last_beat_at.
    let beat_lit = last_beat.is_some_and(|b| at >= b && at - b < MARK);
    let lit = |on: bool, colour: &str| if on { format!("w-40 rounded-lg {colour} px-6 py-5 text-center font-mono text-2xl font-semibold text-white") } else { "w-40 rounded-lg bg-slate-200 px-6 py-5 text-center font-mono text-2xl font-semibold text-slate-400".to_string() };
    let beat_class = lit(beat_lit, "bg-indigo-600");
    let flag_class = if beat_now { "rounded bg-indigo-400 px-2 py-1 font-mono text-xs text-white" } else { "rounded bg-slate-100 px-2 py-1 font-mono text-xs text-slate-400" };
    // Lit from the KNOWN click times, while the track lasts: a track that does not loop ends (its length bounds the
    // clicks; its stream reports Ended once it has played out).
    let playing_now = stream();
    let length = playing_now.as_ref().and_then(|s| s.duration());
    let ended = playing_now.as_ref().is_some_and(|s| matches!(s.state(), TrackState::Ended | TrackState::Failed));
    let click_lit = known().is_some_and(|k| (k.loops || !ended) && k.lit_at(at, MARK, length));
    let click_class = lit(click_lit, "bg-amber-500");
    let list = flagged.borrow().clone();
    let stamps = stamped.borrow().clone();
    let recent: Vec<f64> = list.iter().rev().take(20).map(|f| f.late).collect();
    let heard: Vec<f64> = list.iter().rev().take(20).map(|f| f.late - f.offset).collect();
    let stamp_recent: Vec<f64> = stamps.iter().rev().take(20).map(|(_, d)| *d).collect();
    let stamp_figure = match (stamps.last(), median(&stamp_recent)) {
        (Some((click, d)), Some(m)) => format!("stamp (last_beat_at): click {click} at {:+.1} ms from its timeline time   median of the last {}: {:+.1} ms", d * 1000.0, stamp_recent.len(), m * 1000.0),
        _ => if known().is_some() { "stamp (last_beat_at): waiting for the first beat near a click".to_string() } else { "play a click track to measure (the clicks' times are known)".to_string() },
    };
    let figure = match (list.last(), median(&recent), median(&heard)) {
        (Some(f), Some(m), Some(h)) => format!(
            "flag (beat = true): click {} first seen {:+.0} ms after its timeline time, {:+.0} ms after it is heard (offset in use {:+.0} ms)   median of the last {}: {:+.0} ms, {:+.0} ms after it is heard",
            f.click,
            f.late * 1000.0,
            (f.late - f.offset) * 1000.0,
            f.offset * 1000.0,
            recent.len(),
            m * 1000.0,
            h * 1000.0
        ),
        _ => "flag (beat = true): -".to_string(),
    };
    let offset_target = (demo.offset_ms)();
    let gliding = (offset_in_use * 1000.0 - offset_target as f64).abs() > 0.5;
    let offset_text = format!("calibration offset: {offset_target:+} ms   in use {:+.0} ms{}", offset_in_use * 1000.0, if gliding { " (gliding to it, 0.2 s per second)" } else { "" });
    let delay = (demo.output_delay)();
    let fixed_ms = match delay {
        OutputDelay::Fixed(s) => (s * 1000.0).round() as i32,
        _ => (engine.reported_output_delay() * 1000.0 / 5.0).round() as i32 * 5,
    };
    rsx! {
        PageHead { title: "Analysis without a canvas",
            p {
                "The engine analyses the decoded samples itself and looks the result up by timeline time, so what is "
                "shown is exactly in step with what is heard (a visualizer may also look a little ahead). Shown here "
                "with text and meter elements only."
            }
        }
        Panel { title: "What to play",
            Row {
                button { id: "play-music", class: BUTTON, onclick: move |_| play("music.ogg", "music", None, TrackLoop::Off), "Play music.ogg (music group)" }
                button { id: "play-clicks", class: BUTTON_QUIET, onclick: move |_| p2("clicks-48k.ogg", "clicks", Some((0.0, 0.5)), TrackLoop::Off), "Play the click track (twice a second)" }
                button { id: "play-clicks-2s", class: BUTTON_QUIET, onclick: move |_| p3("clicks-2s-48k.ogg", "clicks-2s", Some((1.0, 2.0)), TrackLoop::WholeTrack), "Play the click track (once every 2 s)" }
                button {
                    id: "play-drums",
                    class: BUTTON_QUIET,
                    onclick: move |_| drums.set(!drums()),
                    if drums() { "Stop the drum pattern" } else { "Play the drum pattern (effects group)" }
                }
                button {
                    id: "analysis-stop",
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.close();
                        }
                        stream.set(None);
                        known.set(None);
                        drums.set(false);
                        stopper.stop_mine();
                    },
                    "Stop"
                }
            }
            Note { text: note() }
        }
        Panel { title: "What to analyse",
            Row {
                for choice in [Source::Everything, Source::Music, Source::Effects] {
                    label { class: "flex items-center gap-1 text-sm",
                        input {
                            id: choice.id(),
                            r#type: "radio",
                            name: "analysis-source",
                            checked: source() == choice,
                            onchange: move |_| source.set(choice),
                        }
                        "{choice.label()}"
                    }
                }
            }
            p { class: READOUT, id: "analysis-source", "analysing: {source().label()} - the tracks of this page play in the group \"music\", the drum pattern in the group \"effects\"" }
        }
        Panel { title: "The beat against the sound",
            p { class: "text-sm text-slate-700",
                "BEAT is the engine's beat detector, lit for a tenth of a second from the time it gives the beat "
                "(last_beat_at; the small \"flag\" beside it is the one-frame beat = true). CLICK is lit from the click "
                "track's KNOWN times, not from the detector. Both are pictures drawn at the time as heard, so the offset "
                "moves both. With the 2-second click track, move the offset until BEAT and CLICK flash with the click you "
                "HEAR: positive puts the pictures earlier against the sound (if they trail it by 80 ms, set +80). The "
                "figures: the detector's stamp against the click's own timeline time (its placement plus its position in "
                "the track), and when the page first saw the flag - against the timeline time, and against the click as "
                "heard (the offset in use taken off). They start again when the offset is moved. Each tick of the click "
                "tracks lasts 30 ms: wireless headsets can swallow a very short sound that comes after silence (their "
                "link goes quiet in the gap), and a tick that short was not heard on one."
            }
            div { class: "flex flex-wrap items-center gap-6",
                span { id: "beat-flash", class: "{beat_class}", "BEAT" }
                span { id: "beat-flag", class: flag_class, "flag" }
                span { id: "click-marker", class: "{click_class}", "CLICK" }
                div { class: "flex flex-col gap-1 font-mono text-sm",
                    span { id: "offset-value", "{offset_text}" }
                    Row {
                        input {
                            id: "offset-slider",
                            class: "w-80",
                            r#type: "range",
                            min: "-300",
                            max: "300",
                            step: "5",
                            value: "{offset_target}",
                            oninput: move |e| {
                                let ms: i32 = e.value().parse().unwrap_or(0);
                                // The figures start again, so that the median is of flashes at this offset.
                                restart.borrow_mut().clear();
                                // Kept for every page and the next visit; the engine glides to it.
                                slider.set_offset_ms(ms);
                            }
                        }
                        button {
                            id: "offset-reset",
                            class: BUTTON_QUIET,
                            onclick: move |_| {
                                restart_reset.borrow_mut().clear();
                                reset.set_offset_ms(0);
                            },
                            "Reset to 0"
                        }
                    }
                    span { class: "text-xs text-slate-500", "-300 ms .. +300 ms; positive puts the pictures ahead of the sound; kept across pages and visits" }
                }
            }
            p { class: "font-mono text-base", id: "stamp-figure", "{stamp_figure}" }
            p { class: "font-mono text-base", id: "beat-figure", "{figure}" }
            div { class: "mt-2 flex flex-wrap items-center gap-4 font-mono text-xs text-slate-700",
                span { id: "delay-readout", "output delay: the browser reports {engine.reported_output_delay() * 1000.0:.1} ms; taken off the time as heard {engine.output_delay() * 1000.0:.1} ms" }
                for (id, label, choice) in [("delay-reported", "use the browser's figure", OutputDelay::Reported), ("delay-fixed", "use my own figure", OutputDelay::Fixed(fixed_ms as f64 / 1000.0)), ("delay-zero", "take nothing off", OutputDelay::Zero)] {
                    label { class: "flex items-center gap-1",
                        input {
                            id: id,
                            r#type: "radio",
                            name: "output-delay",
                            checked: std::mem::discriminant(&delay) == std::mem::discriminant(&choice),
                            onchange: {
                                let demo = delay_choice.clone();
                                move |_| demo.set_output_delay(choice)
                            },
                        }
                        "{label}"
                    }
                }
                if matches!(delay, OutputDelay::Fixed(_)) {
                    label { class: "flex items-center gap-1",
                        input {
                            id: "delay-fixed-ms",
                            r#type: "range",
                            min: "0",
                            max: "400",
                            step: "5",
                            value: "{fixed_ms}",
                            oninput: move |e| {
                                let ms: f64 = e.value().parse().unwrap_or(0.0);
                                delay_fixed.set_output_delay(OutputDelay::Fixed(ms / 1000.0));
                            }
                        }
                        "{fixed_ms} ms"
                    }
                }
            }
            p { class: READOUT, "flags measured: {list.len()}   stamps measured: {stamps.len()}   beats seen {beats}   time as heard {at:.3}" }
        }
        Panel { title: "Now",
            if let Some(a) = analysis {
                p { class: "font-mono text-lg leading-none text-indigo-700", "{wave_text(&a.waveform)}" }
                p { class: READOUT, id: "analysis-numbers", "loudness {a.loudness:.3}   beat strength {a.beat_strength:.3}   analysis at {a.time:.3}" }
                Bar { value: a.loudness as f64, label: "loudness".to_string() }
                Bar { value: a.beat_strength as f64, label: "beat strength".to_string() }
                for (k, band) in a.spectrum.iter().enumerate() {
                    Bar { value: *band as f64, label: format!("band {k}") }
                }
            } else {
                p { class: READOUT, id: "analysis-numbers", "nothing to analyse" }
            }
        }
    }
}
