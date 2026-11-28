//! The browser's built-in effects on a sound and on a group: a filter sweep at an exact time, an echo, a reverb from
//! an impulse response made in the page, a compressor, a distortion (by hand, and swept up and down while a drum beat
//! keeps playing), and a chain on a group.

use std::cell::RefCell;
use std::rc::Rc;

use codebrix_audio::browser::{PlayOptions, SoundId, SoundOptions};
use codebrix_audio::effects::{Compressor, Distortion, Echo, Effect, EffectParam, Filter, FilterType, ImpulseResponse, ParamChange, Reverb};
use codebrix_audio::playback::SoundLoop;
use dioxus::prelude::*;

use crate::demo::{ensure_effect, use_demo, use_on_stop_everything, use_page_audio, PageAudio};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};
use crate::web;

/// The paces of the distortion sweep: label and period (seconds for one round 0 -> 1 -> 0).
const SWEEPS: [(&str, f64); 3] = [("Fast", 1.0), ("Medium", 4.0), ("Slow", 12.0)];

/// The beat the sweep plays under: a kick every half second and a snare between (120 beats a minute).
const BEAT: f64 = 0.5;

/// A reverberation's impulse response made in the page: two seconds of decaying noise, a little different per side.
pub fn hall(rate: u32) -> ImpulseResponse {
    let mut seed = 0x1234_5678u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let length = rate as usize * 2;
    let channels = (0..2).map(|_| (0..length).map(|i| noise() * (-(i as f32) / rate as f32 * 3.0).exp()).collect()).collect();
    ImpulseResponse::Samples { sample_rate: rate, channels }
}

/// The distortion amount of the sweep at `phase` (rounds since it started): a smooth rise from 0 to 1 and back, like
/// a sine (0.5 - 0.5 cos).
pub fn sweep_amount(phase: f64) -> f32 {
    (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()) as f32
}

