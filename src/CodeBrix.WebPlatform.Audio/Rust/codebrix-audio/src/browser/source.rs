//! One audio buffer started at an exact timeline time: an `AudioBufferSourceNode`, kept with what
//! it was started from, so that it can be placed again when the timeline's mapping to the audio
//! clock changes (a rate change, a resume) before it has begun, and follow the rate once it has.

use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioNode, AudioScheduledSourceNode};

use super::graph::connect;
use super::js::browser_error;
use crate::error::AudioError;
use crate::playback::SoundLoop;
use crate::speed::{SpeedCurve, SpeedEvent};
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
    /// The audio-clock time it is stopped at, once a stop is set ([`stop`](Self::stop),
    /// [`stop_on_audio_clock`](Self::stop_on_audio_clock)).
    audio_stop: Option<f64>,
    rate: f64,
    /// How far ahead of the audio clock as the page reads it a start must lie to be on time (the
    /// `lead` it was started with, kept for its restarts).
    lead: f64,
    /// The speed of its own a loaded sound's copy has on top of the timeline's rate; None for a
    /// stream's piece (1).
    speed: Option<SpeedCurve>,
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
/// Whatever was scheduled on the node's rate before is replaced. A copy's own speed multiplies it,
/// with every change of it still to come at its time.
fn set_rate(node: &AudioBufferSourceNode, timeline: &Timeline, speed: Option<&SpeedCurve>) {
    let param = node.playback_rate();
    if let Some(speed) = speed {
        let _ = param.cancel_scheduled_values(0.0);
        // (Nothing maps to the audio clock while the timeline is stopped, and nothing is heard:
        // what it goes to is set, and the changes on the way when it runs again, `follow`.)
        let Some((value, events)) = speed.events(timeline, node.context().current_time()) else {
            param.set_value((speed.target() * timeline.rate()) as f32);
            return;
        };
        param.set_value(value as f32);
        for event in events {
            let _ = match event {
                SpeedEvent::Set { value, at } => param.set_value_at_time(value as f32, at),
                SpeedEvent::Ramp { value, at } => param.linear_ramp_to_value_at_time(value as f32, at),
            };
        }
        return;
    }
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
    /// that is not at least `lead` seconds ahead of the audio clock as the page reads it starts at
    /// the audio clock plus `lead`, further into the buffer (it stays in position). A stream's
    /// pieces pass the engine's schedule lead: the page's view of the audio clock lags what the
    /// browser's audio thread has rendered, so a start asked for at that view, or just after it,
    /// arrives when the audio thread has passed it, and the browser then starts the buffer from
    /// its beginning, late - out of position, and out of step with the stream's next piece, which
    /// joins it at its exact time (a click at that join). A loaded sound's copy passes 0: its
    /// start is placed at least the schedule lead ahead by its caller, and a start re-computed a
    /// moment later must not shave its attack. None when the timeline cannot schedule now
    /// (stopped, or before audio started) or the whole buffer would already be over.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start(context: &AudioContext, timeline: &Timeline, buffer: &AudioBuffer, output: &AudioNode, time: f64, offset: f64, looping: SoundLoop, stop_at: Option<f64>, lead: f64, speed: Option<SpeedCurve>) -> Result<Option<Source>, AudioError> {
        let rate = timeline.rate();
        let Some(when) = audio_time(timeline, time, context.sample_rate() as f64) else {
            return Ok(None);
        };
        let node = context.create_buffer_source().map_err(browser_error)?;
        node.set_buffer(Some(buffer));
        set_rate(&node, timeline, speed.as_ref());
        match looping {
            SoundLoop::Off => {}
            SoundLoop::Whole => node.set_loop(true),
            SoundLoop::Section { start, end } => {
                node.set_loop(true);
                node.set_loop_start(start);
                node.set_loop_end(end);
            }
        }
        let now = context.current_time() + lead.max(0.0);
        let rate_now = match timeline.rate_change() {
            Some((changed, at)) if now >= at => changed,
            _ => timeline.rate_before_change(),
        };
        let (when_now, mut offset_now) = if when < now {
            let late = (now - when) * rate_now;
            (now, offset + speed.as_ref().map_or(late, |s| s.played_at(time + late) - s.played_at(time)))
        } else {
            (when, offset)
        };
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
        let source = Source { node, buffer: buffer.clone(), output: output.clone(), time, offset, looping, stop_at: None, audio_start: when_now, audio_stop: None, rate, lead, speed };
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
        Source::start(context, timeline, &self.buffer, &self.output, time, offset, self.looping, self.stop_at, self.lead, self.speed.clone())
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
        Source::start(context, timeline, &self.buffer, output, self.time, self.offset, self.looping, self.stop_at, self.lead, self.speed.clone())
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
                self.audio_stop = Some(when.max(0.0));
                let _ = AudioScheduledSourceNode::stop_with_when(&self.node, when.max(0.0));
            }
            None => {
                self.audio_stop = Some(self.node.context().current_time());
                let _ = AudioScheduledSourceNode::stop(&self.node);
            }
        }
    }

    /// Stops it at audio-clock time `when` (a cut's fade end: [`crate::declick`]), or at the stop
    /// it already has when that comes first; the timeline stop time is left as it was. Never
    /// later than its own stop: a later call of the browser's stop REPLACES an earlier one, and a
    /// stream's piece - whose buffer carries the next piece's first sample, stopped just before
    /// it - would play that sample too, on top of the next piece's own (one sample of twice the
    /// level, a click, whenever a cut's fade covers the join of two pieces).
    pub(crate) fn stop_on_audio_clock(&mut self, when: f64) {
        let when = self.audio_stop.map_or(when, |own| own.min(when)).max(0.0);
        self.audio_stop = Some(when);
        let _ = AudioScheduledSourceNode::stop_with_when(&self.node, when);
    }

    /// Gives a copy's speed anew (after a change): the browser changes the speed of the sound, and
    /// with it its pitch, at the changes' times.
    pub(crate) fn set_speed(&mut self, timeline: &Timeline, speed: &SpeedCurve) {
        set_rate(&self.node, timeline, Some(speed));
        self.speed = Some(speed.clone());
    }

    /// The buffer it plays.
    pub(crate) fn buffer(&self) -> &AudioBuffer {
        &self.buffer
    }

    /// The audio-clock time it began (or begins) at.
    pub(crate) fn audio_start(&self) -> f64 {
        self.audio_start
    }

    /// The audio-clock time it ends by, at the rate it was started with: the end of its buffer
    /// or its stop, whichever comes first (never earlier than it really ends; None for a loop
    /// that is not stopped: taken to go on). For a stream's pieces: a copy's own speed is not
    /// counted in.
    pub(crate) fn audio_end(&self) -> Option<f64> {
        let played_out = if self.looping.loops() {
            None
        } else {
            let remaining = (self.buffer.duration() - self.offset).max(0.0);
            Some(self.audio_start + if self.rate > 0.0 { remaining / self.rate } else { remaining })
        };
        match (played_out, self.audio_stop) {
            (Some(end), Some(stop)) => Some(end.min(stop)),
            (end, stop) => end.or(stop),
        }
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
                // (Placed again at its exact time on the new mapping, as a piece of a stream joins
                // the one before it: no lead, which would start it later into its buffer.)
                if let Some(mut fresh) = Source::start(context, timeline, &self.buffer, &self.output, self.time, self.offset, self.looping, self.stop_at, 0.0, self.speed.clone())? {
                    fresh.lead = self.lead;
                    *self = fresh;
                }
            }
            return Ok(());
        }
        let rate = timeline.rate();
        let changes = self.speed.as_ref().is_some_and(|s| !s.is_constant());
        if (rate != self.rate || changes) && rate > 0.0 {
            set_rate(&self.node, timeline, self.speed.as_ref());
            self.rate = rate;
            if let Some(stop) = self.stop_at {
                self.stop(timeline, stop);
            }
        }
        Ok(())
    }
}
