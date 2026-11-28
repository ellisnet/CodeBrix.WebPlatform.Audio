//! One audio buffer started at an exact timeline time: an `AudioBufferSourceNode`, kept with what
//! it was started from, so that it can be placed again when the timeline's mapping to the audio
//! clock changes (a rate change, a resume) before it has begun, and follow the rate once it has.

use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioNode, AudioScheduledSourceNode};

use super::graph::connect;
use super::js::browser_error;
use crate::error::AudioError;
use crate::playback::SoundLoop;
use crate::timeline::Timeline;

/// A buffer source started at a timeline time.
pub(crate) struct Source {
    node: AudioBufferSourceNode,
    buffer: AudioBuffer,
    output: AudioNode,
    /// The timeline time at which `offset` (seconds into the buffer) is heard.
    pub(crate) time: f64,
    offset: f64,
    looping: SoundLoop,
    /// The timeline time it stops at, if set.
    pub(crate) stop_at: Option<f64>,
    /// The audio-clock time it was started at.
    audio_start: f64,
    rate: f64,
}

/// The audio-clock time for timeline time `time`, rounded to a whole sample of the context when
/// the timeline runs at rate 1 (so that pieces of a stream join on sample boundaries).
pub(crate) fn audio_time(timeline: &Timeline, time: f64, context_rate: f64) -> Option<f64> {
    let t = timeline.audio_time_for(time)?;
    if timeline.rate() == 1.0 && timeline.rate_change().is_none() && context_rate > 0.0 {
        Some((t * context_rate).round() / context_rate)
    } else {
        Some(t)
    }
}

/// Gives a buffer source the timeline's rate: the rate in effect now, and a change still to come
/// at its audio-clock time (so that the sound changes speed at the sample the timeline does).
/// Whatever was scheduled on the node's rate before is replaced.
fn set_rate(node: &AudioBufferSourceNode, timeline: &Timeline) {
    let param = node.playback_rate();
    let _ = param.cancel_scheduled_values(0.0);
    // (Setting `value` counts as a change at the context's current time, so a change whose time
    // has already come is set as the value, never as an event before it.)
    match timeline.rate_change() {
        Some((rate, at)) if at > node.context().current_time() => {
            param.set_value(timeline.rate_before_change() as f32);
            let _ = param.set_value_at_time(rate as f32, at);
        }
        _ => param.set_value(timeline.rate() as f32),
    }
}

