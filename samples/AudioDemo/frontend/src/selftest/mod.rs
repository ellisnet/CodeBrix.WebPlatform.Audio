//! The self-test: every feature of the engine exercised without a person, measured where it can be measured, one
//! PASS or FAIL line per check in the page and the console, and a summary in the page's title ("DONE n passed, m
//! failed"), so that a browser without a screen can run it and its result be read back.
//!
//! Address switches (with `?selftest`, read at start-up):
//!   &quick            the long checks shortened (the long stream 30 s instead of 130 s)
//!   &only=a,b         only the checks whose names start with one of these
//!   &hide             also the page-hidden check: the page asks its driver (over the debugging protocol) to put it in
//!                     the background and back ("ACTION hide" / "ACTION show" in the console)
//!   &click            audio is not allowed to start by itself: the page asks its driver for a click ("ACTION click")
//!                     after checking what happens before audio starts
//!
//! What it hears comes from a recorder on the engine's output (capture.rs), so that what is measured is what the
//! browser played: sample positions, levels, frequencies, seams.

mod capture;
mod checks_cuts;
mod checks_fixes;
mod checks_mix;
mod checks_page;
mod checks_sync;
mod checks_streams;
mod checks_timeline;

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use codebrix_audio::browser::{AudioEngine, EngineEvent, OggStream, StreamOptions};
use codebrix_audio::track::{TrackEvent, TrackState};
use dioxus::prelude::*;

use crate::demo::{open_track, use_demo, Demo, TrackSource};
use crate::ui::{PageHead, BUTTON, READOUT};
use crate::web;

pub use capture::Recorder;

/// What a check reports: Ok(details) for PASS, Err(details) for FAIL.
pub type Outcome = Result<String, String>;

/// What the checks share.
pub struct Ctx {
    /// The page's engine.
    pub engine: AudioEngine,
    /// The page's shared state (the engine's event log).
    pub demo: Demo,
    /// The recorder on the engine's output (None when it could not be made).
    pub recorder: Option<Recorder>,
    /// The audio context's sample rate.
    pub rate: f64,
    /// The long checks shortened.
    pub quick: bool,
}

impl Ctx {
    /// The recorder, or a FAIL.
    pub fn rec(&self) -> Result<&Recorder, String> {
        self.recorder.as_ref().ok_or_else(|| "no recorder (see the recorder check)".to_string())
    }

    /// The engine events seen from index `from` of the log on.
    pub fn events_since(&self, from: usize) -> Vec<EngineEvent> {
        self.demo.log.borrow().iter().skip(from).map(|(_, e)| e.clone()).collect()
    }

    /// The length of the engine's event log now.
    pub fn log_len(&self) -> usize {
        self.demo.log.borrow().len()
    }
}

struct Report {
    lines: Signal<Vec<String>>,
    passed: usize,
    failed: usize,
    slow_updates: Rc<RefCell<Vec<(f64, f64)>>>,
}

impl Report {
    fn line(&mut self, text: String) {
        web::console_log(&text);
        self.lines.write().push(text);
    }

    fn check(&mut self, name: &str, outcome: Outcome) {
        match outcome {
            Ok(detail) => {
                self.passed += 1;
                self.line(format!("PASS {name}: {detail}"));
            }
            Err(detail) => {
                self.failed += 1;
                self.line(format!("FAIL {name}: {detail}"));
            }
        }
    }
}

/// Ok when `condition`, with `detail`; else Err with it.
pub fn verdict(condition: bool, detail: String) -> Outcome {
    if condition {
        Ok(detail)
    } else {
        Err(detail)
    }
}

/// Waits until `condition` holds (checked every 20 ms), at most `seconds`; true when it held.
pub async fn wait_for(seconds: f64, mut condition: impl FnMut() -> bool) -> bool {
    let until = web::now_ms() + seconds * 1000.0;
    while web::now_ms() < until {
        if condition() {
            return true;
        }
        web::sleep_ms(20.0).await;
    }
    condition()
}

/// Opens an Ogg stream on a backend track and starts its request loop.
pub fn open(engine: &AudioEngine, name: &str, source: TrackSource, options: StreamOptions) -> Result<OggStream, String> {
    open_track(engine, name, source, options)
}

/// Waits until a stream plays (its first samples scheduled), at most `seconds`; the events it gave meanwhile.
pub async fn wait_playing(stream: &OggStream, seconds: f64) -> Result<Vec<TrackEvent>, String> {
    let mut events = Vec::new();
    let playing = wait_for(seconds, || {
        events.extend(stream.take_events());
        stream.state() == TrackState::Playing
    })
    .await;
    if playing {
        Ok(events)
    } else {
        Err(format!("the stream did not start playing within {seconds} s: state {:?}, events {events:?}", stream.state()))
    }
}

