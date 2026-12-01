//! The walking world's solid shapes near a point as line segments, for a
//! window's debug view (`fo4-view --debug-walk-lines`; a tool, no rule:
//! it shows what stops the walker, nothing the game draws).
//!
//! Every primitive of a [`WorldSet`] whose box comes within the radius of
//! the point, its source not hidden and not terrain: a triangle by its
//! three edges, a hull by its footprint (the convex outline of its points
//! seen from above) at its lowest and highest point with an upright at
//! each corner, a sphere or capsule by an eight-sided ring at each end and
//! uprights. Each segment carries the piece it comes from, so a window may
//! colour the world as loaded apart from the pieces the run shows or hides
//! (a held door's leaf, a platform).
use fo4_walk::world::Prim;
use fo4_walk::{World, WorldSet};

/// One segment of [`near`]: its ends and whether it comes from the
/// world as loaded (`false`: another piece of the set).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub loaded: bool,
}

/// The convex outline (counter-clockwise, no repeated end) of points seen
/// from above.
fn outline(points: &[[f64; 3]]) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = points.iter().map(|q| [q[0], q[1]]).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    if p.len() < 3 {
        return p;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f64; 2]> = Vec::with_capacity(p.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let it: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(p.iter())
        } else {
            Box::new(p.iter().rev())
        };
        for q in it {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], *q) <= 0.0
            {
                hull.pop();
            }
            hull.push(*q);
        }
        hull.pop();
    }
    hull
}

/// An upright prism's edges: the outline at `lo` and `hi`, uprights at its
/// corners.
fn prism(ring: &[[f64; 2]], lo: f64, hi: f64, loaded: bool, out: &mut Vec<Segment>) {
    let n = ring.len();
    for i in 0..n {
        let (p, q) = (ring[i], ring[(i + 1) % n]);
        if n > 1 {
            out.push(Segment {
                a: [p[0], p[1], lo],
                b: [q[0], q[1], lo],
                loaded,
            });
            out.push(Segment {
                a: [p[0], p[1], hi],
                b: [q[0], q[1], hi],
                loaded,
            });
        }
        out.push(Segment {
            a: [p[0], p[1], lo],
            b: [p[0], p[1], hi],
            loaded,
        });
    }
}

/// An eight-sided ring of `radius` about a point, seen from above.
fn ring(c: [f64; 3], radius: f64) -> Vec<[f64; 2]> {
    (0..8)
        .map(|k| {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            [c[0] + radius * a.cos(), c[1] + radius * a.sin()]
        })
        .collect()
}

/// The corners or ends of one primitive of `w`.
pub fn prim_points(w: &World, prim: &Prim) -> Vec<[f64; 3]> {
    match *prim {
        Prim::Triangle(t) => t.to_vec(),
        Prim::Sphere { center, .. } => vec![center],
        Prim::Capsule { points, .. } => points.to_vec(),
        Prim::Hull { start, count, .. } => w
            .points
            .get(start as usize..(start + count) as usize)
            .map(<[[f64; 3]]>::to_vec)
            .unwrap_or_default(),
    }
}

/// One primitive's segments.
fn segments(w: &World, prim: &Prim, loaded: bool, out: &mut Vec<Segment>) {
    match *prim {
        Prim::Triangle(t) => {
            for i in 0..3 {
                out.push(Segment {
                    a: t[i],
                    b: t[(i + 1) % 3],
                    loaded,
                });
            }
        }
        Prim::Hull { start, count, .. } => {
            let Some(pts) = w.points.get(start as usize..(start + count) as usize) else {
                return;
            };
            let lo = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
            let hi = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
            prism(&outline(pts), lo, hi, loaded, out);
        }
        Prim::Sphere { center, radius } => {
            prism(
                &ring(center, radius),
                center[2] - radius,
                center[2] + radius,
                loaded,
                out,
            );
        }
        Prim::Capsule { points, radius } => {
            let (p, q) = (points[0], points[1]);
            let lo = p[2].min(q[2]) - radius;
            let hi = p[2].max(q[2]) + radius;
            let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, 0.0];
            prism(&ring(mid, radius), lo, hi, loaded, out);
        }
    }
}

