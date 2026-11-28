================================================================================
UPGRADE NOTES: the browser binding crates (wasm-bindgen, js-sys, web-sys,
wasm-bindgen-futures) and what they bring, in the Audio package's crate set
================================================================================

Read the generic procedure in the MAINTAINER-README.txt at the repository root
(VENDORED SNAPSHOTS) first, and ../lewton-ogg/UPGRADE-README.txt for the rest
of the crate set. This file holds what is particular to these crates.

WHAT THEY ARE, AND WHOSE
------------------------
codebrix-audio's browser layer (src/browser/, compiled for wasm32 only) reaches
the browser's Web Audio engine through web-sys, with no JavaScript of ours.
These crates are the CodeBrix.WebPlatform PLATFORM'S crates: the platform's
frontend build carries every one of them at one exact version, and the Audio
package carries COPIES, byte for byte the platform's, so that an application's
frontend gets one copy of each (the platform's strict rule for crate bundles:
same name, same version, same content; a different version of a crate the
platform carries is refused).

Named by the crate set (../../audio-crates/Cargo.toml), wasm32 only:
  wasm-bindgen 0.2.130, js-sys 0.3.107, web-sys 0.3.107,
  wasm-bindgen-futures 0.4.80.
Brought by them through the lock (all platform crates, same versions):
  wasm-bindgen-macro, wasm-bindgen-macro-support, wasm-bindgen-shared 0.2.130,
  proc-macro2, quote, syn (3.x), unicode-ident, bumpalo, rustversion, cfg-if;
  js-sys brings futures-util with futures-core, futures-task,
  pin-project-lite and slab; wasm-bindgen-futures names tokio for an
  emscripten-only configuration (a target-specific dependency: in the lock,
  and so in the vendor folder for an offline resolve, but never compiled for
  wasm32-unknown-unknown).
The versions are whatever the platform's lock says; the lock beside the crate
set is the record. None of these is named by codebrix-audio except the four.

HOW THEY WERE TAKEN (2026-11-28)
--------------------------------
Seeded from the platform's lock (the way every family crate bundle is):
 1. In a scratch folder outside the repository: a copy of the crate set's
    Cargo.toml and src/lib.rs, and as its Cargo.lock a copy of the platform's
    Cargo.lock - the one of the platform release the package's exact
    CodeBrix.WebPlatform.Core pin names (it is embedded in that release's
    CodeBrix.WebPlatform.FrontendBuilder assembly as
    CodeBrix.WebPlatform.FrontendBuilder.PlatformCrates/Cargo.lock; in the
    CodeBrix.WebPlatform repository it is
    src/CodeBrix.WebPlatform.FrontendBuilder/Rust/platform-crates/Cargo.lock).
    No .cargo folder: this step needs crates.io.
 2. `cargo metadata --format-version 1` there: cargo keeps every locked
    version that still satisfies the requirements, adds only what is missing
    (here lewton and ogg) and drops the platform's packages the set does not
    use.
 3. `cargo vendor --locked --versioned-dirs <empty folder>` there; the result
    replaced ../../vendor (the four Ogg/Vorbis folders already there were
    identical and were left as they were) and ../../audio-crates/Cargo.lock.
 4. Compared with the platform: every vendored folder whose name the
    platform's vendor folder holds is identical to the platform's folder, file
    for file (diff -r), and its .cargo-checksum.json is identical to the one
    in the platform archive (platform-crates.zip) of the FrontendBuilder
    package of the Core pin. Only lewton and ogg are not platform crates.
 5. Offline from the vendored folder, in ../../audio-crates:
    `cargo metadata --offline --locked --format-version 1` and
    `cargo check --offline --locked --target wasm32-unknown-unknown` (with
    CARGO_TARGET_DIR outside the repository).

WHAT MUST MOVE TOGETHER
-----------------------
  - THE PLATFORM. The package pins one exact CodeBrix.WebPlatform.Core
    version, and the crate set's lock is resolved against that platform
    version's lock. EVERY republish of the platform that moves any of these
    crates means: move the Core pin, re-resolve from the new platform lock
    (above), re-vendor, move the exact versions in codebrix-audio's
    Cargo.toml, change codebrix-audio's own version, run the gates, republish.
    A crate the platform moved otherwise breaks the strict rule in every
    consumer's build.
  - codebrix-webplatform-types, the platform's browser-free crate that
    codebrix-audio names at an exact version, is NOT vendored and never in the
    crate set (it reaches a frontend through the patch table the platform's
    frontend build writes). Its version moves with the Core pin too: the
    version in types/Cargo.toml of that FrontendBuilder.

WEB-SYS FEATURES
----------------
codebrix-audio's own Cargo.toml lists the web-sys features it uses (the Web
Audio interfaces, Window, Document, Performance, ...). A feature names only
other features, never a crate, so changing the list changes nothing here: no
lock, vendor or notice change. Cargo unifies features: the one web-sys of a
frontend's build gets the union of what every crate asks for.
Not bound at all by web-sys 0.3.107: AudioContext.outputLatency, baseLatency
and getOutputTimestamp. codebrix-audio reads the first two with
js_sys::Reflect::get (Rust only; a missing value is taken as 0). When a later
web-sys binds them, the reflection can be replaced by the bindings.

THINGS TO WATCH
---------------
  - The crates are as crates.io published them; never edit a vendored file.
  - No wasm-bindgen-test: the platform does not carry it, so the browser
    layer is proven in a sample application in a browser, not by an in-repo
    browser test harness.

================================================================================
END OF UPGRADE NOTES
================================================================================
