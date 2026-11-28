//! One streamed track's path from decoded (or raw) samples to scheduled pieces:
//!
//! ```text
//! pieces (track positions, source rate)
//!   -> TrackFeed (loop cuts and joins, gaps filled; one continuous run)
//!   -> HELD (decoded samples kept ahead - the buffer-ahead amount, seconds of them)
//!   ...... only the schedule-ahead time before they are heard:
//!   -> processing hook (the developer's SampleProcessor, if any)
//!   -> Resampler (continuous, to the output rate)
//!   -> Ledger (exact start times from the sample count; underruns; discard as played)
//!      + Analyzer (the same samples - after the hook, so it describes what is HEARD)
//! ```
//!
//! HELD AHEAD AND PROCESSED AHEAD are two figures. What is held (decoded, at the source rate,
//! before the hook) guards against a slow network: [`LedgerOptions::buffer_ahead`] of it, seconds
//! ahead. What is PROCESSED - run through the hook, resampled, analysed and handed over for
//! scheduling - is only [`LedgerOptions::schedule_ahead`] ahead of what is heard (a fraction of a
//! second by default), so a change of the hook's parameters is heard that soon. The loop logic
//! runs as the samples arrive (its requests for the next pass come early, as before); the hook
//! sees the samples after it, with their track positions.
//!
//! The decoder ([`crate::vorbis::VorbisStreamDecoder`]) and the raw stream
//! ([`crate::raw::RawSampleStream`]) both feed [`StreamPipeline::push`]; the browser layer calls
//! [`StreamPipeline::update`] once per frame with the play time and schedules what it returns.

use std::collections::VecDeque;


use crate::analysis::{Analysis, Analyzer, AnalyzerOptions};
use crate::looping::{FedPiece, FeedEvent, LoopMode, TrackFeed};
use crate::pcm::PcmPiece;
use crate::raw::SampleProcessor;
use crate::resample::{ResampleError, ResampleQuality, Resampler};
use crate::schedule::{Ledger, LedgerEvent, LedgerOptions, ScheduledPiece};

/// A pipeline's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipelineOptions {
    /// The ledger's settings; its sample rate is the output rate (the audio context's).
    pub ledger: LedgerOptions,
    /// The resampler's quality.
    pub quality: ResampleQuality,
    /// How the track loops.
    pub loop_mode: LoopMode,
    /// How long before the loop end the next pass is asked for, in seconds (more than the
    /// buffer-ahead amount plus the time a seek takes).
    pub loop_lead: f64,
    /// The analyzer's settings (its sample rate is set to the output rate); None for no analysis.
    pub analysis: Option<AnalyzerOptions>,
}

impl PipelineOptions {
    /// The defaults for an output rate: the ledger's defaults, balanced quality, no loop, a loop
    /// lead of 8 s, analysis on with its defaults.
    pub fn new(output_rate: u32) -> PipelineOptions {
        PipelineOptions {
            ledger: LedgerOptions::new(output_rate),
            quality: ResampleQuality::Balanced,
            loop_mode: LoopMode::Off,
            loop_lead: 8.0,
            analysis: Some(AnalyzerOptions::new(output_rate)),
        }
    }
}

/// Something the caller acts on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PipelineEvent {
    /// From the loop logic (ask for the next pass; a pass complete; the track ended).
    Feed(FeedEvent),
    /// From the ledger (underrun, recovery, wait, resume, ended).
    Ledger(LedgerEvent),
}

/// The path of one streamed track. See the module documentation.
pub struct StreamPipeline {
    source_rate: u32,
    channels: usize,
    processor: Option<Box<dyn SampleProcessor>>,
    feed: TrackFeed,
    resampler: Resampler,
    ledger: Ledger,
    analyzer: Option<Analyzer>,
    /// Fed samples not yet processed (hook, resampler, ledger, analysis), in order.
    held: VecDeque<FedPiece>,
    /// The feed has ended: once nothing is held, the resampler is flushed and the ledger told.
    feed_ended: bool,
    flushed: bool,
    events: Vec<PipelineEvent>,
}

