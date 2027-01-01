================================================================================
AGENT-README: CodeBrix.WebPlatform.Audio
A Guide for AI Coding Agents - CONSUMING the
CodeBrix.WebPlatform.Audio.ApacheLicenseForever NuGet package
================================================================================

OVERVIEW
========
CodeBrix.WebPlatform.Audio is the audio member of the CodeBrix.WebPlatform
family, for .NET 10 or later. It brings the Rust crate codebrix-audio - sound
for pre-recorded files (MP3, WAV, FLAC, Ogg/Vorbis) in the browser, in step
with the application's graphics - to the Rust frontend of a
CodeBrix.WebPlatform application, as a CRATE BUNDLE that the application's
build program registers, so that the frontend still builds offline, with
nothing to download.

What the package carries:
  - codebrix-audio, the first-party crate of the repository, in vendored form;
  - the third-party crates it builds on: the Ogg/Vorbis decoder lewton and
    the Ogg container crate ogg (with what they use), and the browser binding
    crates wasm-bindgen, js-sys, web-sys and wasm-bindgen-futures. Every one
    the platform also carries is the PLATFORM'S OWN COPY, at its version and
    with its content - web-sys is the platform's patched copy, with its
    additive declarations released and a notice of the change at the top of
    each changed file (the platform's AGENT-README, WEB-SYS: THE RELEASED
    DECLARATIONS) - so that a frontend keeps one copy of each, shared
    with the platform; the others (lewton, ogg) are exactly as crates.io
    published them;
  - all of that as ONE archive, audio-crates.zip, with the generated
    third-party notices of those crates, THIRD-PARTY-NOTICES-AudioCrates.txt;
  - a .NET assembly with one public class, AudioCrates: the one call a build
    program makes to register the crates, the paths of the archive and the
    notices, and the package's identity.

The crate depends on the platform's browser-free crate
(codebrix-webplatform-types, its shared `timeline` module) by name: in every
frontend the platform's frontend build resolves that name to the frontend's
own copy of the platform's crate, so the crate and the platform share one
timeline registry.

The crate has two parts (see THE FRONTEND SIDE): browser-free modules
(decoding, seeking, resampling, scheduling, the timeline arithmetic, analysis,
mixing state, the stream request protocol) and the Web Audio engine, module
`browser`, which plays the sound in the page and
registers itself as the platform's clock and sound providers. The browser
part has been proven in Google Chrome on Linux by the repository's sample
application, which records the engine's output and measures it (see
BROWSERS below); other browsers are not verified yet.

The library is new code of the CodeBrix project; it is not derived from any
other project.


THE RULES OF THE PACKAGE
========================
  - EXACT CORE PIN. The package depends on
    CodeBrix.WebPlatform.Core.ApacheLicenseForever at EXACTLY the platform
    version its crates were chosen against, and on nothing else. Use it with
    the CodeBrix.WebPlatform packages of that same version (the build
    program's FrontendBuilder in particular); NuGet reports a version
    conflict at restore otherwise.
  - THE PLATFORM'S STRICT RULE IS MET. Every crate the package carries that
    the platform also carries is at the platform's version with the same
    content; the others are crates the platform does not carry at all. So
    registering the bundle never stops a build on its own.
  - NO OTHER FAMILY MEMBER. The package and its crate name no other package
    or crate of the CodeBrix.WebPlatform family; an application may take it
    alone or beside any other member.
  - NO JAVASCRIPT. The crate reaches the browser through web-sys only.
  - THE CRATE NEVER FETCHES. The application hands it bytes (whole files,
    stream pieces, ranged parts) that it downloaded itself, for example with
    the platform's generated client.


INSTALLATION
============
PackageId:  CodeBrix.WebPlatform.Audio.ApacheLicenseForever

    dotnet add package CodeBrix.WebPlatform.Audio.ApacheLicenseForever

Add it to the application's BUILD PROGRAM - the program that references
CodeBrix.WebPlatform.FrontendBuilder and materializes the frontend. That is
where the crates are needed: the package copies its audio-crates/ folder (the
archive and the notices) into the build program's output folder, and the
registration call opens the archive from there. The backend and the frontend
do not reference the package.

IMPORTANT: the NuGet package id is
CodeBrix.WebPlatform.Audio.ApacheLicenseForever (NOT
"CodeBrix.WebPlatform.Audio" - that suffix exists only to make the package
license obvious forever). The assembly name and primary namespace are
CodeBrix.WebPlatform.Audio.

NuGet dependencies: CodeBrix.WebPlatform.Core.ApacheLicenseForever, exact
version (see THE RULES OF THE PACKAGE). The build program already references
CodeBrix.WebPlatform.FrontendBuilder, which brings Core; take the
FrontendBuilder package of the same version as the Core this package pins.

License: Apache License 2.0 (SPDX: Apache-2.0) for the code of the repository,
codebrix-audio included. The third-party crates keep their own permissive
licences; they are listed with their licence texts in
THIRD-PARTY-NOTICES-AudioCrates.txt (see NOTICES FOR A BUILT SITE).

Requirements: those of a CodeBrix.WebPlatform application (the .NET SDK, Rust
with its WebAssembly target). Nothing more is installed for sound.


KEY NAMESPACES / USINGS
=======================
    using CodeBrix.WebPlatform.Audio;     // AudioCrates

There are no sub-namespaces. The build program also uses the platform's
namespaces (CodeBrix.WebPlatform.FrontendBuilder and its sub-namespaces).


THE BUILD PROGRAM SIDE
======================
    1. Reference CodeBrix.WebPlatform.Audio.ApacheLicenseForever from the
       build program.
    2. Call AudioCrates.Register() in the build program BEFORE
       MaterializeAsync (and before any build or serve that materializes).
       Nothing registers itself: a package that is only referenced adds no
       crate.
    3. Materialize as usual. MaterializeResult.CrateBundles has one
       CrateBundleOutcome for the bundle "audio": AddedCrates lists the
       crates it added (codebrix-audio, lewton, ogg), SharedCrates the ones
       the platform already carries, identical, so one copy is kept (the
       binding crates among them).

    using CodeBrix.WebPlatform.Audio;
    using CodeBrix.WebPlatform.FrontendBuilder;

    AudioCrates.Register();
    var frontend = new PlatformFrontend(options);
    var result = await frontend.MaterializeAsync(cancellationToken);

With other bundles (another family member's) register each of them too, in
any order, before materializing; crates two bundles both carry are written
once.

In the default crate mode (CrateMode.PlatformCratesOnly) the crates are
unpacked into the frontend's vendor folder beside the platform's, and the
frontend builds offline.

IN CrateMode.ApplicationAddsCrates codebrix-audio works as in the default
mode: the package's crates are unpacked into the vendor folder and used as
they are, and the crates the application adds from crates.io sit beside them
(the platform works out what the frontend adds, fetches exactly those into
the same folder, and cargo builds offline). An added crate that depends on a
crate this package or the platform provides, at a version the provided one
satisfies, uses the provided copy; one that asks for another version of such
a crate (lewton, ogg, web-sys, ...) is refused, with an explanation naming the
crates and both versions - when the frontend build would compile that second
version (for the browser, or a build script's or proc macro's on the build
machine); one that only other platforms reach is vendored beside ours and
never compiled into the frontend. A dependency on a git repository or on a
registry other than crates.io is refused (every build runs offline from the
one vendor folder). The build program needs no extra step after a crate
is added to the frontend's Cargo.toml; plain cargo and editor tooling report
that crate as "no matching package" until the build program has run once
(materialize, build or serve). The platform's AGENT-README (THE PLATFORM'S
CRATES, CrateMode.ApplicationAddsCrates) has the whole account.


THE FRONTEND SIDE
=================
The frontend names codebrix-audio in its own Cargo.toml:

    [dependencies]
    codebrix-audio = "..."

(the version the package carries: the codebrix-audio folder in
audio-crates.zip names it, and MaterializeResult.CrateBundles lists it). The
frontend does not name lewton, ogg or the platform's types crate for sound;
the platform's frontend build has already written the patch that resolves
codebrix-webplatform-types to the frontend's own copy into its
.cargo/config.toml.

The crate's browser-free modules (plain Rust, no browser needed):
  - format      which decoder a file goes to, from its first bytes (Ogg/Vorbis
                to the crate's own decoder, everything else to the browser);
  - vorbis      Ogg/Vorbis push decoding: bytes in as they arrive, samples out
                with exact positions, a slice at a time;
  - ogg_pages   finding and checking Ogg pages in bytes that start anywhere;
  - seek        the seek planner over ranged reads, a state machine that asks
                for byte ranges the application fetches;
  - resample    a continuous resampler whose state carries across pieces;
  - schedule    the scheduling ledger: exact start positions, buffering ahead,
                underruns;
  - looping     whole-track loops and loop sections for streamed tracks;
  - timeline    the one continuous timeline as arithmetic (frame time before
                audio starts, the hand-over to the audio clock, pause, seek,
                rate, time as heard, timeline time to audio-clock time and
                back);
  - analysis    waveform, spectrum, loudness and beats;
  - raw         the developer's own samples and the processing hook;
  - pipeline    one streamed track's path through the parts above;
  - mixing      groups, volumes, mute, master, the copy limit, fades, pan;
  - pcm         PcmPiece, the one sample type (planar f32).
  - track       one streamed track end to end: the REQUEST PROTOCOL with the
                application (OggTrack, RawTrack, TrackRequest, TrackOptions,
                TrackLoop, TrackStart, SequentialReads);
  - effects     the browser's built-in effects as data (Filter, Echo, Reverb,
                Compressor, Distortion), EffectParam, ParamChange;
  - declick     cutting sound without a click: the fades every cut and every
                return gets (cut_piece, FadeWindow) and the output gate around
                the browser's hard stop (OutputGate), without moving the
                timeline;
  - spatial     positional sound as numbers (Listener, SpatialOptions,
                PanningQuality, DistanceModel);
  - playback    the timing of a loaded sound's copy (SoundLoop, CopyTiming -
                where it is at a time, the position it reports -,
                LateStartPolicy);
  - speed       the speed of one playing copy (MIN_SPEED, MAX_SPEED,
                checked_speed): pitch follows speed;
  - error       AudioError, every failure in plain words.
