================================================================================
README-INDEX: CodeBrix.WebPlatform.Audio
Map of the README files in this repository
================================================================================

If you are an AI coding agent: find the NuGet package you are consuming below
and read its AGENT-README file in full. Read MAINTAINER-README.txt only if you
are changing this repository itself.

AGENT-README FILES (consumer documentation, one per NuGet package)
------------------------------------------------------------------
  AGENT-README.txt
      CodeBrix.WebPlatform.Audio.ApacheLicenseForever - the Rust crate
      codebrix-audio (sound for pre-recorded files in the browser, in step
      with the application's graphics) and the third-party crates it builds
      on, carried as one archive with their notices, and the one call a build
      program makes to register them as a crate bundle for a
      CodeBrix.WebPlatform frontend.

BLUEPRINTS (how-to recipes drawn from the sample applications)
--------------------------------------------------------------
  BLUEPRINTS-Index.md
      Where to start: what the blueprints are, the conventions their code
      blocks follow, the list of blueprint files and every recipe by title.
  BLUEPRINTS-<Topic>.md
      One file per topic; each recipe says when you want it, gives the
      code and names the sample file it came from. The index lists them.
  BLUEPRINTS-NotYetCovered.md
      The topics no sample application demonstrates yet.

MAINTAINER AND EXTRAS
---------------------
  MAINTAINER-README.txt
      Building, testing, packaging, versioning and provenance notes for
      maintainers: the crate archive, the first-party crate, the vendored
      crates, the maintainer tool and the notices.
  EXTRAS-README.txt
      The tests, the maintainer tool, the sample application and other
      non-package content in this repository.
  src/CodeBrix.WebPlatform.Audio/Rust/vendoring/lewton-ogg/UPGRADE-README.txt
      Where the vendored Ogg/Vorbis crates come from, what is pinned and why,
      and how to upgrade them.
  src/CodeBrix.WebPlatform.Audio/Rust/vendoring/web-bindings/UPGRADE-README.txt
      What is particular to the browser binding crates (wasm-bindgen, js-sys,
      web-sys, wasm-bindgen-futures) in the crate set.
  src/CodeBrix.WebPlatform.Audio/Rust/codebrix-audio/fixtures/ogg/README-FIXTURES.txt
      How each test audio file was made, and its licence.
  samples/AudioDemo/MAINTAINER-README.txt
      The sample application: what it shows, how to build and run it, and
      how its self-test proves the engine in a browser.
  samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
      How each of the sample's sound files was made, and its licence.

GENERAL
-------
  README.md
      Human-facing overview shown on GitHub and nuget.org.
  README-INDEX.txt
      This file.
  THIRD-PARTY-NOTICES.txt
      What came from where, and under which licences, for the package; it
      points to the generated notices below.
  src/CodeBrix.WebPlatform.Audio/Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt
      The third-party crates the package carries (a hand-written header and a
      generated part; packed into the package).

================================================================================
