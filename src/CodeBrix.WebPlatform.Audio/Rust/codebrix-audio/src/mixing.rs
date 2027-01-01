//! Mixing state as plain logic - only what is genuinely browser-free. The browser's audio nodes
//! (gain per sound, per group and master; panners) carry the sound out, on the browser's audio
//! thread, with exact timing; this module decides the numbers they are given:
//!
//! - [`MixState`]: named groups (for example "music" and "effects") with a volume and mute each,
//!   and a master volume; [`MixState::gain`] is the gain a sound in a group is heard at.
//! - [`CopyTracker`]: the limit on how many copies of one sound play at once, with the default
//!   "the oldest stops" ([`WhenFull::StopOldest`]) or "the new one is ignored"
//!   ([`WhenFull::IgnoreNew`]).
//! - [`Fade`]: a timed change of a value as a time/value ramp (linear, or the equal-power curve of
//!   a cross-fade), which the browser layer turns into parameter automation; [`cross_fade`] gives
//!   the two fades of a cross-fade.
//! - [`LoadedSounds`]: the memory decoded sounds hold, by name (a sound stays loaded until the
//!   application releases it).
//! - [`clamp_pan`]: left-right panning kept to -1 (left) .. 1 (right).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::f64::consts::FRAC_PI_2;

/// One named group's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupSettings {
    /// The group's volume (1 = unchanged; 0 = silent).
    pub volume: f32,
    /// Muted: silent whatever the volume, which is kept for unmuting.
    pub muted: bool,
}

impl Default for GroupSettings {
    fn default() -> Self {
        GroupSettings { volume: 1.0, muted: false }
    }
}

/// The groups and the master volume.
#[derive(Clone, Debug, PartialEq)]
pub struct MixState {
    master: f32,
    master_muted: bool,
    groups: BTreeMap<String, GroupSettings>,
}

impl Default for MixState {
    fn default() -> Self {
        MixState::new()
    }
}

fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

impl MixState {
    /// No groups, master volume 1.
    pub fn new() -> MixState {
        MixState { master: 1.0, master_muted: false, groups: BTreeMap::new() }
    }

    /// The master volume.
    pub fn master(&self) -> f32 {
        self.master
    }

    /// Sets the master volume (negative or not a number is taken as 0).
    pub fn set_master(&mut self, value: f32) {
        self.master = volume(value);
    }

    /// Mutes or unmutes everything.
    pub fn set_master_muted(&mut self, muted: bool) {
        self.master_muted = muted;
    }

    /// True while everything is muted.
    pub fn master_muted(&self) -> bool {
        self.master_muted
    }

    /// A group's settings (the default - volume 1, not muted - for a group never set).
    pub fn group(&self, name: &str) -> GroupSettings {
        self.groups.get(name).copied().unwrap_or_default()
    }

    /// The names of the groups that have been set, in name order.
    pub fn group_names(&self) -> impl Iterator<Item = &str> {
        self.groups.keys().map(String::as_str)
    }

    /// Sets a group's volume (creating the group).
    pub fn set_group_volume(&mut self, name: &str, value: f32) {
        self.groups.entry(name.to_string()).or_default().volume = volume(value);
    }

    /// Mutes or unmutes a group (creating the group).
    pub fn set_group_muted(&mut self, name: &str, muted: bool) {
        self.groups.entry(name.to_string()).or_default().muted = muted;
    }

    /// The gain of the group node (its volume, or 0 while muted).
    pub fn group_gain(&self, name: &str) -> f32 {
        let group = self.group(name);
        if group.muted {
            0.0
        } else {
            group.volume
        }
    }

    /// The gain of the master node (its volume, or 0 while muted).
    pub fn master_gain(&self) -> f32 {
        if self.master_muted {
            0.0
        } else {
            self.master
        }
    }

    /// The gain a sound of volume `sound_volume` in `group` (None: in no group) is heard at: the
    /// product of its volume, its group's gain and the master gain.
    pub fn gain(&self, group: Option<&str>, sound_volume: f32) -> f32 {
        volume(sound_volume) * group.map_or(1.0, |g| self.group_gain(g)) * self.master_gain()
    }
}

