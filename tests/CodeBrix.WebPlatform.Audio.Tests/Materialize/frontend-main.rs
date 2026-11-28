//! The test frontend of the real-materialize tests: it names the first-party crate codebrix-audio
//! and uses its public API - the browser-free parts (choosing the decoder from a file's first
//! bytes, the mixing state, a fade) and the browser layer, by task (start on the first click,
//! load and play an effect, stream a track with seeking over the platform client's ranged reads,
//! a loop section, groups and fades, positional sound, effects, analysis for a visualizer, raw
//! samples pushed and pulled, stop-all and the list of what plays, the calibration offset and
//! the output delay) - and reads the platform's shared timeline registry through
//! `codebrix_webplatform::timeline`, the module the engine registers its providers with. So
//! `cargo check --offline --target wasm32-unknown-unknown` proves that a frontend builds with the
//! crate, against the platform's real client types, from the materialized vendor folder alone. It
//! is compiled, never run.

use std::rc::Rc;

use codebrix_audio::browser::{spawn_local, AudioEngine, EngineOptions, MixOverview, OggStream, OutputDelay, PlayOptions, PlayingId, PlayingKind, PlayingSound, PlayingState, SoundOptions, StreamFile, StreamId, StreamOptions, StreamRequest};
use codebrix_audio::declick::{cut_piece, OutputGate, PieceCut};
use codebrix_audio::effects::{effects_tail, Distortion, Echo, Effect, EffectParam, Filter, FilterType, ImpulseResponse, ParamChange, Reverb};
use codebrix_audio::format::{sniff, ContainerFormat, Sniffed};
use codebrix_audio::mixing::{cross_fade, remaining_fade, CopyLimit, Fade, MixState, WhenFull};
use codebrix_audio::playback::{survives_seek, SoundLoop};
use codebrix_audio::raw::{SampleBlock, SampleSource};
use codebrix_audio::seek::ByteRange as AudioRange;
use codebrix_audio::spatial::{Listener, SpatialOptions};
use codebrix_audio::timeline::{ClockReading, Timeline};
use codebrix_audio::track::{OggTrack, TrackLoop, TrackOptions, TrackStart};
use codebrix_audio::AudioError;
use codebrix_webplatform::api::{ApiError, ByteRange, ByteStream, FilePart};
use codebrix_webplatform::timeline::{audio_provider, clock_provider, AnalysisRequest, TimelineState};

/// Start on the first click: the engine is made at start-up and starts the audio at the first
/// click, tap or key by itself; an application with its own "play" button may also call `start`
/// from that button's handler.
fn start_on_first_click() -> Result<AudioEngine, AudioError> {
    let engine = AudioEngine::new(EngineOptions::default())?;
    let on_play_button = engine.clone();
    on_play_button.start();
    Ok(engine)
}

/// Load and play an effect (FLAC recommended), at an exact time, with a copy limit.
async fn load_and_play_an_effect(engine: AudioEngine, flac_bytes: Vec<u8>) -> Result<(), AudioError> {
    let options = SoundOptions { copy_limit: Some(CopyLimit { max_copies: 4, when_full: WhenFull::StopOldest }), ..SoundOptions::in_group("effects") };
    let info = engine.load_sound("hit", &flac_bytes, options).await?;
    let at = engine.now() + 0.1;
    let first = engine.play("hit", at)?;
    engine.play_with("hit", at + info.duration, PlayOptions { volume: Some(0.5), pan: Some(-0.5), ..PlayOptions::default() })?;
    engine.stop_with_fade(first, at + 0.05, 0.02);
    Ok(())
}

/// Stand-ins for the client functions the platform generates for a `[WireFile(CanSeek = true)]`
/// action `music` (`music_range` and `music_stream_from`); here they answer from bytes in memory.
async fn music_range(file: &[u8], range: ByteRange) -> Result<FilePart, ApiError> {
    let total = file.len() as u64;
    let (start, end) = match range {
        ByteRange::From { start } => (start, total),
        ByteRange::Span { start, length } => (start, (start + length).min(total)),
        ByteRange::Last { length } => (total.saturating_sub(length), total),
    };
    Ok(FilePart { bytes: file[start as usize..end as usize].to_vec(), start, total_size: total, ..Default::default() })
}

async fn music_stream_from(file: &[u8], offset: u64) -> Result<ByteStream, ApiError> {
    let pieces: Vec<Result<Vec<u8>, ApiError>> = file[offset as usize..].chunks(16 * 1024).map(|c| Ok(c.to_vec())).collect();
    Ok(ByteStream::from_pieces(pieces, offset, Some(file.len() as u64)))
}

