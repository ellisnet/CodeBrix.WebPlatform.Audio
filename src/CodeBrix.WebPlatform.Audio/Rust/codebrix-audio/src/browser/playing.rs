//! What is playing, and stopping it: the list of every sound and stream the engine holds, a stop by
//! id (also for a sound or stream whose handle the application has lost), and stop-all.

use codebrix_webplatform_types::timeline::SoundId;

use super::engine::{AudioEngine, Inner};
use super::streams::StreamId;
use crate::mixing::GroupSettings;
use crate::track::TrackState;

/// What kind of thing plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayingKind {
    /// A copy of a loaded sound (also one started through the platform's sound provider).
    Sound,
    /// An Ogg/Vorbis stream.
    Stream,
    /// A stream of the application's own samples.
    RawStream,
}

/// Which sound or stream: what [`AudioEngine::stop_playing`] takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayingId {
    /// A copy of a loaded sound.
    Sound(SoundId),
    /// A stream (Ogg/Vorbis or raw).
    Stream(StreamId),
}

/// Where one of them stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayingState {
    /// A sound asked for while nothing could be scheduled (before audio started, while paused):
    /// it starts when sound can be scheduled.
    Asked,
    /// A sound scheduled for a later time.
    Scheduled,
    /// A sound that is sounding now.
    Sounding,
    /// A stream, in this state (an Ogg/Vorbis stream that has ended or failed stays listed: a seek
    /// can bring it back; stop or close it when done with).
    Stream(TrackState),
}

/// One entry of [`AudioEngine::playing`].
#[derive(Clone, Debug, PartialEq)]
pub struct PlayingSound {
    /// Its id (for [`AudioEngine::stop_playing`]).
    pub id: PlayingId,
    /// The sound's or stream's name.
    pub name: String,
    /// What it is.
    pub kind: PlayingKind,
    /// Its group (None: straight into the master).
    pub group: Option<String>,
    /// Where it stands.
    pub state: PlayingState,
    /// The timeline time it starts (or started) at, when known.
    pub started_at: Option<f64>,
    /// The gain it is heard at: its own volume times its group's and the master's, 0 while
    /// muted (fades under way and effects not counted) - a sound listed as sounding at a gain of
    /// 0 is silent because of the mix (a group faded out or muted), not because of the sound.
    pub heard_gain: f32,
    /// True while this stream holds the timeline (its underrun policy waits for it).
    pub holds_timeline: bool,
}

/// The mix as it stands ([`AudioEngine::mix_overview`]): the master and every group - what
/// answers "why is this silent" when a sound is listed as sounding (a group left muted or faded
/// out by another part of the application is legitimate, lasting state of the shared engine).
#[derive(Clone, Debug, PartialEq)]
pub struct MixOverview {
    /// The master volume (1 = unchanged).
    pub master_volume: f32,
    /// The master is muted.
    pub master_muted: bool,
    /// Every group made so far, by name, with its volume and mute (a fade under way: the volume
    /// it goes to).
    pub groups: Vec<(String, GroupSettings)>,
}

