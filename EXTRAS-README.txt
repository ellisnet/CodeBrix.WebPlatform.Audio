================================================================================
EXTRAS-README: CodeBrix.WebPlatform.Audio
Samples, tools and other content in this repository that is not part of a NuGet
package
================================================================================

The packable project of this repository is src/CodeBrix.WebPlatform.Audio.
Everything listed below exists to build, check, test or document it. None of
it is included in the CodeBrix.WebPlatform.Audio.ApacheLicenseForever package.
The sample application is listed below.

For runnable, compilable usage of the library, read the test projects: the
"WORKING EXAMPLES ON GITHUB" section of AGENT-README.txt maps each feature area
to the test file that exercises it.


TEST PROJECTS
=============
    tests/CodeBrix.WebPlatform.Audio.Tests/
    tests/CodeBrix.WebPlatform.Audio.LibraryChecker.Tests/

xUnit v3; run them as described in MAINTAINER-README.txt (TESTING). Beside
them, a test-side library that is never packed:

    tests/CodeBrix.WebPlatform.Audio.Tests.SampleBackend/
        A small backend the materialize tests read (never run).


THE MAINTAINER TOOL
===================
    libs/CodeBrix.WebPlatform.Audio.LibraryChecker/

The licence and vendoring gate of this repository (assembly name
LibraryChecker). It checks the vendored crates against their masters (the
platform's crates) and, where no master exists, against what crates.io
published; against the platform's crates (the strict rule for crate bundles,
the browser binding crates' versions, the Core pin), the first-party crate,
the family rule, the licences against the allowlist in
tools/licensing/license-allowlist.json, the notices (which it generates) and
the documents, and reports which of the platform's released web-sys features
the first-party crate names. It is no package. See MAINTAINER-README.txt
(THE MAINTAINER TOOL).


THE RUST MATERIAL OF THE LIBRARY
================================
    src/CodeBrix.WebPlatform.Audio/Rust/

The crate set (audio-crates/Cargo.toml and its Cargo.lock), the vendored
crates (vendor/), the first-party crate codebrix-audio (codebrix-audio/, with
its test audio), the notes on upgrading the vendored crates (vendoring/) and
the notices (notices/). Only the archive made from vendor/ and
codebrix-audio/ and the generated notices travel in the package; the rest is
repository material. See MAINTAINER-README.txt (VENDORED SNAPSHOTS).


THE SAMPLE APPLICATION
======================
    samples/AudioDemo/

A CodeBrix.WebPlatform application that plays sound through codebrix-audio
(no GPU drawing, no canvas): a backend that serves the sample's own sound files
(FLAC, WAV and MP3 effects whole; Ogg/Vorbis tracks from a
[WireFile(CanSeek = true)] action), a build program that registers the audio
crate bundle, and a frontend with one page per feature group and a self-test
page that runs and measures every feature without a person. It has its own
solution (AudioDemo.slnx, not in the root solution), its own tests
(tests/AudioDemo.Assets.Tests) and its own MAINTAINER-README.txt, which says
how to build it, run it and run the self-test. Its sound files were made
with ffmpeg for the sample (backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt).
