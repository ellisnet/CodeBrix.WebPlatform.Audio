# CodeBrix.WebPlatform.Audio Blueprints: Positional sound and analysis

These recipes cover two things the engine computes for you. Positional sound:
the listener placed in a right-handed space in metres, sounds loaded as
positioned and played at fixed points or moved every frame (gliding so that
the moves do not step), and the choice between equal-power and head-modelled
panning for the copies started next. Analysis: the waveform, spectrum,
loudness and beats of everything heard, of one group, or of one sound or
stream, computed from the decoded samples and looked up by timeline time, so
that a page can draw a visualizer or a meter with no canvas at all.

The feature recipes from the sample's Positional and Analysis pages sit beside
the rule recipes whose in-page checks measure the left and right levels of a
tone around the listener, and count beats by their stamps against a click
track.

Reach for this file when sounds must come from places in a scene, or when a
page needs levels, a spectrum or the beat of what is heard.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Place the listener for positional sound](#place-the-listener-for-positional-sound)
- [Load sounds as positioned, and loop one whole without a hole at the wrap](#load-sounds-as-positioned-and-loop-one-whole-without-a-hole-at-the-wrap)
- [Play sounds at fixed points around the listener](#play-sounds-at-fixed-points-around-the-listener)
- [Move a sound around the listener every frame](#move-a-sound-around-the-listener-every-frame)
- [Switch between equal-power and head-modelled panning for later copies](#switch-between-equal-power-and-head-modelled-panning-for-later-copies)
- [Position sounds around a listener](#position-sounds-around-a-listener)
- [Show the waveform, spectrum and loudness without a canvas](#show-the-waveform-spectrum-and-loudness-without-a-canvas)
- [Analyse one group instead of everything heard](#analyse-one-group-instead-of-everything-heard)
- [Analyse what is heard without a canvas](#analyse-what-is-heard-without-a-canvas)

## Related blueprints

- [BLUEPRINTS-Audio-MixingAndEffects.md](BLUEPRINTS-Audio-MixingAndEffects.md) - pan without positions, and values glided every frame
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - flashing a picture on the beats the analysis finds
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - loading the sounds that are positioned here
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the recorder the checks in this file use
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - positioned streams, distance models and a moving listener, not shown by this sample

---

## Positional sound

### Place the listener for positional sound

**When you want this.** 3D sound. The listener is set with
`Listener::looking_at(position, target, up)` or left at its default: at the
origin, looking ahead. Axes are metres, right-handed, +X right, +Y up, -Z forward
(a 3D camera's position, forward and up fit unchanged).

**The shape.** The page sets the default listener when it opens and keeps the undo
that puts it back when the page is left (the listener is shared engine state).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

**Watch for.** The listener glides to a new position over `EngineOptions::glide`
like a source; call `set_listener` every frame for a moving camera.

**See also.** "Position sounds around a listener".

### Load sounds as positioned, and loop one whole without a hole at the wrap

**When you want this.** Sounds that come from a place: footsteps, an engine, a
buzzing insect. A sound loaded with `SoundOptions.spatial` goes through the
panner; a looping one needs a file made to loop.

**The shape.** `SoundOptions { spatial: Some(SpatialOptions::default()), looping,
..SoundOptions::in_group("effects") }`. The circling sound is `buzz-seamless.flac`
(2 s, no fades, a whole number of cycles of every harmonic); `buzz.flac` has a fade
at each end and would leave a hole at every wrap.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

How the seamless file was made, from the sample's notes:

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
  buzz.flac              eight harmonics of 110 Hz, 2 s, with a 20 ms fade at each end (for the
                         filter sweep and distortion: NOT for looping whole - the fades make a hole
                         of about 40 ms at every wrap)
  buzz-seamless.flac     the same eight harmonics of 110 Hz, exactly 2 s and NO fades, made for
                         looping whole: 2 s is a whole number of cycles of every harmonic (220 of
                         110 Hz), so the sample after the last is the first again and the loop
                         joins exactly (the circling sound of the positional page)
```

**Watch for.** USE MONO FILES for positioned sounds: the panner places one point,
and a stereo file's own left-right image is mixed into it.

**See also.** "Make a sound that loops whole without a hole" in
BLUEPRINTS-Audio-LoadingAndPlayingSounds.md.

### Play sounds at fixed points around the listener

**When you want this.** One-off positioned sounds: footsteps left, right, near and
far ahead.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

**Watch for.** Distance models are `Inverse` (default), `Linear` and
`Exponential` (`SpatialOptions`).

**See also.** "Position sounds around a listener".

### Move a sound around the listener every frame

**When you want this.** A source that moves: a car, a character, something
circling the player.

**The shape.** A copy started with `PlayOptions.position`; a `use_future` loop sets
its new position with `set_sound_position(id, [x, y, z])` every animation frame,
computed from `now()` (once round in 8 s, 3 m away). The engine glides the source
to each new position over a frame, so 60 moves a second do not step.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

**Watch for.**
- Gliding needs the browser's panner position parameters; where they are missing
  the source is placed at once.
- Start the page with `?glide=0` to hear the steps the glide removes.
- `stop_with_fade(id, at, seconds)` ends a looping copy with a fade of the given
  length.

**See also.** "Position sounds around a listener"; "Move sources and sweep
effect parameters every frame without steps" in
BLUEPRINTS-Audio-MixingAndEffects.md.

### Switch between equal-power and head-modelled panning for later copies

**When you want this.** Head-modelled panning (`PanningQuality::HeadModelled`) is
best on headphones; equal-power (the default) is cheaper and suits speakers.

**The shape.** `set_sound_options(name, SoundOptions { .. })` changes the options
of a loaded sound for copies started from then on; the page keeps an undo that
puts the default spatial options back when it is left.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/positional.rs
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
```

**Watch for.** A copy already playing keeps the options it started with.

**See also.** "Position sounds around a listener".

### Position sounds around a listener

**When you want this.** A 3D scene or a top-down game: sounds come from
places, louder near, panned by direction.

**The shape.** `set_listener(Listener::looking_at(position, target, up))` in
metres, right-handed, +X right, +Y up, -Z forward. A sound loaded with
`SoundOptions::spatial: Some(SpatialOptions::default())` and played with
`PlayOptions::position`, moved with `set_sound_position`. Equal-power panning
by default; `PanningQuality::HeadModelled` for headphones (set for later
copies with `set_sound_options`). The inverse distance model gives 1/6 at 6 m
against the 1 m reference.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// Positional sound: the listener at the origin looking along -Z; a looping mono tone placed right, left, in front
/// near and far; the head-modelled mode too.
pub async fn positional(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    engine.set_listener(Listener::looking_at([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0])).map_err(|e| e.to_string())?;
    ensure_tone(engine, "pos-tone", 500.0, SoundOptions { spatial: Some(SpatialOptions::default()), volume: 0.5, ..SoundOptions::default() })?;
    let id = engine.play_with("pos-tone", engine.now(), PlayOptions { position: Some([3.0, 0.0, 0.0]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let measure = async |position: [f64; 3]| -> Result<(f64, f64), String> {
        engine.set_sound_position(id, position).map_err(|e| e.to_string())?;
        web::sleep_ms(150.0).await;
        let run = join(&rec.record(0.3).await);
        Ok((rms(&run.left), rms(&run.right)))
    };
    let right = measure([3.0, 0.0, 0.0]).await?;
    let left = measure([-3.0, 0.0, 0.0]).await?;
    let near = measure([0.0, 0.0, -1.0]).await?;
    let far = measure([0.0, 0.0, -6.0]).await?;
    engine.stop(id, engine.now());
    let mut hrtf_options = SpatialOptions::default();
    hrtf_options.quality = PanningQuality::HeadModelled;
    engine.set_sound_options("pos-tone", SoundOptions { spatial: Some(hrtf_options), volume: 0.5, looping: SoundLoop::Whole, ..SoundOptions::default() }).map_err(|e| e.to_string())?;
    let hrtf = engine.play_with("pos-tone", engine.now(), PlayOptions { position: Some([2.0, 0.0, -1.0]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let run = join(&rec.record(0.3).await);
    let head = (rms(&run.left), rms(&run.right));
    engine.stop(hrtf, engine.now());
    verdict(
        right.1 > right.0 * 3.0 && left.0 > left.1 * 3.0 && (near.0 - near.1).abs() < near.0 * 0.05 && near.0 > far.0 * 3.0 && head.1 > head.0,
        format!(
            "levels left/right: at +X {:.4}/{:.4}, at -X {:.4}/{:.4}, ahead at 1 m {:.4}/{:.4}, ahead at 6 m {:.4}/{:.4} (inverse distance: 1/6 expected beyond the 1 m reference); head-modelled at (2, 0, -1) {:.4}/{:.4}",
            right.0, right.1, left.0, left.1, near.0, near.1, far.0, far.1, head.0, head.1
        ),
    )
}
```

**Watch for.**
- Use mono files for positioned sounds: the panner places one point.
- A moving source should be moved every frame; it glides to its new position
  over `EngineOptions::glide` (see "Move sources and sweep effect parameters
  every frame without steps" in BLUEPRINTS-Audio-MixingAndEffects.md).

**See also.** "Place the listener for positional sound"; "Play sounds at fixed
points around the listener"; "Switch between equal-power and head-modelled
panning for later copies"; "Move a sound around the listener every frame".

## Analysis without a canvas

### Show the waveform, spectrum and loudness without a canvas

**When you want this.** A visualizer or level meter. `engine.analysis(at, source,
waveform_samples, spectrum_bands)` is computed from the decoded samples (after any
hook: what is heard) and looked up by timeline time, so it is exactly in step with
what is heard; no canvas is needed to use it.

**The shape.** Every frame the page asks for 48 waveform samples and 16 bands at
`now()`; the waveform is drawn as a line of block characters, loudness, beat
strength and each band as `meter` elements (the policy forbids inline styles).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// A waveform of -1..1 values as one line of block characters.
fn wave_text(waveform: &[f32]) -> String {
    const LEVELS: [char; 8] = ['\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];
    waveform.iter().map(|v| LEVELS[(((v.clamp(-1.0, 1.0) + 1.0) / 2.0) * 7.0).round() as usize]).collect()
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
    let at = engine.now();
    let analysis = engine.analysis(at, source().name(), 48, 16);
    let beat_now = analysis.as_ref().is_some_and(|a| a.beat);
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
        Panel { title: "Now",
            if let Some(a) = analysis {
                p { class: "font-mono text-lg leading-none text-indigo-700", "{wave_text(&a.waveform)}" }
                p { class: READOUT, id: "analysis-numbers", "loudness {a.loudness:.3}   beat strength {a.beat_strength:.3}   analysis at {a.time:.3}" }
                Bar { value: a.loudness as f64, label: "loudness".to_string() }
                Bar { value: a.beat_strength as f64, label: "beat strength".to_string() }
                for (k, band) in a.spectrum.iter().enumerate() {
                    Bar { value: *band as f64, label: format!("band {k}") }
                }
            } else {
                p { class: READOUT, id: "analysis-numbers", "nothing to analyse" }
            }
        }
```

**Watch for.**
- The window of the waveform, spectrum and loudness is CENTRED on the time asked
  for; a visualizer may look a little ahead.
- Everything heard means gains applied; fades in progress, panning and the
  built-in effects are not included.
- The platform's sound provider gives the same data
  (`AudioProvider::analysis`); the crate's own `Analysis` has two fields more
  (`last_beat_at`, `next_beat_at`).

**See also.** "Analyse what is heard without a canvas".

### Analyse one group instead of everything heard

**When you want this.** A meter for the music alone, or for the effects alone.
`source` is None for everything heard, or the name of a sound, a stream or a group.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// What the analysis reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// Everything heard.
    Everything,
    /// The group "music" (the tracks of this page).
    Music,
    /// The group "effects" (the drum pattern of this page).
    Effects,
}

impl Source {
    /// The name the engine's analysis takes (None: everything heard).
    pub fn name(self) -> Option<&'static str> {
        match self {
            Source::Everything => None,
            Source::Music => Some("music"),
            Source::Effects => Some("effects"),
        }
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
                for choice in [Source::Everything, Source::Music, Source::Effects] {
                    label { class: "flex items-center gap-1 text-sm",
                        input {
                            id: choice.id(),
                            r#type: "radio",
                            name: "analysis-source",
                            checked: source() == choice,
                            onchange: move |_| source.set(choice),
                        }
                        "{choice.label()}"
                    }
                }
            }
```

**See also.** "Analyse what is heard without a canvas".

### Analyse what is heard without a canvas

**When you want this.** A visualizer, a level meter, a beat-reactive picture
- from numbers, drawn however the page draws.

**The shape.** `engine.analysis(at, source, waveform_samples, spectrum_bands)`
with `source` None (everything heard), a sound's, a stream's or a group's
name. It gives `waveform`, `spectrum`, `loudness`, the one-frame `beat` flag,
and `last_beat_at` / `next_beat_at`. The platform's sound provider gives the
same through `AnalysisRequest`. Count beats by their stamps (every beat,
exactly); a page polling the flag once a frame can miss one when a frame is
late.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// Analysis without a canvas: beats on the click track (two a second), levels and spectrum while music plays, the
/// same through the platform's sound provider.
pub async fn analysis(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let clicks = open(engine, "clicks", TrackSource::Seekable("clicks-48k.ogg".to_string()), StreamOptions::default())?;
    wait_playing(&clicks, 5.0).await?;
    // Beats counted by their stamps (last_beat_at: every beat, exactly), and the one-frame flag as a page polling once
    // a frame sees it (a late frame can miss one).
    let mut stamps: Vec<f64> = Vec::new();
    let mut flags = 0;
    let mut was = false;
    let mut loudest = 0.0f32;
    let mut frames = 0;
    let until = web::now_ms() + 4000.0;
    while web::now_ms() < until {
        web::next_frame().await;
        if let Some(a) = engine.analysis(engine.now(), Some("clicks"), 0, 8) {
            if a.beat && !was {
                flags += 1;
            }
            was = a.beat;
            if let Some(b) = a.last_beat_at {
                if stamps.last().is_none_or(|l| (l - b).abs() > 0.05) {
                    stamps.push(b);
                }
            }
            loudest = loudest.max(a.loudness);
            frames += 1;
        }
    }
    clicks.close();
    // The first stamp seen may be of a beat before the poll began.
    let beats = stamps.len();
```

The three sources differ when music plays in the group "music" and drums in
"effects":

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_page.rs
pub async fn analysis_sources(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    for (name, file) in [("selftest-kick", "kick.flac"), ("selftest-snare", "snare.flac")] {
        ensure_effect(engine, name, file, SoundOptions::in_group("effects")).await?;
    }
    let music = open(engine, "music", TrackSource::Seekable("music.ogg".to_string()), StreamOptions { start_at: 15.0, ..StreamOptions::in_group("music") })?;
    wait_playing(&music, 5.0).await?;
    let at = engine.now() + 0.1;
    let mut drums = Vec::new();
    for k in 0..8 {
        drums.extend(engine.play_with("selftest-kick", at + k as f64 * 0.5, PlayOptions::default()));
        drums.extend(engine.play_with("selftest-snare", at + k as f64 * 0.5 + 0.25, PlayOptions::default()));
    }
    web::sleep_ms(300.0).await;
    let sources: [Option<&str>; 3] = [None, Some("music"), Some("effects")];
    let mut loudness = [0.0f64; 3];
    let mut spectra = [[0.0f64; 16]; 3];
    let mut frames = 0;
    let until = web::now_ms() + 2500.0;
    while web::now_ms() < until {
        web::next_frame().await;
        let now = engine.now();
        let readings: Vec<_> = sources.iter().map(|s| engine.analysis(now, *s, 0, 16)).collect();
        if readings.iter().all(Option::is_some) {
            frames += 1;
            for (k, reading) in readings.into_iter().flatten().enumerate() {
                loudness[k] += reading.loudness as f64;
                for (b, band) in reading.spectrum.iter().enumerate().take(16) {
                    spectra[k][b] += *band as f64;
                }
            }
        }
    }
```

**Watch for.**
- The analysis is computed from decoded samples (after the hook) and looked up
  by timeline time, so it is in step with what is heard; fades in progress,
  panning and the built-in effects are not in it (AGENT-README, Analysis).

**See also.** "Show the waveform, spectrum and loudness without a canvas";
"Analyse one group instead of everything heard".
