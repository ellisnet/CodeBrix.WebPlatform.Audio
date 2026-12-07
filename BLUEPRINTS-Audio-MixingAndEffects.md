# CodeBrix.WebPlatform.Audio Blueprints: Mixing and effects

These recipes cover what happens to sound between the copy or stream and the
listener: named groups such as "music" and "effects", their volumes and mutes
and the master's, fades and changes that land at exact timeline times, the
equal-power cross-fade, left-right pan, and the browser's own effect nodes -
filter, echo, reverb from an impulse response made in the page, compressor and
distortion - chained on a copy, a group or everything heard, with their
parameters ramped at exact times or glided every frame without stepping.

Each feature recipe from the sample's Mixing and Effects pages sits beside the
rule recipe whose in-page check measures it on what is heard: levels that
multiply, a timed change found on its sample, the echo's repeats, the
compressor's make-up gain, and how concentrated the changes of a swept value
are. Groups and the master are shared, lasting state, so the recipes also show
the undo a page keeps for every setting it changes.

Reach for this file when you build volume controls, change music without a dip
in loudness, put effects on sounds or groups, or hear zipper noise when a
value changes every frame.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Put sounds and streams in named groups](#put-sounds-and-streams-in-named-groups)
- [Set a group's volume from a slider without zipper noise](#set-a-groups-volume-from-a-slider-without-zipper-noise)
- [Fade a group out and back in at a timeline time](#fade-a-group-out-and-back-in-at-a-timeline-time)
- [Mute a group, and set the master volume](#mute-a-group-and-set-the-master-volume)
- [Mix with groups, a master, mutes, timed changes and fades](#mix-with-groups-a-master-mutes-timed-changes-and-fades)
- [Cross-fade between two tracks with equal power](#cross-fade-between-two-tracks-with-equal-power)
- [Cross-fade two streams with equal power](#cross-fade-two-streams-with-equal-power)
- [Pan one copy of a sound left or right](#pan-one-copy-of-a-sound-left-or-right)
- [Pan a stream and ramp the pan](#pan-a-stream-and-ramp-the-pan)
- [Sweep a filter on a sound at exact times](#sweep-a-filter-on-a-sound-at-exact-times)
- [Put the browser's filter on a sound or a group and ramp it](#put-the-browsers-filter-on-a-sound-or-a-group-and-ramp-it)
- [Put an effect chain on a whole group, and take it off when the page is left](#put-an-effect-chain-on-a-whole-group-and-take-it-off-when-the-page-is-left)
- [Put an echo, a compressor or a distortion on a pattern of sounds](#put-an-echo-a-compressor-or-a-distortion-on-a-pattern-of-sounds)
- [Make a reverb from an impulse response computed in the page](#make-a-reverb-from-an-impulse-response-computed-in-the-page)
- [Add an echo or a reverb from an impulse response made in the page](#add-an-echo-or-a-reverb-from-an-impulse-response-made-in-the-page)
- [Use the compressor and the distortion, and know their quirks](#use-the-compressor-and-the-distortion-and-know-their-quirks)
- [Change a distortion's amount on the copies still to be heard](#change-a-distortions-amount-on-the-copies-still-to-be-heard)
- [Sweep an effect parameter every frame without stepping](#sweep-an-effect-parameter-every-frame-without-stepping)
- [Move sources and sweep effect parameters every frame without steps](#move-sources-and-sweep-effect-parameters-every-frame-without-steps)

## Related blueprints

- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - the undo a page keeps for shared settings, and finding out why something is silent
- [BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md) - placing sounds in space, and measuring what is heard
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - the copies these settings apply to
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - the streams that are cross-faded and grouped here
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the recorder and measurements the checks in this file use
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - effects on one stream, a loaded sound as a reverb's impulse response, and other topics not shown yet

---

## Groups and the master

### Put sounds and streams in named groups

**When you want this.** Separate volume, mute, fades, effect chains and analysis
for kinds of sound - music, effects, voices. A group exists as soon as something
names it.

**The shape.** `SoundOptions::in_group(name)` when a sound is loaded (every copy
plays in it) and `StreamOptions::in_group(name)` when a stream is opened; struct
update syntax changes the rest of the options. Two tracks play in "music", one of
them silent (volume 0) for a later cross-fade.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
                button {
                    id: "mixing-play",
                    class: BUTTON,
                    onclick: move |_| {
                        if let Some((a, b)) = tracks.peek().as_ref() {
                            a.close();
                            b.close();
                        }
                        let a = start.open_track("music-a", TrackSource::Seekable("music.ogg".to_string()), StreamOptions::in_group("music"));
                        let b = start.open_track("music-b", TrackSource::Seekable("ambient.ogg".to_string()), StreamOptions { volume: 0.0, ..StreamOptions::in_group("music") });
                        match (a, b) {
                            (Ok(a), Ok(b)) => {
                                b.set_looping(codebrix_audio::track::TrackLoop::WholeTrack);
                                tracks.set(Some((a, b)));
                                which.set(0);
                            }
                            _ => note.set("Error: the tracks could not be opened".to_string()),
                        }
                    },
                    "Play music.ogg (and ambient.ogg silently)"
                }
```

**Watch for.** `PlayOptions.group` puts one copy in another group than its sound's.

**See also.** "Mix with groups, a master, mutes, timed changes and fades".

### Set a group's volume from a slider without zipper noise

**When you want this.** Volume controls for music and effects. Every change happens
at an exact timeline time and is scheduled on the audio clock; a short ramp
instead of a jump avoids clicks as the slider moves.

**The shape.** A small slider component calls back with its value;
`set_group_volume(name, ParamChange::Ramp { to, duration }, at)` from `now()`.
`engine.group(name)` reads a group's volume and mute back for the slider's
position. The undo is kept first (see "Keep an undo for every shared setting a
page changes" in BLUEPRINTS-Audio-GettingStarted.md).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
/// A slider from 0 to 1 that calls `change` with its value.
#[component]
fn Slider(label: String, value: f64, min: f64, change: EventHandler<f64>) -> Element {
    rsx! {
        label { class: "flex items-center gap-2 font-mono text-xs",
            span { class: "w-28", "{label}" }
            input { r#type: "range", min: "{min}", max: "1", step: "0.01", value: "{value}", oninput: move |e| change.call(e.value().parse().unwrap_or(0.0)) }
            span { "{value:.2}" }
        }
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
            Slider {
                label: "music group".to_string(),
                value: music.volume as f64,
                min: 0.0,
                change: move |v: f64| {
                    keep_group(&e4, "music");
                    let engine = e4.engine();
                    let _ = engine.set_group_volume("music", ParamChange::Ramp { to: v as f32, duration: 0.05 }, engine.now());
                }
            }
            Slider {
                label: "effects group".to_string(),
                value: effects.volume as f64,
                min: 0.0,
                change: move |v: f64| {
                    keep_group(&e5, "effects");
                    let engine = e5.engine();
                    let _ = engine.set_group_volume("effects", ParamChange::Ramp { to: v as f32, duration: 0.05 }, engine.now());
                }
            }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
    let music = engine.group("music");
    let effects = engine.group("effects");
```

**Watch for.** A change during a fade goes on from the value the fade has reached.

**See also.** "Mix with groups, a master, mutes, timed changes and fades".

### Fade a group out and back in at a timeline time

**When you want this.** Music fading out for a cut-scene, a menu, the end of a
level.

**The shape.** `fade_group(name, Fade::linear(start_time, duration, from, to))`;
the fade-out starts from the group's current volume, the fade-in from 0.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e2, "music");
                        let engine = e2.engine();
                        let _ = engine.fade_group("music", Fade::linear(engine.now() + 0.05, 2.0, engine.group("music").volume, 0.0));
                    },
                    "Fade the music group out (2 s)"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e3, "music");
                        let engine = e3.engine();
                        let _ = engine.fade_group("music", Fade::linear(engine.now() + 0.05, 2.0, 0.0, 1.0));
                    },
                    "Fade it in"
                }
```

**Watch for.** Changes asked for before audio starts, or while paused, happen as
soon as they can and are placed again whenever the timeline moves or changes rate.

**See also.** "Mix with groups, a master, mutes, timed changes and fades".

### Mute a group, and set the master volume

**When you want this.** A mute toggle per kind of sound and an overall volume.
`set_group_muted(name, muted, at)` ramps over a few milliseconds so it does not
click; `set_master_volume(ParamChange, at)` changes everything heard.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
            Row {
                button {
                    id: "mixing-mute",
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_group(&e6, "music");
                        let engine = e6.engine();
                        let _ = engine.set_group_muted("music", !engine.group("music").muted, engine.now());
                    },
                    if music.muted { "Unmute music" } else { "Mute music" }
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_master(&e7);
                        let _ = e7.engine().set_master_volume(ParamChange::Ramp { to: 0.3, duration: 0.5 }, e7.engine().now());
                    },
                    "Master to 0.3"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        keep_master(&e8);
                        let _ = e8.engine().set_master_volume(ParamChange::Ramp { to: 1.0, duration: 0.5 }, e8.engine().now());
                    },
                    "Master to 1"
                }
            }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
            p { class: READOUT, id: "mixing-levels", "music: volume {music.volume:.2} muted {music.muted}   effects: volume {effects.volume:.2} muted {effects.muted}" }
            p { class: READOUT, "the group volumes, the mute and the master volume are put back as they were when this page is left" }
```

**Watch for.** `set_master_muted` mutes everything; `mix_overview()` shows master
and groups together (see "Show what is playing and the mix on every page" in
BLUEPRINTS-Audio-GettingStarted.md).

**See also.** "Mix with groups, a master, mutes, timed changes and fades".

### Mix with groups, a master, mutes, timed changes and fades

**When you want this.** Music, effects and voice need separate volumes and
mutes, plus fades and changes that land at exact moments.

**The shape.** A stream or sound names its group (`StreamOptions::in_group`,
`PlayOptions::group`, `SoundOptions::group`). `set_group_volume(name,
ParamChange, at)`, `set_group_muted(name, bool, at)`, `set_master_volume`,
`fade_group(name, Fade::linear(start, duration, from, to))`. Gains multiply:
group 0.5 and master 0.5 give 0.25. A change "at" a timeline time happens at
the sample the timeline maps it to; the check finds the first period wholly at
the new level within a quarter period of that sample.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// Groups, the master, mute and fades, measured on what is heard: a steady tone streamed in the group "music".
pub async fn mixing(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::in_group("music"))?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let level = |run: &super::capture::Run| rms(&run.left);
    let full = level(&join(&rec.record(0.4).await));
    let mut lines = vec![format!("tone level {full:.4}")];
    let mut problems = Vec::new();
    let step = |what: &str, got: f64, want: f64, lines: &mut Vec<String>, problems: &mut Vec<String>| {
        lines.push(format!("{what}: {:.3} of full (expected {want:.3})", got / full));
        if (got / full - want).abs() > 0.02 {
            problems.push(what.to_string());
        }
    };
    engine.set_group_volume("music", ParamChange::Set(0.5), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("group 0.5", level(&join(&rec.record(0.4).await)), 0.5, &mut lines, &mut problems);
    engine.set_group_muted("music", true, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("group muted", level(&join(&rec.record(0.4).await)), 0.0, &mut lines, &mut problems);
    engine.set_group_muted("music", false, engine.now()).map_err(|e| e.to_string())?;
    engine.set_master_volume(ParamChange::Set(0.5), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    step("unmuted, master 0.5", level(&join(&rec.record(0.4).await)), 0.25, &mut lines, &mut problems);
    engine.set_master_volume(ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    engine.set_group_volume("music", ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // A change at an exact time: the level halves at the sample the timeline maps the time to (within a period).
    let at = engine.now() + 0.4;
    engine.set_group_volume("music", ParamChange::Set(0.5), at).map_err(|e| e.to_string())?;
    let expected = rec.sample_of(at).ok_or("no mapping")?;
    let run = join(&rec.record(1.0).await);
    let period = (ctx.rate / 500.0).round() as i64;
    let mut changed_at = None;
    let mut s = expected - 20 * period;
    while s < expected + 20 * period {
        let peak = run.span(s, s + period).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let before = run.span(expected - 40 * period, expected - 30 * period).iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak < before * 0.75 {
            changed_at = Some(s);
            break;
        }
        s += period / 8;
    }
    // The first period-long window wholly at the lower level begins where the change is (to within the few
    // samples near a zero crossing that are low either way).
    match changed_at {
        Some(c) => lines.push(format!("a volume change at an exact time: the first period wholly at the new level begins {} samples from the change's sample (a period is {period})", c - expected)),
        None => problems.push("the timed change was not seen".to_string()),
    }
    if changed_at.is_some_and(|c| (c - expected).abs() > period / 4) {
        problems.push("timed change late or early".to_string());
    }
    engine.set_group_volume("music", ParamChange::Set(1.0), engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    // A fade of the group over one second: half way, about half the level; at the end, silence.
    let start = engine.now() + 0.3;
    engine.fade_group("music", Fade::linear(start, 1.0, 1.0, 0.0)).map_err(|e| e.to_string())?;
    let first = rec.sample_of(start).ok_or("no mapping")?;
    let run = join(&rec.record(1.6).await);
    let rate = ctx.rate as i64;
    let middle = rms(run.span(first + rate / 2 - 2400, first + rate / 2 + 2400)) / full;
    let end = rms(run.span(first + rate + 2400, first + rate + 7200)) / full;
    lines.push(format!("a linear group fade 1 -> 0 over 1 s: {middle:.3} of full half way, {end:.4} after it"));
    if (middle - 0.5).abs() > 0.05 || end > 0.01 {
        problems.push("fade".to_string());
    }
```

**Watch for.**
- Groups are shared, lasting state: a group left muted or faded by one part of
  the application silences what another part plays in it. Put settings back
  (the check resets the group and the master at its end).
- Mutes and stops ramp over a few milliseconds so they do not click.

**See also.** "Put sounds and streams in named groups"; "Set a group's volume
from a slider without zipper noise"; "Fade a group out and back in at a timeline
time"; "Mute a group, and set the master volume".

## Cross-fades and pan

### Cross-fade between two tracks with equal power

**When you want this.** Changing music without a dip in loudness: one track fades
out while the other fades in along the equal-power curve.

**The shape.** Both tracks play; the silent one was opened at volume 0.
`mixing::cross_fade(start, duration, out_volume, in_volume)` gives the two fades
(the out-fade from `out_volume` to 0, the in-fade from 0 to `in_volume`), and each
stream's `fade(..)` takes one. A signal remembers which track is heard.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // Cross-fade over 3 s from the one heard to the other.
                        if let Some((a, b)) = tracks.peek().as_ref() {
                            let (out, into) = cross_fade(e1.now() + 0.05, 3.0, 1.0, 1.0);
                            let (from, to) = if which() == 0 { (a, b) } else { (b, a) };
                            let _ = from.fade(out);
                            let _ = to.fade(into);
                            which.set(1 - which());
                        }
                    },
                    "Cross-fade to the other track (3 s)"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
use codebrix_audio::browser::{AudioEngine, OggStream, PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::effects::ParamChange;
use codebrix_audio::mixing::{cross_fade, Fade};
```

**Watch for.** For a stream that begins when ready, a fade from "now" runs before
it is heard; use `fade_in_at_start(seconds)` for its first sound.

**See also.** "Cross-fade two streams with equal power".

### Cross-fade two streams with equal power

**When you want this.** One track hands over to another without a dip in
loudness.

**The shape.** `mixing::cross_fade(start, duration, from, to)` gives the two
fades of an equal-power cross-fade; hand one to each stream's `fade()`. The
second stream is opened at volume 0 and both play before the fade. Half way,
each is at 0.707 of full.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// A cross-fade between two streamed tracks (500 Hz and 441 Hz tones), equal power: each tone's level at the start,
/// the middle and the end.
pub async fn cross_fade(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let a = open(engine, "tone-a", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
    let b = open(engine, "tone-b", TrackSource::Seekable("tone441-44k.ogg".to_string()), StreamOptions { volume: 0.0, ..StreamOptions::default() })?;
    wait_playing(&a, 5.0).await?;
    wait_playing(&b, 5.0).await?;
    web::sleep_ms(300.0).await;
    let start = engine.now() + 0.4;
    let (out, into) = cross_fades(start, 2.0, 1.0, 1.0);
    a.fade(out).map_err(|e| e.to_string())?;
    b.fade(into).map_err(|e| e.to_string())?;
    let first = rec.sample_of(start).ok_or("no mapping")?;
    let run = join(&rec.record(3.0).await);
    let rate = ctx.rate as i64;
    let window = |at: i64| run.span(at - 4800, at + 4800);
    let levels = |at: i64| (tone_level(window(at), 500.0, ctx.rate), tone_level(window(at), 441.0, ctx.rate));
    let (a0, b0) = levels(first - 6000);
    let (a1, b1) = levels(first + rate);
    let (a2, b2) = levels(first + 2 * rate + 6000);
    a.close();
    b.close();
    let full = a0.max(1e-9);
    verdict(
        b0 / full < 0.05 && (a1 / full - 0.707).abs() < 0.07 && (b1 / full - 0.707).abs() < 0.1 && a2 / full < 0.05 && (b2 / full - 1.0).abs() < 0.1,
        format!("levels of the 500 Hz / 441 Hz tones (of the first's full level): before {:.3}/{:.3}, half way {:.3}/{:.3} (equal power: 0.707 each), after {:.3}/{:.3}", a0 / full, b0 / full, a1 / full, b1 / full, a2 / full, b2 / full),
    )
}
```

**Watch for.**
- A stream that begins when ready faded in with `fade()` may fade before it is
  heard; for a fade from a stream's first sound use `fade_in_at_start`.

**See also.** "Cross-fade between two tracks with equal power".

### Pan one copy of a sound left or right

**When you want this.** Simple stereo placement without 3D positions.

**The shape.** `play_with(name, at, PlayOptions { pan: Some(-1.0..=1.0), .. })`;
each copy has its own pan. Four ticks a quarter second apart per button.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
        Panel { title: "Pan",
            Row {
                for (label, pan) in [("left", -1.0f32), ("centre", 0.0), ("right", 1.0)] {
                    button {
                        class: BUTTON_QUIET,
                        onclick: {
                            let page = e9.clone();
                            move |_| {
                                let at = page.engine().now() + 0.05;
                                for k in 0..4 {
                                    let _ = page.play_with("tick", at + k as f64 * 0.25, PlayOptions { pan: Some(pan), ..PlayOptions::default() });
                                }
                            }
                        },
                        "Four ticks, {label}"
                    }
                }
            }
```

**Watch for.** `set_sound_pan(id, ..)` moves a copy already playing;
`SoundOptions.pan` sets every copy of a sound.

**See also.** "Pan a stream and ramp the pan".

### Pan a stream and ramp the pan

**When you want this.** Left-right placement without 3D positioning.

**The shape.** `StreamOptions::pan` (-1 left .. +1 right) at opening;
`set_pan(ParamChange::Ramp { to, duration }, at)` to move it. At -1 the right
channel is under 1% of the left, and the reverse after the ramp.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// Left-right pan of a stream, set and ramped.
pub async fn pan(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let stream = open(engine, "tone", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions { pan: -1.0, ..StreamOptions::default() })?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let left = join(&rec.record(0.4).await);
    let (l1, r1) = (rms(&left.left), rms(&left.right));
    stream.set_pan(ParamChange::Ramp { to: 1.0, duration: 0.5 }, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(800.0).await;
    let right = join(&rec.record(0.4).await);
    let (l2, r2) = (rms(&right.left), rms(&right.right));
    stream.close();
    verdict(r1 < l1 * 0.01 && l2 < r2 * 0.01, format!("pan -1: left {l1:.4}, right {r1:.5}; after a ramp to +1: left {l2:.5}, right {r2:.4}"))
}
```

**See also.** "Pan one copy of a sound left or right".

## Filters

### Sweep a filter on a sound at exact times

**When you want this.** A filter that opens and closes over time (a "whoosh", a
muffled-to-clear transition). Effects are the browser's built-in nodes, chained in
order on a sound, a stream, a group or the master; their parameters change at
exact timeline times.

**The shape.** A looping copy is started with a low-pass filter
(`Filter::new(FilterType::LowPass, 200.0)` with a resonance `q`) in
`PlayOptions.effects`; two `set_sound_effect_param` calls on effect 0 ramp
`EffectParam::Frequency` up over 4 s from half a second on, then down. The buzz is
loaded with a loop section that skips its fades.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        let engine = sweep_sound.engine();
                        if let Some(id) = sweeping() {
                            engine.stop_with_fade(id, engine.now(), 0.1);
                            sweeping.set(None);
                            return;
                        }
                        let filter = Effect::Filter(Filter { q: 8.0, ..Filter::new(FilterType::LowPass, 200.0) });
                        match sweep_sound.play_with("buzz-loop", engine.now(), PlayOptions { effects: Some(vec![filter]), volume: Some(0.7), ..PlayOptions::default() }) {
                            Ok(id) => {
                                // Up to 5 kHz over 4 s from half a second on, then back down.
                                let at = engine.now() + 0.5;
                                let _ = engine.set_sound_effect_param(id, 0, EffectParam::Frequency, ParamChange::Ramp { to: 5000.0, duration: 4.0 }, at);
                                let _ = engine.set_sound_effect_param(id, 0, EffectParam::Frequency, ParamChange::Ramp { to: 200.0, duration: 4.0 }, at + 4.0);
                                sweeping.set(Some(id));
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if sweeping().is_some() { "Stop the filter sweep" } else { "Filter sweep on a buzz (8 s)" }
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
    let load = page.engine().clone();
    use_future(move || {
        let engine = load.clone();
        async move {
            for (name, file, looping) in [("buzz-loop", "buzz.flac", SoundLoop::Section { start: 0.1, end: 1.9 }), ("kick", "kick.flac", SoundLoop::Off), ("snare", "snare.flac", SoundLoop::Off), ("chime", "chime.flac", SoundLoop::Off)] {
                if let Err(error) = ensure_effect(&engine, name, file, SoundOptions { looping, ..SoundOptions::in_group("effects") }).await {
                    note.set(format!("Error: {error}"));
                }
            }
        }
    });
```

**Watch for.** `SoundLoop::Section { start, end }` loops part of a loaded sound;
`SoundLoop::Whole` the whole of it.

**See also.** "Put the browser's filter on a sound or a group and ramp it".

### Put the browser's filter on a sound or a group and ramp it

**When you want this.** A muffled sound, a filter sweep, a group of sounds
through one effect chain.

**The shape.** `PlayOptions::effects: Some(vec![Effect::Filter(Filter::new(
FilterType::LowPass, 300.0))])` on one copy; parameters by index in the chain
with `set_sound_effect_param(id, index, EffectParam::Frequency,
ParamChange::Ramp { to, duration }, at)`; a chain on a group with
`set_group_effects(name, &[...])`, cleared with an empty slice. The check
measures the 880 Hz harmonic of a 110 Hz buzz against its fundamental.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    ensure_effect(engine, "buzz", "buzz.flac", SoundOptions::default()).await?;
    // A low-pass filter, then a ramp of its frequency at an exact time: the 880 Hz harmonic against the 110 Hz one.
    let harmonic = |run: &super::capture::Run| {
        let s = &run.left[run.left.len() / 4..run.left.len() * 3 / 4];
        tone_level(s, 880.0, rate) / tone_level(s, 110.0, rate).max(1e-9)
    };
    let dry = engine.play("buzz", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let dry_ratio = harmonic(&join(&rec.record(0.6).await));
    engine.stop(dry, engine.now());
    web::sleep_ms(1200.0).await;
    let filtered = engine.play_with("buzz", engine.now(), PlayOptions { effects: Some(vec![Effect::Filter(Filter::new(FilterType::LowPass, 300.0))]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let low_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.set_sound_effect_param(filtered, 0, EffectParam::Frequency, ParamChange::Ramp { to: 8000.0, duration: 0.2 }, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let opened_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.stop(filtered, engine.now());
    lines.push(format!("low-pass 300 Hz on a 110 Hz buzz: 880 Hz harmonic at {:.3} of the fundamental (dry {:.3}); after a ramp of the cut-off to 8 kHz {:.3}", low_ratio, dry_ratio, opened_ratio));
    // A second-order low-pass at 300 Hz passes about (300/880)^2 = 0.12 of the 880 Hz harmonic.
    if !(low_ratio < dry_ratio * 0.2 && opened_ratio > dry_ratio * 0.7) {
        problems.push("filter".to_string());
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // A chain on a group.
    engine.set_group_effects("fx", &[Effect::Filter(Filter::new(FilterType::LowPass, 300.0))]).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let grouped = engine.play_with("buzz", engine.now(), PlayOptions { group: Some("fx".to_string()), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(100.0).await;
    let group_ratio = harmonic(&join(&rec.record(0.5).await));
    engine.stop(grouped, engine.now());
    engine.set_group_effects("fx", &[]).map_err(|e| e.to_string())?;
    lines.push(format!("the same low-pass on the group \"fx\": 880 Hz harmonic at {group_ratio:.3} of the fundamental"));
    if group_ratio > dry_ratio * 0.2 {
        problems.push("group effects".to_string());
    }
```

**See also.** "Sweep a filter on a sound at exact times"; "Put an effect chain
on a whole group, and take it off when the page is left".

### Put an effect chain on a whole group, and take it off when the page is left

**When you want this.** Every sound of a kind through the same processing (a radio
filter on all voices, an echo on all effects).

**The shape.** `set_group_effects(group, &chain)` with an ordered list;
`set_group_effects(group, &[])` takes it off. The page keeps the undo, because
other pages' sounds play in that group.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
            Row {
                button {
                    class: BUTTON,
                    onclick: move |_| {
                        let on = !grouped();
                        if !on {
                            group.undo_now("effects group chain");
                            let _ = group.engine().set_group_effects("effects", &[]);
                            grouped.set(false);
                            return;
                        }
                        let chain = vec![Effect::Filter(Filter::new(FilterType::HighPass, 1500.0)), Effect::Echo(Echo::default())];
                        match group.engine().set_group_effects("effects", &chain) {
                            Ok(()) => {
                                // Taken off again when the page is left: the other pages' effects are in this group.
                                group.on_leave("effects group chain", |engine| {
                                    let _ = engine.set_group_effects("effects", &[]);
                                });
                                grouped.set(true);
                            }
                            Err(error) => note.set(format!("Error: {error}")),
                        }
                    },
                    if grouped() { "Take the chain off the effects group" } else { "Put a high-pass and an echo on the whole effects group" }
                }
            }
```

**Watch for.** `set_master_effects` is the same for everything heard; group and
master parameters change with `set_*_effect_param` or glide with
`glide_group_effect_param` / `glide_master_effect_param`.

**See also.** "Put the browser's filter on a sound or a group and ramp it".

## Echo, reverb, compressor and distortion

### Put an echo, a compressor or a distortion on a pattern of sounds

**When you want this.** Effects on short sounds. Each copy carries its own chain in
`PlayOptions.effects`; a copy with an echo or a reverb is kept until its tail has
rung out; a copy's volume is applied after its effects.

**The shape.** One helper schedules two bars of kick and snare with a given chain
and returns the copies' ids; each button passes one effect.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
/// The paces of the distortion sweep: label and period (seconds for one round 0 -> 1 -> 0).
const SWEEPS: [(&str, f64); 3] = [("Fast", 1.0), ("Medium", 4.0), ("Slow", 12.0)];

/// The beat the sweep plays under: a kick every half second and a snare between (120 beats a minute).
const BEAT: f64 = 0.5;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
/// Two bars of drums (kick on the beat, snare between) through `effects`, from shortly after now; the copies started.
fn pattern(page: &PageAudio, effects: Vec<Effect>) -> Vec<SoundId> {
    let at = page.engine().now() + 0.05;
    let mut ids = Vec::new();
    for k in 0..4 {
        ids.extend(page.play_with("kick", at + k as f64 * BEAT, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
        ids.extend(page.play_with("snare", at + k as f64 * BEAT + BEAT / 2.0, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
    }
    ids
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
                button { class: BUTTON_QUIET, onclick: move |_| { pattern(&echo, vec![Effect::Echo(Echo { delay: 0.375, feedback: 0.45, wet: 0.6, ..Echo::default() })]); }, "Drums with an echo" }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
                button { class: BUTTON_QUIET, onclick: move |_| { pattern(&squeeze, vec![Effect::Compressor(Compressor { threshold_db: -40.0, ratio: 20.0, ..Compressor::default() })]); }, "Drums squeezed by a compressor" }
```

**Watch for.**
- In Chrome each repeat of an echo after the first comes one render quantum (128
  samples) later than its delay.
- The browser's compressor adds its own make-up gain.

**See also.** "Add an echo or a reverb from an impulse response made in the
page"; "Use the compressor and the distortion, and know their quirks".

### Make a reverb from an impulse response computed in the page

**When you want this.** A room or hall sound without shipping an impulse-response
file. A reverb takes an impulse response as samples (made by the application if it
likes) or a loaded sound.

**The shape.** `hall(rate)` makes two seconds of decaying noise, a little different
per side, as `ImpulseResponse::Samples`; `Reverb::new(..)` with wet and dry levels
goes into the copy's effects.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
/// A reverberation's impulse response made in the page: two seconds of decaying noise, a little different per side.
pub fn hall(rate: u32) -> ImpulseResponse {
    let mut seed = 0x1234_5678u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let length = rate as usize * 2;
    let channels = (0..2).map(|_| (0..length).map(|i| noise() * (-(i as f32) / rate as f32 * 3.0).exp()).collect()).collect();
    ImpulseResponse::Samples { sample_rate: rate, channels }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let at = reverb.engine().now() + 0.05;
                        let effects = vec![Effect::Reverb(Reverb { wet: 0.8, dry: 0.6, ..Reverb::new(hall(reverb.engine().sample_rate() as u32)) })];
                        let _ = reverb.play_with("chime", at, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() });
                        let _ = reverb.play_with("snare", at + 1.5, PlayOptions { effects: Some(effects), ..PlayOptions::default() });
                    },
                    "Chime and snare in a hall"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
use codebrix_audio::browser::{PlayOptions, SoundId, SoundOptions};
use codebrix_audio::effects::{Compressor, Distortion, Echo, Effect, EffectParam, Filter, FilterType, ImpulseResponse, ParamChange, Reverb};
use codebrix_audio::playback::SoundLoop;
```

**See also.** "Add an echo or a reverb from an impulse response made in the
page".

### Add an echo or a reverb from an impulse response made in the page

**When you want this.** Space and repeats on a sound, with no impulse-response
file to ship.

**The shape.** `Effect::Echo(Echo { delay, feedback, wet, dry, .. })`;
`Effect::Reverb(Reverb::new(ImpulseResponse::Samples { sample_rate, channels }))`
with any samples the application makes (here a second of decaying noise from a
tiny generator). The copy is kept until the tail has rung out.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // An echo on a click: repeats 0.25 s apart, each at the feedback's level.
    ensure_impulse(engine)?;
    web::sleep_ms(1200.0).await;
    let echo = Echo { delay: 0.25, feedback: 0.5, wet: 1.0, dry: 1.0, ..Echo::default() };
    let t = engine.now() + 0.3;
    engine.play_with(IMPULSE, t, PlayOptions { effects: Some(vec![Effect::Echo(echo)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let first = rec.sample_of(t).ok_or("no mapping")?;
    let run = join(&rec.record(1.5).await);
    let heard = onsets(&run.left, run.first, 0.05, 2000);
    let peaks: Vec<f32> = heard.iter().map(|s| run.span(*s, *s + 4).iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
    let delays: Vec<i64> = heard.iter().map(|s| s - first).collect();
    lines.push(format!("echo 0.25 s, feedback 0.5: clicks at {delays:?} samples from the start (0.25 s = {} samples), levels {peaks:.3?}", (0.25 * rate).round()));
    // The first repeat is exactly the delay; each repeat after it goes once more round the feedback loop, which in
    // Chrome adds one render quantum (128 samples) per round.
    let step = (0.25 * rate).round() as i64;
    if heard.len() < 3 || delays[1] != step || (delays[2] - 2 * step).abs() > 128 || (peaks[2] / peaks[1] - 0.5).abs() > 0.05 {
        problems.push("echo".to_string());
    }
    // A reverb from a generated impulse response (a second of decaying noise): a click gets a tail.
    let rate_u = rate as u32;
    let mut seed = 12345u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    };
    let response: Vec<Vec<f32>> = (0..2).map(|_| (0..rate_u).map(|i| noise() * (-(i as f32) / rate as f32 * 6.0).exp()).collect()).collect();
    let reverb = Reverb { wet: 1.0, dry: 0.0, ..Reverb::new(ImpulseResponse::Samples { sample_rate: rate_u, channels: response }) };
    let t = engine.now() + 0.3;
    engine.play_with(IMPULSE, t, PlayOptions { effects: Some(vec![Effect::Reverb(reverb)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let first = rec.sample_of(t).ok_or("no mapping")?;
    let run = join(&rec.record(1.4).await);
    let tail = rms(run.span(first + (0.1 * rate) as i64, first + (0.5 * rate) as i64));
    let before = rms(run.span(first - (0.2 * rate) as i64, first - 100));
    lines.push(format!("reverb from a generated 1 s response: tail level {tail:.5} 0.1-0.5 s after a click (before it {before:.5})"));
    if tail < 0.001 || before > 0.0001 {
        problems.push("reverb".to_string());
    }
```

**Watch for.**
- In Chrome each repeat after the first comes one render quantum (128 samples)
  later than its delay: the check allows exactly that.

**See also.** "Put an echo, a compressor or a distortion on a pattern of
sounds"; "Make a reverb from an impulse response computed in the page".

### Use the compressor and the distortion, and know their quirks

**When you want this.** Tame loud sounds, or add grit that can be switched
off.

**The shape.** `Effect::Compressor(Compressor { threshold_db, ratio, .. })`
narrows the gap between loud and quiet; the browser adds its own make-up gain,
so absolute levels may rise. `Effect::Distortion(Distortion { amount, wet, dry,
.. })`; its amount is no browser parameter: `set_sound_distortion(id, index,
amount)` sets it at once.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
    // A compressor on a loud tone, and a distortion on a steady one.
    ensure_tone(engine, "fx-tone", 500.0, SoundOptions { volume: 1.0, ..SoundOptions::default() })?;
    let plain = engine.play("fx-tone", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let plain_run = join(&rec.record(0.3).await);
    engine.stop(plain, engine.now());
    let plain_level = rms(&plain_run.left);
    let plain_residual = sine_residual(&plain_run.left, 500.0, rate).0;
    web::sleep_ms(200.0).await;
    // The compressor narrows the difference between a loud and a quiet tone (the browser's compressor adds its
    // own make-up gain, so the levels themselves may rise).
    // (A copy's volume is applied after its effects, so the two levels are two sounds.)
    ensure_tone_at(engine, "fx-tone-quiet", 500.0, 0.05, SoundOptions::default())?;
    let quiet = engine.play("fx-tone-quiet", engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let quiet_level = rms(&join(&rec.record(0.3).await).left);
    engine.stop(quiet, engine.now());
    web::sleep_ms(200.0).await;
    let compressor = Compressor { threshold_db: -40.0, ratio: 12.0, ..Compressor::default() };
    let mut squeezed_levels = Vec::new();
    for name in ["fx-tone", "fx-tone-quiet"] {
        let squeezed = engine.play_with(name, engine.now(), PlayOptions { effects: Some(vec![Effect::Compressor(compressor)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
        web::sleep_ms(500.0).await;
        squeezed_levels.push(rms(&join(&rec.record(0.3).await).left));
        engine.stop(squeezed, engine.now());
        web::sleep_ms(300.0).await;
    }
    let squeezed_level = squeezed_levels[0] / squeezed_levels[1].max(1e-9);
    let plain_ratio = plain_level / quiet_level.max(1e-9);
    let distortion = Distortion { amount: 1.0, wet: 1.0, dry: 0.0, ..Distortion::default() };
    let broken = engine.play_with("fx-tone", engine.now(), PlayOptions { effects: Some(vec![Effect::Distortion(distortion)]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let broken_residual = sine_residual(&join(&rec.record(0.3).await).left, 500.0, rate).0;
    engine.set_sound_distortion(broken, 0, 0.0).map_err(|e| e.to_string())?;
    web::sleep_ms(150.0).await;
    let mended_residual = sine_residual(&join(&rec.record(0.3).await).left, 500.0, rate).0;
    engine.stop(broken, engine.now());
    lines.push(format!("compressor (-40 dB, 12:1): a tone ten times louder than another comes out {squeezed_level:.2} times louder (without it {plain_ratio:.2}); distortion amount 1: largest sine residual {broken_residual:.4} against {plain_residual:.5} clean, {mended_residual:.4} after setting the amount to 0"));
    if squeezed_level > plain_ratio * 0.5 || broken_residual < plain_residual * 20.0 {
        problems.push("compressor or distortion".to_string());
    }
```

**Watch for.**
- A copy's volume is applied after its effects (post-fader): to compare a loud
  and a quiet input through a compressor, make two sounds of different levels,
  not two volumes.

**See also.** "Put an echo, a compressor or a distortion on a pattern of
sounds"; "Change a distortion's amount on the copies still to be heard".

### Change a distortion's amount on the copies still to be heard

**When you want this.** A drive control the user moves while sounds already
scheduled are waiting to play.

**The shape.** The ids of the copies started through a distortion are kept (pruned
with `is_playing`); the slider changes effect 0's `EffectParam::Amount` on each,
either glided (`glide_sound_effect_param`, a cross-fade between the old and the
new curve over a frame) or at once (`set_sound_effect_param` with
`ParamChange::Set`).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        let ids = pattern(&distort, vec![Effect::Distortion(Distortion { amount: amount(), ..Distortion::default() })]);
                        let engine = distort.engine();
                        let mut held = by_hand.borrow_mut();
                        held.retain(|id| engine.is_playing(*id));
                        held.extend(ids);
                    },
                    "Drums through a distortion"
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
            label { class: "flex items-center gap-2 font-mono text-xs",
                span { "distortion amount (by hand)" }
                input {
                    id: "distortion-slider",
                    r#type: "range", min: "0", max: "1", step: "0.05", value: "{amount}",
                    disabled: current_sweep.is_some(),
                    oninput: move |e| {
                        // Also changes the drums of the last presses that are still to be heard (at once).
                        let value: f32 = e.value().parse().unwrap_or(0.5);
                        amount.set(value);
                        let engine = drive.engine();
                        let glide = *glided.peek();
                        for id in by_slider.borrow().iter() {
                            let _ = if glide { engine.glide_sound_effect_param(*id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(*id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                        }
                    }
                }
                span { "{amount:.2}" }
                if current_sweep.is_some() {
                    span { class: "text-slate-500", "(off while the sweep runs)" }
                }
            }
```

**Watch for.** A distortion's amount is no browser parameter: it is set at once, or
glided as a cross-fade between the old and the new curve.

**See also.** "Use the compressor and the distortion, and know their quirks".

## Changing a value every frame

### Sweep an effect parameter every frame without stepping

**When you want this.** A value changed every frame - a sweep, a value following
the game - which stepped changes would zipper.

**The shape.** A `use_future` loop, while a pace is chosen: advances a phase from
`now()`, schedules the beat half a second ahead (as the metronome does), and
glides the amount of every copy still to be heard to the sweep's value; radio
buttons choose the pace and glided versus at once.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
/// The distortion amount of the sweep at `phase` (rounds since it started): a smooth rise from 0 to 1 and back, like
/// a sine (0.5 - 0.5 cos).
pub fn sweep_amount(phase: f64) -> f32 {
    (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()) as f32
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
    // The sweep: every frame, while a pace is chosen, the beat is scheduled half a second ahead (as the metronome of
    // "Exact times" is), and the distortion amount of every copy of it still to be heard GLIDES to where the sweep
    // has reached (the engine cross-fades between the old and the new curve over a frame, so the 60 changes a second
    // do not step).
    let (sweeper, copies) = (page.clone(), beat_copies.clone());
    use_future(move || {
        let page = sweeper.clone();
        let copies = copies.clone();
        async move {
            let engine = page.engine().clone();
            let mut next: Option<f64> = None;
            let mut phase = 0.0f64;
            let mut last: Option<f64> = None;
            loop {
                web::next_frame().await;
                let Some(period) = sweep() else {
                    next = None;
                    phase = 0.0;
                    last = None;
                    continue;
                };
                let now = engine.now();
                phase += last.map_or(0.0, |l| (now - l).max(0.0)) / period;
                last = Some(now);
                let value = sweep_amount(phase);
                let mut held = copies.borrow_mut();
                held.retain(|id| engine.is_playing(*id));
                let mut at = next.unwrap_or(now + 0.1);
                while at < now + 0.5 {
                    let effects = vec![Effect::Distortion(Distortion { amount: value, ..Distortion::default() })];
                    held.extend(page.play_with("kick", at, PlayOptions { effects: Some(effects.clone()), ..PlayOptions::default() }));
                    held.extend(page.play_with("snare", at + BEAT / 2.0, PlayOptions { effects: Some(effects), ..PlayOptions::default() }));
                    at += BEAT;
                }
                next = Some(at);
                let glide = *glided.peek();
                for id in held.iter() {
                    let _ = if glide { engine.glide_sound_effect_param(*id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(*id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                }
                swept.set(value);
            }
        }
    });
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs
            Row {
                for (id, label, on) in [("amount-glided", "glide the amount (a cross-fade over a frame)", true), ("amount-at-once", "set it at once (steps 60 times a second)", false)] {
                    label { class: "flex items-center gap-1 text-sm",
                        input { id: id, r#type: "radio", name: "amount-change", checked: glided() == on, onchange: move |_| glided.set(on) }
                        "{label}"
                    }
                }
            }
```

**Watch for.** The glide is a straight line over `EngineOptions::glide` (one frame
by default). Measured in Chrome, the glided form changes evenly between rare larger
jumps; the at-once form steps every frame (the page's own read-out).

**See also.** "Move sources and sweep effect parameters every frame without
steps".

### Move sources and sweep effect parameters every frame without steps

**When you want this.** A sound circles the listener, or an effect is swept,
by a value set every frame; stepped once a frame it zippers.

**The shape.** `set_sound_position` (and `OggStream::set_position`) glide to
the new position over `EngineOptions::glide` (one frame) where the browser has
the panner's position parameters. For effect parameters use
`glide_sound_effect_param(id, index, param, value)` (and the group, master and
stream forms) rather than `set_sound_effect_param(.., ParamChange::Set(..),
now)`. The check measures how concentrated the changes of a periodic sound are
per period: near 1-2 is smooth, about the number of periods in a frame (8 at
500 Hz) or more is stepping.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_fixes.rs
/// The second-difference residual of a sine of 500 Hz (largest over the blocks): zero for a clean sine whatever its
/// level; a step in its level makes a spike.
fn residual(blocks: &[Block], rate: f64) -> f64 {
    blocks.iter().map(|b| sine_residual(&b.left, 500.0, rate).0).fold(0.0, f64::max)
}

/// How CONCENTRATED the changes of a periodic sound are: for each period (`period` samples, inside each recorded
/// block) the energy of its difference from the period before, and the largest of those against their mean. A sound whose level or shape
/// changes in steps once a frame has all of a frame's change in one period and none in the others (about the number
/// of periods in a frame, 8 at 500 Hz and 60 frames a second, or more); one that changes smoothly spreads it (near 1;
/// a change spread over one frame of every two: near 2). Also the share of periods that did not change at all.
fn concentration(blocks: &[Block], period: usize) -> (f64, f64) {
    // Inside each recorded block only: what the recorder guarantees is a block's own samples (between blocks its
    // times can be off - a join there would look like a step).
    let mut energies = Vec::new();
    for raw in blocks.iter().map(|b| &b.left) {
        // Low-passed (a moving average of 8 samples: nothing above about 6 kHz), so that what a distortion makes near
        // the top of the band - a waveshaper's own ripple, which changes with its curve - does not count; a step in
        // the sound's shape does.
        let samples: Vec<f32> = raw.windows(8).map(|w| w.iter().sum::<f32>() / 8.0).collect();
        let periods = samples.len() / period;
        for p in 1..periods {
            let e: f64 = (0..period).map(|m| ((samples[p * period + m] - samples[(p - 1) * period + m]) as f64).powi(2)).sum();
            energies.push(e);
        }
    }
    if energies.is_empty() {
        return (0.0, 0.0);
    }
    let mean = energies.iter().sum::<f64>() / energies.len() as f64;
    let largest = energies.iter().cloned().fold(0.0, f64::max);
    let unchanged = energies.iter().filter(|e| **e < mean * 0.01).count() as f64 / energies.len() as f64;
    (if mean > 0.0 { largest / mean } else { 0.0 }, unchanged)
}

/// Moves a positioned copy round the listener every frame (once in 8 s, 3 m away) while `going` holds.
fn spawn_mover(engine: AudioEngine, id: SoundId, going: Rc<Cell<bool>>) {
    codebrix_audio::browser::spawn_local(async move {
        while going.get() {
            web::next_frame().await;
            let a = (engine.now() / 8.0 * std::f64::consts::TAU) % std::f64::consts::TAU;
            let _ = engine.set_sound_position(id, [3.0 * a.sin(), 0.0, -3.0 * a.cos()]);
        }
    });
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_fixes.rs
pub async fn smooth_changes(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let period = (rate / 500.0).round() as usize;
    let glide_off = web::query_value("glide").is_some_and(|v| v.parse::<f64>().ok() == Some(0.0));
    tone(engine, "smooth-tone", 0.5, SoundOptions::default())?;
    tone(engine, "smooth-tone-positioned", 0.5, SoundOptions { spatial: Some(SpatialOptions::default()), ..SoundOptions::default() })?;
    let id = engine.play_with("smooth-tone-positioned", engine.now(), PlayOptions { position: Some([3.0 * 0.5f64.sqrt(), 0.0, -3.0 * 0.5f64.sqrt()]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let still = residual(&rec.record(1.0).await, rate);
    let going = Rc::new(Cell::new(true));
    spawn_mover(engine.clone(), id, going.clone());
    web::sleep_ms(200.0).await;
    let moving_blocks = rec.record(2.0).await;
    let moving = residual(&moving_blocks, rate);
    let (moving_peak, moving_unchanged) = concentration(&moving_blocks, period);
    going.set(false);
    engine.stop(id, engine.now());
    web::sleep_ms(300.0).await;
    // The distortion swept once a second, glided and at once.
    let mut sweeps = Vec::new();
    for glided in [true, false] {
        let id = engine.play_with("smooth-tone", engine.now(), PlayOptions { effects: Some(vec![Effect::Distortion(Distortion { amount: 0.0, ..Distortion::default() })]), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
        let going = Rc::new(Cell::new(true));
        {
            let (engine, going) = (engine.clone(), going.clone());
            codebrix_audio::browser::spawn_local(async move {
                let began = engine.now();
                while going.get() {
                    web::next_frame().await;
                    let value = sweep_amount(engine.now() - began);
                    let _ = if glided { engine.glide_sound_effect_param(id, 0, EffectParam::Amount, value) } else { engine.set_sound_effect_param(id, 0, EffectParam::Amount, ParamChange::Set(value), engine.now()) };
                }
            });
        }
        web::sleep_ms(200.0).await;
        let blocks = rec.record(2.0).await;
        going.set(false);
        engine.stop(id, engine.now());
        web::sleep_ms(300.0).await;
        sweeps.push(concentration(&blocks, period));
    }
    let ((glided, glided_unchanged), (at_once, at_once_unchanged)) = (sweeps[0], sweeps[1]);
    // A level stepped once a frame leaves a second-difference residual of about 1e-3 on this tone (measured with
    // ?glide=0: 0.00101-0.00109); a glided one none to speak of.
    let position_ok = glide_off || moving < 2e-4;
    // (With ?glide=0 the glided form is the at-once form too: not judged then.)
    let distortion_ok = glide_off || at_once > glided * 2.0;
```

**Watch for.**
- `?glide=0` makes positions and glided parameters change at once; the check
  then reports but does not judge, as a comparison run.
- A glided distortion amount is a cross-fade between two curves, not a browser
  parameter: when the glided sweep is not measurably smoother than the at-once
  form, the check says so and asks for the two to be compared by ear on the
  Effects page.

**See also.** "Move a sound around the listener every frame" in
BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md; "Sweep an effect parameter every
frame without stepping".