/// The least piece (seconds) taken from what is held at a time, so that the pieces handed to the
/// browser stay the size the decoder's slices have (about 10 a second).
const LEAST_PROCESSED_PIECE: f64 = 0.1;

impl StreamPipeline {
    /// A pipeline for a track at `source_rate` with `channels` channels, whose playback begins at
    /// track position `start_position` (0, or a seek target), heard at timeline time `start_time`.
    /// `track_end` is the track's length in samples when known.
    pub fn new(options: PipelineOptions, source_rate: u32, channels: usize, start_time: f64, start_position: u64, track_end: Option<u64>) -> Result<StreamPipeline, ResampleError> {
        let output_rate = options.ledger.sample_rate;
        let resampler = Resampler::new(source_rate, output_rate, channels, options.quality)?;
        let analyzer = options.analysis.and_then(|mut a| {
            a.sample_rate = output_rate;
            Analyzer::new(a)
        });
        Ok(StreamPipeline {
            source_rate,
            channels,
            processor: None,
            feed: TrackFeed::new(options.loop_mode, source_rate, options.loop_lead, start_position, track_end),
            resampler,
            ledger: Ledger::new(options.ledger, start_time),
            analyzer,
            held: VecDeque::new(),
            feed_ended: false,
            flushed: false,
            events: Vec::new(),
        })
    }

    /// Sets the processing hook, called on every piece as it is processed - the schedule-ahead
    /// time before it is heard (None removes it).
    pub fn set_processor(&mut self, processor: Option<Box<dyn SampleProcessor>>) {
        self.processor = processor;
    }

    /// Takes the processing hook out (to hand it to the pipeline that replaces this one after a
    /// seek); None when there is none.
    pub fn take_processor(&mut self) -> Option<Box<dyn SampleProcessor>> {
        self.processor.take()
    }

    /// True once the track's last sample has been fed (nothing more will be pushed; what is held
    /// may still wait to be processed).
    pub fn source_ended(&self) -> bool {
        self.feed_ended
    }

    /// The source sample rate.
    pub fn source_rate(&self) -> u32 {
        self.source_rate
    }

    /// The number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The loop logic.
    pub fn feed(&self) -> &TrackFeed {
        &self.feed
    }

    /// The loop logic, to change the loop mode or tell it the track's length.
    pub fn feed_mut(&mut self) -> &mut TrackFeed {
        &mut self.feed
    }

