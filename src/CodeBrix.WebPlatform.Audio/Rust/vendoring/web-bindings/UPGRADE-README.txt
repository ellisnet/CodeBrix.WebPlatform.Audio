================================================================================
UPGRADE NOTES: the browser binding crates (wasm-bindgen, js-sys, web-sys,
wasm-bindgen-futures) and what they bring, in the Audio package's crate set
================================================================================

Read the generic procedure in the MAINTAINER-README.txt at the repository root
(VENDORED SNAPSHOTS) first, and ../lewton-ogg/UPGRADE-README.txt for the rest
of the crate set. This file holds what is particular to these crates.

WHAT THEY ARE, AND WHOSE
------------------------
codebrix-audio's browser layer (src/browser/) reaches the browser's Web Audio
engine through web-sys, with no JavaScript of ours. It compiles for every
target; outside a browser it calls none of these crates.
These crates are the CodeBrix.WebPlatform PLATFORM'S crates: the platform's
frontend build carries every one of them at one exact version, and the Audio
package carries COPIES, byte for byte the platform's, so that an application's
frontend gets one copy of each (the platform's strict rule for crate bundles:
same name, same version, same content; a different version of a crate the
platform carries is refused).

Named by the crate set (../../audio-crates/Cargo.toml):
  wasm-bindgen 0.2.130, js-sys 0.3.107, web-sys 0.3.107,
  wasm-bindgen-futures 0.4.80.
Brought by them through the lock (all platform crates, same versions):
  wasm-bindgen-macro, wasm-bindgen-macro-support, wasm-bindgen-shared 0.2.130,
  proc-macro2, quote, syn (3.x), unicode-ident, bumpalo, rustversion, cfg-if;
  js-sys brings futures-util with futures-core, futures-task,
  pin-project-lite and slab; wasm-bindgen-futures names tokio for an
  emscripten-only configuration (a target-specific dependency: in the lock,
  and so in the vendor folder for an offline resolve, but compiled neither for
  wasm32-unknown-unknown nor for a build machine).
The versions are whatever the platform's lock says; the lock beside the crate
set is the record. None of these is named by codebrix-audio except the four.

HOW THEY ARE TAKEN
------------------
From the platform, never from crates.io (the master-copy rule: the
MAINTAINER-README.txt at the repository root, VENDORED SNAPSHOTS): every one
of these crates is a crate the platform provides, so its MASTER copy is the
platform's - the copy in the platform archive (platform-crates.zip) of the
CodeBrix.WebPlatform.FrontendBuilder package of the release the package's
exact CodeBrix.WebPlatform.Core pin names, which the maintainer tool
references. `LibraryChecker revendor` (MAINTAINER-README.txt, THE MAINTAINER
TOOL, has every step):
 1. `LibraryChecker revendor --plan`: from the current lock, which crates
    come from the platform and which from crates.io (only lewton and ogg
    today); it runs and changes nothing.
 2. `LibraryChecker revendor`: in scratch folders outside the repository the
    platform's crates are unpacked and patched into a copy of the crate set
    by path; cargo resolves against the crates.io index (it stops, before
    anything is downloaded, if a requirement would need a version of a
    platform crate the platform does not carry); `cargo vendor` downloads
    only the crates the platform does not provide; a second, offline resolve
    from the platform's crates and the downloaded ones writes the lock. The
    vendor folder is brought in step - a folder already identical to its
    source is left untouched - and the crate set's Cargo.lock is rewritten
    only when it changed.
 3. `LibraryChecker` (every check): the vendor check compares every one of
    these folders with the platform's copy (the same version, the same
    .cargo-checksum.json), and the platform check applies the strict rule.
 4. Offline from the vendored folder, in ../../audio-crates:
    `cargo metadata --offline --locked --format-version 1` and
    `cargo check --offline --locked --target wasm32-unknown-unknown` (with
    CARGO_TARGET_DIR outside the repository).
They were first taken on 2026-11-28 by a resolve seeded with the platform's
lock and `cargo vendor` from crates.io; the same day the master-copy revendor
re-took them from the platform 1.0.332.623 archive and left every folder byte
for byte as it was (the content was the same). Later the same day the
revendor against the platform 1.0.333.83 archive replaced web-sys-0.3.107
with the platform's PATCHED copy (below) and left the other folders and the
lock as they were.

WHAT MUST MOVE TOGETHER
-----------------------
  - THE PLATFORM. The package pins one exact CodeBrix.WebPlatform.Core
    version, and the crate set's lock is resolved against that platform
    version's lock. EVERY republish of the platform that moves any of these
    crates means: move the Core pin, re-vendor (`LibraryChecker revendor`:
    the platform's crates from the new release's archive, above), move the exact versions in codebrix-audio's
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
THE PLATFORM'S RELEASED DECLARATIONS. The platform's web-sys has every
declaration that crates.io's copy hides behind --cfg=web_sys_unstable_apis
and that only ADDS to the crate (the ones that would replace a stable form
stay hidden). A released declaration is used by naming its feature, like any
other; never set the switch, never declare bindings of our own. The
maintainer tool's platform group reports which released features
codebrix-audio names (MAINTAINER-README.txt, THE MAINTAINER TOOL).
Not bound at all by web-sys 0.3.107: AudioContext.outputLatency, baseLatency
and getOutputTimestamp. codebrix-audio reads the first two with
js_sys::Reflect::get (Rust only; a missing value is taken as 0). When a later
web-sys binds them, the reflection can be replaced by the bindings.

THINGS TO WATCH
---------------
  - These crates are byte-for-byte copies of the platform's (their masters),
    and the gate compares them with the platform's copies, not with
    crates.io: the platform carries a patched copy of web-sys (its
    MAINTAINER-README says how and why), so the copy here is the patched
    one, and that is right. Every file the patch changed begins with the
    platform's notice of the change (the Apache License 2.0 asks for it);
    it travels with the crate in this package's archive. Never edit a
    vendored file, and never strip those notices.
  - A changed crate at an unchanged version is not recompiled by a cargo
    target folder that built the old content: after web-sys changes, delete
    its compiled files from every target folder that built it
    (MAINTAINER-README.txt, BUILDING).
  - No wasm-bindgen-test: the platform does not carry it, so the browser
    layer is proven in a sample application in a browser, not by an in-repo
    browser test harness.

================================================================================
END OF UPGRADE NOTES
================================================================================