/// Left-right panning kept to -1 (left) .. 1 (right); not a number is taken as 0 (centre).
pub fn clamp_pan(pan: f32) -> f32 {
    if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// What happens when a sound already plays as many copies as its limit allows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WhenFull {
    /// The oldest copy stops, and the new one plays (the default).
    #[default]
    StopOldest,
    /// The new one is ignored.
    IgnoreNew,
}

/// The limit on simultaneous copies of one sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CopyLimit {
    /// The most copies at once (at least 1).
    pub max_copies: usize,
    /// What a further start does.
    pub when_full: WhenFull,
}

/// What to do with a start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyDecision {
    /// Start it.
    Start,
    /// Start it, and stop these copies (the oldest) at the same time.
    StartAndStop(Vec<u64>),
    /// Do not start it.
    Ignore,
}

#[derive(Clone, Copy, Debug)]
struct PlayingCopy {
    id: u64,
    ends_at: Option<f64>,
}

/// The copies of each sound playing, for the copy limit. Ids are the caller's (the sound ids it
/// hands out); times are timeline times.
#[derive(Clone, Debug, Default)]
pub struct CopyTracker {
    playing: HashMap<String, VecDeque<PlayingCopy>>,
}

impl CopyTracker {
    /// No copies playing.
    pub fn new() -> CopyTracker {
        CopyTracker::default()
    }

    /// Asks to start copy `id` of sound `name` at timeline time `at`, ending at `ends_at` (None
    /// for a copy that does not end by itself, such as a loop). Copies whose end is at or before
    /// `at` are forgotten first. With no limit, every start is allowed. The copy is counted when
    /// the decision is to start it.
    pub fn request(&mut self, name: &str, id: u64, at: f64, ends_at: Option<f64>, limit: Option<CopyLimit>) -> CopyDecision {
        let copies = self.playing.entry(name.to_string()).or_default();
        copies.retain(|c| c.ends_at.is_none_or(|end| end > at));
        let decision = match limit {
            Some(limit) if copies.len() >= limit.max_copies.max(1) => match limit.when_full {
                WhenFull::IgnoreNew => CopyDecision::Ignore,
                WhenFull::StopOldest => {
                    let excess = copies.len() + 1 - limit.max_copies.max(1);
                    CopyDecision::StartAndStop(copies.drain(..excess).map(|c| c.id).collect())
                }
            },
            _ => CopyDecision::Start,
        };
        if decision != CopyDecision::Ignore {
            copies.push_back(PlayingCopy { id, ends_at });
        }
        decision
    }

    /// A copy's end has moved (its speed changed, it was paused or goes on): `ends_at` as in
    /// [`request`](Self::request).
    pub fn ends(&mut self, id: u64, ends_at: Option<f64>) {
        for copy in self.playing.values_mut().flatten().filter(|c| c.id == id) {
            copy.ends_at = ends_at;
        }
    }

    /// Forgets a copy that was stopped or has ended.
    pub fn finished(&mut self, id: u64) {
        for copies in self.playing.values_mut() {
            copies.retain(|c| c.id != id);
        }
    }

    /// The copies of `name` still playing at timeline time `at`.
    pub fn playing(&self, name: &str, at: f64) -> usize {
        self.playing.get(name).map_or(0, |copies| copies.iter().filter(|c| c.ends_at.is_none_or(|end| end > at)).count())
    }
}

/// The shape of a fade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FadeCurve {
    /// A straight line from the start value to the end value.
    #[default]
    Linear,
    /// The equal-power curve (a quarter sine): for cross-fades, so that the sum of the two powers
    /// stays constant.
    EqualPower,
}

/// A timed change of a value (a volume): from `from` at `start_time` to `to` at `end_time`
/// (timeline times), following `curve`. Before the start it is `from`, after the end `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// When the fade starts (timeline seconds).
    pub start_time: f64,
    /// When it ends.
    pub end_time: f64,
    /// The value at the start.
    pub from: f32,
    /// The value at the end.
    pub to: f32,
    /// The shape.
    pub curve: FadeCurve,
}

impl Fade {
    /// A linear fade.
    pub fn linear(start_time: f64, duration: f64, from: f32, to: f32) -> Fade {
        Fade { start_time, end_time: start_time + duration.max(0.0), from, to, curve: FadeCurve::Linear }
    }

