//! A clip's gait read from its decoded bones (`spec/character-graph.md`,
//! The walking clip, the sixty-second round): where the two lowest bones of
//! the skeleton's reference pose (one on each side of the model's x = 0,
//! the feet as the data places them, not by name) stand while the clip
//! plays, and how fast a standing one moves along the model's ground. A
//! clip played in place whose standing feet move backward along the
//! model's -Y at a steady speed carries the model forward at that speed
//! when the model walks it (`char_graph_walk_state_by_motion_v1`). Nothing
//! here reads a name.
use super::clip::{worlds, Clip, HkSkeleton};
use fo4_core::Result;

/// Samples a second of clip time is read at.
pub const SAMPLES_PER_SECOND: f64 = 60.0;
/// A foot stands while it is no higher than this above its lowest height
/// over the clip (units).
pub const STANDING_WITHIN: f64 = 2.0;
/// A run of standing samples shorter than this is not a step.
pub const STEP_SAMPLES_LEAST: usize = 4;
/// Each foot stands at least this share of the clip and at most
/// [`STANDS_MOST`] for the clip to be a gait.
pub const STANDS_LEAST: f64 = 0.2;
pub const STANDS_MOST: f64 = 0.85;
/// The standing feet's travel lies within this many degrees of the
/// model's -Y.
pub const STRAIGHT_DEGREES: f64 = 15.0;
/// The two feet's ground speeds agree within this share of their mean.
pub const FEET_AGREE: f64 = 0.25;
/// Clip seconds a run second may play (the rate the walk speed asks).
pub const RATE_LEAST: f64 = 0.5;
pub const RATE_MOST: f64 = 2.0;

/// One foot of a [`Gait`]: its bone, its lowest height, the share of the
/// clip it stands and its mean velocity on the ground while it stands
/// (model units a clip second, x and y), and its standing runs (clip
/// seconds from, to).
#[derive(Debug, Clone, PartialEq)]
pub struct Foot {
    pub bone: usize,
    pub lowest: f64,
    pub stands: f64,
    pub velocity: [f64; 2],
    pub runs: Vec<[f64; 2]>,
}

impl Foot {
    /// The ground speed this foot gives: its standing velocity's backward
    /// part (along -Y).
    pub fn speed(&self) -> f64 {
        -self.velocity[1]
    }
}

/// The two feet of a clip, its length, and whether it is a gait.
#[derive(Debug, Clone, PartialEq)]
pub struct Gait {
    pub duration: f64,
    pub feet: [Foot; 2],
}

/// The foot from its positions sampled evenly from 0 to `duration`
/// (first and last included) of a looped clip: the last sample is the
/// first's time again, so a foot standing across the clip's end stands one
/// run from before the end to after the start. Each run's velocity is
/// read over its middle half (the foot flat, neither landing nor rolling
/// off); the foot's step is its longest run ([`Foot::runs`] holds it).
pub fn foot(bone: usize, duration: f64, track: &[[f64; 3]]) -> Foot {
    let lowest = track.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let m = track.len().saturating_sub(1);
    if m < 2 {
        return Foot {
            bone,
            lowest,
            stands: 0.0,
            velocity: [0.0; 2],
            runs: Vec::new(),
        };
    }
    let dt = duration / m as f64;
    let standing: Vec<bool> = track[..m]
        .iter()
        .map(|p| p[2] <= lowest + STANDING_WITHIN)
        .collect();
    let step =
        |i: usize| -> [f64; 2] { [track[i + 1][0] - track[i][0], track[i + 1][1] - track[i][1]] };
    let stands = (0..m)
        .filter(|&i| standing[i] && standing[(i + 1) % m])
        .count() as f64
        / m as f64;
    // Runs of standing samples round the loop, from a sample after one
    // that does not stand (all of it when every sample stands).
    let begin = (0..m).find(|&i| !standing[i]);
    let order: Vec<usize> = match begin {
        Some(b) => (1..=m).map(|k| (b + k) % m).collect(),
        None => (0..m).collect(),
    };
    // The longest run is the foot's step (a foot passing low in its swing
    // makes short runs that move forward).
    let mut best: Option<(usize, usize)> = None;
    let mut k = 0;
    while k < order.len() {
        if !standing[order[k]] {
            k += 1;
            continue;
        }
        let from = k;
        while k < order.len() && standing[order[k]] {
            k += 1;
        }
        if k - from >= STEP_SAMPLES_LEAST && best.is_none_or(|(a, b)| k - from > b - a) {
            best = Some((from, k));
        }
    }
    let mut runs = Vec::new();
    let mut velocity = [0.0; 2];
    if let Some((from, to)) = best {
        let intervals = to - from - 1;
        runs.push([
            order[from] as f64 * dt,
            order[from] as f64 * dt + intervals as f64 * dt,
        ]);
        let q = intervals / 4;
        let mut moved = [0.0; 2];
        let mut stood = 0.0;
        for x in &order[from + q..from + intervals - q] {
            let d = step(*x);
            moved[0] += d[0];
            moved[1] += d[1];
            stood += dt;
        }
        if stood > 0.0 {
            velocity = [moved[0] / stood, moved[1] / stood];
        }
    }
    Foot {
        bone,
        lowest,
        stands,
        velocity,
        runs,
    }
}

