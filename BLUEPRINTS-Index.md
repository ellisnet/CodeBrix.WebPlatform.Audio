# CodeBrix.WebPlatform.Audio Blueprints

These blueprints are a set of how-tos for adding sound to a CodeBrix.WebPlatform
application with the Audio add-in, drawn from AudioDemo, the sample
application in this repository. Each blueprint says when you want it, gives
the code, and names the files it came from, so you can open the real thing and
read the rest of it. Nothing here is invented: every code block comes from a
file of AudioDemo or, where another sample of the family shows the same thing
more clearly, from that sample, named with its repository. The blueprints are
grouped into files by topic, and this index is where to start: pick the file
that covers what you are building, or go to the full recipe list below and
jump straight to the one you need.

The blueprints are written in the shape the CodeBrix.WebPlatform family
teaches: a C#/.NET backend on ASP.NET Core; a Rust frontend compiled to
WebAssembly that reaches the browser through web-sys, with as little
JavaScript as possible and none of the application's own; and a .NET build
program that generates the frontend's client code, materializes the crates and
builds, serves and runs the site, with no Node.js anywhere. The Audio add-in is
a crate bundle the build program registers: its crate, codebrix-audio, gives
the frontend one audio engine that plays the files the backend serves - short
effects loaded whole, long Ogg/Vorbis tracks streamed in parts - on one
timeline that pictures can follow, driven once per animation frame from the
application's own frame loop with `engine.tick(...)`. AudioDemo has one page
per feature group and an in-page self-test that records what the browser
played and measures it, so many subjects appear twice: once as the feature a
page uses, and once as the rule a check proves.

A code block introduced by a `// From` comment (`# From` or `<!-- From -->` in
files with another comment form) is verbatim from the file it names. A block
introduced by `// Adapted from` was trimmed or recast, and the file it names is
the original. Packages are referred to by library or add-in name rather than
by package identifier or version. The application's own project file is the
source of truth for the exact package it references.

The framework-level subjects - the backend contract and the generated client,
routing, state, styling, code splitting, testing and deployment in general -
are the subject of the CodeBrix.WebPlatform repository's blueprints; the files
here show them only as far as AudioDemo uses them.

## The blueprint files

**Sound in the frontend**

- [BLUEPRINTS-Audio-GettingStarted.md](BLUEPRINTS-Audio-GettingStarted.md) - Everything an application with sound does once, before and around its first note: registering the crate bundle in the build program and writing the site's notices, naming codebrix-audio in Cargo.toml, making the one engine and driving it from the application's frame loop, the browser's first-user-action rule, and living with one shared engine - pages that stop what they started and undo what they changed, what is playing and why something is silent, stopping everything, cuts without a click and interruptions
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - Short sounds from the file on the server to the copy that is heard: loading effects once through the generated client, choosing FLAC and knowing which decoder runs, bytes that are no sound, releasing sounds, playing copies on exact samples, where a copy is, copy limits, files that loop without a hole, and playing by name through the platform's clock and sound providers
- [BLUEPRINTS-Audio-MixingAndEffects.md](BLUEPRINTS-Audio-MixingAndEffects.md) - What happens between a sound and the listener: named groups, volumes, mutes and the master, changes and fades at exact timeline times, equal-power cross-fades, pan, and the browser's filter, echo, reverb, compressor and distortion on a copy, a group or everything, with parameters ramped at exact times or glided every frame without zipper noise
- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - Music and other long Ogg/Vorbis tracks streamed rather than loaded: opening a stream and answering its requests with the generated client, bounded ranged reads, files that cannot seek, starting, showing, seeking, stopping and closing a track, gapless loops of a whole track or a section, underrun policies for a slow network, a file that changes on the server, decoding budgets and long runs
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - The shared timeline and everything kept in step with it: pausing, seeking and changing the rate of the whole timeline or pausing one stream or copy, sound while the page is hidden, rhythms scheduled ahead, drawing from time_at_frame, streams placed at a timeline time, flashing on beats, measuring a picture's lateness, a user calibration offset, and the output delay taken off
- [BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md) - Two things the engine computes for you: sounds placed around a listener in metres, fixed or moved every frame, with equal-power or head-modelled panning; and the waveform, spectrum, loudness and beats of what is heard, of one group or of one sound, for a meter or visualizer with no canvas
- [BLUEPRINTS-Audio-RawSamplesAndProcessing.md](BLUEPRINTS-Audio-RawSamplesAndProcessing.md) - Sound the application makes or changes itself: a block of samples played as a sound, raw streams pushed or pulled shortly before they are heard, stopping a raw stream at once rather than letting it play out, and a processing hook on a streamed track's samples, with how soon each hears a change

