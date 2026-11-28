//! Groups, the master volume, mute, timed fades, a cross-fade between two tracks, and left-right pan.

use codebrix_audio::browser::{AudioEngine, OggStream, PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::effects::ParamChange;
use codebrix_audio::mixing::{cross_fade, Fade};
use dioxus::prelude::*;

use crate::demo::{ensure_effect, use_demo, use_on_stop_everything, use_page_audio, PageAudio, TrackSource};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};

/// A slider from 0 to 1 that calls `change` with its value.
#[component]
fn Slider(label: String, value: f64, min: f64, change: EventHandler<f64>) -> Element {
    rsx! {
        label { class: "flex items-center gap-2 font-mono text-xs",
            span { class: "w-28", "{label}" }
            input { r#type: "range", min: "{min}", max: "1", step: "0.01", value: "{value}", oninput: move |e| change.call(e.value().parse().unwrap_or(0.0)) }
            span { "{value:.2}" }
        }
    }
}

/// Keeps, before the page first changes `group`, the undo that puts its volume and mute back as they were.
fn keep_group(page: &PageAudio, group: &'static str) {
    let before = page.engine().group(group);
    page.on_leave(group, move |engine: &AudioEngine| {
        let now = engine.now();
        let _ = engine.set_group_volume(group, ParamChange::Ramp { to: before.volume, duration: 0.02 }, now);
        let _ = engine.set_group_muted(group, before.muted, now);
    });
}

/// Keeps, before the page first changes the master volume, the undo that puts it back to 1.
fn keep_master(page: &PageAudio) {
    page.on_leave("master", |engine: &AudioEngine| {
        let _ = engine.set_master_volume(ParamChange::Ramp { to: 1.0, duration: 0.02 }, engine.now());
    });
}

/// The page.
#[component]
pub fn Mixing() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let page = use_page_audio("mixing");
    let mut tracks = use_signal(|| None::<(OggStream, OggStream)>);
    use_on_stop_everything(move || tracks.set(None));
    let mut which = use_signal(|| 0usize);
    let mut note = use_signal(String::new);
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            if let Err(error) = ensure_effect(&engine, "tick", "tick.flac", SoundOptions::in_group("effects")).await {
                note.set(format!("Error: {error}"));
            }
        }
    });
    let music = engine.group("music");
    let effects = engine.group("effects");
    let (e1, e2, e3, e4, e5, e6, e7, e8) = (engine.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone());
    let e9 = page.clone();
    let start = page.clone();
    rsx! {
        PageHead { title: "Groups, fades and pan",
            p {
                "Two tracks play in the group \"music\" (one of them at volume 0); ticks play in the group \"effects\". "
                "Every change is scheduled on the browser's audio clock at an exact time; a mute ramps over 5 ms so "
                "that it does not click; the cross-fade follows the equal-power curve."
            }
        }
        Panel { title: "Two tracks",
            Row {
                button {
                    id: "mixing-play",
                    class: BUTTON,
                    onclick: move |_| {
                        if let Some((a, b)) = tracks.peek().as_ref() {
                            a.close();
                            b.close();
                        }
                        let a = start.open_track("music-a", TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music"));
                        let b = start.open_track("music-b", TrackSource::Seekable("ambient.ogg".to_string()), StreamOptions { volume: 0.0, ..StreamOptions::in_group("music") });
                        match (a, b) {
                            (Ok(a), Ok(b)) => {
                                b.set_looping(codebrix_audio::track::TrackLoop::WholeTrack);
                                tracks.set(Some((a, b)));
                                which.set(0);
                            }
                            _ => note.set("Error: the tracks could not be opened".to_string()),
                        }
                    },
                    "Play music.ogg (and ambient.ogg silently)"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // Cross-fade over 3 s from the one heard to the other.
                        if let Some((a, b)) = tracks.peek().as_ref() {
                            let (out, into) = cross_fade(e1.now() + 0.05, 3.0, 1.0, 1.0);
                            let (from, to) = if which() == 0 { (a, b) } else { (b, a) };
                            let _ = from.fade(out);
                            let _ = to.fade(into);
                            which.set(1 - which());
                        }
                    },
                    "Cross-fade to the other track (3 s)"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e2, "music");
                        let engine = e2.engine();
                        let _ = engine.fade_group("music", Fade::linear(engine.now() + 0.05, 2.0, engine.group("music").volume, 0.0));
                    },
                    "Fade the music group out (2 s)"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e3, "music");
                        let engine = e3.engine();
                        let _ = engine.fade_group("music", Fade::linear(engine.now() + 0.05, 2.0, 0.0, 1.0));
                    },
                    "Fade it in"
                }
            }
            Slider {
                label: "music group".to_string(),
                value: music.volume as f64,
                min: 0.0,
                change: move |v: f64| {
                    keep_group(&e4, "music");
                    let engine = e4.engine();
                    let _ = engine.set_group_volume("music", ParamChange::Ramp { to: v as f32, duration: 0.05 }, engine.now());
                }
            }
            Slider {
                label: "effects group".to_string(),
                value: effects.volume as f64,
                min: 0.0,
                change: move |v: f64| {
                    keep_group(&e5, "effects");
                    let engine = e5.engine();
                    let _ = engine.set_group_volume("effects", ParamChange::Ramp { to: v as f32, duration: 0.05 }, engine.now());
                }
            }
            Row {
                button {
                    id: "mixing-mute",
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e6, "music");
                        let engine = e6.engine();
                        let _ = engine.set_group_muted("music", !engine.group("music").muted, engine.now());
                    },
                    if music.muted { "Unmute music" } else { "Mute music" }
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_master(&e7);
                        let _ = e7.engine().set_master_volume(ParamChange::Ramp { to: 0.3, duration: 0.5 }, e7.engine().now());
                    },
                    "Master to 0.3"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_master(&e8);
                        let _ = e8.engine().set_master_volume(ParamChange::Ramp { to: 1.0, duration: 0.5 }, e8.engine().now());
                    },
                    "Master to 1"
                }
            }
            p { class: READOUT, id: "mixing-levels", "music: volume {music.volume:.2} muted {music.muted}   effects: volume {effects.volume:.2} muted {effects.muted}" }
            p { class: READOUT, "the group volumes, the mute and the master volume are put back as they were when this page is left" }
        }
        Panel { title: "Pan",
            Row {
                for (label, pan) in [("left", -1.0f32), ("centre", 0.0), ("right", 1.0)] {
                    button {
                        class: BUTTON_QUIET,
                        onclick: {
                            let page = e9.clone();
                            move |_| {
                                let at = page.engine().now() + 0.05;
                                for k in 0..4 {
                                    let _ = page.play_with("tick", at + k as f64 * 0.25, PlayOptions { pan: Some(pan), ..PlayOptions::default() });
                                }
                            }
                        },
                        "Four ticks, {label}"
                    }
                }
            }
            Note { text: note() }
        }
    }
}
