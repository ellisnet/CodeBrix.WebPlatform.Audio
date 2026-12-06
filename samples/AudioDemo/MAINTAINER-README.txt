================================================================================
MAINTAINER-README: the AudioDemo sample (CodeBrix.WebPlatform.Audio)
For people (and AI coding agents) changing the sample under samples/AudioDemo
================================================================================

The library of this repository (src/, libs/, tests/, tools/ and the NuGet
package) has its own maintainer file, MAINTAINER-README.txt at the repository
root. This file is about this sample only. How the package and its crate are
used is in AGENT-README.txt at the repository root; how a CodeBrix.WebPlatform
application works (the frontend build, crate bundles, the generated client) is
in the AGENT-README.txt of the CodeBrix.WebPlatform packages.


PURPOSE AND SCOPE
=================
AudioDemo is a CodeBrix.WebPlatform application that plays sound in the browser
through the Rust crate codebrix-audio, which the CodeBrix.WebPlatform.Audio
package brings as a CRATE BUNDLE. It draws nothing on a GPU and uses no canvas. It proves:

  - that a build program which registers the bundle (AudioCrates.Register()
    before materializing) gets codebrix-audio, lewton and ogg into the
    frontend's vendor folder beside the platform's crates, and that the
    frontend builds offline;
  - that a backend which knows nothing about sound serves what the engine
    needs: short sounds as whole files, and Ogg/Vorbis tracks from a
    [WireFile(CanSeek = true)] action returning the FILE from disk as
    audio/ogg with an ETag;
  - every feature of the engine, one page per feature group, each usable by a
    person (buttons, sliders, read-outs) - and a SELF-TEST page that runs every
    feature without a person, records what the engine plays and measures it.

The pages (frontend/src/pages/, one file each):
  Start          the audio's state, starting on the first click, the platform's
                 providers, the engine's events
  Exact times    a metronome and a drum pattern scheduled on the timeline
  Formats        the same beep as FLAC, WAV and MP3; an Ogg/Vorbis file loaded
                 whole; the error for bytes that are no sound; memory held
  Streaming      a two-minute track streamed: progress, pause and resume, a seek
                 to a typed time, its length; the same from a server without
                 seeking, a slow server (both underrun policies) and a file that
                 changes between reads
  Loops          an intro and a repeating section; whole-track loops
  Mixing         groups, master, mute, fades, a cross-fade between two tracks,
                 pan
  Positional     a sound circling the listener (a buzz made for looping whole);
                 footsteps at points around it; the equal-power and
                 head-modelled modes
  Effects        a filter sweep at exact times, echo, a reverb from an impulse
                 response made in the page, compressor, distortion (by hand,
                 and swept 0 -> 1 -> 0 at three paces while a drum beat plays
                 on, the amount glided or set at once); a chain on a group
  Own samples    a tone made in the page; a synthesised stream the engine
                 pulls shortly before it is heard (its key can be changed; Stop
                 stops it at once); the processing hook on a streamed track
                 (heard a few tenths of a second after a change)
  Analysis       waveform as text, spectrum and loudness as meter elements, the
                 beat - no canvas - of everything heard, the music group or the
                 effects group (a drum pattern plays in the latter); a click
                 track with one tick every 2 s, a marker lit at its KNOWN tick
                 times (while the track lasts) beside the beat flash (lit from
                 last_beat_at), the
                 measured lateness of every beat (the stamp and the flag, last
                 and median), the calibration offset on a slider (-300..+300
                 ms, with "Reset to 0"), the output delay the browser reports
                 and the one taken off, and a choice of it (the browser's, a
                 figure of one's own, none)
  Timeline       state, time as heard, rate (pitch follows; 0 stands still),
                 timeline seeks, the output delay, what the calibration offset
                 does (set on the Analysis page), the page-hidden behaviour
  Self-test      see THE SELF-TEST


THE RULES
=========
The rules of the repository root's maintainer file hold here too (no Node.js,
no JavaScript of ours, no shell scripts, stable releases only, 0 warnings). For
this sample:

  - PACKAGES ONLY. The build program takes this repository's package as a
    PACKAGE (see THE PACKAGES), never as a project reference into src/: the
    sample uses it exactly as any application does.
  - THE BACKEND KNOWS NOTHING ABOUT SOUND: it serves files with a content type
    and an ETag, from disk (PhysicalFile, or a stream over the file), never a
    byte array built per request.
  - THE SOUND FILES ARE THE SAMPLE'S OWN WORK, made with ffmpeg's expression
    generator (backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt has the command of
    each; one track, clicks-cut-48k.ogg, is cut out of another by ffmpeg with
    stream copy, as a recording cut out of a live stream is). A new file comes
    with its line there; no file from anywhere else.
  - ONE ENGINE PER PAGE, made at start-up (src/main.rs); the application's own
    frame loop drives it (src/demo.rs).
  - EVERY PAGE CLEANS UP AFTER ITSELF: the pages share that one engine, so a
    page starts its sounds and streams through its PageAudio (demo.rs:
    use_page_audio), which tracks them, and keeps an undo for every setting it
    changes on the shared engine (group volumes and mutes, the master volume,
    group effect chains, the listener, the sound options of its own names,
    the rate, its own pause). When the page is left (its unmount) what it
    started stops and what it changed is undone, so the next page inherits
    neither sound nor settings. The layout's "Stop everything" is the engine's
    stop_all(); under the state line, "what is playing" (the engine's
    playing(): each sound and stream, its group, state, the gain it is heard
    at, whether it holds the timeline) and the mix (mix_overview(): the master
    and every group) answer "why is this silent" on every page.
  - THE CALIBRATION OFFSET AND THE OUTPUT DELAY ARE SETTINGS OF THE LISTENER'S
    EQUIPMENT, not of a page: set on the Analysis page, they stay as set on
    every page, the state line shows the offset (asked for and in use: the
    engine glides to a new one), and the offset is kept in the browser's local
    storage (web-sys Storage; key audiodemo.calibration-offset-ms) and in use
    from the start of the next visit (not for the self-test, which starts
    from none).
  - THE CONTENT-SECURITY-POLICY is the platform samples' strict one
    (Program.ContentSecurityPolicy). Web Audio needs nothing more.
  - STYLING IS TAILWIND utility classes in the frontend's Rust; no inline style
    attributes (the policy forbids them): bars are meter elements and text.
  - 0 warnings, from the .NET build, `cargo check` and the dx build.


