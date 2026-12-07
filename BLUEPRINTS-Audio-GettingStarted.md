# CodeBrix.WebPlatform.Audio Blueprints: Getting started with sound

These recipes cover everything an application with sound does once, before and
around its first note: the build program registering the audio crate bundle,
referencing the Audio package and writing the site's notices; the frontend's
Cargo.toml naming `codebrix-audio`; one `AudioEngine` made at start-up, with a
plain page for a browser that offers no audio; the engine driven from the
application's own frame loop with `tick`; and the browser's rule that sound
starts only after a user action, with what happens to everything asked for
before it. They come from the AudioDemo sample, whose pages share one engine.

The rest of the file is about living with that shared engine: each page tracks
what it starts and stops it when it is left, keeps an undo for every shared
setting it changes, and shows what is playing and why something is silent; one
button stops everything the engine holds; every cut of sound is de-clicked; and
the engine rides out the browser interrupting the audio. Several subjects
appear twice on purpose: once as the feature a page uses, and once as the rule
the sample's in-page self-test proves, with the check that proves it. The two
recipes sit next to each other and point at each other.

Reach for this file when you are adding sound to an application for the first
time, when sound plays on after a page is left or a page inherits another's
settings, or when you need to know why nothing is heard.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Register the audio crate bundle in the build program before anything is materialized](#register-the-audio-crate-bundle-in-the-build-program-before-anything-is-materialized)
- [Reference the Audio package from the build program at a version that pins the platform's](#reference-the-audio-package-from-the-build-program-at-a-version-that-pins-the-platforms)
- [Print which crates a bundle added and which it shared after materializing](#print-which-crates-a-bundle-added-and-which-it-shared-after-materializing)
- [Write the site's notices with the platform's and the audio crates' notices after every build](#write-the-sites-notices-with-the-platforms-and-the-audio-crates-notices-after-every-build)
- [Name codebrix-audio in the frontend's Cargo.toml, and web-sys only for the features you call yourself](#name-codebrix-audio-in-the-frontends-cargotoml-and-web-sys-only-for-the-features-you-call-yourself)
- [Make one audio engine at start-up, and show a plain page when the browser offers no audio](#make-one-audio-engine-at-start-up-and-show-a-plain-page-when-the-browser-offers-no-audio)
- [Turn the page's address switches into engine options](#turn-the-pages-address-switches-into-engine-options)
- [Drive the engine from the application's own frame loop](#drive-the-engine-from-the-applications-own-frame-loop)
- [Start the audio from the first user action, and offer a button that does it](#start-the-audio-from-the-first-user-action-and-offer-a-button-that-does-it)
- [Let audio start on the first user action and know what happens before it](#let-audio-start-on-the-first-user-action-and-know-what-happens-before-it)
- [Track what each page starts, and stop it when the page is left](#track-what-each-page-starts-and-stop-it-when-the-page-is-left)
- [Keep an undo for every shared setting a page changes](#keep-an-undo-for-every-shared-setting-a-page-changes)
- [Show the engine's events as they happen](#show-the-engines-events-as-they-happen)
- [Show what is playing and the mix on every page](#show-what-is-playing-and-the-mix-on-every-page)
- [Find out why something is silent](#find-out-why-something-is-silent)
- [Stop everything the engine holds, and reset the pages' own controls](#stop-everything-the-engine-holds-and-reset-the-pages-own-controls)
- [Stop everything at once, timeline holds included](#stop-everything-at-once-timeline-holds-included)
- [Cut and bring back sound without a click](#cut-and-bring-back-sound-without-a-click)
- [Survive the browser interrupting the audio](#survive-the-browser-interrupting-the-audio)

## Related blueprints

- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - the next step: loading effects from the backend and playing them at exact times
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - the shared timeline the engine drives, and pictures kept in step with it
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - music and other long tracks, streamed from the backend
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the in-page self-test whose checks prove the rules in these files
- [BLUEPRINTS-ApplicationAndBuild.md](BLUEPRINTS-ApplicationAndBuild.md) - the sample's backend, build program and frontend structure beyond sound
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - what the sample does not demonstrate yet

---

## Adding the audio crates to the build

### Register the audio crate bundle in the build program before anything is materialized

**Also seen in.** The AGENT-README's COMPLETE EXAMPLES (same order); `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo` and the samples of CodeBrix.WebPlatform.GameEngine register their own bundles the same way.

**When you want this.** Your frontend plays sound through `codebrix-audio`. The
crate comes inside the CodeBrix.WebPlatform.Audio package as a crate bundle,
and cargo finds it only when the build program has registered that bundle
before the frontend is materialized. Without the call, the frontend's
`codebrix-audio` dependency is "no matching package".

**The shape.** The build program references the Audio package (only the build
program does: the package copies its `audio-crates/` folder beside the program).
`AudioCrates.Register()` is the first thing `Main` does, before the
`PlatformFrontend` is made and before any command that materializes (generate,
build, run, serve). Registering only records the bundle; the archive is read when
the build needs it.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
        // The crate bundle: registered BEFORE anything is materialized, or the frontend's dependency on
        // codebrix-audio is "no matching package".
        AudioCrates.Register();
```

The `using` the call needs:

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
using CodeBrix.WebPlatform.Audio;
using CodeBrix.WebPlatform.FrontendBuilder;
using CodeBrix.WebPlatform.FrontendBuilder.Crates;
using CodeBrix.WebPlatform.FrontendBuilder.Prerequisites;
```

**Watch for.**
- Calling `Register()` after `MaterializeAsync`, or not at all: cargo reports
  "no matching package" for `codebrix-audio`.
- Referencing the package from the backend instead of the build program:
  `Register()` and `ReadNotices()` look for `audio-crates/` beside the running
  build program.
- The namespace is `CodeBrix.WebPlatform.Audio`: the licence suffix of the
  package identifier is not part of it.
- Registering a second bundle named "audio" (another package, or another
  version of this one) throws `InvalidOperationException`; calling `Register()`
  twice changes nothing.

**See also.** AGENT-README, THE BUILD PROGRAM SIDE; CORE API REFERENCE
(`AudioCrates`).

### Reference the Audio package from the build program at a version that pins the platform's

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo` (its build program, with the WebGpu packages) and the samples of CodeBrix.WebPlatform.GameEngine.

**When you want this.** Setting up the build program's project file for an
application with sound. The Audio package depends on CodeBrix.WebPlatform.Core
at exactly one platform version; the FrontendBuilder must be that same version,
or NuGet reports a version conflict at restore.

**The shape.** One property for every CodeBrix.WebPlatform package (the backend's
project file carries the same one), a second for the Audio package, and the
host-tools package of the machine the build runs on (dx and wasm-bindgen), one
item group per OS and architecture. The application's own project file is the
source of truth for the versions.

**Code.**

```xml
<!-- Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/AudioDemo.BuildFrontend.csproj -->
  <PropertyGroup>
    <!--
      ONE version for every CodeBrix.WebPlatform package (the same as in the backend's project file), and the version
      of this repository's package. ...
    -->
    <WebPlatformPackageVersion>...</WebPlatformPackageVersion>
    <AudioPackageVersion>...</AudioPackageVersion>
  </PropertyGroup>

  <ItemGroup>
    <!--
      CodeBrix.WebPlatform.FrontendBuilder brings Core, BackendMapper, WasmShrink (wasm-opt), CodeBrix.LibGit2 and
      CodeBrix.RustTools with it, and copies the platform's crates beside this program (frontend-crates/).
    -->
    <PackageReference Include="CodeBrix.WebPlatform.FrontendBuilder..." Version="$(WebPlatformPackageVersion)" />
    <!--
      The audio crates (codebrix-audio, lewton, ogg and the browser binding crates at the platform's versions) as a
      crate bundle: the package copies audio-crates/ (the archive and its notices) beside this program, and Program
      registers the bundle before materializing.
    -->
    <PackageReference Include="CodeBrix.WebPlatform.Audio..." Version="$(AudioPackageVersion)" />
  </ItemGroup>

  <!--
    dx and wasm-bindgen: the host-tools package of the machine this program is built and run on. All five are named,
    each only on its own platform; the package copies its programs beside this program (frontend-tools/<rid>/).
  -->
  <ItemGroup Condition="$([MSBuild]::IsOSPlatform('Linux')) And '$([System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture)' == 'X64'">
    <PackageReference Include="CodeBrix.WebPlatform.FrontendBuilder.LinuxX64..." Version="$(WebPlatformPackageVersion)" />
  </ItemGroup>
  <!-- ... the same for LinuxArm64, WindowsX64, MacOSArm64 and MacOSX64 ... -->
```

**Watch for.**
- The backend and the frontend do not reference the Audio package; only the
  build program does.
- The sample takes the package as a PACKAGE, never as a project reference into
  the repository's `src/`: it consumes it exactly as any application does.

**See also.** AGENT-README, INSTALLATION and MINIMUM VIABLE PROJECT TEMPLATE.

### Print which crates a bundle added and which it shared after materializing

**Also seen in.** The AGENT-README's "See which crates the bundle added".

**When you want this.** You want the build output to say what the audio bundle
brought into the frontend's vendor folder: the crates it added (codebrix-audio,
lewton, ogg) and the ones the platform already carries identically, of which one
copy is kept (the browser binding crates).

**The shape.** `MaterializeAsync` returns a result whose `CrateBundles` holds one
outcome per registered bundle, with `Name`, `Origin`, `AddedCrates` and
`SharedCrates`. The sample's `generate`, `build`, `run` and `serve` commands all
go through this one method.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    private static async Task MaterializeAsync(PlatformFrontend frontend, CancellationToken cancellationToken)
    {
        var materialized = await frontend.MaterializeAsync(cancellationToken);
        // What the crate bundle brought: the crates it added to the vendor folder, and the ones the platform already
        // carried identically, of which one copy is kept.
        foreach (var bundle in materialized.CrateBundles)
        {
            Console.WriteLine($"  crate bundle \"{bundle.Name}\" from {bundle.Origin}: {bundle.AddedCrates.Count} crates added, {bundle.SharedCrates.Count} shared");
            Console.WriteLine("    added:  " + string.Join(", ", bundle.AddedCrates));
            Console.WriteLine("    shared: " + string.Join(", ", bundle.SharedCrates));
        }
    }
```

**See also.** AGENT-README, THE BUILD PROGRAM SIDE (step 3).

### Write the site's notices with the platform's and the audio crates' notices after every build

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo` (its build program puts the sample's own notices file first).

**When you want this.** The audio crates are compiled into your WebAssembly, so
their third-party notices belong with the site; the platform's notices do not
cover them. Writing the file after every build keeps it next to the built
frontend in the backend's `frontend-built/` folder.

**The shape.** After `BuildAsync`, `PlatformFrontend.WriteBuiltFile` writes
`THIRD-PARTY-NOTICES.txt` beside the built site (with its compressed copies),
from `PlatformCrates.ReadNotices()` and `AudioCrates.ReadNotices()` joined with
blank lines. AudioDemo has no notices of its own to put first: its sound files
are its own work.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    /// <summary>
    /// Builds the application into the backend project's frontend-built folder, and writes the site's notices file
    /// beside it (PlatformFrontend.WriteBuiltFile, with its compressed copies): the platform's crates and the audio
    /// crates are compiled into the application's WebAssembly. The sample's sound files are its own work (Apache-2.0,
    /// see backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt) and need no notice.
    /// </summary>
    private static async Task BuildAsync(PlatformFrontend frontend, string root, FrontendConfiguration configuration, CancellationToken cancellationToken)
    {
        await MaterializeAsync(frontend, cancellationToken);
        var backendDirectory = Path.GetDirectoryName(BackendProject(root));
        var built = await frontend.BuildAsync(configuration, backendDirectory, cancellationToken);
        frontend.WriteBuiltFile(backendDirectory, "THIRD-PARTY-NOTICES.txt", PlatformCrates.ReadNotices() + "\n\n\n" + AudioCrates.ReadNotices(), configuration, cancellationToken);
        Console.WriteLine($"  built {built.BuiltFileCount} files into {built.BuiltApplicationDirectory}");
        foreach (var warning in built.CompilerWarnings)
        {
            Console.WriteLine("  COMPILER WARNING: " + warning);
        }
    }
```

**Watch for.**
- An application with its own notices file puts it first, then the platform's,
  then the audio crates' (AGENT-README, NOTICES FOR A BUILT SITE).
- `AudioCrates.ReadNotices()` throws `FileNotFoundException`, with what to do,
  when the notices are not beside the build program.

### Name codebrix-audio in the frontend's Cargo.toml, and web-sys only for the features you call yourself

**When you want this.** Setting up the frontend crate. The frontend names
`codebrix-audio` and nothing else for sound: lewton, ogg and the platform's
types crate are resolved by the platform's build. It names web-sys (at the
platform's version) only because it calls browser APIs itself - here the page's
address, timers and animation frames, local storage, and the self-test's
recorder nodes.

**The shape.** The shared crate by path (written into `platform/` by the build
program), dioxus with the features the sample uses, the audio crate by its
version in the package's archive, the binding crates at the platform's versions.
The project file is the source of truth for the versions.

**Code.**

```toml
# Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/Cargo.toml
[dependencies]
# The platform's shared crate (the one set-up call, REST transport), written into `platform/` by the build program;
# the generated client code (src/generated) uses it.
codebrix-webplatform = { path = "platform/codebrix-webplatform" }
dioxus = { version = "...", default-features = false, features = ["minimal", "web", "router", "document", "mounted", "asset"] }
serde = { version = "...", features = ["derive"] }
serde_json = "..."
# The audio engine, from the CodeBrix.WebPlatform.Audio package's crate bundle (the build program registers it).
codebrix-audio = "..."
# The browser bindings, at the versions the platform's crate set carries: the page's address (query switches), the
# timers and animation frames the pages wait on, and - for the self-test only - the audio context's own nodes that
# record what the engine plays (a script processor, fed the sound and a pilot through a channel splitter and merger)
# and the reference sounds it is compared with; the browser's local storage keeps the calibration offset across
# visits.
web-sys = { version = "...", features = ["AudioBuffer", "AudioBufferSourceNode", "AudioContext", "AudioDestinationNode", "AudioNode", "AudioParam", "AudioProcessingEvent", "AudioScheduledSourceNode", "BaseAudioContext", "ChannelCountMode", "ChannelMergerNode", "ChannelSplitterNode", "Document", "Element", "GainNode", "HtmlElement", "Location", "Performance", "ScriptProcessorNode", "Storage", "Window", "console"] }
js-sys = "..."
wasm-bindgen = "..."
wasm-bindgen-futures = "..."
```

**Watch for.**
- Never `--cfg=web_sys_unstable_apis`: the platform's web-sys has its additive
  declarations released, so naming the feature is all it takes.
- Do not name `codebrix-webplatform-types` by path or edit the patch in
  `.cargo/config.toml`: both are the platform's build output.
- A new package version with a new crate version: a Cargo.lock without the
  platform's marker comment makes the build refuse with the exact
  `cargo update --offline -p codebrix-audio` command to run (AGENT-README).
- Commit the frontend's Cargo.lock (MAINTAINER-README, GIT).

## Making and driving the engine

### Make one audio engine at start-up, and show a plain page when the browser offers no audio

**When you want this.** Every application with sound. The engine is made once per
page, at start-up; making it needs no user action. It registers itself as the
platform's clock and sound providers and attaches the listeners that start the
audio at the first click, tap or key. When the browser offers no audio at all,
`AudioEngine::new` returns an error, and the application should say so instead of
drawing pages that would fail.

**The shape.** The root component makes the engine in `use_hook` (once), keeps the
`Result` as text, and draws the router only for `Ok`; otherwise a single page with
the error. The shared `Demo` value is `Option<Demo>` in context (None when there
is no engine), and the frame loop is spawned only when there is one.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
#[component]
fn App() -> Element {
    // The platform's REST client, set up for this backend, on the first render.
    use_hook(generated::configure_platform);
    let made = use_hook(|| AudioEngine::new(engine_options()).map_err(|e| e.to_string()));
    let frame = use_signal(|| 0u64);
    let update_ms = use_signal(|| 0.0f64);
    let update_max_ms = use_signal(|| 0.0f64);
    let events = use_signal(Vec::<String>::new);
    let log = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
    let slow_updates = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
    let playing = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(demo::Playing::default())));
    let stopped_all = use_signal(|| 0u64);
    let offset_ms = use_signal(|| if web::query_flag("selftest") { 0 } else { demo::saved_offset_ms() });
    let output_delay = use_signal(codebrix_audio::browser::OutputDelay::default);
    let demo = made.as_ref().ok().map(|engine| Demo { engine: engine.clone(), frame, update_ms, update_max_ms, events, log: log.clone(), slow_updates: slow_updates.clone(), playing: playing.clone(), stopped_all, offset_ms, output_delay });
    use_context_provider(|| demo.clone());
    use_hook(|| {
        if let Some(demo) = demo.clone() {
            spawn(demo.run_frames());
        }
    });
    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }
        document::Link { rel: "icon", r#type: "image/x-icon", href: FAVICON }
        match made {
            Ok(_) => rsx! { Router::<Route> {} },
            Err(error) => rsx! {
                main { class: "mx-auto max-w-3xl p-6",
                    h1 { class: "text-2xl font-semibold", "AudioDemo" }
                    p { class: "mt-4 text-red-700", "This browser offers no audio: {error}" }
                }
            },
        }
    }
}
```

**Watch for.**
- ONE engine per page (MAINTAINER-README, THE RULES). Clones of `AudioEngine` are
  cheap handles to the same engine.
- Making the engine starts no frame loop: something must drive it every frame
  (see "Drive the engine from the application's own frame loop").
- The platform's REST client is configured in the same root component, on the
  first render, before any request (`generated::configure_platform`).

**See also.** AGENT-README, THE ENGINE.

### Turn the page's address switches into engine options

**When you want this.** You want to try the engine in other configurations
without rebuilding: another audio-context sample rate, sound that keeps playing
while the page is hidden, glided parameters switched off, or a calibration offset
remembered from the last visit.

**The shape.** `EngineOptions::default()` has every field set; a function reads
the switches once and changes only what was asked for. The options go to
`AudioEngine::new`.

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
    // The calibration offset kept from the last visit, in use from the start (no glide). The self-test starts
    // from none, whatever was kept.
    if !web::query_flag("selftest") {
        options.application_offset = demo::saved_offset_ms() as f64 / 1000.0;
    }
    // ?glide=0: positions and glided effect parameters change at once, for comparison.
    if let Some(glide) = web::query_value("glide").and_then(|v| v.parse::<f64>().ok()) {
        options.glide = glide.max(0.0);
    }
    options
}
```

The switches the module documents:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
//! frame loop calls its update every frame. Address switches, read once at start-up:
//!   ?rate=44100                   the audio context at that sample rate (default: the device's own);
//!   ?when-hidden=keep-playing     sound goes on while the page is hidden (default: it pauses with the picture);
//!   ?glide=0                      positions and glided effect parameters change at once (default: over a frame);
//!   ?selftest                     the self-test page runs by itself (see selftest/mod.rs for its own switches).
```

**Watch for.**
- `sample_rate: None` (the device's own) is the recommended setting; `?rate=44100`
  sends the 48 kHz files through the crate's resampler.
- `options.application_offset` set at creation is in use from the start (no
  glide); later changes go through `set_application_offset` and glide.
- `glide` is how long a glided position or effect parameter takes to reach its
  new value (one frame, 1/60 s, by default); 0 changes them at once.

### Drive the engine from the application's own frame loop

**When you want this.** The engine must be updated once per animation frame: it
moves the timeline on, decodes streams in thin slices within its budget, schedules
what is due, lets go of what has played and builds analysis. An application with
its own frame loop drives it from there; one with none can let the engine run its
own (`run_frame_loop()`, keeping the handle).

**The shape.** A future spawned once at start-up waits for each animation frame
(the requestAnimationFrame timestamp), calls the engine's `tick` with it, times
the call, takes the engine's events into a short text history and a full log,
and bumps a frame counter that the pages read so that they redraw every frame.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
impl Demo {
    /// The frame loop: every animation frame, the engine's tick (timed), then the pages. Runs for as long as the
    /// application does; while the page is hidden the browser draws no frames and the loop waits.
    pub async fn run_frames(self) {
        let mut demo = self;
        loop {
            let timestamp = web::next_frame().await;
            let started = web::now_ms();
            demo.engine.tick(timestamp);
            let took = web::now_ms() - started;
            demo.update_ms.set(took);
            if took > 8.0 {
                demo.slow_updates.borrow_mut().push((started, took));
            }
            if took > *demo.update_max_ms.peek() {
                demo.update_max_ms.set(took);
            }
            let events = demo.engine.take_events();
            if !events.is_empty() {
                let now = demo.engine.now();
                let mut list = demo.events.write();
                for event in events {
                    list.push(format!("{now:.3} {event:?}"));
                    demo.log.borrow_mut().push((now, event));
                }
                let excess = list.len().saturating_sub(12);
                list.drain(..excess);
            }
            *demo.frame.write() += 1;
        }
    }
}
```

The animation-frame and timer futures it waits on (Rust only, through web-sys and
js-sys):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
/// Waits for the next animation frame and gives its timestamp (milliseconds, the performance.now() scale). While the
/// page is hidden the browser draws no frames, so this waits until it is visible again.
pub async fn next_frame() -> f64 {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let _ = window().request_animation_frame(&resolve);
    });
    JsFuture::from(promise).await.ok().and_then(|v| v.as_f64()).unwrap_or_else(now_ms)
}

/// Waits `milliseconds` (a timer; it runs while the page is hidden, at the browser's slower pace).
pub async fn sleep_ms(milliseconds: f64) {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds.max(0.0) as i32);
    });
    let _ = JsFuture::from(promise).await;
}
```

**Watch for.**
- ONE loop: never `run_frame_loop()` beside an application loop that updates the
  engine; every frame would update it twice.
- `engine.tick(timestamp_ms)` is the call the AGENT-README recommends for an
  application's own loop: the engine's update, skipped (it returns false) when
  the engine is busy (a call from inside one of its own callbacks, where
  `update()` would panic) or closed.
- Call it early in the frame, before the picture asks for the frame's time
  (`time_at_frame`, or the platform's clock provider).
- While the page is hidden the browser draws no frames and the loop waits; the
  engine does what the hidden page needs by itself.

**See also.** AGENT-README, DRIVING THE ENGINE FROM THE APPLICATION'S OWN FRAME
LOOP; "Draw from time_at_frame, never from the raw audio clock" in
BLUEPRINTS-Audio-TimelineTimingAndSync.md.

## The first user action

### Start the audio from the first user action, and offer a button that does it

**When you want this.** Always. Browsers let a page make sound only after a user
action. Until then `status()` is `NotStarted`, the timeline runs on frame time
and nothing sounds. The engine starts the audio itself at the first click, tap or
key anywhere on the page; a button that calls `engine.start()` inside its own
handler makes the step visible.

**The shape.** The layout's state line shows `status()` on every page and a
"Start audio" button while `audio_started()` is false. When audio starts, the
`AudioStarted` event follows and the audio clock takes over the timeline from the
same value, without a jump.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
                    if !engine.audio_started() {
                        button {
                            id: "start-audio",
                            class: "rounded bg-indigo-600 px-3 py-1 font-sans text-white hover:bg-indigo-500",
                            onclick: move |_| start.start(),
                            "Start audio"
                        }
                    }
```

The Start page's read-out of the audio's state:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
        Panel { title: "The audio's state",
            p { class: READOUT, id: "home-status", "status: {engine.status():?}   started: {engine.audio_started()}   context sample rate: {engine.sample_rate()} Hz" }
            p { class: READOUT, "time as heard: {clock(engine.now())}   output delay taken off: {engine.output_delay() * 1000.0:.1} ms" }
            p { class: READOUT, "the platform's clock provider: {provider_now}   sound provider: {sound_provider}" }
```

What the Start page tells the user:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
        PageHead { title: "Sound for a CodeBrix.WebPlatform page",
            p {
                "Every page of this sample uses the one audio engine of codebrix-audio. Browsers let a page make sound "
                "only after a click, tap or key: until then the engine says NotStarted and the timeline runs on frame "
                "time. The first click anywhere on the page (or the Start audio button above) starts the audio, and the "
                "audio clock takes over the timeline from the same value, without a jump."
            }
        }
```

**Watch for.**
- What is asked for before the first action: one-off sounds whose time has passed
  by then are dropped (`SoundDropped` event); loops, and streams that begin when
  ready, begin when audio starts; a stream placed at a timeline time keeps its
  place (AGENT-README, Starting the audio).
- A page opened with the browser's autoplay policy relaxed starts at once.
- `start()` must be called from a user action handler; it does nothing once
  audio runs.

**See also.** "Let audio start on the first user action and know what happens
before it".

### Let audio start on the first user action and know what happens before it

**When you want this.** Browsers let a page make sound only after a user
action. Your application asks for sounds, loops and music as soon as it loads,
and you need to know which of them survive until the first click.

**The shape.** Making the engine needs no user action; it attaches listeners
that start the audio at the first click, tap or key (or call `engine.start()`
in your own handler). Until then `status()` is `NotStarted` and the timeline
runs on frame time. When audio starts, the audio clock takes over from the same
value (no jump) and `EngineEvent::AudioStarted` is reported. A one-off whose
time has passed is dropped (`SoundDropped`); a loop and a stream that begins
when ready begin then. Decoding works before the start (the context is
suspended, not closed).

**Code.** The check asks for all three before the click, measures the
timeline on frame time, asks its driver for a real click, and then measures
the hand-over frame by frame:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    let status_before = engine.status();
    let log_start = ctx.log_len();
    // Decoding before audio starts works (the context is suspended, not closed).
    ensure_effect(engine, "tick", "tick.flac", SoundOptions::default()).await?;
    let rate = engine.sample_rate();
    let tone: Vec<f32> = (0..(rate as usize / 2)).map(|i| (i as f32 * 300.0 * std::f32::consts::TAU / rate).sin() * 0.2).collect();
    engine.add_samples("pre-loop", SampleBlock::new(rate as u32, vec![tone]).map_err(|e| e.to_string())?, SoundOptions { looping: SoundLoop::Whole, ..SoundOptions::default() }).map_err(|e| e.to_string())?;
    let late = engine.play("tick", engine.now()).map_err(|e| e.to_string())?;
    let looped = engine.play_with("pre-loop", engine.now(), PlayOptions { volume: Some(0.3), ..PlayOptions::default() }).map_err(|e| e.to_string())?;
    let stream = open(engine, "pre-stream", TrackSource::Seekable("ambient.ogg".to_string()), StreamOptions { volume: 0.3, ..StreamOptions::default() })?;
    let (readings, going) = sample_frames(engine);
    let t0 = engine.now();
    web::sleep_ms(1000.0).await;
    let ran_on_frames = engine.now() - t0;
    let status_waiting = engine.status();
    web::console_log("ACTION click");
    let started = wait_for(15.0, || engine.audio_started()).await;
    web::sleep_ms(1000.0).await;
    *going.borrow_mut() = false;
    let mut problems = Vec::new();
    if status_before != AudioStatus::NotStarted || status_waiting != AudioStatus::NotStarted {
        problems.push(format!("status before the click {status_before:?} / {status_waiting:?}, not NotStarted"));
    }
    if !(0.9..1.2).contains(&ran_on_frames) {
        problems.push(format!("the timeline ran {ran_on_frames:.3} s on frame time in 1 s"));
    }
    if !started {
        return Err(format!("audio never started after the click: {:?}", engine.status()));
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    // The hand-over: frame to frame, the time for each frame advances with the frame timestamps (no jump).
    let r = readings.borrow();
    let mut worst = (0.0f64, 0.0f64);
    for pair in r.windows(2) {
        let step = (pair[1].at_frame - pair[0].at_frame) - (pair[1].timestamp - pair[0].timestamp) / 1000.0;
        if step.abs() > worst.0.abs() {
            worst = (step, pair[1].now);
        }
    }
    if worst.0.abs() > 0.004 {
        problems.push(format!("the time for a frame jumped by {:.1} ms at timeline {:.3} around the start", worst.0 * 1000.0, worst.1));
    }
    let events = ctx.events_since(log_start);
    if !events.contains(&EngineEvent::AudioStarted) {
        problems.push(format!("no AudioStarted event: {events:?}"));
    }
    if !events.iter().any(|e| matches!(e, EngineEvent::SoundDropped { name } if name == "tick")) {
        problems.push(format!("the one-off asked for before the start was not dropped: {events:?}"));
    }
    let looping = engine.is_playing(looped);
    if !looping {
        problems.push("the loop asked for before the start does not play".to_string());
    }
    let stream_ok = wait_playing(&stream, 5.0).await.is_ok();
    if !stream_ok {
        problems.push(format!("the stream opened before the start does not play: {:?}", stream.state()));
    }
    engine.stop(looped, engine.now());
    stream.close();
    let _ = engine.is_playing(late);
```

**Watch for.**
- A one-off sound asked for "now" before the click is gone for good: replay it
  from the `AudioStarted` event if it matters.
- A stream placed at a timeline time (`TrackStart::At`) keeps its place: music
  placed at 0 stays in step with a picture that ran before the click
  (AGENT-README, Starting the audio).
- Without `&click` the check only waits for audio to start by itself (the
  browser's autoplay switch) and reports the status.

**See also.** "Start the audio from the first user action, and offer a button
that does it".

## Several pages on one engine

### Track what each page starts, and stop it when the page is left

**When you want this.** Several pages share one engine. A stream keeps playing
when the application drops its handle (background music is commonly started and
left), so a page that is left without stopping what it started leaves sound
playing on the next page.

**The shape.** `PageAudio` is a page's way to the engine for what it STARTS:
`play`, `play_with`, `open_track` and `open_raw_stream` go through it and record
the handle with the page's name in the shared `Playing` list. `use_page_audio`
makes one per page and, through `use_drop`, stops what the page started (sounds
stopped now, streams closed, raw streams stopped) when the page unmounts.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// What the sample's pages have started and not yet stopped, each with the page that started it.
#[derive(Default)]
pub struct Playing {
    sounds: Vec<(&'static str, SoundId)>,
    streams: Vec<(&'static str, OggStream)>,
    raw_streams: Vec<(&'static str, RawStream)>,
}

impl Playing {
    /// Stops what `owner` started (everything when None) and forgets it. Sounds stop now (a copy still waiting
    /// for its time is dropped), streams are closed, raw streams stopped.
    fn stop(&mut self, engine: &AudioEngine, owner: Option<&str>) {
        let mine = |o: &str| owner.is_none_or(|owner| owner == o);
        let now = engine.now();
        for (o, id) in &self.sounds {
            if mine(o) {
                engine.stop(*id, now);
            }
        }
        for (o, stream) in &self.streams {
            if mine(o) {
                stream.close();
            }
        }
        for (o, stream) in &self.raw_streams {
            if mine(o) {
                stream.stop(now);
            }
        }
        self.sounds.retain(|(o, _)| !mine(o));
        self.streams.retain(|(o, _)| !mine(o));
        self.raw_streams.retain(|(o, _)| !mine(o));
    }

    /// Forgets everything held (after the engine's stop_all(), which stopped it).
    fn forget(&mut self) {
        self.sounds.clear();
        self.streams.clear();
        self.raw_streams.clear();
    }

    /// How many of the sounds, streams and raw streams the pages started are still playing (or waiting to).
    pub fn counts(&self, engine: &AudioEngine) -> (usize, usize, usize) {
        let live = |state: TrackState| !matches!(state, TrackState::Ended | TrackState::Failed);
        (
            self.sounds.iter().filter(|(_, id)| engine.is_playing(*id)).count(),
            self.streams.iter().filter(|(_, s)| live(s.state())).count(),
            self.raw_streams.iter().filter(|(_, s)| live(s.state())).count(),
        )
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// One page's way to the engine for what it STARTS (it is tracked) and what it CHANGES on the shared engine (an
/// undo is kept): when the page is left (unmounted) it stops the one and undoes the other, so that the next page
/// inherits neither sound nor settings. A cheap handle; clones share it.
#[derive(Clone)]
pub struct PageAudio {
    owner: &'static str,
    engine: AudioEngine,
    playing: Rc<RefCell<Playing>>,
    undo: Rc<RefCell<Vec<(&'static str, Box<dyn FnOnce(&AudioEngine)>)>>>,
}

impl PageAudio {
    /// The engine (for what is neither started nor changed: reading the time, analysis, loading).
    pub fn engine(&self) -> &AudioEngine {
        &self.engine
    }

    /// Plays a loaded sound (tracked: stopped when the page is left).
    pub fn play(&self, name: &str, at: f64) -> Result<SoundId, AudioError> {
        self.play_with(name, at, PlayOptions::default())
    }

    /// Plays a loaded sound with this copy's own settings (tracked).
    pub fn play_with(&self, name: &str, at: f64, options: PlayOptions) -> Result<SoundId, AudioError> {
        let id = self.engine.play_with(name, at, options)?;
        let mut playing = self.playing.borrow_mut();
        let engine = &self.engine;
        playing.sounds.retain(|(_, id)| engine.is_playing(*id));
        playing.sounds.push((self.owner, id));
        Ok(id)
    }

    /// Opens an Ogg/Vorbis stream on a backend track and starts its request loop (tracked: closed when the page is
    /// left).
    pub fn open_track(&self, name: &str, source: TrackSource, options: StreamOptions) -> Result<OggStream, String> {
        let stream = open_track(&self.engine, name, source, options)?;
        self.playing.borrow_mut().streams.push((self.owner, stream.clone()));
        Ok(stream)
    }

    /// Opens a raw stream of the page's own samples (tracked: stopped when the page is left).
    pub fn open_raw_stream(&self, name: &str, sample_rate: u32, channels: usize, options: StreamOptions) -> Result<RawStream, AudioError> {
        let stream = self.engine.open_raw_stream(name, sample_rate, channels, options)?;
        self.playing.borrow_mut().raw_streams.push((self.owner, stream.clone()));
        Ok(stream)
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    /// Stops what this page started (tracked), now.
    pub fn stop_mine(&self) {
        self.playing.borrow_mut().stop(&self.engine, Some(self.owner));
    }

    fn leave(&self) {
        self.stop_mine();
        let undo = std::mem::take(&mut *self.undo.borrow_mut());
        for (_, undo) in undo {
            undo(&self.engine);
        }
    }
}

/// The page's [`PageAudio`] (`owner`: the page's name): when the page is left, what it started stops and what it
/// changed is undone.
pub fn use_page_audio(owner: &'static str) -> PageAudio {
    let demo = use_demo();
    let page = use_hook(|| PageAudio { owner, engine: demo.engine.clone(), playing: demo.playing.clone(), undo: Rc::new(RefCell::new(Vec::new())) });
    let leaving = page.clone();
    use_drop(move || leaving.leave());
    page
}
```

A page takes one under its own name:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
    let page = use_page_audio("exact times");
    use_on_stop_everything(move || running.set(false));
```

**Watch for.**
- Reading the time, analysis and loading go straight to `page.engine()`: only what
  starts sound or changes shared settings is tracked.
- The AGENT-README's pitfall: "Losing a stream's handle ... the stream plays on.
  Fix: stop what a page started when it is left."

**See also.** "Stop everything at once, timeline holds included".

### Keep an undo for every shared setting a page changes

**When you want this.** A page changes something on the shared engine - a group's
volume or mute, the master volume, a group's effect chain, the listener, a sound's
options, the rate, the engine's pause - and the next page must not inherit it.

**The shape.** `on_leave(what, undo)` keeps the FIRST undo given for `what` (so it
restores the setting as it was before the page first changed it); `undo_now(what)`
runs and forgets it early (a "Resume" button undoing "Pause"); leaving the page
runs every undo still kept.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
    /// Keeps `undo` to run when the page is left, under `what`; only the FIRST undo given for `what` is kept (it
    /// restores the setting as it was before the page first changed it).
    pub fn on_leave(&self, what: &'static str, undo: impl FnOnce(&AudioEngine) + 'static) {
        let mut list = self.undo.borrow_mut();
        if !list.iter().any(|(w, _)| *w == what) {
            list.push((what, Box::new(undo)));
        }
    }

    /// Undoes `what` now (when kept) and forgets it.
    pub fn undo_now(&self, what: &str) {
        let taken = {
            let mut list = self.undo.borrow_mut();
            list.iter().position(|(w, _)| *w == what).map(|k| list.remove(k))
        };
        if let Some((_, undo)) = taken {
            undo(&self.engine);
        }
    }
```

Group volume and mute as they were, and the master back to 1:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/mixing.rs
/// Keeps, before the page first changes `group`, the undo that puts its volume and mute back as they were.
fn keep_group(page: &PageAudio, group: &'static str) {
    let before = page.engine().group(group);
    page.on_leave(group, move |engine: &AudioEngine| {
        let now = engine.now();
        let _ = engine.set_group_volume(group, ParamChange::Ramp { to: before.volume, duration: 0.02 }, now);
        let _ = engine.set_group_muted(group, before.muted, now);
    });
}

/// Keeps, before the page first changes the master volume, the undo that puts it back to 1.
fn keep_master(page: &PageAudio) {
    page.on_leave("master", |engine: &AudioEngine| {
        let _ = engine.set_master_volume(ParamChange::Ramp { to: 1.0, duration: 0.02 }, engine.now());
    });
}
```

The engine's pause undone on leave, or by Resume:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timeline.rs
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        // The engine's pause (the whole timeline): undone when the page is left.
                        pause.engine().pause();
                        pause.on_leave("pause", |engine| engine.resume());
                    },
                    "Pause"
                }
                button {
                    class: BUTTON_QUIET,
                    onclick: move |_| {
                        resume.undo_now("pause");
                        resume.engine().resume();
                    },
                    "Resume"
```

**Watch for.** A muted or faded-out group is lasting, shared state: it silences
what any other page plays in that group (AGENT-README, `mix_overview()`).

### Show the engine's events as they happen

**When you want this.** To see what the engine reports: audio started, interrupted
or resumed, the page hidden and shown, sounds dropped, streams that stopped
waiting.

**The shape.** `take_events()` returns the events since the last call; the frame
loop (see "Drive the engine from the application's own frame loop") stamps each
with `now()`, keeps the last twelve as text in a signal and every one in a log.
The Start page lists the text history, newest first.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/home.rs
        Panel { title: "The engine's events",
            for line in (demo.events)().iter().rev() {
                p { class: READOUT, "{line}" }
            }
        }
```

**Watch for.** `take_events()` empties the queue: call it from one place (here the
frame loop) and share the result.

### Show what is playing and the mix on every page

**When you want this.** "Why is this silent?" `playing()` lists every sound and
stream the engine holds - also those the application lost the handle of - with its
group, state, the gain it is heard at (its volume times its group's and the
master's, 0 while muted) and whether it holds the timeline; `mix_overview()` gives
the master's and every group's volume and mute.

**The shape.** The layout builds one summary line and one line per playing item
every frame, flags items that sound but are silenced by the mix, and shows them in
a `details` element under the state line.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
    let (sounds, streams, raw_streams) = demo.playing.borrow().counts(&engine);
    let offset_target = (demo.offset_ms)();
    let offset_in_use = engine.application_offset_in_use() * 1000.0;
    let playing = engine.playing();
    let holding = playing.iter().filter(|p| p.holds_timeline).count();
    let mix = engine.mix_overview();
    let groups: Vec<String> = mix.groups.iter().map(|(name, g)| format!("{name} {:.2}{}", g.volume, if g.muted { " MUTED" } else { "" })).collect();
    let lines: Vec<String> = playing
        .iter()
        .map(|p| {
            let kind = match p.kind {
                PlayingKind::Sound => "sound",
                PlayingKind::Stream => "stream",
                PlayingKind::RawStream => "raw stream",
            };
            let state = match &p.state {
                PlayingState::Stream(s) => format!("{s:?}"),
                other => format!("{other:?}"),
            };
            let silent = if p.heard_gain <= 0.0 && matches!(p.state, PlayingState::Sounding | PlayingState::Stream(_)) { " - SILENCED BY THE MIX (group or master at 0 or muted)" } else { "" };
            format!(
                "{} ({kind}, group {}) {state}, heard at {:.2}{}{silent}",
                p.name,
                p.group.as_deref().unwrap_or("-"),
                p.heard_gain,
                if p.holds_timeline { ", HOLDS THE TIMELINE" } else { "" }
            )
        })
        .collect();
    let summary = format!(
        "what is playing: {}{}   master {:.2}{}   groups: {}",
        playing.len(),
        if holding > 0 { format!(", {holding} holding the timeline") } else { String::new() },
        mix.master_volume,
        if mix.master_muted { " MUTED" } else { "" },
        if groups.is_empty() { "none yet".to_string() } else { groups.join(", ") }
    );
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
                details { id: "playing", class: "mx-auto max-w-5xl px-4 pb-3 font-mono text-xs text-slate-600",
                    summary { class: "cursor-pointer", "{summary}" }
                    for line in lines {
                        p { "{line}" }
                    }
                }
```

**Watch for.** `stop_playing(id, at)` stops one item by the id `playing()` gives
(the sample uses `stop_all()` only).

**See also.** "Find out why something is silent".

### Find out why something is silent

**When you want this.** A stream says `Playing` and nothing is heard.

**The shape.** Look at `playing()`: each entry's `heard_gain` is its volume
times its group's and the master's, 0 while muted. `mix_overview()` gives the
master's and every group's volume and mute. The check mutes the group
"music", plays a looped tone in it, and finds the state `Playing`, the output
silent, `heard_gain` 0 and the group shown muted.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_fixes.rs
pub async fn muted_group(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    engine.set_group_muted("music", true, engine.now()).map_err(|e| e.to_string())?;
    let mut options = StreamOptions::in_group("music");
    options.track.looping = TrackLoop::WholeTrack;
    let stream = open(engine, "loop", TrackSource::Seekable("loop500-48k.ogg".to_string()), options)?;
    wait_playing(&stream, 5.0).await?;
    web::sleep_ms(300.0).await;
    let muted_level = level(&rec.record(0.5).await);
    let entry = engine.playing().into_iter().find(|p| p.name == "loop");
    let mix = engine.mix_overview();
    let group_muted = mix.groups.iter().any(|(name, g)| name == "music" && g.muted);
    let state = stream.state();
    engine.set_group_muted("music", false, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(200.0).await;
    let unmuted_level = level(&rec.record(0.5).await);
    stream.close();
    let gain = entry.as_ref().map(|e| e.heard_gain);
    verdict(
        muted_level < 0.001 && state == TrackState::Playing && gain == Some(0.0) && group_muted && unmuted_level > 0.1,
        format!("the group \"music\" muted: the looped tone in it is {state:?} and heard at {muted_level:.5}; playing() gives it heard gain {gain:?}, mix_overview() shows the group muted {group_muted}; unmuted: {unmuted_level:.3}"),
    )
}
```

**Watch for.**
- A group left muted or faded by one part of the application silences what
  another part plays in it; the sample's pages undo their own group changes
  when they are left (`PageAudio::on_leave`; see "Keep an undo for every shared
  setting a page changes").

**See also.** "Show what is playing and the mix on every page".

## Silencing and interruptions

### Stop everything the engine holds, and reset the pages' own controls

**When you want this.** One button that silences the application: every copy of
every sound, every play not yet started, every stream and raw stream (downloads
cancelled), faded, and any hold a stream has on the timeline released - while
loaded sounds, the timeline, groups, volumes, mutes and effects stay as they are.

**The shape.** `engine.stop_all()` returns how many it stopped. The shared
`Playing` list is forgotten and a counter signal bumped; each page registers a
reset with `use_on_stop_everything`, which runs it whenever the counter changes,
so its buttons go back to "not playing".

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
impl Demo {
    /// Stops everything sounding and asked for - the engine's stop_all(): every sound (also those started through
    /// the platform's sound provider), every stream and raw stream, faded; a stream's hold on the timeline is let
    /// go. Settings stay as they are (each page undoes its own when it is left). Returns how many were stopped.
    pub fn stop_everything(&self) -> usize {
        let stopped = self.engine.stop_all();
        self.playing.borrow_mut().forget();
        let mut count = self.stopped_all;
        *count.write() += 1;
        stopped
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// Calls `reset` after every press of "Stop everything" (the page's own controls back to "not playing").
pub fn use_on_stop_everything(mut reset: impl FnMut() + 'static) {
    let demo = use_demo();
    let seen = use_hook(|| Rc::new(Cell::new(*demo.stopped_all.peek())));
    use_effect(move || {
        let count = (demo.stopped_all)();
        if count != seen.get() {
            seen.set(count);
            reset();
        }
    });
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
                    button {
                        id: "stop-everything",
                        class: "rounded bg-red-700 px-3 py-1 font-sans text-white hover:bg-red-600",
                        title: "Stops every sound and stream the engine holds (faded), and any hold a stream has on the timeline",
                        onclick: move |_| stopped.set(Some(stop.stop_everything())),
                        "Stop everything"
                    }
                    if let Some(n) = stopped() {
                        span { id: "stopped-count", "stopped {n}" }
                    }
```

A page resetting its own stream handle:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/streaming.rs
    let mut stream = use_signal(|| None::<OggStream>);
    use_on_stop_everything(move || stream.set(None));
```

**See also.** "Stop everything at once, timeline holds included".

### Stop everything at once, timeline holds included

**When you want this.** A "Stop everything" button, a scene change, an
emergency silence - including sounds the code lost the handle of.

**The shape.** `engine.playing()` lists every sound and stream the engine holds
(its group, state, `heard_gain`, `holds_timeline`); `stop_all()` stops every
copy (also those started through the platform's provider), every play not yet
started, every stream and raw stream (downloads cancelled), faded; it releases
any hold a stream had on the timeline at once and leaves loaded sounds,
groups, volumes and effects as they are. It returns how many it stopped. A
stream that holds the timeline and is never served gives up after
`longest_wait`.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_fixes.rs
pub async fn stop_all_and_holds(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let name = "stop-all-tone";
    tone(engine, name, 0.2, SoundOptions::default())?;
    let _sound = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
    let provided = audio_provider().and_then(|p| p.play(name, engine.now()));
    let stream = open(engine, "stop-all-stream", TrackSource::Seekable("tone441-44k.ogg".to_string()), StreamOptions { volume: 0.3, ..StreamOptions::default() })?;
    let raw = engine.open_raw_stream("stop-all-raw", 48_000, 1, StreamOptions { volume: 0.3, ..StreamOptions::default() }).map_err(|e| e.to_string())?;
    raw.set_source(Some(Box::new(|position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for (i, v) in channels[0].iter_mut().enumerate() {
            *v = ((position + i as u64) as f64 * 300.0 * std::f64::consts::TAU / 48_000.0).sin() as f32 * 0.2;
        }
        channels[0].len()
    })));
    // A slow stream placed half a second ahead, the timeline waiting for it: it holds the timeline before its start.
    let mut waiting = StreamOptions { start: TrackStart::At(engine.now() + 0.5), ..StreamOptions::in_group("music") };
    waiting.track.underrun = UnderrunPolicy::WaitForTrack;
    let slow = open(engine, "stop-all-slow", TrackSource::Slow("tone500-48k.ogg".to_string(), 1000), waiting)?;
    let waited = wait_for(10.0, || engine.status() == AudioStatus::WaitingForStream).await;
    let listed = engine.playing().len();
    let holding = engine.playing().iter().filter(|p| p.holds_timeline).count();
    rec.begin();
    let stopped = engine.stop_all();
    let released = wait_for(0.5, || engine.status() == AudioStatus::Running).await;
    web::sleep_ms(500.0).await;
    let blocks = rec.take();
    let all = runs(&blocks);
    let tail: Vec<f32> = all.last().map(|(_, s)| s[s.len().saturating_sub((0.2 * ctx.rate) as usize)..].to_vec()).unwrap_or_default();
    let after = rms(&tail);
    let left = engine.playing().iter().filter(|p| !matches!(p.state, PlayingState::Stream(TrackState::Ended) | PlayingState::Stream(TrackState::Failed))).count();
    // Usable afterwards.
    let again = engine.play(name, engine.now()).map_err(|e| e.to_string())?;
    web::sleep_ms(300.0).await;
    let heard = level(&rec.record(0.3).await);
    engine.stop(again, engine.now());
    drop((stream, raw, slow));
    web::sleep_ms(300.0).await;
    // A stream holding the timeline that nobody serves (no request loop): it gives up after longest_wait.
    let log = ctx.log_len();
    let mut options = StreamOptions { start: TrackStart::At(engine.now() + 0.3), ..StreamOptions::default() };
    options.track.underrun = UnderrunPolicy::WaitForTrack;
    let orphan = engine.open_stream("orphan", StreamFile::Seekable { size: None }, options).map_err(|e| e.to_string())?;
    let held = wait_for(3.0, || engine.status() == AudioStatus::WaitingForStream).await;
    let began = web::now_ms();
    let let_go = wait_for(14.0, || engine.status() == AudioStatus::Running).await;
    let hold = (web::now_ms() - began) / 1000.0;
    let gave_up = ctx.events_since(log).iter().any(|e| matches!(e, EngineEvent::StreamStoppedWaiting { .. }));
    orphan.close();
```

**Watch for.**
- A stream does not stop when its handle is dropped: stop or close what a page
  started when the page is left, or find it in `playing()` and
  `stop_playing(id, at)`.

**See also.** "Stop everything the engine holds, and reset the pages' own
controls"; "Track what each page starts, and stop it when the page is left";
"Cut and bring back sound without a click".

### Cut and bring back sound without a click

**When you want this.** Every way your application silences sound - stop,
pause, a seek, a page change, "stop everything" - must be inaudible.

**The shape.** Sound cut at a sample that is not 0 pops. The engine fades
every cut of sound that is sounding over `EngineOptions::declick` (5 ms) and
fades in every return: `stop` and `stop_with_fade`, `release_sound` while it
plays, the copy limit stopping the oldest, a timeline seek (old position out,
new in), a stream's `stop` and `close`, `stop_all()`, `pause`/`resume`, the
hidden page, a stream the timeline waits for, rate 0 and back, an
interruption, the engine dropped. The browser's suspension is a hard stop, so
the output fades first and the suspension follows; the timeline is not moved
by the fade. The check runs each of these on a steady tone and holds every one
to the step limit.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_cuts.rs
/// Every cut and return of loaded sounds and streams (pause and resume, stop, release, the copy limit, a timeline
/// seek, a stream's stop and close, a rate of 0 and back, stop_all) on a steady tone: no step larger than
/// [`STEP_LIMIT`] times the tone's own; a paused timeline stands still; a stopped sound is silent afterwards.
pub async fn cuts(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let rec = ctx.rec()?;
    let rate = ctx.rate;
    let mut cuts: Vec<Cut> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    tone_sound(engine, "cut-tone", SoundOptions::default())?;
    tone_sound(engine, "cut-tone-one", SoundOptions { copy_limit: Some(CopyLimit { max_copies: 1, when_full: WhenFull::StopOldest }), ..SoundOptions::default() })?;

```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_cuts.rs
    for (name, how) in [("timeline seek", 0), ("stream stop", 1), ("stream close", 2), ("rate 0 and back", 3), ("stop_all", 4)] {
        let stream = open(engine, "cut-stream", TrackSource::Seekable("tone500-48k.ogg".to_string()), StreamOptions::default())?;
        wait_playing(&stream, 5.0).await?;
        let sound = if how == 4 { Some(engine.play_with("cut-tone", engine.now(), PlayOptions { volume: Some(0.5), ..PlayOptions::default() }).map_err(|e| e.to_string())?) } else { None };
        web::sleep_ms(400.0).await;
        rec.begin();
        web::sleep_ms(250.0).await;
        let seeks = engine.seek_count();
        let call = (engine.audio_context().current_time() * rate).round() as i64;
        let mut note = String::new();
        let mut rejoin_events = Vec::new();
        let mut rejoin = String::new();
        let mut target = 0.0;
        match how {
            0 => {
                target = engine.now() + 3.0;
                engine.seek(target);
                rejoin_events = wait_playing(&stream, 3.0).await.unwrap_or_default();
                rejoin = format!("; at the rejoin {:.3} s decoded ahead, {} requests so far", stream.queued_ahead(), stream.requests_made());
                web::sleep_ms(300.0).await;
            }
            1 => stream.stop(engine.now()),
            2 => stream.close(),
            3 => {
                engine.set_rate(0.0);
                web::sleep_ms(400.0).await;
                engine.set_rate(1.0);
                web::sleep_ms(300.0).await;
            }
            _ => {
                let stopped = engine.stop_all();
                note = format!(", stop_all() stopped {stopped}");
            }
        }
        web::sleep_ms(400.0).await;
        let blocks = rec.take();
```

**Watch for.**
- Use the engine's own ways to silence; do not disconnect nodes or suspend
  the context yourself.
- Not de-clicked: a stream that runs dry (an underrun) stops where its samples
  end; the seek case reports underruns after the seek so such a step can be
  told apart.
- A pause lands the fade's length (plus the browser's suspension and the
  20 ms schedule lead) after it is asked for.

**See also.** "Stop everything at once, timeline holds included".

### Survive the browser interrupting the audio

**When you want this.** The audio device disappears or the system takes the
sound away; the timeline must not run on into silence, and sound must come
back by itself.

**The shape.** The engine sees the context stop without its own doing:
`status()` is `Interrupted`, `AudioInterrupted` is reported, the timeline stops
with the audio clock (or, with `CarryOnWithFrameTime`, runs on silently); the
engine asks the browser to resume every `resume_retry_interval` and at the
next user action, then reports `AudioResumed`. The check suspends the context
behind the engine's back to cause one, and reads the status every frame.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The audio stopped by itself (here: the context suspended behind the engine's back): the engine reports an
/// interruption, the timeline stops with the audio clock (the context sample it maps a far timeline time to is the
/// same before and after), and the engine gets the audio running again by itself.
pub async fn interruption(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let log = ctx.log_len();
    let context = engine.audio_context();
    let (readings, going) = sample_status(engine);
    web::sleep_ms(100.0).await;
    let far = engine.now() + 1000.0;
    let mapped_before = engine.context_time_for(far);
    let (n0, c0, w0) = (engine.now(), context.current_time(), web::now_ms());
    let promise = context.suspend().map_err(|e| format!("{e:?}"))?;
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    let asked = web::now_ms();
    let seen = |r: &Rc<RefCell<Vec<(AudioStatus, f64)>>>| r.borrow().iter().any(|(status, _)| *status == AudioStatus::Interrupted);
    let interrupted = wait_for(3.0, || engine.status() == AudioStatus::Interrupted || seen(&readings)).await;
    let resumed = wait_for(6.0, || engine.status() == AudioStatus::Running).await;
    let took = web::now_ms() - asked;
    web::sleep_ms(200.0).await;
    *going.borrow_mut() = false;
    let mapped_after = engine.context_time_for(far);
    let (n1, c1, w1) = (engine.now(), context.current_time(), web::now_ms());
    let events = ctx.events_since(log);
```

**Watch for.**
- `Interrupted` may last only a frame or two (the engine asks for the audio
  again at once): sample it every frame, not on a timer.
- This is exactly why an application must never suspend the engine's context
  itself.

**See also.** "Pause, resume and seek the whole timeline" in
BLUEPRINTS-Audio-TimelineTimingAndSync.md.