impl Source {
    /// Starts `buffer` so that `offset` seconds into it are heard at timeline time `time`; a time
    /// already past on the audio clock starts at once, further into the buffer (it stays in
    /// position). None when the timeline cannot schedule now (stopped, or before audio started) or
    /// the whole buffer would already be over.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start(context: &AudioContext, timeline: &Timeline, buffer: &AudioBuffer, output: &AudioNode, time: f64, offset: f64, looping: SoundLoop, stop_at: Option<f64>) -> Result<Option<Source>, AudioError> {
        let rate = timeline.rate();
        let Some(when) = audio_time(timeline, time, context.sample_rate() as f64) else {
            return Ok(None);
        };
        let node = context.create_buffer_source().map_err(browser_error)?;
        node.set_buffer(Some(buffer));
        set_rate(&node, timeline);
        match looping {
            SoundLoop::Off => {}
            SoundLoop::Whole => node.set_loop(true),
            SoundLoop::Section { start, end } => {
                node.set_loop(true);
                node.set_loop_start(start);
                node.set_loop_end(end);
            }
        }
        let now = context.current_time();
        let rate_now = match timeline.rate_change() {
            Some((changed, at)) if now >= at => changed,
            _ => timeline.rate_before_change(),
        };
        let (when_now, mut offset_now) = if when < now { (now, offset + (now - when) * rate_now) } else { (when, offset) };
        let duration = buffer.duration();
        if !looping.loops() && offset_now >= duration {
            return Ok(None);
        }
        // Started late, into a loop: wrapped as the loop wraps (a section repeats within itself).
        offset_now = match looping {
            SoundLoop::Whole if offset_now >= duration => offset_now % duration.max(1e-9),
            SoundLoop::Section { start, end } if end > start && offset_now >= end => start + (offset_now - end) % (end - start),
            _ => offset_now,
        };
        connect(&node, output)?;
        node.start_with_when_and_grain_offset(when_now, offset_now.max(0.0)).map_err(browser_error)?;
        let source = Source { node, buffer: buffer.clone(), output: output.clone(), time, offset, looping, stop_at: None, audio_start: when_now, rate };
        let mut source = source;
        if let Some(stop) = stop_at {
            source.stop(timeline, stop);
        }
        Ok(Some(source))
    }

    /// A new source of the same buffer, output, loop and stop, so that `offset` seconds into the
    /// buffer are heard at timeline time `time` (the sound goes on from where it is after the
    /// timeline's mapping to the audio clock changed under it). None when it cannot be scheduled.
    pub(crate) fn restart(&self, context: &AudioContext, timeline: &Timeline, time: f64, offset: f64) -> Result<Option<Source>, AudioError> {
        Source::start(context, timeline, &self.buffer, &self.output, time, offset, self.looping, self.stop_at)
    }

    /// Moves its timeline times by `by` (the timeline jumped and it is to stay where it is on the
    /// audio clock).
    pub(crate) fn shift(&mut self, by: f64) {
        self.time += by;
        if let Some(stop) = self.stop_at.as_mut() {
            *stop += by;
        }
    }

    /// True once the audio clock has passed its start.
    /// The same sound, not begun yet, started again into `output` instead (this one is let go): a
    /// piece moved to another node before it is heard.
    pub(crate) fn restart_into(&self, context: &AudioContext, timeline: &Timeline, output: &AudioNode) -> Result<Option<Source>, AudioError> {
        self.discard();
        Source::start(context, timeline, &self.buffer, output, self.time, self.offset, self.looping, self.stop_at)
    }

    pub(crate) fn has_begun(&self, context: &AudioContext) -> bool {
        context.current_time() >= self.audio_start - 0.002
    }

    /// Stops it at timeline time `at` (at once when that cannot be scheduled).
    pub(crate) fn stop(&mut self, timeline: &Timeline, at: f64) {
        self.stop_at = Some(at);
        // Rounded as the start is, so that a buffer stopped at the end of its piece plays exactly
        // its piece's samples at rate 1.
        let context_rate = self.node.context().sample_rate() as f64;
        match audio_time(timeline, at, context_rate) {
            Some(when) => {
                let _ = AudioScheduledSourceNode::stop_with_when(&self.node, when.max(0.0));
            }
            None => {
                let _ = AudioScheduledSourceNode::stop(&self.node);
            }
        }
    }

    /// Stops it at audio-clock time `when` (a cut's fade end: [`crate::declick`]); the timeline
    /// stop time is left as it was.
    pub(crate) fn stop_on_audio_clock(&self, when: f64) {
        let _ = AudioScheduledSourceNode::stop_with_when(&self.node, when.max(0.0));
    }

    /// The audio-clock time it began (or begins) at.
    pub(crate) fn audio_start(&self) -> f64 {
        self.audio_start
    }

    /// The audio-clock time it ends by, at the rate it was started with (never earlier than it
    /// really ends; None for a loop: taken to go on).
    pub(crate) fn audio_end(&self) -> Option<f64> {
        if self.looping.loops() {
            return None;
        }
        let remaining = (self.buffer.duration() - self.offset).max(0.0);
        Some(self.audio_start + if self.rate > 0.0 { remaining / self.rate } else { remaining })
    }

    /// Stops it now and disconnects it.
    pub(crate) fn discard(&self) {
        let _ = AudioScheduledSourceNode::stop(&self.node);
        let _ = self.node.disconnect();
    }

    /// Keeps it in step with the timeline: one that has not begun is started again where the
    /// timeline now puts it; one that plays follows the rate.
    pub(crate) fn follow(&mut self, context: &AudioContext, timeline: &Timeline) -> Result<(), AudioError> {
        let context_rate = context.sample_rate() as f64;
        if !self.has_begun(context) {
            let Some(when) = audio_time(timeline, self.time, context_rate) else {
                return Ok(());
            };
            if (when - self.audio_start).abs() > 1.0 / context_rate || timeline.rate() != self.rate {
                self.discard();
                if let Some(fresh) = Source::start(context, timeline, &self.buffer, &self.output, self.time, self.offset, self.looping, self.stop_at)? {
                    *self = fresh;
                }
            }
            return Ok(());
        }
        let rate = timeline.rate();
        if rate != self.rate && rate > 0.0 {
            set_rate(&self.node, timeline);
            self.rate = rate;
            if let Some(stop) = self.stop_at {
                self.stop(timeline, stop);
            }
        }
        Ok(())
    }
}
