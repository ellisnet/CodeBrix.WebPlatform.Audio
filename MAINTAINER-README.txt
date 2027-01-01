================================================================================
MAINTAINER-README: CodeBrix.WebPlatform.Audio
Notes for people and agents MAINTAINING this repository - not for package
consumers
================================================================================

If you are CONSUMING the NuGet package, stop reading and open AGENT-README.txt
instead. Everything below is about the repository itself: how it is laid out,
how it builds, how it is tested, how it is packaged, and the conventions the
source follows.


PURPOSE AND SCOPE
=================
This repository produces exactly one NuGet package, a package that brings a
crate bundle to a CodeBrix.WebPlatform frontend:

    PackageId:  CodeBrix.WebPlatform.Audio.ApacheLicenseForever
    Assembly:   CodeBrix.WebPlatform.Audio
    Project:    src/CodeBrix.WebPlatform.Audio/CodeBrix.WebPlatform.Audio.csproj
    Carries:    the vendored crates (lewton and ogg, the browser binding
                crates wasm-bindgen, js-sys, web-sys and wasm-bindgen-futures,
                and their resolution) and the first-party crate
                codebrix-audio, in one archive, and the generated notices of
                the vendored crates; AudioCrates.Register() registers them.
    License:    Apache-2.0
    Consumer documentation: AGENT-README.txt (repo root)

The package is the audio member of the CodeBrix.WebPlatform family: it brings
the Rust crate for playing pre-recorded sound files in the browser, in step
with the application's graphics, to the Rust frontend of a
CodeBrix.WebPlatform application. The repository follows the model of
CodeBrix.WebPlatform for crate bundles, vendoring and the licence gate (that
repository's MAINTAINER-README.txt is the fuller account); what is particular
to this repository is written here. Its parts:
  - the .NET side: the assembly's one public type, AudioCrates (the
    registration call, the paths of the archive and the notices, the
    package's identity), the crate archive writer and the packing;
  - the Rust folder (src/CodeBrix.WebPlatform.Audio/Rust/): the first-party
    crate codebrix-audio (THE FIRST-PARTY CRATE below), its test audio, the
    crate set, the vendored crates, their upgrade notes and their notices;
  - the maintainer tool (libs/CodeBrix.WebPlatform.Audio.LibraryChecker,
    THE MAINTAINER TOOL) and the tests.
  - the sample application samples/AudioDemo (its own solution and its own
    MAINTAINER-README.txt), which uses the package as any application does
    and is where the browser layer is proven (THE BROWSER PROOF).


THE RULES OF THE PACKAGE
========================
  - CORE, EXACT PIN. The library references
    CodeBrix.WebPlatform.Core.ApacheLicenseForever at an EXACT version
    (Version="[x.y.z.w]"): its crates are chosen against one platform
    release. It references nothing else - never FrontendBuilder from the
    library.
  - THE COUPLING. Family versions are date stamps, and the pin is exact:
    EVERY REPUBLISH OF CORE FORCES A REPUBLISH OF THIS PACKAGE, rebuilt
    against that exact Core (and the crate set re-resolved against that
    release's crates), or an application that updates the platform gets a
    NuGet restore error until it is republished.
  - THE STRICT RULE is checked HERE, so that a consumer never meets it: every
    vendored crate the platform's archive also holds is at the platform's
    version with the same content; none is at a version the platform does
    not carry (LibraryChecker, group "platform"). The browser binding crates
    are the platform's, named by codebrix-audio and the crate set at exactly
    the platform's versions, and vendored here too, so that the repository is
    self-contained.
  - THE FAMILY RULE. The package and its crate name no other member of the
    CodeBrix.WebPlatform family (no package, project or crate); they depend
    on the platform only (LibraryChecker, group "family"). Documents of this
    repository describe other members generically, if at all.
  - LICENCE RULE. Everything a developer clones from this repository is
    available under Apache-2.0 or a more permissive licence. The allowlist
    in tools/licensing/license-allowlist.json is the owner's file: only he
    edits it.
  - NOTHING IS DOWNLOADED at build or test time (NuGet restore excepted). No
    Node.js, no JavaScript of ours, no shell scripts, no GitHub workflow
    files - in vendored trees either (report one found in a crate; never
    delete a file from a vendored crate).


REPOSITORY LAYOUT
=================
    src/CodeBrix.WebPlatform.Audio/          the library project (the only
                                             packable project in the repo)
      AudioCrates.cs                         the registration call, the paths,
                                             the notices, the package's
                                             identity
      InternalsVisibleTo.cs                  the grant to the test project
      AudioCratesArchive.targets             the archive writer (an inline
                                             MSBuild task; never packed)
      buildTransitive/CodeBrix.WebPlatform.Audio.ApacheLicenseForever.targets
                                             copies audio-crates/ into a
                                             consuming project's output folder
      Rust/audio-crates/                     THE CRATE SET: Cargo.toml (names
                                             the crates chosen by name and
                                             their features; never built into
                                             anything), Cargo.lock (the pins),
                                             src/lib.rs (empty on purpose) and
                                             .cargo/config.toml (points cargo
                                             at ../vendor, offline)
      Rust/vendor/                           the vendored crates, one
                                             name-version folder per crate:
                                             the platform's crates byte for
                                             byte the platform's copies (their
                                             masters), the others exactly as
                                             crates.io published them
                                             (VENDORED SNAPSHOTS)
      Rust/codebrix-audio/                   THE FIRST-PARTY CRATE (Cargo.toml,
                                             src/, the test audio under
                                             fixtures/ogg/ with
                                             README-FIXTURES.txt): ours,
                                             carried in the archive in
                                             vendored form
      Rust/vendoring/<library>/              UPGRADE-README.txt: what is
                                             particular to the vendored crates
                                             of each library chosen by name
      Rust/notices/                          notices-header-AudioCrates.txt
                                             (hand-written) and
                                             THIRD-PARTY-NOTICES-AudioCrates
                                             .txt (generated by the gate; see
                                             NOTICES)

    libs/CodeBrix.WebPlatform.Audio.LibraryChecker/
                                             the maintainer tool: the licence
                                             and vendoring gate (THE
                                             MAINTAINER TOOL). Not packable.

    tests/CodeBrix.WebPlatform.Audio.Tests/  the library's tests: the
                                             registration, the archive, what
                                             the package carries, and the
                                             real-materialize tests
                                             (Materialize/)
    tests/CodeBrix.WebPlatform.Audio.Tests.SampleBackend/
                                             the fixture backend the
                                             materialize tests read (never
                                             run)
    tests/CodeBrix.WebPlatform.Audio.LibraryChecker.Tests/
                                             the maintainer tool's tests

    tools/licensing/license-allowlist.json   the approved licences (the
                                             owner's file)

    samples/AudioDemo/                       the sample application: a backend
                                             serving the sound files, a build
                                             program, a frontend with one page
                                             per feature group and a
                                             self-test; its own AudioDemo.slnx
                                             (NOT in the root solution) and
                                             its own MAINTAINER-README.txt

    CodeBrix.WebPlatform.Audio.slnx          the solution: the library, the
                                             maintainer tool and, in the Tests
                                             folder, every test project and the
                                             fixture backend; its Solution
                                             Items folder carries .gitignore,
                                             AGENT-README.txt,
                                             EXTRAS-README.txt, global.json,
                                             icon-codebrix-128.png, LICENSE,
                                             MAINTAINER-README.txt,
                                             README-INDEX.txt, README.md and
                                             THIRD-PARTY-NOTICES.txt

    global.json                              pins the .NET SDK (the family's
                                             file for this repository family)
                                             and selects the
                                             Microsoft.Testing.Platform test
                                             runner. See BUILDING and TESTING.

    .gitattributes, .gitignore               LF line endings everywhere;
                                             binary files (images, packages,
                                             archives, audio files) declared
                                             binary; see GIT AND THE VENDORED
                                             FOLDER

    AGENTS.md, CLAUDE.md, .clinerules, .cursorrules,
    .cursor/rules/agent-readme.mdc, .windsurfrules,
    .github/copilot-instructions.md, .junie/guidelines.md
                                             the AI-agent pointer stubs; all
                                             point at README-INDEX.txt


BUILDING
========
Standard SDK build from the repo root:

    dotnet restore CodeBrix.WebPlatform.Audio.slnx
    dotnet build   CodeBrix.WebPlatform.Audio.slnx
    dotnet build   --configuration Release CodeBrix.WebPlatform.Audio.slnx

The build must report 0 warnings and 0 errors. Target framework: net10.0
only; never retarget.

global.json pins the SDK this repository family builds with (with
rollForward latestFeature and no prerelease SDKs). Unlike most CodeBrix
library repositories, whose global.json selects the test runner only, the
CodeBrix.WebPlatform family pins the SDK; keep the file as it is unless the
whole family moves together.

GenerateDocumentationFile is ON, so every public member must carry an XML doc
comment; fix CS1591 at the source and never add a <NoWarn>.

THE CRATES ARCHIVE. Rust/vendor and Rust/codebrix-audio are NOT embedded and
NOT packed as loose files. The target _CreateAudioCratesArchive (in the
library's project file) writes obj/audio-crates/audio-crates.zip (the
project's intermediate folder; under the artifacts path when a build passes
--artifacts-path) with the task WriteAudioCratesArchive of
AudioCratesArchive.targets - incrementally: only when a file of Rust/vendor
or Rust/codebrix-audio, the crate set's Cargo.lock, the project file or the
task's file is newer than the archive. (Removing a crate makes no file newer;
the lock file changes with every change of the set, which is why it is an
input.) The archive holds the name-version folders at its top and nothing
else: every vendored crate byte for byte, and codebrix-audio in VENDORED
FORM - the folder codebrix-audio-<version> (name and version from its
Cargo.toml), its files except target/, .cargo/ and Cargo.lock (its test audio
included, which its own tests read), and a .cargo-checksum.json GENERATED at
that moment ({"files":{path:sha256},"package":null}, what cargo's directory
sources need). THE ARCHIVE IS DETERMINISTIC: entries in ordinal path order,
one fixed time stamp, no file permissions, so the same files give the same
bytes on any machine and checkout (the platform's build compares the
archive's hash to decide whether to rewrite an application's vendor folder).
WHY AN INLINE TASK: MSBuild's ZipDirectory records file times and the file
system's order and cannot add a generated file; the inline task
(RoslynCodeTaskFactory, part of MSBuild, so no package and no script) can. It
compiles against .NET Standard 2.0, so it uses only what that offers. With no
Rust/vendor folder the archive holds codebrix-audio alone, so that the
project still builds; the tests then skip what needs the vendored crates.
The archive and Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt are None
items that are packed under tools/audio-crates/ and copied to the output
folder as audio-crates/ (so a project reference - the tests - gets them as
well); in a consuming project, the package's buildTransitive targets file
does that copy, with CopyToOutputDirectory IfDifferent - not PreserveNewest,
which would keep the newer archive of a later package when a program moves to
an OLDER version (back from an unpublished build), so that the bundle would
name one version and carry another. The notices item is taken only when the file exists (the
gate writes it). AudioCrates looks for
<application base folder>/audio-crates/audio-crates.zip: that folder name is
a contract.

A CHANGED CRATE AT AN UNCHANGED VERSION IS NOT RECOMPILED by a frontend's
cargo target folder that already built it: every entry of the archive
carries the one fixed time stamp (1 January 1980), and cargo takes a vendored
crate as fixed by its name and version. After changing codebrix-audio without
raising its version (a preview, a local check), delete its compiled files
from the frontend's target folder (the codebrix-audio entries under
target/<profile>/deps, .fingerprint and build), or the whole target folder,
before building the frontend again. The same holds for a vendored crate
whose content changed under the same version - the platform's patched
web-sys replacing crates.io's copy of 0.3.107: delete its compiled files from
every target folder built before the change (with cargo's newer build-folder
layout, target/<target>/<profile>/build/web-sys), or run `cargo clean -p
web-sys` there. (A frontend's own build does this for the platform's crates
by itself: MaterializeAsync removes cargo's record of a platform crate whose
content changed.)

