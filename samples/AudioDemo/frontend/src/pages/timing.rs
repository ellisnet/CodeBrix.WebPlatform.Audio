//! Effects at exact times: a metronome and a drum pattern scheduled on the timeline ahead of time, so every beat
//! starts on its sample whatever the page's frames do.

use codebrix_audio::browser::SoundOptions;
use dioxus::prelude::*;

use crate::demo::{clock, ensure_effect, use_demo, use_on_stop_everything, use_page_audio};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};
use crate::web;

/// Beats a minute.
const TEMPO: f64 = 120.0;

/// The page.
#[component]
pub fn Timing() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let mut note = use_signal(String::new);
    let mut scheduled = use_signal(Vec::<String>::new);
    let mut running = use_signal(|| false);
    let page = use_page_audio("exact times");
    use_on_stop_everything(move || running.set(false));
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file) in [("tick", "tick.flac"), ("tock", "tock.flac"), ("kick", "kick.flac"), ("snare", "snare.flac")] {
                if let Err(error) = ensure_effect(&engine, name, file, SoundOptions::in_group("effects")).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
    // The running metronome: every frame, every beat that falls in the next half second and is not yet scheduled is
    // scheduled at its exact time (the usual look-ahead scheduler; the frames only decide WHEN a beat is asked for,
    // never when it sounds).
    let looper = page.clone();
    use_future(move || {
        let page = looper.clone();
        let engine = page.engine().clone();
        async move {
            let mut next_beat: Option<(u64, f64)> = None;
            loop {
                web::next_frame().await;
                if !running() {
                    next_beat = None;
                    continue;
                }
                let now = engine.now();
                let (mut index, mut at) = next_beat.unwrap_or((0, now + 0.1));
                while at < now + 0.5 {
                    let name = if index % 4 == 0 { "tock" } else { "tick" };
                    let _ = page.play(name, at);
                    index += 1;
                    at += 60.0 / TEMPO;
                }
                next_beat = Some((index, at));
            }
        }
    });
    let bars = page.clone();
    let drums = page.clone();
    rsx! {
        PageHead { title: "Effects at exact times",
            p {
                "Sounds are started at TIMELINE times, scheduled ahead on the browser's audio clock, so a beat lands on "
                "its sample even when a frame of the page is late. The metronome below asks for each beat half a second "
                "ahead; the four bars are all scheduled at once."
            }
        }
        Panel { title: "Metronome, 120 beats a minute",
            Row {
                button { class: BUTTON, onclick: move |_| running.set(!running()), if running() { "Stop the metronome" } else { "Start the metronome" } }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let start = bars.engine().now() + 0.3;
                        let mut lines = Vec::new();
                        for beat in 0..16 {
                            let at = start + beat as f64 * 60.0 / TEMPO;
                            let name = if beat % 4 == 0 { "tock" } else { "tick" };
                            match bars.play(name, at) {
                                Ok(id) => lines.push(format!("{name} {id:?} at {}", clock(at))),
                                Err(error) => lines.push(format!("Error: {error}")),
                            }
                        }
                        scheduled.set(lines);
                    },
                    "Schedule four bars at once"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // Kick on every beat, snare on beats 2 and 4, ticks on the off-beats: two bars.
                        let start = drums.engine().now() + 0.3;
                        let beat = 60.0 / TEMPO;
                        let mut lines = Vec::new();
                        for k in 0..8 {
                            let at = start + k as f64 * beat;
                            let _ = drums.play("kick", at);
                            if k % 2 == 1 {
                                let _ = drums.play("snare", at);
                            }
                            let _ = drums.play("tick", at + beat / 2.0);
                            lines.push(format!("beat {} at {}", k + 1, clock(at)));
                        }
                        scheduled.set(lines);
                    },
                    "Play a two-bar drum pattern"
                }
            }
            Note { text: note() }
            p { class: READOUT, "now: {clock(engine.now())}" }
            for line in scheduled() {
                p { class: READOUT, "{line}" }
            }
        }
    }
}