impl AudioEngine {
    /// The mix as it stands: the master's and every group's volume and mute.
    pub fn mix_overview(&self) -> MixOverview {
        let i = self.inner.borrow();
        let mut names: Vec<String> = i.groups.keys().cloned().collect();
        for name in i.mix.group_names() {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
        names.sort();
        MixOverview { master_volume: i.mix.master(), master_muted: i.mix.master_muted(), groups: names.into_iter().map(|n| (n.clone(), i.mix.group(&n))).collect() }
    }

    /// Every sound and stream the engine holds, in the order they were started: copies of loaded
    /// sounds asked for, scheduled or sounding, and every stream that is not stopped (an ended
    /// Ogg/Vorbis stream included). An application that lost track of something (a page that
    /// dropped a stream's handle) finds it here, and stops it with
    /// [`stop_playing`](Self::stop_playing).
    pub fn playing(&self) -> Vec<PlayingSound> {
        self.inner.borrow().playing()
    }

    /// Stops one sound or stream by its id at timeline time `at` (now when past), with the
    /// de-click fade - also one whose handle the application no longer has. A stream is stopped
    /// as [`OggStream::stop`](super::OggStream::stop) stops it (its request loop ends; a stream
    /// the timeline waited for holds it no more). True when there was such a sound or stream.
    pub fn stop_playing(&self, id: PlayingId, at: f64) -> bool {
        let mut i = self.inner.borrow_mut();
        match id {
            PlayingId::Sound(sound) => {
                let known = i.copies.contains_key(&sound.0) || i.pending_ids().contains(&sound.0);
                i.stop_copy(sound.0, at, None);
                known
            }
            PlayingId::Stream(stream) => match i.streams.remove(&stream.0) {
                Some(mut entry) => {
                    let was_stopped = entry.stopped;
                    i.stop_entry(&mut entry, at);
                    i.streams.insert(stream.0, entry);
                    !was_stopped
                }
                None => false,
            },
        }
    }

    /// STOPS ALL AUDIO PLAYING, now, with the de-click fade: every copy of a loaded sound
    /// (sounding or scheduled ahead, also those started through the platform's sound provider),
    /// every play asked for and not yet started, every stream and raw stream (their downloads are
    /// cancelled, their request loops end). Any hold a stream had on the timeline is released at
    /// once. The engine stays as it is otherwise: loaded sounds stay loaded, the timeline keeps
    /// running (or stays paused), groups, volumes, mutes and effects are untouched. Returns how
    /// many sounds and streams were stopped.
    pub fn stop_all(&self) -> usize {
        let mut i = self.inner.borrow_mut();
        let stopped = i.stop_all();
        i.settle();
        stopped
    }
}

impl Inner {
    pub(super) fn pending_ids(&self) -> Vec<u64> {
        self.pending.iter().map(|p| p.id()).collect()
    }

    fn playing(&self) -> Vec<PlayingSound> {
        let play_time = self.output_time();
        let mut list = Vec::new();
        for play in &self.pending {
            let group = play.group().or_else(|| self.sounds.get(play.name()).and_then(|s| s.options.group.clone()));
            let volume = play.volume().or_else(|| self.sounds.get(play.name()).map(|s| s.options.volume)).unwrap_or(1.0);
            list.push(PlayingSound {
                id: PlayingId::Sound(SoundId(play.id())),
                name: play.name().to_string(),
                kind: PlayingKind::Sound,
                heard_gain: self.mix.gain(group.as_deref(), volume),
                group,
                state: PlayingState::Asked,
                started_at: Some(play.at),
                holds_timeline: false,
            });
        }
        for (id, copy) in &self.copies {
            list.push(PlayingSound {
                id: PlayingId::Sound(SoundId(*id)),
                name: copy.name.clone(),
                kind: PlayingKind::Sound,
                group: copy.group.clone(),
                // (A paused copy sounds again when resumed: listed as scheduled.)
                state: if copy.paused.is_some() || copy.waits_to_start(&self.context) { PlayingState::Scheduled } else { PlayingState::Sounding },
                started_at: Some(copy.run.timing.start_time),
                heard_gain: self.mix.gain(copy.group.as_deref(), copy.volume),
                holds_timeline: false,
            });
        }
        for (id, entry) in &self.streams {
            if entry.stopped {
                continue;
            }
            list.push(PlayingSound {
                id: PlayingId::Stream(StreamId(*id)),
                name: entry.name.clone(),
                kind: if entry.is_raw() { PlayingKind::RawStream } else { PlayingKind::Stream },
                group: entry.options.group.clone(),
                state: PlayingState::Stream(entry.track_state(play_time)),
                started_at: entry.start_time(),
                heard_gain: self.mix.gain(entry.options.group.as_deref(), entry.volume),
                holds_timeline: entry.wants_timeline_to_wait(play_time),
            });
        }
        list.sort_by(|a, b| a.started_at.unwrap_or(f64::INFINITY).total_cmp(&b.started_at.unwrap_or(f64::INFINITY)));
        list
    }

    /// Stops every copy, play and stream now (see [`AudioEngine::stop_all`]).
    fn stop_all(&mut self) -> usize {
        let mut stopped = self.pending.len();
        self.pending.clear();
        let copies: Vec<u64> = self.copies.keys().copied().collect();
        stopped += copies.len();
        for id in copies {
            self.cut_copy(id);
        }
        let streams: Vec<u64> = self.streams.keys().copied().collect();
        let at = self.output_time();
        for id in streams {
            if let Some(mut entry) = self.streams.remove(&id) {
                if !entry.stopped {
                    stopped += 1;
                    self.stop_entry(&mut entry, at);
                }
                self.streams.insert(id, entry);
            }
        }
        // Nothing holds the timeline any more.
        self.holds_waiting_released();
        stopped
    }
}
