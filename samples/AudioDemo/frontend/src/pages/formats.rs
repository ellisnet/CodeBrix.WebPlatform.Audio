//! The effect formats: the same beep as FLAC, WAV and MP3 (the browser's decoder), an Ogg/Vorbis sound decoded by the
//! crate, what each holds in memory, and the error for bytes that are no sound.

use codebrix_audio::browser::{SoundInfo, SoundOptions};
use dioxus::prelude::*;

use crate::demo::{ensure_effect, use_demo, use_page_audio};
use crate::generated::api::tracks;
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};

fn describe(name: &str, info: &SoundInfo) -> String {
    format!("{name}: {} Hz, {} channel(s), {} frames = {:.4} s, {} KB, decoded by {:?}", info.sample_rate, info.channels, info.frames, info.duration, info.memory_bytes / 1024, info.source)
}

/// The page.
#[component]
pub fn Formats() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let mut lines = use_signal(Vec::<String>::new);
    let mut note = use_signal(String::new);
    let page = use_page_audio("formats");
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file) in [("beep-flac", "beep.flac"), ("beep-wav", "beep.wav"), ("beep-mp3", "beep.mp3")] {
                match ensure_effect(&engine, name, file, SoundOptions::in_group("effects")).await {
                    Ok(info) => lines.write().push(describe(file, &info)),
                    Err(error) => note.set(format!("Error: {error}")),
                }
            }
        }
    });
    let (flac, wav, mp3, ogg, all) = (page.clone(), page.clone(), page.clone(), page.clone(), page.clone());
    let bad = engine.clone();
    let release = engine.clone();
    rsx! {
        PageHead { title: "Effect formats",
            p {
                "FLAC, WAV and MP3 are decoded by the browser's own decoder, Ogg/Vorbis always by the crate (in thin "
                "slices, so the page keeps drawing). FLAC is the format to use for effects: lossless, exactly as long "
                "as what was recorded, smaller than WAV. An MP3 carries its encoder's padding at both ends, so it starts "
                "a little late and cannot loop without a gap - play the three in a row and listen to where each starts."
            }
        }
        Panel { title: "Play",
            Row {
                button { class: BUTTON, onclick: move |_| { let _ = flac.play("beep-flac", flac.engine().now()); }, "FLAC" }
                button { class: BUTTON, onclick: move |_| { let _ = wav.play("beep-wav", wav.engine().now()); }, "WAV" }
                button { class: BUTTON, onclick: move |_| { let _ = mp3.play("beep-mp3", mp3.engine().now()); }, "MP3" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // The three at exact times half a second apart: the MP3 is late by its padding.
                        let at = all.engine().now() + 0.2;
                        let _ = all.play("beep-flac", at);
                        let _ = all.play("beep-mp3", at + 0.5);
                        let _ = all.play("beep-wav", at + 1.0);
                    },
                    "FLAC, MP3, WAV on a half-second grid"
                }
            }
            Row {
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let page = ogg.clone();
                        spawn(async move {
                            let engine = page.engine().clone();
                            match tracks::track_bytes("ambient.ogg").await {
                                Ok(bytes) => match engine.load_sound("ambient-sound", &bytes, SoundOptions::in_group("effects")).await {
                                    Ok(info) => {
                                        lines.write().push(describe("ambient.ogg (loaded whole)", &info));
                                        let _ = page.play("ambient-sound", engine.now());
                                    }
                                    Err(error) => note.set(format!("Error: {error}")),
                                },
                                Err(error) => note.set(format!("Error: {}", error.message())),
                            }
                        });
                    },
                    "Load and play an Ogg/Vorbis file as a sound (16 s)"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let engine = bad.clone();
                        spawn(async move {
                            match engine.load_sound("bad", b"these bytes are text, not a sound file", SoundOptions::default()).await {
                                Ok(info) => note.set(format!("loaded?! {info:?}")),
                                Err(error) => note.set(format!("Error (as it should be): {error}")),
                            }
                        });
                    },
                    "Try bytes that are no sound"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let had = release.release_sound("ambient-sound");
                        note.set(format!("released the Ogg sound: {had}"));
                    },
                    "Release the Ogg sound"
                }
            }
            Note { text: note() }
            p { class: READOUT, "memory held by loaded sounds: {engine.sound_memory() / 1024} KB ({engine.sound_names().len()} sounds)" }
            for line in lines() {
                p { class: READOUT, "{line}" }
            }
        }
    }
}