`dotnet build` compiles no Rust: the library project excludes the Rust folder
from its items (DefaultItemExcludes for the vendor and target folders, and
<None Remove="Rust\**" />). The crate is built with cargo, OFFLINE. It cannot
be built from this repository's vendor folder alone: it names the platform's
browser-free crate codebrix-webplatform-types (and through it serde), which
is not vendored here - in a frontend it comes from the platform, through the
patch table the platform's frontend build writes. So the crate is built
against a MATERIALIZED FRONTEND: the real-materialize tests (TESTING) do it
on every run - a wasm32 check of a frontend that uses the crate, and the
crate's own unit tests on the host with the patch line. By hand, take a
frontend materialized by the FrontendBuilder of the Core pin with this
package's bundle registered (its platform/vendor holds the platform's crates
and this package's), and point cargo at it on the command line, from the
repository root (nothing is written into the repository but the crate's
git-ignored Cargo.lock):

    F=<that frontend's folder>
    C="--config source.crates-io.replace-with=\"v\" --config source.v.directory=\"$F/platform/vendor\" --config patch.crates-io.codebrix-webplatform-types.path=\"$F/platform/codebrix-webplatform/types\""
    M=src/CodeBrix.WebPlatform.Audio/Rust/codebrix-audio/Cargo.toml
    CARGO_TARGET_DIR=<a folder outside the repository> cargo build --offline $C --manifest-path $M --target wasm32-unknown-unknown
    CARGO_TARGET_DIR=... cargo clippy --offline $C --manifest-path $M --target wasm32-unknown-unknown
    CARGO_TARGET_DIR=... cargo clippy --offline $C --manifest-path $M --all-targets
    CARGO_TARGET_DIR=... cargo doc --no-deps --offline $C --manifest-path $M --target wasm32-unknown-unknown

Each must report no warning. (The shipped copy of the crate in that vendor
folder is not used: cargo takes the manifest given.) The crate has
`#![warn(missing_docs)]`: every public item carries a doc comment.

THE BROWSER LAYER (src/browser/) compiles for every target, and so do the
binding crates it is built on: a platform build that draws an application's
pages ahead of time compiles the WHOLE application for the build machine, so
what the application names must exist there. A host build (the unit tests)
therefore compiles web-sys, js-sys and wasm-bindgen too. Everything in the
layer that can be decided without a browser lives in the browser-free modules
(track, playback, effects, spatial, analysis::block, analysis::mix, timeline,
...) and is unit-tested on the host; the browser module only carries those
decisions out with web-sys.

