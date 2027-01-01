# CodeBrix.WebPlatform.Audio Blueprints: Not yet covered by a sample

This file lists the topics that the AudioDemo application does not demonstrate
yet, so a reader looking for one of them knows the gap is known rather than
hidden in another file. It holds no recipes. Where the repository's
AGENT-README documents a topic, the item names its section; where the
blueprints of another CodeBrix.WebPlatform repository cover it, the item names
that repository.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Related blueprints

- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - the closest material on loaded sounds and their copies
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - what the sample does show of streams, their reads and their loops
- [BLUEPRINTS-Audio-MixingAndEffects.md](BLUEPRINTS-Audio-MixingAndEffects.md) - the effects and mixing the sample does show, on copies and groups
- [BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md) - the positional sound the sample does show, with a fixed listener
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the in-page self-test and the .NET tests the sample has

---

## Not yet covered by a sample

**Loaded sounds and streams**

- Changing one copy that is already playing - its volume (`set_sound_volume`)
  or a fade (`fade_sound`) - rather than its group's (the AGENT-README section
  THE FRONTEND SIDE documents it, under "Loaded sounds").
- Playing part of a sound: a copy that starts at an offset into it, plays for a
  set time or fades in (`PlayOptions` `offset`, `play_for`, `fade_in`) (the
  AGENT-README section THE FRONTEND SIDE documents it, under "Loaded sounds").
- A copy with a speed of its own, changed while it plays (`PlayOptions.speed`,
  `set_sound_speed`) (the AGENT-README section THE FRONTEND SIDE documents it,
  under THE SPEED OF ONE COPY); the self-test's "sound speed" check uses it.
- Fading a stream in from its first sound, whenever that sound turns out to be
  heard (`fade_in_at_start`) (the AGENT-README section THE FRONTEND SIDE
  documents it, under FADING A STREAM IN FROM ITS FIRST SOUND).
- Effects on one stream (`StreamOptions.effects`) and their parameters set or
  glided on that stream (`set_effect_param`, `glide_effect_param`) (the
  AGENT-README section THE FRONTEND SIDE documents it, under "Effects").
- Opening a seekable stream with the file's size already known
  (`StreamFile::Seekable { size: Some(..) }`) (the AGENT-README section THE
  FRONTEND SIDE documents it, under "Streams").
- A loaded sound used as a reverb's impulse response, rather than samples made
  in the page (the AGENT-README section THE FRONTEND SIDE documents it, under
  "Effects").
- A positioned stream (`OggStream::set_position`) and the distance models
  (`DistanceModel`) (the AGENT-README section THE FRONTEND SIDE documents it,
  under "Positional"). A listener that follows a moving 3D camera is in the
  CodeBrix.WebPlatform repository's blueprints, from its SoundAndPicture
  sample.
- Choosing what happens to a sound whose start time has already passed when it
  is scheduled (`EngineOptions::late_starts`), and tuning the engine's other
  options - the latency hint, the schedule lead, the de-click time, the longest
  wait for a stream, the analysis limits (the AGENT-README section THE FRONTEND
  SIDE documents them, under "Options").
- Using the crate's browser-free modules - decoding, seek planning, the
  timeline arithmetic, mixing - in a native test or tool, outside the browser
  (the AGENT-README section THE FRONTEND SIDE documents them).

**Sound in larger applications**

- Sound driven from a WebGPU canvas's own frame loop, with the picture
  following the shared timeline: the CodeBrix.WebPlatform repository's
  blueprints cover it, from its SoundAndPicture sample.
- Sound effects and music in a game: the CodeBrix.WebPlatform.GameEngine
  repository's blueprints cover them.
- The audio engine behind a code-split point, downloaded only by the pages that
  play sound: no sample does this; the CodeBrix.WebPlatform repository's
  blueprints on code splitting show it with `Pattern` recipes.

**Testing sound**

- Comparing a recording with a stored reference recording; the self-test's
  checks measure properties of what was played (timings, steps, levels,
  frequencies) instead.
- Recording the engine's output with an AudioWorklet node rather than the
  script processor node the self-test uses.
- A driver program that opens the self-test in a headless browser and answers
  its console requests (the first click, hiding the page); these blueprints
  show the requests and reading the result from the page title.
- Tests over HTTP of the backend's file actions: range answers, entity tags
  and the 404 problem body.
- Browser tests of the audio pages written with the PlayTest add-in.

**Browsers and formats**

- Sound in Firefox, Safari, and Chrome on Android or on other systems: the
  self-test's measurements are made in Google Chrome on Linux (the
  AGENT-README section BROWSERS documents what is verified).
- Microphone input, MIDI and Ogg/Opus files: the package does not offer them
  (the AGENT-README section WHAT THIS PACKAGE DOES NOT DO documents it).

Framework-level subjects that AudioDemo does not show - theme tokens and an
application's own fonts (applications may supply their own), the build's size
report and its shrinking options - are subjects of the CodeBrix.WebPlatform
repository's blueprints.