    /// The value at timeline time `time`.
    pub fn value_at(&self, time: f64) -> f32 {
        if time <= self.start_time {
            return self.from;
        }
        if time >= self.end_time || self.end_time <= self.start_time {
            return self.to;
        }
        let t = (time - self.start_time) / (self.end_time - self.start_time);
        let shaped = match self.curve {
            FadeCurve::Linear => t,
            FadeCurve::EqualPower => {
                if self.to >= self.from {
                    (t * FRAC_PI_2).sin()
                } else {
                    1.0 - (t * FRAC_PI_2).cos()
                }
            }
        };
        self.from + (self.to - self.from) * shaped as f32
    }

    /// The fade as `points` time/value pairs from start to end (at least 2), for a parameter
    /// automation that takes a curve; a linear fade is fully described by its two ends.
    pub fn points(&self, points: usize) -> Vec<(f64, f32)> {
        let points = points.max(2);
        (0..points)
            .map(|i| {
                let time = self.start_time + (self.end_time - self.start_time) * i as f64 / (points - 1) as f64;
                (time, self.value_at(time))
            })
            .collect()
    }
}

/// What is still to come of `fade` from timeline time `now` on: None once it is over (its value
/// then simply holds); the whole fade while it has not begun; and while it runs, the rest of it,
/// starting at `now` from the value it has reached (so that it can be placed again on a new
/// mapping of the timeline to the audio clock - after a seek, a rate change, a resumption - and go
/// on from where it is, without a jump).
///
/// ```
/// use codebrix_audio::mixing::{remaining_fade, Fade};
///
/// let fade = Fade::linear(10.0, 2.0, 1.0, 0.0);
/// assert_eq!(remaining_fade(&fade, 5.0), Some(fade));
/// let rest = remaining_fade(&fade, 11.0).unwrap();
/// assert_eq!((rest.start_time, rest.end_time, rest.from, rest.to), (11.0, 12.0, 0.5, 0.0));
/// assert_eq!(remaining_fade(&fade, 12.5), None);
/// ```
pub fn remaining_fade(fade: &Fade, now: f64) -> Option<Fade> {
    if fade.end_time < now {
        return None;
    }
    if fade.start_time >= now {
        return Some(*fade);
    }
    Some(Fade { start_time: now, end_time: fade.end_time, from: fade.value_at(now), to: fade.to, curve: fade.curve })
}

/// The two fades of a cross-fade from one sound to another over `duration` seconds from
/// `start_time`: the first falls from `out_volume` to 0, the second rises from 0 to `in_volume`,
/// both on the equal-power curve.
pub fn cross_fade(start_time: f64, duration: f64, out_volume: f32, in_volume: f32) -> (Fade, Fade) {
    let end_time = start_time + duration.max(0.0);
    (
        Fade { start_time, end_time, from: out_volume, to: 0.0, curve: FadeCurve::EqualPower },
        Fade { start_time, end_time, from: 0.0, to: in_volume, curve: FadeCurve::EqualPower },
    )
}

/// The memory decoded sounds hold, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadedSounds {
    sounds: BTreeMap<String, usize>,
}

impl LoadedSounds {
    /// Nothing loaded.
    pub fn new() -> LoadedSounds {
        LoadedSounds::default()
    }

    /// Records a loaded sound and its size in bytes (replacing an earlier one of that name).
    pub fn loaded(&mut self, name: &str, bytes: usize) {
        self.sounds.insert(name.to_string(), bytes);
    }

    /// Forgets a released sound; its size, or None when no sound had that name.
    pub fn released(&mut self, name: &str) -> Option<usize> {
        self.sounds.remove(name)
    }

    /// The bytes one sound holds.
    pub fn bytes_of(&self, name: &str) -> Option<usize> {
        self.sounds.get(name).copied()
    }

    /// The bytes all loaded sounds hold.
    pub fn total_bytes(&self) -> usize {
        self.sounds.values().sum()
    }