OUTSIDE A BROWSER web-sys compiles, and every call of it panics. The layer is
the same code on both machines; what it asks of the browser goes through its
two lowest modules, and these answer there without one (js::IN_A_BROWSER, a
constant: in a browser build nothing of this is left in the .wasm):
  - js.rs      no window (so no listeners, no timers, performance time 0), a
               context state of "suspended", no reported output delay; and
               js::nothing(), the value `undefined` in the place of a context,
               a node or a buffer: it can be held, cloned and dropped;
  - graph.rs   nodes, panners, buffers and parameters that are nothing(),
               connecting and disconnecting nothing, an effect chain without
               nodes.
Above them only what cannot be told that way knows the difference: the audio
clock and the sample rate, a user action, the listener and the parameter
automation (engine.rs), the engine's own frame loop (frame_loop.rs), the shape
of a buffer of own samples and the decoding, which never ends (sounds.rs:
may_decode, which in a browser waits for the attach alone: a load that ended
before it would make the page another one than the one that arrived), the
requests, which nobody is given (streams.rs), and spawn_local (mod.rs), which
drops the task. The result is the engine a browser has before the visitor's
first click, for good. THAT IS THE RULE FOR A CHANGE HERE: whatever an
application can read from the engine in a first draw must be the same on both
machines, or a page that shows it is not attached to but drawn afresh in the
browser. So nothing answers "no sound here" and nothing fails that would not
fail in a browser; an AudioStatus of its own for it would break the rule. What
only runs with audio started (Source, the copies, cutting and fading) is never
reached there and has no such branches. A new method that calls web-sys and can
be called before audio starts goes through js.rs or graph.rs, and gets its line
in src/browser/tests.rs, which calls every constructor and method that an
application reaches in a first draw.