fn client_range(range: AudioRange) -> ByteRange {
    match range {
        AudioRange::From { start } => ByteRange::From { start },
        AudioRange::Span { start, length } => ByteRange::Span { start, length },
        AudioRange::Last { length } => ByteRange::Last { length },
    }
}

/// Stream a track with seeking: the request loop. Every download runs in its own task (a loop
/// pass's download is asked for while the one before is still running).
async fn serve_stream(stream: OggStream, file: Rc<Vec<u8>>) {
    while let Some(requests) = stream.next_requests().await {
        for request in requests {
            match request {
                StreamRequest::FetchRange { id, range } => match music_range(&file, client_range(range)).await {
                    Ok(part) => stream.provide_range(id, part.start, &part.bytes, part.total_size, part.etag.as_deref()),
                    Err(error) => stream.range_failed(id, &error.message()),
                },
                StreamRequest::StreamFrom { id, offset } => {
                    let (stream, file) = (stream.clone(), file.clone());
                    spawn_local(async move {
                        match music_stream_from(&file, offset).await {
                            Ok(mut body) if stream.stream_answered(id, body.etag()) => {
                                if let Err(error) = stream.pump(id, async || body.next().await).await {
                                    let _ = error.message();
                                }
                            }
                            Ok(_) => {}
                            Err(_) => stream.end_of_bytes(id),
                        }
                    });
                }
                StreamRequest::Cancel { .. } => {}
            }
        }
    }
}

async fn stream_a_track_with_seeking(engine: AudioEngine, file: Vec<u8>) -> Result<(), AudioError> {
    let stream = engine.open_stream("music", StreamFile::Seekable { size: Some(file.len() as u64) }, StreamOptions::in_group("music"))?;
    let file = Rc::new(file);
    stream.seek(143.0);
    let duration = stream.duration();
    let position = stream.position();
    let _ = (duration, position, stream.state(), stream.take_events());
    // What the stream holds: decoded ahead, buffers handed to the browser, requests so far.
    let _ = (stream.queued_ahead(), stream.processed_ahead(), stream.scheduled_buffers(), stream.requests_made());
    serve_stream(stream, file).await;
    Ok(())
}

/// A loop section: an intro that plays once, then 12 s .. 44 s repeating, gapless.
fn loop_section(engine: &AudioEngine) -> Result<OggStream, AudioError> {
    let mut options = StreamOptions::in_group("music");
    options.track.looping = TrackLoop::Section { start: 12.0, end: 44.0 };
    let stream = engine.open_stream("theme", StreamFile::Seekable { size: None }, options)?;
    stream.set_looping(TrackLoop::WholeTrack);
    Ok(stream)
}

/// Music placed on the timeline (track time = timeline time), opened at start-up, before the first
/// click: it keeps its place when audio starts and through every timeline seek; the engine's
/// timeline state is the platform's type, so it compares with the clock provider's directly.
fn music_on_the_timeline(engine: &AudioEngine) -> Result<bool, AudioError> {
    let music = engine.open_stream("music", StreamFile::Seekable { size: None }, StreamOptions { start: TrackStart::At(0.0), ..StreamOptions::in_group("music") })?;
    engine.seek(126.0);
    engine.seek(20.0);
    let same_state = clock_provider().is_some_and(|c| c.state() == engine.timeline_state()) && engine.timeline_state() != TimelineState::Stopped;
    // The same placement, browser-free: where a track is for a timeline time.
    let track = OggTrack::new(TrackOptions::default(), 48_000, None, TrackStart::At(0.0), 0.0);
    let placed = track.timeline_placement().is_some() && track.position_at(20.0) == Some(20.0);
    // The output delay is taken over a little at a time, and only while the timeline runs.
    let mut timeline = Timeline::new();
    timeline.start_on_frames(ClockReading::frame(0.0));
    timeline.aim_output_delay(0.04);
    let waits = timeline.step_output_delay(0.0005) && timeline.output_delay_target().is_some();
    let _ = (music.position(), music.state());
    Ok(same_state && placed && waits)
}

