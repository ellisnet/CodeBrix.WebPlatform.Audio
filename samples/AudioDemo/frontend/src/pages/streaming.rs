//! Streaming a long track: progress, pause and resume, a seek to a typed time, the track's length, and the same
//! track from a server that cannot seek, a slow server (both underrun policies) and a file that changes.

use codebrix_audio::browser::{OggStream, StreamOptions};
use codebrix_audio::schedule::UnderrunPolicy;
use dioxus::prelude::*;

use crate::demo::{clock, parse_time, use_demo, use_on_stop_everything, use_page_audio, PageAudio, TrackSource};
use crate::ui::{Bar, Note, PageHead, Panel, Row, BUTTON, BUTTON_QUIET, READOUT};

/// The page.
#[component]
pub fn Streaming() -> Element {
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
    let page = use_page_audio("streaming");
    let mut stream = use_signal(|| None::<OggStream>);
    use_on_stop_everything(move || stream.set(None));
    let mut events = use_signal(Vec::<String>::new);
    let mut note = use_signal(String::new);
    let mut typed = use_signal(|| "1:10".to_string());
    if let Some(s) = stream.peek().as_ref() {
        let new = s.take_events();
        if !new.is_empty() {
            let mut list = events.write();
            for e in new {
                list.push(format!("{:.2} {e:?}", engine.now()));
            }
            let excess = list.len().saturating_sub(10);
            list.drain(..excess);
        }
    }
    let current = stream();
    let start = {
        let page = page.clone();
        move |source: TrackSource, options: StreamOptions| begin(&page, stream, events, note, source, options)
    };
    let (s1, s2, s3, s4, s5) = (start.clone(), start.clone(), start.clone(), start.clone(), start);
    let (pause, resume) = (page.clone(), page.clone());
    let position = current.as_ref().and_then(|s| s.position());
    let duration = current.as_ref().and_then(|s| s.duration());
    let progress = match (position, duration) {
        (Some(p), Some(d)) if d > 0.0 => p / d,
        _ => 0.0,
    };
    let state = current.as_ref().map(|s| format!("{:?}", s.state())).unwrap_or_else(|| "no stream".to_string());
    let held = current.as_ref().map(|s| (s.queued_ahead(), s.scheduled_buffers(), s.requests_made()));
    let comments = current.as_ref().map(|s| s.comments()).unwrap_or_default();
    rsx! {
        PageHead { title: "Streaming a long track",
            p {
                "music.ogg (two minutes, 120 beats a minute, a high ding at the start of each section: 00:10, 00:40, "
                "01:10, 01:40) is served by a [WireFile(CanSeek = true)] action. The engine asks for the bytes it needs "
                "(the start, the end for the length, a few small parts to find a position) and the page fetches them "
                "with the generated client; it decodes as the bytes arrive and lets go of what has played."
            }
        }
        Panel { title: "The track",
            Row {
                button { id: "stream-play", class: BUTTON, onclick: move |_| s1(TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music")), "Play (seekable server)" }
                button { class: BUTTON_QUIET, onclick: move |_| s2(TrackSource::Plain("music.ogg".to_string()), StreamOptions::in_group("music")), "Play (server without seeking)" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| s3(TrackSource::Slow("music.ogg".to_string(), 3000), StreamOptions::in_group("music")),
                    "Slow server, the timeline runs on"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let mut options = StreamOptions::in_group("music");
                        options.track.underrun = UnderrunPolicy::WaitForTrack;
                        s4(TrackSource::Slow("music.ogg".to_string(), 3000), options);
                    },
                    "Slow server, the timeline waits"
                }
                button { class: BUTTON_QUIET, onclick: move |_| s5(TrackSource::Changing("music.ogg".to_string()), StreamOptions { start_at: 30.0, ..StreamOptions::in_group("music") }), "A file that changes between reads" }
            }
            Row {
                button {
                    id: "stream-pause",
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
                input { class: "w-24 rounded border border-slate-300 px-2 py-1 font-mono text-sm", value: "{typed}", oninput: move |e| typed.set(e.value()) }
                button {
                    class: BUTTON,
                    onclick: move |_| match (stream.peek().as_ref(), parse_time(&typed())) {
                        (Some(s), Some(t)) => s.seek(t),
                        (None, _) => note.set("Play the track first.".to_string()),
                        (_, None) => note.set("Type a time as m:ss or seconds.".to_string()),
                    },
                    "Seek to this time"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.stop(0.0);
                        }
                    },
                    "Stop"
                }
            }
            Bar { value: progress, label: "progress".to_string() }
            p { class: READOUT, id: "stream-position", "position {position.map(clock).unwrap_or_else(|| \"-\".to_string())} of {duration.map(clock).unwrap_or_else(|| \"unknown length\".to_string())}   state {state}" }
            if let Some((queued, (buffers, frames), requests)) = held {
                p { class: READOUT, "decoded ahead {queued:.2} s, {buffers} buffers ({frames} samples) handed to the browser, {requests} requests so far" }
            }
            if !comments.is_empty() {
                p { class: READOUT, "comments: {comments:?}" }
            }
            Note { text: note() }
        }
        Panel { title: "The stream's events",
            for line in events().iter().rev() {
                p { class: READOUT, "{line}" }
            }
        }
    }
}

/// Opens the track afresh from `source` (closing the one before).
fn begin(page: &PageAudio, mut stream: Signal<Option<OggStream>>, mut events: Signal<Vec<String>>, mut note: Signal<String>, source: TrackSource, options: StreamOptions) {
    if let Some(old) = stream.peek().as_ref() {
        old.close();
    }
    events.write().clear();
    match page.open_track("music", source, options) {
        Ok(s) => {
            stream.set(Some(s));
            note.set(String::new());
        }
        Err(error) => note.set(format!("Error: {error}")),
    }
}