/// Runs one check when it is chosen (`&only=`).
async fn run_check<F: Future<Output = Outcome>>(report: &mut Report, only: &[String], name: &str, check: F) {
    if !only.is_empty() && !only.iter().any(|o| name.starts_with(o.as_str())) {
        return;
    }
    web::console_log(&format!("RUNNING {name}"));
    let slow_before = report.slow_updates.borrow().len();
    let outcome = check.await;
    report.check(name, outcome);
    let slow: Vec<f64> = report.slow_updates.borrow().iter().skip(slow_before).map(|(_, took)| *took).collect();
    if !slow.is_empty() {
        let longest = slow.iter().cloned().fold(0.0, f64::max);
        report.line(format!("  note: {} engine updates took more than 8 ms during \"{name}\" (the longest {longest:.1} ms)", slow.len()));
    }
    // A moment of silence between checks, so that one check's tail is not in the next one's recording.
    web::sleep_ms(300.0).await;
}

async fn run(demo: Demo, lines: Signal<Vec<String>>) {
    let mut report = Report { lines, passed: 0, failed: 0, slow_updates: demo.slow_updates.clone() };
    let engine = demo.engine.clone();
    report.line(format!("START self-test ({})", web::query_value("only").map_or("all checks".to_string(), |o| format!("only {o}"))));
    let only: Vec<String> = web::query_value("only").map(|v| v.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default();
    let quick = web::query_flag("quick");
    let mut ctx = Ctx { engine: engine.clone(), demo: demo.clone(), recorder: None, rate: engine.sample_rate() as f64, quick };

    // Before and at the start of the audio (with &click the page asks its driver for the first click).
    let outcome = checks_timeline::start(&ctx).await;
    report.check("start on the first action", outcome);
    if !engine.audio_started() {
        let summary = format!("DONE {} passed, {} failed (audio never started)", report.passed, report.failed);
        web::set_title(&summary);
        report.line(summary);
        return;
    }
    let outcome = match Recorder::start(&engine).await {
        Ok(recorder) => {
            let detail = format!("script processor on the engine's output and its pilot, latency {} samples, the reference click at the pilot's sample {:?} (0: they agree), context at {} Hz", recorder.latency(), recorder.reference_check(), recorder.rate());
            ctx.recorder = Some(recorder);
            Ok(detail)
        }
        Err(error) => Err(error),
    };
    report.check("recorder", outcome);

    run_check(&mut report, &only, "clock smoothness", checks_timeline::clock_smoothness(&ctx)).await;
    run_check(&mut report, &only, "providers and seek count", checks_timeline::providers(&ctx)).await;
    run_check(&mut report, &only, "exact start times", checks_mix::exact_starts(&ctx)).await;
    run_check(&mut report, &only, "formats", checks_mix::formats(&ctx)).await;
    run_check(&mut report, &only, "stream joins 48 kHz source", checks_streams::joins(&ctx, "tone500-48k.ogg", 500.0)).await;
    run_check(&mut report, &only, "stream joins 44.1 kHz source", checks_streams::joins(&ctx, "tone441-44k.ogg", 441.0)).await;
    run_check(&mut report, &only, "seek exact sample", checks_streams::seek_exact(&ctx)).await;
    run_check(&mut report, &only, "file cut out of a live stream", checks_streams::cut_file(&ctx)).await;
    run_check(&mut report, &only, "whole-track loop", checks_streams::whole_loop(&ctx)).await;
    run_check(&mut report, &only, "loop section", checks_streams::section_loop(&ctx)).await;
    run_check(&mut report, &only, "stream without seeking", checks_streams::plain(&ctx)).await;
    run_check(&mut report, &only, "file changed between reads", checks_streams::changing(&ctx)).await;
    run_check(&mut report, &only, "underrun runs on", checks_streams::underrun_run_on(&ctx)).await;
    run_check(&mut report, &only, "underrun waits", checks_streams::underrun_wait(&ctx)).await;
    run_check(&mut report, &only, "replay after the end", checks_streams::replay(&ctx)).await;
    run_check(&mut report, &only, "read in bounded parts", checks_streams::read_by_parts(&ctx)).await;
    run_check(&mut report, &only, "pause and resume", checks_timeline::pause_resume(&ctx)).await;
    run_check(&mut report, &only, "rate", checks_timeline::rate(&ctx)).await;
    run_check(&mut report, &only, "timeline seek", checks_timeline::timeline_seek(&ctx)).await;
    run_check(&mut report, &only, "pause one stream and one copy", checks_timeline::pause_one(&ctx)).await;
    run_check(&mut report, &only, "interruption", checks_timeline::interruption(&ctx)).await;
    run_check(&mut report, &only, "output delay", checks_timeline::output_delay(&ctx)).await;
    run_check(&mut report, &only, "copy limit", checks_mix::copy_limit(&ctx)).await;
    run_check(&mut report, &only, "sound position", checks_mix::sound_position(&ctx)).await;
    run_check(&mut report, &only, "sound speed", checks_mix::sound_speed(&ctx)).await;
    run_check(&mut report, &only, "groups, master, mute, fades", checks_mix::mixing(&ctx)).await;
    run_check(&mut report, &only, "cross-fade", checks_mix::cross_fade(&ctx)).await;
    run_check(&mut report, &only, "pan", checks_mix::pan(&ctx)).await;
    run_check(&mut report, &only, "positional", checks_mix::positional(&ctx)).await;
    run_check(&mut report, &only, "effects", checks_mix::effects(&ctx)).await;
    run_check(&mut report, &only, "own samples", checks_mix::raw(&ctx)).await;
    run_check(&mut report, &only, "analysis", checks_mix::analysis(&ctx)).await;
    run_check(&mut report, &only, "looped buzz", checks_page::looped_buzz(&ctx)).await;
    run_check(&mut report, &only, "analysis sources", checks_page::analysis_sources(&ctx)).await;
    run_check(&mut report, &only, "raw stream stop", checks_page::raw_stop(&ctx)).await;
    if only.is_empty() || only.iter().any(|o| "click marker ends with its track".starts_with(o.as_str())) {
        report.check("click marker ends with its track", checks_page::click_marker_ends(&ctx));
    }
    run_check(&mut report, &only, "cuts without a click", checks_cuts::cuts(&ctx)).await;
    run_check(&mut report, &only, "two-second clicks: beat timing and the offset", checks_sync::two_second_clicks(&ctx)).await;
    run_check(&mut report, &only, "beat stamps: fast clicks and music kicks", checks_sync::beat_stamps(&ctx)).await;
    run_check(&mut report, &only, "prompt changes: hook and pulled source", checks_fixes::prompt_changes(&ctx)).await;
    run_check(&mut report, &only, "smooth changes: moving source and distortion sweep", checks_fixes::smooth_changes(&ctx)).await;
    run_check(&mut report, &only, "stop_all and timeline holds", checks_fixes::stop_all_and_holds(&ctx)).await;
    run_check(&mut report, &only, "muted group", checks_fixes::muted_group(&ctx)).await;
    run_check(&mut report, &only, "decoding speed", checks_streams::decoding_speed(&ctx)).await;
    run_check(&mut report, &only, "long stream drift and memory", checks_streams::long_stream(&ctx)).await;
    if web::query_flag("hide") {
        run_check(&mut report, &only, "page hidden", checks_timeline::hidden(&ctx)).await;
        run_check(&mut report, &only, "cut: page hidden and shown", checks_cuts::hidden_cut(&ctx)).await;
    }
    run_check(&mut report, &only, "frame-loop helper", checks_timeline::frame_loop(&ctx)).await;
    run_check(&mut report, &only, "dropping an engine unregisters it", checks_timeline::drop_engine(&ctx)).await;

    let recorded = ctx.recorder.as_ref().map_or_else(|| "no recorder".to_string(), Recorder::summary);
    report.line(format!("recorder during the run: {recorded}"));
    let summary = format!("DONE {} passed, {} failed", report.passed, report.failed);
    web::set_title(&summary);
    report.line(summary);
}

/// The self-test page.
#[component]
pub fn SelfTest() -> Element {
    let demo = use_demo();
    let lines = use_signal(Vec::<String>::new);
    let running = use_hook(|| Rc::new(RefCell::new(false)));
    let started = running.clone();
    let auto = demo.clone();
    use_hook(move || {
        if web::query_flag("selftest") {
            *started.borrow_mut() = true;
            spawn(run(auto.clone(), lines));
        }
    });
    let again = demo.clone();
    rsx! {
        PageHead { title: "Self-test",
            p {
                "Runs every check of the engine without a person and says PASS or FAIL for each, with what was measured "
                "(what the browser played is recorded from the engine's output). Open the address with ?selftest to "
                "run it at once; the page's title then ends as \"DONE n passed, m failed\". A full run takes several "
                "minutes and plays sound."
            }
        }
        button {
            class: BUTTON,
            onclick: move |_| {
                if !*running.borrow() {
                    *running.borrow_mut() = true;
                    spawn(run(again.clone(), lines));
                }
            },
            "Run the self-test"
        }
        div { class: "mt-4 space-y-1",
            for line in lines() {
                p { class: if line.starts_with("FAIL") { "font-mono text-xs text-red-700" } else { READOUT }, "{line}" }
            }
        }
    }
}