LAYOUT
======
All paths are inside samples/AudioDemo.

  AudioDemo.slnx                the backend, the sound-files project, its tests
                                and the build program (the repository's root
                                solution does NOT include it)
  MAINTAINER-README.txt         this file
  backend/
    AudioDemo.Assets/           the sound files: Audio/effects/ (FLAC, WAV,
                                MP3) and Audio/tracks/ (Ogg/Vorbis), copied
                                into the output (and publish) folder of every
                                project that references it; AudioLibrary finds
                                them there by file name and gives each its
                                content type and a strong ETag (SHA-256);
                                Audio/AUDIO-FILES.txt says how each was made
    AudioDemo.Api/              the one backend: Program.cs (the two Backend
                                calls, the controllers, the policy, the request
                                log), WireDeclarations.cs (the request marker),
                                Controllers/ (EffectsController api/effects,
                                TracksController api/tracks - seekable, plain,
                                slow and changing -, ThrottledStream,
                                RequestLog and RequestsController api/requests),
                                Contracts/SeenRequest.cs
      frontend-built/           BUILD OUTPUT (it ignores itself): the built
                                frontend, its manifest and the site's
                                THIRD-PARTY-NOTICES.txt (the platform's and
                                the audio crates' notices)
  tests/
    AudioDemo.Assets.Tests/     the tests of AudioDemo.Assets
  build/
    AudioDemo.BuildFrontend/    the build program: registers the audio bundle
                                (AudioCrates), names the one frontend (served at
                                the site root) and calls the platform's
                                FrontendBuilder; prints what the bundle added
                                and shared
  frontend/                     the Dioxus crate: Cargo.toml, its own Cargo.lock
                                (committed), Dioxus.toml, index.html,
                                tailwind.css, assets/favicon.ico, src/
      src/main.rs               the application: the engine, the frame loop, the
                                router; the address switches ?rate= and
                                ?when-hidden=
      src/demo.rs               what the pages share: the engine and the frame
                                loop, loading a sound through the generated
                                client, the request loop of a stream
                                (TrackSource: which backend action), what
                                each page started and changed (PageAudio,
                                Playing, "Stop everything")
      src/web.rs, src/ui.rs     browser helpers; the few page pieces
      src/layout.rs, src/routes.rs
                                the navigation, the state line and "Stop
                                everything"
      src/pages/<page>.rs       one page per feature group
      src/selftest/             the self-test: mod.rs (the runner, the switches),
                                capture.rs (the recorder and the measurements),
                                checks_timeline.rs, checks_streams.rs,
                                checks_mix.rs, checks_page.rs (the looping
                                buzz, the analysis sources, a raw stream's
                                stop), checks_cuts.rs (every cut and return
                                measured for a click), checks_sync.rs (beat
                                timing against clicks at known times, the
                                offset's glide), checks_fixes.rs (the prompt
                                hook and pulled source, smooth positions and
                                distortion, stop_all and the timeline holds,
                                a muted group)
      src/generated/, platform/, .cargo/, assets/generated/, target/
                                BUILD OUTPUT (each ignores itself)


BUILDING AND RUNNING THE SAMPLE
===============================
What must be installed (the build program checks and tells you; it installs
nothing): the .NET 10 SDK; Rust with the WebAssembly target
(`rustup target add wasm32-unknown-unknown`).

From samples/AudioDemo:

    dotnet run --project build/AudioDemo.BuildFrontend -- check
    dotnet run --project build/AudioDemo.BuildFrontend -- generate
    dotnet run --project build/AudioDemo.BuildFrontend -- build
    dotnet run --project build/AudioDemo.BuildFrontend -- run
        (build and run also with --debug)
    dotnet run --project build/AudioDemo.BuildFrontend -- serve

`run` starts the backend at http://localhost:5230/ (Ctrl+C stops it). The
backend alone, on the last build, from backend/AudioDemo.Api (its folder is
the content root, where frontend-built/ is):

    dotnet run -c Release --no-launch-profile --urls http://localhost:5230

Restart the backend after a new build of the frontend: it reads the manifest
once, when it starts. The backend alone builds with plain dotnet
(`dotnet build AudioDemo.slnx`; `dotnet test --solution AudioDemo.slnx` runs
the sound-files tests).

A FRESH CLONE: the frontend does not compile until `generate` has written
src/generated, platform/, .cargo/ and assets/generated/.

A NEW AUDIO PACKAGE AT AN UNCHANGED CRATE VERSION: cargo does not compile a
vendored crate again at a name and version it has built (see the repository
root's maintainer file, THE CRATES ARCHIVE): delete the codebrix-audio entries
of frontend/target (the folders named codebrix-audio-* and codebrix-audio
below target/wasm32-unknown-unknown/*/build/ and .fingerprint/) before the next
build.


THE SELF-TEST
=============
The page /self-test runs every check of the engine without a person when the
address carries ?selftest (or by its button), writes one PASS or FAIL line per
check - with what was measured - into the page and the browser's console, and
ends with the page's title "DONE n passed, m failed". A full run takes about
five minutes and plays sound. What it hears comes from a recorder on the
engine's output (the browser's script processor node, fed through
AudioEngine::connect_output), which places every recorded sample by a PILOT
recorded beside the sound (a third channel: a sawtooth started at an exact
audio-context sample, whose value says which context sample each recorded
sample is, modulo its period of 65536 samples) and checks it once with a
reference click it starts itself at an exact sample: start times, joins between scheduled
stream pieces (also at rates 2 and 0.5), seams at loop wraps, levels of groups,
fades and pans, positions and effects are measured on what the browser played;
every way the engine cuts sound is measured as the largest sample-to-sample
step against a steady tone's own (no cut may exceed twice it); beats are
measured against the ticks of the click tracks at known times (each tick 30 ms
of 1 kHz: a 4 ms burst after silence was swallowed by a wireless headset; the
stamp lies where the decoded tick begins - the Ogg/Vorbis encoder's pre-echo,
up to 4.5 ms before the tick's own sample, never after it - and the flag never
before the stamp; the ticks' onsets are found above 0.15, 2 samples after the
tick's own), and the offset's glide
against the audio clock (it moves the time pictures are told by exactly the
offset, no sound, no seek). The recorder runs on the page's main thread: it
cannot judge sound while the page is hidden (throttled).
WHY THE PILOT: a block's playback time (AudioProcessingEvent.playbackTime) is
NOT where the block belongs. Chrome computes it when the page handles the
event, from the context's sample counter at that moment, so it lies a render
quantum (128 samples) or several off whenever the page handles a block late -
for stretches of time, now and then (measured: a long stream's clicks read 128
samples late for its first seconds, then right). The playback time only picks
the pilot's period. The page also misses blocks now and then (many in a
context the browser resamples, &rate=44100); blocks it never got, got twice,
or whose pilot does not run through them in order are left out and counted,
and the end of the run reports them with how far the playback times were off
("recorder during the run"). Some checks (pause and resume) still measure
against reference clicks started straight on the context in the same
recording, which needs neither. TWO CLOCK READS ARE NOT ONE MOMENT: the
engine's now() and a stream's position() each read the clocks, and the
browser's performance clock moves in steps (a tenth of a millisecond in
Chrome, about 5 samples at 48 kHz), so a check that relates the two reads them
until now() is the same before and after position(). A CLICK'S ONSET NEEDS
ITS QUIET RECORDED: a recording begins at any moment, also inside a tick, and
its first sample above the threshold is then no onset; the first onset of a
recording counts only after 100 recorded quiet samples (capture::onsets).

HOW THE SAMPLE READS ITS TRACKS: a seekable track is read in bounded ranged
reads (the crate's default; the check "read in bounded parts" counts them in
the backend's request log). The deliberately slow action (api/tracks/slow,
for the underrun checks and the Streaming page) sends only its DOWNLOADS
slowly, its ranged reads at once, so demo.rs opens its streams with
open-ended downloads (SequentialReads::OpenEnded) - otherwise it would not be
slow.

The page's own address switches (read at start-up, any page): ?rate=44100
(the context's rate), ?when-hidden=keep-playing, ?glide=0 (positions and
glided effect parameters change at once - the comparison for the smoothness
check), ?log-beats (the Analysis page writes each measured beat to the
console).

Its switches (after ?selftest):
  &quick              the long stream 30 s instead of 130 s
  &only=a,b           only the checks whose names begin so
  &rate=44100         the audio context at 44.1 kHz (the 48 kHz files through
                      the crate's resampler)
  &click              audio may not start by itself: the page checks what
                      happens before the first action, then asks for a click
                      (writes "ACTION click" to the console) and waits
  &hide               also the page-hidden check: the page asks for another tab
                      in front ("ACTION hide"), then for itself again
                      ("ACTION show"); with &when-hidden=keep-playing the sound
                      must go on while hidden

BY HAND, IN A BROWSER: open http://localhost:5230/self-test?selftest (Chrome
lets a page start sound without a click only with its autoplay switch: start
it with --autoplay-policy=no-user-gesture-required, or add &click and click on
the page when asked). For &hide, switch to another tab when the page says
"ACTION hide" in the console and back at "ACTION show".

HEADLESS (how the sample was proven): start Chrome headless with a temporary
profile and the debugging port, then read the title:

    google-chrome --headless=new --remote-debugging-port=9334 \
        --user-data-dir=<an empty folder> --autoplay-policy=no-user-gesture-required \
        "http://127.0.0.1:5230/self-test?selftest"
    curl -s http://127.0.0.1:9334/json/list      # "title": "DONE n passed, m failed"

The console lines come with Chrome's --enable-logging=stderr. The &click and
&hide runs need a driver that answers the ACTION lines over the debugging
protocol (Input.dispatchMouseEvent for the click; Target.createTarget /
Target.activateTarget for another tab in front); such a driver is a
maintainer's tool kept outside the repository.

What the self-test cannot judge (LISTENING): how it SOUNDS - the realism of the
positions, the quality of the effects, the feel of sync with a picture. Those
are for a person, by ear, on the sample's pages.


THE PACKAGES
============
The build program references CodeBrix.WebPlatform.FrontendBuilder (and the
host-tools package of the machine) at one platform version, and
CodeBrix.WebPlatform.Audio at a version that pins that platform version; the
backend references CodeBrix.WebPlatform.Backend at the same platform version.
The versions are in AudioDemo.BuildFrontend.csproj (WebPlatformPackageVersion,
AudioPackageVersion) and AudioDemo.Api.csproj (WebPlatformPackageVersion). All
of them are published packages, from nuget.org only: there is no local package
feed (no nuget.config, no folder of local .nupkg files, no
RestoreAdditionalProjectSources). Set a version only once nuget.org serves it.


GIT
===
Commit the frontend's Cargo.lock. Everything the build writes ignores itself
(each build-output folder holds its own .gitignore); the root .gitignore
covers bin/ and obj/.


CODING CONVENTIONS
==================
C#: as the repository root's maintainer file says (no nullable annotations, no
implicit usings, file-scoped namespaces, XML doc comments on everything
public). Rust: doc comments on every item; Tailwind classes only for styling.


================================================================================
END OF MAINTAINER-README
================================================================================
