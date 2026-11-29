================================================================================
UPGRADE NOTES: lewton and ogg (Ogg/Vorbis decoding in the Audio package's
crate set), with byteorder and tinyvec
================================================================================

Read the generic procedure in the MAINTAINER-README.txt at the repository root
(VENDORED SNAPSHOTS) first. This file holds what is particular to these crates.

WHERE THEY COME FROM
--------------------
  lewton 0.10.2     https://crates.io/crates/lewton/0.10.2   (the RustAudio
                    project: a Vorbis decoder in safe Rust) - "MIT OR
                    Apache-2.0", Apache-2.0 is used.
                    sha256:777b48df9aaab155475a83a7df3070395ea1ac6902f5cd062b8f2b028075c030
  ogg 0.8.0         https://crates.io/crates/ogg/0.8.0       (the same project:
                    the Ogg container) - "BSD-3-Clause".
                    sha256:6951b4e8bf21c8193da321bcce9c9dd2e13c858fe078bf9054a288b419ae5d6e
  byteorder 1.5.0   https://crates.io/crates/byteorder/1.5.0 - "Unlicense OR
                    MIT", MIT is used.
                    sha256:1fd0f2584146f6f2ef48085050886acf353beff7305ebd1ae69500e27c67f64b
  tinyvec 1.13.3    https://crates.io/crates/tinyvec/1.13.3  - "Zlib OR
                    Apache-2.0 OR MIT", Apache-2.0 is used.
                    sha256:fd3ca314f692efd6c868f8408f53fe444634a845f96c028b97d35f6a1f79f0ee