**The backend and the application around the sound**

- [BLUEPRINTS-Audio-ServingAudioFiles.md](BLUEPRINTS-Audio-ServingAudioFiles.md) - The backend half, which knows nothing about sound: a class library that copies the sound files beside the backend, strong ETags computed once, the sample's own documented sound files, actions the frontend reads in parts or in pieces as they arrive, a deliberately slow server for underrun testing, and a small JSON action beside the files
- [BLUEPRINTS-ApplicationAndBuild.md](BLUEPRINTS-ApplicationAndBuild.md) - AudioDemo apart from its sound: the solution layout, a build program with check, generate, build, run and serve commands, the release profile, the backend's two platform calls with a strict policy, the minimal frontend files and base colours, the engine shared with every page through one context value, one route enum in one layout, Tailwind-only page pieces and meter bars, and small Rust helpers that reach the browser

**Testing**

- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - Checking sound where only a browser can show it: an in-page self-test opened from the address and read from a headless browser, a recorder on the engine's output placed sample-exactly by a pilot and a reference click, small measurements of onsets, seams, cuts, levels and frequencies, clocks and lifetimes checked frame by frame, the backend's request log read from the page, and the .NET tests of the sound-file library

**Beyond the sample**

- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - Lists the audio topics that AudioDemo does not demonstrate yet - with the AGENT-README section that documents each, or the other repository whose blueprints cover it - so a reader looking for one of them knows the gap is known rather than hidden in another file

## Every recipe

### Audio-GettingStarted

