//! Positional sound as plain numbers: the listener (where the ears are and which way they face)
//! and the settings of a positioned sound, for the browser's `PannerNode` and `AudioListener`.
//!
//! AXES AND UNITS. Right-handed, **+X right, +Y up, -Z forward** (a listener that has not been
//! turned looks along -Z with +Y up), in **metres**. These are the browser's own conventions and
//! those of a right-handed, y-up 3D camera such as the platform's graphics crates use: a camera's
//! position, its forward direction and its up vector can be handed to [`Listener`] unchanged, and
//! a model's world position to a sound, so the sound comes from where it is drawn (the
//! application passes the numbers; this crate names no graphics crate).
//!
//! Positioned effects should be MONO files: the browser positions each channel of a stereo file
//! separately around the same point, which blurs the direction.
//!
//! There is no Doppler effect (the browser no longer provides one).

/// A point or direction: x, y, z in metres (see the module documentation for the axes).
pub type Vec3 = [f64; 3];

/// How a positioned sound is rendered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PanningQuality {
    /// Left-right balance by direction (cheap; the default).
    #[default]
    EqualPower,
    /// A model of the head and ears (HRTF): directions in front, behind, above and below can be
    /// told apart on headphones. Costs more.
    HeadModelled,
}

/// How a positioned sound fades with distance (the browser's distance models). `d` is the distance
/// kept to at least `ref_distance` (and at most `max_distance` for the linear model).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DistanceModel {
    /// `1 - rolloff (d - ref) / (max - ref)`: silent at `max_distance`.
    Linear,
    /// `ref / (ref + rolloff (d - ref))`: halves at about twice the distance (the default; the
    /// way sound falls off in the open).
    #[default]
    Inverse,
    /// `(d / ref) ^ -rolloff`.
    Exponential,
}

/// The settings of a positioned sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialOptions {
    /// Equal-power (default) or head-modelled.
    pub quality: PanningQuality,
    /// How the level falls with distance.
    pub distance_model: DistanceModel,
    /// The distance (metres) up to which the sound is at full level.
    pub ref_distance: f64,
    /// The distance beyond which it falls no further (silent there for the linear model).
    pub max_distance: f64,
    /// How fast it falls.
    pub rolloff: f64,
    /// A directional source: inside this cone (degrees, full angle) it is at full level ...
    pub cone_inner_angle: f64,
    /// ... and outside this one at `cone_outer_gain`. 360 and 360 (the default) = all directions.
    pub cone_outer_angle: f64,
    /// The level outside the outer cone.
    pub cone_outer_gain: f64,
}

impl Default for SpatialOptions {
    /// Equal-power, inverse distance, full level up to 1 m, falling to 10 km, rolloff 1, no cone.
    fn default() -> Self {
        SpatialOptions { quality: PanningQuality::EqualPower, distance_model: DistanceModel::Inverse, ref_distance: 1.0, max_distance: 10_000.0, rolloff: 1.0, cone_inner_angle: 360.0, cone_outer_angle: 360.0, cone_outer_gain: 0.0 }
    }
}

impl SpatialOptions {
    /// The settings kept to what the browser accepts (distances above 0, `max` at least `ref`,
    /// rolloff at least 0 - at most 1 for the linear model -, angles 0..360, gain 0..1).
    pub fn checked(&self) -> SpatialOptions {
        let finite = |v: f64, default: f64| if v.is_finite() { v } else { default };
        let ref_distance = finite(self.ref_distance, 1.0).max(1e-6);
        let max_distance = finite(self.max_distance, 10_000.0).max(ref_distance);
        let mut rolloff = finite(self.rolloff, 1.0).max(0.0);
        if self.distance_model == DistanceModel::Linear {
            rolloff = rolloff.min(1.0);
        }
        SpatialOptions {
            quality: self.quality,
            distance_model: self.distance_model,
            ref_distance,
            max_distance,
            rolloff,
            cone_inner_angle: finite(self.cone_inner_angle, 360.0).clamp(0.0, 360.0),
            cone_outer_angle: finite(self.cone_outer_angle, 360.0).clamp(0.0, 360.0),
            cone_outer_gain: finite(self.cone_outer_gain, 0.0).clamp(0.0, 1.0),
        }
    }

