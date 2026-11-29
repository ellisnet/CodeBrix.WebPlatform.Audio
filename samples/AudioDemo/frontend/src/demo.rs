//! What every page shares: the ONE audio engine of the page (made at start-up), the frame loop that drives it, the
//! loading of the sample's sounds through the generated client, the request loop that answers a stream's requests
//! with the backend's track actions, and what each page has started (so that a page that is left stops what it
//! started and undoes what it changed on the shared engine, and "Stop everything" can stop it all).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use codebrix_audio::browser::{spawn_local, AudioEngine, EngineEvent, OggStream, OutputDelay, PlayOptions, RawStream, SoundId, SoundInfo, SoundOptions, StreamOptions, StreamRequest};
use codebrix_audio::error::AudioError;
use codebrix_audio::seek::ByteRange as AudioRange;
use codebrix_audio::track::TrackState;
use codebrix_webplatform::api::client::{self, Auth, ByteRange, Method};
use dioxus::prelude::*;

use crate::generated::api::{effects, tracks};
use crate::web;

/// The page's engine and what the pages read every frame.
#[derive(Clone)]
pub struct Demo {
    /// The one engine (a cheap handle; clones share it).
    pub engine: AudioEngine,
    /// Counts the frames: a page that reads it is drawn again every frame.
    pub frame: Signal<u64>,
    /// How long the last engine update took, in milliseconds (decoding, scheduling, analysis).
    pub update_ms: Signal<f64>,
    /// The longest engine update so far, in milliseconds.
    pub update_max_ms: Signal<f64>,
    /// The engine's events so far, newest last (a short history, as text).
    pub events: Signal<Vec<String>>,
    /// Every engine event with the timeline time it was seen at (the self-test reads it).
    pub log: Rc<RefCell<Vec<(f64, EngineEvent)>>>,
    /// Every engine update that took longer than 8 ms: when (performance time) and how long, in milliseconds.
    pub slow_updates: Rc<RefCell<Vec<(f64, f64)>>>,
    /// What the pages have started and not yet stopped.
    pub playing: Rc<RefCell<Playing>>,
    /// How many times "Stop everything" was pressed (a page resets its own controls when it changes).
    pub stopped_all: Signal<u64>,
    /// The calibration offset asked for, in milliseconds (the engine glides to it). A setting of the listener's
    /// equipment, not of a page: it carries across the pages and is kept in the browser's local storage.
    pub offset_ms: Signal<i32>,
    /// Which output delay the time as heard takes off (the browser's report, a figure of the listener's own, or
    /// none): like the offset, a setting of the equipment, kept across the pages.
    pub output_delay: Signal<OutputDelay>,
}

/// The key the calibration offset is kept under in the browser's local storage.
pub const OFFSET_KEY: &str = "audiodemo.calibration-offset-ms";

/// The calibration offset kept in the browser's local storage (0 when none is kept or it cannot be read), within
/// the slider's range.
pub fn saved_offset_ms() -> i32 {
    web::stored(OFFSET_KEY).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(-300, 300)
}

impl Demo {
    /// Stops everything sounding and asked for - the engine's stop_all(): every sound (also those started through
    /// the platform's sound provider), every stream and raw stream, faded; a stream's hold on the timeline is let
    /// go. Settings stay as they are (each page undoes its own when it is left). Returns how many were stopped.
    pub fn stop_everything(&self) -> usize {
        let stopped = self.engine.stop_all();
        self.playing.borrow_mut().forget();
        let mut count = self.stopped_all;
        *count.write() += 1;
        stopped
    }

    /// Changes which output delay the time as heard takes off (the engine takes the new figure over gradually).
    pub fn set_output_delay(&self, delay: OutputDelay) {
        self.engine.set_output_delay(delay);
        let mut setting = self.output_delay;
        setting.set(delay);
    }

    /// Sets the calibration offset (milliseconds): the engine takes it over gradually, and it is kept in the
    /// browser's local storage for the next visit.
    pub fn set_offset_ms(&self, ms: i32) {
        let ms = ms.clamp(-300, 300);
        self.engine.set_application_offset(ms as f64 / 1000.0);
        web::store(OFFSET_KEY, &ms.to_string());
        let mut offset = self.offset_ms;
        offset.set(ms);
    }
}