/// Groups and fades: music and effects groups, a mute, and a cross-fade between two streams.
fn groups_and_fades(engine: &AudioEngine, old: &OggStream, new: &OggStream) -> Result<(), AudioError> {
    let at = engine.now() + 0.05;
    engine.set_group_volume("music", ParamChange::Ramp { to: 0.6, duration: 2.0 }, at)?;
    engine.set_group_muted("effects", true, at + 5.0)?;
    engine.set_master_volume(ParamChange::Set(0.9), at)?;
    let (out, into) = cross_fade(at, 3.0, 1.0, 1.0);
    old.fade(out)?;
    new.fade(into)?;
    engine.fade_group("music", Fade::linear(at + 10.0, 1.0, 0.6, 0.0))
}

/// Positional sound: the listener where the camera is, a mono effect at a point in the scene.
fn positional(engine: &AudioEngine) -> Result<(), AudioError> {
    engine.set_listener(Listener::looking_at([0.0, 1.7, 5.0], [0.0, 1.0, 0.0], [0.0, 1.0, 0.0]))?;
    engine.set_sound_options("step", SoundOptions { spatial: Some(SpatialOptions::default()), ..SoundOptions::in_group("effects") })?;
    let id = engine.play_with("step", engine.now(), PlayOptions { position: Some([2.0, 0.0, -3.0]), ..PlayOptions::default() })?;
    // Moved every frame: it glides there (EngineOptions::glide).
    engine.set_sound_position(id, [1.5, 0.0, -2.5])
}

/// Effects: a chain on a group, a reverb from a loaded sound, a parameter change at an exact time.
fn effects(engine: &AudioEngine) -> Result<(), AudioError> {
    let chain = vec![Effect::Filter(Filter::new(FilterType::LowPass, 800.0)), Effect::Echo(Echo::default()), Effect::Reverb(Reverb::new(ImpulseResponse::Sound("hall".to_string())))];
    engine.set_group_effects("effects", &chain)?;
    let at = engine.now() + 1.0;
    engine.set_group_effect_param("effects", 0, EffectParam::Frequency, ParamChange::Ramp { to: 5000.0, duration: 2.0 }, at)?;
    // A sweep driven by the picture: glided to a new value every frame.
    engine.glide_group_effect_param("effects", 0, EffectParam::Frequency, 1200.0)?;
    engine.set_group_effects("drive", &[Effect::Distortion(Distortion::default())])?;
    engine.glide_group_effect_param("drive", 0, EffectParam::Amount, 0.7)
}

/// Visualizer analysis: by timeline time, a little ahead; directly or through the platform's
/// sound provider (what a graphics layer uses).
fn visualizer(engine: &AudioEngine) -> f32 {
    let at = engine.now() + 0.02;
    let everything = engine.analysis(at, None, 256, 32).map_or(0.0, |a| a.loudness);
    let music = engine.analysis(at, Some("music"), 0, 16).is_some_and(|a| a.beat);
    // Exact beat times: a countdown to the next beat, how long ago the last one was.
    let countdown = engine.analysis(at, None, 0, 0).and_then(|a| a.next_beat_at.map(|next| next - a.time));
    let since = engine.analysis(at, None, 0, 0).and_then(|a| a.last_beat_at.map(|last| a.time - last));
    if countdown.is_some_and(|c| c < 0.0) || since.is_some_and(|s| s < 0.0) {
        return 0.0;
    }
    let through_platform = audio_provider().and_then(|p| p.analysis(at, &AnalysisRequest { source: None, waveform_samples: 64, spectrum_bands: 8 })).map_or(0.0, |a| a.loudness);
    if music {
        everything.max(through_platform)
    } else {
        everything
    }
}

/// The timeline's moves (a follower that sees the count change knows the timeline jumped), and the
/// application's own browser nodes in step with the engine: a meter fed from the engine's output,
/// a sound of its own started where the engine would start one for a timeline time.
fn own_nodes(engine: &AudioEngine) -> Result<(), AudioError> {
    let moves = engine.seek_count() + clock_provider().map_or(0, |c| c.seek_count());
    let context = engine.audio_context();
    let meter = context.create_gain().map_err(|_| AudioError::NoAudio("no gain node".to_string()))?;
    engine.connect_output(&meter)?;
    let starts_at = engine.context_time_for(engine.now() + 0.5);
    engine.disconnect_output(&meter);
    let kept = survives_seek(2.0, false, 1.0) && remaining_fade(&Fade::linear(0.0, 1.0, 1.0, 0.0), 0.5).is_some();
    let tail = effects_tail(&[Effect::Echo(Echo::default())], &|_| None);
    if moves == 0 && starts_at.is_none() && !kept && tail < 0.0 {
        unreachable!("the engine counts its making as a move");
    }
    Ok(())
}