/// The segments of every primitive of `set` whose box comes within
/// `radius` of `at` (horizontally, and vertically within `radius` too),
/// its source not hidden and not terrain, at most `max` segments; `loaded`
/// names the key of the world as loaded.
pub fn near<K: Ord + Copy>(
    set: &WorldSet<K>,
    loaded: &K,
    at: [f64; 3],
    radius: f64,
    max: usize,
) -> Vec<Segment> {
    let mut out = Vec::new();
    for (k, w, _) in set.pieces() {
        let is_loaded = k == loaded;
        for e in &w.entries {
            let b = e.bounds;
            let gap = |i: usize| (b.min[i] - at[i]).max(at[i] - b.max[i]).max(0.0);
            if gap(0).hypot(gap(1)) > radius || gap(2) > radius {
                continue;
            }
            if set.is_hidden(k, e.source) {
                continue;
            }
            let Some(src) = w.sources.get(e.source as usize) else {
                continue;
            };
            if src.terrain.is_some() || src.label.as_deref() == Some("terrain") {
                continue;
            }
            segments(w, &e.prim, is_loaded, &mut out);
            if out.len() >= max {
                out.truncate(max);
                return out;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use fo4_core::Budget;

    fn cube(lo: [f64; 3], hi: [f64; 3]) -> Vec<[f64; 3]> {
        (0..8)
            .map(|k| std::array::from_fn(|i| if k & (1 << i) != 0 { hi[i] } else { lo[i] }))
            .collect()
    }

    /// A box near the point is twelve edges; one far off, one hidden and
    /// the terrain are left out; another piece's shapes are not the
    /// loaded world's.
    #[test]
    fn the_shapes_near_a_point_are_their_edges() {
        let b = Budget::new(1 << 24);
        let mut w = World::new();
        w.add_hull(&cube([0.0, 0.0, 0.0], [10.0, 20.0, 30.0]), 0.0, "a", &b)
            .unwrap();
        w.add_hull(
            &cube([900.0, 0.0, 0.0], [910.0, 20.0, 30.0]),
            0.0,
            "far",
            &b,
        )
        .unwrap();
        w.add_hull(&cube([0.0, 50.0, 0.0], [10.0, 60.0, 30.0]), 0.0, "hid", &b)
            .unwrap();
        w.add_triangles(
            &[[[-50.0, -50.0, 0.0], [50.0, -50.0, 0.0], [0.0, 50.0, 0.0]]],
            "terrain",
            &b,
        )
        .unwrap();
        let mut d = World::new();
        d.add_triangles(
            &[[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 5.0, 9.0]]],
            "leaf",
            &b,
        )
        .unwrap();
        let mut set: WorldSet<u8> = WorldSet::new();
        set.insert(0, w).unwrap();
        set.insert(1, d).unwrap();
        set.set_hidden(&0, 2, true);
        let got = near(&set, &0, [5.0, 5.0, 10.0], 200.0, 1000);
        assert_eq!(got.len(), 12 + 3);
        assert_eq!(got.iter().filter(|s| s.loaded).count(), 12);
        // Every edge of the box lies on its faces.
        for s in got.iter().filter(|s| s.loaded) {
            for p in [s.a, s.b] {
                assert!([0.0, 10.0].contains(&p[0]) && [0.0, 20.0].contains(&p[1]));
                assert!([0.0, 30.0].contains(&p[2]));
            }
        }
        assert_eq!(near(&set, &0, [5.0, 5.0, 10.0], 200.0, 5).len(), 5);
        set.set_hidden(&1, 0, true);
        assert_eq!(near(&set, &0, [5.0, 5.0, 10.0], 200.0, 1000).len(), 12);
    }
}