/// What the sample's pages have started and not yet stopped, each with the page that started it.
#[derive(Default)]
pub struct Playing {
    sounds: Vec<(&'static str, SoundId)>,
    streams: Vec<(&'static str, OggStream)>,
    raw_streams: Vec<(&'static str, RawStream)>,
}

impl Playing {
    /// Stops what `owner` started (everything when None) and forgets it. Sounds stop now (a copy still waiting
    /// for its time is dropped), streams are closed, raw streams stopped.
    fn stop(&mut self, engine: &AudioEngine, owner: Option<&str>) {
        let mine = |o: &str| owner.is_none_or(|owner| owner == o);
        let now = engine.now();
        for (o, id) in &self.sounds {
            if mine(o) {
                engine.stop(*id, now);
            }
        }
        for (o, stream) in &self.streams {
            if mine(o) {
                stream.close();
            }
        }
        for (o, stream) in &self.raw_streams {
            if mine(o) {
                stream.stop(now);
            }
        }
        self.sounds.retain(|(o, _)| !mine(o));
        self.streams.retain(|(o, _)| !mine(o));
        self.raw_streams.retain(|(o, _)| !mine(o));
    }

    /// Forgets everything held (after the engine's stop_all(), which stopped it).
    fn forget(&mut self) {
        self.sounds.clear();
        self.streams.clear();
        self.raw_streams.clear();
    }

    /// How many of the sounds, streams and raw streams the pages started are still playing (or waiting to).
    pub fn counts(&self, engine: &AudioEngine) -> (usize, usize, usize) {
        let live = |state: TrackState| !matches!(state, TrackState::Ended | TrackState::Failed);
        (
            self.sounds.iter().filter(|(_, id)| engine.is_playing(*id)).count(),
            self.streams.iter().filter(|(_, s)| live(s.state())).count(),
            self.raw_streams.iter().filter(|(_, s)| live(s.state())).count(),
        )
    }
}

/// One page's way to the engine for what it STARTS (it is tracked) and what it CHANGES on the shared engine (an
/// undo is kept): when the page is left (unmounted) it stops the one and undoes the other, so that the next page
/// inherits neither sound nor settings. A cheap handle; clones share it.
#[derive(Clone)]
pub struct PageAudio {
    owner: &'static str,
    engine: AudioEngine,
    playing: Rc<RefCell<Playing>>,
    undo: Rc<RefCell<Vec<(&'static str, Box<dyn FnOnce(&AudioEngine)>)>>>,
}

impl PageAudio {
    /// The engine (for what is neither started nor changed: reading the time, analysis, loading).
    pub fn engine(&self) -> &AudioEngine {
        &self.engine
    }

    /// Plays a loaded sound (tracked: stopped when the page is left).
    pub fn play(&self, name: &str, at: f64) -> Result<SoundId, AudioError> {
        self.play_with(name, at, PlayOptions::default())
    }

    /// Plays a loaded sound with this copy's own settings (tracked).
    pub fn play_with(&self, name: &str, at: f64, options: PlayOptions) -> Result<SoundId, AudioError> {
        let id = self.engine.play_with(name, at, options)?;
        let mut playing = self.playing.borrow_mut();
        let engine = &self.engine;
        playing.sounds.retain(|(_, id)| engine.is_playing(*id));
        playing.sounds.push((self.owner, id));
        Ok(id)
    }

    /// Opens an Ogg/Vorbis stream on a backend track and starts its request loop (tracked: closed when the page is
    /// left).
    pub fn open_track(&self, name: &str, source: TrackSource, options: StreamOptions) -> Result<OggStream, String> {
        let stream = open_track(&self.engine, name, source, options)?;
        self.playing.borrow_mut().streams.push((self.owner, stream.clone()));
        Ok(stream)
    }

    /// Opens a raw stream of the page's own samples (tracked: stopped when the page is left).
    pub fn open_raw_stream(&self, name: &str, sample_rate: u32, channels: usize, options: StreamOptions) -> Result<RawStream, AudioError> {
        let stream = self.engine.open_raw_stream(name, sample_rate, channels, options)?;
        self.playing.borrow_mut().raw_streams.push((self.owner, stream.clone()));
        Ok(stream)
    }

    /// Keeps `undo` to run when the page is left, under `what`; only the FIRST undo given for `what` is kept (it
    /// restores the setting as it was before the page first changed it).
    pub fn on_leave(&self, what: &'static str, undo: impl FnOnce(&AudioEngine) + 'static) {
        let mut list = self.undo.borrow_mut();
        if !list.iter().any(|(w, _)| *w == what) {
            list.push((what, Box::new(undo)));
        }
    }

    /// Undoes `what` now (when kept) and forgets it.
    pub fn undo_now(&self, what: &str) {
        let taken = {
            let mut list = self.undo.borrow_mut();
            list.iter().position(|(w, _)| *w == what).map(|k| list.remove(k))
        };
        if let Some((_, undo)) = taken {
            undo(&self.engine);
        }
    }

    /// Stops what this page started (tracked), now.
    pub fn stop_mine(&self) {
        self.playing.borrow_mut().stop(&self.engine, Some(self.owner));
    }

    fn leave(&self) {
        self.stop_mine();
        let undo = std::mem::take(&mut *self.undo.borrow_mut());
        for (_, undo) in undo {
            undo(&self.engine);
        }
    }
}

/// The page's [`PageAudio`] (`owner`: the page's name): when the page is left, what it started stops and what it
/// changed is undone.
pub fn use_page_audio(owner: &'static str) -> PageAudio {
    let demo = use_demo();
    let page = use_hook(|| PageAudio { owner, engine: demo.engine.clone(), playing: demo.playing.clone(), undo: Rc::new(RefCell::new(Vec::new())) });
    let leaving = page.clone();
    use_drop(move || leaving.leave());
    page
}

/// Calls `reset` after every press of "Stop everything" (the page's own controls back to "not playing").
pub fn use_on_stop_everything(mut reset: impl FnMut() + 'static) {
    let demo = use_demo();
    let seen = use_hook(|| Rc::new(Cell::new(*demo.stopped_all.peek())));
    use_effect(move || {
        let count = (demo.stopped_all)();
        if count != seen.get() {
            seen.set(count);
            reset();
        }
    });
}

impl Demo {
    /// The frame loop: every animation frame, the engine's update (timed), then the pages. Runs for as long as the
    /// application does; while the page is hidden the browser draws no frames and the loop waits.
    pub async fn run_frames(self) {
        let mut demo = self;
        loop {
            let timestamp = web::next_frame().await;
            let started = web::now_ms();
            demo.engine.update(timestamp);
            let took = web::now_ms() - started;
            demo.update_ms.set(took);
            if took > 8.0 {
                demo.slow_updates.borrow_mut().push((started, took));
            }
            if took > *demo.update_max_ms.peek() {
                demo.update_max_ms.set(took);
            }
            let events = demo.engine.take_events();
            if !events.is_empty() {
                let now = demo.engine.now();
                let mut list = demo.events.write();
                for event in events {
                    list.push(format!("{now:.3} {event:?}"));
                    demo.log.borrow_mut().push((now, event));
                }
                let excess = list.len().saturating_sub(12);
                list.drain(..excess);
            }
            *demo.frame.write() += 1;
        }
    }
}

/// Fetches a short sound from the backend (the generated `effect_bytes`) and registers it under `name`, unless a
/// sound of that name is loaded already.
pub async fn ensure_effect(engine: &AudioEngine, name: &str, file: &str, options: SoundOptions) -> Result<SoundInfo, String> {
    if let Some(info) = engine.sound_info(name) {
        return Ok(info);
    }
    let bytes = effects::effect_bytes(file).await.map_err(|e| format!("{file}: {}", e.message()))?;
    engine.load_sound(name, &bytes, options).await.map_err(|e| format!("{file}: {e}"))
}

/// Which backend action a stream's bytes come from.
#[derive(Clone, Debug, PartialEq)]
pub enum TrackSource {
    /// api/tracks/{file}: `[WireFile(CanSeek = true)]`.
    Seekable(String),
    /// api/tracks/plain/{file}: plain `[WireFile]` (streamed from its start only).
    Plain(String),
    /// api/tracks/slow/{file}: seekable, sent at most this many bytes a second.
    Slow(String, i32),
    /// api/tracks/changing/{file}: seekable, a new entity tag in every answer.
    Changing(String),
}

/// The crate's byte range as the platform client's (the same three shapes).
pub fn client_range(range: AudioRange) -> ByteRange {
    match range {
        AudioRange::From { start } => ByteRange::From { start },
        AudioRange::Span { start, length } => ByteRange::Span { start, length },
        AudioRange::Last { length } => ByteRange::Last { length },
    }
}

/// Opens an Ogg/Vorbis stream on a backend track (seekable unless the source is the plain action) and starts its
/// request loop.
pub fn open_track(engine: &AudioEngine, name: &str, source: TrackSource, options: codebrix_audio::browser::StreamOptions) -> Result<OggStream, String> {
    let file = match source {
        TrackSource::Plain(_) => codebrix_audio::browser::StreamFile::StartToEnd,
        _ => codebrix_audio::browser::StreamFile::Seekable { size: None },
    };
    let stream = engine.open_stream(name, file, options).map_err(|e| e.to_string())?;
    if matches!(source, TrackSource::Slow(..)) {
        // The slow action sends its DOWNLOADS slowly and its ranged reads at once (a server slow to stream): read it
        // with open-ended downloads, or it would not be slow (a seekable file is read in bounded ranged reads by
        // default).
        stream.set_sequential_reads(codebrix_audio::track::SequentialReads::OpenEnded);
    }
    serve(stream.clone(), source);
    Ok(stream)
}

/// Starts the request loop of a stream: every request it makes is answered from `source` until it ends, fails, or
/// is stopped or closed. Each download runs in its own task (a loop pass's download is asked for while the one
/// before is still running).
pub fn serve(stream: OggStream, source: TrackSource) {
    spawn_local(serve_loop(stream, source));
}

async fn serve_loop(stream: OggStream, source: TrackSource) {
    while let Some(requests) = stream.next_requests().await {
        for request in requests {
            match request {
                StreamRequest::FetchRange { id, range } => {
                    let range = client_range(range);
                    let answer = match &source {
                        TrackSource::Seekable(file) => tracks::track_range(file, range).await,
                        // No ranged function is generated for a plain action; asking anyway shows what happens
                        // (the server answers the whole file, which the client refuses: range_not_supported).
                        TrackSource::Plain(file) => client::send_range(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, range).await,
                        TrackSource::Slow(file, rate) => tracks::slow_track_range(file, *rate, range).await,
                        TrackSource::Changing(file) => tracks::changing_track_range(file, range).await,
                    };
                    match answer {
                        Ok(part) => stream.provide_range(id, part.start, &part.bytes, part.total_size, part.etag.as_deref()),
                        Err(error) => stream.range_failed(id, &error.message()),
                    }
                }
                StreamRequest::StreamFrom { id, offset } => {
                    let (stream, source) = (stream.clone(), source.clone());
                    spawn_local(async move {
                        let body = match &source {
                            TrackSource::Seekable(file) => tracks::track_stream_from(file, offset).await,
                            TrackSource::Plain(file) if offset == 0 => tracks::plain_track_stream(file).await,
                            TrackSource::Plain(file) => client::send_stream_from(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, offset).await,
                            TrackSource::Slow(file, rate) => tracks::slow_track_stream_from(file, *rate, offset).await,
                            TrackSource::Changing(file) => tracks::changing_track_stream_from(file, offset).await,
                        };
                        match body {
                            // The answer's ETag first: a file replaced on the server since the stream's
                            // earlier answers is noticed (false: this download is not wanted).
                            Ok(mut body) if stream.stream_answered(id, body.etag()) => {
                                if let Err(error) = stream.pump(id, async || body.next().await).await {
                                    web::console_log(&format!("a download of {source:?} broke off: {}", error.message()));
                                }
                            }
                            Ok(_) => {}
                            Err(error) => {
                                web::console_log(&format!("a download of {source:?} failed: {}", error.message()));
                                stream.end_of_bytes(id);
                            }
                        }
                    });
                }
                // The pump sees that the download is no longer wanted and stops by itself.
                StreamRequest::Cancel { .. } => {}
            }
        }
    }
}

/// Seconds as m:ss.mmm.
pub fn clock(seconds: f64) -> String {
    if !seconds.is_finite() {
        return "-".to_string();
    }
    let sign = if seconds < 0.0 { "-" } else { "" };
    let s = seconds.abs();
    let minutes = (s / 60.0).floor();
    format!("{sign}{}:{:06.3}", minutes as u64, s - minutes * 60.0)
}

/// A time typed as "m:ss", "m:ss.s" or plain seconds.
pub fn parse_time(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.split_once(':') {
        Some((m, s)) => Some(m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok()?),
        None => text.parse::<f64>().ok(),
    }
}

/// The page's engine and its signals (the pages are drawn only when the engine was made).
pub fn use_demo() -> Demo {
    use_context::<Option<Demo>>().expect("the pages are drawn only when the audio engine was made")
}
