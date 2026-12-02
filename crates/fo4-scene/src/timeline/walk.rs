//! Walks between a run timeline's places (the sixty-first round, M4's
//! second step; `spec/timeline.md`, Walking between places): an `actor`
//! line that puts an actor somewhere other than where its line before put
//! it, in the same space, is a move ([`Move`]); under
//! `timeline_move_walks_navmesh_v1` the actor walks from the place before
//! to the new one along a way the caller finds over the stored navigation
//! meshes, from the move's second, at the stated speed of
//! `actor_walk_speed_stated_v1` ([`Walk`]); under
//! `timeline_actor_faces_way_v1` it faces along the way while it walks and
//! takes the facing the cast gives its new place once there
//! ([`heading_along`]). Where no way is found the actor jumps as before.
//! Drawing only: nothing here reaches the run, which places the actor at
//! the move's second whatever is drawn.
use super::{norm, Spot, Timeline, What};
use fo4_plugin::FormKey;

/// Two places nearer than this (game units, in all three axes together)
/// are the same place: a line that repeats the place before is no move.
pub const SAME_PLACE: f64 = 1.0;

/// A move of an actor between two places of one space: the second of the
/// `actor` line that made it, the place before and the new place.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub reference: FormKey,
    pub t: f64,
    pub space: FormKey,
    pub from: [f64; 3],
    pub to: [f64; 3],
}

/// Why an actor's change of place stays a jump before any way is looked
/// for ([`moves`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Jump {
    /// The place before or the new place is open (`-`).
    Open,
    /// The new place is in another space than the place before.
    OtherSpace,
}

impl Jump {
    pub fn words(self) -> &'static str {
        match self {
            Jump::Open => "a place open",
            Jump::OtherSpace => "another space",
        }
    }
}

/// One change of an actor's place in a timeline ([`moves`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Move(Move),
    Jump {
        reference: FormKey,
        t: f64,
        why: Jump,
    },
}

impl Change {
    pub fn t(&self) -> f64 {
        match self {
            Change::Move(m) => m.t,
            Change::Jump { t, .. } => *t,
        }
    }
    pub fn reference(&self) -> &FormKey {
        match self {
            Change::Move(m) => &m.reference,
            Change::Jump { reference, .. } => reference,
        }
    }
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt() < SAME_PLACE
}

/// Every change of an actor's place in `timeline`, in its order: an
/// `actor` line whose place differs from the place the actor's line before
/// gave (a line repeating it is none; an actor's first line is its start,
/// none either).
pub fn moves(timeline: &Timeline) -> Vec<Change> {
    let mut last: std::collections::BTreeMap<FormKey, Spot> = std::collections::BTreeMap::new();
    let mut out = Vec::new();
    for e in &timeline.events {
        let What::Actor { reference, at, .. } = &e.what else {
            continue;
        };
        let k = norm(reference);
        let before = last.insert(k.clone(), at.clone());
        let Some(before) = before else {
            continue;
        };
        let change = match (&before, at) {
            (Spot::At { space: s0, pos: p0 }, Spot::At { space: s1, pos: p1 }) => {
                if norm(s0) != norm(s1) {
                    Some(Change::Jump {
                        reference: k,
                        t: e.t,
                        why: Jump::OtherSpace,
                    })
                } else if same(*p0, *p1) {
                    None
                } else {
                    Some(Change::Move(Move {
                        reference: k,
                        t: e.t,
                        space: norm(s1),
                        from: *p0,
                        to: *p1,
                    }))
                }
            }
            (Spot::Open(_), Spot::Open(_)) => None,
            _ => Some(Change::Jump {
                reference: k,
                t: e.t,
                why: Jump::Open,
            }),
        };
        out.extend(change);
    }
    out
}

/// The last change of actor `reference`'s place at or before `second`.
pub fn last_change(timeline: &Timeline, reference: &FormKey, second: f64) -> Option<Change> {
    let k = norm(reference);
    moves(timeline)
        .into_iter()
        .rev()
        .find(|c| c.t() <= second && *c.reference() == k)
}

