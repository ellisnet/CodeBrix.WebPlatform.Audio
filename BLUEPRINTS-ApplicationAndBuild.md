# CodeBrix.WebPlatform.Audio Blueprints: The AudioDemo application and its build

These recipes cover the AudioDemo application around its sound: how the
solution is laid out, the build program a developer runs for every frontend
task (check the machine, generate the client code and crates, build, run,
serve with hot reload), and the release profile that keeps the WebAssembly
small. The backend is the platform's two calls with a strict
Content-Security-Policy - Web Audio needs nothing more - and the frontend folder
holds no more than a title in `Dioxus.toml`, a host page with its base colours,
and the two-line Tailwind input.

The page shell is ordinary Dioxus with the platform: a root component that
makes the one audio engine and shares it, with the per-frame signals, through
one context value; one route enum inside one layout; and the start-up query
string kept before the router rewrites the address, so address switches can be
read anywhere. The last section shows the few page pieces built from Tailwind
classes only (the policy allows no inline styles), bars drawn with the HTML
meter element, and the small Rust helpers that reach the browser without any
JavaScript of the application's own, including values web-sys does not
declare.

Reach for this file when you start a frontend with sound, when you want the
shape of a small single-application sample to copy, or when you are looking
for the parts of AudioDemo that are not about audio.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Lay out the solution with the build program and the tests in folders of their own](#lay-out-the-solution-with-the-build-program-and-the-tests-in-folders-of-their-own)
- [Give the build program check, generate, build, run and serve commands](#give-the-build-program-check-generate-build-run-and-serve-commands)
- [Find the application's root folder from the build program wherever it was built](#find-the-applications-root-folder-from-the-build-program-wherever-it-was-built)
- [Keep the release profile friendly to wasm-opt](#keep-the-release-profile-friendly-to-wasm-opt)
- [Host a frontend with sound behind the two platform calls and the strict policy](#host-a-frontend-with-sound-behind-the-two-platform-calls-and-the-strict-policy)
- [Keep Dioxus.toml, index.html and tailwind.css to the minimum](#keep-dioxustoml-indexhtml-and-tailwindcss-to-the-minimum)
- [Write the two-line tailwind.css every frontend starts from](#write-the-two-line-tailwindcss-every-frontend-starts-from)
- [Choose the page's base colour scheme in index.html](#choose-the-pages-base-colour-scheme-in-indexhtml)
- [Share the engine and the per-frame signals with every page through one context value](#share-the-engine-and-the-per-frame-signals-with-every-page-through-one-context-value)
- [Keep the start query string before the router rewrites the address](#keep-the-start-query-string-before-the-router-rewrites-the-address)
- [Declare every page in one route enum inside one layout, and list them in the navigation](#declare-every-page-in-one-route-enum-inside-one-layout-and-list-them-in-the-navigation)
- [Build pages from a few Tailwind-only pieces](#build-pages-from-a-few-tailwind-only-pieces)
- [Draw bars with the meter element instead of a canvas or a style attribute](#draw-bars-with-the-meter-element-instead-of-a-canvas-or-a-style-attribute)
- [Reach the browser from Rust for the clock, the console and the title](#reach-the-browser-from-rust-for-the-clock-the-console-and-the-title)
- [Read browser properties the bindings do not declare](#read-browser-properties-the-bindings-do-not-declare)

## Related blueprints

- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - making the engine, the crate bundle and the first sound
- [BLUEPRINTS-Audio-ServingAudioFiles.md](BLUEPRINTS-Audio-ServingAudioFiles.md) - the backend's sound-file library and the actions that serve it
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the self-test page and the sample's .NET tests
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - the audio engine behind a code-split point, and framework-level subjects AudioDemo does not show

---

## The solution and the build program

### Lay out the solution with the build program and the tests in folders of their own

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/GraphicsDemo.slnx`.

**When you want this.** One solution a developer opens to see the backend, the
assets library, its tests and the build program, with the documents a maintainer
needs as Solution Items. The repository's root solution does not include the
sample.

**Code.**

```xml
<!-- From CodeBrix.WebPlatform.Audio/samples/AudioDemo/AudioDemo.slnx -->
<Solution>
  <Folder Name="/Solution Items/">
    <File Path="MAINTAINER-README.txt" />
    <File Path="backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt" />
  </Folder>
  <Folder Name="/Build/">
    <Project Path="build/AudioDemo.BuildFrontend/AudioDemo.BuildFrontend.csproj" />
  </Folder>
  <Project Path="backend/AudioDemo.Api/AudioDemo.Api.csproj" />
  <Project Path="backend/AudioDemo.Assets/AudioDemo.Assets.csproj" />
  <Folder Name="/Tests/">
    <Project Path="tests/AudioDemo.Assets.Tests/AudioDemo.Assets.Tests.csproj" />
  </Folder>
</Solution>
```

**Watch for.** `dotnet build AudioDemo.slnx` builds the backend alone with plain
dotnet; `dotnet test --solution AudioDemo.slnx` runs the sound-files tests
(MAINTAINER-README).

**See also.** "Give the build program check, generate, build, run and serve
commands" for the program in the Build folder.

### Give the build program check, generate, build, run and serve commands

**Also seen in.** The build program of every sample (`build/<Sample>.BuildFrontend/Program.cs`).

**When you want this.** One small console program that a developer runs for every
frontend task: is the machine ready, write the generated code and crates, build
into the backend, build and start the backend, or serve with hot reload.

**The shape.** `Main` registers the bundle, finds the sample root, makes one
`PlatformFrontend`, and switches on the first argument; `--debug` selects the
debug configuration; Ctrl+C cancels through one token; a `FrontendBuildException`
is printed and turned into exit code 1. `run` builds and then starts the backend
with `dotnet run` at a fixed URL.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    private const string Usage = """
        Usage: dotnet run --project build/AudioDemo.BuildFrontend -- <command>

          check            say what this machine has and what it lacks for a build
          generate         write the generated client code, the shared crate and the crates (the
                           platform's and the audio bundle's) into the frontend (after this, plain
                           cargo works there)
          build [--debug]  generate, then build the frontend into the backend project's
                           frontend-built folder
          run [--debug]    build, then start the backend (http://localhost:5230/)
          serve            generate, then run `dx serve` (hot reload)
        """;
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    public static async Task<int> Main(string[] args)
    {
        using var stop = new CancellationTokenSource();
        Console.CancelKeyPress += (_, e) =>
        {
            e.Cancel = true;
            stop.Cancel();
        };

        // The crate bundle: registered BEFORE anything is materialized, or the frontend's dependency on
        // codebrix-audio is "no matching package".
        AudioCrates.Register();

        var root = FindSampleRoot();
        var frontend = new PlatformFrontend(CreateOptions(root, Console.Out));
        var configuration = args.Contains("--debug") ? FrontendConfiguration.Debug : FrontendConfiguration.Release;
        try
        {
            switch (args.FirstOrDefault())
            {
                case "check":
                    var report = await frontend.CheckPrerequisitesAsync(stop.Token);
                    foreach (var item in report.Items)
                    {
                        Console.WriteLine($"  {item.Kind,-12} {item.Status,-8} {item.Message}");
                    }

                    return report.Items.All(i => i.Status != PrerequisiteStatus.Missing) ? 0 : 1;

                case "generate":
                    await MaterializeAsync(frontend, stop.Token);
                    return 0;

                case "build":
                    await BuildAsync(frontend, root, configuration, stop.Token);
                    return 0;

                case "run":
                    await BuildAsync(frontend, root, configuration, stop.Token);
                    return Run("dotnet", $"run --project \"{BackendProject(root)}\" --configuration Release --no-launch-profile --urls {Url}", root);

                case "serve":
                    await MaterializeAsync(frontend, stop.Token);
                    return await frontend.ServeAsync(stop.Token);

                default:
                    Console.WriteLine(Usage);
                    return args.Length == 0 ? 0 : 2;
            }
        }
        catch (FrontendBuildException exception)
        {
            Console.Error.WriteLine();
            Console.Error.WriteLine(exception.Message);
            return 1;
        }
    }
```

The options for the one frontend application (no name: it is served at the site
root; the platform's crates only):

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    /// <summary>
    /// The sample's one frontend application, frontend/, without a name: it is served at the site root, and the
    /// backend answers every path its API does not with the application's page.
    /// </summary>
    /// <param name="root">The sample's folder.</param>
    /// <param name="output">Where progress is written.</param>
    /// <returns>The options for the platform's FrontendBuilder.</returns>
    public static PlatformFrontendOptions CreateOptions(string root, TextWriter output) => new PlatformFrontendOptions
    {
        FrontendDirectory = Path.Combine(root, "frontend"),
        BackendProjectPath = BackendProject(root),
        CrateMode = CrateMode.PlatformCratesOnly,
        ServeFeatures = { "devtools" },
        Output = output,
    };
```

`ServeFeatures` names the frontend's `devtools` feature, which `serve` passes to
`dx serve` for hot reload; a build that ships never turns it on (see "Keep the
release profile friendly to wasm-opt").

**Watch for.**
- Restart the backend after a new frontend build: it reads the manifest once,
  when it starts (MAINTAINER-README, BUILDING AND RUNNING).
- On a fresh clone the frontend does not compile until `generate` has written
  `src/generated`, `platform/`, `.cargo/` and `assets/generated/`.

### Find the application's root folder from the build program wherever it was built

**When you want this.** The build program must find `frontend/` and the backend
project whether it runs from its own `bin/` folder or was built elsewhere with
`--artifacts-path`.

**The shape.** Walk up from the program's folder, then from the current folder,
until a folder holds the solution file; fail with a message that says what to do.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/build/AudioDemo.BuildFrontend/Program.cs
    private static string BackendProject(string root)
        => Path.Combine(root, "backend", "AudioDemo.Api", "AudioDemo.Api.csproj");

    /// <summary>
    /// The sample's folder (the one with AudioDemo.slnx): above the program's own folder, or - when the program was
    /// built elsewhere, with --artifacts-path - the current folder or one above it.
    /// </summary>
    private static string FindSampleRoot()
    {
        foreach (var start in new[] { AppContext.BaseDirectory, Directory.GetCurrentDirectory() })
        {
            for (var directory = new DirectoryInfo(start); directory != null; directory = directory.Parent)
            {
                if (File.Exists(Path.Combine(directory.FullName, "AudioDemo.slnx")))
                {
                    return directory.FullName;
                }
            }
        }

        throw new InvalidOperationException("The sample's folder (the one with AudioDemo.slnx) was not found above " + AppContext.BaseDirectory + " or the current folder. Run the build program from inside the sample's folder.");
    }
```

### Keep the release profile friendly to wasm-opt

**Also seen in.** The `[profile.release]` of every sample's frontend Cargo.toml, identical in all of them.

**When you want this.** Every frontend crate. The shipped WebAssembly should be
small, and the release profile and wasm-opt work together for it: the compiler
makes the file small, wasm-bindgen needs the linker's custom sections, and
wasm-opt shrinks what is left.

**The shape.** `opt-level = "z"` (optimize for size), `lto = true` and
`codegen-units = 1` (whole-program optimization), `panic = "abort"` (no
unwinding code), and deliberately NO `strip`. The `devtools` feature sits beside
it, off for any build that ships.

**Code.**

```toml
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/Cargo.toml
[features]
# Hot reload for `dx serve`; never enabled for a build that ships.
devtools = ["dioxus/devtools"]

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
# No `strip`: wasm-bindgen needs the custom sections the linker writes; wasm-opt shrinks the file afterwards.
```

ControlGallery says what `panic = "abort"` means for the page:

```toml
# From CodeBrix.WebPlatform.PlayTest/samples/ControlGallery/frontend/Cargo.toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
# A panic ends the WebAssembly: the panic hook (main.rs) writes "panicked: ..." to the console as an error, then the
# browser reports WebAssembly's "RuntimeError: unreachable" as an uncaught error.
panic = "abort"
# No `strip`: wasm-bindgen needs the custom sections the linker writes; wasm-opt shrinks the file afterwards.
```

**Watch for.**
- Do not add `strip`: as the comment says, wasm-bindgen needs the custom
  sections the linker writes, and wasm-opt shrinks the file afterwards. (The
  CodeBrix.WebPlatform AGENT-README's one exception: `strip = "debuginfo"` for a
  KeepFunctionNames profiling build of an unsplit application, so the names stay
  while the standard library's debug information goes.)
- `devtools` is the feature the build program's `ServeFeatures` names for
  `dx serve` (see "Give the build program check, generate, build, run and
  serve commands").
- The profile is per frontend crate: with several frontends, each Cargo.toml
  carries its own copy (ApplicationSplitter, GraphicsDemo).

## The backend

### Host a frontend with sound behind the two platform calls and the strict policy

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/backend/GraphicsDemo.Api/Program.cs`, `CodeBrix.WebPlatform/samples/WorkSite`.

**When you want this.** The backend of an application with sound. It knows nothing
about sound: it serves files from disk with a content type and an ETag. Web Audio
needs nothing more than the platform samples' strict Content-Security-Policy: the
frontend plays sound through the browser's audio API from its own WebAssembly, with
no script of its own.

**The shape.** `AddPlatformBackend` with the policy (and no response compression:
sound files are compressed already, and an answer to a ranged request is never
compressed anyway), the asset library as a singleton, `UsePlatformBackend` (the
security headers, the request-marker check, and the one frontend at the site root),
then routing and controllers.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Program.cs
/// <summary>
/// The one backend of the AudioDemo sample: the host of its frontend application (built into frontend-built/, served
/// at the site root) and of the sound files - the short sounds whole (api/effects), the tracks as files that can be
/// read in parts (api/tracks) - and of the log of the track requests (api/requests) the frontend's self-test reads.
/// The backend knows nothing about sound: it serves files from disk, with a content type and an entity tag.
/// </summary>
public partial class Program
{
    /// <summary>
    /// The Content-Security-Policy every answer carries. Scripts, styles and connections come from this site only;
    /// <c>'wasm-unsafe-eval'</c> is what lets a browser compile WebAssembly. Web Audio needs nothing more: the
    /// frontend plays sound through the browser's audio API from its own WebAssembly, with no script of its own.
    /// </summary>
    public const string ContentSecurityPolicy =
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; "
        + "connect-src 'self'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

    /// <summary>Starts the backend.</summary>
    /// <param name="args">Command-line arguments.</param>
    public static void Main(string[] args)
    {
        var builder = WebApplication.CreateBuilder(args);
        builder.Services.AddControllers();
        // The sound files (AudioDemo.Assets): found once beside the backend, served from disk for every request.
        builder.Services.AddSingleton<AudioLibrary>();
        // The log of the track requests (path and Range header), for the self-test's request counts.
        builder.Services.AddSingleton<RequestLog>();
        // The platform's backend library, first call. No response compression: sound files are compressed already,
        // and an answer to a ranged request is never compressed anyway.
        builder.Services.AddPlatformBackend(options =>
        {
            options.ContentSecurityPolicy = ContentSecurityPolicy;
        });
        var app = builder.Build();

        // Every request passes the request log before it is answered; RequestLog.Note keeps those below api/tracks
        // (their path and Range header).
        app.Use(async (context, next) =>
        {
            context.RequestServices.GetRequiredService<RequestLog>().Note(context.Request);
            await next(context);
        });

        // Second call: the security headers, the request-marker check, and the frontend application (no name: it is
        // served at the site root, every path the backend's API does not answer going to its index.html).
        app.UsePlatformBackend();

        // The controllers: EffectsController (api/effects), TracksController (api/tracks), RequestsController
        // (api/requests).
        app.UseRouting();
        app.MapControllers();
        app.Run();
    }
}
```

The request marker the generated client sends:

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/WireDeclarations.cs
using CodeBrix.WebPlatform.Core.Mapping;

//What this backend declares about itself for the generated frontend code: the value every
//state-changing request must carry in X-Requested-With. The platform's backend library reads it
//back from here, and the generated client code of the frontend application sends it.
[assembly: WireRequestMarker("AudioDemo")]
```

**Watch for.** `'wasm-unsafe-eval'` is what lets a browser compile WebAssembly;
nothing in the policy is about audio.

**See also.** "Count the backend requests a page makes, from the page" in
BLUEPRINTS-Audio-TestingAudioInThePage.md for the request log and its
middleware; "Keep the sound files in a library copied beside the backend,
found by file name" in BLUEPRINTS-Audio-ServingAudioFiles.md for the
`AudioLibrary` singleton.

## The page shell

### Keep Dioxus.toml, index.html and tailwind.css to the minimum

**Also seen in.** The frontend folder of every sample.

**When you want this.** A one-application frontend served at the site root needs
only a title in `Dioxus.toml`, a host page with the mount point, and the
Tailwind input that scans the Rust sources.

**Code.**

```toml
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/Dioxus.toml
# Settings for `dx` (the Dioxus build tool). Only the page title is set here (it fills `{app_title}` in index.html).
[application]
name = "audiodemo"

[web.app]
title = "AudioDemo"
```

```html
<!-- From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/index.html -->
<!DOCTYPE html>
<html lang="en" class="scheme-light bg-white">
    <head>
        <title>{app_title}</title>
        <meta content="text/html;charset=utf-8" http-equiv="Content-Type">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta charset="UTF-8">
        <link rel="icon" type="image/x-icon" href="/assets/favicon.ico">
    </head>
    <body class="min-h-dvh bg-white font-sans text-slate-900 antialiased">
        <div id="main"></div>
    </body>
</html>
```

```css
/* From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/tailwind.css */
@import "tailwindcss";
@source "./src/**/*.rs";
```

The stylesheet the platform generates and the icon are linked from the root
component; the icon keeps a fixed path (no hash suffix) so that the link in
`index.html` finds it before the application starts:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
/// The stylesheet the platform generates with Tailwind (build output, in assets/generated/).
const TAILWIND_CSS: Asset = asset!("/assets/generated/tailwind.css");
/// The site icon (the CodeBrix icon as an .ico file). Served without a hash suffix, at the fixed path `index.html`
/// also links, so the browser finds it before the application has started.
const FAVICON: Asset = asset!("/assets/favicon.ico", AssetOptions::builder().with_hash_suffix(false));
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }
        document::Link { rel: "icon", r#type: "image/x-icon", href: FAVICON }
```

**Watch for.** No base path in `Dioxus.toml`: the one application is served at
the site root.

**See also.** "Write the two-line tailwind.css every frontend starts from" and
"Choose the page's base colour scheme in index.html" for what the stylesheet
and the classes in `index.html` do.

### Write the two-line tailwind.css every frontend starts from

**Also seen in.** The tailwind.css of every frontend folder in every sample, identical in these two lines (WorkSite and ControlGallery add to it).

**When you want this.** A new frontend folder. The input stylesheet is Tailwind's
CSS-first form: no configuration file, no JavaScript, two lines.

**The shape.** `@import "tailwindcss";` brings in Tailwind's base, theme and
utilities. `@source "./src/**/*.rs";` names the Rust sources as a place to look
for class names, with the path relative to tailwind.css. Tailwind writes only
the utilities it finds used.

**Code.**

```css
/* From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/tailwind.css */
@import "tailwindcss";
@source "./src/**/*.rs";
```

**Watch for.**
- Tailwind also looks, by itself, at the files of the frontend folder that no
  .gitignore excludes (the CodeBrix.WebPlatform AGENT-README, THE STYLESHEET'S
  NAME). That is why the classes on `<html>` and `<body>` in index.html are
  generated although `@source` names only `.rs` files - and why the build output
  folders, which ignore themselves, are never scanned.
- A Rust path crate OUTSIDE the frontend folder (a crate several frontends
  share) is not scanned: each frontend that uses it adds an `@source` line for
  it, relative to tailwind.css (the CodeBrix.WebPlatform AGENT-README, SHARING
  RUST CODE BETWEEN FRONTENDS, shows `@source "../shared/src";`).

**See also.** "Keep Dioxus.toml, index.html and tailwind.css to the minimum" for
where the generated stylesheet is linked; "Build pages from a few Tailwind-only
pieces" for the classes this sample writes in Rust.

### Choose the page's base colour scheme in index.html

**Also seen in.** Every sample's index.html (table below); ApplicationSplitter's three layout.rs files repeat the classes from Rust, and WorkSite's platform.rs sets its own from Rust.

**When you want this.** Before the WebAssembly has started, the page is only
index.html. The samples put the base background, text colour and scheme there so
the page has its colours before the application starts, and `scheme-dark` "makes
the browser draw its own controls - scroll bars, the lists of a select - dark as
well" (ApplicationSplitter admin layout.rs).

**The shape.** `<html>` carries `scheme-light` or `scheme-dark` (Tailwind's
`color-scheme` utilities, which tell the browser how to draw its own controls)
and the page background; `<body>` carries the background again, the text colour,
the font family, `antialiased`, and either `min-h-dvh` (a page that scrolls) or
`m-0 h-dvh overflow-hidden` (a full-window canvas page). The classes are
generated because Tailwind scans the frontend folder.

**Code.**

A light, scrolling page:

```html
<!-- From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/index.html -->
<!DOCTYPE html>
<html lang="en" class="scheme-light bg-white">
    <head>
        <title>{app_title}</title>
        <meta content="text/html;charset=utf-8" http-equiv="Content-Type">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta charset="UTF-8">
        <link rel="icon" type="image/x-icon" href="/assets/favicon.ico">
    </head>
    <body class="min-h-dvh bg-white font-sans text-slate-900 antialiased">
        <div id="main"></div>
    </body>
</html>
```

What each sample chose:

| Frontend | `<html>` | `<body>` |
|---|---|---|
| AudioDemo, CardsAndDiceDemo, GameEngineDemo, PlotterDemo, ApplicationSplitter home | `scheme-light bg-white` | `min-h-dvh bg-white font-sans text-slate-900 antialiased` |
| ApplicationSplitter sales | `scheme-light bg-gray-50` | `min-h-dvh bg-gray-50 font-sans text-gray-900 antialiased` |
| ApplicationSplitter admin | `scheme-dark bg-zinc-950` | `min-h-dvh bg-zinc-950 font-sans text-zinc-100 antialiased` |
| SoundAndPicture, GraphicsDemo graphics and animation | `scheme-dark bg-slate-950` | `min-h-dvh bg-slate-950 font-sans text-slate-100 antialiased` |
| BrixInvaders | `scheme-dark bg-black` | `m-0 h-dvh overflow-hidden bg-black font-sans text-slate-200 antialiased` |
| GoddessTempleDiscovery | `scheme-dark bg-[#16213A]` | `m-0 h-dvh overflow-hidden bg-[#16213A] font-serif text-[#EDE6D6] antialiased` |
| ControlGallery | (none) | `min-h-dvh bg-white text-slate-900 antialiased dark:bg-slate-950 dark:text-slate-100` |
| WorkSite | (none) | (none: `platform::prepare_document` sets both from Rust) |

**Watch for.**
- A fixed dark application uses dark palette classes and no `dark:` variant
  anywhere, so it stays dark whatever the visitor's setting (ApplicationSplitter
  admin's ui.rs says so in its module comment). A light one simply never uses
  `dark:`.
- A named application's favicon link in index.html includes the application's
  name (`/admin/assets/favicon.ico`), as its comment says; the stylesheet link
  is dx's and needs nothing.
- WorkSite sets the `<html>`/`<body>` classes only from Rust: until the
  application starts the page is the browser's default white, which matches its
  light design.

### Share the engine and the per-frame signals with every page through one context value

**When you want this.** Many pages use the one engine and the same per-frame
figures (frame counter, update time, events, settings of the listener's
equipment). One cheap-to-clone value in context gives them all of it.

**The shape.** `Demo` holds the engine handle, `Signal`s for what the pages draw,
and `Rc<RefCell<..>>` for what is only read or appended to. The root provides
`Option<Demo>`; `use_demo()` unwraps it (pages are drawn only when the engine was
made). A page that reads `(demo.frame)()` is drawn again every frame.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// The page's engine and what the pages read every frame.
#[derive(Clone)]
pub struct Demo {
    /// The one engine (a cheap handle; clones share it).
    pub engine: AudioEngine,
    /// Counts the frames: a page that reads it is drawn again every frame.
    pub frame: Signal<u64>,
    /// How long the last engine update took, in milliseconds (decoding, scheduling, analysis).
    pub update_ms: Signal<f64>,
    /// The longest engine update so far, in milliseconds.
    pub update_max_ms: Signal<f64>,
    /// The engine's events so far, newest last (a short history, as text).
    pub events: Signal<Vec<String>>,
    /// Every engine event with the timeline time it was seen at (the self-test reads it).
    pub log: Rc<RefCell<Vec<(f64, EngineEvent)>>>,
    /// Every engine update that took longer than 8 ms: when (performance time) and how long, in milliseconds.
    pub slow_updates: Rc<RefCell<Vec<(f64, f64)>>>,
    /// What the pages have started and not yet stopped.
    pub playing: Rc<RefCell<Playing>>,
    /// How many times "Stop everything" was pressed (a page resets its own controls when it changes).
    pub stopped_all: Signal<u64>,
    /// The calibration offset asked for, in milliseconds (the engine glides to it). A setting of the listener's
    /// equipment, not of a page: it carries across the pages and is kept in the browser's local storage.
    pub offset_ms: Signal<i32>,
    /// Which output delay the time as heard takes off (the browser's report, a figure of the listener's own, or
    /// none): like the offset, a setting of the equipment, kept across the pages.
    pub output_delay: Signal<OutputDelay>,
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// The page's engine and its signals (the pages are drawn only when the engine was made).
pub fn use_demo() -> Demo {
    use_context::<Option<Demo>>().expect("the pages are drawn only when the audio engine was made")
}
```

The root component makes the engine once, builds the `Demo` from it and
provides `Option<Demo>` (None when the browser offers no audio), starts the
frame loop, and draws the router only when the engine was made - otherwise one
line that says why:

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

A page subscribing to every frame, then reading the engine directly:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/timing.rs
    let demo = use_demo();
    let _ = (demo.frame)();
    let engine = demo.engine.clone();
```

**See also.** "Note slow engine updates during each check" in
BLUEPRINTS-Audio-TestingAudioInThePage.md for the frame loop that fills these
signals each frame.

### Keep the start query string before the router rewrites the address

**Also seen in.** The engine's options read `?rate`, `?when-hidden` and `?glide` through the same helper (`frontend/src/main.rs`, `engine_options`); the self-test reads `?selftest&only=...` (`frontend/src/selftest/mod.rs`).

**When you want this.** Your application reads switches from the query string
(`?selftest`, `?rate=...`) anywhere, at any time, but the router rewrites the
address to its route as soon as it starts, dropping the query string. Read it
once, first thing in `main`, and keep it.

**The shape.** `main` calls `keep_start_query()` before `dioxus::launch`; it
stores `location.search` once in a thread-local `OnceCell`. Every later
`query_value(name)` / `query_flag(name)` reads that copy (and fills it if
`main` did not).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/main.rs
fn main() {
    web::keep_start_query();
    dioxus::launch(App);
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
thread_local! {
    static START_QUERY: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
}

/// Keeps the page's query string as it was when the application started (call it first thing in main: the router
/// rewrites the address to its route, which drops the query string).
pub fn keep_start_query() {
    START_QUERY.with(|q| {
        q.get_or_init(|| window().location().search().unwrap_or_default());
    });
}

/// The value of `name` in the page's query string at start-up ("" for a name given without a value); None when it
/// is absent.
pub fn query_value(name: &str) -> Option<String> {
    keep_start_query();
    let search = START_QUERY.with(|q| q.get().cloned().unwrap_or_default());
    search.trim_start_matches('?').split('&').find_map(|pair| {
        let mut parts = pair.splitn(2, '=');
        (parts.next() == Some(name)).then(|| parts.next().unwrap_or("").to_string())
    })
}

/// True when the query string names `name`.
pub fn query_flag(name: &str) -> bool {
    query_value(name).is_some()
}
```

**Watch for.**
- `query_value` gives `Some("")` for a switch with no value, so `query_flag`
  is just `is_some()`.
- Call `keep_start_query()` first thing in `main`; `query_value` also calls it,
  but by then the router may already have changed the address.

**See also.** "Run an in-page self-test when the address asks for it" and
"Choose checks and shorten long ones with address switches" in
BLUEPRINTS-Audio-TestingAudioInThePage.md for the switches the self-test reads.

### Declare every page in one route enum inside one layout, and list them in the navigation

**When you want this.** A small application of pages under one shell.

**The shape.** `#[layout(SiteLayout)]` wraps every route; the layout renders
`Outlet::<Route>` in its `main` element. A list of (route, label) pairs drives the
navigation, `Link` with `active_class` marking the current page.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/routes.rs
/// The pages.
#[derive(Clone, Debug, PartialEq, Routable)]
#[rustfmt::skip]
pub enum Route {
    #[layout(SiteLayout)]
        #[route("/")]
        Home {},
        #[route("/timing")]
        Timing {},
        #[route("/formats")]
        Formats {},
        #[route("/streaming")]
        Streaming {},
        #[route("/loops")]
        Loops {},
        #[route("/mixing")]
        Mixing {},
        #[route("/positional")]
        Positional {},
        #[route("/effects")]
        Effects {},
        #[route("/raw")]
        RawSamples {},
        #[route("/analysis")]
        Analysis {},
        #[route("/timeline")]
        TimelinePanel {},
        #[route("/self-test")]
        SelfTest {},
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
/// The navigation entries: route and label.
fn entries() -> Vec<(Route, &'static str)> {
    vec![
        (Route::Home {}, "Start"),
        (Route::Timing {}, "Exact times"),
        (Route::Formats {}, "Formats"),
        (Route::Streaming {}, "Streaming"),
        (Route::Loops {}, "Loops"),
        (Route::Mixing {}, "Mixing"),
        (Route::Positional {}, "Positional"),
        (Route::Effects {}, "Effects"),
        (Route::RawSamples {}, "Own samples"),
        (Route::Analysis {}, "Analysis"),
        (Route::TimelinePanel {}, "Timeline"),
        (Route::SelfTest {}, "Self-test"),
    ]
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
    rsx! {
        div { class: "min-h-dvh",
            header { class: "border-b border-slate-200 bg-slate-50",
                nav { class: "mx-auto flex max-w-5xl flex-wrap gap-x-4 gap-y-1 px-4 py-3 text-sm",
                    span { class: "font-semibold text-indigo-700", "AudioDemo" }
                    for (route, label) in entries() {
                        Link { to: route, class: "text-slate-700 hover:text-indigo-700", active_class: "font-semibold text-indigo-700", "{label}" }
                    }
                }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/layout.rs
            main { class: "mx-auto max-w-5xl px-4 py-6", Outlet::<Route> {} }
        }
    }
}
```

**See also.** "Build pages from a few Tailwind-only pieces" for what each page
puts inside the layout.

## Page pieces and browser calls

### Build pages from a few Tailwind-only pieces

**Also seen in.** Every page of AudioDemo (`frontend/src/pages/`).

**When you want this.** Many pages with the same look - a title with an
explanation, titled panels, rows of controls, a note line that turns red for
errors - under a Content-Security-Policy that forbids inline style attributes.

**The shape.** Small components with `children: Element` and class constants for
buttons and read-outs; nothing but Tailwind utility classes.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/ui.rs
//! The few pieces of page every page uses (Tailwind classes only: the site's policy allows no inline styles).

use dioxus::prelude::*;

/// A page's title and what it shows.
#[component]
pub fn PageHead(title: String, children: Element) -> Element {
    rsx! {
        h1 { class: "text-2xl font-semibold", "{title}" }
        div { class: "mt-2 max-w-3xl text-sm text-slate-700", {children} }
    }
}

/// A titled group of controls and read-outs.
#[component]
pub fn Panel(title: String, children: Element) -> Element {
    rsx! {
        section { class: "mt-6 rounded-lg border border-slate-200 p-4",
            h2 { class: "text-lg font-semibold", "{title}" }
            div { class: "mt-3 space-y-2", {children} }
        }
    }
}

/// The class of a button.
pub const BUTTON: &str = "rounded bg-indigo-600 px-3 py-1 text-sm text-white hover:bg-indigo-500 disabled:bg-slate-400";

/// The class of a quieter button.
pub const BUTTON_QUIET: &str = "rounded border border-slate-300 px-3 py-1 text-sm text-slate-800 hover:bg-slate-100";

/// The class of a line of numbers.
pub const READOUT: &str = "font-mono text-xs text-slate-700";

/// A row of controls.
#[component]
pub fn Row(children: Element) -> Element {
    rsx! { div { class: "flex flex-wrap items-center gap-2", {children} } }
}

/// A line of text that says what happened (errors in red).
#[component]
pub fn Note(text: String) -> Element {
    let class = if text.starts_with("Error") || text.contains("failed") { "font-mono text-xs text-red-700" } else { READOUT };
    rsx! { p { class: "{class}", "{text}" } }
}
```

**Watch for.** `Note` decides its colour from the text ("Error" at the start, or
"failed" anywhere): keep error messages in that form.

**See also.** "Draw bars with the meter element instead of a canvas or a style
attribute" for the one other piece in `ui.rs`; "Host a frontend with sound
behind the two platform calls and the strict policy" for the policy that rules
out inline styles.

### Draw bars with the meter element instead of a canvas or a style attribute

**Also seen in.** `CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/effects.rs` (`Bar01`, a wide meter for the sweep).

**When you want this.** Levels, progress and spectrum bands where the policy allows
no inline styles and you do not want a canvas: the HTML `meter` element takes its
value as an attribute.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/ui.rs
/// A bar of `value` (0..1) drawn with the HTML meter element (no canvas, no style attribute).
#[component]
pub fn Bar(value: f64, label: String) -> Element {
    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    rsx! {
        div { class: "flex items-center gap-2 font-mono text-xs",
            span { class: "w-28 shrink-0 text-slate-600", "{label}" }
            meter { class: "h-3 w-64", min: "0", max: "1", value: "{value:.4}" }
            span { class: "w-14 text-right", "{value:.3}" }
        }
    }
}
```

**Watch for.** Clamp the value and guard against NaN before it reaches the
attribute.

### Reach the browser from Rust for the clock, the console and the title

**When you want this.** Small browser calls with no JavaScript of your own: the
performance clock, a console line, the page's title (a debugging endpoint can
read it).

**The shape.** One small `web.rs` module of plain functions over web-sys and
js-sys that every page and the self-test call: `window()`, `now_ms()`,
`console_log`, `set_title`, and (shown elsewhere) the frame and timer waits
(`next_frame`, `sleep_ms`), the start-up query string, and `stored` / `store`
over the browser's local storage.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
//! Small helpers on the browser (Rust only, through web-sys and js-sys): the clock, timers and animation frames to
//! wait on, the page's address, the console and the title.

use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

/// The page's window.
pub fn window() -> web_sys::Window {
    web_sys::window().expect("the frontend runs in a page")
}

/// performance.now(), in milliseconds.
pub fn now_ms() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
/// Writes a line to the browser's console.
pub fn console_log(text: &str) {
    web_sys::console::log_1(&JsValue::from_str(text));
}

/// Sets the page's title (the browser's debugging endpoint reports it).
pub fn set_title(text: &str) {
    if let Some(document) = window().document() {
        document.set_title(text);
    }
}
```

**Watch for.** Each web-sys type you call needs its cargo feature in Cargo.toml
(`Performance`, `Storage`, `Location`, `Document`, `console`...).

**See also.** "Read browser properties the bindings do not declare" for the
module's reflection helper; "Sample the clock and the status every animation
frame" in BLUEPRINTS-Audio-TestingAudioInThePage.md for `next_frame`; "Keep the
start query string before the router rewrites the address" for the query
helpers.

### Read browser properties the bindings do not declare

**When you want this.** A browser value you need - `outputLatency`,
`baseLatency`, `getOutputTimestamp()` - is not bound by web-sys.

**The shape.** `js_sys::Reflect::get` on the object, then `as_f64()` for a
number, or check `is_function()` and `call0` for a method. Missing values come
back as `None`, so the check reports "no getOutputTimestamp" instead of
failing.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/web.rs
/// A number property the bindings do not cover (outputLatency, baseLatency), read by reflection.
pub fn number_property(target: &JsValue, name: &str) -> Option<f64> {
    js_sys::Reflect::get(target, &JsValue::from_str(name)).ok()?.as_f64()
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The audio context's getOutputTimestamp(), read by reflection (web-sys does not bind it): (contextTime in seconds,
/// performanceTime in milliseconds); None when the browser has none.
fn output_timestamp(context: &JsValue) -> Option<(f64, f64)> {
    let function = js_sys::Reflect::get(context, &JsValue::from_str("getOutputTimestamp")).ok().filter(|f| f.is_function())?;
    let function: js_sys::Function = function.into();
    let value = function.call0(context).ok()?;
    Some((web::number_property(&value, "contextTime")?, web::number_property(&value, "performanceTime")?))
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// What the browser reports as the output delay, and what the engine takes off.
pub async fn output_delay(ctx: &Ctx) -> Outcome {
    let engine = &ctx.engine;
    let context: JsValue = engine.audio_context().into();
    let output = web::number_property(&context, "outputLatency");
    let base = web::number_property(&context, "baseLatency");
    Ok(format!("outputLatency {:?} s, baseLatency {:?} s, taken off the time as heard {:.4} s", output, base, engine.output_delay()))
}
```

**Watch for.**
- The engine already takes the reported output delay off its time as heard
  (`output_delay()`); read the browser's figures only to report or compare
  them.