    /// The level (0..1) the distance alone gives at `distance` metres - the browser's formula for
    /// the chosen model, for an application that wants to know (for example, to skip sounds too
    /// far away to hear).
    ///
    /// ```
    /// use codebrix_audio::spatial::SpatialOptions;
    ///
    /// let inverse = SpatialOptions::default();
    /// assert_eq!(inverse.distance_gain(0.5), 1.0);
    /// assert_eq!(inverse.distance_gain(2.0), 0.5);
    /// ```
    pub fn distance_gain(&self, distance: f64) -> f64 {
        let o = self.checked();
        let d = if distance.is_finite() { distance.max(o.ref_distance) } else { o.max_distance };
        match o.distance_model {
            DistanceModel::Linear => {
                let d = d.min(o.max_distance);
                let span = o.max_distance - o.ref_distance;
                if span <= 0.0 {
                    1.0
                } else {
                    1.0 - o.rolloff * (d - o.ref_distance) / span
                }
            }
            DistanceModel::Inverse => o.ref_distance / (o.ref_distance + o.rolloff * (d - o.ref_distance)),
            DistanceModel::Exponential => (d / o.ref_distance).powf(-o.rolloff),
        }
    }
}

/// Where the listener is and which way it faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    /// The position.
    pub position: Vec3,
    /// The direction the listener faces (any length above 0).
    pub forward: Vec3,
    /// The listener's up direction (any length above 0, not along `forward`).
    pub up: Vec3,
}

impl Default for Listener {
    /// At the origin, facing -Z, +Y up.
    fn default() -> Self {
        Listener { position: [0.0; 3], forward: [0.0, 0.0, -1.0], up: [0.0, 1.0, 0.0] }
    }
}

fn normalized(v: Vec3) -> Option<Vec3> {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (length.is_finite() && length > 1e-12).then(|| [v[0] / length, v[1] / length, v[2] / length])
}

impl Listener {
    /// A listener from a camera: its position, the point it looks at and its up vector.
    pub fn looking_at(position: Vec3, target: Vec3, up: Vec3) -> Listener {
        Listener { position, forward: [target[0] - position[0], target[1] - position[1], target[2] - position[2]], up }
    }

    /// The listener with unit directions and `up` made square to `forward`; None when a
    /// direction has no length, `up` lies along `forward`, or a number is not finite.
    pub fn checked(&self) -> Option<Listener> {
        if !self.position.iter().all(|v| v.is_finite()) {
            return None;
        }
        let f = normalized(self.forward)?;
        let u = self.up;
        let along = u[0] * f[0] + u[1] * f[1] + u[2] * f[2];
        let up = normalized([u[0] - along * f[0], u[1] - along * f[1], u[2] - along * f[2]])?;
        Some(Listener { position: self.position, forward: f, up })
    }
}

/// A position kept usable: not-a-number or infinite coordinates are taken as 0.
pub fn checked_position(position: Vec3) -> Vec3 {
    position.map(|v| if v.is_finite() { v } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_models_follow_the_browser_formulas() {
        let mut o = SpatialOptions { ref_distance: 2.0, max_distance: 12.0, ..SpatialOptions::default() };
        assert_eq!(o.distance_gain(1.0), 1.0);
        assert!((o.distance_gain(4.0) - 0.5).abs() < 1e-12);
        o.distance_model = DistanceModel::Linear;
        assert!((o.distance_gain(7.0) - 0.5).abs() < 1e-12);
        assert_eq!(o.distance_gain(50.0), 0.0);
        o.distance_model = DistanceModel::Exponential;
        o.rolloff = 2.0;
        assert!((o.distance_gain(4.0) - 0.25).abs() < 1e-12);
    }

    #[test]
    fn options_are_kept_to_what_the_browser_accepts() {
        let o = SpatialOptions { ref_distance: -1.0, max_distance: f64::NAN, rolloff: 5.0, distance_model: DistanceModel::Linear, cone_outer_gain: 2.0, ..SpatialOptions::default() }.checked();
        assert!(o.ref_distance > 0.0);
        assert_eq!(o.max_distance, 10_000.0);
        assert_eq!(o.rolloff, 1.0);
        assert_eq!(o.cone_outer_gain, 1.0);
    }

    #[test]
    fn a_listener_is_squared_up_and_bad_directions_are_refused() {
        let l = Listener { position: [1.0, 2.0, 3.0], forward: [0.0, 0.0, -5.0], up: [0.0, 2.0, 1.0] }.checked().unwrap();
        assert_eq!(l.forward, [0.0, 0.0, -1.0]);
        assert!((l.up[1] - 1.0).abs() < 1e-12 && l.up[2].abs() < 1e-12);
        assert!(Listener { forward: [0.0; 3], ..Listener::default() }.checked().is_none());
        assert!(Listener { up: [0.0, 0.0, 1.0], ..Listener::default() }.checked().is_none(), "up along forward");
        let camera = Listener::looking_at([0.0, 0.0, 5.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_eq!(camera.checked().unwrap().forward, [0.0, 0.0, -1.0]);
        assert_eq!(checked_position([f64::NAN, 1.0, f64::INFINITY]), [0.0, 1.0, 0.0]);
    }
}
