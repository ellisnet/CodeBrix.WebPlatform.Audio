//! The timeline panel: the state, the time as heard, the rate (sound follows: pitch shifts), pause, a timeline seek,
//! the output delay, what the application's calibration offset does (set on the Analysis page, where its effect can
//! be seen), and what happens when the page is hidden.

use codebrix_audio::browser::{OggStream, SoundOptions, StreamOptions};
use dioxus::prelude::*;

use crate::demo::{clock, ensure_effect, use_demo, use_on_stop_everything, use_page_audio, TrackSource};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};
use crate::web;

/// The page.
#[component]
pub fn TimelinePanel() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let page = use_page_audio("timeline");
    let mut stream = use_signal(|| None::<OggStream>);
    use_on_stop_everything(move || stream.set(None));
    let mut note = use_signal(String::new);
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            let _ = ensure_effect(&engine, "tock", "tock.flac", SoundOptions::in_group("effects")).await;
        }
    });
    let keep = web::query_value("when-hidden").as_deref() == Some("keep-playing");
    let (play, pause, resume, back, ahead, tick) = (page.clone(), page.clone(), page.clone(), engine.clone(), engine.clone(), page.clone());
    let rates = [0.0, 0.5, 0.8, 1.0, 1.25, 2.0];
    let position = stream().and_then(|s| s.position());
    rsx! {
        PageHead { title: "The timeline",
            p {
                "One timeline for pictures and sound: frame time until audio starts, then the audio clock, without a "
                "jump; reported AS HEARD (the browser's output delay taken off, plus the application's offset). The "
                "rate is the sound's speed: pitch follows. Rate 0 stands still, like a pause."
            }
        }
        Panel { title: "State",
            p { class: READOUT, "status {engine.status():?}   timeline {engine.timeline_state():?}   time as heard {clock(engine.now())}   rate {engine.rate():.2}   seek count {engine.seek_count()}" }
            p { class: READOUT, "output delay taken off {engine.output_delay() * 1000.0:.1} ms   context sample rate {engine.sample_rate()} Hz   track position {position.map(clock).unwrap_or_else(|| \"-\".to_string())}" }
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.close();
                        }
                        match play.open_track("music", TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music")) {
                            Ok(s) => stream.set(Some(s)),
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    "Play music.ogg"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // The engine's pause (the whole timeline): undone when the page is left.
                        pause.engine().pause();
                        pause.on_leave("pause", |engine| engine.resume());
                    },
                    "Pause"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        resume.undo_now("pause");
                        resume.engine().resume();
                    },
                    "Resume"
                }
                button { class: BUTTON_QUIET, onclick: move |_| back.seek(back.now() - 10.0), "Timeline -10 s" }
                button { class: BUTTON_QUIET, onclick: move |_| ahead.seek(ahead.now() + 10.0), "Timeline +10 s" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let at = tick.engine().now() + 0.1;
                        for k in 0..8 {
                            let _ = tick.play("tock", at + k as f64 * 0.5);
                        }
                    },
                    "Eight tocks on the timeline"
                }
            }
            Row {
                for rate in rates {
                    button {
                        class: BUTTON_QUIET,
                        onclick: {
                            let page = page.clone();
                            move |_| {
                                // The rate of the whole engine: put back to 1 when the page is left.
                                page.engine().set_rate(rate);
                                page.on_leave("rate", |engine| engine.set_rate(1.0));
                            }
                        },
                        "rate {rate}"
                    }
                }
            }
            p { class: READOUT, "the rate and a pause are put back (rate 1, running) when this page is left" }
            Note { text: note() }
        }
        Panel { title: "The calibration offset",
            p { class: "text-sm text-slate-700",
                "The application's offset (set_application_offset) moves the TIME AS HEARD, and with it every picture "
                "drawn from that time - a flash, a moving object, a beat indicator - against the sound: +50 ms puts the "
                "pictures 50 ms AHEAD of the sound, -50 ms 50 ms behind (taken over gradually, 0.2 s of offset per "
                "second: no jump, not a seek). Nothing audible changes, and nothing on this "
                "page is a picture of the sound, so here it shows only in the time read-out, which gains or loses the "
                "offset just as gradually. It is for "
                "lining pictures up with a device whose real output delay differs from the one the browser reports "
                "(wireless headphones). To see it act, use the offset slider beside the BEAT flash on the "
                Link { to: crate::routes::Route::Analysis {}, class: "text-indigo-700 underline", "Analysis page" }
                " with the 2-second click track. It is a setting of your equipment, not of a page: it stays as set on "
                "every page and is kept in the browser for the next visit (the state line shows it)."
            }
        }
        Panel { title: "When the page is hidden",
            p {
                class: READOUT,
                if keep { "This page was opened with ?when-hidden=keep-playing: sound goes on while the page is hidden (another tab in front), the timeline with it." } else { "Sound pauses with the picture while the page is hidden and both go on when it is shown again (the default). Open the page with ?when-hidden=keep-playing for a music player's behaviour." }
            }
            Row {
                a { class: "text-indigo-700 underline", href: "/timeline?when-hidden=keep-playing", "Reload with keep-playing" }
                a { class: "text-indigo-700 underline", href: "/timeline", "Reload with the default" }
            }
        }
    }
}