/// The placement rotation about the vertical axis (radians, the
/// convention `crate::transform::Transform::euler` reads: a model point on
/// +Y lands on (sin z, cos z)) that turns a model's +Y axis along the
/// ground direction `d`; `None` for a direction of no length. That a
/// character's model faces its +Y axis is part of
/// `timeline_actor_faces_way_v1`, not measured.
pub fn heading_along(d: [f64; 2]) -> Option<f32> {
    let l = d[0].hypot(d[1]);
    (l > 1e-9 && l.is_finite()).then(|| d[0].atan2(d[1]) as f32)
}

/// A walk along a way ([`Move`] with the way the caller found): from
/// `start` (a second of the run) at `speed` units a second along `points`.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    pub start: f64,
    pub points: Vec<[f64; 3]>,
    /// The way's length (units, in three dimensions along its points).
    pub length: f64,
    pub speed: f64,
}

/// Where a walk puts its actor at a second ([`Walk::at`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkAt {
    pub pos: [f64; 3],
    /// Along the way's piece the actor is on ([`heading_along`]), `None`
    /// once arrived or before it starts.
    pub heading: Option<f32>,
    /// The units walked.
    pub walked: f64,
    pub arrived: bool,
}

impl Walk {
    /// A walk over `points` (at least two, finite) at a finite positive
    /// `speed`; `None` otherwise.
    pub fn new(start: f64, points: Vec<[f64; 3]>, speed: f64) -> Option<Self> {
        if points.len() < 2
            || !(speed.is_finite() && speed > 0.0)
            || !start.is_finite()
            || points.iter().flatten().any(|v| !v.is_finite())
        {
            return None;
        }
        let length = points
            .windows(2)
            .map(|w| {
                (0..3)
                    .map(|i| (w[1][i] - w[0][i]).powi(2))
                    .sum::<f64>()
                    .sqrt()
            })
            .sum();
        Some(Walk {
            start,
            points,
            length,
            speed,
        })
    }
    /// The walk's seconds.
    pub fn seconds(&self) -> f64 {
        self.length / self.speed
    }
    /// The second it arrives.
    pub fn end(&self) -> f64 {
        self.start + self.seconds()
    }
    /// Where the actor is at `second`: at the way's first point before
    /// the start, at its last once arrived, else `(second - start) * speed`
    /// units along it, facing along the piece it is on.
    pub fn at(&self, second: f64) -> WalkAt {
        let first = self.points[0];
        let last = self.points[self.points.len() - 1];
        if second.is_nan() || second <= self.start {
            return WalkAt {
                pos: first,
                heading: None,
                walked: 0.0,
                arrived: false,
            };
        }
        let mut left = (second - self.start) * self.speed;
        let walked = left.min(self.length);
        for w in self.points.windows(2) {
            let d: [f64; 3] = std::array::from_fn(|i| w[1][i] - w[0][i]);
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if l <= 0.0 {
                continue;
            }
            if left < l {
                let f = left / l;
                return WalkAt {
                    pos: std::array::from_fn(|i| w[0][i] + f * d[i]),
                    heading: heading_along([d[0], d[1]]),
                    walked,
                    arrived: false,
                };
            }
            left -= l;
        }
        WalkAt {
            pos: last,
            heading: None,
            walked,
            arrived: true,
        }
    }
}

