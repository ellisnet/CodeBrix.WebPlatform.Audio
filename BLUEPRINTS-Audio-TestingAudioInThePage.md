# CodeBrix.WebPlatform.Audio Blueprints: Testing audio inside the running page

These recipes cover checking sound where only a real browser can show it:
inside the running page. The AudioDemo sample carries a self-test that is an
ordinary page of the application. Opened with `?selftest` it runs every check
of the engine without a person, writes one PASS or FAIL line per check, with
what was measured, to the page and the console, and ends by putting "DONE n
passed, m failed" into the page's title, where a headless browser's debugging
endpoint can read it. Address switches choose checks and shorten the long
ones, and console lines ask an outside driver for the few things a page cannot
do itself: the first click that unlocks audio, another tab in front.

Most of the recipes are about measuring what the browser actually played
rather than what the code asked for. A recorder on the engine's output places
every recorded block on the audio context's own sample count, through a pilot
sawtooth recorded beside the sound and a reference click it starts itself.
Small pure functions then find click onsets, time a sound against a reference
click in the same recording, judge a steady tone for seams, measure a cut for a
click, and read levels and frequencies. Other recipes read two clocks at one
moment, sample the engine's status every animation frame, compare a stream's
samples with the whole file decoded in the page, prove a dropped handle stops
its callbacks, and count from the page the ranged requests the backend saw. The
last section is the sample's ordinary .NET tests of its sound-file library:
the test project, what an asset library's tests check, and two assertion
idioms they use.

