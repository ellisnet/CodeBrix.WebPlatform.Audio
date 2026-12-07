# CodeBrix.WebPlatform.Audio Blueprints: Raw samples and processing

These recipes cover sound the application makes or changes itself: a block of
samples computed in the page and played as a sound, a raw stream pushed piece
by piece or pulled by the engine shortly before it is heard, and a hook that
processes a streamed track's samples as they are scheduled. They show why a
pulled source or a hook answers a change within tenths of a second while a
pushed stream is heard as far behind as it was pushed ahead, and why a
synthesiser's Stop calls `stop` rather than `finish_input`.

The feature recipes from the sample's Own samples page sit beside the rule
recipes whose in-page checks measure where a change is heard, and what plays
after `stop` and after `finish_input`.

Reach for this file when you generate sound - a tone, a drone, rendered music -
or want your own processing on a track as it plays.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Play a block of samples made in the page as a sound](#play-a-block-of-samples-made-in-the-page-as-a-sound)
- [Play the application's own samples: a block, a pushed stream, a hook](#play-the-applications-own-samples-a-block-a-pushed-stream-a-hook)
- [Synthesise a stream the engine pulls shortly before it is heard](#synthesise-a-stream-the-engine-pulls-shortly-before-it-is-heard)
- [Stop a raw stream now, not with finish_input](#stop-a-raw-stream-now-not-with-finish_input)
- [Stop a raw stream at once rather than letting it play out](#stop-a-raw-stream-at-once-rather-than-letting-it-play-out)
- [Process a streamed track's samples with a hook](#process-a-streamed-tracks-samples-with-a-hook)
- [Hear a hook's or a pulled source's change within tenths of a second](#hear-a-hooks-or-a-pulled-sources-change-within-tenths-of-a-second)

## Related blueprints

- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - the streamed tracks a hook processes
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - playing a finished block like any loaded sound
- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - stopping what a page started when it is left
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the recorder the checks in this file use
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - microphone input and MIDI, which the package does not offer

---

## Samples made in the page

### Play a block of samples made in the page as a sound

**When you want this.** A sound computed rather than recorded: a bell, a UI blip, a
generated note. A finished block becomes a sound like a decoded file.

**The shape.** Compute the samples at the engine's `sample_rate()` (planar `f32`,
one `Vec` per channel), wrap them in `SampleBlock::new(rate, channels)`, register
them with `add_samples(name, block, options)`, then `play` by name.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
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
```

**Watch for.** `SampleBlock::new` returns an error for samples it cannot accept;
the page joins both errors into one note.

**See also.** "Play the application's own samples: a block, a pushed stream, a
hook".

### Play the application's own samples: a block, a pushed stream, a hook

**When you want this.** Synthesised or rendered sound: a tone made in the
page, a generator that produces samples as it goes, processing applied to a
stream.

**The shape.** `add_samples(name, SampleBlock::new(rate, channels), options)`
makes a sound from a finished block. `open_raw_stream(name, rate, channels,
options)` gives a `RawStream`: push pieces while `wants_seconds()` is above a
margin, from a task that awaits a frame between rounds, and `finish_input()`
at the end. `set_processor(Some(Box::new(|position, rate, channels| ..)))`
runs the application's function on the samples the schedule-ahead time before
they are heard. A stream at 44.1 kHz in a 48 kHz context is resampled with no
seam at any join.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // A stream pushed piece by piece: 500 Hz at 44.1 kHz, a tenth of a second at a time, with a hook that halves it.
    let stream = engine.open_raw_stream("synth", 44_100, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    let calls = Rc::new(RefCell::new(0u32));
    let counted = calls.clone();
    stream.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        *counted.borrow_mut() += 1;
        for v in channels[0].iter_mut() {
            *v *= 0.5;
        }
    })));
    let feeding = Rc::new(RefCell::new(true));
    let (feeder, going) = (stream.clone(), feeding.clone());
    spawn_local(async move {
        let mut n: u64 = 0;
        while *going.borrow() {
            while feeder.wants_seconds() > 0.1 {
                let piece: Vec<f32> = (0..4410).map(|i| ((n + i) as f64 * 500.0 * std::f64::consts::TAU / 44_100.0).sin() as f32 * 0.5).collect();
                n += 4410;
                if feeder.push(vec![piece]).is_err() {
                    break;
                }
            }
            web::next_frame().await;
        }
        feeder.finish_input();
    });
    wait_for(5.0, || stream.state() == codebrix_audio::track::TrackState::Playing).await;
    web::sleep_ms(500.0).await;
    let blocks = rec.record(4.0).await;
    *feeding.borrow_mut() = false;
    let (largest, median, peak, _) = super::capture::sine_residual_parts(&blocks, 500.0, rate);
    web::sleep_ms(200.0).await;
    stream.close();
    // The hook halves 0.5: heard at 0.25 x the panner's 0.707.
    let expected_peak = 0.25 * std::f64::consts::FRAC_1_SQRT_2;
```

**Watch for.**
- A raw stream is panned to the centre: a mono peak of 0.25 is heard at 0.25
  times 0.707 per channel.
- Never call the engine from inside a hook or a pulled source.

**See also.** "Play a block of samples made in the page as a sound"; "Synthesise
a stream the engine pulls shortly before it is heard"; "Process a streamed
track's samples with a hook".

### Synthesise a stream the engine pulls shortly before it is heard

**When you want this.** Endless generated sound - an ambience, a drone, rendered
music - whose parameters may change while it plays. A pulled source is asked for
the next samples only the schedule-ahead time (about 0.3 s) before they are heard,
so a change is heard that soon.

**The shape.** `open_raw_stream(name, rate, channels, options)` (through
`PageAudio`) gives a `RawStream`; `set_source(Some(Box::new(closure)))` installs a
closure `(position, rate, &mut channels) -> frames written` that fills the buffers
it is given. The key is read from an `Rc<Cell<..>>` the button changes.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
            p { class: READOUT, id: "synth-readout", "the stream is made {ahead:.2} s ahead of what is heard (pulled: the engine asks for its samples shortly before they are due); key {key_now}" }
```

**Watch for.**
- Fewer samples than asked for end the stream after them.
- The samples are made on the page's main thread: right for synthesised or
  rendered sound, not for an instrument that must answer a key within
  milliseconds.
- Never call the engine from inside a pulled source or a hook.
- A pushed raw stream (`push`, `push_interleaved` while `wants_seconds()` is above
  0) is heard as far behind as it was pushed ahead: for a generator that must
  answer changes, pull (AGENT-README, Streams).

**See also.** "Hear a hook's or a pulled source's change within tenths of a
second"; "Play the application's own samples: a block, a pushed stream, a hook".

### Stop a raw stream now, not with finish_input

**When you want this.** A stop button for generated sound. `finish_input()` only
says no more samples will come and lets what was given PLAY OUT (seconds of it);
`stop(at)` silences it with the short fade; `close()` silences and forgets it.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
                        let running = synth.peek().clone();
                        if let Some(s) = running {
                            // Stop means stop: silenced now (with the engine's short fade), not finish_input() -
                            // "no more samples" - which would let what was made play out.
                            s.stop(start_synth.engine().now());
                            synth.set(None);
                            return;
                        }
```

**See also.** "Stop a raw stream at once rather than letting it play out".

### Stop a raw stream at once rather than letting it play out

**When you want this.** A synthesiser's "Stop" must silence it now, though
seconds of samples were pushed ahead.

**The shape.** `finish_input()` only says no more samples will come: what was
pushed plays out. `stop(at)` silences the stream (faded); `close()` silences
and forgets it. The check pushes the stream's whole buffer-ahead, then measures
0.25-0.75 s after each call.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_page.rs
/// A raw stream stops at once on stop() (the Own samples page's Stop), where finish_input() - "no more samples" - lets the
/// seconds already pushed ahead play out.
pub async fn raw_stop(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let mut levels = Vec::new();
    for stop in [true, false] {
        let stream = engine.open_raw_stream(if stop { "raw-stop" } else { "raw-end" }, 44_100, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
        // As the page does: push while the stream wants more (its buffer-ahead amount).
        let mut n: u64 = 0;
        let ahead = stream.wants_seconds();
        while stream.wants_seconds() > 0.1 {
            let piece: Vec<f32> = (0..4410).map(|i| ((n + i) as f64 * 300.0 * std::f64::consts::TAU / 44_100.0).sin() as f32 * 0.4).collect();
            n += 4410;
            stream.push(vec![piece]).map_err(|e| e.to_string())?;
        }
        wait_for(5.0, || stream.state() == TrackState::Playing).await;
        web::sleep_ms(500.0).await;
        let before = rms(&rec.record(0.3).await.iter().flat_map(|b| b.left.iter().copied()).collect::<Vec<f32>>());
        if stop {
            stream.stop(engine.now());
        } else {
            stream.finish_input();
        }
        web::sleep_ms(250.0).await;
        let after = rms(&rec.record(0.5).await.iter().flat_map(|b| b.left.iter().copied()).collect::<Vec<f32>>());
        stream.stop(engine.now());
        web::sleep_ms(300.0).await;
        levels.push((ahead, n as f64 / 44_100.0, before, after));
    }
    let (stopped, ended) = (levels[0], levels[1]);
    verdict(
        stopped.3 < 0.001 && stopped.2 > 0.05 && ended.3 > 0.05,
        format!(
            "{:.1} s pushed ahead (the stream wanted {:.2} s at the start); level before {:.4}; 0.25-0.75 s after stop(): {:.5} (stopped at once); the same after finish_input() instead: {:.4} (the pushed seconds play out)",
            stopped.1, stopped.0, stopped.2, stopped.3, ended.3
        ),
    )
}
```

**Watch for.**
- Something pushed 4 s ahead is heard 4 s later: for a generator that must
  answer changes, pull (`set_source`) or lower `track.buffer_ahead`.

**See also.** "Stop a raw stream now, not with finish_input".

## Processing a track with a hook

### Process a streamed track's samples with a hook

**When you want this.** Your own processing on a track as it plays: a bit crusher,
a gate, a custom filter, a level you measure yourself.

**The shape.** `set_processor(Some(Box::new(closure)))` on an `OggStream`; the
closure gets `(position, rate, &mut channels)` for each piece as it is processed -
the schedule-ahead time (0.3 s) before it is heard, after the loop cuts - however
much of the track is held decoded ahead. A switch read through an `Rc<Cell<bool>>`
turns the effect on and off. `queued_ahead()` (held decoded) and
`processed_ahead()` (handed to the browser) show the two distances.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/raw.rs
            p { class: READOUT, "the hook {hook_state} (heard about 0.3 s after the change: the hook runs that far ahead of what is heard)" }
            if let Some((held, processed)) = hook_ahead {
                p { class: READOUT, id: "hook-readout", "held decoded ahead {held:.2} s (against a slow network); processed by the hook and handed to the browser {processed:.2} s ahead" }
            }
```

**Watch for.** A hook's change is heard about 0.3-0.4 s later; set
`track.schedule_ahead` to `buffer_ahead` for the most protection against a
main-thread stall, at the cost of slower response.

**See also.** "Hear a hook's or a pulled source's change within tenths of a
second"; "Play the application's own samples: a block, a pushed stream, a hook".

### Hear a hook's or a pulled source's change within tenths of a second

**When you want this.** A processing hook or a generator must answer a
control promptly, while the stream still holds seconds decoded ahead against
the network.

**The shape.** A stream HOLDS `buffer_ahead` (4 s) decoded but PROCESSES only
`schedule_ahead` (0.3 s) ahead: the hook, the resampler and the analysis run
then. So a hook's change reaches the output about 0.3-0.4 s later, whatever is
held. A raw stream with `set_source(Some(Box::new(|position, rate, channels|
-> written)))` is pulled the same schedule-ahead before it is heard. The check
toggles a halving flag read by the hook (and a pulled source's amplitude),
finds where the level falls in the recording, and also stops the pulled stream.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_fixes.rs
pub async fn prompt_changes(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let context = engine.audio_context();
    // The hook on a streamed tone.
    let stream = open(engine, "hooked-tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    let halve = Rc::new(Cell::new(false));
    let flag = halve.clone();
    stream.set_processor(Some(Box::new(move |_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        if flag.get() {
            for channel in channels.iter_mut() {
                for v in channel.iter_mut() {
                    *v *= 0.5;
                }
            }
        }
    })));
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(1500.0).await;
    let (held, processed) = (stream.queued_ahead(), stream.processed_ahead());
    rec.begin();
    web::sleep_ms(300.0).await;
    let toggled = (context.current_time() * rate).round() as i64;
    halve.set(true);
    web::sleep_ms(1000.0).await;
    let blocks = rec.take();
    stream.close();
    let hook_late = change_at(&blocks, toggled, first_level(&blocks)).map(|s| (s - toggled) as f64 / rate);
    web::sleep_ms(300.0).await;
    // A pulled raw stream whose source halves its level when asked.
    let raw = engine.open_raw_stream("pulled-tone", 48_000, 1, StreamOptions::default()).map_err(|e| e.to_string())?;
    let amplitude = Rc::new(Cell::new(0.4f32));
    let source_amplitude = amplitude.clone();
    raw.set_source(Some(Box::new(move |position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        let a = source_amplitude.get();
        for (i, v) in channels[0].iter_mut().enumerate() {
            *v = ((position + i as u64) as f64 * 500.0 * std::f64::consts::TAU / 48_000.0).sin() as f32 * a;
        }
        channels[0].len()
    })));
    wait_for(5.0, || raw.state() == TrackState::Playing).await;
    web::sleep_ms(800.0).await;
    let pulled_ahead = raw.queued_ahead();
    rec.begin();
    web::sleep_ms(300.0).await;
    let changed = (context.current_time() * rate).round() as i64;
    amplitude.set(0.2);
    web::sleep_ms(1000.0).await;
    let blocks = rec.take();
    let pull_late = change_at(&blocks, changed, first_level(&blocks)).map(|s| (s - changed) as f64 / rate);
```

**Watch for.**
- The samples are made on the main thread ahead of time: right for
  synthesised or rendered sound, not for an instrument that must answer a key
  within milliseconds.
- A pulled source that writes fewer samples than asked for ends the stream
  after them.

**See also.** "Synthesise a stream the engine pulls shortly before it is heard";
"Process a streamed track's samples with a hook".
