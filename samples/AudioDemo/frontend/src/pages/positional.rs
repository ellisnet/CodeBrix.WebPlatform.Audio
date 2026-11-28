//! Positional sound: the listener at the centre, looking ahead (-Z); a looping sound circling it, and footsteps at
//! points around it. Headphones show the head-modelled mode best.

use codebrix_audio::browser::{PlayOptions, SoundId, SoundOptions};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::spatial::{Listener, PanningQuality, SpatialOptions};
use dioxus::prelude::*;

use crate::demo::{ensure_effect, use_demo, use_on_stop_everything, use_page_audio};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};
use crate::web;

/// The page.
#[component]
pub fn Positional() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let page = use_page_audio("positional");
    let mut circling = use_signal(|| None::<SoundId>);
    use_on_stop_everything(move || circling.set(None));
    let mut head_modelled = use_signal(|| false);
    let mut angle = use_signal(|| 0.0f64);
    let mut note = use_signal(String::new);
    let load = page.clone();
    use_future(move || {
        let page = load.clone();
        let engine = page.engine().clone();
        async move {
            // The listener as this page wants it (put back to the default when the page is left), and the two sounds
            // in the equal-power mode (the sound options of these names are put back to it when the page is left).
            let _ = engine.set_listener(Listener::default());
            page.on_leave("listener", |engine| {
                let _ = engine.set_listener(Listener::default());
            });
            // The circling sound loops WHOLE: buzz-seamless.flac is made for that (2 s, no fades, a whole number of
            // cycles - it joins exactly). buzz.flac has a fade at each end and would leave a hole at every wrap.
            for (name, file, looping) in [("orbit", "buzz-seamless.flac", SoundLoop::Whole), ("step", "step.flac", SoundLoop::Off)] {
                let options = SoundOptions { spatial: Some(SpatialOptions::default()), looping, ..SoundOptions::in_group("effects") };
                if let Err(error) = ensure_effect(&engine, name, file, options).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
    // Every frame the circling sound moves on: once round in 8 s, 3 m from the listener. The engine glides it to each
    // new position over a frame, so the 60 moves a second do not step (start the page with ?glide=0 to hear the steps).
    let mover = engine.clone();
    use_future(move || {
        let engine = mover.clone();
        async move {
            loop {
                web::next_frame().await;
                if let Some(id) = circling() {
                    let a = (engine.now() / 8.0 * std::f64::consts::TAU) % std::f64::consts::TAU;
                    angle.set(a);
                    let _ = engine.set_sound_position(id, [3.0 * a.sin(), 0.0, -3.0 * a.cos()]);
                }
            }
        }
    });
    let (start, steps, quality) = (page.clone(), page.clone(), page.clone());
    let degrees = angle().to_degrees();
    let mode = if head_modelled() { "head-modelled" } else { "equal-power" };
    rsx! {
        PageHead { title: "Positional sound",
            p {
                "Axes: +X right, +Y up, -Z ahead, in metres; the listener at the origin looking ahead. The buzz (made to "
                "loop: 2 s with no fades, joined exactly) circles the listener once every 8 s, 3 m away (0 degrees is straight ahead, 90 to the right). The steps play at "
                "fixed points: left, right, ahead near, ahead far. Mono files are recommended for positioned sounds."
            }
        }
        Panel { title: "Circling",
            Row {
                button {
                    id: "circling-toggle",
                    class: BUTTON,
                    onclick: move |_| {
                        if let Some(id) = circling() {
                            start.engine().stop_with_fade(id, start.engine().now(), 0.1);
                            circling.set(None);
                        } else {
                            match start.play_with("orbit", start.engine().now(), PlayOptions { position: Some([0.0, 0.0, -3.0]), volume: Some(0.6), ..PlayOptions::default() }) {
                                Ok(id) => circling.set(Some(id)),
                                Err(error) => note.set(format!("Error: {error}")),
                            }
                        }
                    },
                    if circling().is_some() { "Stop the circling sound" } else { "Start the circling sound" }
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let hrtf = !head_modelled();
                        head_modelled.set(hrtf);
                        let mut spatial = SpatialOptions::default();
                        spatial.quality = if hrtf { PanningQuality::HeadModelled } else { PanningQuality::EqualPower };
                        for (name, looping) in [("orbit", SoundLoop::Whole), ("step", SoundLoop::Off)] {
                            let _ = quality.engine().set_sound_options(name, SoundOptions { spatial: Some(spatial), looping, ..SoundOptions::in_group("effects") });
                        }
                        quality.on_leave("sound options", |engine| {
                            for (name, looping) in [("orbit", SoundLoop::Whole), ("step", SoundLoop::Off)] {
                                let _ = engine.set_sound_options(name, SoundOptions { spatial: Some(SpatialOptions::default()), looping, ..SoundOptions::in_group("effects") });
                            }
                        });
                        note.set(format!("{} from the next start", if hrtf { "head-modelled" } else { "equal-power" }));
                    },
                    if head_modelled() { "Use the equal-power mode" } else { "Use the head-modelled mode" }
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let at = steps.engine().now() + 0.1;
                        for (k, position) in [[-3.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 0.0, -8.0]].into_iter().enumerate() {
                            for s in 0..3 {
                                let _ = steps.play_with("step", at + k as f64 * 1.5 + s as f64 * 0.4, PlayOptions { position: Some(position), ..PlayOptions::default() });
                            }
                        }
                    },
                    "Steps: left, right, near ahead, far ahead"
                }
            }
            p { class: READOUT, "circling sound at {degrees:.0} degrees   mode {mode}" }
            Note { text: note() }
        }
    }
}