/// Two bars of drums (kick on the beat, snare between) through `effects`, from shortly after now; the copies started.
fn pattern(page: &PageAudio, effects: Vec<Effect>) -> Vec<SoundId> {
    let at = page.engine().now() + 0.05;
    let mut ids = Vec::new();
    for k in 0..4 {
        ids.extend(page.play_with("kick", at + k as f64 * BEAT, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
        ids.extend(page.play_with("snare", at + k as f64 * BEAT + BEAT / 2.0, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
    }
    ids
}

/// The page.
#[component]
pub fn Effects() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let page = use_page_audio("effects");
    let mut sweeping = use_signal(|| None::<SoundId>);
    let mut amount = use_signal(|| 0.5f32);
    let mut grouped = use_signal(|| false);
    // The swept distortion: the period chosen (None: not running) and the amount it has reached.
    let mut sweep = use_signal(|| None::<f64>);
    let mut swept = use_signal(|| 0.0f32);
    // How the amount is changed: glided (a cross-fade between the old and the new curve over a frame) or at once.
    let mut glided = use_signal(|| true);
    // The copies of drums through a distortion still to be heard: the slider (by hand) and the sweep change them.
    let distorted = use_hook(|| Rc::new(RefCell::new(Vec::<SoundId>::new())));
    let beat_copies = use_hook(|| Rc::new(RefCell::new(Vec::<SoundId>::new())));
    use_on_stop_everything(move || {
        sweeping.set(None);
        sweep.set(None);
    });
    let mut note = use_signal(String::new);
    let load = page.engine().clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file, looping) in [("buzz-loop", "buzz.flac", SoundLoop::Section { start: 0.1, end: 1.9 }), ("kick", "kick.flac", SoundLoop::Off), ("snare", "snare.flac", SoundLoop::Off), ("chime", "chime.flac", SoundLoop::Off)] {
                if let Err(error) = ensure_effect(&engine, name, file, SoundOptions { looping, ..SoundOptions::in_group("effects") }).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
    // The sweep: every frame, while a pace is chosen, the beat is scheduled half a second ahead (as the metronome of
    // "Exact times" is), and the distortion amount of every copy of it still to be heard GLIDES to where the sweep
    // has reached (the engine cross-fades between the old and the new curve over a frame, so the 60 changes a second
    // do not step).
    let (sweeper, copies) = (page.clone(), beat_copies.clone());
    use_future(move || {
        let page = sweeper.clone();
        let copies = copies.clone();
        async move {
            let engine = page.engine().clone();
            let mut next: Option<f64> = None;
            let mut phase = 0.0f64;
            let mut last: Option<f64> = None;
            loop {
                web::next_frame().await;
                let Some(period) = sweep() else {
                    next = None;
                    phase = 0.0;
                    last = None;
                    continue;
                };
                let now = engine.now();
                phase += last.map_or(0.0, |l| (now - l).max(0.0)) / period;
                last = Some(now);
                let value = sweep_amount(phase);
                let mut held = copies.borrow_mut();
                held.retain(|id| engine.is_playing(*id));
                let mut at = next.unwrap_or(now + 0.1);
                while at < now + 0.5 {
                    let effects = vec![Effect::Distortion(Distortion { amount: value, ..Distortion::default() })];
                    held.extend(page.play_with("kick", at, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
                    held.extend(page.play_with("snare", at + BEAT / 2.0, PlayOptions { effects: Some(effects), ..PlayOptions::default() }));
                    at += BEAT;
                }
                next = Some(at);
                let glide = *glided.peek();
                for id in held.iter() {
                    let _ = if glide { engine.glide_sound_effect_param(*id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(*id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                }
                swept.set(value);
            }
        }
    });
    let (sweep_sound, echo, reverb, squeeze, distort, group, drive, stopper) = (page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone());
    let (by_hand, by_slider, stop_copies) = (distorted.clone(), distorted.clone(), beat_copies.clone());
    let current_sweep = sweep();
    let sweep_label = SWEEPS.iter().find(|(_, p)| Some(*p) == current_sweep).map(|(label, p)| format!("{label}: one round 0 -> 1 -> 0 every {p} s")).unwrap_or_else(|| "not running".to_string());
    rsx! {
        PageHead { title: "Effects",
            p {
                "Each effect is the browser's own node, chained in order on a sound, a stream, a group or the master; "
                "its parameters change at exact timeline times. The reverb's impulse response is made in the page (two "
                "seconds of decaying noise) - a loaded sound can serve as one too."
            }
        }
        Panel { title: "On a sound",
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        let engine = sweep_sound.engine();
                        if let Some(id) = sweeping() {
                            engine.stop_with_fade(id, engine.now(), 0.1);
                            sweeping.set(None);
                            return;
                        }
                        let filter = Effect::Filter(Filter { q: 8.0, ..Filter::new(FilterType::LowPass, 200.0) });
                        match sweep_sound.play_with("buzz-loop", engine.now(), PlayOptions { effects: Some(vec![filter]), volume: Some(0.7), ..PlayOptions::default() }) {
                            Ok(id) => {
                                // Up to 5 kHz over 4 s from half a second on, then back down.
                                let at = engine.now() + 0.5;
                                let _ = engine.set_sound_effect_param(id, 0, EffectParam::Frequency, ParamChange::Ramp { to: 5000.0, duration: 4.0 }, at);
                                let _ = engine.set_sound_effect_param(id, 0, EffectParam::Frequency, ParamChange::Ramp { to: 200.0, duration: 4.0 }, at + 4.0);
                                sweeping.set(Some(id));
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if sweeping().is_some() { "Stop the filter sweep" } else { "Filter sweep on a buzz (8 s)" }
                }
                button { class: BUTTON_QUIET, onclick: move |_| { pattern(&echo, vec![Effect::Echo(Echo { delay: 0.375, feedback: 0.45, wet: 0.6, ..Echo::default() })]); }, "Drums with an echo" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let at = reverb.engine().now() + 0.05;
                        let effects = vec![Effect::Reverb(Reverb { wet: 0.8, dry: 0.6, ..Reverb::new(hall(reverb.engine().sample_rate() as u32)) })];
                        let _ = reverb.play_with("chime", at, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() });
                        let _ = reverb.play_with("snare", at + 1.5, PlayOptions { effects: Some(effects), ..PlayOptions::default() });
                    },
                    "Chime and snare in a hall"
                }
                button { class: BUTTON_QUIET, onclick: move |_| { pattern(&squeeze, vec![Effect::Compressor(Compressor { threshold_db: -40.0, ratio: 20.0, ..Compressor::default() })]); }, "Drums squeezed by a compressor" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let ids = pattern(&distort, vec![Effect::Distortion(Distortion { amount: amount(), ..Distortion::default() })]);
                        let engine = distort.engine();
                        let mut held = by_hand.borrow_mut();
                        held.retain(|id| engine.is_playing(*id));
                        held.extend(ids);
                    },
                    "Drums through a distortion"
                }
            }
            label { class: "flex items-center gap-2 font-mono text-xs",
                span { "distortion amount (by hand)" }
                input {
                    id: "distortion-slider",
                    r#type: "range", min: "0", max: "1", step: "0.05", value: "{amount}",
                    disabled: current_sweep.is_some(),
                    oninput: move |e| {
                        // Also changes the drums of the last presses that are still to be heard (at once).
                        let value: f32 = e.value().parse().unwrap_or(0.5);
                        amount.set(value);
                        let engine = drive.engine();
                        let glide = *glided.peek();
                        for id in by_slider.borrow().iter() {
                            let _ = if glide { engine.glide_sound_effect_param(*id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(*id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                        }
                    }
                }
                span { "{amount:.2}" }
                if current_sweep.is_some() {
                    span { class: "text-slate-500", "(off while the sweep runs)" }
                }
            }
        }
        Panel { title: "Drums through a distortion, swept",
            p { class: "text-sm text-slate-700",
                "Choose a pace: the drum beat plays on (a kick every half second, a snare between) while the distortion "
                "amount rises smoothly from 0 to 1 and falls back, over and over. Stop ends both."
            }
            Row {
                for (pace, period) in SWEEPS {
                    label { class: "flex items-center gap-1 text-sm",
                        input {
                            id: "sweep-{pace.to_lowercase()}",
                            r#type: "radio",
                            name: "distortion-sweep",
                            checked: current_sweep == Some(period),
                            onchange: move |_| sweep.set(Some(period)),
                        }
                        "{pace} ({period} s)"
                    }
                }
                button {
                    id: "sweep-stop",
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        sweep.set(None);
                        let engine = stopper.engine();
                        for id in stop_copies.borrow_mut().drain(..) {
                            engine.stop(id, engine.now());
                        }
                    },
                    "Stop"
                }
            }
            Row {
                for (id, label, on) in [("amount-glided", "glide the amount (a cross-fade over a frame)", true), ("amount-at-once", "set it at once (steps 60 times a second)", false)] {
                    label { class: "flex items-center gap-1 text-sm",
                        input { id: id, r#type: "radio", name: "amount-change", checked: glided() == on, onchange: move |_| glided.set(on) }
                        "{label}"
                    }
                }
            }
            p { class: "font-mono text-sm", id: "sweep-readout", "distortion amount now {swept():.2}   sweep {sweep_label}" }
            Bar01 { value: if current_sweep.is_some() { swept() as f64 } else { 0.0 } }
            p { class: READOUT,
                "The amount is changed every frame: glided (the engine cross-fades between the old and the new curve over "
                "a frame) or at once. Listen for stepping or crackle as it moves, in both ways: measured in Chrome, the "
                "glided form changes evenly between rare larger jumps, the at-once form steps every frame."
            }
        }
        Panel { title: "On a group",
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        let on = !grouped();
                        if !on {
                            group.undo_now("effects group chain");
                            let _ = group.engine().set_group_effects("effects", &[]);
                            grouped.set(false);
                            return;
                        }
                        let chain = vec![Effect::Filter(Filter::new(FilterType::HighPass, 1500.0)), Effect::Echo(Echo::default())];
                        match group.engine().set_group_effects("effects", &chain) {
                            Ok(()) => {
                                // Taken off again when the page is left: the other pages' effects are in this group.
                                group.on_leave("effects group chain", |engine| {
                                    let _ = engine.set_group_effects("effects", &[]);
                                });
                                grouped.set(true);
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if grouped() { "Take the chain off the effects group" } else { "Put a high-pass and an echo on the whole effects group" }
                }
            }
            p { class: READOUT, "every sound of the group \"effects\" (the drums above, the other pages' effects) goes through the group's chain: {grouped} (taken off when this page is left)" }
            Note { text: note() }
        }
    }
}

/// The sweep's amount as a meter (0..1), wide, for the eye.
#[component]
fn Bar01(value: f64) -> Element {
    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    rsx! {
        meter { class: "h-4 w-full max-w-xl", min: "0", max: "1", value: "{value:.4}" }
    }
}