Two browser rules the
self-test caught (keep them): a ramp of an audio parameter runs from its
PREVIOUS automation event - and setting a node's value when it is made is
one - so every fade or ramp sets its starting level explicitly at its start
(declick::GainLevel says what it is), or it drops at once; and a value the
browser applies at once (a waveshaper's curve) may change only once the AUDIO
CLOCK (currentTime) has passed the fade that silenced it, not the scheduled
time, which runs the schedule lead ahead. There is no browser
test harness in the repository (the platform carries no wasm-bindgen-test):
the layer is proven in the sample application's self-test in a browser
(THE BROWSER PROOF below), and by ear on the sample's pages. Its doc examples
are `no_run`: `cargo test` compiles them on the host with the others, and
`cargo test --doc --offline $C --manifest-path $M --target wasm32-unknown-unknown src/browser`
for a browser.

TESTING
=======
    dotnet test --solution CodeBrix.WebPlatform.Audio.slnx

or one project:

    dotnet test --project tests/CodeBrix.WebPlatform.Audio.Tests/CodeBrix.WebPlatform.Audio.Tests.csproj

THE TEST RUNNER IS Microsoft.Testing.Platform (MTP), selected by the "test"
section of global.json at the repo root:

    "test": { "runner": "Microsoft.Testing.Platform" }

Because the setting lives in global.json rather than in the csproj, it applies
to every `dotnet test` run anywhere in the repository. Keep it - without it
`dotnet test` falls back to the VSTest bridge, which xUnit v3 no longer
supports on the .NET 10 SDK. MTP output ends in a "Test run summary:" block.
If `dotnet test --solution` reports that zero tests ran, run a test assembly
directly and read its counts:

    dotnet tests/CodeBrix.WebPlatform.Audio.Tests/bin/Debug/net10.0/CodeBrix.WebPlatform.Audio.Tests.dll

The test projects are xUnit v3 (xunit.v3, xunit.runner.visualstudio and
Microsoft.NET.Test.Sdk) with SilverAssertions for the assertions. No coverage
collector is referenced (the family does not collect coverage). No network is
needed.

Audio.Tests covers the registration (the bundle's name, package and version,
and that registering again changes nothing), the identity (package id,
assembly name, crate name against the project file and the crate's
Cargo.toml; the version and its normalisation), the paths, the messages for a
missing archive and missing notices, and the archive: only name-version
folders at the top, each with its Cargo.toml and .cargo-checksum.json, lewton
and ogg among them, none of the platform's own crates; the archive is the
vendor folder byte for byte plus codebrix-audio and nothing else;
codebrix-audio is its source without build output or lock file, with a
checksum file that lists every other file with its sha256 and no package
checksum; the entries are in path order with one time stamp. What the
package carries (PackageContentsChecks.cs): the root documents, the archive
and the notices under tools/audio-crates, the buildTransitive targets and
what they copy, the exact Core pin and no other reference, the declared
licence - and the newest .nupkg built in the library's bin/ folder, opened:
its entries and the exact Core pin of its nuspec. The tests that need
vendored crates are SKIPPED, with the reason, when there is no Rust/vendor;
the tests that read the repository find it from their own source file's
folder and are skipped when it is not there.

THE REAL-MATERIALIZE TESTS (Audio.Tests, folder Materialize/) run the
platform's own PlatformFrontend.MaterializeAsync, as a build program does,
with AudioCrates.Register() called, against the REAL platform archive and
this package's real archive. The project references
CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever at the Core pin's
version (its buildTransitive targets put the platform's archive beside the
test assembly, and its assembly carries the platform's shared crate with its
browser-free types crate, which Materialize writes into the frontend) and the
fixture backend tests/CodeBrix.WebPlatform.Audio.Tests.SampleBackend (one
small controller, read and never run). ONE frontend is materialized in a
temporary folder for the whole collection (MaterializedFrontend): its
Cargo.toml names the platform's shared crate by path and codebrix-audio at
the version of its Cargo.toml (copied beside the test assembly), and its
main.rs is Materialize/frontend-main.rs. The tests then check:
  - MaterializeResult.CrateBundles reports the "audio" bundle with this
    package's id and version, and only the registered bundles;
  - its AddedCrates and SharedCrates partition the archive's crates; lewton,
    ogg and codebrix-audio are added; every shared crate is one the
    platform's archive holds, and no added crate's name is one the platform
    carries (the strict rule, passed for real); the binding crates the
    archive carries are all shared (one copy);
  - the vendor folder holds exactly one name-version folder per crate of the
    two archives, codebrix-audio's with its checksum file, and the cargo
    configuration points at it, keeps cargo offline and patches
    codebrix-webplatform-types;
  - registering again changes nothing, and a second Materialize of the
    unchanged set does not rewrite the vendor folder (the stamp);
  - `cargo metadata --offline` resolves the frontend from the vendor folder
    alone, codebrix-audio included, with one version of each binding crate;
    and, when codebrix-audio names it, ONE codebrix-webplatform-types, a path
    package (no source) whose manifest is the frontend's own
    platform/codebrix-webplatform/types, which codebrix-audio depends on -
    the proof of one copy and one timeline registry;
  - `cargo check --offline --target wasm32-unknown-unknown` compiles the
    whole test frontend (frontend-main.rs uses the crate's public API and
    reads the platform's timeline registry; the crate's browser layer is
    compiled with it) with no warning from the crate or the frontend;
  - `cargo test --offline` runs the crate's own unit tests ON THE HOST, from
    a copy of the codebrix-audio folder of the materialized vendor folder
    (what ships), resolved from that vendor folder, with a hand-written
    .cargo/config.toml whose [patch.crates-io] points
    codebrix-webplatform-types at the materialized frontend's copy (only
    when the crate names it: an unused patch line makes cargo warn), with no
    warning from the crate.
  The cargo tests are SKIPPED, with the reason, on a machine without cargo
  (or, for the check, without the wasm32 target); nothing needs the
  network, dx, a browser or a container. COSTS: the one Materialize unpacks
  both archives into the temporary folder; the cargo check (a cold check of
  the frontend for wasm32) and the cargo test (a cold host build of the
  crate's dependencies) are the slowest tests. The crate-bundle registry is
  process-wide: the only bundle any test of the project registers is this
  package's own, which keeps the tests independent of their order. A new
  part of the crate's public API gets a use in frontend-main.rs, so that the
  wasm32 check compiles real use of it.

The LibraryChecker tests run the gate's checks on small made-up trees and
the whole gate against this repository, group by group (they need cargo,
offline).

THE CRATE'S OWN TESTS run on the host with cargo, offline, against a
materialized frontend as above (the real-materialize tests run them on every
`dotnet test`; the tests sit beside the code, as #[cfg(test)] modules, and the
examples in the doc comments run as doc tests):

    CARGO_TARGET_DIR=... cargo test --offline $C --manifest-path $M

They write codebrix-audio/Cargo.lock (git-ignored). They read the test audio
in codebrix-audio/fixtures/ogg/
(compiled in with include_bytes!), and use lewton's own blocking reader
(OggStreamReader, through a dev-dependency that turns on lewton's `ogg`
feature) as the bit-for-bit reference for the push decoder. What they cover:
format sniffing; Ogg page search (resynchronising, CRC, damage); every
packet's block size against lewton's own count; decoding of every test file
bit for bit against the reference, in pieces of awkward sizes and thin
slices, with exact lengths, the start trim and the end trim; starting on
every page in the middle; refusing other codecs, non-Ogg bytes and a second
logical stream; the seek planner on many targets (exact first sample and
samples, request counts, a tiny file, a known layout, small ranges, a chained
file, a changed file); the resampler (piecewise equals in one go, a steady
tone clean and continuous across every join, aliasing, pass-through); the
ledger (exact times, release, discard, both underrun policies, the end); the
loop feed; the timeline (hand-over without a jump, pause, interruption,
carrying on with frame time, seek, rate, output delay, offset, a stopped
timeline standing still while a new output delay waits for it to run, an
audio-clock time turned back into timeline time as the exact inverse); the analysis and its FFT, the analysis of a
whole sound built in slices, and the mix of several analyses; raw samples and
the hook; mixing state; the pipeline end to end; the stream request protocol
(OggTrack against an in-memory server: a file that cannot seek, a seekable
one learning its length, the size arriving with the first answer, an exact
seek with few requests, a second seek cancelling the first download, gapless
loop sections and whole-track loops with nothing kept, a late start joining
in position, the waiting policy (also before the start), the decoding
budget, a file changed between the ranged reads and a download or between
two downloads, bytes that are not Ogg, resampling, analysis ahead, a file
cut out of a live stream played as a track of its own, a track moved in
time without a new download, and what a track that has ended still holds;
THE BOUNDED READS of a seekable file: never more than the budget (or one Ogg
page) plus one part undecoded or on the way, one part outstanding per pass,
the parts covering the file exactly to its last byte, parts beginning small
and doubling, gapless loops read in parts, a seek taking back a part not yet
handed out and cancelling one being fetched, an answer from the wrong byte,
an empty one, one past the file's end and one with a new ETag, a change of
the setting for what is read next; the in-memory server answers parts a
chunk at a time, as slowly as its downloads, and the timeline-event matrix
below runs on parts),
A STREAM IN EVERY STATE MET BY EVERY TIMELINE EVENT
(src/track/tests/timeline_events.rs: not started, waiting for data,
playing, underrun, ended, failed and stopped, against the start of audio,
pause and resume, seeks back, forward, before the start and past the end,
rate changes, interruptions, the hidden page, and the CUTS - a stop, a
close, stop-all and a seek, with their de-click fades; the matrix of which
test covers which cell heads the module - a new state or event gets its row
or column there and a test)
and RawTrack (samples pushed before it starts taken over several frames,
pushed with how far ahead it wants them, and PULLED from a source just in
time); a hook's change heard within the schedule-ahead time while seconds
are held decoded ahead (and the long value still there); a stream giving up
waiting for good; the de-click decisions (src/declick.rs: which pieces a cut
fades, stops or drops, and the output gate around the suspension - ten faded
pauses moving the timeline against the sound by nothing); BEAT TIMING
(src/analysis/timing_tests.rs: clicks, low thumps and a soft-attack ding at
known sample positions - each onset's stamp error, how much audio past it
the detector needed, the times "beat" is answered; `-- --nocapture` prints
the numbers) and the exact nearest-beat times; the application offset
taken over gradually (pictures told a later time, sound not moved, no move
counted, a paused timeline standing still);
the effect, positional and playback arithmetic (the position a copy reports:
waiting before its real start, round its loops, standing still with a paused
timeline, None once it has ended; a copy paused and resumed: from the position
it stood at, in a loop section, before its start, what is left of its play
time; A COPY'S SPEED (src/speed.rs): positions, ends and loops under a changing
speed, and what the browser is told across a change of the timeline's rate); ONE STREAM PAUSED as the browser layer pauses one (what was handed over
cut at the pause to the sample and kept, nothing updated or asked for, the
track and the kept samples moved by the pause's length): every sample once, in
order, across the pause, read on from where it was in both ways of reading, a
loop paused just before its wrap still gapless; the timeline's rate changes
timed on the audio clock; the conversions to the platform's timeline types;
and THE BROWSER LAYER OUTSIDE A BROWSER (src/browser/tests.rs): the engine made
and asked everything a first draw may ask, sounds, plays, streams, effects,
the providers, the frame loop and a spawned task - nothing panics, nothing
plays, and what is reported is what a browser's engine reports before the
first click; and the wait in front of the decoding, as it is in a browser.

MEMORY IN THE TESTS. The test binary's allocator counts, per thread, what is
allocated and not yet freed (src/test_memory.rs, compiled into the tests
only), so that a test can state how much a value holds: the tests of what an
ended track keeps and of the parsed headers' size print their numbers
(`-- --nocapture`).

THE FILE CUT OUT OF A LIVE STREAM (fixtures/ogg/mono-22050-q0-clicks-cut-
from-30s.ogg) is not encoded but cut with ffmpeg's stream copy from another
test file, the original timestamps kept (README-FIXTURES.txt has the
command): its granule positions begin far above 0, and the tests check that
it decodes, seeks and loops as a track of its own, sample for sample the
original's.

THE DECODING SPEED is measured by an ignored test (a measurement, not a
check), run by hand, optimised:

    CARGO_TARGET_DIR=... cargo test --offline --release $C --manifest-path $M -- --ignored --nocapture decoding_speed

It prints how many times faster than real time the push decoder (and, for
comparison, lewton's own reader) decodes three of the test files natively.
The browser (WebAssembly) measurement is the sample's self-test check
"decoding speed" (THE BROWSER PROOF).


THE MAINTAINER TOOL
===================
libs/CodeBrix.WebPlatform.Audio.LibraryChecker (assembly LibraryChecker) is
this repository's licence and vendoring gate, on the model of
CodeBrix.WebPlatform's tool, reduced to what this repository holds. It finds
the repository root by the .slnx and the allowlist, and runs from the
repository:

    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker
    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker -- <group>
    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker -- notices --write
    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker -- revendor --plan
    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker -- revendor
    dotnet run --project libs/CodeBrix.WebPlatform.Audio.LibraryChecker -- revendor --update

It references CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever at
the Core pin's version: its archive of the platform's crates (copied beside
the tool), its Cargo.lock and the source of the platform's shared crate (in
its assembly) are what the crates are compared with; that archive is also
the MASTER copy of every crate the platform provides (VENDORED SNAPSHOTS,
THE MASTER-COPY RULE). The checks run cargo offline and only as `cargo
metadata` in the crate set's folder (they build nothing); `revendor` runs
cargo in scratch folders outside the repository (below). Its check groups:

    no-node    nothing of ours uses Node.js (manifests, node_modules,
               JavaScript or TypeScript sources) outside samples/ and the
               vendored crates
    vendor     Rust/vendor holds exactly the crates the crate set's lock
               names, every file as its checksum file records it; THE
               MASTER-COPY RULE: every crate is IDENTICAL TO ITS MASTER
               where an upstream package provides its name (here the
               platform: the same version and the same .cargo-checksum.json
               as the copy in the platform's archive - also where the
               platform's copy differs from what crates.io published, as a
               patched crate does), and AS CRATES.IO PUBLISHED IT only where
               none does (its checksum file records the package checksum
               the lock records); git ignores no vendored file; no GitHub
               workflow files outside the vendored crates (the vendored
               crates that carry upstream ones are listed as a note)
    platform   THE STRICT RULE against the platform's archive; THE BINDING
               CRATES: every one of wasm-bindgen, js-sys, web-sys and
               wasm-bindgen-futures that codebrix-audio names is named at
               exactly the platform's version, named by the crate set at
               that version and vendored at it; THE CORE PIN equals the
               platform version the tool compares against; and a REPORT,
               never a failure, of which of the platform's RELEASED web-sys
               features codebrix-audio's Cargo.toml names (the features whose
               binding files carry declarations crates.io's web-sys hides
               behind --cfg=web_sys_unstable_apis and the platform's patched
               copy has without it; the list is the referenced
               FrontendBuilder's PlatformCrates.ReleasedWebSysFeatures). A
               feature in that list may carry stable declarations too, so
               the report says which released features a frontend that uses
               the crate switches on, not which released declarations the
               crate calls
    first-party
               codebrix-audio is ours (license Apache-2.0, publish = false,
               a name no third-party crate has), and every dependency (in
               every dependency table, the target-specific ones included) is
               at an EXACT version the vendored or the platform's crates
               carry; the platform's own shared crates,
               codebrix-webplatform-types and codebrix-webplatform, at
               EXACTLY the version their manifests have in the referenced
               FrontendBuilder - never by path; the crate is exempt from the
               licence audit and absent from the generated third-party
               notices (that is what "ours" means)
    family     THE FAMILY RULE: every project file outside samples/
               references, of the CodeBrix.WebPlatform.* packages, only the
               platform's and this repository's (the library only Core);
               every project reference stays inside the repository; the
               crate names, of the codebrix-* crates, only the platform's
               types crate; the crate set and the vendor folder none
    licenses   the crates compiled into a wasm32 application against the
               "everywhere" tier, every vendored crate against the vendored
               tier, the crate folders scanned for licence files the crates
               do not declare; every vendored crate audited
    notices    THIRD-PARTY-NOTICES-AudioCrates.txt is the header plus what
               the audit produces (`notices --write` regenerates it); the
               header and the generated file state that codebrix-audio is
               ours under Apache-2.0, name every crate the crate set chooses
               by name and, while lewton is vendored, credit stb_vorbis; the
               project packs the file beside the archive
    documents  every path README-INDEX.txt lists exists; the root
               THIRD-PARTY-NOTICES.txt points at the generated notices and
               names every crate the crate set chooses by name

Exit code 0 when every check passes, 1 when one fails, 2 for a usage error.
Run it before every commit that touches the crate set, the vendor tree, the
first-party crate's manifest, the notices or the Core pin.

`revendor` re-takes the vendored crates under THE MASTER-COPY RULE (the
owner's, for every CodeBrix.WebPlatform.* repository): a crate an upstream
package provides is taken from THAT package's crates - its MASTER copy, the
copy of the furthest-upstream package that provides the name - and NEVER from
crates.io; only crates no upstream package provides are fetched from
crates.io. The Audio package depends on the platform only, so its masters
are the crates of the platform's archive that the referenced FrontendBuilder
copies beside the tool (frontend-crates/platform-crates.zip, the release the
Core pin names). cargo alone cannot do that (`cargo vendor` downloads every
crate of a lock), so it runs in scratch folders outside the repository, with
a cargo home folder of its own:
  1. the masters are unpacked; a copy of the crate set's Cargo.toml and src/
     gets, in its cargo configuration, a [patch.crates-io] table that names
     every master crate by path, and as its lock the set's current Cargo.lock
     without the master crates' entries;
  2. `cargo update --workspace` resolves (from the crates.io index only: no
     crate is downloaded). A crate of a name the platform provides that
     cargo would still take from crates.io (a requirement the platform's
     version does not meet) STOPS the run here, before anything is
     downloaded, naming the crate, what needs it and what the platform
     carries;
  3. `cargo vendor --locked --versioned-dirs` downloads the crates no master
     provides, and only those (the scratch cargo home's download cache is
     checked);
  4. a second copy of the set, whose cargo configuration replaces crates.io
     with one directory source (the masters and the downloaded crates),
     resolves OFFLINE the lock that is kept (every crate a crates.io entry,
     with the checksum its checksum file records); it must hold exactly the
     crates of step 2;
  5. Rust/vendor is brought in step: every crate folder already identical to
     its source (the master's folder, byte for byte, or the downloaded one)
     is left untouched, any other is replaced, folders no longer needed are
     removed; the set's Cargo.lock is rewritten only when it differs.
It prints where each crate came from, what was downloaded and what changed;
a run that changes nothing leaves git status clean. It needs the network only
for the crates no master provides (lewton, ogg). By default it keeps those at
their locked versions while they still meet the requirements; `--update`
lets them move to their newest compatible versions (then compare the new lock
with the old one: only the intended entries may differ). The platform's
crates are always at the platform's versions. `revendor --plan` prints, from
the current lock and without running cargo or changing anything, which
crates would come from the platform and which from crates.io - run it before
a revendor. WHEN THE PLATFORM CARRIES A CHANGED CRATE (a new release moved a
crate, or the platform carries a patched copy of one, whose checksum differs
from crates.io's): the next revendor copies it from the platform's archive,
and the vendor check accepts it because it is identical to its master.

WHEN THE GATE REJECTS A LICENCE: never add a licence to the allowlist (the
owner's file); drop the crate or the feature that brings it, or take it to the
owner.


PACKAGING AND PUBLISHING
========================
GeneratePackageOnBuild is true, so every build of the library project emits a
fresh .nupkg (src/CodeBrix.WebPlatform.Audio/bin/<Configuration>/, or the
artifacts path's package folder).

Versioning is the CodeBrix date-stamped scheme, computed in the csproj from
System.DateTime.UtcNow as 1.<years-since-base>.<day-of-year>.<minute-of-day>.
It is monotonically increasing but is NOT SemVer, so major/minor say nothing
about API compatibility. Two builds inside the same UTC minute produce the
SAME version - never publish two packages from one minute. To re-baseline the
minor number, change _VersionBaseYear in the csproj. Do not replace the
version block with a literal <Version>. AudioCrates reads the package version
it registers FROM THE ASSEMBLY (the informational version, without build
metadata, written as NuGet writes a package version), so the bundle always
names the real package version.

What ships inside the nupkg:
    the assembly and its XML documentation
    icon-codebrix-128.png    (PackageIcon)
    README.md                (PackageReadmeFile)
    AGENT-README.txt         (the consumer guide, taken from the repo root)
    THIRD-PARTY-NOTICES.txt  (the ROOT file - see NOTICES)
    tools/audio-crates/audio-crates.zip   (vendored crates + codebrix-audio)
    tools/audio-crates/THIRD-PARTY-NOTICES-AudioCrates.txt
    buildTransitive/CodeBrix.WebPlatform.Audio.ApacheLicenseForever.targets
The folder name audio-crates/ is a contract (the registration call opens the
archive there). MAINTAINER-README.txt, EXTRAS-README.txt and
README-INDEX.txt are repo-only and are NOT packed. Look in the nuspec: Core
"[x]".

Never publish a package built without its crates or without the generated
notices: run the gate first, and look inside the .nupkg. Publish it after the
Core it pins is on nuget.org. PackageLicenseExpression is Apache-2.0 and
PackageRequireLicenseAcceptance is true. Jeremy publishes the package; agents
never publish.


THE PLATFORM'S PACKAGES
=======================
The CodeBrix.WebPlatform packages are referenced as NuGet packages, never as
projects of another repository. Their version is set in:
  - the Core pin of the library project (exact: Version="[...]");
  - every FrontendBuilder reference: the maintainer tool's project and the
    test project.
All of them name the ONE version of the platform's packages. They are
PUBLISHED packages and come from nuget.org only: there is no local package
feed (no nuget.config, no folder of local .nupkg files, no
RestoreAdditionalProjectSources), and nothing here ever names a platform
version that nuget.org does not serve.

WHEN THE PLATFORM IS REPUBLISHED: set the new version in all of those,
re-vendor from the new platform's crates (`LibraryChecker revendor --plan`,
then `LibraryChecker revendor`, THE MAINTAINER TOOL: every platform crate is
copied from the new release's archive, its master), set codebrix-webplatform-types in
codebrix-audio's Cargo.toml to the version the new FrontendBuilder carries
(the gate's first-party group says so) and the binding crates to the
platform's versions (the platform group says so), raise codebrix-audio's
version, run the gate and rebuild; then publish this package again (its Core
pin is exact).


CODING CONVENTIONS
==================
  - Nullable reference types are OFF. Never use '?' on reference types
    (string?, MyClass?) and never use the null-forgiveness '!' operator.
    Value-type nullables (int?, MyEnum?) are fine.
  - No <ImplicitUsings> and no global usings: every file lists its own using
    directives at the top, System.* first, alphabetical within each group.
  - File-scoped namespaces only (namespace X;), never block-scoped. No
    fabricated banner comments at the top of new files.
  - <GenerateDocumentationFile> is ON - XML doc comments are required on
    every public member. Fix CS1591 at the source; <NoWarn> is forbidden.
  - InternalsVisibleTo grants live in InternalsVisibleTo.cs at the project
    root, never in the csproj.
  - Source is organized into sub-folders / sub-namespaces as soon as the root
    has more than a handful of files that group naturally.
  - Tests: xUnit v3 with SilverAssertions' fluent form. Test files named
    <ClassUnderTest>Tests.cs (descriptive names for files that check several
    things together, such as PackageContentsChecks.cs, and for helpers).
    Method names MemberName_snake_case_description or plain snake_case;
    multi-statement tests carry //Arrange //Act //Assert comments,
    single-statement tests are expression-bodied; every cancellable call is
    passed TestContext.Current.CancellationToken.
  - The library project carries the canonical date-stamped version block; do
    not replace it with a literal <Version>.


VENDORED SNAPSHOTS
==================
Rust/vendor holds point-in-time snapshots of crates (`cargo vendor
--versioned-dirs` form, each folder with its .cargo-checksum.json): every
crate the platform provides as a byte-for-byte copy of the platform's (its
MASTER copy), every other crate exactly as crates.io published it. They are
never edited: cargo records a checksum for every file and refuses to build
from a crate whose files no longer match. Do not put notes or patches inside
a vendored crate folder; what we know about them lives in
Rust/vendoring/lewton-ogg/UPGRADE-README.txt (where each crate came from, its
checksum, the features chosen and why, what was verified in its source).
Read it before changing the crate set.

THE MASTER-COPY RULE (the owner's, for every CodeBrix.WebPlatform.*
repository): if package C depends on package B, B's crates are the master
copies of those crates for C; if B depends on package A, A's copy of a crate
A provides is the master for B and for C. This package depends on the
platform only, so the platform's crates are its masters: a crate the
platform provides is NEVER taken from crates.io, here or by a revendor, and
the gate checks it against the platform's copy, not against crates.io (THE
MAINTAINER TOOL). Keeping private copies of the masters in this repository's
vendor folder is fine (it keeps the repository self-contained; a frontend
still gets one copy of each). A package of the family that builds on this
one treats this package's crates as its masters in the same way.

THE CRATE SET decides the crates: Rust/audio-crates/Cargo.toml names lewton
(default features OFF) and ogg (its default features, none) at exact
versions; its Cargo.lock fixes them and what they bring (byteorder and
tinyvec). EVERY crate the lock names is vendored, nothing else: lewton's and
ogg's async features (futures 0.1, tokio-io, bytes 0.4) are off and not
vendored, and so are tinyvec's optional crates. byteorder and tinyvec are the
PLATFORM's crates, byte for byte the platform's own copies (the master-copy
rule; and the platform's strict rule for crate bundles: a shared crate at
the platform's exact version and content); a revendor takes them from the
platform's archive, so that they stay so. Nothing comes from crates.io at build time; the
crates were fetched from it once, to vendor them. Adding a crate or a feature
is a new crate set: the owner approves it first, and the licence files inside
every new crate are READ before it comes in.

UPGRADING A VENDORED LIBRARY: the owner approves first; only stable releases
from crates.io; read the release notes and the new Cargo.toml; change the
exact version in the crate set and in codebrix-audio; `LibraryChecker revendor
--plan`, then `LibraryChecker revendor` (THE MAINTAINER TOOL: the platform's
crates from the platform's archive, only the others from crates.io); read the
licence files of every crate new to the lock; bump codebrix-audio's version; update
the notices (NOTICES) and run the crate's tests (TESTING) and the speed
measurement. The UPGRADE-README says what is particular to these crates.

The crate set also takes the browser binding crates (wasm-bindgen, js-sys,
web-sys, wasm-bindgen-futures) at the platform's versions, vendored the same
way, so that the repository stays self-contained
(Rust/vendoring/web-bindings/UPGRADE-README.txt). The platform's web-sys is
PATCHED (the platform's MAINTAINER-README, THE PLATFORM CRATE PATCHED BY
RULE: web-sys; lines `#[cfg(web_sys_unstable_apis)]` removed in front of the
declarations that only add to the crate, and a notice of the change at the
top of every file so changed - Apache-2.0 section 4(b), the licence elected
for web-sys - nothing else changed), so the copy here is that patched copy, notices
included, not crates.io's: its .cargo-checksum.json records the patched
files' hashes and keeps crates.io's package checksum, and the crate set's
Cargo.lock is the same as with crates.io's copy. The generated notices' header
and the root THIRD-PARTY-NOTICES.txt say that web-sys is modified and how.
codebrix-audio uses a released declaration, when it needs one, by naming its
web-sys feature - never with --cfg=web_sys_unstable_apis and never with
bindings of its own. The maintainer tool checks
the vendor folder against the lock and the masters, the strict rule and the
binding crates' versions (THE MAINTAINER TOOL); `LibraryChecker revendor`
re-takes them from the platform's archive.


THE FIRST-PARTY CRATE
=====================
Rust/codebrix-audio is the crate `codebrix-audio`, written here: Apache-2.0
under the repository's LICENSE, publish = false, every dependency at an exact
version the vendored crates (or, for codebrix-webplatform-types, the
platform) carry. Change `version` in its Cargo.toml whenever its content
changes in a package that ships (cargo treats a vendored name and version as
unchanging). Its BROWSER-FREE part - plain Rust that builds and is tested on
the host and builds for wasm32-unknown-unknown:
  - format      which decoder a file goes to, from its first bytes (Ogg here,
                everything else to the browser), and which codec an Ogg file
                carries (Vorbis only; Opus and FLAC in Ogg are refused).
  - ogg_pages   finding and checking Ogg pages in bytes that start anywhere
                (capture pattern, header, CRC through the ogg crate).
  - vorbis      PUSH decoding: bytes in pieces of any size, samples out
                (planar f32, one vector per channel) with exact positions
                from the granule positions, counted from the file's first
                sample (a file cut out of a live stream, whose granule
                positions begin far above 0, starts at 0 too), a slice at a time (at most N
                samples, or N milliseconds of audio, or until the caller's
                own budget says stop); the three headers; the start and end
                trims; decoding from the audio start or from a page in the
                middle with samples before a target dropped; gaps after
                damage. One logical stream only: a second one (chained or
                multiplexed) is refused.
  - seek        the five-step seek over ranged reads as a state machine with
                no I/O (headers, length from the end, a proportional guess,
                corrections, the plan), robust to landing mid-page, tiny
                files, targets at 0 and at or past the end, chained files
                (refused) and a file that changed between requests (ETag).
  - resample    the continuous windowed-sinc resampler (three qualities, any
                two rates, any number of channels, state carried across
                pieces).
  - schedule    the ledger: exact start times from the sample count, buffer
                ahead, release for scheduling, discard as played, underruns
                with the two policies; what a paused stream keeps of a piece
                it had handed over (ScheduledPiece::heard_from, moved_by).
  - looping     whole-track loops and loop sections, the early request of
                the next pass, cut and join without a seam.
  - timeline    the one continuous timeline as pure arithmetic (frame time
                until audio starts, the hand-over, pause, resume,
                interruption, seek, rate, time as heard, output delay,
                application offset).
  - analysis    waveform, spectrum bands (own FFT), loudness and beats
                (spectral flux, adaptive threshold) over a fixed ring.
  - raw         the developer's own samples (a block as a sound, a stream
                pushed piece by piece) and the processing hook.
  - pipeline    one streamed track's path: hook, loop feed, resampler,
                ledger, analysis.
  - mixing      groups, volumes, mute, master, the copy limit, fades and
                cross-fades, pan, the memory loaded sounds hold.
  - track       one streamed track end to end: the request protocol with the
                application (fetch a range, stream from an offset, cancel),
                the decoders of each loop pass, seeking, the pipeline, its
                generations (a seek starts a new one), how a seekable file is
                read on (SequentialReads: bounded ranged reads by default,
                one at a time within a budget - a browser does not hold an
                open-ended download back -, or one open-ended download per
                pass); OggTrack and RawTrack.
  - playback    the timing of a loaded sound's copy (loops, ends, where it is
                at a time, the position it reports - waiting at its first
                position before its real start, None once ended -, a copy
                paused and resumed (PausedCopy), late starts before audio
                started).
  - speed       the speed of one copy as a curve in timeline time (pieces that
                hold or go along a straight line), its integral - how much of
                the sound has been played by a time - and back; what the
                browser's playbackRate is told for it (the speed times the
                timeline's rate, on the audio clock). A copy is its timing at
                its start and such a curve (CopyRun): the public CopyTiming
                knows one steady speed.
  - effects     the browser's built-in effects as data, parameter ranges, the
                distortion curve.
  - spatial     the listener and positioned-sound settings (axes, units,
                distance models).
  - error       AudioError, in plain words.
  - analysis::block and analysis::mix: a whole loaded sound's analysis
                (built in slices) and the mix of several analyses into what
                is heard.
Its data types line up with the platform's timeline module: TimelineState
IS the platform's type (re-exported by the timeline module, so the engine's
state compares directly with a provider's), and so is the browser layer's
SoundId; Analysis has AudioAnalysis's fields and converts trivially. A type
of the public API that stands for one of the platform's is the platform's
own, re-exported, wherever the two would carry the same thing.

PAUSING ONE STREAM OR ONE COPY (the browser layer): a stream paused at a time
cuts what it handed over there with the de-click fade, keeps what lies after
the pause as samples again (read back from the buffers it handed over - so a
pause holds at most the schedule-ahead time twice) in front of what it had not
handed over, and is not updated while paused; its resume moves the track
(OggTrack::shift_time / RawTrack::shift_time) and the kept pieces by the
pause's length and fades the first one in. A paused stream is skipped by the
timeline's moves (reposition), the waiting policy and the analysis; its
position and state are read at its pause time. A paused copy fades out, its
source stopped after the fade, and is started again from its PausedCopy as a
new source node. The engine-wide pause is untouched.

THE BROWSER LAYER, src/browser/ (outside a browser: BUILDING): the engine
(AudioEngine: one AudioContext, the timeline on it, the first-user-action
listeners, page visibility, interruptions, the reported output delay by
reflection - web-sys does not bind outputLatency or baseLatency), loaded
sounds (Ogg/Vorbis through vorbis in slices, everything else through
decodeAudioData, raw blocks; named registration, copies, the copy limit),
streams (OggStream and RawStream around track: the request loop, the pump,
pieces turned into AudioBuffers started on exact sample boundaries and
placed again when the timeline's mapping changes), the mixing graph (gain
per sound, groups, master; stereo and 3D panners; effect chains; AudioParam
automation at exact times), analysis, the frame tick (AudioEngine::tick: what
the engine's own loop does each frame, for an application that drives the
engine from its own frame loop; making the engine starts no loop) and the
frame-loop helper built on it, and the clock
and sound providers registered with the platform's timeline registry (by
weak reference; unregistered when the engine is dropped). Its dependencies:
the platform's browser-free types crate (codebrix-webplatform-types, by name
at an exact version, resolved through the platform's patch table - never by
path and never the main platform crate; it is a normal dependency, used by
the browser-free conversions too) and the binding crates. The crate travels in the package's crate archive (BUILDING,
THE CRATES ARCHIVE) and is built and tested in a real materialized frontend
by the materialize tests (TESTING). A new part of the browser API gets a use
in tests/CodeBrix.WebPlatform.Audio.Tests/Materialize/frontend-main.rs.

NO BACKEND CODE AND NO FETCHING: the crate never talks to the network; the
application hands it bytes (whole files, stream pieces, ranged parts).

THE BROWSER PROOF. The sample samples/AudioDemo carries a self-test page
(/self-test?selftest) that exercises every part of the engine in a real
browser and MEASURES what the browser played, from a recorder on the
engine's output (AudioEngine::connect_output into a script processor node,
calibrated with a reference click started at an exact audio-context
sample): sounds starting on their sample, joins between stream pieces (a
steady tone's sine residual), seeks landing on the exact sample (the
processing hook's samples against the whole file decoded in the page),
seamless loops, pause/resume cycles and long streams against the timeline
(a click track), rate, levels of groups, mutes, fades, pans and positions,
the effects, the underrun policies against a slow server, a file that
changes, a file cut out of a live stream, the joins at rates 2 and 0.5, the
hidden page, interruptions, a loaded sound's reported position (its real
start against an exactly placed copy, loops, pause, a play asked for while
paused, the end), one stream and one looping copy paused and resumed (their
clicks after the resume where they lay before the pause, moved by its length;
nothing asked for or heard while paused; the position standing still), a
seekable track read in bounded parts (counted in the
backend's own request log against the playing position: no open-ended
download, never far ahead, nothing asked for while paused, the reads after a
resume following on), the decoding speed in WebAssembly. Where the
recorder's own timing cannot be trusted (it misses blocks, most of all in a
context the browser resamples, &rate=44100), the measurement is RELATIVE: a
reference click started straight on the context for the same timeline time,
in the same recording (pause and resume), or the timeline's arithmetic read
against the audio context's clock. The clock check also reports what the
browser's getOutputTimestamp would give, raw and through the engine's fit,
beside the engine's own clock.
It ends with the page title "DONE n passed, m failed". Run it after every
change of the browser layer, in a headless Chrome as the sample's
MAINTAINER-README.txt (THE SELF-TEST) says, with a package built from the
working tree: build the library in Release (a new date-stamp version),
point the sample's AudioPackageVersion at it (restoring from the folder the
package was put in), delete codebrix-audio's compiled files from the
frontend's target folder, build the sample and run its backend. Runs worth
making: the default; &rate=44100 (the resampler against the context);
&click without the autoplay switch (the first action); &hide in both
hidden-page modes. What only an ear can judge stays for a listening
session.