Their reference is the crate's own doc comments (`cargo doc` in a
materialized frontend).

THE ENGINE (module codebrix_audio::browser). Plain functions and
types, called from the application's event handlers and frame loop, whatever
its user-interface framework. Every time is a TIMELINE time in seconds. A
frontend that uses it names nothing more than `codebrix-audio`; to use the
engine's browser objects itself (see "The application's own browser nodes")
it names web-sys at the platform's version with the features it calls (the
platform's web-sys has its additive declarations released, so naming the
feature is all it takes; never --cfg=web_sys_unstable_apis).

    use codebrix_audio::browser::{AudioEngine, EngineOptions};

    // Once, at start-up (no user action is needed to MAKE it). Registers the
    // engine as the platform's clock and sound providers
    // (codebrix_webplatform::timeline) and attaches listeners that start the
    // audio at the first click, tap or key on the page. ONE engine per page.
    let engine = AudioEngine::new(EngineOptions::default())?;
    // Every animation frame, from the application's own loop:
    engine.tick(frame_timestamp_ms);
    // ... or, with no frame loop of its own, let the engine run one (keep the handle):
    let frames = engine.run_frame_loop();

  DRIVING THE ENGINE FROM THE APPLICATION'S OWN FRAME LOOP. Making the engine
  starts no loop: it is driven once per animation frame, from ONE loop - the
  application's own (a canvas host's frame, a game loop) or, for an
  application that has none, the engine's (run_frame_loop(), running until
  its handle is dropped). tick(timestamp_ms) is exactly what the engine's own
  loop does each frame: update(timestamp_ms), skipped (false) when the engine
  is busy - a call from inside one of its own callbacks, such as a stream's
  processing hook, where update() would panic - or closed; true when it ran.
  The timestamp is the animation frame's (requestAnimationFrame's argument, on
  the performance-time scale; performance.now() serves as well). Call it once
  per frame, early in the frame - before the picture asks for the frame's time
  (time_at_frame(), or the platform's clock provider) - for as long as the
  page plays sound, and never beside run_frame_loop() (two loops would update
  the engine twice a frame). The clock and sound providers the engine
  registers read it live, so a driven engine serves the platform's timeline
  exactly as one with its own loop does. While the browser draws no frames (a
  hidden page) nothing ticks the engine; it does what the hidden page needs by
  itself (with WhenHidden::KeepPlaying it feeds its streams from a timer of
  its own).

  Starting the audio. Browsers let a page make sound only after a user
  action. Until then status() is NotStarted, the timeline runs on frame time
  and nothing sounds; the first click, tap or key anywhere on the page (or
  engine.start() called inside the application's own button handler) starts
  it, the AudioStarted event follows, and the audio clock takes over the
  timeline from the same value (no jump). What is asked for before that:
  one-off sounds whose time has passed by then are dropped (SoundDropped
  event); loops, and streams that begin when ready (the default), begin when
  audio starts; a stream PLACED AT A TIMELINE TIME (start: TrackStart::At)
  keeps its place - when audio starts it joins in position (moved there
  through its request loop, when the timeline, on frame time until then, has
  passed its start) or waits for its time, so music placed at 0 stays in step
  with a picture that ran before the click. A page opened with the browser's
  autoplay policy relaxed starts at once.

  Timeline: now() (as heard: the reported output delay taken off),
  time_at_frame(ms) (the time for an animation-frame timestamp - what a
  picture should use), status() (NotStarted, Running, Paused, Interrupted,
  WaitingForStream, Closed), timeline_state() (the platform's own
  TimelineState type: codebrix_audio::timeline::TimelineState is the same
  type, re-exported), pause(), resume(), seek(s),
  set_rate(r) (sound follows: pitch shifts; 0 stands still like a pause; the
  change is timed a few milliseconds ahead on the audio clock, and the
  timeline and every playing sound change speed at that same sample),
  seek_count() (the timeline's moves, at least 1), output_delay() (the delay
  taken off), reported_output_delay() (what the browser reports for the
  device now), set_output_delay(OutputDelay::Reported | Fixed(s) | Zero) (for
  a device whose reported figure is wrong; taken over a little at a time),
  set_application_offset(s), application_offset(), application_offset_in_use(),
  take_events(). THE APPLICATION OFFSET is a calibration of "what is heard
  now": pictures are told a time s LATER than the sound being heard (now(),
  time_at_frame(), the clock provider - and so the analysis looked up at that
  time), so what they draw happens s EARLIER against the sound. If your picture
  is LATE against the sound by 80 ms, set +0.080. It moves no sound (nothing
  is restarted, re-placed or dropped) and is taken over gradually
  (EngineOptions::offset_glide, 0.2 s of offset per second: the time reported
  runs a little faster or slower, never jumping or running backwards), so it
  is NOT a move: seek_count() does not change and a graphics clock following
  the timeline sees time going by, not a seek; while the timeline is stopped
  the change waits for it to run (offset_glide 0: taken over at once, a jump,
  counted as a move). The time runs smoothly frame to frame: the browser's audio
  clock reaches the page in uneven steps (the audio device's callback), so
  the engine reads it through a fit against performance time that never
  runs backwards and corrects itself slowly. A paused or interrupted timeline
  STANDS STILL: a new output delay the browser reports is taken over a
  little at a time, and only while the timeline runs. pause(), resume() and
  set_rate() with what the timeline already has change nothing.

  Seeking the timeline (seek(s), or ClockProvider::seek): a seek to within a
  millisecond of the time the timeline reads changes nothing at all (a clock
  that takes control and hands over the timeline's own time stops nothing).
  A real seek: loaded sounds already SOUNDING stop; sounds and plays still
  waiting for a timeline time at or after the new position are kept and
  placed again (heard when the timeline reaches their time); those the jump
  passed over are dropped; every Ogg/Vorbis stream moves with the timeline
  by its placement on it and rejoins in position when its bytes arrive (its
  new position is heard from the first moment that can still be scheduled,
  the 20 ms schedule lead after the seek, where its old position fades out -
  the two cross over the de-click time and never sound together; bytes that
  arrive later join further into the new position, still in place) - a
  stream that has ended or failed too, whenever the new position is inside
  it again (a scrub past the end and back plays it again); a position before
  its beginning waits for it, one past its end ends it (nothing downloaded
  once its length is known) - and raw streams END (open a new one) - unless
  opened with StreamOptions::follow_timeline_seek false:
  such a stream carries on where it is, uncut, nothing downloaded again;
  scheduled volume and effect changes are placed again at their timeline
  times; seek_count() grows by one.

  Options (EngineOptions, every field with a default): start_on_first_action,
  when_hidden (PauseWithPicture | KeepPlaying), on_interruption
  (StopTimeline | CarryOnWithFrameTime), output_delay (Reported | Fixed |
  Zero), application_offset, offset_glide, decode_budget_ms (main-thread time
  per update for decoding), load_slice_ms, schedule_lead, late_starts, declick
  (the de-click fades, 5 ms), glide (how long a glided position or effect
  parameter takes to reach its new value: one frame, 1/60 s), longest_wait
  (how long one stream may hold the timeline in one stretch: 10 s), sample_rate
  (None: the device's own - recommended), latency, register_providers,
  analyzer, sound_analysis_limit, cleanup_margin.

  CUTS WITHOUT A CLICK. Sound cut off at a sample that is not 0 pops. Every
  way the engine cuts sound that is sounding fades it out over `declick`
  (5 ms) first, from the first moment that can be scheduled, and every way
  sound comes back after a cut fades in: stop and stop_with_fade, the release
  of a loaded sound while it plays, the copy limit stopping the oldest copy, a
  timeline seek (the old position fades out, the new one fades in), a stream
  stopped or closed, stop_all(), pause and resume, the hidden page and its
  return, a stream the timeline waits for, a rate of 0 and back, an
  interruption (the sound comes back faded in), the engine dropped (the
  context is closed after the fade). The browser's suspension (pause, hidden
  page, waiting, rate 0) is a hard stop, so the output fades first and the
  suspension follows the fade. THE TIMELINE IS NOT MOVED BY A FADE: it stops
  where the audio clock stops and goes on from exactly there, so pause and
  resume keep their alignment (no drift however many times); the pause lands
  the fade's length (and the moment the browser takes to suspend, plus the
  20 ms schedule lead) after it is asked for, and the sound faded out is the
  sound that was due then. status() says Paused (or WaitingForStream) as
  soon as the hold is asked for, while the timeline still runs through the
  fade and stands still from the suspension on (about 25-35 ms later in
  Chrome): to read the time the pause landed at, wait for timeline_state()
  to be Stopped. Not de-clicked: a stream that runs dry (an underrun) stops
  where its samples end (it comes back faded in). Measured in Chrome, on a
  steady tone recorded from the output: every cut and return listed above
  (the hidden page in its default mode included) adds nothing to the tone's
  own largest sample-to-sample step (a seek too: its old position fades out
  and its new one fades in over the same moments), against up to fifteen
  times it for a hard cut.

  WHAT PLAYS, AND STOPPING IT ALL. playing() lists every sound and stream the
  engine holds (PlayingSound: id - PlayingId::Sound(SoundId) |
  Stream(StreamId) -, name, kind - PlayingKind::Sound | Stream | RawStream -,
  group, state - PlayingState::Asked | Scheduled | Sounding |
  Stream(TrackState) -, started_at, heard_gain - its volume times its group's
  and the master's, 0 while muted -, holds_timeline), also what the
  application lost the handle of; stop_playing(id, at) stops one by its id;
  stop_all() stops everything sounding and asked for - every copy (also those
  started through the sound provider), every play not yet started, every
  stream and raw stream (downloads cancelled, request loops end) - faded,
  releases any hold a stream had on the timeline, and leaves the engine as it
  is otherwise (sounds stay loaded, the timeline keeps running, groups,
  volumes, mutes and effects untouched); it returns how many it stopped.
  mix_overview() gives the master's and every group's volume and mute (a group
  left muted or faded out by one part of an application silences what another
  part plays in it: lasting, shared state). OggStream::id() / RawStream::id()
  give a stream's StreamId. A stream does NOT stop when the application drops
  its handle (background music is commonly started and left; the request loop
  holds a handle of its own anyway): stop or close it, or find it in
  playing(). A stream that holds the timeline (UnderrunPolicy::WaitForTrack)
  gives up waiting for good after longest_wait in one stretch
  (EngineEvent::StreamStoppedWaiting), so a stream nobody serves any more
  never stops everything for ever.

  The page hidden (another tab in front): by default the sound pauses with
  the picture (the browser draws no frames) and both go on when the page is
  shown again (PageHidden / PageVisible events). With KeepPlaying the sound
  and the timeline go on; the engine then feeds its streams from a timer of
  its own, because no animation frames come.

  Interruptions: when the browser stops the audio by itself after it had
  started (a device lost, the system taking the sound away), status() is
  Interrupted, AudioInterrupted is reported and the timeline stops (or, with
  CarryOnWithFrameTime, goes on silent on frame time); the engine asks the
  browser to run the audio again every resume_retry_interval and at the next
  user action, and reports AudioResumed. A pause, a hidden page or a waiting
  stream suspends the audio too, but that is the engine's own doing and no
  interruption.

  Loaded sounds: load_sound(name, &bytes, SoundOptions).await decodes a file
  once (Ogg/Vorbis ALWAYS by the crate's decoder, in thin slices so the page
  keeps drawing; FLAC, WAV, MP3 by the browser) and registers it;
  add_samples(name, SampleBlock, SoundOptions) registers a block of the
  application's own samples; play(name, at), play_with(name, at,
  PlayOptions { volume, pan, position, group, looping, offset, play_for,
  fade_in, effects, speed, spatial }), stop(id, at), stop_with_fade(id, at, s),
  set_sound_volume / fade_sound / set_sound_pan / set_sound_position /
  set_sound_effect_param / glide_sound_effect_param / set_sound_distortion,
  set_sound_speed(id, ParamChange, at), sound_speed(id),
  is_playing(id),
  set_sound_options(name, ..) (for copies started from then on),
  release_sound(name), sound_info(name), sound_names(), sound_memory(),
  sound_position(id), sound_timing(id), pause_sound(id, at),
  resume_sound(id, at), is_sound_paused(id).
  WHERE A COPY IS: sound_position(id) - seconds of the sound for the time
  being heard (now()), the loaded sounds' counterpart of OggStream::position -
  counts from the copy's REAL start (the time it was scheduled at: a start
  asked for "now", or for a time already past, is the first moment that can
  still be scheduled, the 20 ms schedule lead later - not the time asked for);
  it goes round the loop (whole sound or section), stands still while the
  timeline is paused and goes on from there, moves at the timeline's rate, and
  a stop (with its fade) ends it where the copy goes silent. Before its start
  (a later time, the schedule lead, or a play asked for before audio started or
  while the timeline stands still) it is where the copy will start: its offset.
  None once the copy has ENDED (played out, stopped, released, cut by a
  timeline seek or stop_all(), stopped by the copy limit, dropped as a late
  start) and for an id never given out (or a start the copy limit refused);
  is_playing(id) can still be true for a short while after it is None (the
  nodes are let go a little after the end: cleanup_margin, an echo's or a
  reverb's tail). sound_timing(id) gives the copy's timing as scheduled
  (playback::CopyTiming: start_time - the real start -, offset, duration,
  looping, play_for - set by a stop to where its fade ends), from which
  CopyTiming::position_or_start_at(t) gives the position at any timeline
  time (time_at_frame() of a frame, say); None for a play not scheduled yet
  and for a copy let go.
  THE SPEED OF ONE COPY: PlayOptions.speed (None: SoundOptions.speed, 1) -
  2 plays it twice as fast and an octave higher, PITCH FOLLOWS SPEED - kept to
  speed::MIN_SPEED .. MAX_SPEED; set_sound_speed(id, change, at) changes it
  while it plays, at once (ParamChange::Set) or along a straight line
  (ParamChange::Ramp { to, duration }); the sound goes on without a break or a
  click. For a value that changes every frame (an engine's revolutions, a
  passing car: the browser has no Doppler effect, the application works the
  speed out from the movement) give each change a ramp of about a frame. The
  speed stands on top of the timeline's rate. Everything about the copy counts
  it in, exactly: its loop (at the same place of the sound), sound_position,
  its end and with it the copy limit, a pause and the resume, its beats in the
  analysis. play_for, fades and stop times are seconds of the TIMELINE,
  whatever the speed. After a change sound_timing(id) is the copy's timing from
  now on (start_time now, offset where it is, speed), right for as long as the
  speed stays: ask again after each change. A paused copy and a play not
  started yet take a change at once. STREAMS have no speed of their own: their
  pieces are placed back to back on the timeline and follow its rate alone; a
  sound that needs one is loaded. Browser-free: CopyTiming::at_speed(speed).
  PAUSING ONE COPY: pause_sound(id, at) fades the copy out over the de-click
  time from `at` (the first moment that can be scheduled when past) and it
  STANDS there - sound_position(id) stays where it was at `at` -, the engine
  and everything else running on; resume_sound(id, at) goes on from that very
  position (heard at `at`, faded in; round its loop; for what is left of its
  play time). While paused is_playing(id) stays true (the copy is held: stop,
  stop_all, the release of its sound and the copy limit end it as any copy),
  is_sound_paused(id) is true, playing() lists it as PlayingState::Scheduled,
  sound_timing(id) is its timing up to the pause. A paused copy stands OUTSIDE
  the timeline: the engine's pause, a rate change and a timeline seek leave it
  as it is; a resume asked for while the timeline stands still happens when it
  runs again. pause_sound answers false for an id that plays nothing (also a
  play not started yet: before audio started or while the timeline stands
  still), for a copy paused already or that ends by `at`; resume_sound false
  for a copy not paused. Browser-free: CopyTiming::pause_at(t) gives a
  playback::PausedCopy (position, what is left), PausedCopy::resume_at(t) the
  timing it goes on with.
  SoundOptions: group, volume, pan, looping (SoundLoop::Whole | Section),
  copy_limit (CopyLimit { max_copies, when_full: StopOldest (default) |
  IgnoreNew }), spatial, effects, speed, analysis. release_sound stops the sound's
  copies with the de-click fade. A start "now" (or at a time
  already past) is the first moment that can still be scheduled. Sounds start
  on the exact audio sample the timeline maps their time to. A copy's volume
  is applied after its effects (post-fader); a copy with an echo or a reverb
  is kept until its tail has rung out. The platform's sound provider plays
  these names (AudioProvider::play); a start the copy limit refuses still
  gives an id there (of a copy that never plays).

  Which format for effects. FLAC, strongly: lossless, exactly as long as
  what was recorded, smaller than WAV, and decoded by every current browser.
  WAV works the same but is larger. MP3 carries its encoder's delay and
  padding: a browser that reads the encoder's gapless information trims it
  (Chrome did, for LAME files, on the machine this was checked on), one that
  does not starts the sound late and loops it with a gap - so an MP3 effect
  is not exact everywhere. Long tracks: Ogg/Vorbis, streamed. Ogg/Opus is not
  supported.

  Streams: open_stream(name, StreamFile::Seekable { size } | StartToEnd,
  StreamOptions) gives an OggStream; open_raw_stream(name, rate, channels,
  StreamOptions) gives a RawStream. A RawStream is PUSHED (push,
  push_interleaved, while wants_seconds() is above 0 - up to wants_until(),
  the buffer-ahead time ahead; pushed_until(), queued_ahead()) or PULLED
  (set_source(Some(Box<dyn SampleSource>)): the engine asks the application's
  source - a closure (position, rate, &mut channels) -> samples written - for
  the next samples only the schedule-ahead time before they are heard, so a
  change of what it makes is heard about 0.3 s later; fewer samples than asked
  for end the stream after them). ENDING ITS INPUT IS NOT STOPPING IT:
  finish_input() says no more samples will come and lets what was given PLAY
  OUT; stop(at) silences it (with the de-click fade), close() silences and
  forgets it. Something pushed 4 s ahead is heard 4 s later: for a generator
  that must answer changes, pull, or lower track.buffer_ahead. An OggStream
  never fetches: the application loops over its
  requests and answers each with its generated client functions, each
  download in a task of its own:

        while let Some(requests) = stream.next_requests().await {
            for request in requests {
                match request {
                    StreamRequest::FetchRange { id, range } =>
                        match api::music_range(&file, client_range(range)).await {
                            Ok(part) => stream.provide_range(id, part.start,
                                &part.bytes, part.total_size, part.etag.as_deref()),
                            Err(error) => stream.range_failed(id, &error.message()),
                        },
                    StreamRequest::StreamFrom { id, offset } => {
                        let stream = stream.clone();
                        spawn_local(async move {   // codebrix_audio::browser::spawn_local
                            match api::music_stream_from(&file, offset).await {
                                // The answer's ETag first (false: the file
                                // changed, or the download is not wanted).
                                Ok(mut body) if stream.stream_answered(id, body.etag()) => {
                                    let _ = stream.pump(id, async || body.next().await).await;
                                }
                                Ok(_) => {}
                                Err(_) => stream.end_of_bytes(id),
                            }
                        });
                    }
                    StreamRequest::Cancel { .. } => {}  // the pump stops by itself
                }
            }
        }

    (The crate's ByteRange has the client's three shapes; convert with a
    three-arm match. A file served without CanSeek: StreamFile::StartToEnd,
    which only ever asks for StreamFrom { offset: 0 }: answer it with
    <name>_stream.)

    A SEEKABLE FILE IS READ IN BOUNDED PARTS. After the seek planner's few
    ranged reads (the head of the file, its end, a few probes for a seek), a
    seekable file of known size is read on from where it plays with ranged
    reads (FetchRange with ByteRange::Span) - 16 KiB first after each start,
    seek and loop pass, each next one twice the one before, up to 256 KiB -
    ONE AT A TIME, the next asked for only while fewer than
    StreamOptions::max_pending_bytes (256 KiB) wait undecoded. So never more
    than that and one part is fetched ahead of what is decoded (the 4 s held
    decoded ahead come on top), whatever the network does; the parts cover the
    file exactly, a seek or a finished loop pass takes back or cancels the one
    outstanding, and a pause (the engine's) asks for nothing. WHY: a browser
    does NOT hold an open-ended download back while its reader does - measured
    in Chrome, the whole rest of a 10 MB file arrived 5 ms after it was asked
    for - so an open-ended StreamFrom downloads the rest of the file at once,
    again at every seek and loop pass. StreamFrom is asked for only for a file
    served without CanSeek, and for a stream told to:
    set_sequential_reads(SequentialReads::OpenEnded) (or Spans { span, budget }
    with other numbers; codebrix_audio::track::SequentialReads) right after
    opening it; sequential_reads() says which. AN EXISTING REQUEST LOOP NEEDS NO
    CHANGE: it already answers FetchRange (the seek planner asks for ranges),
    and it now simply downloads only what plays. A request loop that answers
    FetchRange inline (awaiting it, as above) is enough: there is only ever one
    part at a time per pass. A part's answer that does not begin at the byte
    asked for, or brings nothing before the file's end, fails the stream (a
    range_failed one too); a new ETag in it is a file that changed. The loop ends only when the stream is stopped or closed
    (or the engine dropped): a stream that played to its end, or failed, keeps
    waiting, because seek() - a replay, a scrub back - asks for more. stop()
    or close() a stream when it is done with; a stopped stream is let go once
    it has played out, and so is a raw stream that has played to its end. A
    stream that ended (or failed) and waits for a replay holds only what the
    replay needs: its settings, its audio nodes and the file's header packets
    as bytes - about 5 KB of the crate's memory instead of the 3 MB or so it
    holds while playing with analysis on (no decoded audio, no buffers, no
    analysis ring; the parsed headers, 180-420 KB, are parsed again in a few
    milliseconds when it is replayed). Also: seek(s), stream_answered(id,
    etag) (see the loop above), seek_with(s, TrackStart),
    set_looping(TrackLoop::Off | WholeTrack | Section { start, end }),
    duration(), position(), comments(), state(), take_events() (TrackEvent:
    Ready, LengthKnown, Underrun, Recovered, TimelineMustWait,
    TimelineMayResume, LoopPassStarted, Ended, Failed), queued_ahead() (held
    and processed), processed_ahead(), scheduled_buffers(), requests_made(),
    id(), set_processor(hook), set_volume / fade / set_pan / set_position /
    set_effect_param / glide_effect_param, fade_in_at_start(s),
    set_sequential_reads(r) / sequential_reads(), pause(at), resume(at),
    is_paused(), stop(at), close(), end_of_bytes(id) (one DOWNLOAD's bytes are
    all in - not a stop).
    PAUSING ONE STREAM (OggStream and RawStream): pause(at) - the first
    moment that can be scheduled when `at` is past; a later time waits for it,
    as a stop does - fades what sounds out over the de-click time and KEEPS
    everything the stream holds: its decoded audio, what it had handed to the
    browser after `at` (as samples again), its place in the file, its reads
    and its ETag. While paused it is not updated: nothing is decoded, ASKED FOR
    or scheduled; position() and state() stand still at `at`; it holds no
    timeline (WaitForTrack does not wait for it) and is not in the analysis.
    resume(at) goes on from the exact sample it was paused at, heard at `at`
    (faded in), everything after it as before - nothing is asked for again; a
    placed stream's placement moves by the pause's length. A paused stream
    stands OUTSIDE the timeline: the engine's pause, a rate change and a
    timeline seek (follow_timeline_seek too) move nothing of it. Its own seek()
    while paused moves it (heard from the new position after the resume, as
    soon as ready); stop() and close() end it as always; a loop goes on
    gaplessly across the pause; fade_in_at_start still fades in its first
    sound, after the resume. pause answers false when the stream is stopped or
    closed, paused already, has ended or failed, or audio has not started (it
    sounds nothing yet); resume false when it is not paused (a pause still
    waiting for its time is called off: true). The engine-wide pause()/resume()
    is unchanged: it stops the whole timeline. Browser-free:
    schedule::ScheduledPiece::heard_from(t) (what of a handed-over piece is
    heard from `t` on, to the sample) and moved_by(s), with
    OggTrack::shift_time.
    FADING A STREAM IN FROM ITS FIRST SOUND: fade_in_at_start(seconds), called
    right after opening the stream (at its volume), fades its first sound in
    from silence over that time FROM THE TIMELINE TIME ITS FIRST SAMPLE IS
    HEARD, whenever that turns out to be - for a stream that begins when ready,
    once its first bytes have arrived (and audio has started); for one placed
    At(t), its time or where it joins. A fade() or a volume ramp from "now"
    cannot promise that for a stream that begins when ready: asked for before
    the first click, or before the bytes arrive, it has run (part of) its
    course by the time the stream is heard. True when kept; false (nothing
    changes) once the stream has begun to sound or for a stream that is gone;
    another call before it begins replaces the length, 0 takes it back. Volume
    changes asked for before the first sound are replaced by it; later ones act
    on it as on any fade. Only the first sound fades in this way (a seek, a
    loop pass, a rejoin and a replay have their de-click fades). Both kinds of
    stream (OggStream, RawStream) have it.
    StreamOptions: track (TrackOptions: buffer_ahead - what is HELD ahead,
    decoded, 4 s: the network protection -, schedule_ahead - what is
    PROCESSED ahead (hook, resampler, analysis) and handed to the browser,
    0.3 s: a hook's change is heard about that soon; set it to buffer_ahead
    for the long value, the most protection against a main-thread stall -,
    underrun RunOn | WaitForTrack, quality, looping, loop_lead, analysis,
    ...), start_at (track seconds), start (TrackStart::WhenReady | At(timeline
    time)), group, volume, pan, position, effects, follow_timeline_seek,
    max_pending_bytes. PLACEMENT: a stream opened At(t) begins at timeline
    time t from start_at, and the sample heard at timeline time T is its
    sample for T - before and after the first click, through every timeline
    seek, its end and failures; one opened WhenReady is placed when its first
    samples are heard; the stream's own seek()/seek_with() places it anew; a
    stopped stream is moved by nothing. A stream is decoded as its bytes arrive, its pieces are
    scheduled back to back on exact sample boundaries (resampled by the
    crate's own continuous resampler when the file's rate is not the
    context's; at timeline rates other than 1, each piece's buffer carries the
    next piece's first sample, so the browser's own speed change joins them
    without a seam) and discarded once played; a seek starts on the exact
    sample asked for; loops are gapless, the loop start asked for a few
    seconds early, nothing of the file kept; a loop section that lies past the
    file's end is fitted to it. A FILE WHOSE SAMPLE POSITIONS DO NOT BEGIN AT
    0 (a recording cut out of a live stream: its granule positions go on from
    the broadcast) plays as a track of its own: position 0 is its first
    sample, duration() its own length, and seeks, start_at and loop points
    are counted from its start. A FILE THAT CHANGES ON THE SERVER is noticed
    by its ETag, compared across every answer - ranged reads, and downloads
    through stream_answered (between the ranged reads and a download, or
    between two downloads of a looping or seeking track): a start or seek
    that has decoded nothing yet is planned again (twice at most); otherwise,
    and when it keeps changing, the stream fails with "the file changed
    between two requests" (TrackEvent::Failed).

  THE BACKEND SIDE OF A STREAMED TRACK. Serve it from a
  [WireFile(CanSeek = true)] action that returns a FILE result - a physical
  file (PhysicalFile(path, "audio/ogg", null, new EntityTagHeaderValue(etag)))
  or a stream over the file - never a byte array built per request; give it
  the content type audio/ogg (not application/octet-stream, which is
  compressed) and an ETag (the platform's client sends no If-Range: the ETag
  is how a file that changed between reads is noticed). The platform answers
  the ranged reads itself. A plain [WireFile] action works too (streamed from
  its start only: no seeking beyond what has arrived, no length before the
  end, every loop pass and seek downloads it again from its start). The
  backend needs to know nothing about sound.

  Underruns (a download or the decoding falling behind): under the default
  policy (UnderrunPolicy::RunOn) the timeline runs on, the stream goes silent
  and rejoins in position (Underrun, then Recovered { skipped }); under
  WaitForTrack the timeline - and every sound - waits for the stream
  (status WaitingForStream, TimelineMustWait / TimelineMayResume), also
  just before a stream's start time when too little of it has arrived, so
  that it begins on time.

  Mixing: set_group_volume(name, ParamChange, at), set_group_muted,
  fade_group(name, Fade), set_master_volume, set_master_muted;
  mixing::cross_fade gives the two (equal-power) fades of a cross-fade.
  Every change happens at its exact timeline time: scheduled on the audio
  clock when it can be, otherwise (before audio starts, while paused) as soon
  as it can be, and placed again whenever the timeline moves or changes rate;
  a change during a fade goes on from the value the fade has reached; mutes
  and stops ramp over a few milliseconds so they do not click.

  Positional: set_listener(Listener::looking_at(position, target, up)) -
  metres, right-handed, +X right, +Y up, -Z forward (a 3D camera's position,
  forward and up fit unchanged); a sound's position in PlayOptions.position
  (or SoundOptions.spatial; PlayOptions.spatial for one copy's own settings),
  moved with set_sound_position / OggStream::
  set_position (a source GLIDES to its new position over EngineOptions::glide,
  one frame by default, where the browser has the panner's position
  parameters - else it is placed at once; call it every frame for a moving
  source; the listener glides the same way). Equal-power (default) or
  head-modelled
  (PanningQuality::HeadModelled; best on headphones) panning, distance models
  Inverse (default) | Linear | Exponential. USE MONO FILES for positioned
  sounds: the panner places one point; a stereo file's own left-right image
  is mixed into it.

  Effects (the browser's built-in nodes): Filter (eight types), Echo (delay
  with feedback, wet/dry), Reverb (an impulse response as samples - made by
  the application if it likes - or a loaded sound), Compressor (the browser
  adds its own make-up gain), Distortion (its amount, EffectParam::Amount, is
  no browser parameter: set at once, or glided as a cross-fade between the old
  and the new curve). As an ordered chain on a sound (SoundOptions /
  PlayOptions.effects), a stream (StreamOptions.effects), a group
  (set_group_effects) or the master (set_master_effects); parameters change at
  exact times (set_*_effect_param with EffectParam and ParamChange) or GLIDE
  to a new value from wherever they are (glide_sound_effect_param,
  glide_group_effect_param, glide_master_effect_param, OggStream /
  RawStream::glide_effect_param: a straight line over EngineOptions::glide -
  for a value changed every frame, a sweep, which stepped values would
  zipper). In Chrome each
  repeat of an echo after the first comes one render quantum (128 samples)
  later than its delay (a browser's feedback loop costs one quantum).

  Analysis (no canvas needed): analysis(at, source, waveform_samples,
  spectrum_bands) - source None = everything heard (gains applied; fades in
  progress, panning and the built-in effects not included), or the name of a
  sound, a stream or a group. It is computed from the decoded samples (after
  the processing hook: what is heard) and looked up by timeline time, so it is
  exactly in step with what is heard (and may look a little ahead). The
  window of the waveform, spectrum and loudness is CENTRED on the time asked
  for. The platform's sound provider gives the same data
  (AudioProvider::analysis); the crate's own Analysis has two fields more.

  BEAT TIMING AND LINING PICTURES UP. A beat is stamped at its OWN time (the
  start of its attack in the decoded samples, found to within about a
  millisecond - the sharpest rise of energy, searched in millisecond steps;
  where a compressed file's sound begins with the encoder's pre-echo, faint
  sound a few milliseconds before the attack itself, as before an Ogg/Vorbis
  click, the beat is stamped where the pre-echo begins, so against the moment
  the click was made it reads a few milliseconds early), not when it was
  detected; an answer is given only once it is final (the detector
  needs about 50 ms of audio after a moment, and a stream is analysed 0.3 s
  ahead, a loaded sound whole), so the answer for the time being heard never
  changes. `beat` is true from the beat's own time for one frame (1/60 s),
  never before it: a picture polling every frame sees each beat in the first
  frame at or after it. For exact timing use Analysis::last_beat_at (the
  latest beat at or before the time) and Analysis::next_beat_at (the first
  after it, when analysed already): flash or count down exactly on them, and
  measure a picture's lateness as the time drawn minus the beat's time. What
  is left is the device's: the output delay the browser reports may not be
  the real one (a wireless headset adds its own), and a picture reaches the
  screen a frame or more after it is drawn. Draw at time_at_frame(frame
  timestamp), and correct what the eye and ear still disagree about with the
  calibration offset (set_application_offset: if the picture is late by 80 ms,
  +0.080) - or with set_output_delay when the device's real delay is known.

  The application's own samples. A finished block (SampleBlock) becomes a
  sound like a decoded file; samples pushed piece by piece (RawStream) become
  a stream through the same path (resampled, exactly scheduled, analysed).
  The processing hook (set_processor) is the application's own function on a
  stream's samples as they are processed: the schedule-ahead time (0.3 s)
  before they are heard, after the loop cuts, with their track positions -
  however much is held decoded ahead. WHAT IT CAN AND CANNOT DO: the samples
  are made ahead of what is heard, on the page's main thread - right for
  synthesised or rendered sound (tones, rendered music, procedural ambience),
  not for an instrument that must answer a key within milliseconds; a hook's
  parameter change is heard about the schedule-ahead time (plus the output
  delay) later. Never call the engine from inside a hook or a pulled source
  (the platform's providers then give their last values).

  The application's own browser nodes: audio_context() (create nodes in the
  engine's context; leave its state - suspend, resume, close - to the
  engine), connect_output(&node) / disconnect_output(&node) (also send
  everything heard into a node of the application's: a meter, a recorder),
  context_time_for(t) (the audio-context time sound for timeline time t
  starts at: start a node of the application's own in step with the
  engine's sounds).

  Main-thread cost (measured in Chrome on a laptop, release build at the
  platform's size-optimised profile): the crate's Ogg/Vorbis decoder ran at
  several hundred times real time for 44.1 kHz stereo, so the default 4 ms
  decoding budget per frame keeps a stream far ahead. Expect a slow device to
  be several times slower. A stream's resampling, hook and analysis run only
  the schedule-ahead time ahead, so each frame processes about a frame's worth
  of sound (pieces of at least 100 ms, about 10 buffers a second handed to the
  browser; a hook's change is heard 0.3-0.4 s later); samples a raw stream is handed before it starts (its whole
  buffer-ahead, pushed at once) are held and processed as they come due.

  PRERENDERED PAGES (the platform's PreRender; its AGENT-README, PRERENDERED
  PAGES). The crate has no component and draws nothing. The machine that draws
  the pages compiles and runs the WHOLE application for itself: name the
  engine there as everywhere, with no cfg and no stand-in. On that machine
  (and in a unit test of the application's) the engine is what a browser's is
  BEFORE THE VISITOR'S FIRST CLICK, and it stays that:
    - AudioEngine::new(options) is Ok; status() NotStarted, audio_started()
      false, no events; start() starts nothing, run_frame_loop() has no
      frames, now() stands at 0 until a seek.
    - What is set is kept and read back as in a browser: volumes, mutes,
      effects, pause, rate, seek, add_samples(...) and its SoundInfo, plays
      asked for, open streams.
    - load_sound(...) and OggStream::next_requests() wait for ever (never an
      error the page would show), take_requests() is empty, a task given to
      codebrix_audio::browser::spawn_local is dropped without being run.
      In the browser load_sound waits for the attach too (at once on a page
      that did not arrive prepared), so a finished load never changes the page
      before it, also for a sound compiled into the application.
    - audio_context() has nothing to give: calling anything on it panics, as
      all of web-sys does there. Make nodes of the application's own in a
      handler, after the attach, or once audio_started().
  So a page drawn from status(), mix_overview(), group(...), sound_names() or
  a "loading" text is the same page on both machines, and the application is
  attached to it. What differs from one machine to another must not show
  before that: now(), time_at_frame(), sample_rate(), reported_output_delay(),
  what a frame loop, an event or the answer to a stream's request writes into
  the page. Await the attach first, also before fetching sounds: the attach
  waits for files that are being fetched, and the build machine would fetch
  them too.

    #[component]
    fn Player() -> Element {
        let engine = use_hook(|| AudioEngine::new(EngineOptions::default()).ok());
        let mut ready = use_signal(|| false);
        use_future(move || {
            let engine = engine.clone();
            async move {
                codebrix_webplatform::browser::attached().await;
                let (Some(engine), Ok(file)) = (engine, api::hit_bytes().await) else { return };
                ready.set(engine.load_sound("hit", &file, SoundOptions::default()).await.is_ok());
            }
        });
        rsx! { p { if ready() { "Ready to play." } else { "The sound is loading." } } }
    }

  The one page-visible difference left is a browser with no Web Audio at all
  (new() is an error there): show that after the attach, too.

  BROWSERS. Verified so far: Google Chrome on Linux (a laptop), by the
  sample's self-test (sound recorded from the engine's output and measured:
  start times, joins, seeks, loops, pause/resume, rate, the hidden page,
  interruptions, mixing, positions, effects, analysis, the de-click fades of
  every cut, beat timing against clicks at known times, the calibration
  offset's glide, the prompt hook and pulled source, glided positions and
  distortion amounts, stop_all() and the timeline holds). NOT verified yet:
  Firefox, Safari (macOS, iPhone, iPad), Chrome on Android or on other
  systems. The engine is written for the documented behaviour of each
  (interrupted states, missing outputLatency) but has not been heard there.

A NEW CRATE VERSION AND THE FRONTEND'S Cargo.lock. When a new package
version carries a new codebrix-audio version, the frontend's Cargo.lock still
names the old one, which the vendor folder no longer holds. A lock that
carries the platform's marker comment is brought in step by Materialize
itself; a lock without it is the developer's, and the build refuses with the
exact `cargo update --offline -p codebrix-audio` command to run (see the
platform's AGENT-README).


NOTICES FOR A BUILT SITE
========================
The crates this package brings are compiled into the application's
WebAssembly file, so their notices belong with the site. The platform's
notices (PlatformCrates.ReadNotices) do NOT cover them. The package hands them
to the build program:

    string audioNotices = AudioCrates.ReadNotices();

Serve them with the site after the application's own notices and the
platform's, typically in the one THIRD-PARTY-NOTICES.txt beside the built
site, written into the backend's frontend-built/ folder with the platform's
WriteBuiltFile after every build (see NOTICES FOR A BUILT SITE in the
platform's AGENT-README):

    frontend.WriteBuiltFile("backend/MyApp.Api", "THIRD-PARTY-NOTICES.txt",
        File.ReadAllText("THIRD-PARTY-NOTICES.txt") + "\n\n\n"
            + PlatformCrates.ReadNotices() + "\n\n\n"
            + AudioCrates.ReadNotices(),
        FrontendConfiguration.Release);


CORE API REFERENCE
==================
public static class AudioCrates      (namespace CodeBrix.WebPlatform.Audio)
---------------------------------------------------------------------------
The crate bundle of the package, and the package's identity.

    public static void Register()
        Registers the package's crates with the platform's frontend build
        (CrateBundles.Register) as the bundle named BundleName. Call it in
        the build program before the frontend is materialized; calling it
        again changes nothing. The archive is opened from GetArchivePath()
        when the build needs it; a missing archive then gives a
        FileNotFoundException that says what to do.
        Throws InvalidOperationException when another package, or another
        version of this package, has already registered a bundle named
        "audio".

    public static string ReadNotices(string applicationBaseDirectory = null)
        The generated third-party notices of the crates (UTF-8, line feeds).
        Throws FileNotFoundException, with what to do, when the notices are
        not beside the build program.

    public static string GetDirectory(string applicationBaseDirectory = null)
    public static string GetArchivePath(string applicationBaseDirectory = null)
    public static string GetNoticesPath(string applicationBaseDirectory = null)
        <base folder>/audio-crates, .../audio-crates.zip and
        .../THIRD-PARTY-NOTICES-AudioCrates.txt; a null base folder means
        AppContext.BaseDirectory (the build program's folder).

    public const string BundleName       "audio"
    public const string PackageId        "CodeBrix.WebPlatform.Audio.ApacheLicenseForever"
    public const string AssemblyName     "CodeBrix.WebPlatform.Audio" (also the
                                         root namespace: the package id
                                         without its licence suffix)
    public const string CrateName        "codebrix-audio" (as a frontend's
                                         Cargo.toml names it)
    public const string FolderName       "audio-crates"
    public const string ArchiveFileName  "audio-crates.zip"
    public const string NoticesFileName  "THIRD-PARTY-NOTICES-AudioCrates.txt"

    public static string PackageVersion { get; }
        The version of the package, read from the assembly when the type is
        first used: the date-stamp version the assembly was built with, in
        the form NuGet gives a package version -
        1.<years>.<day of year>.<minute of day>, without build metadata and
        with the fourth part left out when it is zero. The registered bundle
        names this version.


COMPLETE EXAMPLES
=================
A build program that registers the crates, materializes and builds the
frontend, and serves the notices with the site (the platform's AGENT-README
documents PlatformFrontendOptions and the rest of the build program):

    using System;
    using System.IO;
    using System.Threading.Tasks;
    using CodeBrix.WebPlatform.Audio;
    using CodeBrix.WebPlatform.FrontendBuilder;
    using CodeBrix.WebPlatform.FrontendBuilder.Crates;

    public static class Program
    {
        public static async Task<int> Main()
        {
            // Before anything is materialized, or the frontend's dependency on
            // codebrix-audio is "no matching package".
            AudioCrates.Register();

            var frontend = new PlatformFrontend(new PlatformFrontendOptions
            {
                FrontendDirectory = "frontend",
                BackendAssemblyPath = "backend/MyApp.Api/bin/Release/net10.0/MyApp.Api.dll",
                Output = Console.Out,
            });
            try
            {
                await frontend.MaterializeAsync();
                await frontend.BuildAsync(FrontendConfiguration.Release, "backend/MyApp.Api");
            }
            catch (FrontendBuildException exception)
            {
                Console.Error.WriteLine(exception.Message);
                return 1;
            }

            frontend.WriteBuiltFile("backend/MyApp.Api", "THIRD-PARTY-NOTICES.txt",
                File.ReadAllText("THIRD-PARTY-NOTICES.txt") + "\n\n\n"
                    + PlatformCrates.ReadNotices() + "\n\n\n"
                    + AudioCrates.ReadNotices(),
                FrontendConfiguration.Release);
            return 0;
        }
    }

See which crates the bundle added:

    var result = await frontend.MaterializeAsync();
    foreach (var bundle in result.CrateBundles)
    {
        Console.WriteLine($"{bundle.Name} ({bundle.Origin}): added {string.Join(", ", bundle.AddedCrates)}");
    }


MINIMUM VIABLE PROJECT TEMPLATE
===============================
The build program's project file (the application's other projects do not
reference the package):

    <Project Sdk="Microsoft.NET.Sdk">

      <PropertyGroup>
        <OutputType>Exe</OutputType>
        <TargetFramework>net10.0</TargetFramework>
      </PropertyGroup>

      <ItemGroup>
        <PackageReference Include="CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever" Version="<the platform version>" />
        <PackageReference Include="CodeBrix.WebPlatform.Audio.ApacheLicenseForever" Version="<a version that pins that platform version>" />
      </ItemGroup>

    </Project>

and in the frontend's Cargo.toml:

    [dependencies]
    codebrix-audio = "<the version in the package's archive>"


PERFORMANCE TIPS
================
  - Register() only records the bundle; the archive is read when the build
    needs it, and a second Materialize of an unchanged set does not rewrite
    the vendor folder.
  - The archive is deterministic: the same package gives the same bytes, so
    the platform's build does not unpack it again when nothing changed.


COMMON PITFALLS TO AVOID
========================
  - Referencing the package from the backend or a library instead of the
    build program. The audio-crates/ folder is copied beside the program that
    references the package; Register() and ReadNotices() look for it beside
    the running build program. Fix: reference it from the build program.
  - Calling Register() after MaterializeAsync (or not at all). The frontend's
    `codebrix-audio = ...` is then "no matching package" for cargo. Fix:
    register first.
  - A FrontendBuilder of another platform version than the Core the package
    pins: NuGet reports a version conflict, or the crates do not meet the
    platform's strict rule. Fix: use the CodeBrix.WebPlatform packages of the
    version the package pins.
  - In CrateMode.ApplicationAddsCrates, "The frontend '...' asks, through
    its own crates, for versions of crates that the platform or a registered
    crate bundle provides in other versions": an added crate needs another
    version of a crate this package (lewton, ogg) or the platform provides.
    Fix: ask for a version the provided one satisfies, or take a release of
    that crate that accepts the provided version. A provided crate is never
    replaced from crates.io, and never compiled into the frontend in a
    second version (a second version only other platforms reach is vendored
    and accepted, so the answer can differ between build machines).
  - In CrateMode.ApplicationAddsCrates, "The frontend '...' names crates that
    come from neither crates.io nor a path crate of its own": a git dependency
    or one on another registry. Fix: a release on crates.io, or the crate's
    source copied into a path crate of the application's own.
  - Setting --cfg=web_sys_unstable_apis to reach a newer browser interface
    beside the engine: the platform's web-sys already has every declaration
    that only adds, behind its cargo feature, and the switch would replace
    stable forms the platform and its packages rely on. Fix: name the web-sys
    feature in the frontend's Cargo.toml.
  - Naming codebrix-webplatform-types by path in the frontend's Cargo.toml or
    editing the patch in .cargo/config.toml: the file is the platform's build
    output. Fix: leave both to the platform.
  - Using the package id as a namespace. "using
    CodeBrix.WebPlatform.Audio.ApacheLicenseForever;" does not compile. Fix:
    "using CodeBrix.WebPlatform.Audio;".
  - Expecting sound before the first click, tap or key: browsers allow
    audio only after a user action. The engine reports NotStarted, keeps the
    timeline on frame time, and starts the audio itself at the first action
    (or from engine.start() in a handler).
  - A stream request loop that never answers: an OggStream only plays what
    the application hands it. Answer every FetchRange and StreamFrom.
  - Effects in MP3: unless the browser trims the encoder's padding, the start
    is late and a loop has a gap. Use FLAC for effects, Ogg/Vorbis for long
    tracks.
  - A streamed track served as a byte array built per request, without an
    ETag, or as application/octet-stream. Fix: a [WireFile(CanSeek = true)]
    action returning the file from disk (or a stream over it) as audio/ogg
    with an ETag (THE BACKEND SIDE OF A STREAMED TRACK).
  - A raw stream "stopped" with finish_input(): that only says no more samples
    are coming, and what was pushed plays out (seconds of it). Fix: stop(at)
    or close() to silence it.
  - A picture that trails (or leads) the sound by a steady amount on one
    device: the reported output delay or the display path, not the analysis.
    Fix: a calibration offset (set_application_offset: late by 80 ms -> +0.080),
    best set by the user with a slider against a click track.
  - Losing a stream's handle (a page left without stopping its stream): the
    stream plays on. Fix: stop what a page started when it is left; find what
    plays with playing() and stop it with stop_playing(), or stop_all().
  - Breaking out of a stream's request loop when the track ends: a later
    seek (a replay) would then never be answered. Fix: keep the loop until
    next_requests() gives None; stop() or close() the stream when done.
  - Stereo files for positioned sounds: the panner places one point. Fix:
    mono files.
  - Driving the engine from two loops (the application's frame loop calling
    tick() or update() AND run_frame_loop()): every frame updates it twice.
    Fix: one loop - tick() from the application's own frame loop, or
    run_frame_loop() when it has none.
  - Computing a loaded sound's position from the time it was asked to start
    at: a start "now" is scheduled the schedule lead later (and a play asked
    for before the first click or while paused starts later still). Fix:
    sound_position(id), or sound_timing(id)'s start_time.
  - Expecting the reader to hold an open-ended download back (answering
    StreamFrom and pumping while wants_bytes): a browser fetches the body at
    full speed and keeps it, so the whole rest of the file comes down, at
    every seek and loop pass. Fix: nothing for a seekable file - it is read in
    bounded parts by default; do not switch it to SequentialReads::OpenEnded
    unless whole-file downloads are wanted.
  - A stream that begins when ready faded in with fade() or a volume ramp
    from "now": the fade runs before the stream is heard (its bytes are still
    on the way, or audio has not started). Fix: fade_in_at_start(seconds).
  - Pausing music by stopping it and playing it again from its position:
    the stream is opened again (its first reads, a new download, a gap).
    Fix: OggStream::pause(at) / resume(at), or pause_sound / resume_sound for
    a loaded sound's copy - the rest of the engine runs on.
  - Calling seek() every frame to keep something in step: each real seek
    stops the sounds that sound. Fix: follow now() / time_at_frame(); seek
    only to jump.
  - Suspending, resuming or closing audio_context() yourself: the engine
    reads it as the browser interrupting the sound. Fix: pause(), resume().
  - Treating PackageVersion as SemVer. It is a date stamp (year, day of year,
    minute of day); its parts say nothing about API compatibility.


WHAT THIS PACKAGE DOES NOT DO
=============================
  - Its .NET assembly plays, decodes and mixes nothing: the sound is the
    frontend's, through codebrix-audio.
  - It fetches nothing, at build time or in the browser: the crates are in
    the archive, and the crate is handed the bytes the application downloads.
  - It does not depend on, or name, any other member of the
    CodeBrix.WebPlatform family.
  - It carries no JavaScript.
  - It records nothing (no microphone), plays no MIDI and synthesises no
    sound of its own; an application may hand it samples it made itself.
  - Ogg/Opus is not supported (Ogg/Vorbis is).


WORKING EXAMPLES ON GITHUB
==========================
The registration, the paths, the identity and the messages:
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/tests/CodeBrix.WebPlatform.Audio.Tests/AudioCratesTests.cs

The archive (the vendored crates byte for byte, codebrix-audio in vendored
form):
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/tests/CodeBrix.WebPlatform.Audio.Tests/AudioCratesArchiveTests.cs

A real Materialize with the bundle registered, a frontend that names
codebrix-audio, and cargo resolving and compiling it offline:
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/tests/CodeBrix.WebPlatform.Audio.Tests/Materialize/AudioCratesMaterializeTests.cs
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/tests/CodeBrix.WebPlatform.Audio.Tests/Materialize/frontend-main.rs

What the package carries (the archive, the notices, the copy targets, the
exact Core pin):
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/tests/CodeBrix.WebPlatform.Audio.Tests/PackageContentsChecks.cs

A complete application (the sample AudioDemo): a backend serving the sound
files (FLAC, WAV and MP3 effects whole; Ogg/Vorbis tracks from a
[WireFile(CanSeek = true)] action as audio/ogg with an ETag), a build
program registering the bundle, and a frontend with one page per feature
group and a self-test that records the engine's output and measures it:
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/tree/main/samples/AudioDemo
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
    https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/samples/AudioDemo/frontend/src/demo.rs


QUICK REFERENCE CARD
====================
    // Build program (references the package):
    using CodeBrix.WebPlatform.Audio;

    AudioCrates.Register();                 // before MaterializeAsync
    string notices = AudioCrates.ReadNotices();
    AudioCrates.BundleName                  // "audio"
    AudioCrates.CrateName                   // "codebrix-audio"
    AudioCrates.PackageId / PackageVersion

    # Frontend Cargo.toml:
    codebrix-audio = "<version in the archive>"

    // Frontend (Rust):
    use codebrix_audio::browser::*;
    let engine = AudioEngine::new(EngineOptions::default())?;
    engine.tick(frame_ms);                         // every frame, from the application's loop
    let frames = engine.run_frame_loop();          // ... or a loop of the engine's own
    engine.load_sound("hit", &bytes, SoundOptions::default()).await?;
    let id = engine.play("hit", engine.now())?;
    engine.sound_position(id);                     // seconds into the copy (None: ended)
    engine.sound_timing(id);                       // its real start, offset, loop, end, speed
    engine.set_sound_speed(id, ParamChange::Ramp { to: 1.5, duration: 0.1 }, engine.now())?; // faster AND higher
    let music = engine.open_stream("music", StreamFile::Seekable { size },
        StreamOptions::in_group("music"))?;        // answer next_requests()
    music.fade_in_at_start(2.0);                   // from its first sound, whenever that is
    // (a seekable file is read in bounded parts: FetchRange spans; StreamFrom only when told:)
    music.set_sequential_reads(SequentialReads::OpenEnded);
    music.pause(engine.now());  music.resume(engine.now() + 2.0);  // ONE stream, from the same sample
    engine.pause_sound(id, engine.now());  engine.resume_sound(id, engine.now() + 2.0);  // ONE copy
    music.seek(70.0);                              // exact sample, few ranged reads
    engine.analysis(engine.now(), None, 256, 32);  // a visualizer
    engine.time_at_frame(frame_ms);                // the picture's time
    engine.seek_count();                           // changes when the timeline jumps
    engine.set_application_offset(0.080);          // picture late by 80 ms: +0.080
    engine.playing();  engine.stop_all();          // what plays; stop everything (faded)
    raw.finish_input();  raw.stop(engine.now());   // "no more samples" vs "silence now"

    // Backend (C#): the track as a file that can be read in parts
    [HttpGet("{file}")] [WireFile(CanSeek = true)]
    public IActionResult Track(string file) =>
        PhysicalFile(path, "audio/ogg", null, new EntityTagHeaderValue(etag));

Target: .NET 10 or later
License: Apache-2.0 (third-party crates under their own licences)


================================================================================
END OF AGENT-README
================================================================================
