# CodeBrix.WebPlatform.Audio

Audio for the browser frontends of CodeBrix.WebPlatform applications: the package that brings the Rust crate for playing pre-recorded sound files (MP3, WAV, FLAC, Ogg/Vorbis) in the browser, tightly in step with the application's graphics, to an application's Rust frontend, as a crate bundle that the application's build program registers - so that the frontend still builds offline, with nothing to download. CodeBrix.WebPlatform.Audio is provided as a .NET 10 library and associated `CodeBrix.WebPlatform.Audio.ApacheLicenseForever` NuGet package.

CodeBrix.WebPlatform.Audio supports applications and assemblies that target Microsoft .NET version 10.0 and later.
Microsoft .NET version 10.0 is a Long-Term Supported (LTS) version of .NET, and was released on Nov 11, 2025; and will be actively supported by Microsoft until Nov 14, 2028.
Please update your C#/.NET code and projects to the latest LTS version of Microsoft .NET.

## Installation

```
dotnet add package CodeBrix.WebPlatform.Audio.ApacheLicenseForever
```

(Add it to the application's BUILD PROGRAM - the program that references `CodeBrix.WebPlatform.FrontendBuilder` and materializes the frontend.)

Note that the NuGet package ID and the namespace are different - there is no package named plain `CodeBrix.WebPlatform.Audio`:

* NuGet package ID: `CodeBrix.WebPlatform.Audio.ApacheLicenseForever`
* Assembly and primary namespace: `CodeBrix.WebPlatform.Audio` - i.e. `using CodeBrix.WebPlatform.Audio;`

XML documentation (IntelliSense) ships alongside the assembly.

The package depends on `CodeBrix.WebPlatform.Core`, at exactly the platform version its crates were chosen against, and on nothing else. Use it with the CodeBrix.WebPlatform packages of that same version.

## CodeBrix.WebPlatform.Audio supports:

* The crate `codebrix-audio`, carried by the package as part of one archive: Ogg/Vorbis decoding of a file as it downloads, with exact sample positions; seeking in a long track over partial-file requests; a continuous resampler; exact scheduling of streamed audio, with buffering, underrun handling and seamless loops; the one timeline shared by pictures and sound; analysis of the sound (waveform, spectrum, loudness, beats); the developer's own samples; and the mixing state - all without JavaScript
* The crate's engine, which plays it all in the page through the browser's Web Audio engine: sound effects at exact times, streamed and seekable long tracks, loops, groups, fades and cross-fades, panning and positional sound, the browser's built-in effects (filters, echo, reverb, compression, distortion), analysis for visualizers with beats timed to their own moment, click-free cuts (every stop, seek and pause fades in a few milliseconds), a list of what is playing and a stop-all, and audio started at the first click, tap or key - registered as the platform's clock and sound providers
* The third-party crates it builds on - an Ogg/Vorbis decoder, the Ogg container, and the browser binding crates - carried in the same archive: every crate the platform also carries as the platform's own copy (the platform's browser bindings have their additive declarations released), the others exactly as crates.io published them
* One registration call in the build program that hands those crates to the platform's frontend build as a crate bundle, so that they are written into the frontend beside the platform's own crates and the frontend builds offline
* Crates shared with the platform kept at the platform's exact versions and content, so that the platform's strict rule for crate bundles is met and a frontend keeps one copy of each
* The platform's shared timeline: the crate depends on the platform's own browser-free crate, which every frontend resolves to its own copy, so that sound and pictures share one timeline registry
* The generated third-party notices for those crates, handed to the build program to serve with the site

## Sample Code

### Register the audio crates in the build program

```csharp
using CodeBrix.WebPlatform.Audio;
using CodeBrix.WebPlatform.FrontendBuilder;

AudioCrates.Register();                     // before the frontend is materialized
var frontend = new PlatformFrontend(options);
var result = await frontend.MaterializeAsync();
```

### Name the crate in the frontend

```toml
[dependencies]
codebrix-audio = "..."   # the version the package's archive carries
```

### Serve a long track so that it can be streamed and sought

```csharp
[HttpGet("{file}")]
[WireFile(CanSeek = true)]
public IActionResult Track(string file) =>
    PhysicalFile(PathOf(file), "audio/ogg", null, new EntityTagHeaderValue(ETagOf(file)));
```

### Serve the crates' notices with the site

```csharp
string notices = AudioCrates.ReadNotices();
```

## Documentation

The NuGet package includes `AGENT-README.txt`, a complete API reference and usage guide written for AI coding agents - point your agent at that file when it is writing code against this library.

A complete sample application, `AudioDemo` - a backend serving sound files, a frontend with one page per feature (effects at exact times, streaming and seeking, loops, mixing and fades, positional sound, effects, the application's own samples, analysis shown without a canvas, the timeline) and a self-test that measures what the browser plays - is in the repository:
https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/tree/main/samples/AudioDemo

Additional sample code and usage examples are available in the `CodeBrix.WebPlatform.Audio.Tests` project:
https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/tree/main/tests/CodeBrix.WebPlatform.Audio.Tests

Blueprints - how-to recipes drawn from the AudioDemo sample application, one file per topic, each with the code and the file it came from - start at `BLUEPRINTS-Index.md` in the repository:
https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/BLUEPRINTS-Index.md

## License

CodeBrix.WebPlatform.Audio is licensed under the Apache License 2.0 - see the
[LICENSE](https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/LICENSE) file.

For licensing and provenance information about the open source code included in
this package, see [THIRD-PARTY-NOTICES.txt](https://github.com/ellisnet/CodeBrix.WebPlatform.Audio/blob/main/THIRD-PARTY-NOTICES.txt).
