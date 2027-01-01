//! THE BROWSER LAYER OUTSIDE A BROWSER, where every call of web-sys panics: what an application's
//! code reaches while a page is first drawn - on the machine that draws pages ahead of time, or in a
//! unit test - neither panics nor plays, and the engine reports what a browser's engine reports
//! before the visitor's first click.

use std::cell::Cell;
use std::future::Future;
use std::pin::{pin, Pin};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

use codebrix_webplatform_types::attach;
use codebrix_webplatform_types::timeline::{audio_provider, clock_provider, AnalysisRequest};

use super::*;
use crate::effects::{Compressor, Distortion, Echo, Effect, EffectParam, Filter, FilterType, ImpulseResponse, ParamChange, Reverb};
use crate::mixing::Fade;
use crate::raw::SampleBlock;
use crate::spatial::{Listener, SpatialOptions};
use crate::test_files::TONES_STEREO_48000;
use crate::timeline::TimelineState;
use crate::track::{TrackStart, TrackState};
use crate::AudioError;

fn engine() -> AudioEngine {
    AudioEngine::new(EngineOptions::default()).expect("an engine is always made outside a browser")
}

fn with_a_tone(engine: &AudioEngine) -> SoundInfo {
    let block = SampleBlock::new(24_000, vec![vec![0.1; 12_000], vec![0.2; 12_000]]).unwrap();
    engine.add_samples("tone", block, SoundOptions::in_group("effects")).unwrap()
}

/// Counts how often a future asked to be polled again.
#[derive(Default)]
struct Woken(AtomicUsize);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn poll<F: Future>(future: Pin<&mut F>, woken: &Arc<Woken>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(&Waker::from(woken.clone())))
}

#[test]
fn an_engine_reports_what_a_browsers_does_before_the_first_click() {
    let engine = engine();
    assert_eq!(engine.status(), AudioStatus::NotStarted);
    assert!(!engine.audio_started());
    assert_eq!(engine.timeline_state(), TimelineState::NotStarted);
    assert_eq!((engine.now(), engine.rate(), engine.seek_count()), (0.0, 1.0, 1));
    assert_eq!((engine.output_delay(), engine.reported_output_delay()), (0.0, 0.0));
    assert_eq!(engine.take_events(), []);
    assert_eq!(engine.playing(), []);
    assert_eq!(engine.context_time_for(1.0), None);
}

#[test]
fn every_setting_of_an_engine_is_taken() {
    for latency in [LatencyHint::Interactive, LatencyHint::Balanced, LatencyHint::Playback] {
        let options = EngineOptions { latency, sample_rate: Some(44_100.0), when_hidden: WhenHidden::KeepPlaying, output_delay: OutputDelay::Fixed(0.05), application_offset: 0.02, ..EngineOptions::default() };
        let engine = AudioEngine::new(options).unwrap();
        assert_eq!(engine.sample_rate(), 44_100.0);
        assert_eq!((engine.output_delay(), engine.application_offset()), (0.05, 0.02));
    }
    assert_eq!(engine().sample_rate(), 48_000.0);
}

#[test]
fn starting_it_starts_nothing() {
    let engine = engine();
    engine.start();
    engine.start_on_first_user_action();
    engine.tick(16.0);
    engine.update(32.0);
    assert_eq!(engine.status(), AudioStatus::NotStarted);
    assert!(!engine.audio_started());
    assert_eq!(engine.take_events(), []);
}

#[test]
fn its_own_frame_loop_has_no_frames() {
    let engine = engine();
    let frames = engine.run_frame_loop();
    drop(frames);
    let kept = engine.run_frame_loop();
    drop(engine);
    drop(kept);
}

#[test]
fn it_is_the_platforms_clock_and_sound_provider_until_it_is_dropped() {
    let engine = engine();
    with_a_tone(&engine);
    let (clock, audio) = (clock_provider().unwrap(), audio_provider().unwrap());
    assert_eq!((clock.now(), clock.rate(), clock.seek_count(), clock.state()), (0.0, 1.0, 1, TimelineState::NotStarted));
    let _ = clock.time_at_frame(16.0);
    clock.pause();
    clock.resume();
    clock.set_rate(2.0);
    clock.seek(3.0);
    assert_eq!((engine.now(), engine.rate()), (3.0, 2.0));
    let id = audio.play("tone", 4.0).unwrap();
    assert_eq!(audio.play("nothing of that name", 4.0), None);
    audio.stop(id, 5.0);
    assert!(!engine.is_playing(id));
    let silence = audio.analysis(3.0, &AnalysisRequest { source: None, waveform_samples: 8, spectrum_bands: 4 }).unwrap();
    assert_eq!(silence.waveform, [0.0; 8]);
    drop(engine);
    assert!(clock_provider().is_none() && audio_provider().is_none());
}

