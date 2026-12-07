# CodeBrix.WebPlatform.Audio Blueprints: Streaming long tracks

These recipes cover music and other long tracks, which are streamed rather than
loaded whole: the frontend opening an `OggStream` on an Ogg/Vorbis file the
backend serves in parts (or only from its start), answering the stream's
requests for byte ranges and downloads with the generated client's functions,
and the stream decoding as bytes arrive, joining its pieces without a seam and
letting go of what has played. They show how a page starts, shows, seeks,
stops and closes a track, how an intro and a section loop gaplessly, which
underrun policy to choose for a slow network, how a file replaced on the server
is noticed through its ETag, and how a track can play for minutes without
drift or growing buffers.

As in the other audio files, the feature recipes from the sample's Streaming and
Loops pages sit beside the rule recipes whose in-page checks prove them -
counting the requests in the backend's own log, comparing what a seek lands on
with the whole file decoded in the page, and recording a steady tone across
every join and loop wrap.

Reach for this file when you add background music or any track longer than a
few seconds (the backend action that serves it is in
BLUEPRINTS-Audio-ServingAudioFiles.md), or when a
stream downloads more than it plays, stutters on a slow network, or fails to
play again after it ended.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Stream a long Ogg/Vorbis track: open it and answer its requests with the generated client](#stream-a-long-oggvorbis-track-open-it-and-answer-its-requests-with-the-generated-client)
- [Keep a stream's request loop until it ends, so a replay works](#keep-a-streams-request-loop-until-it-ends-so-a-replay-works)
- [Stream a track with no seam between its pieces](#stream-a-track-with-no-seam-between-its-pieces)
- [Stream a track from an action that cannot seek](#stream-a-track-from-an-action-that-cannot-seek)
- [Stream a file served without seeking](#stream-a-file-served-without-seeking)
- [Read a seekable track in bounded parts, and nothing while paused](#read-a-seekable-track-in-bounded-parts-and-nothing-while-paused)
- [Read a stream with open-ended downloads only when you mean to](#read-a-stream-with-open-ended-downloads-only-when-you-mean-to)
- [Start a track from a page and keep its handle in a signal](#start-a-track-from-a-page-and-keep-its-handle-in-a-signal)
- [Show a stream's position, length, state and buffering figures](#show-a-streams-position-length-state-and-buffering-figures)
- [Collect a stream's own events every frame](#collect-a-streams-own-events-every-frame)
- [Seek a stream to a time the user types](#seek-a-stream-to-a-time-the-user-types)
- [Start or seek a stream on an exact sample with few ranged reads](#start-or-seek-a-stream-on-an-exact-sample-with-few-ranged-reads)
- [Stop a stream, or close it](#stop-a-stream-or-close-it)
- [Play a file cut out of a live stream as a track of its own](#play-a-file-cut-out-of-a-live-stream-as-a-track-of-its-own)
- [Loop an intro once and then a section of a streamed track](#loop-an-intro-once-and-then-a-section-of-a-streamed-track)
- [Loop a whole streamed track, and let it end after this pass](#loop-a-whole-streamed-track-and-let-it-end-after-this-pass)
- [Loop a whole track or a section without a seam](#loop-a-whole-track-or-a-section-without-a-seam)
- [Choose what happens when the network falls behind: run on, or wait for the track](#choose-what-happens-when-the-network-falls-behind-run-on-or-wait-for-the-track)
- [Choose an underrun policy for a slow network](#choose-an-underrun-policy-for-a-slow-network)
- [Notice a file that changes on the server between reads](#notice-a-file-that-changes-on-the-server-between-reads)
- [Notice a file that changed on the server](#notice-a-file-that-changed-on-the-server)
- [Measure decoding speed and keep decoding inside a frame budget](#measure-decoding-speed-and-keep-decoding-inside-a-frame-budget)
- [Stream for minutes without drift or growing buffers](#stream-for-minutes-without-drift-or-growing-buffers)

## Related blueprints

- [BLUEPRINTS-Audio-ServingAudioFiles.md](BLUEPRINTS-Audio-ServingAudioFiles.md) - the backend side: the track library, its ETags, reading parts and the deliberately slow action
- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - the engine, and stopping what a page started when it is left
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - a stream placed on the timeline, and what a timeline pause or seek does to it
- [BLUEPRINTS-Audio-RawSamplesAndProcessing.md](BLUEPRINTS-Audio-RawSamplesAndProcessing.md) - processing a streamed track's samples with a hook
- [BLUEPRINTS-Audio-MixingAndEffects.md](BLUEPRINTS-Audio-MixingAndEffects.md) - cross-fading and grouping streams
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the backend request log and recorder the checks in this file use
- [BLUEPRINTS-ApplicationAndBuild.md](BLUEPRINTS-ApplicationAndBuild.md) - the sample's backend and generated client beyond these actions
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - stream features the sample does not show yet, such as fading a stream in from its first sound

---

## Opening a stream and answering its requests

### Stream a long Ogg/Vorbis track: open it and answer its requests with the generated client

**When you want this.** Music and other long tracks. A stream decodes as its bytes
arrive and lets go of what has played, so nothing like the whole file is held. The
`OggStream` never fetches: it asks for byte ranges and downloads, and the
application answers each with its generated client functions.

**The shape.** `open_stream(name, StreamFile::Seekable { size: None }, options)`
gives an `OggStream`; a request loop spawned with the crate's `spawn_local` awaits
`next_requests()` until it gives None and answers:
- `FetchRange { id, range }` with the generated ranged function
  (`tracks::track_range`), then `provide_range(id, start, &bytes, total_size,
  etag)`, or `range_failed(id, message)`;
- `StreamFrom { id, offset }` in a task of its own: the generated
  `track_stream_from` function, the answer's ETag handed to `stream_answered`
  first, then `pump` feeding the body's pieces; a failed download is
  `end_of_bytes(id)`;
- `Cancel` needs nothing: the pump sees the download is no longer wanted.
The crate's `ByteRange` has the client's three shapes; a three-arm match converts
it.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

The page opens a track through its `PageAudio`, so it is closed when the page is
left:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    /// Opens an Ogg/Vorbis stream on a backend track and starts its request loop (tracked: closed when the page is
    /// left).
    pub fn open_track(&self, name: &str, source: TrackSource, options: StreamOptions) -> Result<OggStream, String> {
        let stream = open_track(&self.engine, name, source, options)?;
        self.playing.borrow_mut().streams.push((self.owner, stream.clone()));
        Ok(stream)
    }
```

**Watch for.**
- Keep the loop until `next_requests()` gives None. A track that ended or failed
  keeps waiting, because a later `seek()` (a replay, a scrub back) asks for more;
  breaking out when the track ends leaves that seek unanswered.
- `stop()` or `close()` a stream when done with it; dropping the handle does not
  stop it.
- A seekable file is read in bounded parts by default (16 KiB first after each
  start, seek or loop pass, doubling up to 256 KiB, one at a time), so answering
  `FetchRange` inline (awaiting it, as here) is enough.
- A part that does not begin at the byte asked for, or brings nothing before the
  file's end, fails the stream; a new ETag in it is a file that changed.

**See also.** "Let the frontend read parts of a file with WireFile CanSeek" in
BLUEPRINTS-Audio-ServingAudioFiles.md; AGENT-README,
Streams and A SEEKABLE FILE IS READ IN BOUNDED PARTS; "Stream a track with no
seam between its pieces"; "Keep a stream's request loop until it ends, so a
replay works"; "Read a seekable track in bounded parts, and nothing while
paused".

### Keep a stream's request loop until it ends, so a replay works

**When you want this.** A track that played to its end must play again when
the user scrubs back or presses replay.

**The shape.** After `TrackEvent::Ended` the stream keeps waiting (holding
only its settings, nodes and header packets); `seek(s)` asks for more, and
the request loop - still running because `next_requests()` has not given
`None` - answers.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A track that has played to its end plays again when it is moved back (its request loop is still there).
pub async fn replay(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "once", TrackSource::Seekable("loop500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    let mut events = Vec::new();
    let ended = wait_for(8.0, || {
        events.extend(stream.take_events());
        events.contains(&TrackEvent::Ended)
    })
    .await;
    stream.seek(1.0);
    let again = wait_for(5.0, || stream.state() == TrackState::Playing && stream.position().is_some_and(|p| p >= 1.0 && p < 3.0)).await;
    let position = stream.position();
    stream.close();
    verdict(ended && again, format!("played to its end ({ended}), then seek(1.0): playing again at {position:?}"))
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

**Watch for.**
- Do not break out of the request loop when the track ends; `stop()` or
  `close()` the stream when it is done with, and the loop ends by itself.

**See also.** "Stream a long Ogg/Vorbis track: open it and answer its requests
with the generated client".

### Stream a track with no seam between its pieces

**When you want this.** Long music streamed from the backend must sound
continuous, whatever its sample rate.

**The shape.** An `OggStream` decodes as bytes arrive and schedules pieces of
about 0.1 s back to back on exact sample boundaries, resampled by the crate
when the file's rate is not the context's. The check streams a steady tone at
48 kHz and at 44.1 kHz and records 6 s: the largest sine residual inside any
block stays below 0.005 and no period drops in level.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A steady tone streamed and recorded: no seam at any join between the scheduled pieces (and no drop in level).
pub async fn joins(ctx: &Ctx, file: &str, frequency: f64) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable(file.to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(600.0).await;
    let blocks = rec.record(6.0).await;
    let run = join(&blocks);
    let (buffers, _) = stream.scheduled_buffers();
    stream.close();
    let samples = &run.left[..];
    // Judged block by block (see capture::sine_residual_parts), and over the joined recording for the report.
    let (largest, median, peak, parts) = sine_residual_parts(&blocks, frequency, ctx.rate);
    let worst = worst_residual_at(samples, frequency, ctx.rate);
    // The level, one period at a time: a gap would show as a period far below the others.
    let period = (ctx.rate / frequency).ceil() as usize;
    let lowest = samples.chunks(period).filter(|c| c.len() == period).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(f32::MAX, f32::min);
    let source_rate = if file.contains("44k") { 44_100 } else { 48_000 };
    verdict(
        largest < 0.005 && (lowest as f64) > peak * 0.95,
        format!(
            "{file} ({source_rate} Hz source, context {} Hz{}): {:.1} s recorded ({parts} blocks; joined without a hole: {}), pieces of 0.1 s scheduled back to back; sine residual largest within a block {largest:.5} (median {median:.6}; a one-sample seam would be about {:.3}; in the joined recording the worst at sample {worst}); peak {peak:.4}, lowest period peak {lowest:.4}; {buffers} buffers held at the end",
            ctx.rate,
            if source_rate as f64 != ctx.rate { ", resampled by the crate" } else { ", no resampling" },
            samples.len() as f64 / ctx.rate,
            run.contiguous,
            peak * std::f64::consts::TAU * frequency / ctx.rate
        ),
    )
}
```

**Watch for.**
- `?rate=44100` runs the context at 44.1 kHz, so the 48 kHz files go through
  the resampler instead (MAINTAINER-README, the page's switches).

**See also.** "Stream a long Ogg/Vorbis track: open it and answer its requests
with the generated client".

### Stream a track from an action that cannot seek

**When you want this.** The file comes from an action without `CanSeek` (a plain
`[WireFile]`): it can only be read from its start, its length is unknown until
the end, and every loop pass or seek downloads it again from the start.

**The shape.** Open the stream with `StreamFile::StartToEnd`; it only ever asks for
`StreamFrom { offset: 0 }`, answered with the generated `<name>_stream` function.
The sample's request loop also shows what happens if a ranged read is asked of a
plain action: no ranged function is generated for it, so the loop calls the
platform client's `send_range` on the action's URL, and the client refuses the
whole-file answer (`range_not_supported`).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
pub fn open_track(engine: &AudioEngine, name: &str, source: TrackSource, options: codebrix_audio::browser::StreamOptions) -> Result<OggStream, String> {
    let file = match source {
        TrackSource::Plain(_) => codebrix_audio::browser::StreamFile::StartToEnd,
        _ => codebrix_audio::browser::StreamFile::Seekable { size: None },
    };
    let stream = engine.open_stream(name, file, options).map_err(|e| e.to_string())?;
```

The plain arms of the request loop (ranged read, then download):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                        // No ranged function is generated for a plain action; asking anyway shows what happens
                        // (the server answers the whole file, which the client refuses: range_not_supported).
                        TrackSource::Plain(file) => client::send_range(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, range).await,
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                            TrackSource::Plain(file) if offset == 0 => tracks::plain_track_stream(file).await,
                            TrackSource::Plain(file) => client::send_stream_from(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, offset).await,
```

**See also.** "Read a file in pieces as it arrives" in
BLUEPRINTS-Audio-ServingAudioFiles.md for the plain action and its generated
functions; "Stream a file served without seeking".

### Stream a file served without seeking

**When you want this.** The backend action is a plain `[WireFile]`
(no CanSeek), or you must stream something that cannot be read in parts.

**The shape.** Open with `StreamFile::StartToEnd`: it only ever asks for
`StreamFrom { offset: 0 }`, answered with the action's generated `<name>_stream`
function. It plays from its start; a seek downloads it again from its start and
decodes up to the sample. Opened as seekable instead, its ranged reads fail
clearly (the server answers the whole file, which the client refuses).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A file served without CanSeek: streamed from its start; a seek streams it again and decodes up to the sample; a
/// ranged read of it fails clearly.
pub async fn plain(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let since = requests_now().await;
    let stream = open(engine, "plain", TrackSource::Plain("music.ogg".to_string()), StreamOptions::default())?;
    stream.set_processor(Some(logging_hook(&log)));
    wait_playing(&stream, 5.0).await?;
    let duration_at_start = stream.duration();
    let entries = log.borrow().len();
    stream.seek(20.0);
    let landed = wait_for(8.0, || stream.position().is_some_and(|p| (p - 20.0).abs() < 0.5) && stream.state() == TrackState::Playing).await;
    web::sleep_ms(300.0).await;
    let first_after = log.borrow().iter().skip(entries).find(|(p, _, _)| *p >= 20 * 44_100 - 44_100).map(|(p, _, _)| *p);
    let (ranged, downloads, list) = requests_since(since).await;
    stream.close();
    // The same plain action asked for a part: the server answers the whole file, which the client refuses.
    let seekable_on_plain = engine.open_stream("refused", codebrix_audio::browser::StreamFile::Seekable { size: None }, StreamOptions::default()).map_err(|e| e.to_string())?;
    crate::demo::serve(seekable_on_plain.clone(), TrackSource::Plain("music.ogg".to_string()));
    let mut failure = None;
    wait_for(5.0, || {
        for event in seekable_on_plain.take_events() {
            if let TrackEvent::Failed(error) = event {
                failure = Some(error.to_string());
            }
        }
        failure.is_some()
    })
    .await;
    seekable_on_plain.close();
    verdict(
        landed && first_after == Some(20 * 44_100) && failure.as_deref().is_some_and(|f| f.contains("cannot send part")) && ranged == 0,
        format!("plain [WireFile]: plays from its start (length known at the start: {duration_at_start:?}); a seek to 00:20 streamed it again from its start ({downloads} downloads, {ranged} ranged reads: {list:?}) and the hook's first sample after it is at {first_after:?} (exactly 00:20 = {}); opened as seekable instead: {failure:?}", 20 * 44_100),
    )
}
```

**Watch for.**
- Every loop pass and seek downloads a plain file again from its start: serve
  long tracks with CanSeek.

**See also.** "Stream a track from an action that cannot seek".

### Read a seekable track in bounded parts, and nothing while paused

**When you want this.** You want the page to download only what plays - not
the whole file at every seek and loop pass.

**The shape.** By default a seekable file of known size is read on with
ranged reads (16 KiB first, doubling up to 256 KiB), one at a time, while
fewer than `max_pending_bytes` wait undecoded: `sequential_reads()` is
`SequentialReads::Spans { span: DEFAULT_READ_SPAN, budget: DEFAULT_READ_SPAN }`.
Smaller numbers with `set_sequential_reads` right after opening. The check,
counting in the backend's log, proves: no open-ended download by default; with
32 KiB parts, never more asked for than what played, the 4 s held ahead, one
part and the budget; nothing asked for while the engine is paused; after the
resume every part follows on from the last.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A seekable track is READ IN BOUNDED PARTS (the backend's own request log, never the browser's tools): by default
/// no open-ended download is asked for at all; with parts of 32 KiB and a budget of 32 KiB, what has been asked for
/// stays within what has played, the 4 s held decoded ahead, one part and the budget (plus the seek planner's first
/// reads) at every moment; while the engine is paused nothing is asked for, and after the resume the reads follow on
/// from the last one (nothing is planned or downloaded again) and the position goes on from where it stood.
pub async fn read_by_parts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let file = "music.ogg";
    let size = tracks::track_bytes(file).await.map_err(|e| e.message())?.len() as u64;
    let ours = |r: &crate::generated::models::SeenRequest| r.path.contains(file);
    let mut problems = Vec::new();
    // 1. The defaults: bounded parts only.
    let since = requests_now().await;
    let stream = open(engine, "parts", TrackSource::Seekable(file.to_string()), StreamOptions::default())?;
    let default_reads = stream.sequential_reads();
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(2000.0).await;
    stream.close();
    let seen: Vec<String> = requests::requests(since).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    let open_ended = seen.iter().filter(|r| r.is_empty() || r.ends_with('-')).count();
    let default_bytes: u64 = seen.iter().map(|r| asked_bytes(r, size)).sum();
    if default_reads != (SequentialReads::Spans { span: DEFAULT_READ_SPAN, budget: DEFAULT_READ_SPAN }) || open_ended > 0 {
        problems.push(format!("the defaults: {default_reads:?}, {open_ended} open-ended downloads among {seen:?}"));
    }
    web::sleep_ms(300.0).await;
    // 2. Small parts: what is asked for follows what plays.
    let (span, budget) = (32_768u64, 32_768u64);
    let since = requests_now().await;
    let stream = open(engine, "parts", TrackSource::Seekable(file.to_string()), StreamOptions { max_pending_bytes: budget as usize, ..StreamOptions::default() })?;
    stream.set_sequential_reads(SequentialReads::Spans { span, budget });
    wait_playing(&stream, 5.0).await?;
    let duration = stream.duration().unwrap_or(120.0);
    let per_second = size as f64 / duration;
    let mut readings = Vec::new();
    let mut worst_margin = f64::MAX;
    for _ in 0..8 {
        web::sleep_ms(1000.0).await;
        let position = stream.position().unwrap_or(0.0);
        let asked: u64 = requests::requests(since).await.unwrap_or_default().iter().filter(|r| ours(r)).map(|r| asked_bytes(&r.range, size)).sum();
        // The planner's first reads (the head and the end of the file), what has played and is held decoded ahead
        // (4 s, and a second for the piece being decoded), one part and the budget.
        let allowed = 16_384.0 + 65_536.0 + (position + 5.0) * per_second + (span + budget) as f64;
        worst_margin = worst_margin.min(allowed - asked as f64);
        readings.push(format!("{position:.1}s:{}KiB", asked / 1024));
    }
    if worst_margin < 0.0 {
        problems.push(format!("more asked for than allowed (by {:.0} bytes): {readings:?}", -worst_margin));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
    // 3. The engine paused: nothing asked for; resumed: the reads follow on, the position goes on.
    let before_pause = requests_now().await;
    engine.pause();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
    let paused_at = stream.position().unwrap_or(0.0);
    let settled = requests_now().await;
    web::sleep_ms(1500.0).await;
    let during = requests::requests(settled).await.unwrap_or_default().into_iter().filter(|r| ours(r)).count();
    engine.resume();
    wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Running).await;
    web::sleep_ms(3000.0).await;
    let resumed_at = stream.position().unwrap_or(0.0);
    let all: Vec<String> = requests::requests(since).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    let after: Vec<String> = requests::requests(before_pause).await.unwrap_or_default().into_iter().filter(|r| ours(r)).map(|r| r.range).collect();
    stream.close();
    // Every read but the head (from byte 0) and the end ("bytes=-n") follows on from the one before it (a start at 0
    // needs no probes).
    let bounds = |r: &str| r.strip_prefix("bytes=").and_then(|s| s.split_once('-')).and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)));
    let parts: Vec<(u64, u64)> = all.iter().filter_map(|r| bounds(r)).filter(|(a, _)| *a > 0).collect();
    let follows_on = parts.windows(2).all(|w| w[1].0 == w[0].1 + 1);
    if during > 0 || !follows_on || after.iter().any(|r| r == "bytes=0-16383" || r.starts_with("bytes=-")) || resumed_at <= paused_at || resumed_at > paused_at + 4.0 {
        problems.push(format!("pause: {during} requests while paused; position {paused_at:.2} s at the pause, {resumed_at:.2} s 3 s after the resume; reads after the pause {after:?}; every part follows on from the one before: {follows_on}"));
    }
```

**Watch for.**
- A browser does not hold an open-ended download back while its reader is
  slow: the whole rest of the file arrives at once. Do not switch to
  `SequentialReads::OpenEnded` unless whole-file downloads are wanted.
- An existing request loop needs no change: it already answers `FetchRange`.

**See also.** "Stream a long Ogg/Vorbis track: open it and answer its requests
with the generated client"; "Read a stream with open-ended downloads only when
you mean to".

### Read a stream with open-ended downloads only when you mean to

**When you want this.** Almost never: a browser does not hold an open-ended
download back while its reader does (the whole rest of the file arrives almost
at once), so an open-ended download fetches the rest of the file at every start,
seek and loop pass. The sample needs it for one
case: its deliberately slow action sends only its downloads slowly, and its ranged
reads at once.

**The shape.** `set_sequential_reads(SequentialReads::OpenEnded)` right after
opening the stream; the stream then asks for `StreamFrom` instead of bounded
`FetchRange` spans. An existing request loop needs no change: it answers both.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    if matches!(source, TrackSource::Slow(..)) {
        // The slow action sends its DOWNLOADS slowly and its ranged reads at once (a server slow to stream): read it
        // with open-ended downloads, or it would not be slow (a seekable file is read in bounded ranged reads by
        // default).
        stream.set_sequential_reads(codebrix_audio::track::SequentialReads::OpenEnded);
    }
```

**Watch for.** `SequentialReads::Spans { span, budget }` tunes the bounded reads
instead; `sequential_reads()` says which mode a stream is in.

**See also.** "Read a seekable track in bounded parts, and nothing while
paused".

## Controlling a track from a page

### Start a track from a page and keep its handle in a signal

**When you want this.** A page with buttons that start a track from different
sources or with different options, a stop button, and read-outs of the playing
track.

**The shape.** One `Signal<Option<OggStream>>`; a `begin` helper closes the stream
before, clears the event list, opens the new one through `PageAudio` and stores
it. Each button gives a `TrackSource` and `StreamOptions` (here always in the
group "music").

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
    let current = stream();
    let start = {
        let page = page.clone();
        move |source: TrackSource, options: StreamOptions| begin(&page, stream, events, note, source, options)
    };
    let (s1, s2, s3, s4, s5) = (start.clone(), start.clone(), start.clone(), start.clone(), start);
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
            Row {
                button { id: "stream-play", class: BUTTON, onclick: move |_| s1(TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music")), "Play (seekable server)" }
                button { class: BUTTON_QUIET, onclick: move |_| s2(TrackSource::Plain("music.ogg".to_string()), StreamOptions::in_group("music")), "Play (server without seeking)" }
```

### Show a stream's position, length, state and buffering figures

**When you want this.** A progress bar and a status line for a playing track:
`position()` (seconds, as heard) and `duration()` (None until the length is known),
`state()`, how much is decoded ahead (`queued_ahead()`), the buffers handed to the
browser (`scheduled_buffers()`), how many requests it has made
(`requests_made()`), and the file's Vorbis comments.

**The shape.** The page redraws every frame, reads the figures from the stream in
the signal, and draws progress with the `Bar` meter component.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
    let position = current.as_ref().and_then(|s| s.position());
    let duration = current.as_ref().and_then(|s| s.duration());
    let progress = match (position, duration) {
        (Some(p), Some(d)) if d > 0.0 => p / d,
        _ => 0.0,
    };
    let state = current.as_ref().map(|s| format!("{:?}", s.state())).unwrap_or_else(|| "no stream".to_string());
    let held = current.as_ref().map(|s| (s.queued_ahead(), s.scheduled_buffers(), s.requests_made()));
    let comments = current.as_ref().map(|s| s.comments()).unwrap_or_default();
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
            Bar { value: progress, label: "progress".to_string() }
            p { class: READOUT, id: "stream-position", "position {position.map(clock).unwrap_or_else(|| \"-\".to_string())} of {duration.map(clock).unwrap_or_else(|| \"unknown length\".to_string())}   state {state}" }
            if let Some((queued, (buffers, frames), requests)) = held {
                p { class: READOUT, "decoded ahead {queued:.2} s, {buffers} buffers ({frames} samples) handed to the browser, {requests} requests so far" }
            }
            if !comments.is_empty() {
                p { class: READOUT, "comments: {comments:?}" }
            }
```

**Watch for.** A stream that ended and waits for a replay holds only its settings,
its audio nodes and the file's header packets (about 5 KB instead of the 3 MB or
so it holds while playing with analysis on).

### Collect a stream's own events every frame

**When you want this.** To react to what a stream reports: `Ready`, `LengthKnown`,
`Underrun`, `Recovered { skipped }`, `TimelineMustWait`, `TimelineMayResume`,
`LoopPassStarted { pass }`, `Ended`, `Failed`.

**The shape.** In the page's render (which runs every frame), `take_events()` on
the stream (read with `peek()`, so the render does not subscribe to the signal it
writes); each event is stamped with `now()` and the list kept short.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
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
```

The loop page counts loop passes from the same events:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
    if let Some(s) = stream.peek().as_ref() {
        for event in s.take_events() {
            if let TrackEvent::LoopPassStarted { pass } = event {
                passes.set(pass);
            }
        }
    }
```

### Seek a stream to a time the user types

**When you want this.** Jump in a track. `OggStream::seek(s)` starts on the exact
sample asked for, with a few ranged reads to find the position.

**The shape.** A text input bound to a signal, parsed as "m:ss", "m:ss.s" or plain
seconds; errors go into the note line. Times are shown as m:ss.mmm.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

**Watch for.** This is the stream's own seek; the engine's `seek(s)` moves the
whole timeline (every stream with it). Never call either every frame to keep
something in step: each real seek stops the sounds that sound.

**See also.** "Start or seek a stream on an exact sample with few ranged reads".

### Start or seek a stream on an exact sample with few ranged reads

**When you want this.** Start music at 01:10, or jump within it, landing on
the exact sample and downloading little.

**The shape.** `StreamOptions::start_at` (track seconds) at opening, or
`stream.seek(s)` while it plays. The seek planner asks for a few ranged reads
(the file's head, its end, a few probes) that the request loop answers with
the generated client's range function. The check compares the hook's first
samples after each move with the whole-file decode and counts the reads in the
backend's log.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A seek lands on the exact sample (compared with the whole file decoded in the page), with few ranged reads; and a
/// second seek of the playing stream.
pub async fn seek_exact(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (reference, rate, _) = decode_all("clicks-48k.ogg").await?;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let since = requests_now().await;
    let asked = web::now_ms();
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start_at: 70.0, ..StreamOptions::default() })?;
    stream.set_processor(Some(logging_hook(&log)));
    wait_playing(&stream, 5.0).await?;
    let to_sound = web::now_ms() - asked;
    let (ranged, downloads, list) = requests_since(since).await;
    let first = compare_from(&log, 0, 70 * rate as u64, &reference);
    // A second seek, of the playing stream.
    let entries = log.borrow().len();
    let since = requests_now().await;
    let asked = web::now_ms();
    stream.seek(100.0);
    let landed = wait_for(5.0, || stream.position().is_some_and(|p| (p - 100.0).abs() < 0.5) && stream.state() == TrackState::Playing).await;
    let to_sound_2 = web::now_ms() - asked;
    web::sleep_ms(300.0).await;
    let (ranged_2, downloads_2, list_2) = requests_since(since).await;
    let second = compare_from(&log, entries, 100 * rate as u64, &reference);
    stream.close();
    match (first, second) {
        (Ok(a), Ok(b)) if landed => Ok(format!("start at 01:10: {a}; {ranged} ranged reads and {downloads} download ({list:?}), heard after {to_sound:.0} ms; seek to 01:40 while playing: {b}; {ranged_2} ranged reads and {downloads_2} download ({list_2:?}), heard after {to_sound_2:.0} ms")),
        (a, b) => Err(format!("start at 01:10: {a:?}; seek to 01:40 (landed {landed}): {b:?}; requests {list:?} / {list_2:?}")),
    }
}
```

**Watch for.**
- The backend action must be `[WireFile(CanSeek = true)]` returning the file
  (or a stream over it) as audio/ogg with an ETag (AGENT-README, THE BACKEND
  SIDE OF A STREAMED TRACK).

**See also.** "Seek a stream to a time the user types"; "Let the frontend read
parts of a file with WireFile CanSeek" in BLUEPRINTS-Audio-ServingAudioFiles.md.

### Stop a stream, or close it

**When you want this.** A stop button for a track. `stop(at)` silences it with the
de-click fade at timeline time `at` (a time already past means the first moment
that can be scheduled); `close()` silences it and forgets it. A stopped stream is
let go once it has played out.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        if let Some(s) = stream.peek().as_ref() {
                            s.stop(0.0);
                        }
                    },
                    "Stop"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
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
```

**Watch for.** To pause music and go on from the same sample, use
`OggStream::pause(at)` / `resume(at)` (the rest of the engine runs on), not a stop
and a new stream from its position (AGENT-README, PAUSING ONE STREAM). The sample's
pages use the engine-wide pause instead.

**See also.** "Pause one stream or one copy while everything else runs on" in
BLUEPRINTS-Audio-TimelineTimingAndSync.md.

### Play a file cut out of a live stream as a track of its own

**When you want this.** Recordings cut out of a broadcast carry granule
positions that do not begin at 0.

**The shape.** Nothing to do: such a file plays as its own track - position 0
is its first sample, `duration()` its own length (`TrackEvent::LengthKnown`),
seeks and `start_at` count from its start. The check decodes the cut file and
the original in the page and proves the cut's samples equal the original's
from 01:00 on, and a start at 00:05 lands on its sample 240000.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A file cut out of a live stream (clicks-cut-48k.ogg: 20 s of clicks-48k.ogg from 01:00 on, its granule positions
/// beginning at 01:00): played as a track of its own - its length is its own 20 s, a start at 00:05 of it lands on its
/// sample 240000 exactly, and those samples are the original file's from 01:05 on, sample for sample.
pub async fn cut_file(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (cut, rate, _) = decode_all("clicks-cut-48k.ogg").await?;
    let (original, _, _) = decode_all("clicks-48k.ogg").await?;
    let log: HookLog = Rc::new(RefCell::new(Vec::new()));
    let stream = open(engine, "cut", TrackSource::Seekable("clicks-cut-48k.ogg".to_string()), StreamOptions { start_at: 5.0, ..StreamOptions::default() })?;
    stream.set_processor(Some(logging_hook(&log)));
    let events = wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let duration = stream.duration();
    let position = stream.position();
    let landed = compare_from(&log, 0, 5 * rate as u64, &cut);
    let origin = 60 * rate as usize;
    let same_as_original = cut.len() == 20 * rate as usize && original.len() >= origin + cut.len() && cut[..] == original[origin..origin + cut.len()];
    stream.close();
    let length_event = events.iter().find_map(|e| match e {
        TrackEvent::LengthKnown(seconds) => Some(*seconds),
        _ => None,
    });
    verdict(
        duration == Some(20.0) && landed.is_ok() && same_as_original && position.is_some_and(|p| (5.0..6.5).contains(&p)),
        format!(
            "decoded in the page: {} samples = {:.3} s from position 0, identical to the original's samples from 01:00 on: {same_as_original}; streamed: length {duration:?} s (event {length_event:?}), a start at 00:05: {landed:?}; its position while playing {position:?}",
            cut.len(),
            cut.len() as f64 / rate as f64,
        ),
    )
}
```

## Looping a streamed track

### Loop an intro once and then a section of a streamed track

**When you want this.** Game or menu music with an intro that plays once and a
body that repeats gaplessly. The loop start is asked for a few seconds early and
nothing of the file is kept between passes.

**The shape.** `options.track.looping = TrackLoop::Section { start, end }` (track
seconds) when opening the stream; the intro (0 to `start`) plays once, then the
section repeats.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
                button { class: BUTTON, onclick: move |_| play("music.ogg", TrackLoop::Section { start: 10.0, end: 40.0 }), "music.ogg: intro, then 00:10-00:40 repeating" }
```

What the page says about it:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
        PageHead { title: "Loops",
            p {
                "The section loop plays music.ogg's intro (00:00-00:10) once, then repeats section A (00:10-00:40): "
                "listen for the ding at 00:10 coming round every 30 s with no gap and no click. The ambient loop is "
                "16 s long and repeats as a whole. A loop pass is asked for 8 s before the loop end, so it is ready in "
                "time; nothing of the file is kept between passes."
            }
        }
```

**Watch for.** A loop section that lies past the file's end is fitted to it.

**See also.** "Loop a whole track or a section without a seam".

### Loop a whole streamed track, and let it end after this pass

**When you want this.** Ambient beds and tones that repeat as a whole, with a way
to let the current pass finish instead of cutting it.

**The shape.** `TrackLoop::WholeTrack` when opening; `set_looping(TrackLoop::Off)`
later lets it end after the pass it is in. The loop events give the pass number.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/loops.rs
            p { class: READOUT, "position in the track {position}   loop pass {passes}   state {state}" }
```

**Watch for.** A seam would click on a steady tone; the sample's 4 s tone at
500 Hz is a whole number of periods so a gapless loop is heard as unbroken.

**See also.** "Loop a whole track or a section without a seam".

### Loop a whole track or a section without a seam

**When you want this.** Background music that repeats forever, or an intro
followed by a repeating section.

**The shape.** `options.track.looping = TrackLoop::WholeTrack` or
`TrackLoop::Section { start, end }` on `StreamOptions`. Loops are gapless; the
loop start is asked for a few seconds early, nothing of the file is kept
between passes; each pass gives `TrackEvent::LoopPassStarted`.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A loop of a steady tone recorded across its wraps: residual and level, the passes, the requests.
async fn loop_check(ctx: &Ctx, looping: TrackLoop, seconds: f64) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let since = requests_now().await;
    let mut options = StreamOptions::default();
    options.track.looping = looping;
    let stream = open(engine, "loop", TrackSource::Seekable("loop500-48k.ogg".to_string()), options)?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let blocks = rec.record(seconds).await;
    let run = join(&blocks);
    let events = stream.take_events();
    let passes = events.iter().filter(|e| matches!(e, TrackEvent::LoopPassStarted { .. })).count();
    stream.close();
    let (ranged, downloads, list) = requests_since(since).await;
    let (largest, median, peak, parts) = sine_residual_parts(&blocks, 500.0, ctx.rate);
    let worst = worst_residual_at(&run.left, 500.0, ctx.rate);
    let period = (ctx.rate / 500.0).floor() as usize;
    let lowest = run.left.chunks(period).filter(|c| c.len() == period).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).fold(f32::MAX, f32::min);
    verdict(
        passes >= 2 && largest < 0.005 && (lowest as f64) > peak * 0.95,
        format!("{looping:?} of a 4 s 500 Hz tone, {seconds} s recorded ({parts} blocks): {passes} loop passes, sine residual largest within a block {largest:.5} (median {median:.6}; in the joined recording the worst at sample {worst}) - no seam at the wraps -, lowest period peak {lowest:.4} of {peak:.4}; requests: {ranged} ranged reads, {downloads} downloads ({list:?}); nothing of the file is kept between passes"),
    )
}

/// The whole track loops without a seam.
pub async fn whole_loop(ctx: &Ctx) -> Outcome {
    loop_check(ctx, TrackLoop::WholeTrack, 10.0).await
}

/// An intro and a loop section: the section repeats without a seam.
pub async fn section_loop(ctx: &Ctx) -> Outcome {
    loop_check(ctx, TrackLoop::Section { start: 1.0, end: 3.0 }, 8.0).await
}
```

**Watch for.**
- Test a loop with a tone of a whole number of periods (loop500-48k.ogg:
  500 Hz, exactly 4 s), or the file's own wrap is a seam.

**See also.** "Loop an intro once and then a section of a streamed track"; "Loop
a whole streamed track, and let it end after this pass".

## Slow networks, changed files and long runs

### Choose what happens when the network falls behind: run on, or wait for the track

**When you want this.** A download or the decoding falls behind. Under the default
policy (`UnderrunPolicy::RunOn`) the timeline runs on, the stream goes silent and
rejoins in position (`Underrun`, then `Recovered { skipped }`). Under
`WaitForTrack` the timeline - and every sound - waits for the stream (status
`WaitingForStream`), also just before a stream's start time when too little has
arrived, so that it begins on time.

**The shape.** `options.track.underrun` on the stream's options; the sample plays
the same track from a deliberately slow action (3000 bytes a second) under each
policy.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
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
```

**Watch for.** A stream that holds the timeline gives up waiting for good after
`EngineOptions::longest_wait` (10 s) in one stretch (`StreamStoppedWaiting`), so a
stream nobody serves any more never stops everything for ever.

**See also.** "Choose an underrun policy for a slow network".

### Choose an underrun policy for a slow network

**When you want this.** Downloads or decoding fall behind. Should the
timeline run on (the track goes silent and rejoins in position) or wait for the
track (everything waits)?

**The shape.** `options.track.underrun`: `UnderrunPolicy::RunOn` (default:
`Underrun`, then `Recovered { skipped }`, the engine stays `Running`, the
timeline keeps wall-clock pace) or `UnderrunPolicy::WaitForTrack` (status
`WaitingForStream`, `TimelineMustWait` / `TimelineMayResume`, the timeline
advances less than the wall clock). The checks use a backend action that sends
downloads at 1000 bytes a second; because a seekable file is read in bounded
ranged reads by default, the sample switches such streams to open-ended
downloads, or they would not be slow.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A slow server (downloads at 1000 bytes a second, the track needs about 1850): under the default policy the
/// timeline runs on, the track goes silent and rejoins in position.
pub async fn underrun_run_on(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), StreamOptions::default())?;
    let mut events = Vec::new();
    let mut statuses = Vec::new();
    let started = web::now_ms();
    let n0 = engine.now();
    wait_for(30.0, || {
        events.extend(stream.take_events());
        statuses.push(engine.status());
        events.iter().any(|e| matches!(e, TrackEvent::Underrun { .. })) && events.iter().any(|e| matches!(e, TrackEvent::Recovered { .. }))
    })
    .await;
    let wall = (web::now_ms() - started) / 1000.0;
    let advanced = engine.now() - n0;
    stream.close();
    let underruns = events.iter().filter(|e| matches!(e, TrackEvent::Underrun { .. })).count();
    let recovered: Vec<String> = events.iter().filter_map(|e| if let TrackEvent::Recovered { skipped } = e { Some(format!("{skipped:.2} s")) } else { None }).collect();
    let always_running = statuses.iter().all(|s| *s == AudioStatus::Running);
    verdict(
        underruns > 0 && !recovered.is_empty() && always_running && (advanced - wall).abs() < 0.2,
        format!("{underruns} underruns, recovered skipping {recovered:?}; the engine stayed Running ({always_running}) and the timeline advanced {advanced:.2} s in {wall:.2} s"),
    )
}

/// The same slow server under the waiting policy: the timeline waits for the track (status WaitingForStream).
pub async fn underrun_wait(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let mut options = StreamOptions::default();
    options.track.underrun = UnderrunPolicy::WaitForTrack;
    let stream = open(engine, "slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), options)?;
    let mut events = Vec::new();
    let mut waited = false;
    let started = web::now_ms();
    let n0 = engine.now();
    wait_for(30.0, || {
        events.extend(stream.take_events());
        waited |= engine.status() == AudioStatus::WaitingForStream;
        waited && events.iter().any(|e| matches!(e, TrackEvent::TimelineMayResume)) && engine.status() == AudioStatus::Running
    })
    .await;
    let wall = (web::now_ms() - started) / 1000.0;
    let advanced = engine.now() - n0;
    stream.close();
    wait_for(3.0, || engine.status() == AudioStatus::Running).await;
    let must = events.iter().filter(|e| matches!(e, TrackEvent::TimelineMustWait)).count();
    let may = events.iter().filter(|e| matches!(e, TrackEvent::TimelineMayResume)).count();
    verdict(waited && must > 0 && may > 0 && advanced < wall, format!("status WaitingForStream seen: {waited}; TimelineMustWait {must}, TimelineMayResume {may}; the timeline advanced {advanced:.2} s in {wall:.2} s (it waited); running again: {:?}", engine.status()))
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    if matches!(source, TrackSource::Slow(..)) {
        // The slow action sends its DOWNLOADS slowly and its ranged reads at once (a server slow to stream): read it
        // with open-ended downloads, or it would not be slow (a seekable file is read in bounded ranged reads by
        // default).
        stream.set_sequential_reads(codebrix_audio::track::SequentialReads::OpenEnded);
    }
```

**Watch for.**
- A stream that holds the timeline gives up after `longest_wait` (10 s) in one
  stretch (`StreamStoppedWaiting`), so a stream nobody serves cannot stop
  everything forever.
- An underrun is the one cut that is not de-clicked: the stream stops where
  its samples end and comes back faded in.

**See also.** "Choose what happens when the network falls behind: run on, or
wait for the track".

### Notice a file that changes on the server between reads

**When you want this.** A track replaced on the server while a stream reads it.
The stream compares the ETag across every answer (ranged reads, and downloads
through `stream_answered`): a start or seek that has decoded nothing yet is planned
again (twice at most); otherwise, and when it keeps changing, the stream fails
with "the file changed between two requests" (`TrackEvent::Failed`).

**The shape.** The sample's changing action gives every answer a new ETag; the
Streaming page plays it from 30 s in (`StreamOptions::start_at`, track seconds) to
show the failure. The request loop's download arm hands the ETag over before
pumping.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
    /// <summary>A track by its file name, readable in parts, whose entity tag is different in every answer (as if the file changed between requests).</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The file from disk (audio/ogg) with a new entity tag each time, or 404 with the standard problem body.</returns>
    [HttpGet("changing/{file}")]
    [WireFile(CanSeek = true)]
    public IActionResult ChangingTrack(string file)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        int change = Interlocked.Increment(ref changes);
        return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue("\"changing-" + change + "\""));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
                button { class: BUTTON_QUIET, onclick: move |_| s5(TrackSource::Changing("music.ogg".to_string()), StreamOptions { start_at: 30.0, ..StreamOptions::in_group("music") }), "A file that changes between reads" }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                        match body {
                            // The answer's ETag first: a file replaced on the server since the stream's
                            // earlier answers is noticed (false: this download is not wanted).
                            Ok(mut body) if stream.stream_answered(id, body.etag()) => {
                                if let Err(error) = stream.pump(id, async || body.next().await).await {
                                    web::console_log(&format!("a download of {source:?} broke off: {}", error.message()));
                                }
                            }
```

**See also.** "Notice a file that changed on the server".

### Notice a file that changed on the server

**When you want this.** A track may be replaced on the server while a page is
reading it; mixing old and new bytes would decode garbage.

**The shape.** The stream compares the ETag of every answer (ranged reads, and
downloads through `stream_answered(id, etag)`). A start or seek that has
decoded nothing yet is planned again (twice at most); otherwise the stream
fails with "the file changed between two requests" (`TrackEvent::Failed`). The
sample's backend has a test action that gives a new ETag in every answer.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
    /// <summary>A track by its file name, readable in parts, whose entity tag is different in every answer (as if the file changed between requests).</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The file from disk (audio/ogg) with a new entity tag each time, or 404 with the standard problem body.</returns>
    [HttpGet("changing/{file}")]
    [WireFile(CanSeek = true)]
    public IActionResult ChangingTrack(string file)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        int change = Interlocked.Increment(ref changes);
        return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue("\"changing-" + change + "\""));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// A file whose entity tag changes between reads (the server's file replaced): the track fails with a clear message
/// instead of decoding a mixture.
pub async fn changing(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "changing", TrackSource::Changing("music.ogg".to_string()), StreamOptions { start_at: 30.0, ..StreamOptions::default() })?;
    let mut failure = None;
    let mut events = Vec::new();
    wait_for(8.0, || {
        for event in stream.take_events() {
            if let TrackEvent::Failed(error) = &event {
                failure = Some(error.to_string());
            }
            events.push(event);
        }
        failure.is_some()
    })
    .await;
    stream.close();
    verdict(failure.as_deref().is_some_and(|f| f.contains("changed")), format!("a seekable file with a new ETag in every answer: {failure:?} (events {events:?})"))
}
```

**Watch for.**
- Give every track action an ETag: the platform's client sends no If-Range, so
  the ETag is the only way a change is noticed.

**See also.** "Notice a file that changes on the server between reads".

### Measure decoding speed and keep decoding inside a frame budget

**When you want this.** You want to know whether the main thread can decode
your tracks on a slow device, and how the engine bounds that work.

**The shape.** The crate's browser-free `VorbisStreamDecoder` runs in the page:
`push_bytes`, `end_of_bytes`, then `decode(n)` or `decode_while(n, &mut ||
deadline_not_reached)`. The engine decodes in slices of
`EngineOptions::decode_budget_ms` (4 ms) per frame; the check reports how many
times real time a whole decode runs and how much audio one 4 ms slice yields.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// How fast the crate's Ogg/Vorbis decoder runs in this browser's WebAssembly.
pub async fn decoding_speed(_ctx: &Ctx) -> Outcome {
    let mut lines = Vec::new();
    for (file, seconds, what) in [("music.ogg", 120.0, "44.1 kHz stereo q4"), ("tone500-48k.ogg", 150.0, "48 kHz mono q4")] {
        let (_, _, ms) = decode_all(file).await?;
        lines.push(format!("{file} ({what}, {seconds} s): decoded in {ms:.0} ms = {:.0}x real time", seconds * 1000.0 / ms));
    }
    // The engine's way: slices of a 4 ms time budget (EngineOptions::decode_budget_ms).
    let bytes = tracks::track_bytes("music.ogg").await.map_err(|e| e.message())?;
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&bytes);
    decoder.end_of_bytes();
    let mut audio = 0.0;
    let mut slices = 0;
    let mut longest = 0.0f64;
    while slices < 200 {
        let started = web::now_ms();
        let deadline = started + 4.0;
        let decoded = decoder.decode_while(usize::MAX, &mut || web::now_ms() < deadline).map_err(|e| e.to_string())?;
        longest = longest.max(web::now_ms() - started);
        if let Some(piece) = decoded.piece {
            audio += piece.duration_seconds();
        }
        slices += 1;
        if decoded.state == DecoderState::Finished {
            break;
        }
    }
    lines.push(format!("in slices of a 4 ms budget: {:.3} s of 44.1 kHz stereo audio per slice on average ({slices} slices; the longest slice took {longest:.2} ms), i.e. one slice per 60 Hz frame decodes {:.0}x what plays in that frame", audio / slices as f64, audio / slices as f64 * 60.0));
    web::sleep_ms(10.0).await;
    Ok(lines.join("; "))
}
```

### Stream for minutes without drift or growing buffers

**When you want this.** A long track must stay on the timeline to the sample
and hold a bounded amount of memory the whole way.

**The shape.** A click track placed at `TrackStart::At(t0)`, listened to by a
block sink that finds onsets as blocks arrive (nothing kept), while the check
reads once a second `scheduled_buffers()` (buffers handed to the browser),
`queued_ahead()` (seconds held decoded) and `position()` against `now() - t0`.
It passes when the click offsets drift at most a sample from start to end,
spread at most 3 samples, fewer than 40 buffers are ever held, and the
position stays within 5 ms of the timeline. `&quick` shortens it to 30 s.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
pub async fn long_stream(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let seconds = if ctx.quick { 30.0 } else { 130.0 };
    let t0 = engine.now() + 1.5;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
    wait_playing(&stream, 5.0).await?;
    let blocks: Rc<RefCell<Vec<Block>>> = Rc::new(RefCell::new(Vec::new()));
    let found: Rc<RefCell<Vec<i64>>> = Rc::new(RefCell::new(Vec::new()));
    // The clicks found as the blocks arrive (only the onsets are kept: the recording is not), as capture::onsets finds
    // them: the stream may already be sounding when the recording begins (it is Playing once its first sound is
    // heard), and the first block handed over can begin inside a click - its first sample above the threshold is then
    // no onset (measured: a first click "184 samples late", the rest at 3).
    {
        let (found, blocks) = (found.clone(), blocks.clone());
        let mut below = 0usize;
        let mut heard = false;
        rec.set_sink(Some(Box::new(move |block: &Block| {
            for (k, v) in block.left.iter().enumerate() {
                if v.abs() > super::capture::CLICK_THRESHOLD {
                    if below >= if heard { 2000 } else { super::capture::RECORDED_QUIET } {
                        found.borrow_mut().push(block.first + k as i64);
                    }
                    heard = true;
                    below = 0;
                } else {
                    below += 1;
                }
            }
            let mut b = blocks.borrow_mut();
            if b.is_empty() {
                b.push(Block { first: block.first, left: Vec::new(), right: Vec::new() });
            }
        })));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
    while (web::now_ms() - started) / 1000.0 < seconds {
        web::sleep_ms(1000.0).await;
        let (buffers, frames) = stream.scheduled_buffers();
        let queued = stream.queued_ahead();
        max_buffers = max_buffers.max(buffers);
        max_queued = max_queued.max(queued);
        min_queued = min_queued.min(queued);
        // The track position heard against the timeline's: the same at every moment.
        if let Some(position) = stream.position() {
            worst_position = worst_position.max((position - (engine.now() - t0)).abs());
        }
        samples.push(format!("{:.0}s:{buffers}/{frames}/{queued:.1}", (web::now_ms() - started) / 1000.0));
    }
    rec.set_sink(None);
    let update_max = *dioxus::prelude::ReadableExt::peek(&ctx.demo.update_max_ms);
    stream.close();
    // Every click against where the timeline puts it (click k of the track at t0 + k / 2).
    let onsets = found.borrow().clone();
    let base = rec.sample_of(t0).ok_or("no mapping")?;
    let half = (ctx.rate / 2.0).round() as i64;
    let offsets: Vec<i64> = onsets.iter().map(|s| (s - base) - ((s - base) as f64 / half as f64).round() as i64 * half).collect();
```

**See also.** "Place a stream at a known timeline time" in
BLUEPRINTS-Audio-TimelineTimingAndSync.md.