/// Points along `points` no more than `step` units apart on the ground
/// (each piece cut evenly; the given points kept), for the way's ground
/// read under it.
pub fn densify(points: &[[f64; 3]], step: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    if !(step.is_finite() && step > 0.0) {
        return points.to_vec();
    }
    for w in points.windows(2) {
        let g = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let n = (g / step).ceil().clamp(1.0, 10_000.0) as usize;
        for j in 0..n {
            let f = j as f64 / n as f64;
            out.push(std::array::from_fn(|i| w[0][i] + f * (w[1][i] - w[0][i])));
        }
    }
    out.extend(points.last().copied());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Event;

    fn k(id: u32) -> FormKey {
        FormKey {
            plugin: "base.esm".into(),
            object_id: id,
        }
    }

    fn actor(t: f64, r: u32, space: u32, pos: Option<[f64; 3]>) -> Event {
        Event {
            t,
            what: What::Actor {
                reference: k(r),
                at: match pos {
                    Some(pos) => Spot::At {
                        space: k(space),
                        pos,
                    },
                    None => Spot::Open("made up".into()),
                },
                source: "made up".into(),
            },
        }
    }

    /// A made-up timeline: an actor's start, a line repeating it, a move,
    /// a move to another space, an open place; another actor's start only.
    #[test]
    fn a_change_of_place_in_one_space_is_a_move_and_the_others_jumps() {
        let tl = Timeline {
            events: vec![
                actor(0.0, 1, 9, Some([0.0, 0.0, 0.0])),
                actor(0.0, 2, 9, Some([5.0, 5.0, 0.0])),
                actor(10.0, 1, 9, Some([0.0, 0.0, 0.5])),
                actor(20.0, 1, 9, Some([300.0, 400.0, 0.0])),
                actor(30.0, 1, 8, Some([300.0, 400.0, 0.0])),
                actor(40.0, 1, 8, None),
            ],
            ..Timeline::default()
        };
        let m = moves(&tl);
        assert_eq!(m.len(), 3, "{m:?}");
        assert_eq!(
            m[0],
            Change::Move(Move {
                reference: k(1),
                t: 20.0,
                space: k(9),
                from: [0.0, 0.0, 0.5],
                to: [300.0, 400.0, 0.0],
            })
        );
        assert!(matches!(m[1], Change::Jump { why: Jump::OtherSpace, t, .. } if t == 30.0));
        assert!(matches!(
            m[2],
            Change::Jump {
                why: Jump::Open,
                ..
            }
        ));
        assert_eq!(last_change(&tl, &k(1), 25.0), Some(m[0].clone()));
        assert_eq!(last_change(&tl, &k(1), 15.0), None);
        assert_eq!(last_change(&tl, &k(2), 100.0), None);
    }

    /// A walk of 500 units at 100 a second: at its first point before the
    /// start, along the way after, facing along the piece it is on, at the
    /// last point once arrived after 5 seconds.
    #[test]
    fn a_walk_goes_along_its_way_at_its_speed_and_faces_along_it() {
        let w = Walk::new(
            10.0,
            vec![[0.0, 0.0, 0.0], [300.0, 0.0, 0.0], [300.0, 200.0, 0.0]],
            100.0,
        )
        .unwrap();
        assert_eq!(w.length, 500.0);
        assert_eq!(w.seconds(), 5.0);
        assert_eq!(w.at(5.0).pos, [0.0, 0.0, 0.0]);
        let a = w.at(12.0);
        assert_eq!(a.pos, [200.0, 0.0, 0.0]);
        assert!(!a.arrived);
        // Along +X: a model's +Y turned to +X is a quarter turn.
        let h = a.heading.unwrap();
        assert!((h - std::f32::consts::FRAC_PI_2).abs() < 1e-6, "{h}");
        let b = w.at(14.0);
        assert!(
            (b.pos[1] - 100.0).abs() < 1e-9 && b.pos[0] == 300.0,
            "{b:?}"
        );
        assert!(b.heading.unwrap().abs() < 1e-6);
        let c = w.at(15.5);
        assert!(c.arrived && c.pos == [300.0, 200.0, 0.0] && c.heading.is_none());
        assert_eq!(Walk::new(0.0, vec![[0.0; 3]], 100.0), None);
        assert_eq!(Walk::new(0.0, vec![[0.0; 3], [1.0; 3]], 0.0), None);
    }

    /// The rotation `heading_along` gives turns a model's +Y along the
    /// direction as `Transform::euler` reads a placement.
    #[test]
    fn the_heading_turns_a_model_s_forward_along_the_way() {
        for d in [[1.0, 0.0], [0.0, 1.0], [-1.0, -1.0], [0.3, -0.8]] {
            let z = heading_along(d).unwrap();
            let t = crate::transform::Transform::euler([0.0, 0.0, 0.0, 0.0, 0.0, z], 1.0).unwrap();
            let f = t.apply([0.0, 1.0, 0.0]);
            let l = d[0].hypot(d[1]);
            assert!(
                (f[0] - d[0] / l).abs() < 1e-6 && (f[1] - d[1] / l).abs() < 1e-6,
                "{d:?} {f:?}"
            );
        }
        assert_eq!(heading_along([0.0, 0.0]), None);
    }

    #[test]
    fn densified_points_are_a_step_apart_at_most() {
        let p = densify(&[[0.0, 0.0, 0.0], [100.0, 0.0, 10.0]], 32.0);
        assert_eq!(p.len(), 5);
        assert_eq!(p[2], [50.0, 0.0, 5.0]);
        assert_eq!(p[4], [100.0, 0.0, 10.0]);
    }
}