(The checksum is that of the .crate file crates.io serves, as cargo records it
in each folder's .cargo-checksum.json "package" field and in the crate set's
Cargo.lock.) lewton and ogg are in ../../vendor exactly as crates.io published
them (`cargo vendor --versioned-dirs` form), never patched: no upstream
package provides them, so they are the crates of the set that a revendor
fetches from crates.io. byteorder and tinyvec are byte-for-byte copies of the
platform's (below). They were first fetched with `cargo vendor
--versioned-dirs` in a scratch folder outside the repository whose manifest
named lewton =0.10.2 (default features off) and ogg =0.8.0; they are re-taken
with `LibraryChecker revendor` (HOW THE VENDORED SET IS DERIVED); nothing is
fetched at build time.

byteorder 1.5.0 and tinyvec 1.13.3 are ALSO CodeBrix.WebPlatform platform
crates, at these exact versions: the vendored folders were compared, file by
file, with the platform's own vendored copies
(src/CodeBrix.WebPlatform.FrontendBuilder/Rust/vendor in the CodeBrix.WebPlatform
repository) and are identical (the platform's strict rule for crate bundles:
same name, version and content). The platform's copies are their MASTERS (the
master-copy rule, MAINTAINER-README.txt, VENDORED SNAPSHOTS): a revendor
copies them from the platform's archive, never from crates.io, and the gate
checks them against it. lewton and ogg are not platform crates.

lewton has had no release since 2021. It is used as published and is ours to
maintain (accepted by the owner): a fault found in it is reported, and a fix
means a deliberate decision (a newer release, or a change made in the open),
never a silent edit of the vendored folder.

WHAT IS PINNED
--------------
../../audio-crates/Cargo.toml (the crate set) names lewton exactly with its
DEFAULT FEATURES OFF, and ogg exactly with its default features (none). The
comment in that file says why:
  - lewton's default feature `ogg` only adds its blocking file reader
    (inside_ogg::OggStreamReader, which needs a Read + Seek source). It needs
    no crate beyond the set; codebrix-audio's own tests turn it on (as a
    dev-dependency) to compare the push decoder against that reader.
  - lewton's `async_ogg` and ogg's `async` stay OFF: they would bring futures
    0.1, tokio-io 0.1 and bytes 0.4, which are not vendored.
  - lewton asks for tinyvec with its `alloc` feature only; tinyvec's optional
    tinyvec_macros, serde (serde_core) and schemars are not reached, are not
    in the lock and are not vendored.
../../audio-crates/Cargo.lock fixes the versions: for these, the four crates
and nothing else (the browser binding crates beside them are recorded in
../web-bindings/UPGRADE-README.txt). codebrix-audio names lewton and ogg at
the same exact versions.

HOW THE VENDORED SET IS DERIVED
-------------------------------
The vendored set is every package the crate set's Cargo.lock names, which is
what `cargo vendor --locked --versioned-dirs` writes for that lock. The two
crates the platform also carries are the platform's, at its versions and
with its content: `LibraryChecker revendor` (MAINTAINER-README.txt, THE
MAINTAINER TOOL) resolves the set with every platform crate patched in from
the platform's archive (the release the package's Core pin names), copies
those crates from that archive, and fetches from crates.io only lewton, ogg
and whatever else no upstream package provides (`revendor --plan` lists
which, without running anything). ../web-bindings/UPGRADE-README.txt has the
steps.

The crate set also names the browser binding crates (web-sys, js-sys,
wasm-bindgen, wasm-bindgen-futures) at the platform's versions, and the lock
holds what they bring; ../web-bindings/UPGRADE-README.txt is their record. One
`LibraryChecker revendor` serves the whole set.

HOW THE CRATE USES THEM
-----------------------
codebrix-audio's src/vorbis/:
  - headers.rs: lewton's header::read_header_ident, read_header_comment and
    read_header_setup parse the three header packets.
  - decoder.rs: lewton's audio::read_audio_packet_generic decodes one packet
    (to f32, one vector per channel) with an audio::PreviousWindowRight per
    stream; the Ogg pages come through ogg's push layer: reading::PageParser
    checks each page's CRC (through codebrix-audio's src/ogg_pages.rs) and
    reading::BasePacketReader joins packets across pages (with
    update_after_seek when decoding starts mid-stream). ogg's PacketReader and
    lewton's OggStreamReader (and their seek calls) need a blocking Read +
    Seek source, which a download is not; they are used only by the crate's
    tests.
  - modes.rs: lewton keeps a setup header's mode list private
    (SetupHeader::modes is pub(crate)), so codebrix-audio reads the block size
    of each packet itself from the setup packet (backwards from its framing
    bit); the tests check it against lewton's audio::get_decoded_sample_count
    for every packet of every test file.
byteorder is used by lewton and ogg, tinyvec by lewton; codebrix-audio names
neither.

WHAT WAS VERIFIED IN THE SOURCES (lewton 0.10.2)
------------------------------------------------
  - read_audio_packet_generic returns a packet's samples from the start of its
    window's left slope to the start of its right slope; the specification
    (and the granule positions) count from window centre to window centre.
    The outputs, joined, are the same samples; only the split differs (for a
    long block followed by a short one). codebrix-audio's decoder accounts
    for it (vorbis/modes.rs, PacketShape and lewton_lead).
  - The first packet after a fresh PreviousWindowRight returns no samples.
  - OggStreamReader trims the end of a stream to the last granule position but
    does not trim the start, and does not trim the end of a stream whose audio
    is all on one page; codebrix-audio's decoder does all three.
  - src/capi.rs is compiled only with `--cfg cargo_c` (a C library build);
    never in our builds.

THINGS TO WATCH
---------------
  - lewton's src/imdct.rs is "a very close translation" of stb_vorbis's
    inverse MDCT (Sean Barrett's stb_vorbis is offered as public domain or
    under the MIT License); lewton's licence covers it, and the notices carry
    a credit.
  - ogg's LICENSE (BSD-3-Clause) names the Xiph.Org Foundation as well as the
    crate's authors; the notices carry that text in full.
  - The crates carry examples, benches, tests, a fuzz folder (tinyvec) and a
    debugger visualizer file (tinyvec): part of the crates as published,
    never compiled into anything of ours and never run.
  - On an upgrade (a new crate or feature needs the owner's approval first):
    re-run the whole of codebrix-audio's tests - they compare against lewton's
    own reader bit for bit and check every packet's block size, which is what
    guards the decoder - and the decoding speed measurement.

================================================================================
END OF UPGRADE NOTES
================================================================================
