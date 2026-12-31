//! THE BROWSER LAYER: sound through the browser's Web Audio engine, reached with web-sys - no
//! JavaScript of ours, no audio element for anything that must be in time. Plain functions and
//! types: the application calls them from its event handlers and its frame loop, whatever its
//! user-interface framework.
//!
//! # The engine
//!
//! [`AudioEngine`] owns ONE audio context and the shared timeline. Made at start-up, it registers
//! itself as the platform's clock provider and sound provider
//! (`codebrix_webplatform::timeline` - the graphics side follows it from then on), and attaches
//! listeners that start the audio at the first click, tap or key (browsers allow sound only from
//! a user action). Until then [`AudioStatus::NotStarted`]: the timeline runs on frame time, and
//! the audio clock takes over from the same value - no jump - when audio starts.
//!
//! The engine is driven once per animation frame, from ONE loop: the application's own (a canvas
//! host's frame, a game loop) calls [`AudioEngine::tick`] with the frame's timestamp - early in
//! the frame, before the picture asks for the frame's time - or, for an application with no frame
//! loop, [`AudioEngine::run_frame_loop`] runs a loop of the engine's own. Making the engine starts
//! no loop, and the clock and sound providers it registers read it live, so a driven engine serves
//! the platform's timeline exactly as one with its own loop does. Every time is a TIMELINE time in
//! seconds ([`AudioEngine::now`] is the time as heard: the browser's reported output delay is
//! taken off).
//!
//! ```no_run
//! use codebrix_audio::browser::{AudioEngine, EngineOptions};
//!
//! let engine = AudioEngine::new(EngineOptions::default()).expect("this browser offers audio");
//! // With a frame loop of the application's own, in its animation-frame callback:
//! //     engine.tick(timestamp_ms);
//! // Without one:
//! let _frames = engine.run_frame_loop(); // keep the handle for as long as the page runs
//! ```
//!
//! # Loaded sounds
//!
//! [`AudioEngine::load_sound`] decodes a file once (Ogg/Vorbis by this crate, in slices; FLAC -
//! recommended for effects -, WAV, MP3 by the browser) and registers it under a name;
//! [`AudioEngine::add_samples`] registers a finished block of the application's own samples.
//! [`AudioEngine::play`] starts a copy at an exact timeline time; that name is also what the
//! platform's sound provider plays. [`AudioEngine::sound_position`] says where a copy is, in
//! seconds of the sound, counted from its real start (loops, pauses, rate and stops taken into
//! account; None once it has ended); [`AudioEngine::sound_timing`] gives its timing as scheduled.
//! [`AudioEngine::pause_sound`] / [`AudioEngine::resume_sound`] pause ONE copy and resume it from
//! the very position it stood at, the rest of the engine running on.
//!
//! ```no_run
//! # async fn example(engine: codebrix_audio::browser::AudioEngine, bytes: Vec<u8>) -> Result<(), codebrix_audio::AudioError> {
//! use codebrix_audio::browser::{PlayOptions, SoundOptions};
//! use codebrix_audio::mixing::{CopyLimit, WhenFull};
//!
//! let options = SoundOptions { copy_limit: Some(CopyLimit { max_copies: 4, when_full: WhenFull::StopOldest }), ..SoundOptions::in_group("effects") };
//! engine.load_sound("hit", &bytes, options).await?;
//! let at = engine.now() + 0.25;
//! let id = engine.play("hit", at)?;
//! engine.play_with("hit", at + 0.5, PlayOptions { volume: Some(0.5), pan: Some(-0.8), ..PlayOptions::default() })?;
//! engine.stop(id, at + 0.1);
//! # Ok(()) }
//! ```
//!
//! # Streams and their request protocol
//!
//! A long Ogg/Vorbis track is streamed: decoded in thin slices as it arrives, scheduled on exact
//! sample boundaries, discarded as it plays. The crate never fetches: an [`OggStream`] says what
//! it needs ([`StreamRequest`]) and the application answers with its generated client functions
//! (`<name>_range`, `<name>_stream_from`, `<name>_stream` for a `[WireFile(CanSeek = true)]`
//! action). A complete request loop, for a backend action `music(track_id)` (it names the
//! application's generated `api` module, so it is not compiled here; the same loop, against the
//! platform's real client types, is compiled by the package's tests as part of a frontend):
//!
//! ```ignore
//! use codebrix_audio::browser::{AudioEngine, OggStream, StreamFile, StreamOptions, StreamRequest};
//! use codebrix_audio::seek::ByteRange as AudioRange;
//! use codebrix_webplatform::api::client::ByteRange;
//!
//! fn client_range(range: AudioRange) -> ByteRange {
//!     match range {
//!         AudioRange::From { start } => ByteRange::From { start },
//!         AudioRange::Span { start, length } => ByteRange::Span { start, length },
//!         AudioRange::Last { length } => ByteRange::Last { length },
//!     }
//! }
//!
//! fn play_music(engine: &AudioEngine, track_id: i32, size: Option<u64>) {
//!     let stream = engine.open_stream("music", StreamFile::Seekable { size }, StreamOptions::in_group("music")).unwrap();
//!     codebrix_audio::browser::spawn_local(serve(stream, track_id));
//! }
//!
//! async fn serve(stream: OggStream, track_id: i32) {
//!     // Ends when the stream has ended, failed, or been stopped or closed.
//!     while let Some(requests) = stream.next_requests().await {
//!         for request in requests {
//!             match request {
//!                 StreamRequest::FetchRange { id, range } => match api::music_range(track_id, client_range(range)).await {
//!                     Ok(part) => stream.provide_range(id, part.start, &part.bytes, part.total_size, part.etag.as_deref()),
//!                     Err(error) => stream.range_failed(id, &error.to_string()),
//!                 },
//!                 StreamRequest::StreamFrom { id, offset } => {
//!                     let stream = stream.clone();
//!                     codebrix_audio::browser::spawn_local(async move {
//!                         match api::music_stream_from(track_id, offset).await {
//!                             // The answer's ETag first: a file replaced on the server is
//!                             // noticed (false: stop reading this download).
//!                             Ok(mut body) if stream.stream_answered(id, body.etag()) => {
//!                                 let _ = stream.pump(id, async || body.next().await).await;
//!                             }
//!                             Ok(_) => {}
//!                             Err(_) => stream.end(id),
//!                         }
//!                     });
//!                 }
//!                 // The pump sees that the download is no longer wanted and stops by itself.
//!                 StreamRequest::Cancel { .. } => {}
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! READ IN BOUNDED PARTS. A seekable file of known size is read on from where it plays in ranged
//! reads of up to 256 KiB (`FetchRange`, beginning at 16 KiB after each start, seek or loop pass
//! and doubling), one at a time, the next asked for only while fewer than
//! [`StreamOptions::max_pending_bytes`] wait undecoded: never more than that and one part ahead
//! of what is decoded. A browser does NOT hold an open-ended download (`StreamFrom`) back while
//! its reader does - it brings the whole rest of the file at once, at every seek and loop pass -
//! so `StreamFrom` is asked for only for a file served without CanSeek, or when the application
//! chooses it ([`OggStream::set_sequential_reads`], [`crate::track::SequentialReads`]). A request
//! loop that answers both kinds of request (as above) needs no change for this.
//!
//! PAUSING ONE STREAM. [`OggStream::pause`] / [`OggStream::resume`] (and the same on a
//! [`RawStream`]) pause one stream and resume it from the exact sample it was paused at, keeping
//! everything it holds - nothing is asked for again, and nothing more while it is paused; the
//! engine's own [`AudioEngine::pause`] still stops the whole timeline.
//!
//! Seeking ([`OggStream::seek`]) and every loop pass ([`crate::track::TrackLoop`]: the whole
//! track, or an intro and a loop section - the next pass is asked for a few seconds early, so the
//! loop is gapless with nothing kept) simply bring more requests into the same loop. The loop ends
//! only when the stream is stopped or closed: one that played to its end keeps waiting, because a
//! seek (a replay) asks for more. A file served without CanSeek ([`StreamFile::StartToEnd`]) only
//! ever asks for `StreamFrom { offset: 0 }` (use `<name>_stream`).
//!
//! STREAMS ON THE TIMELINE. A stream opened with `start: TrackStart::At(t)` is PLACED on the
//! timeline: it begins at timeline time `t` from `start_at`, and the sample heard at timeline time
//! `T` is its sample for `T` - so music placed at 0 has track time = timeline time, in step with a
//! picture on the same timeline. The placement holds:
//! - across the START OF AUDIO: opened before the first click (the timeline runs on frame time
//!   until then), it joins in position when audio starts - moved there through the request
//!   protocol when the timeline has passed `t` - or waits for `t` when that is still ahead. A
//!   stream that begins when ready (`TrackStart::WhenReady`, the default) asked for before the
//!   first click begins when audio starts, from `start_at`, and is placed at that moment;
//! - across every TIMELINE SEEK (with `follow_timeline_seek`, the default): back, forward, before
//!   its beginning (it waits for it), past its end (it ends, nothing is downloaded once its length
//!   is known) - and back inside it again, also after it ended or failed: it plays again in
//!   position (the scrub past the end and back);
//! - across pauses, interruptions, a hidden page and rate changes (the timeline stands still or
//!   changes speed; the stream with it).
//!
//! The stream's own seek ([`OggStream::seek_with`], [`OggStream::seek`]) places it anew, at the
//! time it is heard from. A stopped stream is moved by nothing.
//!
//! STREAMS THAT END. An Ogg/Vorbis stream that played to its end (or failed) stays, so that a
//! seek can replay it, but holds only what that needs: its settings, its audio nodes (a gain and
//! a panner, and the nodes of its effects) and the file's header packets as bytes with the
//! layout's numbers - about 4-5 KB of the crate's memory; no decoded audio, no audio buffers, no
//! analysis ring (about 3 MB while it plays with analysis on) and no parsed headers (which take
//! 180-420 KB and are parsed again, in a few milliseconds, when it is replayed). A stopped stream
//! is let go entirely once it has played out, and so is a raw stream that has played to its end
//! (it cannot be replayed). [`OggStream::close`] lets a stream go at once. An application that
//! opens many streams should still stop or close each one it is done with.
//!
//! The backend serves such a track from a `[WireFile(CanSeek = true)]` action returning the FILE
//! (from disk, or a stream over it - not a byte array built per request) as `audio/ogg`, with an
//! ETag: the platform's client sends no If-Range, and the ETag is how a file that changed between
//! two reads is noticed.
//!
//! [`RawStream`] takes the application's own samples, PUSHED piece by piece
//! ([`RawStream::push`] while [`RawStream::wants_seconds`] is above 0, up to
//! [`RawStream::wants_until`]) or PULLED from a source of the application's
//! ([`RawStream::set_source`]: asked for its samples only the schedule-ahead time before they are
//! heard). Ending its input and stopping it are two different things: [`RawStream::finish_input`]
//! says no more samples will come (what was given PLAYS OUT); [`RawStream::stop`] silences it now.
//! Both kinds take a processing hook ([`OggStream::set_processor`]).
//!
//! HELD AHEAD AND PROCESSED AHEAD. A stream HOLDS decoded audio well ahead of what is heard
//! ([`crate::track::TrackOptions::buffer_ahead`], 4 s by default: protection against a slow
//! network), but PROCESSES it - the hook, the resampler, the analysis - and hands it to the browser
//! only [`crate::track::TrackOptions::schedule_ahead`] before it is heard (0.3 s by default), so a
//! hook's change (or a pulled source's) is heard about that soon. Setting `schedule_ahead` to
//! `buffer_ahead` gives the long value back (the most protection against a stall of the page's
//! main thread longer than the schedule-ahead time, which is an underrun under the stream's
//! policy).
//!
//! # Cuts without a click
//!
//! Every way the engine cuts sound that is sounding fades it out over
//! [`EngineOptions::declick`] (5 ms) first, and every way sound comes back after a cut fades it
//! in: a stop, the release of a loaded sound while it plays, the copy limit stopping the oldest
//! copy, a timeline seek (the old position out, the new in), a stream stopped or closed,
//! [`AudioEngine::stop_all`], a pause and resume, the hidden page, a stream the timeline waits
//! for, a rate of 0, an interruption (it comes back faded in) and the engine dropped. The browser's
//! hard stop (the context's suspension) comes after the output's fade; the TIMELINE IS NOT MOVED
//! BY A FADE - it stops where the audio clock does, and goes on from there ([`crate::declick`]).
//!
//! # What plays, and stopping all of it
//!
//! [`AudioEngine::playing`] lists every sound and stream the engine holds (id, name, kind, group,
//! state, start time, the gain it is heard at, whether it holds the timeline) - also those whose
//! handle the application dropped; [`AudioEngine::stop_playing`] stops one by its id;
//! [`AudioEngine::stop_all`] stops everything sounding and asked for (and releases any hold a
//! stream has on the timeline), leaving the engine as it is otherwise. [`AudioEngine::mix_overview`]
//! shows the master's and every group's volume and mute (a group left muted elsewhere explains a
//! sound that plays and is not heard). A stream may hold the timeline only so long
//! ([`EngineOptions::longest_wait`]). A stream does NOT stop when its handle is dropped (background
//! music is commonly started and left; its request loop holds a handle of its own anyway).
//!
//! # Lining pictures up with the sound
//!
//! - [`AudioEngine::time_at_frame`] with the animation frame's timestamp is the time to draw a
//!   frame at (as heard: the output delay is taken off).
//! - BEATS are stamped at their own time (the attack's start, within about a millisecond);
//!   `beat` is true from that time for one frame (never before it), and the analysis also gives
//!   the exact times of the nearest beats ([`crate::analysis::Analysis::last_beat_at`],
//!   [`crate::analysis::Analysis::next_beat_at`]): flash or count down exactly on them, and
//!   measure lateness as the time drawn minus the beat's time.
//! - The rest is the device's: the output delay the browser REPORTS
//!   ([`AudioEngine::reported_output_delay`]; the one in use: [`AudioEngine::output_delay`];
//!   another can be set: [`AudioEngine::set_output_delay`]) may not be the real one (a wireless
//!   headset), and a picture reaches the screen a frame or more after it is drawn. The remedy is
//!   the CALIBRATION OFFSET ([`AudioEngine::set_application_offset`]): pictures are told a time
//!   that much LATER than the sound being heard, so what they draw happens that much EARLIER
//!   against the sound - if your picture is LATE against the sound by 80 ms, set +0.080. It moves
//!   no sound, and is taken over gradually (no jump, no seek).
//!
//! # Mixing, positions, effects
//!
//! Every sound and stream has its own volume and pan; named groups ([`AudioEngine::set_group_volume`],
//! [`AudioEngine::set_group_muted`]) feed the master; volumes change at exact times, straight or
//! as ramps ([`crate::effects::ParamChange`]), and fade ([`crate::mixing::Fade`],
//! [`crate::mixing::cross_fade`]). Positioned sound: [`AudioEngine::set_listener`] and a position
//! per sound ([`crate::spatial`]: right-handed, +Y up, -Z forward, metres; mono files
//! recommended). The browser's built-in effects ([`crate::effects`]) go on a sound, a stream, a
//! group or the master as an ordered chain, with parameters changeable at exact times.
//!
//! # Analysis
//!
//! [`AudioEngine::analysis`] gives waveform, spectrum, loudness and beats at a timeline time (a
//! little ahead is allowed) for everything heard, a group, a sound or a stream - the same data
//! the sound provider hands the platform.
//!
//! # What the page does by itself
//!
//! Page hidden: sound pauses with the picture and resumes on return ([`WhenHidden`]; with
//! `KeepPlaying` the engine feeds its streams from a timer of its own, since the browser draws no
//! frames). The audio stopping by itself (device lost, a call): the timeline stops and resumes when
//! the browser lets it ([`OnInterruption`]). A stream that runs out: by default the timeline runs
//! on and the stream rejoins in position; per stream, the timeline can wait for it
//! ([`crate::schedule::UnderrunPolicy`]). The timeline's rate is the sound's speed (pitch shifts;
//! 0 stands still). The time the engine reports runs smoothly from frame to frame although the
//! browser's audio clock reaches the page in steps ([`crate::timeline::ClockFit`]).
//!
//! # The application's own browser nodes
//!
//! [`AudioEngine::audio_context`], [`AudioEngine::connect_output`] (a meter or a recorder fed with
//! everything heard) and [`AudioEngine::context_time_for`] (where on the audio clock a timeline
//! time is heard) let an application add nodes of its own in step with the engine.
//!
//! # Outside a browser
//!
//! The module compiles for every target, so that a whole application does: the machine that draws an
//! application's pages ahead of time runs its components, and an application's unit tests may. There
//! the engine is the one a browser has BEFORE THE VISITOR'S FIRST CLICK, and it stays that: a page
//! that shows something of it is the same page on both machines, which is what lets the application
//! be attached to a page that arrived already drawn. There is no audio context behind it:
//!
//! - [`AudioEngine::new`] always succeeds. [`AudioEngine::status`] is [`AudioStatus::NotStarted`] for
//!   good, [`AudioEngine::audio_started`] false, and there are no events; [`AudioEngine::start`]
//!   starts nothing. The time stands at 0 (until a seek), and [`AudioEngine::run_frame_loop`] has no
//!   frames.
//! - What an application sets is kept and can be read as always: volumes, mutes, the timeline's
//!   pause, rate and place, sounds of its own samples ([`AudioEngine::add_samples`]), plays asked
//!   for, open streams.
//! - What needs the browser never comes: [`AudioEngine::load_sound`] and
//!   [`OggStream::next_requests`] wait for ever, no stream asks for a part of its file, and a task
//!   given to [`spawn_local`] is not run. In a browser `load_sound` waits only for the attach, on a
//!   page that arrived already drawn.
//! - [`AudioEngine::audio_context`] has nothing to give: calling anything on what it returns panics,
//!   as every call of web-sys does there.

mod engine;
mod frame_loop;
mod graph;
mod js;
mod playing;
mod providers;
mod sounds;
mod source;
mod streams;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

pub use engine::{AudioEngine, AudioStatus, EngineEvent, EngineOptions, LatencyHint, OnInterruption, OutputDelay, WhenHidden};
pub use frame_loop::FrameLoop;
pub use playing::{MixOverview, PlayingId, PlayingKind, PlayingSound, PlayingState};
pub use sounds::{PlayOptions, SoundInfo, SoundOptions, SoundSource};
pub use streams::{NextRequests, OggStream, RawStream, StreamFile, StreamId, StreamOptions, StreamRequest};

pub use codebrix_webplatform_types::timeline::SoundId;

/// Runs a future on the page's event loop (wasm-bindgen-futures' `spawn_local`, re-exported for an
/// application that has no spawner of its own): each download of a stream's request loop runs in
/// its own task. Outside a browser there is no event loop: the future is dropped, never polled.
#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen_futures::spawn_local;

/// Runs a future on the page's event loop. Outside a browser there is none: the future is dropped,
/// never polled.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_local<F>(future: F)
where
    F: std::future::Future<Output = ()> + 'static,
{
    drop(future);
}