#[test]
fn an_engine_that_is_not_to_be_the_provider_is_none() {
    let _engine = AudioEngine::new(EngineOptions { register_providers: false, ..EngineOptions::default() }).unwrap();
    assert!(clock_provider().is_none() && audio_provider().is_none());
}

#[test]
fn the_timeline_is_moved_and_held_as_in_a_browser() {
    let engine = engine();
    engine.seek(12.5);
    assert_eq!((engine.now(), engine.seek_count()), (12.5, 2));
    engine.pause();
    assert_eq!(engine.timeline_state(), TimelineState::Stopped);
    assert_eq!(engine.status(), AudioStatus::NotStarted, "as in a browser: there is no sound to pause yet");
    engine.resume();
    assert_eq!(engine.timeline_state(), TimelineState::NotStarted);
    engine.set_rate(0.5);
    engine.set_rate(0.0);
    assert_eq!(engine.rate(), 0.0);
    engine.set_rate(1.5);
    assert_eq!(engine.rate(), 1.5);
    engine.set_output_delay(OutputDelay::Fixed(0.03));
    engine.set_output_delay(OutputDelay::Reported);
    assert_eq!(engine.output_delay(), 0.0);
    engine.set_application_offset(0.08);
    assert_eq!(engine.application_offset(), 0.08);
}

#[test]
fn the_mix_is_kept_and_can_be_read() {
    let engine = engine();
    engine.set_master_volume(ParamChange::Set(0.8), 0.0).unwrap();
    engine.set_master_volume(ParamChange::Ramp { to: 0.5, duration: 1.0 }, 0.0).unwrap();
    engine.set_master_muted(true, 0.0).unwrap();
    engine.set_group_volume("music", ParamChange::Set(0.4), 0.0).unwrap();
    engine.set_group_volume("music", ParamChange::Ramp { to: 0.3, duration: 2.0 }, 0.0).unwrap();
    engine.set_group_muted("effects", true, 0.0).unwrap();
    engine.fade_group("voice", Fade::linear(0.0, 1.0, 1.0, 0.25)).unwrap();
    let mix = engine.mix_overview();
    assert_eq!((mix.master_volume, mix.master_muted), (0.5, true));
    let groups: Vec<(&str, f32, bool)> = mix.groups.iter().map(|(name, g)| (name.as_str(), g.volume, g.muted)).collect();
    assert_eq!(groups, [("effects", 1.0, true), ("music", 0.3, false), ("voice", 0.25, false)]);
    assert_eq!(engine.group("music").volume, 0.3);
}

#[test]
fn effects_and_the_listener_are_taken_and_change_nothing() {
    let engine = engine();
    let tone = SampleBlock::new(48_000, vec![vec![0.5; 480]]).unwrap();
    engine.add_samples("hall", tone, SoundOptions::default()).unwrap();
    let reverb = |name: &str| Effect::Reverb(Reverb::new(ImpulseResponse::Sound(name.to_string())));
    let chain = [Effect::Filter(Filter::new(FilterType::LowPass, 800.0)), Effect::Echo(Echo::default()), Effect::Compressor(Compressor::default()), Effect::Distortion(Distortion::default()), reverb("hall")];
    engine.set_group_effects("music", &chain).unwrap();
    engine.set_group_effect_param("music", 0, EffectParam::Frequency, ParamChange::Set(500.0), 0.0).unwrap();
    engine.glide_group_effect_param("music", 3, EffectParam::Amount, 0.5).unwrap();
    engine.set_group_effects("music", &[]).unwrap();
    engine.set_master_effects(&chain).unwrap();
    engine.set_master_effect_param(1, EffectParam::Wet, ParamChange::Ramp { to: 0.2, duration: 1.0 }, 0.0).unwrap();
    engine.glide_master_effect_param(0, EffectParam::Frequency, 900.0).unwrap();
    engine.set_master_effects(&[]).unwrap();
    assert_eq!(engine.set_master_effects(&[reverb("not loaded")]), Err(AudioError::UnknownSound("not loaded".to_string())), "as in a browser");
    engine.set_listener(Listener::looking_at([0.0, 1.7, 5.0], [0.0, 1.0, 0.0], [0.0, 1.0, 0.0])).unwrap();
    engine.tick(16.0);
}

