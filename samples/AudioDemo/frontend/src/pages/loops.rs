//! Loops of streamed tracks: the whole track, and an intro that plays once followed by a section that repeats - both
//! gapless, with the loop start asked for a few seconds early and nothing of the file kept.

use codebrix_audio::browser::{OggStream, StreamOptions};
use codebrix_audio::track::{TrackEvent, TrackLoop};
use dioxus::prelude::*;

use crate::demo::{clock, use_demo, use_on_stop_everything, use_page_audio, TrackSource};
use crate::ui::{Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};

/// The page.
#[component]
pub fn Loops() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let page = use_page_audio("loops");
    let mut stream = use_signal(|| None::<OggStream>);
    use_on_stop_everything(move || stream.set(None));
    let mut passes = use_signal(|| 0u32);
    let mut note = use_signal(String::new);
    if let Some(s) = stream.peek().as_ref() {
        for event in s.take_events() {
            if let TrackEvent::LoopPassStarted { pass } = event {
                passes.set(pass);
            }
        }
    }
    let mut play = {
        let page = page.clone();
        move |file: &str, looping: TrackLoop| {
            if let Some(old) = stream.peek().as_ref() {
                old.close();
            }
            passes.set(0);
            let mut options = StreamOptions::in_group("music");
            options.track.looping = looping;
            match page.open_track("loop", TrackSource::Seekable(file.to_string()), options) {
                Ok(s) => stream.set(Some(s)),
                Err(error) => note.set(format!("Error: {error}")),
            }
        }
    };
    let mut p2 = play.clone();
    let mut p3 = play.clone();
    let current = stream();
    let position = current.as_ref().and_then(|s| s.position()).map(clock).unwrap_or_else(|| "-".to_string());
    let state = current.as_ref().map(|s| format!("{:?}", s.state())).unwrap_or_default();
    rsx! {
        PageHead { title: "Loops",
            p {
                "The section loop plays music.ogg's intro (00:00-00:10) once, then repeats section A (00:10-00:40): "
                "listen for the ding at 00:10 coming round every 30 s with no gap and no click. The ambient loop is "
                "16 s long and repeats as a whole. A loop pass is asked for 8 s before the loop end, so it is ready in "
                "time; nothing of the file is kept between passes."
            }
        }
        Panel { title: "Play a loop",
            Row {
                button { class: BUTTON, onclick: move |_| play("music.ogg", TrackLoop::Section { start: 10.0, end: 40.0 }), "music.ogg: intro, then 00:10-00:40 repeating" }
                button { class: BUTTON_QUIET, onclick: move |_| p2("ambient.ogg", TrackLoop::WholeTrack), "ambient.ogg, whole track" }
                button { id: "loop-tone", class: BUTTON_QUIET, onclick: move |_| p3("loop500-48k.ogg", TrackLoop::WholeTrack), "a 4 s steady tone, whole track (a seam would click)" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.set_looping(TrackLoop::Off);
                        }
                    },
                    "Let it end after this pass"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.close();
                        }
                        stream.set(None);
                    },
                    "Stop"
                }
            }
            p { class: READOUT, "position in the track {position}   loop pass {passes}   state {state}" }
            Note { text: note() }
        }
    }
}
