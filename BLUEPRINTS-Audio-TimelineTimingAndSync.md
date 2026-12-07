# CodeBrix.WebPlatform.Audio Blueprints: The timeline, timing and sync

These recipes cover the shared timeline the audio engine drives and everything
kept in step with it: reading its state, the time as heard, the rate and the
seek count; pausing, resuming and seeking the whole timeline, or pausing one
stream or copy while the rest runs on; changing the rate down to standing
still; what happens to sound while the page is hidden; and rhythms scheduled
on the timeline ahead of time, whole bars at once or with a look-ahead
scheduler driven by animation frames.

The second half is about pictures in step with the sound: drawing from
`time_at_frame` rather than the raw audio clock, placing a stream at a known
timeline time, flashing on a beat at the beat's own time, measuring how late an
indicator is, letting the user calibrate the picture against the sound with
the application offset, and choosing which output delay the time as heard takes
off. Feature recipes from the sample's Timeline, Exact times and Analysis pages
sit beside the rule recipes whose in-page checks prove them to the sample.

Reach for this file when a game pauses, a player scrubs, a picture must follow
the music, or sound and picture drift apart on one device.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Show the timeline's state, time as heard, rate and seek count](#show-the-timelines-state-time-as-heard-rate-and-seek-count)
- [Pause, resume and seek the whole timeline](#pause-resume-and-seek-the-whole-timeline)
- [Pause and resume the whole timeline without drift](#pause-and-resume-the-whole-timeline-without-drift)
- [Seek the timeline and know what follows it](#seek-the-timeline-and-know-what-follows-it)
- [Pause one stream or one copy while everything else runs on](#pause-one-stream-or-one-copy-while-everything-else-runs-on)
- [Change the timeline's rate](#change-the-timelines-rate)
- [Change the playback rate, and stand still with rate 0](#change-the-playback-rate-and-stand-still-with-rate-0)
- [Keep sound playing while the page is hidden](#keep-sound-playing-while-the-page-is-hidden)
- [Choose what happens to sound when the page is hidden](#choose-what-happens-to-sound-when-the-page-is-hidden)
- [Schedule a whole bar or drum pattern on the timeline at once](#schedule-a-whole-bar-or-drum-pattern-on-the-timeline-at-once)
- [Run a metronome with a look-ahead scheduler driven by animation frames](#run-a-metronome-with-a-look-ahead-scheduler-driven-by-animation-frames)
- [Draw from time_at_frame, never from the raw audio clock](#draw-from-time_at_frame-never-from-the-raw-audio-clock)
- [Place a stream at a known timeline time](#place-a-stream-at-a-known-timeline-time)
- [Flash on the beat at the beat's own time](#flash-on-the-beat-at-the-beats-own-time)
- [Flash a picture exactly on beats](#flash-a-picture-exactly-on-beats)
- [Measure how late a beat indicator is against clicks at known times](#measure-how-late-a-beat-indicator-is-against-clicks-at-known-times)
- [Let the user calibrate the picture against the sound, and remember it](#let-the-user-calibrate-the-picture-against-the-sound-and-remember-it)
- [Calibrate the picture against the sound with the application offset](#calibrate-the-picture-against-the-sound-with-the-application-offset)
- [Choose which output delay the time as heard takes off](#choose-which-output-delay-the-time-as-heard-takes-off)

## Related blueprints

- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - the frame loop that drives the engine and the timeline
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - copies started on exact samples, and the platform's clock and sound providers
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - streams that follow the timeline through a pause or a seek
- [BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md) - the analysis whose beats the pictures flash on
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the recorder and frame sampling the checks in this file use
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - sound driven from a graphics or game loop, covered in other repositories' blueprints

---

## Reading and moving the timeline

### Show the timeline's state, time as heard, rate and seek count

**When you want this.** A debugging panel, or a player's read-out: `status()`,
`timeline_state()` (the platform's `TimelineState`), `now()`, `rate()`,
`seek_count()` (it changes when the timeline jumps), `output_delay()`,
`sample_rate()`.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
        Panel { title: "State",
            p { class: READOUT, "status {engine.status():?}   timeline {engine.timeline_state():?}   time as heard {clock(engine.now())}   rate {engine.rate():.2}   seek count {engine.seek_count()}" }
            p { class: READOUT, "output delay taken off {engine.output_delay() * 1000.0:.1} ms   context sample rate {engine.sample_rate()} Hz   track position {position.map(clock).unwrap_or_else(|| \"-\".to_string())}" }
```

The state line every page shows:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
                div { class: "mx-auto flex max-w-5xl flex-wrap items-center gap-x-6 gap-y-1 px-4 pb-3 font-mono text-xs text-slate-600",
                    span { id: "status", "audio: {status:?}" }
                    span { id: "now", "time as heard: {now}" }
                    span { "rate: {rate:.2}" }
                    span { "engine update: {update:.2} ms" }
                    span { "page hidden: sound {hidden_mode}" }
                    span { id: "offset",
                        "calibration offset: {offset_target:+} ms (in use {offset_in_use:+.0} ms) "
                        Link { to: Route::Analysis {}, class: "text-indigo-700 underline", "set it" }
                    }
```

### Pause, resume and seek the whole timeline

**Also seen in.** `samples/AudioDemo/frontend/src/pages/streaming.rs` (the same pause and resume).

**When you want this.** A game's pause, or jumping the shared timeline. `pause()` /
`resume()` stop and restart the timeline and every sound with it (faded, keeping
their alignment, however many times); `seek(s)` moves it.

**The shape.** Buttons for the pause (with its undo), timeline -10 s / +10 s, and
eight tocks scheduled on the timeline to hear what a seek does to plays still
waiting.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
                button { class: BUTTON_QUIET, onclick: move |_| back.seek(back.now() - 10.0), "Timeline -10 s" }
                button { class: BUTTON_QUIET, onclick: move |_| ahead.seek(ahead.now() + 10.0), "Timeline +10 s" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let at = tick.engine().now() + 0.1;
                        for k in 0..8 {
                            let _ = tick.play("tock", at + k as f64 * 0.5);
                        }
                    },
                    "Eight tocks on the timeline"
                }
```

**Watch for.**
- A real seek stops loaded sounds already sounding, keeps and places again those
  waiting for a time at or after the new position, drops those the jump passed
  over, moves every Ogg/Vorbis stream with the timeline (rejoining in position),
  and ENDS raw streams - unless a stream was opened with
  `StreamOptions::follow_timeline_seek` false.
- A seek to within a millisecond of the current time changes nothing.
- `status()` says Paused as soon as the pause is asked for, while the timeline
  runs through the fade; wait for `timeline_state()` to be Stopped to read where
  it landed.
- Never suspend, resume or close `audio_context()` yourself: the engine reads it
  as the browser interrupting the sound.

**See also.** "Pause and resume the whole timeline without drift"; "Seek the
timeline and know what follows it"; "Pause one stream or one copy while
everything else runs on"; "Survive the browser interrupting the audio" in
BLUEPRINTS-Audio-GettingStarted.md.

### Pause and resume the whole timeline without drift

**When you want this.** A game or player pauses everything and resumes many
times; sound and timeline must stay together however often it happens.

**The shape.** `engine.pause()` fades the output out (the de-click time), then
suspends; the timeline stops where the audio clock stops and goes on from
exactly there on `resume()`. `status()` says `Paused` as soon as the pause is
asked for; the timeline stands still only once `timeline_state()` is
`Stopped`. The check runs ten cycles and measures three ways: a streamed click
track and a looped loaded click against reference clicks, and the context
sample the timeline maps one far time to (which must not move at all).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
pub async fn pause_resume(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    ctx.rec()?;
    ensure_tick_loop(engine)?;
    let t0 = engine.now() + 1.5;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
    // The looped click a quarter of a second after each click of the track.
    let ticks = engine.play_with(TICK_LOOP, t0 + 0.25, PlayOptions::default()).map_err(|e| e.to_string())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(500.0).await;
    // The next click of the track (offset 0) or of the looped click (offset 0.25) at least 0.4 s ahead.
    let next_track = || next_click(engine.now(), t0, 0.0);
    let next_tick = || next_click(engine.now(), t0, 0.25);
    let stream_before = against_reference(ctx, &next_track, 3).await.map_err(|e| format!("the click track before: {e}"))?;
    let ticks_before = against_reference(ctx, &next_tick, 3).await.map_err(|e| format!("the looped click before: {e}"))?;
    let far = t0 + 1000.0;
    let mapped = |engine: &AudioEngine| engine.context_time_for(far).map(|c| (c * ctx.rate).round() as i64);
    let reference_mapping = mapped(engine).ok_or("no mapping")?;
    let mut mapping_moves = Vec::new();
    let cycles = 10;
    let mut pause_ms = Vec::new();
    for _ in 0..cycles {
        let before = mapped(engine).ok_or("no mapping before a pause")?;
        let asked = web::now_ms();
        engine.pause();
        wait_for(3.0, || engine.status() == AudioStatus::Paused && engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
        pause_ms.push(web::now_ms() - asked);
        web::sleep_ms(200.0).await;
        engine.resume();
        wait_for(3.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Running).await;
        web::sleep_ms(300.0).await;
        let after = mapped(engine).ok_or("no mapping after a resume")?;
        mapping_moves.push(after - before);
    }
    let mapping_drift = mapped(engine).ok_or("no mapping")? - reference_mapping;
```

**Watch for.**
- To read where a pause landed, wait for `timeline_state()` to be `Stopped`
  (about 25-35 ms after the call in Chrome, AGENT-README).
- A loaded sound asked for across a pause is placed again and still starts on
  its sample (the end of the same check).
- Do not suspend or resume `audio_context()` yourself: the engine reads that
  as an interruption.

**See also.** "Pause, resume and seek the whole timeline".

### Seek the timeline and know what follows it

**When you want this.** A scrubber, a level restart, a jump in a timeline
editor: everything placed on the timeline should move with it.

**The shape.** `engine.seek(t)`: an Ogg/Vorbis stream moves by its placement
and rejoins in position when its bytes arrive; a raw stream ends (open a new
one); loaded sounds already sounding stop; the seek count grows by one; a seek
to the current time changes nothing. The check proves the stream rejoined by
its clicks: before and after the jump they lie at the same offset against
where `now() - position()` puts them.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// A timeline seek: a stream that follows the timeline rejoins at its new position; a raw stream ends; the seek
/// count counts it; a seek to the current time changes nothing.
pub async fn timeline_seek(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let stream = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(1000.0).await;
    let raw = engine.open_raw_stream("raw", 48_000, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    raw.push(vec![vec![0.0; 48_000]]).map_err(|e| e.to_string())?;
    // The clicks before the jump, against where position() puts them (the same reference as after the jump), both
    // read at one moment.
    let (then, position_then, tries_then, apart_then) = same_moment(engine, &stream, ctx.rate).ok_or("position() and now() never read at one moment")?;
    let heard_before = match ctx.rec() {
        Ok(rec) => {
            let run = join(&rec.record(1.2).await);
            click_offsets(ctx, &run.left, run.first, then - position_then).unwrap_or_default()
        }
        Err(_) => Vec::new(),
    };
    let count = engine.seek_count();
    let (from, position, tries_from, apart_from) = same_moment(engine, &stream, ctx.rate).ok_or("position() and now() never read at one moment")?;
    let asked = web::now_ms();
    engine.seek(from + 20.0);
    // Where the track should be heard now: moved with the timeline (its old position plus the jump plus what has
    // played since).
    let expected = |now: f64| position + 20.0 + (now - from - 20.0);
    let rejoined = wait_for(5.0, || stream.state() == TrackState::Playing && stream.position().is_some_and(|p| (p - expected(engine.now())).abs() < 0.05)).await;
    let took = web::now_ms() - asked;
    let after = stream.position().unwrap_or(0.0);
    let off_by = after - expected(engine.now());
    // What is heard: the clicks against where the timeline puts them (the track was at `position` at `from`, so
    // its click k belongs at timeline from - position + k / 2, before and after the jump alike).
    let heard = match ctx.rec() {
        Ok(rec) => {
            web::sleep_ms(300.0).await;
            let run = join(&rec.record(2.0).await);
            click_offsets(ctx, &run.left, run.first, from - position).unwrap_or_default()
        }
        Err(_) => Vec::new(),
    };
    let raw_ended = wait_for(2.0, || raw.state() == TrackState::Ended).await;
    let counted = engine.seek_count();
    engine.seek(engine.now());
    let noop = engine.seek_count();
    stream.close();
```

**Watch for.**
- Never call `seek()` every frame to keep something in step: each real seek
  stops what sounds. Follow `now()` / `time_at_frame()` instead.
- A stream opened with `StreamOptions::follow_timeline_seek` false carries on
  uncut.

**See also.** "Pause, resume and seek the whole timeline".

### Pause one stream or one copy while everything else runs on

**When you want this.** A game's pause menu stops its music, but the menu's
own sounds keep playing; or one sound effect is held and continued.

**The shape.** `OggStream::pause(at)` / `resume(at)` and
`engine.pause_sound(id, at)` / `resume_sound(id, at)`. While paused the item
stands still (its position does not move), a stream asks the backend for
nothing, nothing of it is heard; after the resume it goes on from the very
sample it was paused at, `at` later. The check pauses between two clicks for a
length that is no whole number of click intervals (1.1 s), so a resume in the
wrong place would show.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    // A length that is no whole number of click intervals (0.5 s): a click resumed in the wrong place shows.
    let length = 1.1;
    for which in ["stream", "copy"] {
        let t0 = engine.now() + 1.0;
        let mut stream = None;
        let mut copy = None;
        match which {
            "stream" => {
                let s = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(t0), ..StreamOptions::default() })?;
                wait_playing(&s, 5.0).await?;
                stream = Some(s);
            }
            _ => copy = Some(engine.play_with(TICK_LOOP, t0, PlayOptions::default()).map_err(|e| e.to_string())?),
        }
        let position = || match (&stream, copy) {
            (Some(s), _) => s.position(),
            (None, Some(id)) => engine.sound_position(id),
            _ => None,
        };
        rec.begin();
        wait_for(3.0, || engine.now() > t0 + 1.3).await;
        // Paused between two clicks, a moment ahead.
        let pause_at = engine.now() + 0.2;
        let paused = match (&stream, copy) {
            (Some(s), _) => s.pause(pause_at),
            (None, Some(id)) => engine.pause_sound(id, pause_at),
            _ => false,
        };
        wait_for(2.0, || engine.now() > pause_at + 0.05).await;
        let since = super::checks_streams::requests_now().await;
        let still_a = position();
        web::sleep_ms(500.0).await;
        let still_b = position();
        let asked = crate::generated::api::requests::requests(since).await.unwrap_or_default().iter().filter(|r| r.path.contains("clicks-48k")).count();
        let resume_at = pause_at + length;
        let resumed = match (&stream, copy) {
            (Some(s), _) => s.resume(resume_at),
            (None, Some(id)) => engine.resume_sound(id, resume_at),
            _ => false,
        };
        wait_for(4.0, || engine.now() > resume_at + 1.6).await;
        let after = position();
```

The verdict: the clicks after the resume lie where those before the pause lay,
moved by the pause's length, within 3 samples:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
        let offsets_before = click_offsets(ctx, &before, before_first, t0)?;
        let offsets_after = click_offsets(ctx, &later, later_first, t0 + length)?;
        let heard_during = onsets(&during, during_first, super::capture::CLICK_THRESHOLD, 2000).len();
        let reference = offsets_before.first().copied();
        let in_place = reference.is_some_and(|r| offsets_after.len() >= 2 && offsets_after.iter().all(|o| (o - r).abs() <= 3));
        let stood_still = still_a.is_some() && still_a == still_b;
        let went_on = match (still_b, after) {
            (Some(b), Some(a)) => a > b,
            _ => false,
        };
        lines.push(format!(
            "{which}: paused {paused}, position {still_a:?} then {still_b:?} 0.5 s later, {after:?} 1.6 s after the resume; requests while paused {asked}; clicks heard while paused {heard_during}; clicks against where they belong {offsets_before:?} before the pause, {offsets_after:?} after the resume (moved by the pause's {length} s)"
        ));
        if !paused || !resumed || !stood_still || !went_on || asked > 0 || heard_during > 0 || !in_place || offsets_before.len() < 2 {
            problems.push(which);
        }
```

**Watch for.**
- Do not pause music by stopping it and playing it again from its position:
  the stream is opened again (new reads, a gap).
- A paused item stands outside the timeline: the engine's pause, a rate change
  and a timeline seek leave it as it is.
- `pause` answers false before audio has started, for an item already paused,
  or one that has ended.

**See also.** "Pause, resume and seek the whole timeline"; "Stop a stream, or
close it" in BLUEPRINTS-Audio-StreamingLongTracks.md.

### Change the timeline's rate

**When you want this.** Slow motion, fast forward, a speed control. The rate is the
sound's speed: pitch follows; 0 stands still like a pause. The change is timed a
few milliseconds ahead on the audio clock, and the timeline and every playing sound
change speed at that same sample.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
            Row {
                for rate in rates {
                    button {
                        class: BUTTON_QUIET,
                        onclick: {
                            let page = page.clone();
                            move |_| {
                                // The rate of the whole engine: put back to 1 when the page is left.
                                page.engine().set_rate(rate);
                                page.on_leave("rate", |engine| engine.set_rate(1.0));
                            }
                        },
                        "rate {rate}"
                    }
                }
            }
            p { class: READOUT, "the rate and a pause are put back (rate 1, running) when this page is left" }
```

**Watch for.** The rate is shared engine state: the page puts it back to 1 when it
is left.

**See also.** "Change the playback rate, and stand still with rate 0".

### Change the playback rate, and stand still with rate 0

**When you want this.** Slow motion, fast forward, a tape stop: the timeline
and every sound change speed together (pitch follows).

**The shape.** `set_rate(r)` is timed a few milliseconds ahead on the audio
clock; the timeline and every playing sound change speed at the same sample.
At rate 0 the sound fades out, the timeline stops and `status()` is `Paused`;
`rate()` reads 0; back to 1, `Running`. The check measures the tone's
frequency, the timeline's speed and the joins between pieces at rates 2 and
0.5.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The rate: the sound follows (pitch shifts), the timeline runs that much faster; rate 0 stands still.
pub async fn rate(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&stream, 5.0).await?;
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for rate in [2.0, 0.5, 1.0] {
        engine.set_rate(rate);
        web::sleep_ms(800.0).await;
        let (n0, w0) = (engine.now(), web::now_ms());
        let run = join(&rec.record(1.0).await);
        let speed = (engine.now() - n0) / ((web::now_ms() - w0) / 1000.0);
        let heard = frequency(&run.left[run.left.len() / 4..], ctx.rate);
        // The joins between the stream's pieces at this rate (each piece is played faster or slower by the browser on
        // its own): a steady tone's residual, block by block, as in the joins check.
        let blocks = rec.record(2.0).await;
        let (largest, median, _, parts) = sine_residual_parts(&blocks, 500.0 * rate, ctx.rate);
        lines.push(format!("rate {rate}: tone {heard:.1} Hz, timeline {speed:.3}x real time, joins over 2 s ({parts} blocks): sine residual largest within a block {largest:.5} (median {median:.6})"));
        if (heard - 500.0 * rate).abs() > 500.0 * rate * 0.01 || (speed - rate).abs() > 0.05 * rate || largest > 0.005 {
            problems.push(format!("rate {rate}"));
        }
    }
    engine.set_rate(0.0);
    let asked = engine.now();
    let still = wait_for(3.0, || engine.status() == AudioStatus::Paused).await;
    // The sound fades out first (the schedule lead and the de-click fade) and the timeline stops where the audio
    // clock does, at the suspension that follows: from then on it stands still.
    let landed = wait_for(1.0, || engine.timeline_state() == codebrix_audio::timeline::TimelineState::Stopped).await;
    let n0 = engine.now();
    let landing = n0 - asked;
    web::sleep_ms(600.0).await;
    let moved = engine.now() - n0;
    let reported = engine.rate();
    engine.set_rate(1.0);
    let back = wait_for(3.0, || engine.status() == AudioStatus::Running).await;
    lines.push(format!("rate 0: status Paused {still}, the timeline stopped {:.1} ms after it was asked for (the fade before the suspension) {landed}, then moved {:.1} ms in 0.6 s, rate() {reported}; back to 1: Running {back}", landing * 1000.0, moved * 1000.0));
    if !still || !landed || landing > 0.1 || moved.abs() > 0.002 || !back || reported != 0.0 {
        problems.push("rate 0".to_string());
    }
    stream.close();
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join(", ")) }))
}
```

**Watch for.**
- At rates other than 1 each piece's buffer carries the next piece's first
  sample, so the browser's own speed change joins them without a seam
  (AGENT-README); the residual check proves it.

**See also.** "Change the timeline's rate".

## When the page is hidden

### Keep sound playing while the page is hidden

**When you want this.** A music player that must go on in a background tab. By
default the sound pauses with the picture (no frames are drawn) and both go on when
the page is shown again; `WhenHidden::KeepPlaying` keeps the sound and the timeline
going, the engine feeding its streams from a timer of its own.

**The shape.** `EngineOptions::when_hidden` set at start-up (here from
`?when-hidden=keep-playing`; see "Turn the page's address switches into engine
options" in BLUEPRINTS-Audio-GettingStarted.md); the Timeline page explains it
and links both ways of loading.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
    let keep = web::query_value("when-hidden").as_deref() == Some("keep-playing");
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
        Panel { title: "When the page is hidden",
            p {
                class: READOUT,
                if keep { "This page was opened with ?when-hidden=keep-playing: sound goes on while the page is hidden (another tab in front), the timeline with it." } else { "Sound pauses with the picture while the page is hidden and both go on when it is shown again (the default). Open the page with ?when-hidden=keep-playing for a music player's behaviour." }
            }
            Row {
                a { class: "text-indigo-700 underline", href: "/timeline?when-hidden=keep-playing", "Reload with keep-playing" }
                a { class: "text-indigo-700 underline", href: "/timeline", "Reload with the default" }
            }
        }
```

**Watch for.** `PageHidden` / `PageVisible` events report the change; an
interruption by the browser (a device lost) is reported separately as
`AudioInterrupted` / `AudioResumed`.

**See also.** "Choose what happens to sound when the page is hidden".

### Choose what happens to sound when the page is hidden

**When you want this.** The user switches tabs. By default the sound pauses
with the picture (the browser draws no frames); background music may need to
go on instead.

**The shape.** `EngineOptions::when_hidden`: `PauseWithPicture` (default:
status `Paused` while hidden, the timeline nearly still, both go on when shown;
`PageHidden` / `PageVisible` events) or `KeepPlaying` (status stays `Running`,
the timeline advances with the wall clock, and the engine feeds its streams
from a timer of its own: no underruns). The sample maps the address switch
`?when-hidden=keep-playing` to the option; the check judges whichever mode is
set.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
/// The engine's options from the address switches.
fn engine_options() -> EngineOptions {
    let mut options = EngineOptions::default();
    if let Some(rate) = web::query_value("rate").and_then(|v| v.parse::<f32>().ok()) {
        options.sample_rate = Some(rate);
    }
    if web::query_value("when-hidden").as_deref() == Some("keep-playing") {
        options.when_hidden = WhenHidden::KeepPlaying;
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    let track_events = stream.take_events();
    let underruns = track_events.iter().filter(|e| matches!(e, TrackEvent::Underrun { .. })).count();
    stream.close();
    let events = ctx.events_since(log);
    let advanced = n1 - n0;
    let wall = (w1 - w0) / 1000.0;
    if !hidden {
        return Err("the page could not be hidden in this browser (document.hidden stayed false after the driver opened another tab in front)".to_string());
    }
    let ok = if keep { status_hidden == AudioStatus::Running && underruns == 0 && advanced > wall * 0.8 } else { paused && status_hidden == AudioStatus::Paused && advanced < 0.5 };
    verdict(
        ok && visible && running,
        format!(
            "mode {}: hidden {hidden}, status while hidden {status_hidden:?}, the timeline advanced {advanced:.2} s in {wall:.2} s, stream underruns while hidden {underruns}; visible again {visible}, Running {running}; events {events:?}",
            if keep { "keep playing" } else { "pause with the picture" }
        ),
    )
}
```

**Watch for.**
- The hide and return are de-clicked too: `checks_cuts::hidden_cut` measures
  the step across them on a steady tone (default mode only - in KeepPlaying
  there is no cut, and the recorder is throttled while hidden).

**See also.** "Keep sound playing while the page is hidden".

## Rhythm on the timeline

### Schedule a whole bar or drum pattern on the timeline at once

**When you want this.** A rhythm must be exact whatever the page's frames do.
Scheduling every beat ahead on the timeline puts each one on its sample; the
frames only decide when a beat is asked for, never when it sounds.

**The shape.** On a click, compute each beat's timeline time from a start slightly
ahead of `now()` and call `play` for each; keep the ids or the times for a
read-out.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let start = bars.engine().now() + 0.3;
                        let mut lines = Vec::new();
                        for beat in 0..16 {
                            let at = start + beat as f64 * 60.0 / TEMPO;
                            let name = if beat % 4 == 0 { "tock" } else { "tick" };
                            match bars.play(name, at) {
                                Ok(id) => lines.push(format!("{name} {id:?} at {}", clock(at))),
                                Err(error) => lines.push(format!("Error: {error}")),
                            }
                        }
                        scheduled.set(lines);
                    },
                    "Schedule four bars at once"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // Kick on every beat, snare on beats 2 and 4, ticks on the off-beats: two bars.
                        let start = drums.engine().now() + 0.3;
                        let beat = 60.0 / TEMPO;
                        let mut lines = Vec::new();
                        for k in 0..8 {
                            let at = start + k as f64 * beat;
                            let _ = drums.play("kick", at);
                            if k % 2 == 1 {
                                let _ = drums.play("snare", at);
                            }
                            let _ = drums.play("tick", at + beat / 2.0);
                            lines.push(format!("beat {} at {}", k + 1, clock(at)));
                        }
                        scheduled.set(lines);
                    },
                    "Play a two-bar drum pattern"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
/// Beats a minute.
const TEMPO: f64 = 120.0;
```

**Watch for.** A timeline seek drops the plays the jump passed over, and places
again those still waiting for a time at or after the new position.

**See also.** "Start sounds on exact samples of the timeline" in
BLUEPRINTS-Audio-LoadingAndPlayingSounds.md; "Run a metronome with a look-ahead
scheduler driven by animation frames".

### Run a metronome with a look-ahead scheduler driven by animation frames

**Also seen in.** `samples/AudioDemo/frontend/src/pages/analysis.rs` (a drum pattern in the effects group), `samples/AudioDemo/frontend/src/pages/effects.rs` (the beat under the distortion sweep).

**When you want this.** A sound that repeats for as long as the user wants
(metronome, drum loop of separate hits), where scheduling everything at once is
not possible. Every frame, schedule each beat that falls in the next half second
and is not yet scheduled.

**The shape.** A `use_future` loop waits for each animation frame; while the
running signal is on, it keeps the next beat's index and time, plays every beat up
to `now + 0.5`, and remembers where it stopped. Turning it off forgets the
position, so the next start begins 0.1 s after `now`.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
    // The running metronome: every frame, every beat that falls in the next half second and is not yet scheduled is
    // scheduled at its exact time (the usual look-ahead scheduler; the frames only decide WHEN a beat is asked for,
    // never when it sounds).
    let looper = page.clone();
    use_future(move || {
        let page = looper.clone();
        let engine = page.engine().clone();
        async move {
            let mut next_beat: Option<(u64, f64)> = None;
            loop {
                web::next_frame().await;
                if !running() {
                    next_beat = None;
                    continue;
                }
                let now = engine.now();
                let (mut index, mut at) = next_beat.unwrap_or((0, now + 0.1));
                while at < now + 0.5 {
                    let name = if index % 4 == 0 { "tock" } else { "tick" };
                    let _ = page.play(name, at);
                    index += 1;
                    at += 60.0 / TEMPO;
                }
                next_beat = Some((index, at));
            }
        }
    });
```

**Watch for.**
- While the page is hidden no frames come and the loop schedules nothing; by
  default the engine pauses with the picture too.
- Each copy is tracked by `PageAudio`, so leaving the page stops the beats already
  scheduled.

**See also.** "Schedule a whole bar or drum pattern on the timeline at once".

## Pictures in step with the sound

### Draw from time_at_frame, never from the raw audio clock

**When you want this.** A picture follows the sound (a visualizer, a game
synced to music) and must move smoothly every frame.

**The shape.** The browser's audio clock (`AudioContext.currentTime`) reaches
the page in uneven steps (the device's callback). The engine reads it through a
fit against performance time that never runs backwards and corrects itself
slowly; `time_at_frame(timestamp)` gives the time for an animation frame's
timestamp. The check reads, every frame, the raw clock, `time_at_frame`,
`now()` and the browser's `getOutputTimestamp()` (also run through the crate's
own `timeline::ClockFit`), and compares each frame-to-frame step with the frame
interval.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// How smoothly the time runs from frame to frame (what a picture following it sees), against the raw audio clock.
pub async fn clock_smoothness(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let (readings, going) = sample_frames(engine);
    web::sleep_ms(4000.0).await;
    *going.borrow_mut() = false;
    let r = readings.borrow();
    let rate = engine.rate();
    let (mut raw, mut at_frame, mut now, mut stamped, mut fitted) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The crate's own smoothing (the fit the engine applies to currentTime) applied to getOutputTimestamp's pairs
    // instead: what the engine's clock would be on that source.
    let mut fit = codebrix_audio::timeline::ClockFit::new();
    let mut last_fitted: Option<f64> = None;
    let mut backwards = 0;
    let mut worst = (0usize, 0.0f64);
    for (k, pair) in r.windows(2).enumerate() {
        let e = (pair[1].at_frame - pair[0].at_frame) - (pair[1].timestamp - pair[0].timestamp) / 1000.0 * rate;
        if e.abs() > worst.1.abs() {
            worst = (k, e);
        }
        let wall = (pair[1].timestamp - pair[0].timestamp) / 1000.0 * rate;
        raw.push((pair[1].raw - pair[0].raw) - wall);
        at_frame.push((pair[1].at_frame - pair[0].at_frame) - wall);
        now.push((pair[1].now - pair[0].now) - wall);
        // getOutputTimestamp's pair carried to the frame's timestamp (the way a picture would use it, unsmoothed).
        if let (Some((c0, p0)), Some((c1, p1))) = (pair[0].stamp, pair[1].stamp) {
            let at0 = c0 + (pair[0].timestamp - p0) / 1000.0;
            let at1 = c1 + (pair[1].timestamp - p1) / 1000.0;
            stamped.push((at1 - at0) * rate - wall);
            fit.observe(p1, c1);
            if let Some(at) = fit.audio_at(pair[1].timestamp) {
                if let Some(before) = last_fitted {
                    fitted.push((at - before) * rate - wall);
                }
                last_fitted = Some(at);
            }
        }
        if pair[1].at_frame < pair[0].at_frame {
            backwards += 1;
        }
    }
```

The verdict: the engine's time for a frame steps with the frames (95% within
1 ms, never more than 4 ms off) and never backwards:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    verdict(
        f95 < 1.0 && fmax < 4.0 && backwards == 0,
        format!(
```

**Watch for.**
- Call `engine.tick(timestamp)` once per frame, early, before the picture asks
  for the frame's time, as the sample's frame loop does; never beside
  `run_frame_loop()` (AGENT-README, DRIVING THE ENGINE FROM THE APPLICATION'S
  OWN FRAME LOOP).
- `codebrix_audio::timeline::ClockFit` is browser-free: `observe(performance
  ms, audio s)` and `audio_at(performance ms)`, usable on any clock pair.

**See also.** "Drive the engine from the application's own frame loop" in
BLUEPRINTS-Audio-GettingStarted.md.

### Place a stream at a known timeline time

**When you want this.** Music that must stay in step with pictures, or a click
track whose clicks you want to know the times of. A stream opened with
`start: TrackStart::At(t)` begins at timeline time `t` (from `start_at`), and the
sample heard at timeline time T is its sample for T - before and after the first
click, through every timeline seek, its end and failures.

**The shape.** The track is placed half a second from now; the page records where
its clicks fall (`KnownClicks`: placement, first click, spacing, whether it loops).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    let mut play = {
        let page = page.clone();
        let (flagged, stamped) = (flagged.clone(), stamped.clone());
        move |file: &str, name: &str, clicks: Option<(f64, f64)>, looping: TrackLoop| {
            if let Some(old) = stream.peek().as_ref() {
                old.close();
            }
            // Placed on the timeline half a second from now, so that where each click falls is known.
            let start = page.engine().now() + 0.5;
            let mut options = StreamOptions { start: TrackStart::At(start), ..StreamOptions::in_group("music") };
            options.track.looping = looping;
            match page.open_track(name, TrackSource::Seekable(file.to_string()), options) {
                Ok(s) => {
                    stream.set(Some(s));
                    let loops = !matches!(looping, TrackLoop::Off);
                    known.set(clicks.map(|(first, spacing)| KnownClicks { start, first, spacing, loops }));
                    flagged.borrow_mut().clear();
                    stamped.borrow_mut().clear();
                }
                Err(error) => note.set(format!("Error: {error}")),
            }
        }
    };
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// A click track whose clicks are at known places: placed on the timeline at `start`, click k is at track time
/// `first + k * spacing`, so at timeline time `start + first + k * spacing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnownClicks {
    /// The timeline time the track was placed at (its sample 0 is heard then, with no offset set).
    pub start: f64,
    /// The track time of the first click.
    pub first: f64,
    /// The time between clicks.
    pub spacing: f64,
    /// The track loops (its clicks go on for ever); otherwise they end with the track.
    pub loops: bool,
}

impl KnownClicks {
    /// The click nearest to timeline time `time`: its number and timeline time (None before the first).
    pub fn nearest(&self, time: f64) -> Option<(u64, f64)> {
        let k = ((time - self.start - self.first) / self.spacing).round();
        (k >= 0.0).then(|| (k as u64, self.start + self.first + k * self.spacing))
    }

    /// Whether the marker of the known clicks is lit at timeline time `time`: for `mark` seconds from each click, and -
    /// for a track that does not loop - only for clicks inside the track (`length`, its length in seconds, when known):
    /// the marker stops when the track has ended.
    pub fn lit_at(&self, time: f64, mark: f64, length: Option<f64>) -> bool {
        let Some((k, at)) = self.nearest(time - mark / 2.0) else {
            return false;
        };
        let inside = self.loops || length.is_none_or(|l| self.first + k as f64 * self.spacing < l);
        inside && time >= at && time < at + mark
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
                button { id: "play-clicks", class: BUTTON_QUIET, onclick: move |_| p2("clicks-48k.ogg", "clicks", Some((0.0, 0.5)), TrackLoop::Off), "Play the click track (twice a second)" }
                button { id: "play-clicks-2s", class: BUTTON_QUIET, onclick: move |_| p3("clicks-2s-48k.ogg", "clicks-2s", Some((1.0, 2.0)), TrackLoop::WholeTrack), "Play the click track (once every 2 s)" }
```

**Watch for.** A stream that begins when ready (the default) is placed when its
first samples are heard; its own `seek()`/`seek_with()` places it anew.

**See also.** "Flash a picture exactly on beats"; "Stream for minutes without
drift or growing buffers" in BLUEPRINTS-Audio-StreamingLongTracks.md.

### Flash on the beat at the beat's own time

**When you want this.** A picture that reacts to the beat. The detector stamps each
beat at its own time (the start of its attack, within about a millisecond) and
answers only once it is final. `Analysis::beat` is true from the beat's own time
for one frame; `last_beat_at` (and `next_beat_at`, when analysed already) give the
exact times to flash or count down on.

**The shape.** BEAT is lit for a tenth of a second from `last_beat_at`; the small
flag is the one-frame `beat`; CLICK is lit from the click track's known times, for
comparison.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// How long the known-time marker stays lit after a click, in seconds.
const MARK: f64 = 0.1;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    // BEAT is timed from the detector's stamp: lit for a tenth of a second from last_beat_at.
    let beat_lit = last_beat.is_some_and(|b| at >= b && at - b < MARK);
    let lit = |on: bool, colour: &str| if on { format!("w-40 rounded-lg {colour} px-6 py-5 text-center font-mono text-2xl font-semibold text-white") } else { "w-40 rounded-lg bg-slate-200 px-6 py-5 text-center font-mono text-2xl font-semibold text-slate-400".to_string() };
    let beat_class = lit(beat_lit, "bg-indigo-600");
    let flag_class = if beat_now { "rounded bg-indigo-400 px-2 py-1 font-mono text-xs text-white" } else { "rounded bg-slate-100 px-2 py-1 font-mono text-xs text-slate-400" };
    // Lit from the KNOWN click times, while the track lasts: a track that does not loop ends (its length bounds the
    // clicks; its stream reports Ended once it has played out).
    let playing_now = stream();
    let length = playing_now.as_ref().and_then(|s| s.duration());
    let ended = playing_now.as_ref().is_some_and(|s| matches!(s.state(), TrackState::Ended | TrackState::Failed));
    let click_lit = known().is_some_and(|k| (k.loops || !ended) && k.lit_at(at, MARK, length));
    let click_class = lit(click_lit, "bg-amber-500");
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
            div { class: "flex flex-wrap items-center gap-6",
                span { id: "beat-flash", class: "{beat_class}", "BEAT" }
                span { id: "beat-flag", class: flag_class, "flag" }
                span { id: "click-marker", class: "{click_class}", "CLICK" }
```

**Watch for.** An Ogg/Vorbis click's attack begins with the encoder's pre-echo, a
faint millisecond or two before the click itself, and a beat is stamped there.

**See also.** "Flash a picture exactly on beats".

### Flash a picture exactly on beats

**When you want this.** A picture reacts to the beat of the music - and must
not be late or early by a frame's worth of jitter.

**The shape.** Poll `analysis(now, Some(source), 0, 8)` every frame. `beat` is
true from the beat's own time for one frame, never before it; for exact timing
use `last_beat_at` (the latest beat at or before the time) and
`next_beat_at` (the next, once analysed). A beat is stamped at the start of
its attack; on Ogg/Vorbis clicks that is the encoder's pre-echo, up to 4.5 ms
before the tick. The checks place click tracks and music at known timeline
times, record them, and compare each stamp and flag with the recorded attack.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_sync.rs
/// What a poller saw, frame by frame, of one source's analysis at the time as heard.
#[derive(Default)]
struct Seen {
    /// (time as heard, offset in use) at each rising edge of `beat`.
    flags: Vec<(f64, f64)>,
    /// Every distinct last_beat_at.
    stamps: Vec<f64>,
    /// (time as heard, next_beat_at) when a next beat was first announced.
    nexts: Vec<(f64, f64)>,
    /// (offset asked for, offset in use, context_time_for(now) - the context's current time + the output delay in
    /// use).
    mapping: Vec<(f64, f64, f64)>,
    /// The frames whose time as heard was earlier than the frame before's, and the largest step back.
    backwards: (u32, f64),
    frames: u32,
}

/// Polls `source`'s analysis every frame while `going` holds.
fn poll(engine: &AudioEngine, source: &str, going: Rc<Cell<bool>>, asked: Rc<Cell<f64>>) -> Rc<RefCell<Seen>> {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let (engine, source, out) = (engine.clone(), source.to_string(), seen.clone());
    spawn_local(async move {
        let mut was = false;
        let mut previous: Option<f64> = None;
        let context = engine.audio_context();
        while going.get() {
            web::next_frame().await;
            let now = engine.now();
            let mut s = out.borrow_mut();
            s.frames += 1;
            if let Some(p) = previous {
                if now < p {
                    s.backwards.0 += 1;
                    s.backwards.1 = s.backwards.1.max(p - now);
                }
            }
            previous = Some(now);
            if let Some(c) = engine.context_time_for(now) {
                s.mapping.push((asked.get(), engine.application_offset_in_use(), c - context.current_time() + engine.output_delay()));
            }
            if let Some(a) = engine.analysis(now, Some(&source), 0, 8) {
                if a.beat && !was {
                    s.flags.push((now, engine.application_offset_in_use()));
                }
                was = a.beat;
                if let Some(b) = a.last_beat_at {
                    if s.stamps.last().is_none_or(|l| (l - b).abs() > 0.05) {
                        s.stamps.push(b);
                    }
                }
                if let Some(n) = a.next_beat_at {
                    if n > now && s.nexts.last().is_none_or(|(_, l)| (l - n).abs() > 0.05) {
                        s.nexts.push((now, n));
                    }
                }
            }
        }
    });
    seen
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_sync.rs
pub async fn beat_stamps(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let mut lines = Vec::new();
    let mut ok = true;
    for (file, name, start_at, limit) in [("clicks-48k.ogg", "clicks", 0.0, 0.001), ("music.ogg", "music", 15.0, 0.002)] {
        let start = engine.now() + 0.6;
        let stream = open(engine, name, TrackSource::Seekable(file.to_string()), StreamOptions { start: TrackStart::At(start), start_at, ..StreamOptions::default() })?;
        let going = Rc::new(Cell::new(true));
        let seen = poll(engine, name, going.clone(), Rc::new(Cell::new(0.0)));
        let rec = ctx.rec()?;
        rec.begin();
        web::sleep_ms(4600.0).await;
        let blocks = rec.take();
        going.set(false);
        stream.close();
        let s = seen.borrow();
        let flag_times: Vec<f64> = s.flags.iter().map(|(t, _)| *t).collect();
        // The clicks against their recorded attacks (the Vorbis pre-echo, where a beat is stamped); the kicks
        // against their own time.
        let attacks = if name == "clicks" { click_attacks(rec, &blocks, |k| start + 0.5 * k as f64, 0.5)? } else { Vec::new() };
        let flags = if name == "clicks" { against_attacks(&flag_times, start, 0.0, 0.5, &attacks, ctx.rate) } else { against(&flag_times, start, 0.0, 0.5) };
        let stamps = if name == "clicks" { against_attacks(&s.stamps, start, 0.0, 0.5, &attacks, ctx.rate) } else { against(&s.stamps, start, 0.0, 0.5) };
        let own = against(&s.stamps, start, 0.0, 0.5);
        let others = s.stamps.len() - stamps.len();
        let (stamp_min, stamp_max) = span(&stamps);
        let worst = stamp_min.abs().max(stamp_max.abs());
        let (own_min, own_max) = span(&own);
        let after = flag_after_stamp(&flag_times, &s.stamps);
        let (after_min, _) = span(&after);
        // Clicks: within 4.5 ms before their own time (the pre-echo), never after; kicks: within the limit of theirs.
        let placed = if name == "clicks" { own_min >= -0.0045 && own_max <= 0.0005 } else { worst <= limit };
        ok &= own.len() >= 6 && placed && flags.len() >= 6 && after_min >= -0.0005;
```

**Watch for.**
- Measure a picture's lateness as the time drawn minus the beat's stamp, not
  against when the flag was first seen.
- A kick in music shares its moment with the bass line's attack: the kicks are
  held to 2 ms, the clicks to their pre-echo window.

**See also.** "Flash on the beat at the beat's own time"; "Measure how late a
beat indicator is against clicks at known times"; "Place a stream at a known
timeline time".

### Measure how late a beat indicator is against clicks at known times

**When you want this.** Checking sync on a device: compare when the page first sees
`beat` (and where the detector stamps it) with the click's own timeline time.

**The shape.** Each frame, on the rising edge of `beat`, the nearest known click
gives the flag's lateness (and, with the offset in use taken off, against the
click as heard); `last_beat_at` gives the stamp's. Medians of the last twenty are
shown; `?log-beats` writes each to the console.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// One measured flag: the click's number, the flag's lateness against the click's timeline time, and the offset in
/// use then (all in seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flagged {
    /// Which click.
    pub click: u64,
    /// The timeline time the page first saw beat = true, minus the click's own timeline time.
    pub late: f64,
    /// The application offset in use then.
    pub offset: f64,
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    Some(if sorted.len() % 2 == 0 { (sorted[middle - 1] + sorted[middle]) / 2.0 } else { sorted[middle] })
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    let offset_in_use = engine.application_offset_in_use();
    if beat_now && !*was_beat.peek() {
        *beats.write() += 1;
        // The flag's figure: the first frame that sees beat = true near a known click.
        if let Some(clicks) = *known.peek() {
            if let Some((click, time)) = clicks.nearest(at) {
                let late = at - time;
                let mut list = flagged.borrow_mut();
                if late.abs() < clicks.spacing / 2.0 && list.last().is_none_or(|f| f.click != click) {
                    list.push(Flagged { click, late, offset: offset_in_use });
                    if web::query_flag("log-beats") {
                        web::console_log(&format!("BEAT click {click} flagged {:.1} ms after its timeline time, offset in use {:.1} ms, {:.1} ms after it is heard", late * 1000.0, offset_in_use * 1000.0, (late - offset_in_use) * 1000.0));
                    }
                }
            }
        }
    }
    if beat_now != *was_beat.peek() {
        was_beat.set(beat_now);
    }
    // The stamp's figure: the time the detector gives the latest beat (last_beat_at), against the click's own time.
    let last_beat = analysis.as_ref().and_then(|a| a.last_beat_at);
    if let (Some(clicks), Some(beat)) = (*known.peek(), last_beat) {
        if let Some((click, time)) = clicks.nearest(beat) {
            let mut list = stamped.borrow_mut();
            if (beat - time).abs() < clicks.spacing / 2.0 && list.last().is_none_or(|(k, _)| *k != click) {
                list.push((click, beat - time));
                if web::query_flag("log-beats") {
                    web::console_log(&format!("STAMP click {click} last_beat_at {:+.2} ms from its timeline time", (beat - time) * 1000.0));
                }
            }
        }
    }
```

**Watch for.** What is left after the stamp is the device's: the output delay the
browser reports may not be the real one (a wireless headset adds its own), and a
picture reaches the screen a frame or more after it is drawn.

**See also.** "Flash a picture exactly on beats".

### Let the user calibrate the picture against the sound, and remember it

**When you want this.** A picture trails (or leads) the sound by a steady amount on
one device. `set_application_offset(s)` tells pictures a time `s` LATER than the
sound being heard, so what they draw happens `s` earlier against the sound: late by
80 ms, set +0.080. It moves no sound, is not a seek, and is taken over gradually
(0.2 s of offset per second).

**The shape.** A slider from -300 to +300 ms calls `Demo::set_offset_ms`, which
sets the engine's offset and keeps the value in local storage; at start-up the kept
value goes into `EngineOptions::application_offset` (in use at once, no glide). The
read-out shows the offset asked for and `application_offset_in_use()` while it
glides.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// The key the calibration offset is kept under in the browser's local storage.
pub const OFFSET_KEY: &str = "audiodemo.calibration-offset-ms";

/// The calibration offset kept in the browser's local storage (0 when none is kept or it cannot be read), within
/// the slider's range.
pub fn saved_offset_ms() -> i32 {
    web::stored(OFFSET_KEY).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(-300, 300)
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    /// Sets the calibration offset (milliseconds): the engine takes it over gradually, and it is kept in the
    /// browser's local storage for the next visit.
    pub fn set_offset_ms(&self, ms: i32) {
        let ms = ms.clamp(-300, 300);
        self.engine.set_application_offset(ms as f64 / 1000.0);
        web::store(OFFSET_KEY, &ms.to_string());
        let mut offset = self.offset_ms;
        offset.set(ms);
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
                        input {
                            id: "offset-slider",
                            class: "w-80",
                            r#type: "range",
                            min: "-300",
                            max: "300",
                            step: "5",
                            value: "{offset_target}",
                            oninput: move |e| {
                                let ms: i32 = e.value().parse().unwrap_or(0);
                                // The figures start again, so that the median is of flashes at this offset.
                                restart.borrow_mut().clear();
                                // Kept for every page and the next visit; the engine glides to it.
                                slider.set_offset_ms(ms);
                            }
                        }
                        button {
                            id: "offset-reset",
                            class: BUTTON_QUIET,
                            onclick: move |_| {
                                restart_reset.borrow_mut().clear();
                                reset.set_offset_ms(0);
                            },
                            "Reset to 0"
                        }
                    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    let offset_target = (demo.offset_ms)();
    let gliding = (offset_in_use * 1000.0 - offset_target as f64).abs() > 0.5;
    let offset_text = format!("calibration offset: {offset_target:+} ms   in use {:+.0} ms{}", offset_in_use * 1000.0, if gliding { " (gliding to it, 0.2 s per second)" } else { "" });
```

The local-storage helpers (nothing happens when storage is refused):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
/// The value kept under `key` in the browser's local storage (None when there is none, or storage is refused).
pub fn stored(key: &str) -> Option<String> {
    window().local_storage().ok().flatten()?.get_item(key).ok().flatten()
}

/// Keeps `value` under `key` in the browser's local storage (nothing happens when storage is refused).
pub fn store(key: &str, value: &str) {
    if let Some(storage) = window().local_storage().ok().flatten() {
        let _ = storage.set_item(key, value);
    }
}
```

**Watch for.** It is a setting of the listener's equipment, not of a page: it stays
as set on every page and is kept for the next visit (MAINTAINER-README).

**See also.** "Calibrate the picture against the sound with the application
offset".

### Calibrate the picture against the sound with the application offset

**When you want this.** On one device the picture trails (or leads) the sound
by a steady amount - a wireless headset, a slow display path.

**The shape.** `set_application_offset(s)`: pictures are told a time `s`
LATER than the sound being heard (late by 80 ms: +0.080). It moves no sound,
is not a seek (`seek_count()` unchanged), and is taken over gradually
(`EngineOptions::offset_glide`), so the time as heard never jumps or runs
backwards. The check records clicks with no offset and with +100 ms (they land
on the same samples), then sets -100 ms, and verifies that once glided
`context_time_for(now) - currentTime` moved by exactly the offset.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_sync.rs
pub async fn two_second_clicks(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let start = engine.now() + 0.6;
    let stream = open(engine, "clicks-2s", TrackSource::Seekable("clicks-2s-48k.ogg".to_string()), StreamOptions { start: TrackStart::At(start), ..StreamOptions::default() })?;
    let click_time = |k: i64| start + 1.0 + 2.0 * k as f64;
    let going = Rc::new(Cell::new(true));
    let asked = Rc::new(Cell::new(0.0f64));
    let seen = poll(engine, "clicks-2s", going.clone(), asked.clone());
    let seeks_before = engine.seek_count();
    // No offset: three clicks recorded.
    let recorded_before = click_attacks(rec, &rec.record(6.6).await, click_time, 2.0)?;
    // +100 ms: glided in 0.5 s; three clicks recorded while it is in use.
    engine.set_application_offset(0.1);
    asked.set(0.1);
    web::sleep_ms(800.0).await;
    let recorded_during = click_attacks(rec, &rec.record(5.2).await, click_time, 2.0)?;
    let before: Vec<i64> = recorded_before.iter().map(|(_, o, _)| *o).collect();
    let during: Vec<i64> = recorded_during.iter().map(|(_, o, _)| *o).collect();
    let attacks: Vec<(i64, i64, i64)> = recorded_before.iter().chain(recorded_during.iter()).copied().collect();
    let attack_offsets: Vec<i64> = attacks.iter().map(|(_, _, a)| *a).collect();
    // -100 ms: a glide of 200 ms of offset back (1 s): the time as heard must not run backwards.
    engine.set_application_offset(-0.1);
    asked.set(-0.1);
    web::sleep_ms(6000.0).await;
    engine.set_application_offset(0.0);
    asked.set(0.0);
    web::sleep_ms(800.0).await;
    let seeks_after = engine.seek_count();
    going.set(false);
    stream.close();
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_sync.rs
    // The mapping once each offset is fully in use: the change of context_time_for(now) - currentTime.
    let settled = |o: f64| -> Vec<f64> { s.mapping.iter().filter(|(a, u, _)| (*a - o).abs() < 1e-9 && (*u - o).abs() < 1e-6).map(|(_, _, m)| *m).collect() };
    let (m0, mp, mn) = (settled(0.0), settled(0.1), settled(-0.1));
    let (up, down) = (mean(&mp) - mean(&m0), mean(&mn) - mean(&m0));
    let (flag_min, flag_max) = span(&flags);
    let (stamp_min, stamp_max) = span(&stamps);
    let (next_min, next_max) = span(&nexts);
    let in_place = before.len() >= 3 && during.len() >= 2 && before.iter().chain(during.iter()).all(|p| (0..=2).contains(p));
    let ok = in_place
        && flags.len() >= 6
        && after_min >= -0.0005
        && own.len() >= 6
        && own_min >= -0.0045
        && own_max <= 0.0005
        && (nexts.is_empty() || (next_min - stamp_min).abs().max((next_max - stamp_max).abs()) <= 0.001)
        && !m0.is_empty()
        && !mp.is_empty()
        && !mn.is_empty()
        && (up - 0.1).abs() < 0.002
        && (down + 0.1).abs() < 0.002
        && seeks_after == seeks_before
        && s.backwards.0 == 0;
```

**Watch for.**
- `application_offset()` is what was asked for, `application_offset_in_use()`
  what is in use while it glides.
- Best set by the user with a slider against a click track; the sample keeps
  it in local storage as a setting of the listener's equipment (see "Let the
  user calibrate the picture against the sound, and remember it").

**See also.** "Let the user calibrate the picture against the sound, and
remember it".

### Choose which output delay the time as heard takes off

**When you want this.** `now()` is the time AS HEARD: the output delay the browser
reports is taken off. For a device whose reported figure is wrong, use a figure of
your own (`OutputDelay::Fixed(s)`) or none (`OutputDelay::Zero`).

**The shape.** Three radio buttons and, for a figure of one's own, a slider;
`set_output_delay` is taken over a little at a time.
`reported_output_delay()` and `output_delay()` show both figures.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    /// Changes which output delay the time as heard takes off (the engine takes the new figure over gradually).
    pub fn set_output_delay(&self, delay: OutputDelay) {
        self.engine.set_output_delay(delay);
        let mut setting = self.output_delay;
        setting.set(delay);
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    let delay = (demo.output_delay)();
    let fixed_ms = match delay {
        OutputDelay::Fixed(s) => (s * 1000.0).round() as i32,
        _ => (engine.reported_output_delay() * 1000.0 / 5.0).round() as i32 * 5,
    };
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
            div { class: "mt-2 flex flex-wrap items-center gap-4 font-mono text-xs text-slate-700",
                span { id: "delay-readout", "output delay: the browser reports {engine.reported_output_delay() * 1000.0:.1} ms; taken off the time as heard {engine.output_delay() * 1000.0:.1} ms" }
                for (id, label, choice) in [("delay-reported", "use the browser's figure", OutputDelay::Reported), ("delay-fixed", "use my own figure", OutputDelay::Fixed(fixed_ms as f64 / 1000.0)), ("delay-zero", "take nothing off", OutputDelay::Zero)] {
                    label { class: "flex items-center gap-1",
                        input {
                            id: id,
                            r#type: "radio",
                            name: "output-delay",
                            checked: std::mem::discriminant(&delay) == std::mem::discriminant(&choice),
                            onchange: {
                                let demo = delay_choice.clone();
                                move |_| demo.set_output_delay(choice)
                            },
                        }
                        "{label}"
                    }
                }
                if matches!(delay, OutputDelay::Fixed(_)) {
                    label { class: "flex items-center gap-1",
                        input {
                            id: "delay-fixed-ms",
                            r#type: "range",
                            min: "0",
                            max: "400",
                            step: "5",
                            value: "{fixed_ms}",
                            oninput: move |e| {
                                let ms: f64 = e.value().parse().unwrap_or(0.0);
                                delay_fixed.set_output_delay(OutputDelay::Fixed(ms / 1000.0));
                            }
                        }
                        "{fixed_ms} ms"
                    }
                }
            }
```