#[test]
fn a_sound_of_the_applications_own_samples_is_registered() {
    let engine = engine();
    let info = with_a_tone(&engine);
    assert_eq!(info, SoundInfo { sample_rate: 24_000.0, channels: 2, frames: 12_000, duration: 0.5, memory_bytes: 96_000, source: SoundSource::Samples });
    assert_eq!((engine.sound_info("tone"), engine.sound_names(), engine.sound_memory()), (Some(info), vec!["tone".to_string()], 96_000));
    engine.set_sound_options("tone", SoundOptions::default()).unwrap();
    with_a_tone(&engine);
    assert_eq!(engine.sound_memory(), 96_000, "one sound of a name");
    assert!(engine.release_sound("tone"));
    assert_eq!(engine.sound_info("tone"), None);
}

#[test]
fn a_play_is_asked_for_and_never_begins() {
    let engine = engine();
    with_a_tone(&engine);
    let id = engine.play_with("tone", 0.0, PlayOptions { offset: Some(0.25), fade_in: Some(0.1), position: Some([1.0, 0.0, 0.0]), spatial: Some(SpatialOptions { quality: crate::spatial::PanningQuality::HeadModelled, ..SpatialOptions::default() }), ..PlayOptions::default() }).unwrap();
    engine.tick(16.0);
    engine.tick(5_000.0);
    assert!(engine.is_playing(id));
    assert_eq!((engine.sound_position(id), engine.sound_timing(id)), (Some(0.25), None));
    let list: Vec<(PlayingId, PlayingState)> = engine.playing().iter().map(|p| (p.id, p.state)).collect();
    assert_eq!(list, [(PlayingId::Sound(id), PlayingState::Asked)]);
    assert!(!engine.pause_sound(id, 0.0) && !engine.resume_sound(id, 0.0) && !engine.is_sound_paused(id));
    assert!(engine.set_sound_volume(id, ParamChange::Set(0.5), 0.0).is_err(), "as in a browser: a play not begun has no volume of its own");
    assert_eq!(engine.sound_speed(id), Some(1.0));
    engine.set_sound_speed(id, ParamChange::Ramp { to: 1.5, duration: 0.1 }, 0.0).unwrap();
    assert_eq!(engine.sound_speed(id), Some(1.5), "a play not begun takes it at once");
    assert!(engine.set_sound_speed(id, ParamChange::Set(f32::NAN), 0.0).is_err());
    engine.stop(id, 0.0);
    assert!(!engine.is_playing(id));
    assert!(engine.set_sound_speed(id, ParamChange::Set(1.0), 0.0).is_err() && engine.sound_speed(id).is_none());
    let other = engine.play("tone", 1.0).unwrap();
    engine.stop_with_fade(other, 1.0, 0.5);
    let last = engine.play("tone", 1.0).unwrap();
    assert!(engine.stop_playing(PlayingId::Sound(last), 0.0));
    assert_eq!(engine.play("hit", 0.0), Err(AudioError::UnknownSound("hit".to_string())));
}

#[test]
fn the_wait_for_a_loaded_sound_never_ends() {
    let engine = engine();
    let woken = Arc::new(Woken::default());
    let flac = b"fLaC\0\0\0\x22 and so on";
    let mut ogg = pin!(engine.load_sound("music", TONES_STEREO_48000, SoundOptions::default()));
    let mut other = pin!(engine.load_sound("hit", flac, SoundOptions::default()));
    for _ in 0..3 {
        assert!(poll(ogg.as_mut(), &woken).is_pending());
        assert!(poll(other.as_mut(), &woken).is_pending());
    }
    assert_eq!(woken.0.load(Ordering::SeqCst), 0, "nothing keeps the program busy");
    assert_eq!(engine.sound_names(), Vec::<String>::new());
    assert_eq!(poll(pin!(engine.load_sound("empty", &[], SoundOptions::default())), &woken), Poll::Ready(Err(AudioError::Empty)), "known without a browser");
}