NOTICES
=======
THE ROOT THIRD-PARTY-NOTICES.txt is packed into the package, so it is short
and written by hand: what the LICENSE covers, an entry for the vendored
crates that names each crate the crate set chooses by name, with a pointer to
the GENERATED notices that travel with them, and the test audio. Never paste
generated text into it (the gate's documents group checks the pointer and the
names).

THE GENERATED FILE Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt is the
hand-written header notices-header-AudioCrates.txt plus what the gate's
licence audit produces (`LibraryChecker notices --write`): Part 1, the crates
compiled into an application that uses codebrix-audio, Part 2, the crates
carried but not compiled in (build scripts, procedural macros, other
targets), each with its declared licence, the licence used, source, checksum
and licence files, and each distinct licence text, copied unchanged from the
crates' own files. Edit only the header; regenerate after every change of the
header or the vendor folder, and read the difference. It is packed into the
package and handed to applications by AudioCrates.ReadNotices.

THE HEADER says that codebrix-audio is this repository's own code under
Apache-2.0 (it is not listed), what each crate the crate set chooses by name
is for, and what the generator cannot read from the crates: lewton's inverse
MDCT is a close translation of stb_vorbis's (credited while lewton is
vendored). The gate's notices group checks those.

The root LICENSE covers the code written here. Do not describe the
repository as "Apache-2.0" without that qualification anywhere.


