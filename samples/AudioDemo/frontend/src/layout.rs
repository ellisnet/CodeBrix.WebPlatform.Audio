//! The one layout: the navigation, the engine's state line (with the button that starts the audio, the one that stops
//! everything, and the calibration offset in use), what is playing and the mix (so that "why is this silent" can be
//! answered on every page), the page.

use dioxus::prelude::*;

use codebrix_audio::browser::{PlayingKind, PlayingState};

use crate::demo::{clock, use_demo};
use crate::routes::Route;
use crate::web;

/// The navigation entries: route and label.
fn entries() -> Vec<(Route, &'static str)> {
    vec![
        (Route::Home {}, "Start"),
        (Route::Timing {}, "Exact times"),
        (Route::Formats {}, "Formats"),
        (Route::Streaming {}, "Streaming"),
        (Route::Loops {}, "Loops"),
        (Route::Mixing {}, "Mixing"),
        (Route::Positional {}, "Positional"),
        (Route::Effects {}, "Effects"),
        (Route::RawSamples {}, "Own samples"),
        (Route::Analysis {}, "Analysis"),
        (Route::TimelinePanel {}, "Timeline"),
        (Route::SelfTest {}, "Self-test"),
    ]
}

/// The layout around every page.
#[component]
pub fn SiteLayout() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let status = engine.status();
    let now = clock(engine.now());
    let rate = engine.rate();
    let update = (demo.update_ms)();
    let hidden_mode = if web::query_value("when-hidden").as_deref() == Some("keep-playing") { "keeps playing" } else { "pauses" };
    let start = engine.clone();
    let stop = demo.clone();
    let mut stopped = use_signal(|| None::<usize>);
    let (sounds, streams, raw_streams) = demo.playing.borrow().counts(&engine);
    let offset_target = (demo.offset_ms)();
    let offset_in_use = engine.application_offset_in_use() * 1000.0;
    let playing = engine.playing();
    let holding = playing.iter().filter(|p| p.holds_timeline).count();
    let mix = engine.mix_overview();
    let groups: Vec<String> = mix.groups.iter().map(|(name, g)| format!("{name} {:.2}{}", g.volume, if g.muted { " MUTED" } else { "" })).collect();
    let lines: Vec<String> = playing
        .iter()
        .map(|p| {
            let kind = match p.kind {
                PlayingKind::Sound => "sound",
                PlayingKind::Stream => "stream",
                PlayingKind::RawStream => "raw stream",
            };
            let state = match &p.state {
                PlayingState::Stream(s) => format!("{s:?}"),
                other => format!("{other:?}"),
            };
            let silent = if p.heard_gain <= 0.0 && matches!(p.state, PlayingState::Sounding | PlayingState::Stream(_)) { " - SILENCED BY THE MIX (group or master at 0 or muted)" } else { "" };
            format!(
                "{} ({kind}, group {}) {state}, heard at {:.2}{}{silent}",
                p.name,
                p.group.as_deref().unwrap_or("-"),
                p.heard_gain,
                if p.holds_timeline { ", HOLDS THE TIMELINE" } else { "" }
            )
        })
        .collect();
    let summary = format!(
        "what is playing: {}{}   master {:.2}{}   groups: {}",
        playing.len(),
        if holding > 0 { format!(", {holding} holding the timeline") } else { String::new() },
        mix.master_volume,
        if mix.master_muted { " MUTED" } else { "" },
        if groups.is_empty() { "none yet".to_string() } else { groups.join(", ") }
    );
    rsx! {
        div { class: "min-h-dvh",
            header { class: "border-b border-slate-200 bg-slate-50",
                nav { class: "mx-auto flex max-w-5xl flex-wrap gap-x-4 gap-y-1 px-4 py-3 text-sm",
                    span { class: "font-semibold text-indigo-700", "AudioDemo" }
                    for (route, label) in entries() {
                        Link { to: route, class: "text-slate-700 hover:text-indigo-700", active_class: "font-semibold text-indigo-700", "{label}" }
                    }
                }
                div { class: "mx-auto flex max-w-5xl flex-wrap items-center gap-x-6 gap-y-1 px-4 pb-3 font-mono text-xs text-slate-600",
                    span { id: "status", "audio: {status:?}" }
                    span { id: "now", "time as heard: {now}" }
                    span { "rate: {rate:.2}" }
                    span { "engine update: {update:.2} ms" }
                    span { "page hidden: sound {hidden_mode}" }
                    span { id: "offset",
                        "calibration offset: {offset_target:+} ms (in use {offset_in_use:+.0} ms) "
                        Link { to: Route::Analysis {}, class: "text-indigo-700 underline", "set it" }
                    }
                    button {
                        id: "stop-everything",
                        class: "rounded bg-red-700 px-3 py-1 font-sans text-white hover:bg-red-600",
                        title: "Stops every sound and stream the engine holds (faded), and any hold a stream has on the timeline",
                        onclick: move |_| stopped.set(Some(stop.stop_everything())),
                        "Stop everything"
                    }
                    if let Some(n) = stopped() {
                        span { id: "stopped-count", "stopped {n}" }
                    }
                    span { id: "tracked", "started by the pages: {sounds} sounds, {streams} streams, {raw_streams} raw streams" }
                    if !engine.audio_started() {
                        button {
                            id: "start-audio",
                            class: "rounded bg-indigo-600 px-3 py-1 font-sans text-white hover:bg-indigo-500",
                            onclick: move |_| start.start(),
                            "Start audio"
                        }
                    }
                }
                details { id: "playing", class: "mx-auto max-w-5xl px-4 pb-3 font-mono text-xs text-slate-600",
                    summary { class: "cursor-pointer", "{summary}" }
                    for line in lines {
                        p { "{line}" }
                    }
                }
            }
            main { class: "mx-auto max-w-5xl px-4 py-6", Outlet::<Route> {} }
        }
    }
}
