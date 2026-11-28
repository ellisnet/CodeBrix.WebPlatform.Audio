//! The start page: what the sample shows, the audio's state, and starting it on the first click.

use codebrix_audio::browser::SoundOptions;
use codebrix_webplatform::timeline::{audio_provider, clock_provider};
use dioxus::prelude::*;

use crate::demo::{clock, ensure_effect, use_demo, use_page_audio};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, READOUT};

/// The start page.
#[component]
pub fn Home() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let page = use_page_audio("start");
    let mut note = use_signal(String::new);
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            if let Err(error) = ensure_effect(&engine, "chime", "chime.flac", SoundOptions::in_group("effects")).await {
                note.set(format!("Error: {error}"));
            }
        }
    });
    let provider_now = clock_provider().map(|p| clock(p.now())).unwrap_or_else(|| "none registered".to_string());
    let sound_provider = if audio_provider().is_some() { "registered" } else { "none registered" };
    let play = page.clone();
    let through_platform = engine.clone();
    rsx! {
        PageHead { title: "Sound for a CodeBrix.WebPlatform page",
            p {
                "Every page of this sample uses the one audio engine of codebrix-audio. Browsers let a page make sound "
                "only after a click, tap or key: until then the engine says NotStarted and the timeline runs on frame "
                "time. The first click anywhere on the page (or the Start audio button above) starts the audio, and the "
                "audio clock takes over the timeline from the same value, without a jump."
            }
        }
        Panel { title: "The audio's state",
            p { class: READOUT, id: "home-status", "status: {engine.status():?}   started: {engine.audio_started()}   context sample rate: {engine.sample_rate()} Hz" }
            p { class: READOUT, "time as heard: {clock(engine.now())}   output delay taken off: {engine.output_delay() * 1000.0:.1} ms" }
            p { class: READOUT, "the platform's clock provider: {provider_now}   sound provider: {sound_provider}" }
            Row {
                button { class: BUTTON, onclick: move |_| { let _ = play.play("chime", play.engine().now()); }, "Play the chime now" }
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        // The same sound through the platform's sound provider, by name, half a second from now
                        // (what a graphics layer that knows nothing of audio does).
                        if let Some(provider) = audio_provider() {
                            let _ = provider.play("chime", through_platform.now() + 0.5);
                        }
                    },
                    "Play it through the platform's sound provider in 0.5 s"
                }
            }
            Note { text: note() }
        }
        Panel { title: "The engine's events",
            for line in (demo.events)().iter().rev() {
                p { class: READOUT, "{line}" }
            }
        }
    }
}