    /// The names of the loaded sounds, in name order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.sounds.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gain_is_the_product_of_sound_group_and_master() {
        let mut mix = MixState::new();
        mix.set_master(0.5);
        mix.set_group_volume("music", 0.8);
        assert_eq!(mix.gain(Some("music"), 0.5), 0.2);
        assert_eq!(mix.gain(Some("effects"), 1.0), 0.5, "an unknown group is at its default");
        assert_eq!(mix.gain(None, 1.0), 0.5);
        mix.set_group_muted("music", true);
        assert_eq!(mix.gain(Some("music"), 1.0), 0.0);
        assert_eq!(mix.group("music").volume, 0.8, "muting keeps the volume");
        mix.set_master_muted(true);
        assert_eq!(mix.master_gain(), 0.0);
        mix.set_master(-3.0);
        assert_eq!(mix.master(), 0.0);
        assert_eq!(mix.group_names().collect::<Vec<_>>(), vec!["music"]);
    }

    #[test]
    fn the_oldest_copy_stops_by_default() {
        let mut tracker = CopyTracker::new();
        let limit = Some(CopyLimit { max_copies: 2, when_full: WhenFull::StopOldest });
        assert_eq!(tracker.request("hit", 1, 0.0, Some(5.0), limit), CopyDecision::Start);
        assert_eq!(tracker.request("hit", 2, 1.0, Some(6.0), limit), CopyDecision::Start);
        assert_eq!(tracker.request("hit", 3, 2.0, Some(7.0), limit), CopyDecision::StartAndStop(vec![1]));
        assert_eq!(tracker.playing("hit", 2.0), 2);
        // Copy 2 has ended by 6.5: no stop needed.
        assert_eq!(tracker.request("hit", 4, 6.5, Some(9.0), limit), CopyDecision::Start);
    }

    #[test]
    fn the_new_copy_can_be_ignored_instead() {
        let mut tracker = CopyTracker::new();
        let limit = Some(CopyLimit { max_copies: 1, when_full: WhenFull::IgnoreNew });
        assert_eq!(tracker.request("hit", 1, 0.0, None, limit), CopyDecision::Start);
        assert_eq!(tracker.request("hit", 2, 1.0, None, limit), CopyDecision::Ignore);
        tracker.finished(1);
        assert_eq!(tracker.request("hit", 3, 2.0, None, limit), CopyDecision::Start);
        assert_eq!(tracker.request("other", 4, 2.0, None, None), CopyDecision::Start);
    }

    #[test]
    fn a_copy_whose_end_moves_is_counted_until_its_new_end() {
        let limit = Some(CopyLimit { max_copies: 1, when_full: WhenFull::IgnoreNew });
        let mut tracker = CopyTracker::new();
        tracker.request("hit", 1, 0.0, Some(1.0), limit);
        tracker.ends(1, Some(2.0));
        assert_eq!(tracker.request("hit", 2, 1.5, Some(2.5), limit), CopyDecision::Ignore, "slowed down: it plays on");
        tracker.ends(1, Some(1.4));
        assert_eq!(tracker.request("hit", 2, 1.5, Some(2.5), limit), CopyDecision::Start);
    }

    #[test]
    fn a_fade_ramps_between_its_times() {
        let fade = Fade::linear(10.0, 2.0, 1.0, 0.0);
        assert_eq!(fade.value_at(9.0), 1.0);
        assert_eq!(fade.value_at(11.0), 0.5);
        assert_eq!(fade.value_at(13.0), 0.0);
        assert_eq!(fade.points(2), vec![(10.0, 1.0), (12.0, 0.0)]);
    }

    #[test]
    fn a_cross_fade_keeps_the_power_constant() {
        let (out, into) = cross_fade(0.0, 1.0, 1.0, 1.0);
        for i in 0..=10 {
            let t = i as f64 / 10.0;
            let power = out.value_at(t).powi(2) + into.value_at(t).powi(2);
            assert!((power - 1.0).abs() < 1e-5, "{t}: {power}");
        }
        assert_eq!(into.points(5).len(), 5);
    }

    #[test]
    fn pan_is_kept_in_range() {
        assert_eq!(clamp_pan(3.0), 1.0);
        assert_eq!(clamp_pan(-0.5), -0.5);
        assert_eq!(clamp_pan(f32::NAN), 0.0);
    }

    #[test]
    fn loaded_sounds_report_their_memory() {
        let mut sounds = LoadedSounds::new();
        sounds.loaded("hit", 1000);
        sounds.loaded("music", 5000);
        assert_eq!(sounds.total_bytes(), 6000);
        assert_eq!(sounds.released("hit"), Some(1000));
        assert_eq!(sounds.released("hit"), None);
        assert_eq!(sounds.total_bytes(), 5000);
        assert_eq!(sounds.names().collect::<Vec<_>>(), vec!["music"]);
    }
}
