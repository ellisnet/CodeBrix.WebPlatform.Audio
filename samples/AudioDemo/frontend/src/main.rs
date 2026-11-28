//! The AudioDemo application, served at the site root: one page per feature group of codebrix-audio, each usable by a
//! person (buttons, sliders, read-outs) and each showing numbers that can be checked, and a self-test page that runs
//! every feature without a person when the address carries `?selftest` (one PASS or FAIL line per check, in the page
//! and the console, and a summary in the page's title).
//!
//! ONE audio engine for the whole page, made at start-up (making it needs no user action): it registers itself as the
//! platform's clock and sound providers and starts the audio at the first click, tap or key. The application's own
//! frame loop calls its update every frame. Address switches, read once at start-up:
//!   ?rate=44100                   the audio context at that sample rate (default: the device's own);
//!   ?when-hidden=keep-playing     sound goes on while the page is hidden (default: it pauses with the picture);
//!   ?glide=0                      positions and glided effect parameters change at once (default: over a frame);
//!   ?selftest                     the self-test page runs by itself (see selftest/mod.rs for its own switches).

mod demo;
mod generated;
mod layout;
mod pages;
mod routes;
mod selftest;
mod ui;
mod web;

use codebrix_audio::browser::{AudioEngine, EngineOptions, WhenHidden};
use dioxus::prelude::*;

use crate::demo::Demo;
use crate::routes::Route;

/// The stylesheet the platform generates with Tailwind (build output, in assets/generated/).
const TAILWIND_CSS: Asset = asset!("/assets/generated/tailwind.css");
/// The site icon (the CodeBrix icon as an .ico file). Served without a hash suffix, at the fixed path `index.html`
/// also links, so the browser finds it before the application has started.
const FAVICON: Asset = asset!("/assets/favicon.ico", AssetOptions::builder().with_hash_suffix(false));

fn main() {
    web::keep_start_query();
    dioxus::launch(App);
}

/// The engine's options from the address switches.
fn engine_options() -> EngineOptions {
    let mut options = EngineOptions::default();
    if let Some(rate) = web::query_value("rate").and_then(|v| v.parse::<f32>().ok()) {
        options.sample_rate = Some(rate);
    }
    if web::query_value("when-hidden").as_deref() == Some("keep-playing") {
        options.when_hidden = WhenHidden::KeepPlaying;
    }
    // The calibration offset kept from the last visit, in use from the start (no glide). The self-test starts
    // from none, whatever was kept.
    if !web::query_flag("selftest") {
        options.application_offset = demo::saved_offset_ms() as f64 / 1000.0;
    }
    // ?glide=0: positions and glided effect parameters change at once (the old behaviour), for comparison.
    if let Some(glide) = web::query_value("glide").and_then(|v| v.parse::<f64>().ok()) {
        options.glide = glide.max(0.0);
    }
    options
}

#[component]
fn App() -> Element {
    // The platform's REST client, set up for this backend, on the first render.
    use_hook(generated::configure_platform);
    let made = use_hook(|| AudioEngine::new(engine_options()).map_err(|e| e.to_string()));
    let frame = use_signal(|| 0u64);
    let update_ms = use_signal(|| 0.0f64);
    let update_max_ms = use_signal(|| 0.0f64);
    let events = use_signal(Vec::<String>::new);
    let log = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
    let slow_updates = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
    let playing = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(demo::Playing::default())));
    let stopped_all = use_signal(|| 0u64);
    let offset_ms = use_signal(|| if web::query_flag("selftest") { 0 } else { demo::saved_offset_ms() });
    let output_delay = use_signal(codebrix_audio::browser::OutputDelay::default);
    let demo = made.as_ref().ok().map(|engine| Demo { engine: engine.clone(), frame, update_ms, update_max_ms, events, log: log.clone(), slow_updates: slow_updates.clone(), playing: playing.clone(), stopped_all, offset_ms, output_delay });
    use_context_provider(|| demo.clone());
    use_hook(|| {
        if let Some(demo) = demo.clone() {
            spawn(demo.run_frames());
        }
    });
    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }
        document::Link { rel: "icon", r#type: "image/x-icon", href: FAVICON }
        match made {
            Ok(_) => rsx! { Router::<Route> {} },
            Err(error) => rsx! {
                main { class: "mx-auto max-w-3xl p-6",
                    h1 { class: "text-2xl font-semibold", "AudioDemo" }
                    p { class: "mt-4 text-red-700", "This browser offers no audio: {error}" }
                }
            },
        }
    }
}
