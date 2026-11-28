//! The application's own samples: a tone made in the page played as a sound, a stream of samples the engine asks the
//! page for shortly before they are heard (a slowly gliding chord whose key can be changed), and the processing hook
//! on a streamed track.

use std::cell::Cell;
use std::rc::Rc;

use codebrix_audio::browser::{OggStream, RawStream, SoundOptions, StreamOptions};
use codebrix_audio::raw::SampleBlock;
use dioxus::prelude::*;

use crate::demo::{use_demo, use_on_stop_everything, use_page_audio, TrackSource};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};

/// The synthesised stream's sample rate.
const SYNTH_RATE: u32 = 44_100;

/// The chord's two keys: the label and the factor on its notes.
const KEYS: [(&str, f64); 2] = [("A minor", 1.0), ("D minor", 4.0 / 3.0)];

/// The gliding chord at sample `n` (of `SYNTH_RATE`), its notes times `key`.
pub fn chord_sample(n: u64, key: f64) -> f32 {
    let t = n as f64 / SYNTH_RATE as f64;
    let glide = 1.0 + 0.06 * (t * 0.25 * std::f64::consts::TAU).sin();
    let tone = |f: f64| (t * f * key * glide * std::f64::consts::TAU).sin();
    ((tone(220.0) + tone(261.63) + tone(329.63)) * 0.12) as f32
}

/// The page.
#[component]
pub fn RawSamples() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let page = use_page_audio("own samples");
    let mut synth = use_signal(|| None::<RawStream>);
    let mut hooked = use_signal(|| None::<OggStream>);
    use_on_stop_everything(move || {
        synth.set(None);
        hooked.set(None);
    });
    let crush = use_hook(|| Rc::new(Cell::new(false)));
    // The chord's key (an index into KEYS), read by the stream's source when the engine asks it for samples.
    let key = use_hook(|| Rc::new(Cell::new(0usize)));
    let mut note = use_signal(String::new);
    let (tone, start_synth, start_hook) = (page.clone(), page.clone(), page.clone());
    let (toggle, source_key, change_key) = (crush.clone(), key.clone(), key.clone());
    let crushing = crush.get();
    let key_now = KEYS[key.get()].0;
    let ahead = synth().map(|s| s.queued_ahead()).unwrap_or(0.0);
    let hooked_now = hooked();
    let hook_ahead = hooked_now.as_ref().map(|s| (s.queued_ahead(), s.processed_ahead()));
    let hook_state = if crushing { "crushes the samples to 16 levels" } else { "passes the samples through" };
    rsx! {
        PageHead { title: "The application's own samples",
            p {
                "Sound made by the application goes through the same engine as files: a finished block of samples is a "
                "sound like any other; samples the application makes piece by piece are a stream (resampled to the "
                "output, scheduled on exact sample boundaries, analysed). The engine asks the page for the stream's "
                "samples about 0.3 s before they are heard (a pulled source), so a change is heard that soon; they are "
                "made on the page's main thread - right for rendered or synthesised sound, not for an instrument that "
                "must answer a key within milliseconds. The processing hook is the application's own function on a "
                "stream's samples as they are processed, the same short time ahead - however much of the track is held "
                "decoded ahead against a slow network."
            }
        }
        Panel { title: "A block and a stream",
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        let rate = tone.engine().sample_rate();
                        // A second of a bell-like tone made here: 660 Hz and its octave, decaying.
                        let samples: Vec<f32> = (0..rate as usize).map(|i| {
                            let t = i as f32 / rate;
                            ((t * 660.0 * std::f32::consts::TAU).sin() + 0.5 * (t * 1320.0 * std::f32::consts::TAU).sin()) * 0.3 * (-t * 3.0).exp()
                        }).collect();
                        match SampleBlock::new(rate as u32, vec![samples]).map_err(|e| e.to_string()).and_then(|b| tone.engine().add_samples("made-tone", b, SoundOptions::in_group("effects")).map_err(|e| e.to_string())) {
                            Ok(_) => { let _ = tone.play("made-tone", tone.engine().now()); }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    "Play a tone made in the page"
                }
                button {
                    id: "synth-toggle",
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let running = synth.peek().clone();
                        if let Some(s) = running {
                            // Stop means stop: silenced now (with the engine's short fade), not finish_input() -
                            // "no more samples" - which would let what was made play out.
                            s.stop(start_synth.engine().now());
                            synth.set(None);
                            return;
                        }
                        match start_synth.open_raw_stream("synth", SYNTH_RATE, 1, StreamOptions::in_group("music")) {
                            Ok(s) => {
                                // A pulled source: the engine asks for the next samples shortly before they are
                                // heard; the key is read then, so a change of key is heard about 0.3 s later.
                                let key = source_key.clone();
                                s.set_source(Some(Box::new(move |position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
                                    let factor = KEYS[key.get()].1;
                                    let frames = channels[0].len();
                                    for (i, v) in channels[0].iter_mut().enumerate() {
                                        *v = chord_sample(position + i as u64, factor);
                                    }
                                    frames
                                })));
                                synth.set(Some(s));
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if synth().is_some() { "Stop the synthesised stream" } else { "Start a synthesised stream (a gliding chord)" }
                }
                button {
                    id: "synth-key",
                    class: BUTTON_QUIET,
                    onclick: move |_| change_key.set(1 - change_key.get()),
                    "Change the key (now {key_now})"
                }
            }
            p { class: READOUT, id: "synth-readout", "the stream is made {ahead:.2} s ahead of what is heard (pulled: the engine asks for its samples shortly before they are due); key {key_now}" }
        }
        Panel { title: "The processing hook",
            Row {
                button {
                    id: "hook-play",
                    class: BUTTON,
                    onclick: move |_| {
                        let playing = hooked.peek().clone();
                        if let Some(s) = playing {
                            s.close();
                            hooked.set(None);
                            return;
                        }
                        match start_hook.open_track("hooked", TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music")) {
                            Ok(s) => {
                                let on = crush.clone();
                                // A bit crusher: the samples rounded to 16 levels while it is switched on.
                                s.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
                                    if on.get() {
                                        for channel in channels.iter_mut() {
                                            for v in channel.iter_mut() {
                                                *v = (*v * 8.0).round() / 8.0;
                                            }
                                        }
                                    }
                                })));
                                hooked.set(Some(s));
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if hooked().is_some() { "Stop the track" } else { "Play music.ogg through a hook" }
                }
                button { id: "hook-toggle", class: BUTTON_QUIET, onclick: move |_| toggle.set(!toggle.get()), if crushing { "Hook: pass through" } else { "Hook: crush to 16 levels" } }
            }
            p { class: READOUT, "the hook {hook_state} (heard about 0.3 s after the change: the hook runs that far ahead of what is heard)" }
            if let Some((held, processed)) = hook_ahead {
                p { class: READOUT, id: "hook-readout", "held decoded ahead {held:.2} s (against a slow network); processed by the hook and handed to the browser {processed:.2} s ahead" }
            }
            Note { text: note() }
        }
    }
}