- [Register the audio crate bundle in the build program before anything is materialized](BLUEPRINTS-Audio-GettingStarted.md#register-the-audio-crate-bundle-in-the-build-program-before-anything-is-materialized)
- [Reference the Audio package from the build program at a version that pins the platform's](BLUEPRINTS-Audio-GettingStarted.md#reference-the-audio-package-from-the-build-program-at-a-version-that-pins-the-platforms)
- [Print which crates a bundle added and which it shared after materializing](BLUEPRINTS-Audio-GettingStarted.md#print-which-crates-a-bundle-added-and-which-it-shared-after-materializing)
- [Write the site's notices with the platform's and the audio crates' notices after every build](BLUEPRINTS-Audio-GettingStarted.md#write-the-sites-notices-with-the-platforms-and-the-audio-crates-notices-after-every-build)
- [Name codebrix-audio in the frontend's Cargo.toml, and web-sys only for the features you call yourself](BLUEPRINTS-Audio-GettingStarted.md#name-codebrix-audio-in-the-frontends-cargotoml-and-web-sys-only-for-the-features-you-call-yourself)
- [Make one audio engine at start-up, and show a plain page when the browser offers no audio](BLUEPRINTS-Audio-GettingStarted.md#make-one-audio-engine-at-start-up-and-show-a-plain-page-when-the-browser-offers-no-audio)
- [Turn the page's address switches into engine options](BLUEPRINTS-Audio-GettingStarted.md#turn-the-pages-address-switches-into-engine-options)
- [Drive the engine from the application's own frame loop](BLUEPRINTS-Audio-GettingStarted.md#drive-the-engine-from-the-applications-own-frame-loop)
- [Start the audio from the first user action, and offer a button that does it](BLUEPRINTS-Audio-GettingStarted.md#start-the-audio-from-the-first-user-action-and-offer-a-button-that-does-it)
- [Let audio start on the first user action and know what happens before it](BLUEPRINTS-Audio-GettingStarted.md#let-audio-start-on-the-first-user-action-and-know-what-happens-before-it)
- [Track what each page starts, and stop it when the page is left](BLUEPRINTS-Audio-GettingStarted.md#track-what-each-page-starts-and-stop-it-when-the-page-is-left)
- [Keep an undo for every shared setting a page changes](BLUEPRINTS-Audio-GettingStarted.md#keep-an-undo-for-every-shared-setting-a-page-changes)
- [Show the engine's events as they happen](BLUEPRINTS-Audio-GettingStarted.md#show-the-engines-events-as-they-happen)
- [Show what is playing and the mix on every page](BLUEPRINTS-Audio-GettingStarted.md#show-what-is-playing-and-the-mix-on-every-page)
- [Find out why something is silent](BLUEPRINTS-Audio-GettingStarted.md#find-out-why-something-is-silent)
- [Stop everything the engine holds, and reset the pages' own controls](BLUEPRINTS-Audio-GettingStarted.md#stop-everything-the-engine-holds-and-reset-the-pages-own-controls)
- [Stop everything at once, timeline holds included](BLUEPRINTS-Audio-GettingStarted.md#stop-everything-at-once-timeline-holds-included)
- [Cut and bring back sound without a click](BLUEPRINTS-Audio-GettingStarted.md#cut-and-bring-back-sound-without-a-click)
- [Survive the browser interrupting the audio](BLUEPRINTS-Audio-GettingStarted.md#survive-the-browser-interrupting-the-audio)

### Audio-LoadingAndPlayingSounds

- [Serve short sounds whole as files with their content type and an ETag](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#serve-short-sounds-whole-as-files-with-their-content-type-and-an-etag)
- [Load a short sound from the backend once, through the generated client](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#load-a-short-sound-from-the-backend-once-through-the-generated-client)
- [Load a page's sounds when the page opens](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#load-a-pages-sounds-when-the-page-opens)
- [Choose FLAC for effects, and see what each decoded sound holds](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#choose-flac-for-effects-and-see-what-each-decoded-sound-holds)
- [Pick the file format for effects and know which decoder runs](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#pick-the-file-format-for-effects-and-know-which-decoder-runs)
- [Load an Ogg/Vorbis file whole as a sound](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#load-an-oggvorbis-file-whole-as-a-sound)
- [Report bytes that are no sound](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#report-bytes-that-are-no-sound)
- [Release a loaded sound and watch the memory loaded sounds hold](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#release-a-loaded-sound-and-watch-the-memory-loaded-sounds-hold)
- [Play a loaded sound now, or at an exact timeline time](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#play-a-loaded-sound-now-or-at-an-exact-timeline-time)
- [Start sounds on exact samples of the timeline](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#start-sounds-on-exact-samples-of-the-timeline)
- [Know where a loaded sound's copy is](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#know-where-a-loaded-sounds-copy-is)
- [Limit how many copies of a sound play at once](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#limit-how-many-copies-of-a-sound-play-at-once)
- [Make a sound that loops whole without a hole](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#make-a-sound-that-loops-whole-without-a-hole)
- [Play a sound through the platform's sound provider, by name](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#play-a-sound-through-the-platforms-sound-provider-by-name)
- [Use the platform's clock and sound providers and the seek count](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md#use-the-platforms-clock-and-sound-providers-and-the-seek-count)

### Audio-MixingAndEffects

- [Put sounds and streams in named groups](BLUEPRINTS-Audio-MixingAndEffects.md#put-sounds-and-streams-in-named-groups)
- [Set a group's volume from a slider without zipper noise](BLUEPRINTS-Audio-MixingAndEffects.md#set-a-groups-volume-from-a-slider-without-zipper-noise)
- [Fade a group out and back in at a timeline time](BLUEPRINTS-Audio-MixingAndEffects.md#fade-a-group-out-and-back-in-at-a-timeline-time)
- [Mute a group, and set the master volume](BLUEPRINTS-Audio-MixingAndEffects.md#mute-a-group-and-set-the-master-volume)
- [Mix with groups, a master, mutes, timed changes and fades](BLUEPRINTS-Audio-MixingAndEffects.md#mix-with-groups-a-master-mutes-timed-changes-and-fades)
- [Cross-fade between two tracks with equal power](BLUEPRINTS-Audio-MixingAndEffects.md#cross-fade-between-two-tracks-with-equal-power)
- [Cross-fade two streams with equal power](BLUEPRINTS-Audio-MixingAndEffects.md#cross-fade-two-streams-with-equal-power)
- [Pan one copy of a sound left or right](BLUEPRINTS-Audio-MixingAndEffects.md#pan-one-copy-of-a-sound-left-or-right)
- [Pan a stream and ramp the pan](BLUEPRINTS-Audio-MixingAndEffects.md#pan-a-stream-and-ramp-the-pan)
- [Sweep a filter on a sound at exact times](BLUEPRINTS-Audio-MixingAndEffects.md#sweep-a-filter-on-a-sound-at-exact-times)
- [Put the browser's filter on a sound or a group and ramp it](BLUEPRINTS-Audio-MixingAndEffects.md#put-the-browsers-filter-on-a-sound-or-a-group-and-ramp-it)
- [Put an effect chain on a whole group, and take it off when the page is left](BLUEPRINTS-Audio-MixingAndEffects.md#put-an-effect-chain-on-a-whole-group-and-take-it-off-when-the-page-is-left)
- [Put an echo, a compressor or a distortion on a pattern of sounds](BLUEPRINTS-Audio-MixingAndEffects.md#put-an-echo-a-compressor-or-a-distortion-on-a-pattern-of-sounds)
- [Make a reverb from an impulse response computed in the page](BLUEPRINTS-Audio-MixingAndEffects.md#make-a-reverb-from-an-impulse-response-computed-in-the-page)
- [Add an echo or a reverb from an impulse response made in the page](BLUEPRINTS-Audio-MixingAndEffects.md#add-an-echo-or-a-reverb-from-an-impulse-response-made-in-the-page)
- [Use the compressor and the distortion, and know their quirks](BLUEPRINTS-Audio-MixingAndEffects.md#use-the-compressor-and-the-distortion-and-know-their-quirks)
- [Change a distortion's amount on the copies still to be heard](BLUEPRINTS-Audio-MixingAndEffects.md#change-a-distortions-amount-on-the-copies-still-to-be-heard)
- [Sweep an effect parameter every frame without stepping](BLUEPRINTS-Audio-MixingAndEffects.md#sweep-an-effect-parameter-every-frame-without-stepping)
- [Move sources and sweep effect parameters every frame without steps](BLUEPRINTS-Audio-MixingAndEffects.md#move-sources-and-sweep-effect-parameters-every-frame-without-steps)

### Audio-StreamingLongTracks

- [Stream a long Ogg/Vorbis track: open it and answer its requests with the generated client](BLUEPRINTS-Audio-StreamingLongTracks.md#stream-a-long-oggvorbis-track-open-it-and-answer-its-requests-with-the-generated-client)
- [Keep a stream's request loop until it ends, so a replay works](BLUEPRINTS-Audio-StreamingLongTracks.md#keep-a-streams-request-loop-until-it-ends-so-a-replay-works)
- [Stream a track with no seam between its pieces](BLUEPRINTS-Audio-StreamingLongTracks.md#stream-a-track-with-no-seam-between-its-pieces)
- [Stream a track from an action that cannot seek](BLUEPRINTS-Audio-StreamingLongTracks.md#stream-a-track-from-an-action-that-cannot-seek)
- [Stream a file served without seeking](BLUEPRINTS-Audio-StreamingLongTracks.md#stream-a-file-served-without-seeking)
- [Read a seekable track in bounded parts, and nothing while paused](BLUEPRINTS-Audio-StreamingLongTracks.md#read-a-seekable-track-in-bounded-parts-and-nothing-while-paused)
- [Read a stream with open-ended downloads only when you mean to](BLUEPRINTS-Audio-StreamingLongTracks.md#read-a-stream-with-open-ended-downloads-only-when-you-mean-to)
- [Start a track from a page and keep its handle in a signal](BLUEPRINTS-Audio-StreamingLongTracks.md#start-a-track-from-a-page-and-keep-its-handle-in-a-signal)
- [Show a stream's position, length, state and buffering figures](BLUEPRINTS-Audio-StreamingLongTracks.md#show-a-streams-position-length-state-and-buffering-figures)
- [Collect a stream's own events every frame](BLUEPRINTS-Audio-StreamingLongTracks.md#collect-a-streams-own-events-every-frame)
- [Seek a stream to a time the user types](BLUEPRINTS-Audio-StreamingLongTracks.md#seek-a-stream-to-a-time-the-user-types)
- [Start or seek a stream on an exact sample with few ranged reads](BLUEPRINTS-Audio-StreamingLongTracks.md#start-or-seek-a-stream-on-an-exact-sample-with-few-ranged-reads)
- [Stop a stream, or close it](BLUEPRINTS-Audio-StreamingLongTracks.md#stop-a-stream-or-close-it)
- [Play a file cut out of a live stream as a track of its own](BLUEPRINTS-Audio-StreamingLongTracks.md#play-a-file-cut-out-of-a-live-stream-as-a-track-of-its-own)
- [Loop an intro once and then a section of a streamed track](BLUEPRINTS-Audio-StreamingLongTracks.md#loop-an-intro-once-and-then-a-section-of-a-streamed-track)
- [Loop a whole streamed track, and let it end after this pass](BLUEPRINTS-Audio-StreamingLongTracks.md#loop-a-whole-streamed-track-and-let-it-end-after-this-pass)
- [Loop a whole track or a section without a seam](BLUEPRINTS-Audio-StreamingLongTracks.md#loop-a-whole-track-or-a-section-without-a-seam)
- [Choose what happens when the network falls behind: run on, or wait for the track](BLUEPRINTS-Audio-StreamingLongTracks.md#choose-what-happens-when-the-network-falls-behind-run-on-or-wait-for-the-track)
- [Choose an underrun policy for a slow network](BLUEPRINTS-Audio-StreamingLongTracks.md#choose-an-underrun-policy-for-a-slow-network)
- [Notice a file that changes on the server between reads](BLUEPRINTS-Audio-StreamingLongTracks.md#notice-a-file-that-changes-on-the-server-between-reads)
- [Notice a file that changed on the server](BLUEPRINTS-Audio-StreamingLongTracks.md#notice-a-file-that-changed-on-the-server)
- [Measure decoding speed and keep decoding inside a frame budget](BLUEPRINTS-Audio-StreamingLongTracks.md#measure-decoding-speed-and-keep-decoding-inside-a-frame-budget)
- [Stream for minutes without drift or growing buffers](BLUEPRINTS-Audio-StreamingLongTracks.md#stream-for-minutes-without-drift-or-growing-buffers)

### Audio-TimelineTimingAndSync

- [Show the timeline's state, time as heard, rate and seek count](BLUEPRINTS-Audio-TimelineTimingAndSync.md#show-the-timelines-state-time-as-heard-rate-and-seek-count)
- [Pause, resume and seek the whole timeline](BLUEPRINTS-Audio-TimelineTimingAndSync.md#pause-resume-and-seek-the-whole-timeline)
- [Pause and resume the whole timeline without drift](BLUEPRINTS-Audio-TimelineTimingAndSync.md#pause-and-resume-the-whole-timeline-without-drift)
- [Seek the timeline and know what follows it](BLUEPRINTS-Audio-TimelineTimingAndSync.md#seek-the-timeline-and-know-what-follows-it)
- [Pause one stream or one copy while everything else runs on](BLUEPRINTS-Audio-TimelineTimingAndSync.md#pause-one-stream-or-one-copy-while-everything-else-runs-on)
- [Change the timeline's rate](BLUEPRINTS-Audio-TimelineTimingAndSync.md#change-the-timelines-rate)
- [Change the playback rate, and stand still with rate 0](BLUEPRINTS-Audio-TimelineTimingAndSync.md#change-the-playback-rate-and-stand-still-with-rate-0)
- [Keep sound playing while the page is hidden](BLUEPRINTS-Audio-TimelineTimingAndSync.md#keep-sound-playing-while-the-page-is-hidden)
- [Choose what happens to sound when the page is hidden](BLUEPRINTS-Audio-TimelineTimingAndSync.md#choose-what-happens-to-sound-when-the-page-is-hidden)
- [Schedule a whole bar or drum pattern on the timeline at once](BLUEPRINTS-Audio-TimelineTimingAndSync.md#schedule-a-whole-bar-or-drum-pattern-on-the-timeline-at-once)
- [Run a metronome with a look-ahead scheduler driven by animation frames](BLUEPRINTS-Audio-TimelineTimingAndSync.md#run-a-metronome-with-a-look-ahead-scheduler-driven-by-animation-frames)
- [Draw from time_at_frame, never from the raw audio clock](BLUEPRINTS-Audio-TimelineTimingAndSync.md#draw-from-time_at_frame-never-from-the-raw-audio-clock)
- [Place a stream at a known timeline time](BLUEPRINTS-Audio-TimelineTimingAndSync.md#place-a-stream-at-a-known-timeline-time)
- [Flash on the beat at the beat's own time](BLUEPRINTS-Audio-TimelineTimingAndSync.md#flash-on-the-beat-at-the-beats-own-time)
- [Flash a picture exactly on beats](BLUEPRINTS-Audio-TimelineTimingAndSync.md#flash-a-picture-exactly-on-beats)
- [Measure how late a beat indicator is against clicks at known times](BLUEPRINTS-Audio-TimelineTimingAndSync.md#measure-how-late-a-beat-indicator-is-against-clicks-at-known-times)
- [Let the user calibrate the picture against the sound, and remember it](BLUEPRINTS-Audio-TimelineTimingAndSync.md#let-the-user-calibrate-the-picture-against-the-sound-and-remember-it)
- [Calibrate the picture against the sound with the application offset](BLUEPRINTS-Audio-TimelineTimingAndSync.md#calibrate-the-picture-against-the-sound-with-the-application-offset)
- [Choose which output delay the time as heard takes off](BLUEPRINTS-Audio-TimelineTimingAndSync.md#choose-which-output-delay-the-time-as-heard-takes-off)

### Audio-PositionalSoundAndAnalysis

- [Place the listener for positional sound](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#place-the-listener-for-positional-sound)
- [Load sounds as positioned, and loop one whole without a hole at the wrap](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#load-sounds-as-positioned-and-loop-one-whole-without-a-hole-at-the-wrap)
- [Play sounds at fixed points around the listener](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#play-sounds-at-fixed-points-around-the-listener)
- [Move a sound around the listener every frame](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#move-a-sound-around-the-listener-every-frame)
- [Switch between equal-power and head-modelled panning for later copies](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#switch-between-equal-power-and-head-modelled-panning-for-later-copies)
- [Position sounds around a listener](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#position-sounds-around-a-listener)
- [Show the waveform, spectrum and loudness without a canvas](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#show-the-waveform-spectrum-and-loudness-without-a-canvas)
- [Analyse one group instead of everything heard](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#analyse-one-group-instead-of-everything-heard)
- [Analyse what is heard without a canvas](BLUEPRINTS-Audio-PositionalSoundAndAnalysis.md#analyse-what-is-heard-without-a-canvas)

### Audio-RawSamplesAndProcessing

- [Play a block of samples made in the page as a sound](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#play-a-block-of-samples-made-in-the-page-as-a-sound)
- [Play the application's own samples: a block, a pushed stream, a hook](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#play-the-applications-own-samples-a-block-a-pushed-stream-a-hook)
- [Synthesise a stream the engine pulls shortly before it is heard](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#synthesise-a-stream-the-engine-pulls-shortly-before-it-is-heard)
- [Stop a raw stream now, not with finish_input](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#stop-a-raw-stream-now-not-with-finish_input)
- [Stop a raw stream at once rather than letting it play out](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#stop-a-raw-stream-at-once-rather-than-letting-it-play-out)
- [Process a streamed track's samples with a hook](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#process-a-streamed-tracks-samples-with-a-hook)
- [Hear a hook's or a pulled source's change within tenths of a second](BLUEPRINTS-Audio-RawSamplesAndProcessing.md#hear-a-hooks-or-a-pulled-sources-change-within-tenths-of-a-second)

### Audio-ServingAudioFiles

- [Keep the sound files in a library copied beside the backend, found by file name](BLUEPRINTS-Audio-ServingAudioFiles.md#keep-the-sound-files-in-a-library-copied-beside-the-backend-found-by-file-name)
- [Give every served file a strong ETag computed once from its bytes](BLUEPRINTS-Audio-ServingAudioFiles.md#give-every-served-file-a-strong-etag-computed-once-from-its-bytes)
- [Make the sample's own sound files and document how each was made](BLUEPRINTS-Audio-ServingAudioFiles.md#make-the-samples-own-sound-files-and-document-how-each-was-made)
- [Let the frontend read parts of a file with WireFile CanSeek](BLUEPRINTS-Audio-ServingAudioFiles.md#let-the-frontend-read-parts-of-a-file-with-wirefile-canseek)
- [Read a file in pieces as it arrives](BLUEPRINTS-Audio-ServingAudioFiles.md#read-a-file-in-pieces-as-it-arrives)
- [Simulate a slow server for underrun testing](BLUEPRINTS-Audio-ServingAudioFiles.md#simulate-a-slow-server-for-underrun-testing)
- [Return the model itself and take a required query value](BLUEPRINTS-Audio-ServingAudioFiles.md#return-the-model-itself-and-take-a-required-query-value)

### ApplicationAndBuild

- [Lay out the solution with the build program and the tests in folders of their own](BLUEPRINTS-ApplicationAndBuild.md#lay-out-the-solution-with-the-build-program-and-the-tests-in-folders-of-their-own)
- [Give the build program check, generate, build, run and serve commands](BLUEPRINTS-ApplicationAndBuild.md#give-the-build-program-check-generate-build-run-and-serve-commands)
- [Find the application's root folder from the build program wherever it was built](BLUEPRINTS-ApplicationAndBuild.md#find-the-applications-root-folder-from-the-build-program-wherever-it-was-built)
- [Keep the release profile friendly to wasm-opt](BLUEPRINTS-ApplicationAndBuild.md#keep-the-release-profile-friendly-to-wasm-opt)
- [Host a frontend with sound behind the two platform calls and the strict policy](BLUEPRINTS-ApplicationAndBuild.md#host-a-frontend-with-sound-behind-the-two-platform-calls-and-the-strict-policy)
- [Keep Dioxus.toml, index.html and tailwind.css to the minimum](BLUEPRINTS-ApplicationAndBuild.md#keep-dioxustoml-indexhtml-and-tailwindcss-to-the-minimum)
- [Write the two-line tailwind.css every frontend starts from](BLUEPRINTS-ApplicationAndBuild.md#write-the-two-line-tailwindcss-every-frontend-starts-from)
- [Choose the page's base colour scheme in index.html](BLUEPRINTS-ApplicationAndBuild.md#choose-the-pages-base-colour-scheme-in-indexhtml)
- [Share the engine and the per-frame signals with every page through one context value](BLUEPRINTS-ApplicationAndBuild.md#share-the-engine-and-the-per-frame-signals-with-every-page-through-one-context-value)
- [Keep the start query string before the router rewrites the address](BLUEPRINTS-ApplicationAndBuild.md#keep-the-start-query-string-before-the-router-rewrites-the-address)
- [Declare every page in one route enum inside one layout, and list them in the navigation](BLUEPRINTS-ApplicationAndBuild.md#declare-every-page-in-one-route-enum-inside-one-layout-and-list-them-in-the-navigation)
- [Build pages from a few Tailwind-only pieces](BLUEPRINTS-ApplicationAndBuild.md#build-pages-from-a-few-tailwind-only-pieces)
- [Draw bars with the meter element instead of a canvas or a style attribute](BLUEPRINTS-ApplicationAndBuild.md#draw-bars-with-the-meter-element-instead-of-a-canvas-or-a-style-attribute)
- [Reach the browser from Rust for the clock, the console and the title](BLUEPRINTS-ApplicationAndBuild.md#reach-the-browser-from-rust-for-the-clock-the-console-and-the-title)
- [Read browser properties the bindings do not declare](BLUEPRINTS-ApplicationAndBuild.md#read-browser-properties-the-bindings-do-not-declare)

### Audio-TestingAudioInThePage

- [Run an in-page self-test when the address asks for it](BLUEPRINTS-Audio-TestingAudioInThePage.md#run-an-in-page-self-test-when-the-address-asks-for-it)
- [Choose checks and shorten long ones with address switches](BLUEPRINTS-Audio-TestingAudioInThePage.md#choose-checks-and-shorten-long-ones-with-address-switches)
- [Share one context and small waiting helpers between checks](BLUEPRINTS-Audio-TestingAudioInThePage.md#share-one-context-and-small-waiting-helpers-between-checks)
- [Note slow engine updates during each check](BLUEPRINTS-Audio-TestingAudioInThePage.md#note-slow-engine-updates-during-each-check)
- [Check a page's pure logic inside the self-test](BLUEPRINTS-Audio-TestingAudioInThePage.md#check-a-pages-pure-logic-inside-the-self-test)
- [Read the self-test's result from a headless browser](BLUEPRINTS-Audio-TestingAudioInThePage.md#read-the-self-tests-result-from-a-headless-browser)
- [Ask an outside driver for user actions through console lines](BLUEPRINTS-Audio-TestingAudioInThePage.md#ask-an-outside-driver-for-user-actions-through-console-lines)
- [Record what the engine played with a processor on its output](BLUEPRINTS-Audio-TestingAudioInThePage.md#record-what-the-engine-played-with-a-processor-on-its-output)
- [Place every recorded block by a pilot recorded beside the sound](BLUEPRINTS-Audio-TestingAudioInThePage.md#place-every-recorded-block-by-a-pilot-recorded-beside-the-sound)
- [Measure the recorder's latency with a reference click started on the context](BLUEPRINTS-Audio-TestingAudioInThePage.md#measure-the-recorders-latency-with-a-reference-click-started-on-the-context)
- [Record for a while, around an action, or continuously](BLUEPRINTS-Audio-TestingAudioInThePage.md#record-for-a-while-around-an-action-or-continuously)
- [Make test signals whose every sample is known](BLUEPRINTS-Audio-TestingAudioInThePage.md#make-test-signals-whose-every-sample-is-known)
- [Find click onsets only after recorded quiet](BLUEPRINTS-Audio-TestingAudioInThePage.md#find-click-onsets-only-after-recorded-quiet)
- [Time a sound against a reference click in the same recording](BLUEPRINTS-Audio-TestingAudioInThePage.md#time-a-sound-against-a-reference-click-in-the-same-recording)
- [Judge a steady tone's continuity with the second-difference residual](BLUEPRINTS-Audio-TestingAudioInThePage.md#judge-a-steady-tones-continuity-with-the-second-difference-residual)
- [Measure a cut for a click as the largest step against the tone's own](BLUEPRINTS-Audio-TestingAudioInThePage.md#measure-a-cut-for-a-click-as-the-largest-step-against-the-tones-own)
- [Measure level, frequency and one component of a recording](BLUEPRINTS-Audio-TestingAudioInThePage.md#measure-level-frequency-and-one-component-of-a-recording)
- [Compare streamed samples with a whole-file decode in the page](BLUEPRINTS-Audio-TestingAudioInThePage.md#compare-streamed-samples-with-a-whole-file-decode-in-the-page)
- [Read two clocks at one moment](BLUEPRINTS-Audio-TestingAudioInThePage.md#read-two-clocks-at-one-moment)
- [Sample the clock and the status every animation frame](BLUEPRINTS-Audio-TestingAudioInThePage.md#sample-the-clock-and-the-status-every-animation-frame)
- [Prove a dropped handle stops its callbacks and unregisters](BLUEPRINTS-Audio-TestingAudioInThePage.md#prove-a-dropped-handle-stops-its-callbacks-and-unregisters)
- [Count the backend requests a page makes, from the page](BLUEPRINTS-Audio-TestingAudioInThePage.md#count-the-backend-requests-a-page-makes-from-the-page)
- [Test the sound-file library with xUnit v3 and SilverAssertions](BLUEPRINTS-Audio-TestingAudioInThePage.md#test-the-sound-file-library-with-xunit-v3-and-silverassertions)
- [Test an asset library: names, content types, entity tags and the missing-folder message](BLUEPRINTS-Audio-TestingAudioInThePage.md#test-an-asset-library-names-content-types-entity-tags-and-the-missing-folder-message)
- [Assert that code throws, and look inside the exception](BLUEPRINTS-Audio-TestingAudioInThePage.md#assert-that-code-throws-and-look-inside-the-exception)
- [Assert many refusals at once by folding them into one flag](BLUEPRINTS-Audio-TestingAudioInThePage.md#assert-many-refusals-at-once-by-folding-them-into-one-flag)