impl Gait {
    /// Why the clip is not a gait, or `None`: each foot stands between
    /// [`STANDS_LEAST`] and [`STANDS_MOST`] of it, in steps, moving
    /// backward within [`STRAIGHT_DEGREES`] of -Y, the two feet's speeds
    /// within [`FEET_AGREE`] of their mean.
    pub fn refused(&self) -> Option<String> {
        for (k, f) in self.feet.iter().enumerate() {
            if !(STANDS_LEAST..=STANDS_MOST).contains(&f.stands) || f.runs.is_empty() {
                return Some(format!(
                    "foot {k} stands {:.0}% of the clip",
                    f.stands * 100.0
                ));
            }
            let back = f.speed();
            if back.is_nan()
                || back <= 0.0
                || f.velocity[0].abs() > back * STRAIGHT_DEGREES.to_radians().tan()
            {
                return Some(format!(
                    "foot {k} stands moving ({:.1}, {:.1}) a clip second, not backward along -Y",
                    f.velocity[0], f.velocity[1]
                ));
            }
        }
        let (a, b) = (self.feet[0].speed(), self.feet[1].speed());
        let mean = (a + b) / 2.0;
        ((a - b).abs() > FEET_AGREE * mean)
            .then(|| format!("the feet's ground speeds {a:.1} and {b:.1} differ"))
    }
    /// The ground speed (model units a clip second): the feet's mean.
    pub fn speed(&self) -> f64 {
        (self.feet[0].speed() + self.feet[1].speed()) / 2.0
    }
    /// Clip seconds a run second plays so the model walking `speed` units
    /// a second keeps a standing foot still on the ground.
    pub fn rate(&self, speed: f64) -> f64 {
        speed / self.speed()
    }
    /// The most a standing foot slides on the ground over one of its steps
    /// when the clip plays at `rate` and the model walks `speed` units a
    /// second straight along its +Y (units).
    pub fn slide(&self, rate: f64, speed: f64) -> f64 {
        let mut most: f64 = 0.0;
        for f in &self.feet {
            let ground = (rate * f.velocity[1] + speed).hypot(rate * f.velocity[0]);
            for r in &f.runs {
                most = most.max(ground * (r[1] - r[0]) / rate);
            }
        }
        most
    }
}

/// The lowest bone of the skeleton's reference pose on each side of x = 0
/// (more than 1 unit off it), first +x then -x.
pub fn feet(s: &HkSkeleton, file: &str) -> Result<Option<[usize; 2]>> {
    let rest = worlds(s, &s.reference, file)?;
    let lowest = |side: f64| {
        rest.iter()
            .enumerate()
            .filter(|(_, a)| a.translation[0] * side > 1.0)
            .min_by(|a, b| a.1.translation[2].total_cmp(&b.1.translation[2]))
            .map(|(i, _)| i)
    };
    Ok(lowest(1.0).zip(lowest(-1.0)).map(|(a, b)| [a, b]))
}

/// The gait of `clip` on `s` (which it must fit), or `None` when the
/// skeleton has no bone on one side.
pub fn read(clip: &Clip, s: &HkSkeleton, file: &str) -> Result<Option<Gait>> {
    let Some(bones) = feet(s, file)? else {
        return Ok(None);
    };
    let d = clip.duration();
    let n = ((d * SAMPLES_PER_SECOND).round() as usize).clamp(2, 100_000);
    let mut tracks = [Vec::with_capacity(n + 1), Vec::with_capacity(n + 1)];
    for i in 0..=n {
        let t = d * i as f64 / n as f64;
        let w = worlds(s, &clip.locals(s, t), file)?;
        for k in 0..2 {
            tracks[k].push(w[bones[k]].translation);
        }
    }
    Ok(Some(Gait {
        duration: d,
        feet: [foot(bones[0], d, &tracks[0]), foot(bones[1], d, &tracks[1])],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up stride: a foot that stands for the first half of a 1 s
    /// clip sliding back from +30 to -30 along y at height 0, then lifts
    /// 10 units and swings forward.
    fn stride(phase: f64) -> Vec<[f64; 3]> {
        (0..=60)
            .map(|i| {
                let u = (i as f64 / 60.0 + phase).rem_euclid(1.0);
                if u < 0.5 {
                    [10.0, 30.0 - 120.0 * u, 0.0]
                } else {
                    let s = (u - 0.5) * 2.0;
                    [
                        10.0,
                        -30.0 + 60.0 * s,
                        10.0 * (std::f64::consts::PI * s).sin() + 0.5,
                    ]
                }
            })
            .collect()
    }

    #[test]
    fn a_standing_foot_moving_back_gives_the_ground_speed_and_the_rate() {
        let g = Gait {
            duration: 1.0,
            feet: [foot(1, 1.0, &stride(0.0)), foot(2, 1.0, &stride(0.5))],
        };
        assert_eq!(g.refused(), None, "{g:?}");
        assert!((g.speed() - 120.0).abs() < 3.0, "{}", g.speed());
        // At 100 units a second the clip plays 100/120 of a clip second a
        // run second, and a standing foot holds still.
        let r = g.rate(100.0);
        assert!((r - 100.0 / g.speed()).abs() < 1e-12);
        assert!(g.slide(r, 100.0) < 1.0, "{}", g.slide(r, 100.0));
        // Played at rate 1 instead it slides 20 units a second of standing.
        assert!(g.slide(1.0, 100.0) > 5.0);
    }

    #[test]
    fn feet_that_stand_still_or_drift_sideways_are_no_gait() {
        let still: Vec<[f64; 3]> = (0..=60).map(|_| [10.0, 0.0, 0.0]).collect();
        let g = Gait {
            duration: 1.0,
            feet: [foot(1, 1.0, &still), foot(2, 1.0, &still)],
        };
        assert!(g.refused().is_some());
        let side: Vec<[f64; 3]> = stride(0.0).iter().map(|p| [p[1], p[0], p[2]]).collect();
        let g = Gait {
            duration: 1.0,
            feet: [foot(1, 1.0, &side), foot(2, 1.0, &stride(0.5))],
        };
        assert!(g.refused().is_some());
    }
}