    /// The ledger, to change (to move its times: [`Ledger::shift`]).
    pub fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.ledger
    }

    /// The ledger.
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// Takes a piece from the decoder (or raw stream) started for loop pass `pass` (0 for the
    /// first). Positions are track positions at the source rate. It is HELD (see the module
    /// documentation) until the schedule-ahead time before it is heard.
    pub fn push(&mut self, pass: u32, piece: PcmPiece) {
        let fed = self.feed.push(pass, piece);
        self.take_fed(fed);
    }

    /// The decoder (or raw stream) started for `pass` has ended.
    pub fn source_finished(&mut self, pass: u32) {
        let fed = self.feed.source_finished(pass);
        self.take_fed(fed);
    }

    fn take_fed(&mut self, fed: Vec<FedPiece>) {
        self.held.extend(fed.into_iter().filter(|piece| !piece.samples.is_empty()));
        for event in self.feed.take_events() {
            self.events.push(PipelineEvent::Feed(event));
        }
        if self.feed.ended() {
            self.feed_ended = true;
        }
    }

    /// Seconds of samples held and not yet processed.
    pub fn held_seconds(&self) -> f64 {
        self.held.iter().map(|p| p.samples.frames()).sum::<usize>() as f64 / self.source_rate as f64
    }

    /// Processes what is held until the processed samples reach `ahead` seconds past `play_time`
    /// (or nothing more is held): the hook, the resampler, the ledger and the analyzer, a piece at
    /// a time (a long piece is split, so that no more than needed is processed ahead).
    fn process(&mut self, play_time: f64, ahead: f64) {
        let horizon = play_time + ahead.max(0.0);
        let least = ((LEAST_PROCESSED_PIECE * self.source_rate as f64).ceil() as usize).max(1);
        loop {
            let processed_to = self.ledger.time_of(self.ledger.queued_end());
            if processed_to >= horizon {
                break;
            }
            let Some(mut piece) = self.held.pop_front() else {
                break;
            };
            let wanted = ((horizon - processed_to) * self.source_rate as f64).ceil().max(0.0) as usize;
            let take = wanted.max(least);
            if piece.samples.frames() > take {
                // Split: the rest stays held, at its own positions.
                let rest_channels: Vec<Vec<f32>> = piece.samples.channels.iter_mut().map(|c| c.split_off(take)).collect();
                let rest = FedPiece { samples: PcmPiece::new(piece.samples.position + take as u64, piece.samples.sample_rate, rest_channels), track_position: piece.track_position + take as u64, pass: piece.pass };
                self.held.push_front(rest);
            }
            if let Some(processor) = self.processor.as_mut() {
                let frames = piece.samples.frames();
                processor.process(piece.track_position, piece.samples.sample_rate, &mut piece.samples.channels);
                for channel in &mut piece.samples.channels {
                    channel.resize(frames, 0.0);
                }
            }
            let out = self.resampler.process(&piece.samples.channels);
            self.queue(out);
        }
        if self.held.is_empty() && self.feed_ended && !self.flushed {
            self.flushed = true;
            let rest = self.resampler.finish();
            self.queue(rest);
            self.ledger.end_of_stream();
            if let Some(analyzer) = self.analyzer.as_mut() {
                analyzer.finish();
            }
        }
    }

    fn queue(&mut self, channels: Vec<Vec<f32>>) {
        if channels.first().is_none_or(Vec::is_empty) {
            return;
        }
        if let Some(analyzer) = self.analyzer.as_mut() {
            analyzer.push(self.ledger.queued_end(), &channels);
        }
        self.ledger.push(channels);
    }

    /// The per-frame call with the play time (the timeline time being heard): processes what is
    /// held up to the schedule-ahead time and returns the pieces to schedule now, at their exact
    /// timeline times. Events are collected for [`take_events`](Self::take_events).
    pub fn update(&mut self, play_time: f64) -> Vec<ScheduledPiece> {
        self.update_with(play_time, 0.0, 0.0)
    }

    /// As [`update`](Self::update), processing and handing over at least `least_ahead` seconds
    /// ahead (more than the schedule-ahead time when updates come far apart - a hidden page's
    /// timer), with `upstream` seconds of samples waiting before the pipeline (counted, with what
    /// it holds, by the waiting policy).
    pub fn update_with(&mut self, play_time: f64, least_ahead: f64, upstream: f64) -> Vec<ScheduledPiece> {
        let ahead = self.ledger.options().schedule_ahead.max(least_ahead);
        self.process(play_time, ahead);
        let held = self.held_seconds() + upstream.max(0.0);
        let due = self.ledger.update_with(play_time, ahead, held);
        for event in self.ledger.take_events() {
            self.events.push(PipelineEvent::Ledger(event));
        }
        due
    }

    /// The events since the last call, in order.
    pub fn take_events(&mut self) -> Vec<PipelineEvent> {
        std::mem::take(&mut self.events)
    }

    /// True while more should be decoded (less than the buffer-ahead amount is held and queued).
    pub fn wants_more(&self, play_time: f64) -> bool {
        !self.feed_ended && self.ledger.queued_ahead(play_time) + self.held_seconds() < self.ledger.options().buffer_ahead
    }

    /// Seconds held and processed ahead of `play_time`.
    pub fn ahead(&self, play_time: f64) -> f64 {
        self.ledger.queued_ahead(play_time) + self.held_seconds()
    }

    /// The sound of this track at timeline time `time` (may be slightly ahead of the play
    /// position); None when analysis is off or that time is not held.
    pub fn analysis(&mut self, time: f64, waveform_samples: usize, spectrum_bands: usize) -> Option<Analysis> {
        let position = self.ledger.position_at(time);
        let analysis = self.analyzer.as_mut()?.analyse(position, waveform_samples, spectrum_bands)?;
        Some(analysis.retimed(time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::RawSampleStream;
    use crate::test_files::*;
    use crate::vorbis::VorbisStreamDecoder;

    fn decoded(bytes: &[u8]) -> Vec<PcmPiece> {
        let mut decoder = VorbisStreamDecoder::new();
        decoder.push_bytes(bytes);
        decoder.end_of_bytes();
        let mut pieces = Vec::new();
        while let Some(piece) = decoder.decode(3000).unwrap().piece {
            pieces.push(piece);
        }
        pieces
    }

    fn scheduled_all(pipeline: &mut StreamPipeline) -> Vec<ScheduledPiece> {
        let mut all = Vec::new();
        let start = pipeline.ledger().start_time();
        let mut time = start;
        loop {
            let due = pipeline.update(time);
            all.extend(due);
            if pipeline.ledger().state(time) == crate::schedule::BufferState::Ended {
                break;
            }
            time += 0.1;
        }
        all
    }

    #[test]
    fn a_decoded_track_comes_out_resampled_once_continuous_and_exactly_timed() {
        let pieces = decoded(SINE_MONO_44100);
        let mut options = PipelineOptions::new(48000);
        options.ledger.schedule_ahead = 0.3;
        let mut pipeline = StreamPipeline::new(options, 44100, 1, 2.0, 0, Some(88200)).unwrap();
        // Everything is decoded up front here; a real track arrives slice by slice.
        for piece in &pieces {
            pipeline.push(0, piece.clone());
        }
        pipeline.source_finished(0);
        let scheduled = scheduled_all(&mut pipeline);
        let mut position = 0;
        let mut out = Vec::new();
        for piece in &scheduled {
            assert_eq!(piece.samples.position, position);
            assert_eq!(piece.time, 2.0 + position as f64 / 48000.0);
            position = piece.samples.end_position();
            out.extend_from_slice(&piece.samples.channels[0]);
        }
        let all: Vec<f32> = pieces.iter().flat_map(|p| p.channels[0].clone()).collect();
        let mut in_one_go = Resampler::new(44100, 48000, 1, ResampleQuality::Balanced).unwrap();
        let mut expected = in_one_go.process(&[all]).remove(0);
        expected.extend(in_one_go.finish().remove(0));
        assert_eq!(out, expected);
        assert_eq!(out.len(), 96000);
        let events = pipeline.take_events();
        assert!(events.contains(&PipelineEvent::Feed(FeedEvent::TrackEnded { feed_position: 88200 })));
        assert!(events.contains(&PipelineEvent::Ledger(LedgerEvent::Ended)));
    }

    #[test]
    fn a_loop_section_of_a_decoded_track_joins_without_a_seam() {
        let bytes = TONES_STEREO_48000;
        let (loop_start, loop_end) = (48000u64, 120000u64);
        let mut options = PipelineOptions::new(44100);
        options.loop_mode = LoopMode::Section { start: loop_start, end: loop_end };
        options.loop_lead = 0.5;
        options.analysis = None;
        let mut pipeline = StreamPipeline::new(options, 48000, 2, 0.0, 0, Some(144000)).unwrap();
        let first_pass = decoded(bytes);
        let mut second_started = false;
        let mut headers = None;
        for piece in first_pass {
            pipeline.push(0, piece);
            for event in pipeline.take_events() {
                if let PipelineEvent::Feed(FeedEvent::RequestLoopStart { track_position, pass: 1 }) = event {
                    assert_eq!(track_position, loop_start);
                    second_started = true;
                }
            }
            if second_started && headers.is_none() {
                let mut d = VorbisStreamDecoder::new();
                d.push_bytes(bytes);
                d.decode(0).unwrap();
                headers = d.headers().cloned();
                // The next pass: decoded from the audio start, dropping what is before the loop
                // start (a long track would seek there instead).
                let h = headers.clone().unwrap();
                let mut next = VorbisStreamDecoder::from_audio_start(h.clone(), loop_start);
                next.push_bytes(&bytes[h.audio_start() as usize..]);
                next.end_of_bytes();
                while let Some(p) = next.decode(5000).unwrap().piece {
                    if p.position >= loop_end {
                        break;
                    }
                    pipeline.push(1, p);
                }
            }
        }
        assert!(second_started);
        assert_eq!(pipeline.feed().pass(), 2, "pass 1 was pushed to its end too");
        // The output so far is the resampling of track[0..loop_end] followed by track[loop_start..].
        let reference = reference_decode(bytes);
        let mut joined: Vec<Vec<f32>> = reference.iter().map(|c| c[..loop_end as usize].to_vec()).collect();
        for (j, c) in joined.iter_mut().zip(&reference) {
            j.extend_from_slice(&c[loop_start as usize..loop_end as usize]);
        }
        let mut in_one_go = Resampler::new(48000, 44100, 2, ResampleQuality::Balanced).unwrap();
        let expected = in_one_go.process(&joined);
        let scheduled = scheduled_until(&mut pipeline, expected[0].len());
        assert!(scheduled[0][..] == expected[0][..scheduled[0].len()]);
        assert!(scheduled[1][..] == expected[1][..scheduled[1].len()]);
        assert!(scheduled[0].len() > 44100 * 3, "past the first join");
    }

    fn scheduled_until(pipeline: &mut StreamPipeline, frames: usize) -> Vec<Vec<f32>> {
        let mut out = vec![Vec::new(), Vec::new()];
        let mut time = 0.0;
        while out[0].len() < frames && time < 20.0 {
            for piece in pipeline.update(time) {
                for (o, c) in out.iter_mut().zip(piece.samples.channels) {
                    o.extend(c);
                }
            }
            time += 0.05;
        }
        out
    }

    #[test]
    fn raw_samples_take_the_same_path_through_the_hook() {
        let mut options = PipelineOptions::new(22050);
        options.ledger.schedule_ahead = 10.0;
        let mut pipeline = StreamPipeline::new(options, 22050, 1, 0.0, 0, None).unwrap();
        pipeline.set_processor(Some(Box::new(|_position: u64, _rate: u32, channels: &mut [Vec<f32>]| {
            for v in channels[0].iter_mut() {
                *v = -*v;
            }
        })));
        let mut stream = RawSampleStream::new(22050, 1).unwrap();
        for _ in 0..4 {
            let piece = stream.push(vec![vec![0.25; 5000]]).unwrap();
            pipeline.push(0, piece);
        }
        stream.finish_input();
        pipeline.source_finished(0);
        let due = pipeline.update(0.0);
        let out: Vec<f32> = due.iter().flat_map(|p| p.samples.channels[0].clone()).collect();
        assert_eq!(out.len(), 20000);
        assert!(out.iter().all(|v| *v == -0.25));
    }

    #[test]
    fn analysis_is_read_by_timeline_time_and_ahead_of_the_play_position() {
        let pieces = decoded(CLICKS_MONO_22050);
        let mut pipeline = StreamPipeline::new(PipelineOptions::new(44100), 22050, 1, 100.0, 0, None).unwrap();
        for piece in pieces.iter().take(40) {
            pipeline.push(0, piece.clone());
        }
        // Held, not processed: nothing to analyse yet.
        assert!(pipeline.analysis(101.5, 0, 0).is_none());
        // Processed 2 s ahead of play at 100 s (as for updates far apart).
        let due = pipeline.update_with(100.0, 2.0, 0.0);
        assert!(!due.is_empty());
        // The clicks are every half second from 0; ask at 100 s + 1.5 s (ahead of play at 100 s).
        // At this low quality the encoder smears each click's start by up to one long block, so
        // the onset is looked for within 60 ms before the click.
        let at_click = (0..60).filter_map(|i| pipeline.analysis(101.44 + i as f64 * 0.002, 64, 16)).find(|a| a.beat);
        let analysis = at_click.expect("a beat near a click");
        assert!((analysis.time - 101.5).abs() < 0.07, "{}", analysis.time);
        assert_eq!(analysis.waveform.len(), 64);
        assert_eq!(analysis.spectrum.len(), 16);
        assert!(pipeline.analysis(101.75, 0, 0).is_some_and(|a| !a.beat));
        assert!(pipeline.analysis(200.0, 0, 0).is_none());
    }
}
