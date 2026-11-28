//! The meeting point with the platform's shared timeline (`codebrix_webplatform_types::timeline`,
//! the module the platform re-exports as `codebrix_webplatform::timeline`): this crate's own types
//! turned into the platform's, field for field. The browser layer registers the engine as the
//! platform's clock and sound providers with these. (The timeline's state needs no conversion:
//! [`crate::timeline::TimelineState`] IS the platform's type, and so is the browser layer's
//! `SoundId`.)

use codebrix_webplatform_types::timeline as platform;

use crate::analysis::Analysis;

impl From<Analysis> for platform::AudioAnalysis {
    fn from(a: Analysis) -> Self {
        platform::AudioAnalysis { time: a.time, waveform: a.waveform, spectrum: a.spectrum, loudness: a.loudness, beat: a.beat, beat_strength: a.beat_strength }
    }
}

impl From<platform::AudioAnalysis> for Analysis {
    fn from(a: platform::AudioAnalysis) -> Self {
        // The platform's type has no beat times.
        Analysis { time: a.time, waveform: a.waveform, spectrum: a.spectrum, loudness: a.loudness, beat: a.beat, beat_strength: a.beat_strength, last_beat_at: None, next_beat_at: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_states_are_the_platform_s_own() {
        use crate::timeline::TimelineState;
        let all: [platform::TimelineState; 3] = [TimelineState::NotStarted, TimelineState::Running, TimelineState::Stopped];
        assert_eq!(all, [platform::TimelineState::NotStarted, platform::TimelineState::Running, platform::TimelineState::Stopped]);
    }

    #[test]
    fn an_analysis_crosses_unchanged() {
        let ours = Analysis { time: 1.5, waveform: vec![0.1, -0.2], spectrum: vec![0.3], loudness: 0.4, beat: true, beat_strength: 0.9, last_beat_at: None, next_beat_at: None };
        let theirs = platform::AudioAnalysis::from(ours.clone());
        assert_eq!((theirs.time, theirs.loudness, theirs.beat, theirs.beat_strength), (1.5, 0.4, true, 0.9));
        assert_eq!(Analysis::from(theirs), ours);
    }
}