GIT AND THE VENDORED FOLDER
===========================
Two things would silently break a clone, so the repository guards against
both:
  - LINE ENDINGS. .gitattributes keeps text files LF everywhere, declares the
    binary types (the test audio among them), and marks the vendor tree
    (src/CodeBrix.WebPlatform.Audio/Rust/vendor) `-text`, so git never
    touches a byte in it (the checksums cover the exact bytes).
  - IGNORED FILES. The last line of the root .gitignore un-ignores everything
    inside the vendor tree, because a general ignore rule (bin/, debug/,
    *.log ...) would otherwise hide a file a vendored crate needs. Check by
    hand with `git status --ignored --porcelain`: nothing inside the vendor
    tree may be listed. Keep that line LAST (a new vendor tree adds its line
    there).
The gate's vendor group asks git and fails if any vendored file is ignored.
Never commit: the target folders (codebrix-audio's, the crate set's),
codebrix-audio's Cargo.lock, bin/ and obj/ (the crate archive is written
under obj/); the root .gitignore covers them. The crate set's
Cargo.lock IS committed (it is the pin).


PROVENANCE AND VENDORED SOURCES
===============================
The assembly contains no third-party source. The repository CARRIES
third-party code outside the assembly: the vendored crates in
src/CodeBrix.WebPlatform.Audio/Rust/vendor, shipped in the package as an
archive, recorded in the generated notices
Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt (NOTICES) and in the
UPGRADE-README.txt files under Rust/vendoring/. codebrix-audio, shipped in the
same archive, is first-party. The test audio in
Rust/codebrix-audio/fixtures/ogg was generated for the repository (synthesised
tones, sweeps, noise and clicks, encoded with the development machine's
Vorbis encoder) and is covered by the repository's LICENSE;
README-FIXTURES.txt beside it says how each file was made.
THIRD-PARTY-NOTICES.txt is updated whenever any of this changes.


NOTES
=====
  - LICENSE, .gitignore, .gitattributes and global.json are the family's
    files for this repository family; keep them as they are, apart from the
    rules for the Rust material at the end of .gitignore and .gitattributes
    (GIT AND THE VENDORED FOLDER).
  - The AI-agent pointer stubs at the repo root are byte-for-byte copies of
    the canonical family versions (the CodeBrix.SkiaSvg repository); they are
    not per-repo content and are never edited here.
  - Everything in the repository uses LF line endings (.gitattributes).


================================================================================
END OF MAINTAINER-README