#[test]
fn in_a_browser_a_sound_is_decoded_once_the_application_is_attached() {
    let woken = Arc::new(Woken::default());
    assert_eq!(poll(pin!(sounds::may_decode(true)), &woken), Poll::Ready(()), "nothing is being attached: no wait");
    attach::begin();
    let mut decoding = pin!(sounds::may_decode(true));
    let mut elsewhere = pin!(sounds::may_decode(false));
    assert!(poll(decoding.as_mut(), &woken).is_pending());
    assert!(poll(elsewhere.as_mut(), &woken).is_pending());
    attach::end();
    assert!(woken.0.load(Ordering::SeqCst) > 0, "the attach wakes who waits");
    assert_eq!(poll(decoding.as_mut(), &woken), Poll::Ready(()));
    assert!(poll(elsewhere.as_mut(), &woken).is_pending(), "outside a browser the wait never ends");
}

#[test]
fn a_stream_opens_and_asks_for_nothing() {
    let engine = engine();
    let options = StreamOptions { effects: vec![Effect::Echo(Echo::default())], ..StreamOptions::in_group("music") };
    let stream = engine.open_stream("theme", StreamFile::Seekable { size: Some(1_000_000) }, options).unwrap();
    let woken = Arc::new(Woken::default());
    let mut requests = pin!(stream.next_requests());
    assert!(poll(requests.as_mut(), &woken).is_pending());
    assert_eq!((stream.name(), stream.state()), ("theme".to_string(), TrackState::Loading));
    assert_eq!((stream.duration(), stream.position(), stream.take_requests()), (None, None, Vec::new()));
    stream.set_volume(ParamChange::Set(0.5), 0.0).unwrap();
    stream.set_volume(ParamChange::Ramp { to: 0.7, duration: 1.0 }, 0.0).unwrap();
    stream.fade(Fade::linear(0.0, 1.0, 0.7, 0.2)).unwrap();
    stream.set_pan(ParamChange::Set(-0.5), 0.0).unwrap();
    stream.set_effect_param(0, EffectParam::Wet, ParamChange::Set(0.1), 0.0).unwrap();
    stream.glide_effect_param(0, EffectParam::Dry, 0.9).unwrap();
    assert!(stream.fade_in_at_start(2.0));
    assert!(!stream.pause(0.0) && !stream.resume(0.0) && !stream.is_paused());
    stream.seek(30.0);
    engine.seek(10.0);
    engine.tick(16.0);
    assert!(poll(requests.as_mut(), &woken).is_pending());
    assert_eq!(woken.0.load(Ordering::SeqCst), 0, "the request loop is not woken for what it is not given");
    stream.stop(engine.now());
    assert_eq!(woken.0.load(Ordering::SeqCst), 1);
    assert_eq!(poll(requests.as_mut(), &woken), Poll::Ready(None), "a stopped stream ends its loop, as in a browser");
    stream.close();
    assert_eq!(engine.playing(), []);
}

#[test]
fn a_placed_and_positioned_stream_opens_too() {
    let engine = engine();
    let options = StreamOptions { start: TrackStart::At(2.0), position: Some(([0.0, 1.0, -2.0], SpatialOptions::default())), ..StreamOptions::default() };
    let stream = engine.open_stream("bell", StreamFile::StartToEnd, options).unwrap();
    stream.set_position([1.0, 1.0, -2.0]).unwrap();
    assert!(stream.set_pan(ParamChange::Set(0.5), 0.0).is_err(), "as in a browser: it is positioned");
    assert_eq!(engine.playing().len(), 1);
    assert_eq!(engine.stop_all(), 1);
    assert_eq!(engine.playing(), []);
}

#[test]
fn a_stream_of_own_samples_takes_them_and_plays_nothing() {
    let engine = engine();
    let synth = engine.open_raw_stream("synth", 48_000, 2, StreamOptions::default()).unwrap();
    synth.push_interleaved(&[0.25; 960]).unwrap();
    engine.tick(16.0);
    assert_eq!(synth.scheduled_buffers(), (0, 0));
    let _ = (synth.wants_seconds(), synth.wants_until(), synth.pushed_until(), synth.queued_ahead(), synth.state());
    synth.set_volume(ParamChange::Set(0.5), 0.0).unwrap();
    synth.finish_input();
    synth.close();
}

#[test]
fn what_stands_for_the_audio_context_can_be_held() {
    let engine = engine();
    let context = engine.audio_context();
    let held = context.clone();
    drop(context);
    drop(engine);
    drop(held);
}

#[test]
fn a_spawned_task_is_dropped_and_never_polled() {
    struct Dropped(Rc<Cell<bool>>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    let (ran, dropped) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let (runs, held) = (ran.clone(), Dropped(dropped.clone()));
    spawn_local(async move {
        let _held = held;
        runs.set(true);
    });
    assert_eq!((ran.get(), dropped.get()), (false, true));
}