/// Raw samples: a finished block as a sound, and a stream the application keeps filling.
fn raw_samples(engine: &AudioEngine) -> Result<(), AudioError> {
    let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2).collect();
    let block = SampleBlock::new(48_000, vec![tone])?;
    engine.add_samples("tone", block, SoundOptions { looping: SoundLoop::Whole, ..SoundOptions::default() })?;
    let synth = engine.open_raw_stream("synth", 48_000, 2, StreamOptions::default())?;
    synth.set_processor(Some(Box::new(|_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
        for v in channels[1].iter_mut() {
            *v *= 0.5;
        }
    })));
    if synth.wants_seconds() > 0.1 {
        synth.push_interleaved(&[0.0; 9_600])?;
    }
    let _ = (synth.wants_until(), synth.pushed_until(), synth.queued_ahead());
    synth.finish_input();
    // Pulled: the engine asks for the next samples shortly before they are heard.
    let pulled = engine.open_raw_stream("generator", 48_000, 1, StreamOptions::default())?;
    let mut phase = 0.0f32;
    let source = move |_position: u64, rate: u32, channels: &mut [Vec<f32>]| {
        for v in channels[0].iter_mut() {
            *v = phase.sin() * 0.1;
            phase += 220.0 * std::f32::consts::TAU / rate as f32;
        }
        channels[0].len()
    };
    let source: Box<dyn SampleSource> = Box::new(source);
    pulled.set_source(Some(source));
    pulled.stop(engine.now() + 2.0);
    Ok(())
}

/// Stop-all and the list of what plays (also what the application lost the handle of), the mix
/// as it stands, the calibration offset and the output delay; the de-click decisions as data.
fn control(engine: &AudioEngine) -> bool {
    let list: Vec<PlayingSound> = engine.playing();
    for entry in &list {
        let lost_stream = matches!(entry.id, PlayingId::Stream(StreamId(_))) && entry.kind != PlayingKind::Sound && entry.holds_timeline;
        if lost_stream || entry.state == PlayingState::Sounding && entry.heard_gain == 0.0 {
            engine.stop_playing(entry.id, engine.now());
        }
    }
    let mix: MixOverview = engine.mix_overview();
    let silent_group = mix.groups.iter().any(|(_, g)| g.muted || g.volume == 0.0) || mix.master_muted;
    let stopped = engine.stop_all();
    // A picture LATE against the sound by 80 ms: tell pictures a time 80 ms later.
    engine.set_application_offset(0.080);
    let _ = (engine.application_offset(), engine.application_offset_in_use(), engine.output_delay(), engine.reported_output_delay());
    engine.set_output_delay(OutputDelay::Fixed(0.03));
    let gate = OutputGate::new(0.005, 0.02);
    let faded = cut_piece(0.0, 1.0, 0.5, 0.005) == PieceCut::StopAt(0.505);
    silent_group || stopped > 0 || faded || gate.state() != codebrix_audio::declick::GateState::Open
}

fn main() {
    let first_bytes = b"OggS\0\x02";
    let ogg = matches!(sniff(first_bytes), Sniffed::Format(ContainerFormat::Ogg));
    let mut mix = MixState::new();
    mix.set_group_volume("effects", 0.5);
    let gain = mix.gain(Some("effects"), 1.0);
    let fade = Fade::linear(0.0, 1.0, 0.0, gain);
    let registered = clock_provider().is_some() || audio_provider().is_some();
    if ogg && registered && fade.value_at(0.5) > 2.0 {
        unreachable!("a fade towards a gain of at most one never passes two");
    }
    // Compiled, never run: the browser layer by task.
    let Ok(engine) = start_on_first_click() else {
        return;
    };
    let _frames = engine.run_frame_loop();
    drop(load_and_play_an_effect(engine.clone(), Vec::new()));
    drop(stream_a_track_with_seeking(engine.clone(), Vec::new()));
    if let (Ok(old), Ok(new)) = (loop_section(&engine), loop_section(&engine)) {
        let _ = groups_and_fades(&engine, &old, &new);
    }
    let _ = music_on_the_timeline(&engine);
    let _ = positional(&engine);
    let _ = effects(&engine);
    let _ = visualizer(&engine);
    let _ = raw_samples(&engine);
    let _ = own_nodes(&engine);
    let _ = control(&engine);
    engine.update(0.0);
}