Reach for this file when a feature of your frontend can only be judged in a
browser - sound, timing, anything measured in the page - and you want it
checked by a machine, or when you write the .NET tests of a backend library
that hands out named files.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Run an in-page self-test when the address asks for it](#run-an-in-page-self-test-when-the-address-asks-for-it)
- [Choose checks and shorten long ones with address switches](#choose-checks-and-shorten-long-ones-with-address-switches)
- [Share one context and small waiting helpers between checks](#share-one-context-and-small-waiting-helpers-between-checks)
- [Note slow engine updates during each check](#note-slow-engine-updates-during-each-check)
- [Check a page's pure logic inside the self-test](#check-a-pages-pure-logic-inside-the-self-test)
- [Read the self-test's result from a headless browser](#read-the-self-tests-result-from-a-headless-browser)
- [Ask an outside driver for user actions through console lines](#ask-an-outside-driver-for-user-actions-through-console-lines)
- [Record what the engine played with a processor on its output](#record-what-the-engine-played-with-a-processor-on-its-output)
- [Place every recorded block by a pilot recorded beside the sound](#place-every-recorded-block-by-a-pilot-recorded-beside-the-sound)
- [Measure the recorder's latency with a reference click started on the context](#measure-the-recorders-latency-with-a-reference-click-started-on-the-context)
- [Record for a while, around an action, or continuously](#record-for-a-while-around-an-action-or-continuously)
- [Make test signals whose every sample is known](#make-test-signals-whose-every-sample-is-known)
- [Find click onsets only after recorded quiet](#find-click-onsets-only-after-recorded-quiet)
- [Time a sound against a reference click in the same recording](#time-a-sound-against-a-reference-click-in-the-same-recording)
- [Judge a steady tone's continuity with the second-difference residual](#judge-a-steady-tones-continuity-with-the-second-difference-residual)
- [Measure a cut for a click as the largest step against the tone's own](#measure-a-cut-for-a-click-as-the-largest-step-against-the-tones-own)
- [Measure level, frequency and one component of a recording](#measure-level-frequency-and-one-component-of-a-recording)
- [Compare streamed samples with a whole-file decode in the page](#compare-streamed-samples-with-a-whole-file-decode-in-the-page)
- [Read two clocks at one moment](#read-two-clocks-at-one-moment)
- [Sample the clock and the status every animation frame](#sample-the-clock-and-the-status-every-animation-frame)
- [Prove a dropped handle stops its callbacks and unregisters](#prove-a-dropped-handle-stops-its-callbacks-and-unregisters)
- [Count the backend requests a page makes, from the page](#count-the-backend-requests-a-page-makes-from-the-page)
- [Test the sound-file library with xUnit v3 and SilverAssertions](#test-the-sound-file-library-with-xunit-v3-and-silverassertions)
- [Test an asset library: names, content types, entity tags and the missing-folder message](#test-an-asset-library-names-content-types-entity-tags-and-the-missing-folder-message)
- [Assert that code throws, and look inside the exception](#assert-that-code-throws-and-look-inside-the-exception)
- [Assert many refusals at once by folding them into one flag](#assert-many-refusals-at-once-by-folding-them-into-one-flag)

## Related blueprints

- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - the streams whose joins, seeks and requests many of these checks measure
- [BLUEPRINTS-Audio-TimelineTimingAndSync.md](BLUEPRINTS-Audio-TimelineTimingAndSync.md) - the timeline and clocks the timing checks hold to the sample
- [BLUEPRINTS-Audio-ServingAudioFiles.md](BLUEPRINTS-Audio-ServingAudioFiles.md) - the sound-file library the .NET tests check, and the request-log action
- [BLUEPRINTS-ApplicationAndBuild.md](BLUEPRINTS-ApplicationAndBuild.md) - the shared `Demo` value, the frame loop and the query-string helpers the self-test relies on
- [BLUEPRINTS-NotYetCovered.md](BLUEPRINTS-NotYetCovered.md) - testing topics the sample does not show yet: reference recordings, a headless driver, HTTP tests

---

## Running a self-test inside the page

### Run an in-page self-test when the address asks for it

**Also seen in.** `CodeBrix.WebPlatform.Plotter/samples/PlotterDemo/frontend/src/selftest/` (its own self-test folder)

**When you want this.** Your frontend does something only a real browser can
show - sound through Web Audio here, but the same holds for anything measured
in the page - and you want it checked without a person: one address that runs
every check, says PASS or FAIL for each with what was measured, and leaves a
result an outside program can read.

**The shape.** The self-test is an ordinary page of the application (the
`/self-test` route) whose component starts the run once, from `use_hook`, when
the start-up address carried `?selftest`; a button starts the same run by hand.
The run is an `async fn` spawned on the component; it shares the page's one
engine (through `use_demo()`), writes every line to a signal the page renders
and to the console, and ends by putting "DONE n passed, m failed" into the
page's title.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
/// The self-test page.
#[component]
pub fn SelfTest() -> Element {
    let demo = use_demo();
    let lines = use_signal(Vec::<String>::new);
    let running = use_hook(|| Rc::new(RefCell::new(false)));
    let started = running.clone();
    let auto = demo.clone();
    use_hook(move || {
        if web::query_flag("selftest") {
            *started.borrow_mut() = true;
            spawn(run(auto.clone(), lines));
        }
    });
    let again = demo.clone();
    rsx! {
        PageHead { title: "Self-test",
            p {
                "Runs every check of the engine without a person and says PASS or FAIL for each, with what was measured "
                "(what the browser played is recorded from the engine's output). Open the address with ?selftest to "
                "run it at once; the page's title then ends as \"DONE n passed, m failed\". A full run takes several "
                "minutes and plays sound."
            }
        }
        button {
            class: BUTTON,
            onclick: move |_| {
                if !*running.borrow() {
                    *running.borrow_mut() = true;
                    spawn(run(again.clone(), lines));
                }
            },
            "Run the self-test"
        }
        div { class: "mt-4 space-y-1",
            for line in lines() {
                p { class: if line.starts_with("FAIL") { "font-mono text-xs text-red-700" } else { READOUT }, "{line}" }
            }
        }
    }
}
```

The report keeps the counts and writes each line twice - the page and the
console:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
struct Report {
    lines: Signal<Vec<String>>,
    passed: usize,
    failed: usize,
    slow_updates: Rc<RefCell<Vec<(f64, f64)>>>,
}

impl Report {
    fn line(&mut self, text: String) {
        web::console_log(&text);
        self.lines.write().push(text);
    }

    fn check(&mut self, name: &str, outcome: Outcome) {
        match outcome {
            Ok(detail) => {
                self.passed += 1;
                self.line(format!("PASS {name}: {detail}"));
            }
            Err(detail) => {
                self.failed += 1;
                self.line(format!("FAIL {name}: {detail}"));
            }
        }
    }
}
```

The run ends with the summary in the title (and returns early, with the same
summary, when audio never started):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
    let recorded = ctx.recorder.as_ref().map_or_else(|| "no recorder".to_string(), Recorder::summary);
    report.line(format!("recorder during the run: {recorded}"));
    let summary = format!("DONE {} passed, {} failed", report.passed, report.failed);
    web::set_title(&summary);
    report.line(summary);
}
```

**Watch for.**
- A `running` flag guards the button: two runs on one engine would hear each
  other.
- The self-test starts from known settings: the application does not apply the
  calibration offset it keeps in local storage when the address carries
  `?selftest` (see `engine_options` in `frontend/src/main.rs`).
- A full run takes several minutes and plays sound (MAINTAINER-README, THE
  SELF-TEST).

**See also.** "Read the self-test's result from a headless browser"; "Keep the
start query string before the router rewrites the address" in
BLUEPRINTS-ApplicationAndBuild.md for `web::query_flag`; the MAINTAINER-README
section THE SELF-TEST.

### Choose checks and shorten long ones with address switches

**When you want this.** A full run is long; while working on one feature you
want only its checks, and a quicker version of the slow ones.

**The shape.** The switches ride on the start-up address after `?selftest`.
Every check runs through one `run_check` that skips it unless its name starts
with one of the `&only=` prefixes, logs `RUNNING <name>` before it, reports it,
notes slow engine updates during it, and waits 300 ms afterwards so one check's
tail is not in the next one's recording. `&quick` is read once into the shared
context.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
//! The self-test: every feature of the engine exercised without a person, measured where it can be measured, one
//! PASS or FAIL line per check in the page and the console, and a summary in the page's title ("DONE n passed, m
//! failed"), so that a browser without a screen can run it and its result be read back.
//!
//! Address switches (with `?selftest`, read at start-up):
//!   &quick            the long checks shortened (the long stream 30 s instead of 130 s)
//!   &only=a,b         only the checks whose names start with one of these
//!   &hide             also the page-hidden check: the page asks its driver (over the debugging protocol) to put it in
//!                     the background and back ("ACTION hide" / "ACTION show" in the console)
//!   &click            audio is not allowed to start by itself: the page asks its driver for a click ("ACTION click")
//!                     after checking what happens before audio starts
//!
//! What it hears comes from a recorder on the engine's output (capture.rs), so that what is measured is what the
//! browser played: sample positions, levels, frequencies, seams.
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
/// Runs one check when it is chosen (`&only=`).
async fn run_check<F: Future<Output = Outcome>>(report: &mut Report, only: &[String], name: &str, check: F) {
    if !only.is_empty() && !only.iter().any(|o| name.starts_with(o.as_str())) {
        return;
    }
    web::console_log(&format!("RUNNING {name}"));
    let slow_before = report.slow_updates.borrow().len();
    let outcome = check.await;
    report.check(name, outcome);
    let slow: Vec<f64> = report.slow_updates.borrow().iter().skip(slow_before).map(|(_, took)| *took).collect();
    if !slow.is_empty() {
        let longest = slow.iter().cloned().fold(0.0, f64::max);
        report.line(format!("  note: {} engine updates took more than 8 ms during \"{name}\" (the longest {longest:.1} ms)", slow.len()));
    }
    // A moment of silence between checks, so that one check's tail is not in the next one's recording.
    web::sleep_ms(300.0).await;
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
    let mut report = Report { lines, passed: 0, failed: 0, slow_updates: demo.slow_updates.clone() };
    let engine = demo.engine.clone();
    report.line(format!("START self-test ({})", web::query_value("only").map_or("all checks".to_string(), |o| format!("only {o}"))));
    let only: Vec<String> = web::query_value("only").map(|v| v.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default();
    let quick = web::query_flag("quick");
    let mut ctx = Ctx { engine: engine.clone(), demo: demo.clone(), recorder: None, rate: engine.sample_rate() as f64, quick };
```

A check that is not async (a pure function) is filtered by hand the same way:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
    if only.is_empty() || only.iter().any(|o| "click marker ends with its track".starts_with(o.as_str())) {
        report.check("click marker ends with its track", checks_page::click_marker_ends(&ctx));
    }
```

**Watch for.**
- Names are matched by prefix, so pick check names whose first words group
  them ("stream joins 48 kHz source", "stream joins 44.1 kHz source").
- Checks that need an outside driver (`page hidden`) run only when their switch
  (`&hide`) is given, so a plain run never waits for an action nobody will
  take.

### Share one context and small waiting helpers between checks

**When you want this.** Dozens of checks need the same things: the engine, the
event log, the recorder, the context's sample rate, a way to say PASS or FAIL
with details, and a way to wait for a condition without blocking the page.

**The shape.** Every check is `async fn(&Ctx) -> Outcome`, where `Outcome` is
`Result<String, String>` (details either way), so `?` turns any error into a
FAIL. `Ctx` holds the engine, the page's shared state and the optional
recorder; `rec()` turns a missing recorder into a FAIL. `wait_for` polls a
condition every 20 ms with a time limit; `wait_playing` drains a stream's
events while waiting for it to play.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
/// What a check reports: Ok(details) for PASS, Err(details) for FAIL.
pub type Outcome = Result<String, String>;

/// What the checks share.
pub struct Ctx {
    /// The page's engine.
    pub engine: AudioEngine,
    /// The page's shared state (the engine's event log).
    pub demo: Demo,
    /// The recorder on the engine's output (None when it could not be made).
    pub recorder: Option<Recorder>,
    /// The audio context's sample rate.
    pub rate: f64,
    /// The long checks shortened.
    pub quick: bool,
}

impl Ctx {
    /// The recorder, or a FAIL.
    pub fn rec(&self) -> Result<&Recorder, String> {
        self.recorder.as_ref().ok_or_else(|| "no recorder (see the recorder check)".to_string())
    }

    /// The engine events seen from index `from` of the log on.
    pub fn events_since(&self, from: usize) -> Vec<EngineEvent> {
        self.demo.log.borrow().iter().skip(from).map(|(_, e)| e.clone()).collect()
    }

    /// The length of the engine's event log now.
    pub fn log_len(&self) -> usize {
        self.demo.log.borrow().len()
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/mod.rs
/// Ok when `condition`, with `detail`; else Err with it.
pub fn verdict(condition: bool, detail: String) -> Outcome {
    if condition {
        Ok(detail)
    } else {
        Err(detail)
    }
}

/// Waits until `condition` holds (checked every 20 ms), at most `seconds`; true when it held.
pub async fn wait_for(seconds: f64, mut condition: impl FnMut() -> bool) -> bool {
    let until = web::now_ms() + seconds * 1000.0;
    while web::now_ms() < until {
        if condition() {
            return true;
        }
        web::sleep_ms(20.0).await;
    }
    condition()
}

/// Opens an Ogg stream on a backend track and starts its request loop.
pub fn open(engine: &AudioEngine, name: &str, source: TrackSource, options: StreamOptions) -> Result<OggStream, String> {
    open_track(engine, name, source, options)
}

/// Waits until a stream plays (its first samples scheduled), at most `seconds`; the events it gave meanwhile.
pub async fn wait_playing(stream: &OggStream, seconds: f64) -> Result<Vec<TrackEvent>, String> {
    let mut events = Vec::new();
    let playing = wait_for(seconds, || {
        events.extend(stream.take_events());
        stream.state() == TrackState::Playing
    })
    .await;
    if playing {
        Ok(events)
    } else {
        Err(format!("the stream did not start playing within {seconds} s: state {:?}, events {events:?}", stream.state()))
    }
}
```

**Watch for.**
- Never block: every wait is an `await` on a timer, so the engine's frame loop
  keeps running while a check waits.
- `events_since(log_len())` taken before an action gives exactly the engine
  events that action caused (the frame loop appends every event to
  `Demo::log`).

### Note slow engine updates during each check

**When you want this.** A check passes but the page stuttered meanwhile; you
want each check's report to say when the engine's per-frame work took too long.

**The shape.** The application's own frame loop calls `engine.tick(timestamp)`
(the engine's update, the call for an application's own loop) once a frame,
times it, and pushes every tick over 8 ms into a shared list
(`Demo::slow_updates`). `run_check` notes the list's length before a check and
reports what was added during it, with the longest.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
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
```

The note `run_check` adds after a check's line (`mod.rs`, the `slow` list) is
shown in "Choose checks and shorten long ones with address switches".

**Watch for.**
- The same loop records every engine event with the timeline time it was seen
  at; checks read it through `Ctx::events_since`.

**See also.** "Drive the engine from the application's own frame loop" in
BLUEPRINTS-Audio-GettingStarted.md for the loop itself; "Share the engine and
the per-frame signals with every page through one context value" in
BLUEPRINTS-ApplicationAndBuild.md for the `Demo` value this loop fills.

### Check a page's pure logic inside the self-test

**When you want this.** A page holds a small decision worth pinning (when a
marker is lit, here) and you want it checked in the same run as everything
else, without sound.

**The shape.** Keep the decision a pure method on a small `Copy` struct in the
page's module (`KnownClicks::lit_at`), make it `pub`, and call it with a table
of cases from a synchronous check; the runner filters it by name like the async
ones.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/pages/analysis.rs
/// A click track whose clicks are at known places: placed on the timeline at `start`, click k is at track time
/// `first + k * spacing`, so at timeline time `start + first + k * spacing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnownClicks {
    /// The timeline time the track was placed at (its sample 0 is heard then, with no offset set).
    pub start: f64,
    /// The track time of the first click.
    pub first: f64,
    /// The time between clicks.
    pub spacing: f64,
    /// The track loops (its clicks go on for ever); otherwise they end with the track.
    pub loops: bool,
}

impl KnownClicks {
    /// The click nearest to timeline time `time`: its number and timeline time (None before the first).
    pub fn nearest(&self, time: f64) -> Option<(u64, f64)> {
        let k = ((time - self.start - self.first) / self.spacing).round();
        (k >= 0.0).then(|| (k as u64, self.start + self.first + k * self.spacing))
    }

    /// Whether the marker of the known clicks is lit at timeline time `time`: for `mark` seconds from each click, and -
    /// for a track that does not loop - only for clicks inside the track (`length`, its length in seconds, when known):
    /// the marker stops when the track has ended.
    pub fn lit_at(&self, time: f64, mark: f64, length: Option<f64>) -> bool {
        let Some((k, at)) = self.nearest(time - mark / 2.0) else {
            return false;
        };
        let inside = self.loops || length.is_none_or(|l| self.first + k as f64 * self.spacing < l);
        inside && time >= at && time < at + mark
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_page.rs
/// The Analysis page's CLICK marker (lit from the click track's KNOWN times) stops when a track that does not loop has
/// ended: the fast click track (150 s, not looped) is lit for its last click and dark after its end; the 2-second track
/// (looped whole) goes on; nothing before the first click. (The page also stops it when the stream says Ended.)
pub fn click_marker_ends(_ctx: &Ctx) -> Outcome {
    use crate::pages::analysis::KnownClicks;
    let mark = 0.1;
    let fast = KnownClicks { start: 100.0, first: 0.0, spacing: 0.5, loops: false };
    let two = KnownClicks { start: 100.0, first: 1.0, spacing: 2.0, loops: true };
    let cases = [
        ("fast, its last click (149.5 s)", fast.lit_at(100.0 + 149.5 + 0.01, mark, Some(150.0)), true),
        ("fast, where a click would be after its end (150.0 s)", fast.lit_at(100.0 + 150.0 + 0.01, mark, Some(150.0)), false),
        ("fast, long after its end", fast.lit_at(100.0 + 200.0 + 0.01, mark, Some(150.0)), false),
        ("fast, between two clicks", fast.lit_at(100.0 + 10.3, mark, Some(150.0)), false),
        ("fast, before the track", fast.lit_at(99.0, mark, Some(150.0)), false),
        ("2-second, looped past its length (121 s)", two.lit_at(100.0 + 121.0 + 0.01, mark, Some(120.0)), true),
    ];
    let wrong: Vec<&str> = cases.iter().filter(|(_, got, want)| got != want).map(|(name, _, _)| *name).collect();
    let lines: Vec<String> = cases.iter().map(|(name, got, _)| format!("{name}: {}", if *got { "lit" } else { "dark" })).collect();
    verdict(wrong.is_empty(), format!("{}{}", lines.join("; "), if wrong.is_empty() { String::new() } else { format!("; WRONG: {}", wrong.join(", ")) }))
}
```

## Driving the self-test from outside the page

### Read the self-test's result from a headless browser

**When you want this.** A machine (a script, a build step, an agent) must run
the in-page checks and learn the outcome, with no screen and no person.

**The shape.** The page needs no special endpoint: the result is the page's
title, and every browser's remote-debugging endpoint lists open pages with
their titles. Chrome is started headless with a fresh profile, the debugging
port and its autoplay switch (so sound may start without a click); the driver
polls `/json/list` until the title starts with "DONE". The console lines carry
the detail.

**Code.**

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

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/MAINTAINER-README.txt
BY HAND, IN A BROWSER: open http://localhost:5230/self-test?selftest (Chrome
lets a page start sound without a click only with its autoplay switch: start
it with --autoplay-policy=no-user-gesture-required, or add &click and click on
the page when asked). For &hide, switch to another tab when the page says
"ACTION hide" in the console and back at "ACTION show".

HEADLESS (how the sample was proven): start Chrome headless with a temporary
profile and the debugging port, then read the title:

    google-chrome --headless=new --remote-debugging-port=9334 \
        --user-data-dir=<an empty folder> --autoplay-policy=no-user-gesture-required \
        "http://127.0.0.1:5230/self-test?selftest"
    curl -s http://127.0.0.1:9334/json/list      # "title": "DONE n passed, m failed"

The console lines come with Chrome's --enable-logging=stderr. The &click and
&hide runs need a driver that answers the ACTION lines over the debugging
protocol (Input.dispatchMouseEvent for the click; Target.createTarget /
Target.activateTarget for another tab in front); such a driver is a
maintainer's tool kept outside the repository.
```

**Watch for.**
- Without the autoplay switch, audio waits for a user action: run with
  `&click` and a driver that clicks (see "Ask an outside driver for user
  actions through console lines"), or click by hand when the page says so.
- The title alone says how many failed; the FAIL lines (page and console) say
  what was measured.
- The driver must also count page exceptions: the frame-loop check's only
  proof is that none happened (see "Prove a dropped handle stops its callbacks
  and unregisters").

### Ask an outside driver for user actions through console lines

**When you want this.** Some behaviour can only be produced by the browser
itself or a real user: the first click that unlocks audio, another tab coming
to the front. The page cannot fake them, but a driver connected over the
debugging protocol can produce them on request.

**The shape.** The check writes an agreed line to the console - "ACTION
click", "ACTION hide", "ACTION show" - and then waits, with a time limit, for
the effect to be visible from inside the page (`audio_started()`,
`document.hidden`). The driver watches the console and answers each line
(Input.dispatchMouseEvent for the click; Target.createTarget /
Target.activateTarget for another tab in front).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    let ran_on_frames = engine.now() - t0;
    let status_waiting = engine.status();
    web::console_log("ACTION click");
    let started = wait_for(15.0, || engine.audio_started()).await;
    web::sleep_ms(1000.0).await;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
    let n0 = engine.now();
    let w0 = web::now_ms();
    web::console_log("ACTION hide");
    let hidden = wait_for(10.0, || web::window().document().is_some_and(|d| d.hidden())).await;
    let paused = wait_for(5.0, || engine.status() == AudioStatus::Paused).await;
    web::sleep_ms(4000.0).await;
    let status_hidden = engine.status();
    let n1 = engine.now();
    let w1 = web::now_ms();
    web::console_log("ACTION show");
    let visible = wait_for(10.0, || web::window().document().is_some_and(|d| !d.hidden())).await;
    let running = wait_for(5.0, || engine.status() == AudioStatus::Running).await;
    web::sleep_ms(500.0).await;
```

**Watch for.**
- Always wait with a limit (`wait_for(10.0, ...)`) and report the failure in
  words ("the page could not be hidden in this browser") rather than hang.
- While the page is hidden, timers run slowly and no animation frames come:
  the recorder (which runs on the main thread) cannot judge sound then, so the
  hidden-page cut check records across the hide and judges the return.

## Recording what the engine played

### Record what the engine played with a processor on its output

**When you want this.** You want to measure what the browser actually played -
start samples, seams, levels, frequencies - not what the code asked for.

**The shape.** The engine offers `connect_output(&node)`: it sends everything
heard into a node of the application's, in the engine's own audio context
(`audio_context()`). The recorder builds a small graph there: a two-channel
gain node (the intake) split into the first two inputs of a three-input merger,
a pilot into the third, all into a script processor node of 4096-sample blocks.
The processor only runs while its output is pulled, so it feeds the destination
through a gain of 0. On drop it disconnects everything and stops the pilot.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
impl Recorder {
    /// Makes the recorder, connects the engine's output to it, starts its pilot and measures its latency (a reference
    /// click a quarter of a second ahead). Err when the browser refuses a node or the reference click is never
    /// recorded.
    pub async fn start(engine: &AudioEngine) -> Result<Recorder, String> {
        let context = engine.audio_context();
        let rate = context.sample_rate() as f64;
        let e = |e: wasm_bindgen::JsValue| format!("{e:?}");
        // The sound (two channels; a mono sound such as the reference click is spread to both) and the pilot, into one
        // three-channel input: intake -> splitter -> merger inputs 0 and 1; pilot -> merger input 2.
        let node = context.create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BLOCK, 3, 1).map_err(e)?;
        let intake = context.create_gain().map_err(e)?;
        intake.set_channel_count(2);
        intake.set_channel_count_mode(ChannelCountMode::Explicit);
        let splitter = context.create_channel_splitter_with_number_of_outputs(2).map_err(e)?;
        let merger = context.create_channel_merger_with_number_of_inputs(3).map_err(e)?;
        intake.connect_with_audio_node(&splitter).map_err(e)?;
        splitter.connect_with_audio_node_and_output_and_input(&merger, 0, 0).map_err(e)?;
        splitter.connect_with_audio_node_and_output_and_input(&merger, 1, 1).map_err(e)?;
        merger.connect_with_audio_node(&node).map_err(e)?;
        // The processor runs only while its output is pulled: into the destination through a gain of 0.
        let silent = context.create_gain().map_err(e)?;
        silent.gain().set_value(0.0);
        node.connect_with_audio_node(&silent).map_err(e)?;
        silent.connect_with_audio_node(&context.destination()).map_err(e)?;
        // The pilot: one period of the sawtooth, looped, from an exact sample a moment ahead.
        let saw: Vec<f32> = (0..PILOT_PERIOD).map(|n| (n as f64 / PILOT_PERIOD as f64) as f32).collect();
        let buffer = context.create_buffer(1, PILOT_PERIOD as u32, rate as f32).map_err(e)?;
        buffer.copy_to_channel(&saw, 0).map_err(e)?;
        let pilot = context.create_buffer_source().map_err(e)?;
        pilot.set_buffer(Some(&buffer));
        pilot.set_loop(true);
        pilot.connect_with_audio_node_and_output_and_input(&merger, 0, 2).map_err(e)?;
        let pilot_start = ((context.current_time() + 0.05) * rate).ceil() as i64;
        pilot.start_with_when(pilot_start as f64 / rate).map_err(e)?;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
        node.set_onaudioprocess(Some(closure.as_ref().unchecked_ref()));
        engine.connect_output(intake.as_ref()).map_err(|e| e.to_string())?;
        let recorder = Recorder { context, rate, node, intake, splitter, merger, pilot, silent, engine: engine.clone(), state, _closure: closure };
        recorder.measure_latency().await?;
        Ok(recorder)
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
impl Drop for Recorder {
    fn drop(&mut self) {
        self.engine.disconnect_output(self.intake.as_ref());
        self.node.set_onaudioprocess(None);
        let source: &web_sys::AudioScheduledSourceNode = &self.pilot;
        let _ = source.stop();
        let _ = self.pilot.disconnect();
        let _ = self.intake.disconnect();
        let _ = self.splitter.disconnect();
        let _ = self.merger.disconnect();
        let _ = self.node.disconnect();
        let _ = self.silent.disconnect();
    }
}
```

**Watch for.**
- Create nodes in the engine's context, but leave its state (suspend, resume,
  close) to the engine: it reads a suspension it did not make as an
  interruption (AGENT-README, COMMON PITFALLS).
- The web-sys features for the nodes used (ScriptProcessorNode,
  ChannelSplitterNode, ChannelMergerNode, AudioProcessingEvent...) must be named
  in the frontend's Cargo.toml (AGENT-README, THE ENGINE).
- `disconnect_output(&node)` in `Drop`, or the engine keeps feeding a dead
  graph.

### Place every recorded block by a pilot recorded beside the sound

**When you want this.** You need to know which audio-context sample each
recorded sample is, to the sample, and the processor event's `playbackTime`
cannot tell you.

**The shape.** A third input channel carries a looped sawtooth started at an
exact context sample: its value times its period says which context sample a
recorded sample is, modulo the period. `playbackTime` (with a latency measured
once) only picks the period. Blocks whose pilot does not run through them one
sample at a time, blocks that arrive twice and blocks never received are left
out and counted, and the run's end reports them.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
//! What the self-test hears: a recorder on the engine's output (the browser's script processor node, fed through
//! `AudioEngine::connect_output`), whose blocks carry the audio-context sample they belong to, and the measurements
//! made on what it recorded (onsets, continuity of a steady tone, levels, frequency).
//!
//! WHERE EACH BLOCK BELONGS comes from a PILOT recorded beside the sound: a third channel into the script processor
//! carries a sawtooth started at an exact audio-context sample (sample `n` of it is `(n mod PILOT_PERIOD) /
//! PILOT_PERIOD`, exact in 32-bit floats), so every recorded sample says which context sample it is - modulo the
//! pilot's period. The block's playback time (`AudioProcessingEvent.playbackTime`) only picks the period: the browser
//! computes it when the page handles the event, from the context's sample counter AT THAT MOMENT (Chrome), so it lies
//! a render quantum (128 samples) or more off whenever the page handles a block a little late - which it does now and
//! then, for stretches of time. Blocks whose pilot does not run through them in order (a buffer the browser reused
//! before the page read it) are left out and counted; so are blocks the page never got, and blocks it got twice.
//!
//! The reference click the recorder starts itself at an exact context sample, straight into its input (not through the
//! engine), checks the pilot once: it must be heard at the very sample the pilot says.
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// The recorder's block length, in samples.
const BLOCK: u32 = 4096;

/// The pilot's period, in samples (1.4 s at 48 kHz: far more than the playback time is ever off by).
const PILOT_PERIOD: i64 = 1 << 16;

/// One recorded block: the audio-context sample number of its first sample and the two channels.
#[derive(Clone, Debug)]
pub struct Block {
    /// The audio-context sample number (the context's time times its rate) of the block's first sample.
    pub first: i64,
    /// Left.
    pub left: Vec<f32>,
    /// Right.
    pub right: Vec<f32>,
}

type BlockSink = Box<dyn FnMut(&Block)>;

/// The context sample (modulo [`PILOT_PERIOD`]) of the first sample of a block, read from its pilot channel; None when
/// the pilot does not run through the block one sample at a time (a block not of one piece, or before the pilot
/// began). At most two samples may disagree (the pilot's wrap, where a start between two samples interpolates).
fn pilot_phase(pilot: &[f32]) -> Option<i64> {
    let phase = |j: usize| ((pilot[j] as f64 * PILOT_PERIOD as f64).round() as i64 - j as i64).rem_euclid(PILOT_PERIOD);
    let candidates = [phase(0), phase(1), phase(2)];
    let phase0 = if candidates[0] == candidates[1] || candidates[0] == candidates[2] { candidates[0] } else { candidates[1] };
    let disagree = (0..pilot.len()).filter(|j| phase(*j) != phase0).count();
    (disagree <= 2).then_some(phase0)
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
            // The context sample of the block's first sample: the one of the pilot's phase nearest to where the
            // playback time puts it.
            let estimate = playback - latency;
            let off = (start + phase - estimate).rem_euclid(PILOT_PERIOD);
            let off = if off >= PILOT_PERIOD / 2 { off - PILOT_PERIOD } else { off };
            let first = estimate + off;
            *s.playback_error.entry(-off).or_insert(0) += 1;
            if let Some(next) = s.next_first {
                if first < next {
                    s.repeated += 1;
                    return;
                }
                if first > next {
                    s.missed += ((first - next) as f64 / BLOCK as f64).round().max(1.0) as u64;
                }
            }
            s.next_first = Some(first + left.len() as i64);
            let block = Block { first, left, right };
            if let Some(sink) = s.sink.as_mut() {
                sink(&block);
            }
            if s.keep {
                s.blocks.push(block);
            }
        });
```

**Watch for.**
- Why not `playbackTime`: Chrome computes it when the page handles the event,
  from the context's sample counter at that moment, so it is a render quantum
  (128 samples) or more off whenever the page is late (MAINTAINER-README, WHY
  THE PILOT).
- The pilot's period (65536 samples, about 1.4 s at 48 kHz) must exceed the
  largest error of the playback time.
- A sawtooth of `n / PERIOD` is exact in 32-bit floats, so the phase can be
  recovered by rounding.

### Measure the recorder's latency with a reference click started on the context

**When you want this.** Before trusting the recorder you need its latency
(playback time minus a block's first sample) and a proof that the pilot names
the right sample.

**The shape.** A one-sample buffer of 1.0 is started straight into the
recorder's intake (not through the engine) at an exact context sample a
quarter of a second ahead. The processor closure, until the latency is known,
looks for that click in each block: its index gives the block's first sample,
from which the latency and the pilot check follow. The start waits up to three
seconds and fails in words when the click is never heard.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
    async fn measure_latency(&self) -> Result<(), String> {
        let at = ((self.context.current_time() + 0.25) * self.rate).ceil() as i64;
        let buffer = self.context.create_buffer(1, 1, self.rate as f32).map_err(|e| format!("{e:?}"))?;
        buffer.copy_to_channel(&[1.0], 0).map_err(|e| format!("{e:?}"))?;
        let click = self.context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
        click.set_buffer(Some(&buffer));
        click.connect_with_audio_node(&self.intake).map_err(|e| format!("{e:?}"))?;
        self.state.borrow_mut().reference = Some(at);
        click.start_with_when(at as f64 / self.rate).map_err(|e| format!("{e:?}"))?;
        for _ in 0..60 {
            web::sleep_ms(50.0).await;
            if self.state.borrow().latency.is_some() {
                let _ = click.disconnect();
                return match self.reference_check() {
                    Some(0) => Ok(()),
                    other => Err(format!("the pilot put the reference click {other:?} samples (modulo {PILOT_PERIOD}) from the sample it was started at")),
                };
            }
        }
        Err("the recorder never heard its reference click (is the audio running?)".to_string())
    }

    /// The recorder's latency, in samples (a block's playback time minus its first sample, as the reference click
    /// found it).
    pub fn latency(&self) -> i64 {
        self.state.borrow().latency.unwrap_or(0)
    }

    /// The pilot's sample of the reference click against the sample it was started at (Some(0): they agree).
    pub fn reference_check(&self) -> Option<i64> {
        self.state.borrow().reference_check
    }
```

The closure's side (before the latency is known):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
            let Some(latency) = s.latency else {
                // Before the latency is known: the block holding the reference click (started at an exact sample)
                // says where blocks are against their playback time, and checks the pilot.
                if let Some(reference) = s.reference {
                    if let Some(index) = left.iter().position(|v| *v > 0.5) {
                        let first = reference - index as i64;
                        s.latency = Some(playback - first);
                        s.reference_check = Some((start + phase - first).rem_euclid(PILOT_PERIOD));
                        s.next_first = Some(first + left.len() as i64);
                    }
                }
                return;
            };
```

**Watch for.**
- "the recorder never heard its reference click (is the audio running?)": the
  recorder can only start after audio has started, which is why the runner
  makes it after the start check.

### Record for a while, around an action, or continuously

**When you want this.** Different checks need the recording in different
shapes: a fixed span after setting something up, exactly the span around an
action, or a measurement over minutes without keeping the samples.

**The shape.** `record(seconds)` keeps blocks for a wall-clock time and returns
them; `begin()` / `take()` bracket an action; `set_sink(Some(..))` hands every
block to a closure (nothing kept) until `set_sink(None)`. `sample_of(t)` maps a
timeline time to the context sample the engine starts sound for it at
(`context_time_for`), so expectations are in the same units as the recording.
`join` turns blocks into one run and says whether it has holes.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
    /// Records for `seconds` (wall time) and gives the blocks.
    pub async fn record(&self, seconds: f64) -> Vec<Block> {
        {
            let mut s = self.state.borrow_mut();
            s.blocks.clear();
            s.keep = true;
        }
        web::sleep_ms(seconds * 1000.0).await;
        let mut s = self.state.borrow_mut();
        s.keep = false;
        std::mem::take(&mut s.blocks)
    }

    /// Starts keeping what is recorded (for something done while it records); [`take`](Self::take) gives it.
    pub fn begin(&self) {
        let mut s = self.state.borrow_mut();
        s.blocks.clear();
        s.keep = true;
    }

    /// Stops keeping and gives what was recorded since [`begin`](Self::begin).
    pub fn take(&self) -> Vec<Block> {
        let mut s = self.state.borrow_mut();
        s.keep = false;
        std::mem::take(&mut s.blocks)
    }

    /// Hands every block to `sink` from now on (a measurement over a long time, nothing kept); None stops it.
    pub fn set_sink(&self, sink: Option<BlockSink>) {
        self.state.borrow_mut().sink = sink;
    }

    /// The audio-context sample number of a timeline time (where the engine starts its sound for it).
    pub fn sample_of(&self, timeline_time: f64) -> Option<i64> {
        self.engine.context_time_for(timeline_time).map(|t| (t * self.rate).round() as i64)
    }
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// The blocks joined into one run of samples (left channel), with the sample number of its first sample; samples of
/// blocks the page missed are left out (the run then has a hole, which `contiguous` reports).
pub struct Run {
    /// The sample number of `samples[0]`.
    pub first: i64,
    /// Left channel.
    pub left: Vec<f32>,
    /// Right channel.
    pub right: Vec<f32>,
    /// False when blocks were missed inside the run.
    pub contiguous: bool,
}

/// Joins recorded blocks.
pub fn join(blocks: &[Block]) -> Run {
    let first = blocks.first().map_or(0, |b| b.first);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut contiguous = true;
    let mut expected = first;
    for block in blocks {
        if block.first != expected {
            contiguous = false;
        }
        left.extend_from_slice(&block.left);
        right.extend_from_slice(&block.right);
        expected = block.first + block.left.len() as i64;
    }
    Run { first, left, right, contiguous }
}

impl Run {
    /// The samples from sample number `from` to `to` (left channel; clipped to the run).
    pub fn span(&self, from: i64, to: i64) -> &[f32] {
        let a = (from - self.first).clamp(0, self.left.len() as i64) as usize;
        let b = (to - self.first).clamp(0, self.left.len() as i64) as usize;
        &self.left[a..b.max(a)]
    }

}
```

**Watch for.**
- A recording begins at any moment, also in the middle of a sound: see "Find
  click onsets only after recorded quiet".
- `sample_of` is `None` before audio has started (no mapping yet); checks
  answer that with a FAIL ("no mapping").

## Measuring a recording

### Make test signals whose every sample is known

**When you want this.** Measuring needs signals with known answers: a click
whose sample is exact, a tone that loops with no seam, click tracks whose
clicks lie at known times.

**The shape.** Small signals are made in the page as `SampleBlock`s at the
context's own rate (no resampling blurs them) and registered with
`add_samples`: a one-sample impulse; a sine of a whole number of periods,
looped; a half-second block with a click at sample 0, looped (a click every
half second on the context's own samples). Longer signals are files generated
with ffmpeg's expression generator, their exact click positions written down
beside them.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_mix.rs
/// The name of the self-test's one-sample click (a single sample of 1.0, then silence).
pub const IMPULSE: &str = "selftest-impulse";

/// Registers the one-sample click at the context's rate (so that no resampling blurs it).
pub fn ensure_impulse(engine: &AudioEngine) -> Result<(), String> {
    if engine.sound_info(IMPULSE).is_some() {
        return Ok(());
    }
    let rate = engine.sample_rate() as u32;
    let mut samples = vec![0.0f32; 256];
    samples[0] = 1.0;
    let block = SampleBlock::new(rate, vec![samples]).map_err(|e| e.to_string())?;
    engine.add_samples(IMPULSE, block, SoundOptions { analysis: false, ..SoundOptions::default() }).map(|_| ()).map_err(|e| e.to_string())
}

/// A steady sine (peak 0.5) as a looping sound at the context's rate.
fn ensure_tone(engine: &AudioEngine, name: &str, frequency: f32, options: SoundOptions) -> Result<(), String> {
    ensure_tone_at(engine, name, frequency, 0.5, options)
}

/// A steady sine of peak `level` as a looping sound at the context's rate.
fn ensure_tone_at(engine: &AudioEngine, name: &str, frequency: f32, level: f32, options: SoundOptions) -> Result<(), String> {
    let rate = engine.sample_rate();
    // A whole number of periods in the block, so that the loop has no seam.
    let periods = (frequency).round() as usize;
    let length = (periods as f32 * rate / frequency).round() as usize;
    let tone: Vec<f32> = (0..length).map(|i| (i as f32 * frequency * std::f32::consts::TAU / rate).sin() * level).collect();
    let block = SampleBlock::new(rate as u32, vec![tone]).map_err(|e| e.to_string())?;
    engine.add_samples(name, block, SoundOptions { looping: SoundLoop::Whole, ..options }).map(|_| ()).map_err(|e| e.to_string())
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// A loaded sound of half a second at the context's rate with a click (0.8) at its start: looped, it clicks every
/// half second on the context's own samples, whatever the timeline does around it.
const TICK_LOOP: &str = "selftest-tick-loop";

fn ensure_tick_loop(engine: &AudioEngine) -> Result<(), String> {
    if engine.sound_info(TICK_LOOP).is_some() {
        return Ok(());
    }
    let rate = engine.sample_rate() as u32;
    let mut samples = vec![0.0f32; rate as usize / 2];
    samples[0] = 0.8;
    let block = SampleBlock::new(rate, vec![samples]).map_err(|e| e.to_string())?;
    engine.add_samples(TICK_LOOP, block, SoundOptions { analysis: false, looping: SoundLoop::Whole, ..SoundOptions::default() }).map(|_| ()).map_err(|e| e.to_string())
}
```

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
  tone500-48k.ogg        a steady 500 Hz tone, 48 kHz mono, 150 s (joins, drift, rate)
  tone441-44k.ogg        a steady 441 Hz tone, 44.1 kHz mono, 40 s (joins through the resampler)
  loop500-48k.ogg        500 Hz, exactly 4 s (whole periods), 48 kHz mono (seamless loops)
  clicks-48k.ogg         a tick every 0.5 s (a louder one every 10 s), 48 kHz mono, 150 s (exact
                         positions, seeks, drift): click k begins at sample 24000 * k
  clicks-2s-48k.ogg      a tick once every 2 s, 48 kHz mono, 120 s (60 clicks; 120 s is a whole
                         number of 2 s periods, so it also loops evenly): click k (k = 0, 1, 2,
                         ...) begins at sample 48000 * (1 + 2k) - at 1 s, 3 s, 5 s, ... of the
                         track; nothing else in the file (for judging how late a beat indicator
                         is against the click)
```

The same file describes the tick of both click tracks: 30 ms of a 1 kHz sine
starting at phase 0 on the click's own sample, under a decaying envelope that
is exactly 0 at 30 ms; decoded, its first sample above 0.15 is 2 samples after
the click's own, and the encoder's pre-echo before it stays below 0.06.

**Watch for.**
- `analysis: false` on test sounds that need no analysis keeps the engine's
  work down.
- `ensure_impulse` and the tick-loop helper check `sound_info(name)` first, so
  checks share one registered sound instead of adding it twice.
- A tick of 30 ms of 1 kHz, not a few milliseconds: very short sounds after
  silence can be swallowed by wireless headsets (AUDIO-FILES.txt).

### Find click onsets only after recorded quiet

**When you want this.** You time clicks in a recording and must not mistake
the middle of a click, where a recording happened to begin, for its start.

**The shape.** An onset is the first sample above a threshold after at least
`quiet` samples below it. Before the first onset of a recording, the quiet must
have been recorded: at least 100 samples (or `quiet` when fewer). The click
tracks' threshold is 0.15: the decoded tick's first sample above it is 2
samples after its own, and the encoder's pre-echo stays below 0.06.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// The level above which a tick of the click tracks (clicks-48k.ogg, clicks-2s-48k.ogg) counts as begun. A tick is a
/// 1 kHz tone of 30 ms whose first sample (0) is the tick's own sample: decoded, its first sample above this level is 2
/// samples later, for every tick of both files; the Ogg/Vorbis encoder's pre-echo before it stays below 0.06.
pub const CLICK_THRESHOLD: f32 = 0.15;
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// Quiet samples that must have been recorded before the FIRST onset of a recording (see [`onsets`]): more than any
/// stretch below the threshold inside a sounding tick or tone (a 1 kHz tick crosses zero every 24 samples), fewer than
/// lie between a recording's start and a click just after it.
pub const RECORDED_QUIET: usize = 100;

/// The sample numbers at which the signal rises above `threshold` (in absolute value) after at least `quiet` samples
/// below it: the onsets of clicks. Before the first onset the quiet must have been RECORDED - at least
/// [`RECORDED_QUIET`] samples of it (or `quiet`, when that is fewer): a recording that begins INSIDE a click (it starts
/// at any moment) holds no onset of it, its first sample above the threshold is wherever the recording began
/// (measured: a first click "342 samples late", the rest exact); one that begins just before a click holds that
/// click's onset.
pub fn onsets(samples: &[f32], first: i64, threshold: f32, quiet: usize) -> Vec<i64> {
    let mut found = Vec::new();
    let mut below = 0;
    let mut heard = false;
    for (k, v) in samples.iter().enumerate() {
        if v.abs() > threshold {
            if below >= if heard { quiet } else { quiet.min(RECORDED_QUIET) } {
                found.push(first + k as i64);
            }
            heard = true;
            below = 0;
        } else {
            below += 1;
        }
    }
    found
}
```

**Watch for.**
- Measured: without the recorded-quiet rule a first click read "342 samples
  late", the rest exact (the doc comment above).
- The same rule is repeated inside the long-stream check's block sink, which
  finds onsets as blocks arrive without keeping them.

### Time a sound against a reference click in the same recording

**When you want this.** You want where the engine's sound lies, to the sample,
without trusting the recorder's own block timing.

**The shape.** A reference click of -1 is started straight on the context
(into the recorder's input) a fixed 1000 samples after the context sample the
timeline maps the engine's click to. Both are in one recording a few
milliseconds apart; the engine's click is the positive onset, the reference the
negative one, so their distance is independent of the recorder's latency and
missed blocks. A recording whose two clicks are not about the expected
distance apart is made again for the next click.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// How many samples after the context sample the timeline maps a time to the reference click is started.
const REFERENCE_AFTER: i64 = 1000;

/// Where a click of the engine's, due at timeline time `at`, is heard against a reference click started straight on
/// the context (into the recorder, not through the engine) [`REFERENCE_AFTER`] samples after the context sample the
/// timeline maps `at` to. Both are in one recording, a few milliseconds apart, so the recorder's own timing (its
/// latency, the times it gives its blocks, blocks it missed elsewhere) cancels out: the result is how far the
/// engine's click lies from where the timeline puts it, in samples, plus a constant of the click's own shape. `next`
/// gives the timeline time of a click still to come; a recording whose two clicks do not lie about the expected
/// distance apart (a block missed between them) is made again for the next one, `tries` times in all.
async fn against_reference(ctx: &Ctx, next: &dyn Fn() -> f64, tries: usize) -> Result<i64, String> {
    let rec = ctx.rec()?;
    let mut seen = Vec::new();
    for _ in 0..tries.max(1) {
        let at = next();
        let sample = rec.sample_of(at).ok_or("no mapping")?;
        let context = rec.context();
        let buffer = context.create_buffer(1, 1, rec.rate() as f32).map_err(|e| format!("{e:?}"))?;
        buffer.copy_to_channel(&[-1.0], 0).map_err(|e| format!("{e:?}"))?;
        let reference = context.create_buffer_source().map_err(|e| format!("{e:?}"))?;
        reference.set_buffer(Some(&buffer));
        reference.connect_with_audio_node(rec.input()).map_err(|e| format!("{e:?}"))?;
        reference.start_with_when((sample + REFERENCE_AFTER) as f64 / rec.rate()).map_err(|e| format!("{e:?}"))?;
        let wait = (at - ctx.engine.now()).max(0.0) + 0.35;
        let run = join(&rec.record(wait).await);
        let _ = reference.disconnect();
        let heard = onsets(&run.left, run.first, super::capture::CLICK_THRESHOLD, 100);
        let value = |s: i64| run.left.get((s - run.first) as usize).copied().unwrap_or(0.0);
        let found = heard.iter().copied().find(|s| value(*s) < -0.5).and_then(|r| heard.iter().copied().filter(|s| *s < r && value(*s) > 0.0).last().map(|c| (r, c)));
        if let Some((r, c)) = found {
            let offset = r - REFERENCE_AFTER - c;
            if offset.abs() < 200 {
                return Ok(-offset);
            }
            seen.push(offset);
        }
    }
    Err(format!("the click and its reference were not found together in the recording (offsets seen {seen:?})"))
}

/// The timeline time of the next click at least 0.4 s after `now` of a click every half second from `t0 + offset`.
fn next_click(now: f64, t0: f64, offset: f64) -> f64 {
    let k = ((now + 0.4 - t0 - offset) / 0.5).ceil().max(0.0);
    t0 + offset + k * 0.5
}
```

**Watch for.**
- Positive engine clicks and a negative reference let one onset list be split
  by sign.
- The pause/resume check compares this offset before and after ten pause
  cycles: any drift shows as a non-zero difference.

### Judge a steady tone's continuity with the second-difference residual

**When you want this.** You want to prove there is no seam - no gap, step or
click - anywhere in a steady tone: across the joins of streamed pieces, a loop
wrap, a resampler, a rate change.

**The shape.** For a perfect sine of frequency f, `x[n+1] + x[n-1] - 2cos(w)
x[n]` is zero whatever its level and phase; a seam makes it large. The largest
residual is the test; the median shows the noise floor. Because the recorder
guarantees only each block's own samples, it is judged block by block.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// The continuity of a steady sine of `frequency` Hz at `rate`: the largest and the median of
/// |x[n+1] + x[n-1] - 2 cos(w) x[n]| over the samples (zero for a perfect sine whatever its level and phase; a gap,
/// a step or a click at a join makes it large), and the sine's peak level.
pub fn sine_residual(samples: &[f32], frequency: f64, rate: f64) -> (f64, f64, f64) {
    if samples.len() < 3 {
        return (0.0, 0.0, 0.0);
    }
    let c = 2.0 * (std::f64::consts::TAU * frequency / rate).cos();
    let mut residuals: Vec<f64> = samples.windows(3).map(|w| (w[2] as f64 + w[0] as f64 - c * w[1] as f64).abs()).collect();
    let peak = samples.iter().fold(0.0f64, |m, v| m.max(v.abs() as f64));
    let largest = residuals.iter().cloned().fold(0.0, f64::max);
    let middle = residuals.len() / 2;
    residuals.select_nth_unstable_by(middle, |a, b| a.total_cmp(b));
    (largest, residuals[middle], peak)
}

/// The continuity of a steady sine judged block by block (see [`sine_residual`]): what the recorder guarantees is
/// each block's own samples; between blocks the page may have missed one, or (in a context the browser resamples
/// to the device's rate) been handed blocks whose times do not join. The largest residual of all blocks, the median
/// of the first, the peak, and the number of blocks. A seam at a join of the engine's pieces lies inside a block
/// for most joins (pieces of 0.1 s, blocks of 4096 samples).
pub fn sine_residual_parts(blocks: &[Block], frequency: f64, rate: f64) -> (f64, f64, f64, usize) {
    let mut largest = 0.0f64;
    let mut median = 0.0;
    let mut peak = 0.0f64;
    for (k, block) in blocks.iter().enumerate() {
        let (l, m, p) = sine_residual(&block.left, frequency, rate);
        largest = largest.max(l);
        peak = peak.max(p);
        if k == 0 {
            median = m;
        }
    }
    (largest, median, peak, blocks.len())
}

/// The index of the largest residual (where a seam would be), for a report.
pub fn worst_residual_at(samples: &[f32], frequency: f64, rate: f64) -> usize {
    let c = 2.0 * (std::f64::consts::TAU * frequency / rate).cos();
    samples.windows(3).map(|w| (w[2] as f64 + w[0] as f64 - c * w[1] as f64).abs()).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(k, _)| k + 1)
}
```

**Watch for.**
- A one-sample seam in a sine of peak p is about `p * 2 pi f / rate` in this
  measure; the checks pass below 0.005 (the joins check prints the figure).
- A seam at a block boundary is missed; the engine's joins (pieces of 0.1 s)
  mostly fall inside blocks of 4096 samples.

### Measure a cut for a click as the largest step against the tone's own

**When you want this.** You want to prove that stopping, pausing, seeking or
muting never pops - by a number, not by ear.

**The shape.** Play a steady 500 Hz tone, record across the cut, and find the
largest sample-to-sample step INSIDE each recorded block (between blocks the
recorder's times can be off). Divide by the tone's own largest step (from the
first block, before the cut). A hard cut at a sample that is not 0 is up to
the tone's whole level - about fifteen times its own step at 500 Hz; a faded
cut adds almost nothing. The limit is twice the tone's own step. The level of
the last 0.1 s says whether the sound is gone (or back).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_cuts.rs
//! Cuts without a click: every way the engine cuts sound that is sounding (and every way it brings it back), recorded
//! on a steady 500 Hz tone and measured as the largest sample-to-sample step of the recording against the tone's own
//! largest step. A cut at a sample that is not 0 is a step of up to the tone's whole level (about fifteen times its
//! own largest step at 500 Hz); a faded cut adds almost nothing to the tone's own step.

use codebrix_audio::browser::{AudioEngine, AudioStatus, PlayOptions, SoundOptions, StreamOptions};
use codebrix_audio::mixing::{CopyLimit, WhenFull};
use codebrix_audio::playback::SoundLoop;
use codebrix_audio::raw::SampleBlock;

use super::capture::{rms, Block};
use super::{open, verdict, wait_for, wait_playing, Ctx, Outcome};
use crate::demo::TrackSource;
use crate::web;

/// A cut may make the recording's largest step at most this many times the tone's own largest step.
pub const STEP_LIMIT: f64 = 2.0;

/// The tone's frequency.
const TONE: f64 = 500.0;

/// The recording split into runs of samples that follow each other (split where the page missed a block or the
/// context was suspended): the sample number of each run's first sample, and its left channel.
pub fn runs(blocks: &[Block]) -> Vec<(i64, Vec<f32>)> {
    let mut found: Vec<(i64, Vec<f32>)> = Vec::new();
    for block in blocks {
        match found.last_mut() {
            Some((first, samples)) if *first + samples.len() as i64 == block.first => samples.extend_from_slice(&block.left),
            _ => found.push((block.first, block.left.clone())),
        }
    }
    found
}

/// The largest sample-to-sample step INSIDE each recorded block, and the sample number where it is. What the recorder
/// guarantees is a block's own samples: between two blocks its times can be off (a block of the wrong moment joined to
/// the one before would read as a step). A cut lies inside a block but for one sample in 4096.
pub fn largest_step_in_blocks(blocks: &[Block]) -> (f64, i64) {
    let runs: Vec<(i64, Vec<f32>)> = blocks.iter().map(|b| (b.first, b.left.clone())).collect();
    largest_step(&runs)
}

/// The largest sample-to-sample step inside the runs, and the sample number where it is.
pub fn largest_step(runs: &[(i64, Vec<f32>)]) -> (f64, i64) {
    let mut worst = (0.0f64, 0i64);
    for (first, samples) in runs {
        for (k, pair) in samples.windows(2).enumerate() {
            let step = (pair[1] - pair[0]).abs() as f64;
            if step > worst.0 {
                worst = (step, first + k as i64 + 1);
            }
        }
    }
    worst
}

/// The tone's own largest step: that of the first 4096 samples recorded (the steady tone before the cut).
fn own_step(blocks: &[Block]) -> f64 {
    blocks.first().map_or(0.0, |b| b.left.windows(2).map(|w| (w[1] - w[0]).abs() as f64).fold(0.0, f64::max))
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_cuts.rs
/// Measures one recording: the largest step against the tone's own (where it lies against `call`, the context
/// sample when the cut was asked for, and the samples around it), and the level of its last 0.1 s.
fn measure(name: &'static str, blocks: &[Block], rate: f64, call: i64, note: String) -> Cut {
    let own = own_step(blocks);
    let all = runs(blocks);
    let (largest, at) = largest_step_in_blocks(blocks);
    let around: Vec<String> = all
        .iter()
        .find(|(first, samples)| at >= *first && at < first + samples.len() as i64)
        .map(|(first, samples)| {
            let k = (at - first) as usize;
            samples[k.saturating_sub(3)..(k + 3).min(samples.len())].iter().map(|v| format!("{v:.3}")).collect()
        })
        .unwrap_or_default();
    let runs_note = if all.len() > 1 { format!(", {} runs", all.len()) } else { String::new() };
    let note = format!("{note}, the largest step {:+.1} ms from the call [{}]{runs_note}", (at - call) as f64 / rate * 1000.0, around.join(" "));
    let tail: Vec<f32> = all.last().map(|(_, s)| s[s.len().saturating_sub((0.1 * rate) as usize)..].to_vec()).unwrap_or_default();
    Cut { name, ratio: if own > 0.0 { largest / own } else { f64::INFINITY }, own, after: rms(&tail), note }
}
```

**Watch for.**
- Record from a little before the call (`rec.begin()`, then 250 ms) so the
  tone's own step is measured on the steady tone.
- Report where the largest step lies against the call, in milliseconds: a step
  long after the call points at something else than the cut.

### Measure level, frequency and one component of a recording

**When you want this.** Checks of volume, mute, fades, pan, cross-fades, rate
and filters need three numbers: how loud, which frequency, and how strong one
component is beside others.

**The shape.** Three small pure functions on `&[f32]`: root-mean-square level;
frequency from interpolated rising zero crossings; the amplitude of one
frequency by a single-bin Goertzel-style sum (so two tones of a cross-fade, or
a fundamental and a harmonic, are measured apart).

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/capture.rs
/// The root-mean-square level.
pub fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The frequency of a steady tone from its rising zero crossings.
pub fn frequency(samples: &[f32], rate: f64) -> f64 {
    let crossings: Vec<f64> = samples.windows(2).enumerate().filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0).map(|(k, w)| k as f64 + (-w[0] as f64) / ((w[1] - w[0]) as f64)).collect();
    if crossings.len() < 2 {
        return 0.0;
    }
    (crossings.len() - 1) as f64 * rate / (crossings[crossings.len() - 1] - crossings[0])
}

/// The amplitude of the component at `frequency` (a Goertzel filter over the samples).
pub fn tone_level(samples: &[f32], frequency: f64, rate: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let w = std::f64::consts::TAU * frequency / rate;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in samples.iter().enumerate() {
        re += *v as f64 * (w * n as f64).cos();
        im -= *v as f64 * (w * n as f64).sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f64
}
```

**Watch for.**
- Compare levels as ratios to a level measured in the same check (the mixing
  check divides by the full tone's level), never as absolute numbers.

### Compare streamed samples with a whole-file decode in the page

**When you want this.** You want to prove a stream started or sought to an
exact sample: the samples it handed on must be identical to the file's own at
that position.

**The shape.** The whole file is fetched with the generated client and decoded
in the page by the crate's browser-free `VorbisStreamDecoder`; that is the
reference. A processing hook installed on the stream logs each piece's track
position and first samples (the hook sees samples after decoding, with their
exact positions). The comparison finds the first piece near the target, checks
its position is the target and its samples are bit-identical.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// The whole file decoded by the crate's decoder in the page (the reference samples), first channel.
async fn decode_all(file: &str) -> Result<(Vec<f32>, u32, f64), String> {
    let bytes = tracks::track_bytes(file).await.map_err(|e| e.message())?;
    let started = web::now_ms();
    let mut decoder = VorbisStreamDecoder::new();
    decoder.push_bytes(&bytes);
    decoder.end_of_bytes();
    let mut samples = Vec::new();
    let mut rate = 0;
    loop {
        let decoded = decoder.decode(8192).map_err(|e| e.to_string())?;
        if let Some(piece) = decoded.piece {
            rate = piece.sample_rate;
            samples.extend_from_slice(&piece.channels[0]);
        }
        if decoded.state == DecoderState::Finished {
            break;
        }
    }
    Ok((samples, rate, web::now_ms() - started))
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// The hook's first calls: (track position, rate, the first samples).
type HookLog = Rc<RefCell<Vec<(u64, u32, Vec<f32>)>>>;

fn logging_hook(log: &HookLog) -> Box<dyn codebrix_audio::raw::SampleProcessor> {
    let log = log.clone();
    Box::new(move |position: u64, rate: u32, channels: &mut [Vec<f32>]| {
        let mut l = log.borrow_mut();
        if l.len() < 4000 {
            l.push((position, rate, channels[0].iter().take(2048).copied().collect()));
        }
        // The platform's clock provider while the engine is busy (inside its update): the last value, no panic.
        let _ = codebrix_webplatform::timeline::clock_provider().map(|c| c.now());
    })
}

/// Compares what the hook was handed from track position `target` on with the reference decode.
fn compare_from(log: &HookLog, from_entry: usize, target: u64, reference: &[f32]) -> Result<String, String> {
    let l = log.borrow();
    // The first piece handed over near the target (pieces of the old position decoded ahead may still come before it).
    let first = l.iter().skip(from_entry).find(|(p, _, _)| p.abs_diff(target) < 48_000).ok_or_else(|| format!("no samples near {target} reached the hook"))?;
    if first.0 != target {
        return Err(format!("the first sample after the seek is at position {}, not {target}", first.0));
    }
    let expected = &reference[target as usize..(target as usize + first.2.len()).min(reference.len())];
    let difference = first.2.iter().zip(expected).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    if difference != 0.0 {
        return Err(format!("the samples after the seek differ from the whole-file decode by up to {difference}"));
    }
    Ok(format!("first sample at position {target} exactly, its first {} samples identical to the whole-file decode", first.2.len()))
}
```

**Watch for.**
- Pieces of the old position decoded ahead may still reach the hook after a
  seek; skip to the log length taken before it (`from_entry`).
- The logging hook also reads the platform's clock provider from inside the
  engine's update: it gets the last value, no panic - never call the engine
  itself from a hook.

## Clocks, frames and lifetimes

### Read two clocks at one moment

**When you want this.** You relate two readings that each read the clock
themselves - a stream's `position()` and the engine's `now()` - and need them
to describe the same instant.

**The shape.** The browser's performance clock moves in steps (a tenth of a
millisecond in Chrome, about 5 samples at 48 kHz). Read `now()`,
`position()`, `now()`; keep the triple only when both `now()` reads are equal,
retrying up to 50 times.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// A stream's position() and the timeline's now() read at ONE moment: (now, position, the reads it took, and how far
/// apart (in samples) the two now() reads around position() lay in the reads that were thrown away). Each reads the
/// clocks itself, and the browser's performance clock - which the engine's smooth reading of the audio clock runs on
/// - moves in steps (a tenth of a millisecond in Chrome, about 5 samples at 48 kHz): position() read on one side of a
/// step and now() on the other would put the track a step away from where it is. Read until now() is the same before
/// and after position() (the same step); None when it never was.
fn same_moment(engine: &AudioEngine, stream: &OggStream, rate: f64) -> Option<(f64, f64, usize, Vec<i64>)> {
    let mut apart = Vec::new();
    for tries in 1..=50 {
        let a = engine.now();
        let position = stream.position()?;
        let b = engine.now();
        if a == b {
            return Some((a, position, tries, apart));
        }
        apart.push(((b - a) * rate).round() as i64);
    }
    None
}
```

**Watch for.**
- The thrown-away reads are reported too (how far apart the two `now()` were),
  so a FAIL shows whether the clock was stepping.

### Sample the clock and the status every animation frame

**When you want this.** You check what a picture following the timeline sees,
or a state that lasts only a frame or two (an interruption the engine recovers
from at once).

**The shape.** A task spawned with `codebrix_audio::browser::spawn_local`
awaits `next_frame()` in a loop while a shared flag holds, pushing one reading
per frame into a shared vector; the check clears the flag and reads the vector.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// One frame's readings: the frame's timestamp, the engine's time for it, now(), the raw audio clock, and the
/// browser's getOutputTimestamp() (contextTime, performanceTime) when it has one.
#[derive(Clone, Copy)]
struct FrameReading {
    timestamp: f64,
    at_frame: f64,
    now: f64,
    raw: f64,
    stamp: Option<(f64, f64)>,
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// Reads the clocks every frame until the flag is cleared.
fn sample_frames(engine: &AudioEngine) -> (Rc<RefCell<Vec<FrameReading>>>, Rc<RefCell<bool>>) {
    let readings = Rc::new(RefCell::new(Vec::new()));
    let going = Rc::new(RefCell::new(true));
    let (out, flag, engine) = (readings.clone(), going.clone(), engine.clone());
    spawn_local(async move {
        while *flag.borrow() {
            let timestamp = web::next_frame().await;
            let context: JsValue = engine.audio_context().into();
            let reading = FrameReading { timestamp, at_frame: engine.time_at_frame(timestamp), now: engine.now(), raw: engine.audio_context().current_time(), stamp: output_timestamp(&context) };
            out.borrow_mut().push(reading);
        }
    });
    (readings, going)
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The engine's status and the timeline's time at every animation frame until the flag is cleared. The engine
/// changes its status in its update, once a frame, and asks for the audio again at once after an interruption, so the
/// status may read Interrupted for only a frame or two: a poll every few milliseconds can fall on either side of it,
/// a reading every frame cannot.
fn sample_status(engine: &AudioEngine) -> (Rc<RefCell<Vec<(AudioStatus, f64)>>>, Rc<RefCell<bool>>) {
    let readings = Rc::new(RefCell::new(Vec::new()));
    let going = Rc::new(RefCell::new(true));
    let (out, flag, engine) = (readings.clone(), going.clone(), engine.clone());
    spawn_local(async move {
        while *flag.borrow() {
            web::next_frame().await;
            out.borrow_mut().push((engine.status(), engine.now()));
        }
    });
    (readings, going)
}
```

Both wait on `web::next_frame`, which resolves `requestAnimationFrame` through a
promise, so frames are awaited, not called back:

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
```

**Watch for.**
- A poll every few milliseconds can fall on either side of a one-frame status;
  a reading every frame cannot (the engine changes its status in its update,
  once a frame).

### Prove a dropped handle stops its callbacks and unregisters

**When you want this.** You hand out a handle that keeps something running (the
engine's own frame loop) or registered (the engine as the platform's providers)
and must prove dropping it ends that.

**The shape.** Start it, let it run, drop it, wait. For the frame loop the
proof is outside the page: a closure called after it was dropped would throw,
and the driver counts page exceptions. For the providers it is inside: make a
second engine (it registers itself, replacing the first), check the providers
are set, drop it and check they are gone. That check runs last, since the
page's own engine is no longer registered afterwards.

**Code.**

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_timeline.rs
/// The engine's own frame loop runs while its handle is kept and stops when it is dropped (the driver counts page
/// exceptions: a closure called after it was dropped would be one).
pub async fn frame_loop(ctx: &Ctx) -> Outcome {
    let frames = ctx.engine.run_frame_loop();
    web::sleep_ms(300.0).await;
    drop(frames);
    web::sleep_ms(300.0).await;
    Ok("started, ran 300 ms beside the page's own loop, dropped; no exception in the page (the driver's EXCEPTIONS count is the proof)".to_string())
}

/// A second engine registers itself (replacing the first); dropping it unregisters it. Run last: the page's engine is
/// no longer registered afterwards.
pub async fn drop_engine(_ctx: &Ctx) -> Outcome {
    let second = AudioEngine::new(EngineOptions { start_on_first_action: false, ..EngineOptions::default() }).map_err(|e| e.to_string())?;
    let registered = clock_provider().is_some() && audio_provider().is_some();
    let second_now = second.now();
    let provider_now = clock_provider().map_or(f64::NAN, |c| c.now());
    drop(second);
    let gone = clock_provider().is_none() && audio_provider().is_none();
    verdict(registered && gone, format!("a second engine registered (its time {second_now:.3}, the provider's {provider_now:.3}), and dropping its only handle unregistered both providers: {gone}"))
}
```

**Watch for.**
- One engine per page: a second `AudioEngine::new` replaces the first as the
  platform's clock and sound provider.
- `start_on_first_action: false` keeps the throwaway engine from attaching
  listeners.

## What the backend saw

### Count the backend requests a page makes, from the page

**When you want this.** A check must prove what the page asked the server for
- how many ranged reads a seek took, that nothing was fetched while paused -
from the server's point of view, not the browser's tools.

**The shape.** The backend registers a `RequestLog` singleton and a tiny
inline middleware, registered before `UsePlatformBackend`, that hands every
request to the log before it is answered; the log keeps only paths below
`/api/tracks/`, with their Range header. A `RequestsController` returns the
log from an index on. The build generates a client function for it, so the
self-test calls `requests::requests(since)` like any other action and filters
by path and Range. No proxy and no browser tools are involved.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Program.cs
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
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/RequestLog.cs
/// <summary>
/// The requests for tracks (every path below /api/tracks) since the backend started, with their Range headers: the
/// frontend's self-test reads them (api/requests) to count the ranged reads a seek or a loop takes. Safe to use from
/// several threads at once. Kept in memory; the sample's backend runs for one sitting.
/// </summary>
public sealed class RequestLog
{
    private readonly List<SeenRequest> seen = new List<SeenRequest>();

    /// <summary>Notes a request when it is one for a track.</summary>
    /// <param name="request">The request.</param>
    /// <exception cref="ArgumentNullException"><paramref name="request"/> is null.</exception>
    public void Note(HttpRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);
        string path = request.Path.Value ?? string.Empty;
        if (!path.StartsWith("/api/tracks/", StringComparison.Ordinal)) return;
        lock (seen)
        {
            seen.Add(new SeenRequest { Index = seen.Count, Path = path, Range = request.Headers.Range.ToString() });
        }
    }

    /// <summary>The requests from number <paramref name="since"/> on, in order.</summary>
    /// <param name="since">The number of the first request wanted.</param>
    /// <returns>The requests.</returns>
    public List<SeenRequest> Since(int since)
    {
        lock (seen)
        {
            return seen.Skip(Math.Max(0, since)).ToList();
        }
    }
}
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/RequestsController.cs
/// <summary>The log of the track requests (RequestLog), for the frontend's self-test.</summary>
[ApiController]
[AllowAnonymous]
[Route("api/requests")]
public sealed class RequestsController : ControllerBase
{
    private readonly RequestLog log;

    /// <summary>Creates the controller.</summary>
    /// <param name="log">The request log (one for the backend).</param>
    public RequestsController(RequestLog log)
    {
        this.log = log;
    }

    /// <summary>The track requests from number <paramref name="since"/> on, in order.</summary>
    /// <param name="since">The number of the first request wanted (0 for all).</param>
    /// <returns>The requests.</returns>
    [HttpGet]
    public List<SeenRequest> Requests([FromQuery] int since) => log.Since(since);
}
```

The answer's model is a contract class with every property `[WireRequired]`,
so the generated Rust model has plain fields (`index`, `path`, `range`), none
of them optional:

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Contracts/SeenRequest.cs
using CodeBrix.WebPlatform.Core.Mapping;

namespace AudioDemo.Api.Contracts;

/// <summary>A request for a track, as the backend saw it (RequestLog).</summary>
public sealed class SeenRequest
{
    /// <summary>Its number in the log (0 for the first request since the backend started).</summary>
    [WireRequired]
    public int Index { get; set; }

    /// <summary>The path (for example "/api/tracks/music.ogg").</summary>
    [WireRequired]
    public string Path { get; set; }

    /// <summary>The Range header ("" when there was none).</summary>
    [WireRequired]
    public string Range { get; set; }
}
```

The page's side (the `requests` module is generated from the controller):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// The backend's request log length now.
pub async fn requests_now() -> i32 {
    requests::requests(0).await.map(|r| r.len() as i32).unwrap_or(0)
}

/// The requests for tracks since number `since`: (ranged reads with an end, downloads to the end).
async fn requests_since(since: i32) -> (usize, usize, Vec<String>) {
    let seen = requests::requests(since).await.unwrap_or_default();
    let ranged = seen.iter().filter(|r| r.range.contains('-') && !r.range.ends_with('-')).count();
    let downloads = seen.iter().filter(|r| r.range.is_empty() || r.range.ends_with('-')).count();
    (ranged, downloads, seen.iter().map(|r| if r.range.is_empty() { "whole".to_string() } else { r.range.clone() }).collect())
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// The bytes a request's Range header asks for, in a file of `size` bytes ("bytes=a-b", "bytes=-n", "bytes=a-", or
/// none: the whole file).
fn asked_bytes(range: &str, size: u64) -> u64 {
    let Some(spec) = range.strip_prefix("bytes=") else {
        return size;
    };
    match spec.split_once('-') {
        Some(("", n)) => n.parse().unwrap_or(0),
        Some((a, "")) => size.saturating_sub(a.parse().unwrap_or(0)),
        Some((a, b)) => b.parse::<u64>().unwrap_or(0).saturating_sub(a.parse().unwrap_or(0)) + 1,
        None => size,
    }
}
```

**Watch for.**
- Take `requests_now()` before the action and read `since` that index after
  it.
- The log is in memory and grows for the life of the backend: right for a
  sample that runs for one sitting, not for production.

**See also.** "Return the model itself and take a required query value" in
BLUEPRINTS-Audio-ServingAudioFiles.md for the action and its generated
function; "Host a frontend with sound behind the two platform calls and the
strict policy" in BLUEPRINTS-ApplicationAndBuild.md for where the middleware
sits in the backend's start-up.

## Testing the sound files with .NET tests

### Test the sound-file library with xUnit v3 and SilverAssertions

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/tests/GraphicsDemo.Assets.Tests`, `CodeBrix.WebPlatform/samples/SoundAndPicture/tests/SoundAndPicture.Assets.Tests`.

**When you want this.** You want to prove, without a web host, that the
backend's sound-file library finds every file it should: an ordinary .NET test
project, run with `dotnet test`, beside the in-page self-test.

**The shape.** The tests project references the assets project, so the sound
files are copied beside the test assembly too, and takes xUnit v3 and
SilverAssertions. One static library instance is shared by every test. The
first tests pin the exact lists of names, in order.

**Code.**

The test packages appear by name only; the application's own project file is
the source of truth for the exact packages and versions:

```xml
<!-- Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioDemo.Assets.Tests.csproj -->
  <ItemGroup>
    <!-- The library and, through its project, the sound files copied beside the test assembly (Audio/). -->
    <ProjectReference Include="..\..\backend\AudioDemo.Assets\AudioDemo.Assets.csproj" />
  </ItemGroup>

  <!-- The test packages at the versions of the repository's own test projects. -->
  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" Version="..." />
    <PackageReference Include="xunit.runner.visualstudio" Version="...">
      <PrivateAssets>all</PrivateAssets>
      <IncludeAssets>runtime; build; native; contentfiles; analyzers; buildtransitive</IncludeAssets>
    </PackageReference>
    <PackageReference Include="xunit.v3" Version="..." />
    <PackageReference Include="SilverAssertions..." Version="..." />
  </ItemGroup>
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioLibraryTests.cs
/// <summary>The sound files beside the assembly, found by their file names, and what the backend serves them with.</summary>
public class AudioLibraryTests
{
    private static readonly AudioLibrary Library = new AudioLibrary();

    [Fact]
    public void EffectNames_lists_every_short_sound_by_its_lower_case_file_name()
        => Library.EffectNames.Should().Equal("beep.flac", "beep.mp3", "beep.wav", "buzz-seamless.flac", "buzz.flac", "chime.flac", "kick.flac", "snare.flac", "step.flac", "tick.flac", "tock.flac");

    [Fact]
    public void TrackNames_lists_every_track_by_its_lower_case_file_name()
        => Library.TrackNames.Should().Equal("ambient.ogg", "clicks-2s-48k.ogg", "clicks-48k.ogg", "clicks-cut-48k.ogg", "loop500-48k.ogg", "music.ogg", "tone441-44k.ogg", "tone500-48k.ogg");
```

**Watch for.**
- The tests run in milliseconds and need no host: the library reads its files
  from beside the assembly, where the assets project copied them.
- `dotnet test --solution AudioDemo.slnx` runs them (MAINTAINER-README).

**See also.** "Test an asset library: names, content types, entity tags and the
missing-folder message" for what the rest of the class checks; "Assert that
code throws, and look inside the exception" and "Assert many refusals at once
by folding them into one flag" for two of its tests; "Keep the sound files in a
library copied beside the backend, found by file name" in
BLUEPRINTS-Audio-ServingAudioFiles.md for the library under test.

### Test an asset library: names, content types, entity tags and the missing-folder message

**Also seen in.** SoundAndPicture SoundLibraryTests (the same shape), PlotterDemo FontLibraryTests, GraphicsDemo (the ModelLibrary, LottieLibrary, PictureLibrary, SvgDocumentLibrary, EnvironmentLibrary, FontLibrary and CaptionLibrary tests), GoddessTempleDiscovery ArtCatalogTests.

**When you want this.** A backend library hands named files to an action
(sounds, fonts, models) and the frontend asks for them by name.

**The shape.** The samples' asset tests check the same list of things:
- the exact list of names (`Equal`, lower-case, in order);
- lookup in any case returns the file with its lower-case name;
- the content type per format, and a `ContentTypeOf` that answers null for
  anything else;
- the file's first bytes are the format's magic ("OggS", "fLaC", the TrueType
  sfnt version, "glTF");
- the ETag is quoted, 66 characters long (a 64-hex hash in quotes), the same
  across two library instances and different between files;
- the file is read once (`BeSameAs`);
- null for unknown names, names from the other set, `..` paths and null;
- a missing folder throws with a message that says what copies the files.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioLibraryTests.cs
    [Fact]
    public void GetTrack_hands_out_an_ogg_file_as_audio_ogg_with_a_strong_entity_tag()
    {
        //Arrange
        AudioFile music = Library.GetTrack("Music.OGG");

        //Act
        byte[] start = new byte[4];
        using (FileStream stream = File.OpenRead(music.Path))
        {
            stream.ReadExactly(start);
        }

        //Assert
        music.Name.Should().Be("music.ogg");
        music.ContentType.Should().Be("audio/ogg");
        music.Length.Should().Be(new FileInfo(music.Path).Length);
        music.ETag.Should().StartWith("\"");
        music.ETag.Should().EndWith("\"");
        music.ETag.Length.Should().Be(66);
        // An Ogg file starts with the capture pattern "OggS".
        System.Text.Encoding.ASCII.GetString(start).Should().Be("OggS");
    }
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioLibraryTests.cs
    [Fact]
    public void Entity_tags_differ_between_files_and_stay_the_same_for_one_file()
    {
        //Arrange
        AudioLibrary another = new AudioLibrary();

        //Act
        string first = Library.GetTrack("music.ogg").ETag;
        string again = another.GetTrack("music.ogg").ETag;
        string other = Library.GetTrack("ambient.ogg").ETag;

        //Assert
        again.Should().Be(first);
        other.Should().NotBe(first);
    }

    [Fact]
    public void ContentTypeOf_knows_the_four_sound_formats_and_nothing_else()
    {
        //Arrange
        string[] paths = { "a.ogg", "b.FLAC", "c.wav", "d.mp3", "e.txt", "f" };

        //Act
        List<string> types = new List<string>();
        foreach (string path in paths) types.Add(AudioLibrary.ContentTypeOf(path));

        //Assert
        types.Should().Equal("audio/ogg", "audio/flac", "audio/wav", "audio/mpeg", null, null);
    }
```

**Watch for.**
- The libraries read their files from beside the assembly (copied there by the
  library's project), so the tests need no host and run in milliseconds.
- GraphicsDemo's ModelLibraryTests goes further and reads the glTF JSON chunk
  of every model to prove its external files are served.

**See also.** "Test the sound-file library with xUnit v3 and SilverAssertions"
for the test project and the name lists; "Give every served file a strong
ETag computed once from its bytes" in BLUEPRINTS-Audio-ServingAudioFiles.md for
the tag these tests pin.

### Assert that code throws, and look inside the exception

**Also seen in.** The test projects of SoundAndPicture (SoundLibraryTests), GameEngineDemo, BrixInvaders, GraphicsDemo (the Lottie, Picture and SvgDocument library tests), WorkSite (MigrationScriptTests, DevCertificateStepTests, ConfigurationTests), GoddessTempleDiscovery (ArtCatalogTests and others) and PlotterDemo (WeatherStationTests).

**When you want this.** A constructor or method must refuse bad input, and the
message must tell the developer what to do.

**The shape.** Put the call in an `Action` (a constructor call is written
`_ = new X(...)` so the lambda is a statement), then
`act.Should().Throw<TException>()`, optionally `.WithMessage("*fragment*")`
(a wildcard pattern). `Throw` returns the exception assertions; `.Which` is the
exception itself for any further check.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioLibraryTests.cs
    [Fact]
    public void A_missing_folder_is_reported_with_what_to_do()
    {
        //Arrange
        string folder = Path.Combine(Path.GetTempPath(), "audiodemo-no-such-folder-" + Guid.NewGuid().ToString("N"));

        //Act
        Action act = () => _ = new AudioLibrary(folder);

        //Assert
        act.Should().Throw<DirectoryNotFoundException>().WithMessage("*AudioDemo.Assets project copies Audio/*");
    }
```

```csharp
// From CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/tests/GraphicsDemo.Assets.Tests/LottieLibraryTests.cs
    [Fact]
    public void GetFile_refuses_a_name_that_is_not_one_of_the_samples_and_says_what_to_use()
    {
        //Arrange
        Action read = () => Library.GetFile("../secret.json");

        //Act
        var thrown = read.Should().Throw<ArgumentException>();

        //Assert
        thrown.Which.Message.Should().Contain("use one of the names LottieLibrary defines");
    }
```

```csharp
// From CodeBrix.WebPlatform/samples/WorkSite/backend/tests/WorkSite.Api.Tests/Hosting/ConfigurationTests.cs
    /// <summary>Starts the application with exactly these settings and returns the failure text.</summary>
    private static async Task<string> StartupFailureAsync(IReadOnlyDictionary<string, string> settings)
    {
        await using var factory = new MisconfiguredApiFactory(settings);
        await factory.InitializeAsync();
        Action start = () => factory.CreateClient();

        var failure = start.Should().Throw<Exception>().Which;
        return failure.ToString();
    }
```

**Watch for.**
- `Throw<T>` also passes for a type derived from T and unwraps an
  AggregateException; `ThrowExactly<T>` does neither (the SilverAssertions
  AGENT-README, EXCEPTION AND DELEGATE ASSERTIONS). The samples use `Throw<T>`
  throughout.
- ConfigurationTests asserts `Throw<Exception>()` and then searches
  `failure.ToString()`, because the startup failure arrives wrapped by the host
  and the sentence it checks may be in an inner exception.
- The lambda form `var act = () => new BrixInvadersFileSource(...)` is
  used too (BrixInvaders); it infers `Func<T>`, which has the same `Throw`.

### Assert many refusals at once by folding them into one flag

**Also seen in.** SoundAndPicture SoundLibraryTests and PlotterDemo FontLibraryTests (the same `any |=` loop); GraphicsDemo ModelLibraryTests (`paths.Where(...)` into a list asserted empty).

**When you want this.** A lookup must answer null for a whole family of bad
names: unknown, wrong set, path traversal, null.

**The shape.** An array of names, a loop that ORs "was anything served?" into
one bool, one `BeFalse()`. GraphicsDemo's variant keeps the names that were
served and asserts the list is empty, which names the culprit on failure.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/tests/AudioDemo.Assets.Tests/AudioLibraryTests.cs
    [Fact]
    public void GetEffect_and_GetTrack_answer_null_for_a_name_that_is_not_a_sound_of_their_set()
    {
        //Arrange
        string[] names = { "no-such-sound.flac", "AUDIO-FILES.txt", "music.ogg", "../tracks/music.ogg", null };

        //Act
        bool any = false;
        foreach (string name in names) any |= Library.GetEffect(name) != null;
        any |= Library.GetTrack("kick.flac") != null;

        //Assert
        any.Should().BeFalse();
    }
```

```csharp
// From CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/tests/GraphicsDemo.Assets.Tests/ModelLibraryTests.cs
    [Fact]
    public void GetFile_refuses_licence_files_unknown_paths_and_paths_not_written_as_embedded()
    {
        //Arrange
        string[] paths =
        {
            "survival-kit/LICENSE-Kenney-survival-kit.txt",
            "survival-kit/no-such.glb",
            "Survival-Kit/tree.glb",
            "survival-kit/../survival-kit/tree.glb",
            "survival-kit\\tree.glb",
            "/survival-kit/tree.glb",
            "tree.glb",
            "",
            null,
        };

        //Act
        List<string> served = paths.Where(path => Library.GetFile(path) != null).ToList();

        //Assert
        served.Should().BeEmpty();
    }
```

**Watch for.** The single-flag form fails without saying which name was
served; prefer the list form (or a `[Theory]` with one name per case, as
BrixInvaders does for its file source) when the set grows.
