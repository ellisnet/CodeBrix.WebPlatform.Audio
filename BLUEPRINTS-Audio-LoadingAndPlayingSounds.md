# CodeBrix.WebPlatform.Audio Blueprints: Loading and playing sounds

These recipes cover short sounds - clicks, hits, chimes, beeps - from the file
on the server to the copy that is heard: a backend action that serves each
effect whole with its content type and an ETag, the generated client fetching
the bytes once, `load_sound` decoding them, and `play` starting a copy on the
exact sample the timeline maps its time to. They show which format to choose
for effects and which decoder runs for each, what a load of bytes that are no
sound reports, how to release a sound and see the memory loaded sounds hold,
where a copy really is (`sound_timing`, `sound_position`), how a copy limit
keeps a sound fired every frame from piling up, and how a file must be made to
loop whole without a hole.

The last two recipes are for code that knows nothing of audio - a graphics
layer, a game library - and plays a loaded sound by name, or reads the shared
timeline, through the platform's clock and sound providers that the engine
registers. As in the other audio files, a feature recipe from the sample's
pages sits beside the rule recipe whose in-page check proves it.

Reach for this file when you add sound effects to an application, when you
decide which file format they ship in, or when a sound starts late or loops
with a gap.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Serve short sounds whole as files with their content type and an ETag](#serve-short-sounds-whole-as-files-with-their-content-type-and-an-etag)
- [Load a short sound from the backend once, through the generated client](#load-a-short-sound-from-the-backend-once-through-the-generated-client)
- [Load a page's sounds when the page opens](#load-a-pages-sounds-when-the-page-opens)
- [Choose FLAC for effects, and see what each decoded sound holds](#choose-flac-for-effects-and-see-what-each-decoded-sound-holds)
- [Pick the file format for effects and know which decoder runs](#pick-the-file-format-for-effects-and-know-which-decoder-runs)
- [Load an Ogg/Vorbis file whole as a sound](#load-an-oggvorbis-file-whole-as-a-sound)
- [Report bytes that are no sound](#report-bytes-that-are-no-sound)
- [Release a loaded sound and watch the memory loaded sounds hold](#release-a-loaded-sound-and-watch-the-memory-loaded-sounds-hold)
- [Play a loaded sound now, or at an exact timeline time](#play-a-loaded-sound-now-or-at-an-exact-timeline-time)
- [Start sounds on exact samples of the timeline](#start-sounds-on-exact-samples-of-the-timeline)
- [Know where a loaded sound's copy is](#know-where-a-loaded-sounds-copy-is)
- [Limit how many copies of a sound play at once](#limit-how-many-copies-of-a-sound-play-at-once)
- [Make a sound that loops whole without a hole](#make-a-sound-that-loops-whole-without-a-hole)
- [Play a sound through the platform's sound provider, by name](#play-a-sound-through-the-platforms-sound-provider-by-name)
- [Use the platform's clock and sound providers and the seek count](#use-the-platforms-clock-and-sound-providers-and-the-seek-count)

## Related blueprints

- [BLUEPRINTS-Audio-ServingAudioFiles.md](BLUEPRINTS-Audio-ServingAudioFiles.md) - the backend side: the sound files beside the backend, their ETags and how each was made
- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - the engine these sounds are loaded into, and the first user action that lets them be heard
- [BLUEPRINTS-Audio-MixingAndEffects.md](BLUEPRINTS-Audio-MixingAndEffects.md) - groups, volumes, pan and effects for the copies you play
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - rhythms scheduled on the timeline, and what a pause, a rate or a seek does to copies
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - when a sound is too long to load whole
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the recorder and helpers the checks in this file use
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - what the sample does not show of copies yet: changing one playing copy's volume, playing part of a sound

---

## Getting short sounds from the backend

### Serve short sounds whole as files with their content type and an ETag

**When you want this.** Effects the frontend loads whole. Serve each as a FILE
result from disk - never a byte array built per request - with its real content
type and a strong ETag.

**The shape.** A `[WireFile]` action by file name returns `PhysicalFile(path,
contentType, null, new EntityTagHeaderValue(etag))`; an unknown name answers 404
with the platform's standard problem body, listing the names there are. The
generated client gets `effect_bytes` (whole file), `effect_stream` and
`effect_url`.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/EffectsController.cs
using AudioDemo.Assets;
using CodeBrix.WebPlatform.Backend.Problems;
using CodeBrix.WebPlatform.Core.Mapping;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Net.Http.Headers;

namespace AudioDemo.Api.Controllers;

/// <summary>
/// The short sounds (AudioDemo.Assets, Audio/effects/): FLAC files - the format the library recommends for effects -
/// and one sound each as WAV and MP3, served unchanged from disk by file name (api/effects/kick.flac). The frontend
/// reads a whole file with the generated <c>effect_bytes</c> function and hands the bytes to the audio engine, which
/// decodes it once and plays it any number of times.
/// </summary>
[ApiController]
[AllowAnonymous]
[Route("api/effects")]
public sealed class EffectsController : ControllerBase
{
    private readonly AudioLibrary library;

    /// <summary>Creates the controller.</summary>
    /// <param name="library">The sound files (one for the backend).</param>
    public EffectsController(AudioLibrary library)
    {
        this.library = library;
    }

    /// <summary>A short sound by its file name (such as "kick.flac", "beep.wav" or "beep.mp3").</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The file from disk (audio/flac, audio/wav or audio/mpeg) with its entity tag, or 404 with the standard problem body.</returns>
    [HttpGet("{file}")]
    [WireFile]
    public IActionResult Effect(string file)
    {
        AudioFile sound = library.GetEffect(file);
        if (sound == null) return new ApiProblemResult(ApiProblems.NotFound("There is no sound named '" + file + "'. The sounds are: " + string.Join(", ", library.EffectNames) + "."));
        return PhysicalFile(sound.Path, sound.ContentType, null, new EntityTagHeaderValue(sound.ETag));
    }
}
```

**See also.** "Give every served file a strong ETag computed once from its
bytes" and "Keep the sound files in a library copied beside the backend, found
by file name" in BLUEPRINTS-Audio-ServingAudioFiles.md.

### Load a short sound from the backend once, through the generated client

**When you want this.** Effects - clicks, hits, chimes - are loaded whole and
played any number of times. The crate never fetches: the application downloads
the bytes itself (here with the generated client function of the backend's
`[WireFile]` action) and hands them to `load_sound`, which decodes once and
registers the sound under a name.

**The shape.** `ensure_effect` returns the loaded sound's `SoundInfo` at once when
a sound of that name is loaded already (pages share one engine, so the second page
to ask does not download again); otherwise `effects::effect_bytes(file)` reads the
whole file and `engine.load_sound(name, &bytes, options).await` decodes it. Both
kinds of error become text with the file name.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// Fetches a short sound from the backend (the generated `effect_bytes`) and registers it under `name`, unless a
/// sound of that name is loaded already.
pub async fn ensure_effect(engine: &AudioEngine, name: &str, file: &str, options: SoundOptions) -> Result<SoundInfo, String> {
    if let Some(info) = engine.sound_info(name) {
        return Ok(info);
    }
    let bytes = effects::effect_bytes(file).await.map_err(|e| format!("{file}: {}", e.message()))?;
    engine.load_sound(name, &bytes, options).await.map_err(|e| format!("{file}: {e}"))
}
```

**Watch for.**
- `load_sound` decodes Ogg/Vorbis ALWAYS with the crate's own decoder, in thin
  slices so the page keeps drawing; FLAC, WAV and MP3 with the browser's.
- The options given at load (group, volume, pan, looping, copy limit, spatial,
  effects, analysis) apply to every copy; `set_sound_options` changes them for
  copies started from then on.

**See also.** "Serve short sounds whole as files with their content type and an
ETag".

### Load a page's sounds when the page opens

**Also seen in.** Every page under `samples/AudioDemo/frontend/src/pages/` (home.rs, mixing.rs, positional.rs, effects.rs, analysis.rs, timeline.rs).

**When you want this.** A page needs a handful of sounds before its buttons do
anything. Load them in the background as the page opens and show the first error.

**The shape.** `use_future` runs once per page mount; each sound is loaded into the
group the page plays it in (`SoundOptions::in_group`), and an error goes into the
page's note line.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file) in [("tick", "tick.flac"), ("tock", "tock.flac"), ("kick", "kick.flac"), ("snare", "snare.flac")] {
                if let Err(error) = ensure_effect(&engine, name, file, SoundOptions::in_group("effects")).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
```

**Watch for.** A button pressed before the load finished gets an error from
`play` (the sample ignores it with `let _ =`): no sound, nothing breaks.

## Formats and decoding

### Choose FLAC for effects, and see what each decoded sound holds

**When you want this.** Deciding the format of your effects. FLAC is lossless,
exactly as long as what was recorded, smaller than WAV, and decoded by every
current browser. WAV works the same but is larger. MP3 carries its encoder's delay
and padding: a browser that does not trim it starts the sound late and loops it
with a gap. Long tracks are Ogg/Vorbis, streamed; Ogg/Opus is not supported.

**The shape.** The Formats page loads the same beep as FLAC, WAV and MP3 and
prints each `SoundInfo`: sample rate, channels, frames, duration, memory and which
decoder made it (`source`).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
fn describe(name: &str, info: &SoundInfo) -> String {
    format!("{name}: {} Hz, {} channel(s), {} frames = {:.4} s, {} KB, decoded by {:?}", info.sample_rate, info.channels, info.frames, info.duration, info.memory_bytes / 1024, info.source)
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
    let load = engine.clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file) in [("beep-flac", "beep.flac"), ("beep-wav", "beep.wav"), ("beep-mp3", "beep.mp3")] {
                match ensure_effect(&engine, name, file, SoundOptions::in_group("effects")).await {
                    Ok(info) => lines.write().push(describe(file, &info)),
                    Err(error) => note.set(format!("Error: {error}")),
                }
            }
        }
    });
```

What the page tells the user:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
        PageHead { title: "Effect formats",
            p {
                "FLAC, WAV and MP3 are decoded by the browser's own decoder, Ogg/Vorbis always by the crate (in thin "
                "slices, so the page keeps drawing). FLAC is the format to use for effects: lossless, exactly as long "
                "as what was recorded, smaller than WAV. An MP3 carries its encoder's padding at both ends, so it starts "
                "a little late and cannot loop without a gap - play the three in a row and listen to where each starts."
            }
        }
```

**Watch for.** Listen to the three on the half-second grid: the MP3 is late by its
padding where the browser does not trim it (AGENT-README, Which format for
effects).

**See also.** "Pick the file format for effects and know which decoder runs".

### Pick the file format for effects and know which decoder runs

**When you want this.** You choose formats for short effects and long tracks,
and want to know what each costs.

**The shape.** `load_sound(name, &bytes, SoundOptions)` decodes once and
registers the sound: FLAC, WAV and MP3 through the browser's decoder;
Ogg/Vorbis always through the crate's own decoder, in thin slices so the page
keeps drawing frames. `SoundInfo` reports rate, channels, frames, duration and
`source`. Bytes that are no sound give `AudioError::BrowserCouldNotDecode`. The
check also plays the same beep in the three formats at known times: FLAC and
WAV start alike, MP3 later by its encoder's padding.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
pub async fn formats(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for (name, file) in [("beep-flac", "beep.flac"), ("beep-wav", "beep.wav"), ("beep-mp3", "beep.mp3")] {
        let started = web::now_ms();
        match ensure_effect(engine, name, file, SoundOptions::default()).await {
            Ok(info) => lines.push(format!("{file}: {} Hz, {} ch, {} frames = {:.4} s, {:?}, decoded in {:.0} ms", info.sample_rate, info.channels, info.frames, info.duration, info.source, web::now_ms() - started)),
            Err(error) => problems.push(error),
        }
    }
    // An Ogg/Vorbis file loaded whole: decoded by the crate in slices; the frames go on meanwhile.
    let bytes = tracks::track_bytes("ambient.ogg").await.map_err(|e| e.message())?;
    let gaps = Rc::new(RefCell::new(Vec::<f64>::new()));
    let going = Rc::new(RefCell::new(true));
    let (g, f) = (gaps.clone(), going.clone());
    spawn_local(async move {
        let mut last = web::next_frame().await;
        while *f.borrow() {
            let now = web::next_frame().await;
            g.borrow_mut().push(now - last);
            last = now;
        }
    });
    let started = web::now_ms();
    let loaded = engine.load_sound("ambient-loaded", &bytes, SoundOptions::default()).await;
    let took = web::now_ms() - started;
    *going.borrow_mut() = false;
    let longest = gaps.borrow().iter().cloned().fold(0.0, f64::max);
    match loaded {
        Ok(info) => {
            lines.push(format!("ambient.ogg (16 s stereo 48 kHz): {} frames, {:?}, decoded by the crate in {took:.0} ms; longest frame interval meanwhile {longest:.1} ms", info.frames, info.source));
            if info.source != SoundSource::OggVorbis || info.frames != 768_000 {
                problems.push(format!("ambient.ogg: {info:?}"));
            }
        }
        Err(error) => problems.push(format!("ambient.ogg: {error}")),
    }
    match engine.load_sound("not-a-sound", b"this is a line of text, not a sound file at all", SoundOptions::default()).await {
        Err(AudioError::BrowserCouldNotDecode(text)) => lines.push(format!("bytes that are no sound: BrowserCouldNotDecode(\"{text}\")")),
        other => problems.push(format!("bytes that are no sound gave {other:?}")),
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // Where each format starts when asked for at an exact time (the same beep).
    let t = engine.now() + 0.4;
    engine.play("beep-flac", t).map_err(|e| e.to_string())?;
    engine.play("beep-mp3", t + 0.5).map_err(|e| e.to_string())?;
    engine.play("beep-wav", t + 1.0).map_err(|e| e.to_string())?;
    let run = join(&rec.record(2.0).await);
    let found = onsets(&run.left, run.first, 0.01, 4000);
    let expected = [rec.sample_of(t), rec.sample_of(t + 0.5), rec.sample_of(t + 1.0)];
    if found.len() == 3 {
        let off: Vec<i64> = found.iter().zip(expected.iter()).map(|(f, e)| f - e.unwrap_or(0)).collect();
        lines.push(format!("first audible sample after the asked time: FLAC +{} samples, MP3 +{} (MP3 is {:.2} ms late: its encoder's padding), WAV +{}", off[0], off[1], (off[1] - off[0]) as f64 * 1000.0 / ctx.rate, off[2]));
        if off[0] != off[2] {
            problems.push("FLAC and WAV should start alike".to_string());
        }
    } else {
        problems.push(format!("onsets {found:?}"));
    }
    let memory = engine.sound_memory();
    engine.release_sound("ambient-loaded");
    lines.push(format!("sound memory {} KB, after releasing ambient-loaded {} KB", memory / 1024, engine.sound_memory() / 1024));
    verdict(problems.is_empty(), format!("{}{}", lines.join("; "), if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }))
```

**Watch for.**
- Effects in FLAC (lossless, exact length, smaller than WAV); MP3 carries its
  encoder's delay and padding, so its start and loop are not exact
  everywhere; long tracks as Ogg/Vorbis, streamed. Ogg/Opus is not supported
  (AGENT-README, Which format for effects).
- `release_sound(name)` gives the memory back; `sound_memory()` reports it.

**See also.** "Choose FLAC for effects, and see what each decoded sound holds";
"Load an Ogg/Vorbis file whole as a sound"; "Report bytes that are no sound";
"Release a loaded sound and watch the memory loaded sounds hold".

### Load an Ogg/Vorbis file whole as a sound

**When you want this.** A short Ogg/Vorbis loop or sting you want to play like an
effect rather than stream. The crate decodes it itself (in thin slices, so the
page keeps drawing) and the result is a sound like any other.

**The shape.** The whole file is read with the generated `track_bytes` function of
the track action, handed to `load_sound`, described, and played.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let page = ogg.clone();
                        spawn(async move {
                            let engine = page.engine().clone();
                            match tracks::track_bytes("ambient.ogg").await {
                                Ok(bytes) => match engine.load_sound("ambient-sound", &bytes, SoundOptions::in_group("effects")).await {
                                    Ok(info) => {
                                        lines.write().push(describe("ambient.ogg (loaded whole)", &info));
                                        let _ = page.play("ambient-sound", engine.now());
                                    }
                                    Err(error) => note.set(format!("Error: {error}")),
                                },
                                Err(error) => note.set(format!("Error: {}", error.message())),
                            }
                        });
                    },
                    "Load and play an Ogg/Vorbis file as a sound (16 s)"
                }
```

**Watch for.** A two-minute track loaded whole holds all its decoded samples in
memory; stream long tracks instead (see "Stream a long Ogg/Vorbis track: open it
and answer its requests with the generated client" in
BLUEPRINTS-Audio-StreamingLongTracks.md).

**See also.** "Pick the file format for effects and know which decoder runs".

### Report bytes that are no sound

**When you want this.** A download can bring an error page, a truncated file or a
format no decoder knows. `load_sound` answers with an `AudioError` that says what
went wrong in plain words; show it.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let engine = bad.clone();
                        spawn(async move {
                            match engine.load_sound("bad", b"these bytes are text, not a sound file", SoundOptions::default()).await {
                                Ok(info) => note.set(format!("loaded?! {info:?}")),
                                Err(error) => note.set(format!("Error (as it should be): {error}")),
                            }
                        });
                    },
                    "Try bytes that are no sound"
                }
```

**See also.** "Pick the file format for effects and know which decoder runs".

### Release a loaded sound and watch the memory loaded sounds hold

**When you want this.** A sound is no longer needed (a level is over, a page is
left). `release_sound(name)` stops its copies with the de-click fade and frees it;
`sound_memory()` and `sound_names()` say what is held.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let had = release.release_sound("ambient-sound");
                        note.set(format!("released the Ogg sound: {had}"));
                    },
                    "Release the Ogg sound"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
            p { class: READOUT, "memory held by loaded sounds: {engine.sound_memory() / 1024} KB ({engine.sound_names().len()} sounds)" }
```

**Watch for.** `release_sound` answers whether there was a sound of that name. A
copy of a released sound is ended: `sound_position(id)` gives None for it.

**See also.** "Pick the file format for effects and know which decoder runs".

## Playing copies

### Play a loaded sound now, or at an exact timeline time

**When you want this.** Every sound effect. `play(name, at)` starts a copy at
timeline time `at` and returns its `SoundId`; a time "now" (or already past) is
the first moment that can still be scheduled. Sounds start on the exact audio
sample the timeline maps their time to.

**The shape.** Buttons call `play` with `engine.now()`; the format comparison
places three copies on a half-second grid from a moment slightly ahead.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/formats.rs
            Row {
                button { class: BUTTON, onclick: move |_| { let _ = flac.play("beep-flac", flac.engine().now()); }, "FLAC" }
                button { class: BUTTON, onclick: move |_| { let _ = wav.play("beep-wav", wav.engine().now()); }, "WAV" }
                button { class: BUTTON, onclick: move |_| { let _ = mp3.play("beep-mp3", mp3.engine().now()); }, "MP3" }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // The three at exact times half a second apart: the MP3 is late by its padding.
                        let at = all.engine().now() + 0.2;
                        let _ = all.play("beep-flac", at);
                        let _ = all.play("beep-mp3", at + 0.5);
                        let _ = all.play("beep-wav", at + 1.0);
                    },
                    "FLAC, MP3, WAV on a half-second grid"
                }
            }
```

**Watch for.**
- A start "now" is scheduled the 20 ms schedule lead later. Never compute a copy's
  position from the time it was asked for: use `sound_position(id)` or
  `sound_timing(id)`'s `start_time` (AGENT-README, WHERE A COPY IS).
- `play_with(name, at, PlayOptions { .. })` gives one copy its own volume, pan,
  position, group, looping, offset, play time, fade-in and effects (see
  BLUEPRINTS-Audio-MixingAndEffects.md and
  BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md).

**See also.** "Start sounds on exact samples of the timeline"; "Know where a
loaded sound's copy is".

### Start sounds on exact samples of the timeline

**When you want this.** A metronome, a drum pattern, a sound tied to an
animation key: sounds must start exactly when asked, not when a timer fires.

**The shape.** `play(name, at)` with a timeline time ahead of now schedules
the copy on the exact audio sample the timeline maps that time to. The check
plays eight one-sample clicks a quarter second apart and a reference click
started straight on the context 1000 samples after the first click's sample:
the reference is heard exactly 1000 samples after it, and every interval is
exact.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// Sounds started at exact timeline times start on exactly the audio-context sample the timeline maps them to (the
/// same sample a reference click started straight on the audio context lands on).
pub async fn exact_starts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    ensure_impulse(engine)?;
    let t = engine.now() + 0.5;
    let count = 8;
    for k in 0..count {
        engine.play(IMPULSE, t + k as f64 * 0.25).map_err(|e| e.to_string())?;
    }
    let first = rec.sample_of(t).ok_or("no mapping")?;
    // The reference: a click of -1 started straight on the context, 1000 samples after the first.
    let context = rec.context();
    let buffer = context.create_buffer(1, 1, rec.rate() as f32).map_err(|e| format!("{e:?}"))?;
    buffer.copy_to_channel(&[-1.0], 0).map_err(|e| format!("{e:?}"))?;
    let reference = context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
    reference.set_buffer(Some(&buffer));
    reference.connect_with_audio_node(rec.input()).map_err(|e| format!("{e:?}"))?;
    reference.start_with_when((first + 1000) as f64 / rec.rate()).map_err(|e| format!("{e:?}"))?;
    let run = join(&rec.record(3.2).await);
    let heard = onsets(&run.left, run.first, 0.3, 100);
    let engine_clicks: Vec<i64> = heard.iter().copied().filter(|s| run.left[(s - run.first) as usize] > 0.0).collect();
    let reference_clicks: Vec<i64> = heard.iter().copied().filter(|s| run.left[(s - run.first) as usize] < 0.0).collect();
    let expected: Vec<i64> = (0..count).filter_map(|k| rec.sample_of(t + k as f64 * 0.25)).collect();
    let errors: Vec<i64> = engine_clicks.iter().zip(&expected).map(|(h, e)| h - e).collect();
    let intervals: Vec<i64> = engine_clicks.windows(2).map(|w| w[1] - w[0]).collect();
    // Against the reference click (the same recording, so the recorder's own timing cancels out): exactly 1000
    // samples after the first click.
    let against_reference = reference_clicks.first().zip(engine_clicks.first()).map(|(r, e)| r - e);
    verdict(
        engine_clicks.len() == count && against_reference == Some(1000) && errors.windows(2).all(|w| w[0] == w[1]),
        format!(
            "{} clicks heard; against the timeline's samples (as the recorder places them) {errors:?}; the reference click started straight on the context 1000 samples after the first click's sample was heard {against_reference:?} samples after it; intervals {intervals:?} samples (0.25 s = {} samples); reference started at sample {} heard at {:?}",
            engine_clicks.len(),
            (0.25 * rec.rate()).round(),
            first + 1000,
            reference_clicks
        ),
    )
}
```

**Watch for.**
- Schedule ahead (`engine.now() + 0.5` here). A start "now", or at a time
  already past, is the first moment that can still be scheduled: the 20 ms
  schedule lead later.
- Make test clicks at the context's own rate (`ensure_impulse`): a resampled
  click is blurred over several samples.

**See also.** "Play a loaded sound now, or at an exact timeline time"; "Schedule
a whole bar or drum pattern on the timeline at once" in
BLUEPRINTS-Audio-TimelineTimingAndSync.md.

### Know where a loaded sound's copy is

**When you want this.** You draw a playhead or sync something to a loaded
sound's copy, and need its position - including before it really started,
round its loop, across a pause, after it stopped.

**The shape.** `sound_timing(id)` gives the copy's timing as scheduled; its
`start_time` is the REAL start (the schedule lead after a start asked for
"now"). `sound_position(id)` gives seconds into the copy for the time heard:
its offset until it starts, round its loop, standing still while the timeline
is paused, `None` once it has ended. A play asked for while paused waits at its
offset.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
pub async fn sound_position(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    ensure_impulse(engine)?;
    let rate = rec.rate();
    let mut problems = Vec::new();
    // 1. A click asked for "now": its real start, and where it is heard.
    rec.begin();
    web::sleep_ms(300.0).await;
    let asked = engine.now();
    let first = engine.play(IMPULSE, asked).map_err(|e| e.to_string())?;
    let timing = engine.sound_timing(first).ok_or("no timing for a copy just started")?;
    let waiting = engine.sound_position(first);
    let lead_ms = (timing.start_time - asked) * 1000.0;
    if waiting != Some(0.0) {
        problems.push(format!("before its start the copy reported {waiting:?}, not its offset 0"));
    }
    if lead_ms <= 0.0 {
        problems.push(format!("the real start was not after the time asked for ({lead_ms:.2} ms)"));
    }
    engine.play(IMPULSE, timing.start_time + 0.25).map_err(|e| e.to_string())?;
    web::sleep_ms(900.0).await;
    let ended = engine.sound_position(first);
    if ended.is_some() {
        problems.push(format!("the click that played out still reported {ended:?}"));
    }
    let run = join(&rec.take());
    let heard: Vec<i64> = onsets(&run.left, run.first, 0.3, 100).into_iter().filter(|s| run.left[(s - run.first) as usize] > 0.0).collect();
    let expected = (((timing.start_time + 0.25) * rate).round() - (timing.start_time * rate).round()) as i64;
    let apart = heard.windows(2).next().map(|w| w[1] - w[0]);
    if heard.len() != 2 || apart.is_none_or(|a| (a - expected).abs() > 1) {
        problems.push(format!("{} clicks heard, {apart:?} samples apart (expected {expected}: the copy asked for \"now\" started where its timing says)", heard.len()));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    let length = engine.sound_info(tone).map_or(1.0, |i| i.duration);
    let id = engine.play_with(tone, engine.now(), PlayOptions { offset: Some(0.25), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let start = engine.sound_timing(id).ok_or("no timing for the looping copy")?.start_time;
    let mut readings = Vec::new();
    for _ in 0..8 {
        web::sleep_ms(200.0).await;
        let now = engine.now();
        readings.push((now, engine.sound_position(id)));
    }
    let worst_ms = readings.iter().filter_map(|(now, p)| p.map(|p| ((0.25 + (now - start)).rem_euclid(length) - p).abs() * 1000.0)).fold(0.0, f64::max);
    let wrapped = readings.windows(2).any(|w| matches!((w[0].1, w[1].1), (Some(a), Some(b)) if b < a));
    if readings.iter().any(|(_, p)| p.is_none()) || worst_ms > 1.0 || !wrapped {
        problems.push(format!("the looping copy (length {length:.3} s, offset 0.25): readings {readings:?}, worst against its arithmetic {worst_ms:.3} ms, went round its loop {wrapped}"));
    }
    engine.pause();
    let stopped = wait_for(3.0, || engine.status() == AudioStatus::Paused && engine.timeline_state() == TimelineState::Stopped).await;
    let paused_a = engine.sound_position(id);
    let asked_while_paused = engine.play_with(tone, engine.now(), PlayOptions { offset: Some(0.5), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let pending = engine.sound_position(asked_while_paused);
    web::sleep_ms(300.0).await;
    let paused_b = engine.sound_position(id);
    engine.resume();
    let running = wait_for(3.0, || engine.timeline_state() == TimelineState::Running).await;
    web::sleep_ms(300.0).await;
    let resumed = engine.sound_position(id);
    let pending_after = engine.sound_position(asked_while_paused);
    if !stopped || !running || paused_a.is_none() || paused_a != paused_b || resumed.is_none() || resumed == paused_b {
        problems.push(format!("pause (stopped {stopped}, running again {running}): {paused_a:?} then {paused_b:?} while paused, {resumed:?} 0.3 s after the resume"));
    }
    if pending != Some(0.5) || pending_after.is_none_or(|p| p == 0.5) {
        problems.push(format!("a play asked for while paused reported {pending:?} (its offset 0.5 expected), then {pending_after:?} after the resume"));
    }
```

**Watch for.**
- Do not compute a position from the time you asked for: use
  `sound_position(id)` or `sound_timing(id).start_time` (AGENT-README, COMMON
  PITFALLS).
- `is_playing(id)` can stay true a moment after `sound_position(id)` is `None`
  (nodes are let go after `cleanup_margin`, or an echo's tail).

**See also.** "Play a loaded sound now, or at an exact timeline time".

### Limit how many copies of a sound play at once

**When you want this.** A sound fired every frame (gunfire, footsteps, a
chime) must not pile up into a roar.

**The shape.** `SoundOptions::copy_limit: Some(CopyLimit { max_copies,
when_full })`. `WhenFull::StopOldest` (default) stops the oldest copy (faded);
`WhenFull::IgnoreNew` refuses the new one with
`AudioError::CopyLimitReached`. The same name loaded twice with different
options gives two sounds with two limits.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// The copy limit: the oldest copy stops (default), or a new one is refused.
pub async fn copy_limit(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    ensure_effect(engine, "chime-two", "chime.flac", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 2, when_full: WhenFull::StopOldest }), volume: 0.3, ..SoundOptions::default() }).await?;
    ensure_effect(engine, "chime-one", "chime.flac", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 1, when_full: WhenFull::IgnoreNew }), volume: 0.3, ..SoundOptions::default() }).await?;
    let t = engine.now() + 0.2;
    let a = engine.play("chime-two", t).map_err(|e| e.to_string())?;
    let b = engine.play("chime-two", t + 0.1).map_err(|e| e.to_string())?;
    let c = engine.play("chime-two", t + 0.2).map_err(|e| e.to_string())?;
    let first = engine.play("chime-one", t).map_err(|e| e.to_string())?;
    let refused = engine.play("chime-one", t + 0.1);
    let through_provider = audio_provider().and_then(|p| p.play("chime-one", t + 0.15));
    wait_for(2.0, || engine.now() > t + 0.5).await;
    let playing = (engine.is_playing(a), engine.is_playing(b), engine.is_playing(c), engine.is_playing(first));
    for id in [a, b, c, first] {
        engine.stop(id, engine.now());
    }
    verdict(
        playing == (false, true, true, true) && matches!(refused, Err(AudioError::CopyLimitReached(_))) && through_provider.is_some(),
        format!("limit 2, oldest stops: playing after the third start (first, second, third) = ({}, {}, {}); limit 1, new ones ignored: {refused:?}, through the platform's provider {through_provider:?} (an id that never plays)", playing.0, playing.1, playing.2),
    )
}
```

**Watch for.**
- Through the platform's sound provider a refused start still returns an id
  (of a copy that never plays).

**See also.** "Play a sound through the platform's sound provider, by name".

### Make a sound that loops whole without a hole

**When you want this.** A looping effect (an engine hum, a circling buzz) must
not drop at its wrap.

**The shape.** A sound looped with `SoundLoop::Whole` joins its last sample to
its first. Fades at the file's ends make a hole at every wrap. Make the file a
whole number of cycles of every component and with no fades, so the sample
after the last is the first again. The check loops both kinds and compares the
smallest level over two-period windows with the median: about 1 for the
seamless file, far lower for the faded one.

**Code.**

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
  buzz.flac              eight harmonics of 110 Hz, 2 s, with a 20 ms fade at each end (for the
                         filter sweep and distortion: NOT for looping whole - the fades make a hole
                         of about 40 ms at every wrap)
  buzz-seamless.flac     the same eight harmonics of 110 Hz, exactly 2 s and NO fades, made for
                         looping whole: 2 s is a whole number of cycles of every harmonic (220 of
                         110 Hz), so the sample after the last is the first again and the loop
                         joins exactly (the circling sound of the positional page)
  beep.flac, beep.wav, beep.mp3
                         the same 660 Hz beep in the three formats the browser decodes
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_page.rs
/// The level of a recording over sliding windows of `window` samples (hop 96) inside each block: the smallest over
/// the median (1 for a steady level; a hole makes it small). Blocks are measured one by one (the page may miss one).
fn level_dip(blocks: &[Block], window: usize) -> (f64, usize) {
    let mut levels = Vec::new();
    for block in blocks {
        let mut from = 0;
        while from + window <= block.left.len() {
            levels.push(rms(&block.left[from..from + window]));
            from += 96;
        }
    }
    let smallest = levels.iter().cloned().fold(f64::INFINITY, f64::min);
    (smallest / median(&levels).unwrap_or(1.0).max(1e-12), levels.len())
}

/// The buzz of the positional page loops whole with no hole: buzz-seamless.flac (2 s, no fades) looped holds its
/// level through every wrap; buzz.flac (a fade at each end), looped the same way for contrast, drops at each wrap.
pub async fn looped_buzz(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    // Two periods of the 110 Hz fundamental: the level of the buzz over it is the same wherever it starts.
    let window = (2.0 * ctx.rate / 110.0).round() as usize;
    let mut found = Vec::new();
    for (name, file) in [("selftest-buzz-seamless", "buzz-seamless.flac"), ("selftest-buzz-faded", "buzz.flac")] {
        ensure_effect(engine, name, file, SoundOptions { looping: SoundLoop::Whole, ..SoundOptions::default() }).await?;
        let id = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
        web::sleep_ms(300.0).await;
        // 4.5 s: at least two wraps (one every 2 s).
        let blocks = rec.record(4.5).await;
        engine.stop(id, engine.now());
        web::sleep_ms(200.0).await;
        found.push((file, level_dip(&blocks, window), blocks.len()));
    }
    let (seamless, faded) = ((found[0].1).0, (found[1].1).0);
    verdict(
        seamless > 0.95 && faded < 0.6,
        format!(
            "looped whole, 4.5 s recorded each ({} and {} blocks), the smallest level over {window}-sample windows against the median: {} {seamless:.4} (no hole at the wraps), {} {faded:.4} (its fades make a hole at each wrap)",
            found[0].2, found[1].2, found[0].0, found[1].0
        ),
    )
}
```

**Watch for.**
- The same rule for sounds made in the page: the self-test's tone helpers make
  blocks of a whole number of periods ("so that the loop has no seam").

**See also.** "Load sounds as positioned, and loop one whole without a hole at
the wrap" in BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md.

## Playing from code that knows nothing of audio

### Play a sound through the platform's sound provider, by name

**When you want this.** A part of the application that knows nothing of audio (a
graphics layer, a game library) wants to play a sound the application loaded, or
read the shared timeline. The engine registers itself as the platform's clock and
sound providers (`codebrix_webplatform::timeline`), so that code needs only the
platform crate.

**The shape.** `clock_provider()` and `audio_provider()` are `Option`s: None when
nothing is registered. The provider plays a sound by the name the application
loaded it under, at a timeline time.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
    let provider_now = clock_provider().map(|p| clock(p.now())).unwrap_or_else(|| "none registered".to_string());
    let sound_provider = if audio_provider().is_some() { "registered" } else { "none registered" };
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
            Row {
                button { class: BUTTON, onclick: move |_| { let _ = play.play("chime", play.engine().now()); }, "Play the chime now" }
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        // The same sound through the platform's sound provider, by name, half a second from now
                        // (what a graphics layer that knows nothing of audio does).
                        if let Some(provider) = audio_provider() {
                            let _ = provider.play("chime", through_platform.now() + 0.5);
                        }
                    },
                    "Play it through the platform's sound provider in 0.5 s"
                }
            }
```

The imports:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
use codebrix_audio::browser::SoundOptions;
use codebrix_webplatform::timeline::{audio_provider, clock_provider};
```

**Watch for.**
- A start the copy limit refuses still gives an id through the provider (of a
  copy that never plays).
- `EngineOptions::register_providers` switches the registration off.

**See also.** CodeBrix.WebPlatform AGENT-README,
`codebrix_webplatform::timeline`; "Use the platform's clock and sound providers
and the seek count"; "Limit how many copies of a sound play at once".

### Use the platform's clock and sound providers and the seek count

**When you want this.** Code that is not audio code - a graphics layer, an
animation crate - needs the timeline's time, its state and whether it jumped,
without depending on the audio crate.

**The shape.** The engine registers itself as the platform's
`codebrix_webplatform::timeline` clock provider and sound provider. Through
them: `now()`, `state()`, `rate()`, `seek(t)`, `seek_count()`, and `play(name,
at)` / `analysis(at, &AnalysisRequest)`. The seek count starts at 1 and grows by
one for every real move; a seek to within a millisecond of the current time is
no move at all - a play asked for ahead survives it and is heard on its exact
sample.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The platform's clock and sound providers are the engine, and the seek count follows the rules.
pub async fn providers(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let clock = clock_provider().ok_or("no clock provider registered")?;
    let sound = audio_provider().ok_or("no sound provider registered")?;
    let mut problems = Vec::new();
    let difference = (clock.now() - engine.now()).abs();
    if difference > 0.002 {
        problems.push(format!("the provider's now() differs from the engine's by {:.1} ms", difference * 1000.0));
    }
    if clock.state() != TimelineState::Running || (clock.rate() - 1.0).abs() > 1e-9 {
        problems.push(format!("state {:?} rate {}", clock.state(), clock.rate()));
    }
    let count = clock.seek_count();
    if count < 1 {
        problems.push(format!("seek count {count}: a provider that reports moves starts at 1"));
    }
    // A seek to the time the timeline reads changes nothing: a play asked for ahead survives and is heard at its
    // exact sample; the count stays.
    ensure_impulse(engine)?;
    let rec = ctx.rec()?;
    let at = engine.now() + 0.6;
    let id = engine.play(IMPULSE, at).map_err(|e| e.to_string())?;
    clock.seek(clock.now());
    let after_noop = clock.seek_count();
    let survived = engine.is_playing(id);
    let expected = rec.sample_of(at).ok_or("no mapping")?;
    let blocks = rec.record(1.2).await;
    let run = join(&blocks);
    let heard = onsets(&run.left, run.first, 0.3, 100);
    if after_noop != count {
        problems.push(format!("the seek count moved from {count} to {after_noop} for a seek to the current time"));
    }
    if !survived || heard.first() != Some(&expected) {
        problems.push(format!("the play asked for ahead: still playing {survived}, heard at {heard:?}, expected sample {expected}"));
    }
    // A real seek counts.
    clock.seek(clock.now() + 3.0);
    let after_real = clock.seek_count();
    if after_real != count + 1 {
        problems.push(format!("a real seek moved the count from {count} to {after_real}"));
    }
    let played = sound.play(IMPULSE, engine.now() + 0.1);
    let analysed = sound.analysis(engine.now(), &AnalysisRequest { source: None, waveform_samples: 16, spectrum_bands: 4 });
    if played.is_none() || analysed.is_none() {
        problems.push(format!("the sound provider: play {played:?}, analysis {}", analysed.is_some()));
    }
    verdict(problems.is_empty(), format!("provider now() within {:.3} ms of the engine's; seek count {count} at the start, {after_noop} after a seek to the current time (the play asked for ahead survived and was heard at sample {expected} exactly), {after_real} after a real seek; play by name and analysis through the sound provider work{}", difference * 1000.0, if problems.is_empty() { String::new() } else { format!("; PROBLEMS: {}", problems.join("; ")) }))
}
```

**Watch for.**
- A clock that takes control and hands over the timeline's own time stops
  nothing: write followers to compare `seek_count()` frame to frame and treat
  only a change as a jump.
- A start the copy limit refuses still gives an id through the sound provider
  (of a copy that never plays).

**See also.** "Play a sound through the platform's sound provider, by name".
