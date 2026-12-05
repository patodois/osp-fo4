//! The way to the objective over the navigation meshes the records store,
//! for a viewer's aid (`--play-objective-route`; `spec/play.md`, On
//! screen): the stored meshes of the cells between the walker and the
//! point the objective aid gives ([`crate::objective::aim`]): in a
//! worldspace the exterior cells of every grid square the two points span,
//! widened by [`MARGIN`] squares (by [`WIDE_MARGIN`] when that finds no
//! way); in an interior cell that cell's meshes. They are joined by
//! `fo4_nav::NavGraph` across their neighbour words and their kind-0 edge
//! links, the walker's feet and the aimed point are each put on the
//! nearest triangle within [`SNAP_REACH`] on the ground and [`SNAP_RISE`]
//! in height, and the way is that graph's search (`nav_path_search_v1`,
//! this project's own). The line's next turn is the way's first corner not
//! yet reached ([`next_turn`]). That an actor walks where the stored
//! meshes say and that the way the game would mark follows them are the
//! pending rule `play_objective_route_navmesh_v1`; nothing here reaches the
//! run. The search runs on a thread of its own ([`Router`]), with records
//! of its own opened from the run's manifest, the build-ahead thread's
//! pattern ([`crate::ahead`]): a request is sent, an owned answer comes
//! back, the newest request is the one built.
use fo4_core::{Budget, Manifest};
use fo4_nav::{NavGraph, Navmesh, NavmeshRecord, NodeId};
use fo4_plugin::{
    typed::{CellKind, Store},
    FormKey,
};
use fo4_scene::timeline::norm;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Grid squares added on every side of the squares the walker and the
/// aimed point span.
pub const MARGIN: i32 = 2;
/// The margin of the second search when the first finds no way.
pub const WIDE_MARGIN: i32 = 5;
/// The most exterior cells one search reads.
pub const MAX_CELLS: usize = 900;
/// How far on the ground a point may lie from a triangle to be put on it.
pub const SNAP_REACH: f64 = 400.0;
/// How far above or below a triangle a point may lie to be put on it.
pub const SNAP_RISE: f64 = 200.0;
/// The aimed point's reach and rise: a door or a target may stand off the
/// meshes (a door in its wall, a person on furniture); the way then ends
/// at the meshes' nearest point to it.
pub const GOAL_REACH: f64 = 800.0;
pub const GOAL_RISE: f64 = 400.0;
/// A corner nearer than this on the ground counts as reached.
pub const ARRIVE: f64 = 64.0;
/// The edge-link kind word the way crosses (`spec/navmesh.md`: kind 0
/// joins touching edges of neighbouring meshes; what kinds 1 and 2 mean
/// to an actor is open).
pub const LINK_KIND: u32 = 0;

/// One stored navigation mesh: the winning record's key, the plugin it was
/// read from (its FormIDs are local to that plugin's masters) and the mesh.
pub struct Mesh {
    pub key: FormKey,
    pub plugin: usize,
    pub mesh: Navmesh,
}

/// The live navigation meshes of a cell (its `NAVM` children), winning
/// records only.
pub fn cell_meshes(store: &Store, cell: &FormKey, b: &Budget) -> Result<Vec<Mesh>, String> {
    let ch = store
        .children(cell, &b.child())
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for kid in ch.excluded.iter().filter(|k| k.signature == *b"NAVM") {
        let rb = b.child();
        let Some((r, plugin)) = store
            .raw_with_plugin(&kid.key, &rb)
            .map_err(|e| e.to_string())?
        else {
            continue;
        };
        let n = NavmeshRecord::decode(&r, &rb).map_err(|e| e.to_string())?;
        out.push(Mesh {
            key: kid.key.clone(),
            plugin,
            mesh: n.mesh,
        });
    }
    Ok(out)
}

/// The exterior cells of world `world` by grid square (a square two cells
/// claim is left out).
pub fn world_cells(store: &Store, world: &FormKey, b: &Budget) -> BTreeMap<[i32; 2], FormKey> {
    let mut out: BTreeMap<[i32; 2], Option<FormKey>> = BTreeMap::new();
    let world = norm(world);
    for key in store.cells() {
        if store.kind(&key) != Some(CellKind::Exterior)
            || store.world(&key).map(|w| norm(&w)) != Some(world.clone())
        {
            continue;
        }
        let Ok(Some(g)) = fo4_scene::grid::grid_of(store, &key, &b.child()) else {
            continue;
        };
        out.entry(g).and_modify(|c| *c = None).or_insert(Some(key));
    }
    out.into_iter()
        .filter_map(|(g, c)| c.map(|c| (g, c)))
        .collect()
}

/// The grid squares the points `a` and `b` span, widened by `margin` on
/// every side, row by row.
pub fn squares_between(a: [f64; 3], b: [f64; 3], margin: i32) -> Vec<[i32; 2]> {
    let (sa, sb) = (fo4_scene::grid::square_of(a), fo4_scene::grid::square_of(b));
    let lo = [sa[0].min(sb[0]) - margin, sa[1].min(sb[1]) - margin];
    let hi = [sa[0].max(sb[0]) + margin, sa[1].max(sb[1]) + margin];
    let mut out = Vec::new();
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            out.push([x, y]);
        }
    }
    out
}

/// The point of the segment `a`-`b` nearest to `p` on the ground and the
/// segment's parameter there.
fn nearest_on_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> ([f64; 3], f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ([a[0] + t * dx, a[1] + t * dy, a[2] + t * (b[2] - a[2])], t)
}

fn ground(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where point `p` is put on the meshes: the triangle whose footprint
/// holds it with the plane nearest in height, else the triangle nearest on
/// the ground within [`SNAP_REACH`]; either within [`SNAP_RISE`] in height.
/// Returns the triangle and the point on it.
pub fn snap(meshes: &[&Navmesh], p: [f64; 3]) -> Option<(NodeId, [f64; 3])> {
    snap_within(meshes, p, SNAP_REACH, SNAP_RISE)
}

/// How far below the walker's feet (units) the meshes may be put for its
/// start before any triangle no lower than that within [`SNAP_REACH`] is
/// taken instead ([`snap_feet`]).
pub const SNAP_BELOW: f64 = 64.0;

/// Where the walker's feet are put on the meshes (a viewer's policy since
/// the forty-eighth round: on the large wooden deck's approach the feet
/// were put on a triangle 149 units below them, under the deck, and the
/// way went down there): [`snap`] among the triangles no more than
/// [`SNAP_BELOW`] below the feet, else [`snap`] as it is.
pub fn snap_feet(meshes: &[&Navmesh], p: [f64; 3]) -> Option<(NodeId, [f64; 3])> {
    snap_level(meshes, p, SNAP_REACH, SNAP_RISE, SNAP_BELOW).or_else(|| snap(meshes, p))
}

/// [`snap`] with the reach and rise given.
pub fn snap_within(
    meshes: &[&Navmesh],
    p: [f64; 3],
    reach: f64,
    rise_most: f64,
) -> Option<(NodeId, [f64; 3])> {
    snap_level(meshes, p, reach, rise_most, rise_most)
}

/// [`snap_within`] with the most a triangle may lie below `p` given apart
/// (`below_most`).
pub fn snap_level(
    meshes: &[&Navmesh],
    p: [f64; 3],
    reach: f64,
    rise_most: f64,
    below_most: f64,
) -> Option<(NodeId, [f64; 3])> {
    let mut best: Option<(f64, NodeId, [f64; 3])> = None;
    for (mi, m) in meshes.iter().enumerate() {
        for t in 0..m.triangles.len() {
            let Some(c) = m.corners(t) else { continue };
            let c64 = c.map(|v| v.map(f64::from));
            let lo = c64.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
            let hi = c64.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max);
            let ly = c64.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
            let hy = c64.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max);
            if p[0] < lo - reach || p[0] > hi + reach || p[1] < ly - reach || p[1] > hy + reach {
                continue;
            }
            let (on, h) = match fo4_nav::path::height_in(&c, p[0], p[1]) {
                Some(z) => ([p[0], p[1], z], 0.0),
                None => {
                    let mut near = (c64[0], f64::INFINITY);
                    for e in 0..3 {
                        let (q, _) = nearest_on_segment(p, c64[e], c64[(e + 1) % 3]);
                        let d = ground(p, q);
                        if d < near.1 {
                            near = (q, d);
                        }
                    }
                    near
                }
            };
            let rise = (on[2] - p[2]).abs();
            if h > reach || rise > rise_most || p[2] - on[2] > below_most {
                continue;
            }
            let score = h + rise;
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((
                    score,
                    NodeId {
                        mesh: mi as u32,
                        triangle: t as u16,
                    },
                    on,
                ));
            }
        }
    }
    best.map(|(_, n, on)| (n, on))
}

/// A way found: start (the walker put on the meshes), corners, the aimed
/// point put on them; its length; what the search read.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub points: Vec<[f64; 3]>,
    pub length: f64,
    pub cells: usize,
    pub meshes: usize,
    pub triangles: usize,
    pub expanded: u64,
    /// How far the walker and the aimed point were put to reach the
    /// meshes, on the ground.
    pub snapped: [f64; 2],
    /// Where the way crosses triangles that read as water ([`WATER_BIT`]):
    /// each run of such triangles along its corridor as where the way
    /// enters it and where it leaves it (the middles of the crossed edges,
    /// or the way's ends); empty for a way found otherwise.
    pub crossings: Vec<[[f64; 3]; 2]>,
    /// Where the walkable ground along the way is narrow with a drop on
    /// both sides (`crate::walker::Walker::narrows`, looked for by the
    /// caller once the way is shown; since the forty-sixth round): each
    /// stretch as where it begins and ends along the way; empty until
    /// looked.
    pub narrows: Vec<[[f64; 3]; 2]>,
    /// Each narrow stretch's half width at its entry, across the way
    /// (`crate::walker::Walker::narrow_half_width`; since the
    /// forty-seventh round), in the order of [`Way::narrows`]; empty until
    /// looked, a stretch without one not lined up.
    pub narrow_half: Vec<f64>,
}

/// The way from `from` to `to` over `meshes` (`resolve` maps an edge
/// link's stored navmesh FormID, read from mesh `i`, to a mesh index);
/// `wet` and `off_road` as [`way_weighed_roads`] takes them.
#[allow(clippy::too_many_arguments)]
pub fn way_over(
    meshes: &[&Mesh],
    store: &Store,
    from: [f64; 3],
    to: [f64; 3],
    avoid: &[[f64; 3]],
    wet: f64,
    off_road: f64,
    b: &Budget,
) -> Result<Way, String> {
    let index: HashMap<FormKey, usize> = meshes
        .iter()
        .enumerate()
        .map(|(i, m)| (norm(&m.key), i))
        .collect();
    let resolve = |mi: usize, id: u32| {
        let m = meshes[mi];
        let k = store
            .order()
            .remap(m.plugin, id, &m.key.plugin, 0)
            .ok()
            .flatten()?;
        index.get(&norm(&k)).copied()
    };
    way_weighed_roads(
        meshes.iter().map(|m| &m.mesh).collect(),
        resolve,
        from,
        to,
        avoid,
        wet,
        off_road,
        b,
    )
}

/// [`way_over`] on bare meshes with the caller's link resolution.
pub fn way_with(
    meshes: Vec<&Navmesh>,
    resolve: impl Fn(usize, u32) -> Option<usize>,
    from: [f64; 3],
    to: [f64; 3],
    avoid: &[[f64; 3]],
    b: &Budget,
) -> Result<Way, String> {
    way_weighed(meshes, resolve, from, to, avoid, 1.0, b)
}

/// [`way_with`] where a triangle that reads as water ([`WATER_BIT`])
/// costs `wet` times a dry one.
pub fn way_weighed(
    meshes: Vec<&Navmesh>,
    resolve: impl Fn(usize, u32) -> Option<usize>,
    from: [f64; 3],
    to: [f64; 3],
    avoid: &[[f64; 3]],
    wet: f64,
    b: &Budget,
) -> Result<Way, String> {
    way_weighed_roads(meshes, resolve, from, to, avoid, wet, 1.0, b)
}

/// [`way_weighed`] where a triangle that does not read as a road
/// ([`ROAD_BIT`]) costs `off_road` times one that does (1: no road read).
#[allow(clippy::too_many_arguments)]
pub fn way_weighed_roads(
    meshes: Vec<&Navmesh>,
    resolve: impl Fn(usize, u32) -> Option<usize>,
    from: [f64; 3],
    to: [f64; 3],
    avoid: &[[f64; 3]],
    wet: f64,
    off_road: f64,
    b: &Budget,
) -> Result<Way, String> {
    let triangles = meshes.iter().map(|m| m.triangles.len()).sum();
    let n = meshes.len();
    let (s, start) = snap_feet(&meshes, from).ok_or("the walker stands on no stored mesh")?;
    let (g, goal) = snap_within(&meshes, to, GOAL_REACH, GOAL_RISE)
        .ok_or("the aimed point is on no stored mesh")?;
    let graph =
        NavGraph::build(meshes, resolve, |k| k == LINK_KIND, b).map_err(|e| e.to_string())?;
    // The triangles about the walker stay: a place refused where the
    // walker stands must not cut it off from every way.
    let about_start = [start];
    let weight = |avoid: &[[f64; 3]], n: NodeId| {
        let m = graph.meshes()[n.mesh as usize];
        let t = usize::from(n.triangle);
        // A refused place at the walker's own feet (held there): of the
        // triangles about the start only the walker's own and those whose
        // centre does not lie toward the place are kept, so the way leaves
        // by another side than through it (since the forty-third round;
        // kept whole, the triangles about the start let every way out
        // through the place the walker was held at).
        let kept = n == s
            || (near_within(m, t, &about_start, START_KEPT)
                && m.corners(t).is_some_and(|c| {
                    let cx = (f64::from(c[0][0]) + f64::from(c[1][0]) + f64::from(c[2][0])) / 3.0;
                    let cy = (f64::from(c[0][1]) + f64::from(c[1][1]) + f64::from(c[2][1])) / 3.0;
                    !avoid.iter().any(|p| {
                        ground(*p, start) <= START_KEPT
                            && (p[2] - start[2]).abs() <= SNAP_RISE
                            && (cx - start[0]) * (p[0] - start[0])
                                + (cy - start[1]) * (p[1] - start[1])
                                > 0.0
                    })
                }));
        if !avoid.is_empty() && near_avoided(m, t, avoid) && !kept {
            return None;
        }
        let tri = m.triangles.get(t);
        let water = tri.is_some_and(|x| x.flags[0] & WATER_BIT != 0);
        let road = tri.is_some_and(|x| x.flags[0] & ROAD_BIT != 0);
        // A triangle with an open edge lies at the meshes' border (a wall,
        // a hole's rim): weighed a little more, so that of two ways of one
        // length the one with room either side is taken.
        let border = tri.is_some_and(|x| x.edges.contains(&-1));
        Some(
            if water { wet } else { 1.0 }
                * if road { 1.0 } else { off_road.max(1.0) }
                * if border { BORDER_WEIGHT } else { 1.0 },
        )
    };
    let search = |avoid: &[[f64; 3]]| {
        graph.find_path_between_with(s, start, g, goal, b, &|n| weight(avoid, n))
    };
    // No way round the refused places: round the newer of them (the
    // oldest left out first, half at a time; the newest are the request's
    // own), at last the way as the meshes give it.
    let c = search(avoid)
        .or_else(|e| {
            let mut from = avoid.len() / 2;
            let mut last = Err(e);
            while from < avoid.len() {
                last = search(&avoid[from..]);
                if last.is_ok() {
                    return last;
                }
                from += (avoid.len() - from).div_ceil(2);
            }
            if avoid.is_empty() {
                last
            } else {
                search(&[])
            }
        })
        .map_err(|e| match e {
            fo4_nav::PathError::NoPath { .. } => "no stored way joins them".to_string(),
            other => format!("{other:?}"),
        })?;
    let crossings = {
        let wet = |n: &NodeId| {
            graph.meshes()[n.mesh as usize]
                .triangles
                .get(usize::from(n.triangle))
                .is_some_and(|x| x.flags[0] & WATER_BIT != 0)
        };
        let mid = |i: usize| {
            let [l, r] = c.portals[i];
            [
                (l[0] + r[0]) / 2.0,
                (l[1] + r[1]) / 2.0,
                (l[2] + r[2]) / 2.0,
            ]
        };
        let (first, last) = (c.points[0], c.points[c.points.len() - 1]);
        let mut out = Vec::new();
        let mut entered: Option<[f64; 3]> = None;
        for (i, n) in c.nodes.iter().enumerate() {
            match (wet(n), entered) {
                (true, None) => entered = Some(if i == 0 { first } else { mid(i - 1) }),
                (false, Some(e)) => {
                    out.push([e, mid(i - 1)]);
                    entered = None;
                }
                _ => {}
            }
        }
        if let Some(e) = entered {
            out.push([e, last]);
        }
        out
    };
    let mut points = c.points;
    clear_corners(&mut points, &c.portals, CLEARANCE);
    let length = points
        .windows(2)
        .map(|w| {
            ((w[1][0] - w[0][0]).powi(2)
                + (w[1][1] - w[0][1]).powi(2)
                + (w[1][2] - w[0][2]).powi(2))
            .sqrt()
        })
        .sum();
    Ok(Way {
        points,
        length,
        cells: 0,
        meshes: n,
        triangles,
        expanded: c.expanded,
        snapped: [ground(from, start), ground(to, goal)],
        crossings,
        narrows: Vec::new(),
        narrow_half: Vec::new(),
    })
}

/// What the way's search weighs a triangle with an open edge (the meshes'
/// border: a wall's foot, a hole's rim) against one inside (a viewer's
/// policy since the thirty-eighth round): of two ways about as long, the
/// one away from the border.
pub const BORDER_WEIGHT: f64 = 1.25;

/// How far a corner of the way is moved off the meshes' edge it turns
/// round (game units on the ground), at most half the crossing edge: the
/// funnel's corners lie on the edge of a hole or a wall's border, where a
/// solid's collision can reach past the meshes (the 34th A's walk along
/// the way held against a street post at such a corner).
pub const CLEARANCE: f64 = 64.0;

/// Moves each corner of `points` (not the ends) that lies on an end of
/// one or more of the corridor's `portals` toward the portals' other ends
/// (the mean of the unit directions), by `clearance` or half the shortest
/// of those portals, whichever is less.
pub fn clear_corners(points: &mut [[f64; 3]], portals: &[[[f64; 3]; 2]], clearance: f64) {
    let n = points.len();
    if n < 3 {
        return;
    }
    for p in points[1..n - 1].iter_mut() {
        let mut dir = [0.0f64; 2];
        let mut most = f64::INFINITY;
        for [a, b] in portals {
            for (on, other) in [(a, b), (b, a)] {
                if (on[0] - p[0]).abs() < 1e-6 && (on[1] - p[1]).abs() < 1e-6 {
                    let (dx, dy) = (other[0] - on[0], other[1] - on[1]);
                    let len = dx.hypot(dy);
                    if len > 0.0 {
                        dir[0] += dx / len;
                        dir[1] += dy / len;
                        most = most.min(len / 2.0);
                    }
                }
            }
        }
        let dl = dir[0].hypot(dir[1]);
        if dl > 1e-9 && most.is_finite() {
            let k = clearance.min(most) / dl;
            p[0] += dir[0] * k;
            p[1] += dir[1] * k;
        }
    }
}

/// The next turn of a way for feet `feet`: the first corner after the
/// way's segment nearest to the feet that is not within [`ARRIVE`] of
/// them (the aimed point at the latest), corners whose leg on is shorter
/// than [`FOLD_LEG`] folded into the one after while each folded corner
/// lies within [`FOLD_OFF`] of the straight line from the feet to it;
/// whether it is the way's end, and the way left from the feet (to that
/// corner and on along the way).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub at: [f64; 3],
    pub last: bool,
    pub left: f64,
}

pub fn next_turn(points: &[[f64; 3]], feet: [f64; 3]) -> Option<Turn> {
    next_turn_with(points, feet, true)
}

/// [`next_turn`], with short legs folded or not (`fold`; not: round 40's
/// turns, for a comparison).
pub fn next_turn_with(points: &[[f64; 3]], feet: [f64; 3], fold: bool) -> Option<Turn> {
    next_turn_folding(points, feet, fold, fold)
}

/// The corners of the way `points` a person is told of: the way's ends
/// and the corners its simplification within [`FOLD_OFF`] keeps (each
/// stretch between two kept corners replaced by the straight line between
/// them while no corner of it lies farther than [`FOLD_OFF`] off that line,
/// else split at the farthest; a viewer's policy since the forty-third
/// round: the 41st F's way up the hill was corners a few hundred units
/// apart, each bending a little, said `bear left` and `bear right` by
/// turns, while a person walking straight on passes within a few steps of
/// each). The corners kept are the way's own, so they stay the same as
/// the walker walks along one way.
pub fn turns(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let mut far = (0.0, a);
        for i in a + 1..b {
            let (q, _) = nearest_on_segment(points[i], points[a], points[b]);
            let d = ground(points[i], q);
            if d > far.0 {
                far = (d, i);
            }
        }
        if far.0 > FOLD_OFF {
            keep[far.1] = true;
            stack.push((a, far.1));
            stack.push((far.1, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// [`next_turn_with`], where `bend_folds` names the turns of the way's
/// simplification ([`turns`]) instead of every corner. `false`: round
/// 42's turns, for a comparison.
pub fn next_turn_folding(
    points: &[[f64; 3]],
    feet: [f64; 3],
    fold: bool,
    bend_folds: bool,
) -> Option<Turn> {
    if bend_folds {
        // The turn of the simplified way, the way left counted along the
        // way itself from that corner.
        let mut t = turn_on(&turns(points), feet, fold, TURN_REACHED)?;
        if let Some(k) = points.iter().position(|p| *p == t.at) {
            t.left = ground(feet, t.at)
                + points[k..]
                    .windows(2)
                    .map(|w| ground(w[0], w[1]))
                    .sum::<f64>();
        }
        return Some(t);
    }
    turn_on(points, feet, fold, ARRIVE)
}

/// The index in `points` of the way's own first corner after the leg
/// nearest the feet (a later leg wins a tie, as [`next_turn`] finds it),
/// corners within [`TURN_REACHED`] of the feet counted as reached; `None`
/// for a way of fewer than two points.
pub fn first_corner(points: &[[f64; 3]], feet: [f64; 3]) -> Option<usize> {
    if points.len() < 2 {
        return None;
    }
    let mut seg = 0;
    let mut best = f64::INFINITY;
    for i in 0..points.len() - 1 {
        let (q, _) = nearest_on_segment(feet, points[i], points[i + 1]);
        let d = ground(feet, q);
        if d <= best + 1e-9 {
            best = d;
            seg = i;
        }
    }
    let mut k = seg + 1;
    while k + 1 < points.len() && ground(feet, points[k]) < TURN_REACHED {
        k += 1;
    }
    Some(k)
}

/// How near the feet (game units on the ground) a turn of the
/// simplified way ([`turns`]) counts as reached and the line names the
/// one after it (a viewer's policy since the forty-third round: the
/// headless person following the line from the fork stopped about a
/// hundred units short of or beside a turn, read the same turn again to
/// its other side, then the next one; a person that near a turn takes the
/// next one).
pub const TURN_REACHED: f64 = 128.0;

/// [`next_turn_folding`] over `points` as they are, a corner within
/// `reached` of the feet counted as reached.
fn turn_on(points: &[[f64; 3]], feet: [f64; 3], fold: bool, reached: f64) -> Option<Turn> {
    if points.len() < 2 {
        return None;
    }
    let mut seg = 0;
    let mut best = f64::INFINITY;
    for i in 0..points.len() - 1 {
        let (q, _) = nearest_on_segment(feet, points[i], points[i + 1]);
        let d = ground(feet, q);
        // A later segment wins a tie: the walker has come that far.
        if d <= best + 1e-9 {
            best = d;
            seg = i;
        }
    }
    let mut k = seg + 1;
    while k + 1 < points.len() && ground(feet, points[k]) < reached {
        k += 1;
    }
    // A corner whose leg on is shorter than a few steps is folded into
    // the next: the line names the corner after it, while the folded
    // corners stay near the straight line there.
    let first = k;
    while fold
        && k + 1 < points.len()
        && ground(points[k], points[k + 1]) < FOLD_LEG
        && (first..=k).all(|i| {
            let (q, _) = nearest_on_segment(points[i], feet, points[k + 1]);
            ground(points[i], q) <= FOLD_OFF
        })
    {
        k += 1;
    }
    let mut left = ground(feet, points[k]);
    for w in points[k..].windows(2) {
        left += ground(w[0], w[1]);
    }
    Some(Turn {
        at: points[k],
        last: k + 1 == points.len(),
        left,
    })
}

/// How far along the way `points` (game units on the ground, from its
/// first point) the nearest point of the way to `p` lies; 0 for a way of
/// fewer than two points.
pub fn place_along(points: &[[f64; 3]], p: [f64; 3]) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    let mut start = 0.0;
    for w in points.windows(2) {
        let (q, u) = nearest_on_segment(p, w[0], w[1]);
        let d = ground(p, q);
        let len = ground(w[0], w[1]);
        if d <= best.0 + 1e-9 {
            best = (d, start + u * len);
        }
        start += len;
    }
    best.1
}

/// How far along the way `points` (game units on the ground) the place
/// `to` lies from the feet `from`: from the feet's nearest point on the
/// way along it to `to`'s nearest point at or after it; the straight
/// distance when the way has fewer than two points. A held place said to a
/// person counts down as the walker walks toward it.
pub fn along(points: &[[f64; 3]], from: [f64; 3], to: [f64; 3]) -> f64 {
    if points.len() < 2 {
        return ground(from, to);
    }
    // The nearest point of the way to `p` from segment `first` on: its
    // segment, its parameter there, its distance.
    let nearest = |p: [f64; 3], first: usize| {
        let mut best = (first, 0.0, f64::INFINITY);
        for i in first..points.len() - 1 {
            let (q, u) = nearest_on_segment(p, points[i], points[i + 1]);
            let d = ground(p, q);
            if d <= best.2 + 1e-9 {
                best = (i, u, d);
            }
        }
        best
    };
    let (i, u, d0) = nearest(from, 0);
    let (j, v, _) = nearest(to, i);
    let seg = |k: usize| ground(points[k], points[k + 1]);
    let total = if j == i {
        ((v - u) * seg(i)).abs()
    } else {
        let mut t = (1.0 - u) * seg(i);
        for k in i + 1..j {
            t += seg(k);
        }
        t + v * seg(j)
    };
    d0 + total
}

/// How short a leg (game units on the ground) is folded into the next
/// turn ([`next_turn`]), and how far off the straight line from the feet
/// a folded corner may lie (a viewer's policy since the forty-first round:
/// the 39th F's way back from the fork was many short legs, each its own
/// cue, a person following it about a third of a walk's speed).
pub const FOLD_LEG: f64 = 128.0;
pub const FOLD_OFF: f64 = 64.0;

/// The places a check of the way against the walking world refused in a
/// session, per space (a viewer's policy since the forty-first round: the
/// 39th B's line led into a fenced back yard again and again, each new
/// request searching only round its own refused places): left out of
/// every later search in that space ([`Ask::avoid`]), so that a refused
/// leg is not offered again. A place held by a door is not kept (the run
/// may open it: [`refused_kept`]); nor is one the check only slid off at
/// the walker's feet (said, not searched round). At most [`Refused::KEPT`]
/// a space, the oldest first out. (Forgetting a place the walker walks
/// to was tried and left: the walker reaches the place it was held at
/// before every refusal, the fence still there.)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Refused {
    places: Vec<(FormKey, [f64; 3])>,
}

impl Refused {
    pub const KEPT: usize = 48;
    /// How near (on the ground, and within [`SNAP_RISE`] in height) a
    /// refused place counts as one already kept.
    pub const SAME: f64 = 32.0;

    /// Keeps `at` for `space`; whether it was new.
    pub fn remember(&mut self, space: &FormKey, at: [f64; 3]) -> bool {
        let k = norm(space);
        let same = |p: &[f64; 3]| ground(*p, at) <= Self::SAME && (p[2] - at[2]).abs() <= SNAP_RISE;
        if self.places.iter().any(|(s, p)| *s == k && same(p)) {
            return false;
        }
        self.places.push((k.clone(), at));
        let mine = self.places.iter().filter(|(s, _)| *s == k).count();
        if mine > Self::KEPT {
            if let Some(i) = self.places.iter().position(|(s, _)| *s == k) {
                self.places.remove(i);
            }
        }
        true
    }

    /// The places kept for `space`, oldest first.
    pub fn of(&self, space: &FormKey) -> Vec<[f64; 3]> {
        let k = norm(space);
        self.places
            .iter()
            .filter(|(s, _)| *s == k)
            .map(|x| x.1)
            .collect()
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }
}

/// Whether a place the check refused, held by the placed reference `by`
/// (none: the ground or the land's end), is kept for the session
/// ([`Refused`]): not when that reference is an actor or its base a door,
/// which move or open (the 39th B's record read again: an actor at the
/// checkpoint gate refused the way about a hundred times).
pub fn refused_kept(store: &Store, by: Option<&FormKey>) -> bool {
    let Some(k) = by else {
        return true;
    };
    let b = Budget::new(1 << 20);
    let base = fo4_vm::bind::base_of(store, k, &b).ok().flatten();
    kept_kind(store.signature(k), base.and_then(|x| store.signature(&x)))
}

/// [`refused_kept`] by record types: the reference's and its base's.
pub fn kept_kind(reference: Option<[u8; 4]>, base: Option<[u8; 4]>) -> bool {
    !matches!(reference, Some(r) if &r == b"ACHR")
        && !matches!(base, Some(x) if &x == b"DOOR" || &x == b"NPC_")
}

/// How far off the shown way (game units on the ground) the feet may be,
/// and how much shorter from the feet a newer answer must be, for the
/// shown way to stay ([`keeps_shown`]).
pub const KEEP_OFF_WAY: f64 = 96.0;
pub const KEEP_SHORTER: f64 = 128.0;

/// The ground distance from `feet` to the way `points`.
pub fn off_way(points: &[[f64; 3]], feet: [f64; 3]) -> f64 {
    match points {
        [] => f64::INFINITY,
        [p] => ground(*p, feet),
        _ => points
            .windows(2)
            .map(|w| ground(feet, nearest_on_segment(feet, w[0], w[1]).0))
            .fold(f64::INFINITY, f64::min),
    }
}

/// How far off the shown way (game units on the ground) the feet may be
/// for it to stay over a newer answer that is not shorter
/// ([`keeps_shown_far`]; a viewer's policy since the forty-sixth round:
/// along the 44th F's path the shown way gave way 21 times in 800 s with
/// the feet 96 to 1725 units off it (19 of them within 400), the newer way
/// as long or longer in 14 of them; at 3341.9 s it swung to `next turn 970
/// units to the left` from `467 units ahead` with the feet 110 units off it
/// and the newer way 153 units longer).
pub const KEEP_OFF_WAY_FAR: f64 = 400.0;

/// The shown way's rest from the feet: the feet, its next turn
/// ([`next_turn`]) and its points after that; empty when it has none.
pub fn rest_from(points: &[[f64; 3]], feet: [f64; 3]) -> Vec<[f64; 3]> {
    let Some(t) = next_turn(points, feet) else {
        return Vec::new();
    };
    let Some(k) = points.iter().position(|p| *p == t.at) else {
        return Vec::new();
    };
    let mut v = vec![feet];
    v.extend_from_slice(&points[k..]);
    v
}

/// Whether the way shown stays over a newer answer for the same aimed
/// point while the feet stand more than [`KEEP_OFF_WAY`] and at most
/// [`KEEP_OFF_WAY_FAR`] off it: the newer way from the feet not shorter
/// by more than [`KEEP_SHORTER`] than the shown one's rest (counted from
/// the feet straight to its next turn). The callers keep it then only when
/// a copy of the walker walks that rest from the feet ([`rest_from`]).
pub fn keeps_shown_far(shown: &[[f64; 3]], new: &[[f64; 3]], feet: [f64; 3]) -> bool {
    let (Some(o), Some(n)) = (next_turn(shown, feet), next_turn(new, feet)) else {
        return false;
    };
    let off = off_way(shown, feet);
    off > KEEP_OFF_WAY && off <= KEEP_OFF_WAY_FAR && n.left + KEEP_SHORTER >= o.left
}

/// Whether the way shown (`shown`) stays over a newer answer (`new`) for
/// the same aimed point, asked again only because the walker walked on (a
/// viewer's policy since the forty-first round: the 39th F's person turned
/// as `343 units to the left` said, walked on, and the way asked again from
/// there named another corner, `341 units to the right`): the feet within
/// [`KEEP_OFF_WAY`] of the shown way and the newer way from the feet not
/// shorter by more than [`KEEP_SHORTER`] than the shown one's rest.
pub fn keeps_shown(shown: &[[f64; 3]], new: &[[f64; 3]], feet: [f64; 3]) -> bool {
    let (Some(o), Some(n)) = (next_turn(shown, feet), next_turn(new, feet)) else {
        return false;
    };
    off_way(shown, feet) <= KEEP_OFF_WAY && n.left + KEEP_SHORTER >= o.left
}

/// [`keeps_shown`], and also over a newer answer the check refused
/// (`new_refused`: every way of the request held) while the feet are on
/// the shown way (a viewer's policy since the forty-first round: in the
/// headless person walk back from the fork, side cues flipped where a
/// request's ways were all refused and the best of them replaced a shown
/// way that walked). The callers keep it then only when its check passes
/// again from the feet: kept without, it led the door walks into a pocket
/// past the back yard.
pub fn keeps_shown_over(
    shown: &[[f64; 3]],
    new: &[[f64; 3]],
    feet: [f64; 3],
    new_refused: bool,
) -> bool {
    if new_refused {
        off_way(shown, feet) <= KEEP_OFF_WAY && next_turn(shown, feet).is_some()
    } else {
        keeps_shown(shown, new, feet)
    }
}

/// Whether a shown way the check refused (`shown`) stays over a newer
/// answer whose ways were all refused too (`new`; a viewer's policy since
/// the forty-ninth round: in the lift's yard the short way was refused
/// where its leg brushes a fixed piece a person walks past, the way round
/// the yard's edge was refused at a fall, and each request asked again
/// replaced the shorter refused way with the longer one, the way growing
/// by half between two reads): the feet no more than [`KEEP_OFF_WAY_FAR`]
/// off it and the newer way's rest from the feet not shorter by more than
/// [`KEEP_SHORTER`] than the shown one's. Of two ways that are both held
/// somewhere, the shorter one is said.
pub fn keeps_refused_shown(shown: &[[f64; 3]], new: &[[f64; 3]], feet: [f64; 3]) -> bool {
    let (Some(o), Some(n)) = (next_turn(shown, feet), next_turn(new, feet)) else {
        return false;
    };
    off_way(shown, feet) <= KEEP_OFF_WAY_FAR && n.left + KEEP_SHORTER >= o.left
}

/// How much longer (a factor) than the shown way's rest from the feet a
/// newer answer may be before a refused shown way stays over it even when
/// it turns back from the facing ([`much_longer`]; a viewer's policy since
/// the forty-ninth round).
pub const JUMP_MOST: f64 = 1.2;

/// Whether the newer way's rest from the feet is more than [`JUMP_MOST`]
/// times the shown one's (the sloppy person in the lift's yard turned to
/// the way out it was told, the short refused way then lay behind it, and
/// a way round the yard 60% longer replaced it).
pub fn much_longer(shown: &[[f64; 3]], new: &[[f64; 3]], feet: [f64; 3]) -> bool {
    match (next_turn(shown, feet), next_turn(new, feet)) {
        (Some(o), Some(n)) => n.left > JUMP_MOST * o.left,
        _ => false,
    }
}

/// How far ahead along the shown way (units) its hold must lie for the
/// shown way to stay over a newer one the check passes that is much longer
/// ([`keeps_refused_far`]).
pub const HOLD_KEPT_AHEAD: f64 = 600.0;

/// Whether a shown way the check refused at `hold` stays over a newer
/// answer the check passes (a viewer's policy since the forty-ninth round:
/// in the sloppy walks from the lift a shown way held at a fixed piece
/// near the street, some 2,900 units on, gave way to one twice as long
/// while the person walked on it): the feet no more than
/// [`KEEP_OFF_WAY_FAR`] off it, the hold more than [`HOLD_KEPT_AHEAD`] on
/// along it (or passed), and the newer way [`much_longer`]. Nearer the
/// hold the check, asked again from nearer, decides.
pub fn keeps_refused_far(
    shown: &[[f64; 3]],
    new: &[[f64; 3]],
    feet: [f64; 3],
    hold: [f64; 3],
) -> bool {
    off_way(shown, feet) <= KEEP_OFF_WAY_FAR
        && much_longer(shown, new, feet)
        && hold_ahead(shown, feet, hold).is_none_or(|l| l > HOLD_KEPT_AHEAD)
}

/// How far along the way `points` (game units on the ground) the place
/// `at` lies ahead of the feet: `None` once the feet are past it (its
/// nearest point on the way lies behind theirs) or when it lies more than
/// [`HOLD_KEPT_OFF`] off the way.
pub fn ahead_along(points: &[[f64; 3]], feet: [f64; 3], at: [f64; 3]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    // The position along the way of a point: its segment's start along,
    // plus the part of the segment, and its distance off.
    let place = |p: [f64; 3]| {
        let mut best = (f64::INFINITY, 0.0);
        let mut start = 0.0;
        for w in points.windows(2) {
            let (q, u) = nearest_on_segment(p, w[0], w[1]);
            let d = ground(p, q);
            let len = ground(w[0], w[1]);
            if d <= best.0 + 1e-9 {
                best = (d, start + u * len);
            }
            start += len;
        }
        best
    };
    let (off, s) = place(at);
    let (_, f) = place(feet);
    (off <= HOLD_KEPT_OFF && s >= f).then_some(s - f)
}

/// How far along the way `points` a held place `at` lies ahead of the
/// feet (their places on the way as [`ahead_along`] finds them, however
/// far off the way either lies; the feet's distance off the way added, as
/// [`along`] adds it), down to that distance within [`HOLD_PASSED_SLACK`]
/// behind; `None` once the feet are farther past it (a viewer's policy
/// since the forty-fourth round: a hold behind the walker is not said).
pub fn hold_ahead(points: &[[f64; 3]], feet: [f64; 3], at: [f64; 3]) -> Option<f64> {
    if points.len() < 2 {
        return Some(ground(feet, at));
    }
    let place = |p: [f64; 3]| {
        let mut best = (f64::INFINITY, 0.0);
        let mut start = 0.0;
        for w in points.windows(2) {
            let (q, u) = nearest_on_segment(p, w[0], w[1]);
            let d = ground(p, q);
            let len = ground(w[0], w[1]);
            if d <= best.0 + 1e-9 {
                best = (d, start + u * len);
            }
            start += len;
        }
        best
    };
    let ((_, s), (off, f)) = (place(at), place(feet));
    // Counted as `along` counts: from the feet's nearest point of the way
    // (their distance off it added) along it to the place.
    (s + HOLD_PASSED_SLACK >= f).then_some((s - f).max(0.0) + off)
}

/// How far behind the feet along the way a held place may lie and still
/// be said, as held at the feet ([`hold_ahead`]).
pub const HOLD_PASSED_SLACK: f64 = 16.0;

/// The water the way `w` crosses next from the feet (a viewer's policy
/// since the forty-fifth round: the 43rd L stood at a creek reading `next
/// turn 627 units ahead` and could not tell where to cross): the first of
/// its [`Way::crossings`] the feet have not left behind along the way,
/// whose entry lies no farther along the way than `within`; its entry (the
/// feet when they stand in it) and how far along the way that lies.
pub fn crossing_ahead(w: &Way, feet: [f64; 3], within: f64) -> Option<([f64; 3], f64)> {
    stretch_ahead(&w.points, &w.crossings, feet, within)
}

/// The narrow stretch the way `w` crosses next from the feet
/// ([`Way::narrows`]), read as [`crossing_ahead`] reads water (since the
/// forty-sixth round).
pub fn narrow_ahead(w: &Way, feet: [f64; 3], within: f64) -> Option<([f64; 3], f64)> {
    stretch_ahead(&w.points, &w.narrows, feet, within)
}

/// The unit direction on the ground of the way's leg nearest `at`.
pub fn leg_direction(points: &[[f64; 3]], at: [f64; 3]) -> Option<[f64; 2]> {
    let mut best: Option<(f64, [f64; 2])> = None;
    for w in points.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        if len2 <= 1e-9 {
            continue;
        }
        let u = (((at[0] - w[0][0]) * d[0] + (at[1] - w[0][1]) * d[1]) / len2).clamp(0.0, 1.0);
        let dist = (at[0] - w[0][0] - d[0] * u).hypot(at[1] - w[0][1] - d[1] * u);
        if best.is_none_or(|b| dist < b.0) {
            let l = len2.sqrt();
            best = Some((dist, [d[0] / l, d[1] / l]));
        }
    }
    best.map(|b| b.1)
}

/// How near along the way (units) a narrow stretch must be for the line
/// to say how far to line up with it ([`line_up`]; a viewer's policy since
/// the forty-seventh round: the 45th L read `next turn 1648 units ahead`
/// with the deck left of the crosshair and the sideways correction came
/// only at the lip).
pub const LINE_UP_WITHIN: f64 = 600.0;

/// How far along the way (units) a narrow crossing that comes after the
/// next turn is said with it (`crate::words::narrow_after_turn`; a viewer's
/// policy since the forty-eighth round), and lined up with ([`line_up`];
/// 400 before the forty-eighth round).
pub const NARROW_SAID_WITHIN: f64 = 600.0;

/// While the next narrow stretch of the way is nearer than
/// [`LINE_UP_WITHIN`] and the feet are not on it: the signed distance
/// across (units, left of the way's direction positive) from the feet to
/// the line through its entry along the way's direction there, when it is
/// more than the stretch's half width ([`Way::narrow_half`]); `None`
/// otherwise.
pub fn line_up(w: &Way, feet: [f64; 3]) -> Option<f64> {
    let (off, half, _, _) = line_up_at(w, feet)?;
    (off.abs() > half).then_some(off)
}

/// For the next narrow stretch of the way nearer than [`LINE_UP_WITHIN`]
/// whose entry the feet have not reached: the signed distance across from
/// the feet to the line through its entry along its direction (left
/// positive, as [`line_up`]), its half width, how far along the way its
/// entry lies, and its direction on the ground (since the forty-ninth
/// round, for the facing's part of lining up).
pub fn line_up_at(w: &Way, feet: [f64; 3]) -> Option<(f64, f64, f64, [f64; 2])> {
    let (i, l) = w.narrows.iter().enumerate().find_map(|(i, [a, z])| {
        hold_ahead(&w.points, feet, *z).filter(|l| *l > 0.0)?;
        hold_ahead(&w.points, feet, *a).map(|l| (i, l))
    })?;
    if l > LINE_UP_WITHIN || l < 1.0 {
        return None;
    }
    let half = *w.narrow_half.get(i)?;
    let [a, z] = w.narrows[i];
    let d = {
        let v = [z[0] - a[0], z[1] - a[1]];
        let n = v[0].hypot(v[1]);
        if n > 1e-6 {
            [v[0] / n, v[1] / n]
        } else {
            leg_direction(&w.points, a)?
        }
    };
    // Left of the axis's direction positive: where the axis lies from the
    // feet.
    let off = d[0] * (a[1] - feet[1]) - d[1] * (a[0] - feet[0]);
    Some((off, half, l, d))
}

/// The first of `stretches` along the way `points` the feet have not left
/// behind, whose entry lies no farther along the way than `within`: its
/// entry (the feet when they stand in it) and how far along the way.
fn stretch_ahead(
    points: &[[f64; 3]],
    stretches: &[[[f64; 3]; 2]],
    feet: [f64; 3],
    within: f64,
) -> Option<([f64; 3], f64)> {
    stretches.iter().find_map(|[a, z]| {
        // Left behind once the feet are past where the way leaves it.
        hold_ahead(points, feet, *z).filter(|l| *l > 0.0)?;
        match hold_ahead(points, feet, *a) {
            Some(l) if l <= within => Some((*a, l)),
            Some(_) => None,
            // Past the entry, before the exit: in it.
            None => Some((feet, 0.0)),
        }
    })
}

/// How far along the way (units) a crossing of water is said before it
/// ([`crossing_ahead`]; a viewer's policy since the forty-fifth round).
pub const CROSSING_SAID_WITHIN: f64 = 1000.0;

/// Whether a held place `at` comes no later along the way `points` from
/// the feet than the way's next turn ([`next_turn`]), or there is no
/// turn: then the hold is the one instruction said (a viewer's policy
/// since the forty-third round; the 41st F read a hold's pass side and a
/// next turn to the other side together and followed the turn).
pub fn hold_comes_first(points: &[[f64; 3]], feet: [f64; 3], at: [f64; 3]) -> bool {
    match next_turn(points, feet) {
        Some(t) if !t.last => along(points, feet, at) <= along(points, feet, t.at) + 1e-6,
        _ => true,
    }
}

/// How far off a newer way a place said held may lie and still be said on
/// it ([`HoldSaid`]).
pub const HOLD_KEPT_OFF: f64 = 96.0;

/// A held place said to the walker, kept until it is passed (a viewer's
/// policy since the forty-first round: the 39th F read `held 186 units
/// ahead`, walked 85 units toward it and the words were gone, the way
/// asked again from there passing beside it): the place and the side said
/// with it. While the way shown runs within [`HOLD_KEPT_OFF`] of it and
/// its place lies ahead of the feet along that way ([`ahead_along`]), it
/// is said again with the units left, counting down.
#[derive(Debug, Clone, PartialEq)]
pub struct HoldSaid {
    pub space: FormKey,
    pub at: [f64; 3],
    pub side: Option<crate::walker::Room>,
}

impl HoldSaid {
    /// The units left to the place along `points` for the feet, or `None`
    /// once it is passed or the way runs elsewhere.
    pub fn left(&self, space: &FormKey, points: &[[f64; 3]], feet: [f64; 3]) -> Option<f64> {
        (norm(space) == norm(&self.space))
            .then(|| ahead_along(points, feet, self.at))
            .flatten()
    }
}

/// The seconds the walker has been held at about one place, over the holds
/// there (a viewer's policy since the forty-first round: a person who
/// pushes against a hold for a second, steps back and pushes again is
/// held at one place for long, though no single hold lasts; the window's
/// way is asked again from there as for a long hold). A hold more than
/// [`HeldTally::SAME`] units from where the tally began starts a new one
/// (128 since the walk that alternated between two holds 80 units apart
/// and was never asked again).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HeldTally {
    at: Option<[f64; 3]>,
    total: f64,
    last: Option<f64>,
}

impl HeldTally {
    pub const SAME: f64 = 128.0;

    /// The tally at second `t`, with the hold's place now (`None`: not
    /// held).
    pub fn update(&mut self, held: Option<[f64; 3]>, t: f64) -> f64 {
        match held {
            Some(p) => {
                match self.at {
                    Some(a) if ground(a, p) <= Self::SAME => {
                        if let Some(l) = self.last {
                            self.total += (t - l).max(0.0);
                        }
                    }
                    _ => {
                        self.at = Some(p);
                        self.total = 0.0;
                    }
                }
                self.last = Some(t);
            }
            None => self.last = None,
        }
        self.total
    }

    /// Starts the tally again (the way was asked again from the hold).
    pub fn clear(&mut self) {
        self.total = 0.0;
    }
}

/// A request: the walker's space, its feet and the aimed point.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub space: FormKey,
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// Places a check of the way against the walking world refused
    /// ([`crate::walker::Walker::check_way`]): the triangles within
    /// [`AVOID_RADIUS`] of each are left out of the search.
    pub avoid: Vec<[f64; 3]>,
    /// What entering a triangle that reads as water costs against a dry
    /// one ([`WATER_WEIGHT`] under `play_objective_route_water_flag_v1`,
    /// 1 without it).
    pub wet: f64,
    /// What entering a triangle that does not read as a road costs against
    /// one that does ([`OFF_ROAD_WEIGHT`] under
    /// `play_objective_route_road_flag_v1`, 1 without it).
    pub off_road: f64,
    /// A point straight ahead of the person's facing that a copy of the
    /// walker walks to from the feet (a viewer's policy since the
    /// forty-seventh round; `None`: the way as found): where the way found
    /// from the feet would begin with `turn back` ([`turns_back`]), the way
    /// through this point is taken instead when it does not turn back
    /// itself and is no longer than the other by more than
    /// [`ahead_margin`] ([`Cache::way`]).
    pub ahead: Option<[f64; 3]>,
    /// The person obeyed a `turn back` within [`RETURN_QUIET`] seconds and
    /// is on the way ([`Returns::quiet`]): the way ahead is taken while it
    /// is no longer than twice the way that turns back (since the
    /// forty-seventh round).
    pub after_return: bool,
}

/// The returns the line said and the person obeyed (a viewer's policy
/// since the forty-seventh round): the 45th F obeyed a return of 529
/// units and within seconds read another of 561 with the large bridge
/// straight ahead. A `turn back` said ([`turns_back`] of the way shown
/// from the facing) is obeyed when the facing then turns more than
/// [`RETURN_TURNED`] degrees from the one it was said to; for
/// [`RETURN_QUIET`] seconds after that, while the feet stay within
/// [`KEEP_OFF_WAY_FAR`] of the way shown, the line is planned again as
/// soon as it would say `turn back` ([`Returns::replan`]) and the way ahead
/// is taken at up to twice the cost ([`Ask::after_return`]).
#[derive(Debug, Clone, Default)]
pub struct Returns {
    /// The second and facing when the line began to say `turn back`.
    said: Option<(f64, f64)>,
    /// When and where the person turned round after one.
    pub obeyed: Option<(f64, [f64; 3])>,
    /// When and where the line was last planned again for a `turn back`.
    replanned: Option<(f64, [f64; 3], f64)>,
}
pub const RETURN_QUIET: f64 = 20.0;
pub const RETURN_TURNED: f64 = 120.0;
/// How soon, how near and how little turned (seconds, units, degrees)
/// the line is not planned again for a `turn back` after the last time.
pub const REPLAN_AFTER: f64 = 2.0;
pub const REPLAN_MOVED: f64 = 64.0;
pub const REPLAN_TURNED: f64 = 45.0;

impl Returns {
    /// One frame: whether the way shown says `turn back` from the facing
    /// now (`back`), the facing (degrees from +X toward +Y), the feet, the
    /// second.
    pub fn update(&mut self, back: bool, facing: Option<f64>, feet: [f64; 3], t: f64) {
        if let (Some((_, f0)), Some(f)) = (self.said, facing) {
            if angle_between(f, f0) > RETURN_TURNED {
                self.obeyed = Some((t, feet));
                self.said = None;
            }
        }
        if !back {
            self.said = None;
        } else if self.said.is_none() {
            self.said = facing.map(|f| (t, f));
        }
    }

    /// Within [`RETURN_QUIET`] of an obeyed return with the feet within
    /// [`KEEP_OFF_WAY_FAR`] of the way shown (`off`: how far off it).
    pub fn quiet(&self, t: f64, off: f64) -> bool {
        self.obeyed
            .is_some_and(|(at, _)| t >= at && t - at <= RETURN_QUIET)
            && off <= KEEP_OFF_WAY_FAR
    }

    /// Whether the line is planned again now from the feet and facing
    /// (with [`Ask::ahead`]): the way shown says `turn back` (`back`) and
    /// the last such plan was more than [`REPLAN_AFTER`] seconds ago, or the
    /// feet moved [`REPLAN_MOVED`] or the facing turned [`REPLAN_TURNED`]
    /// since. Marks it planned when so.
    pub fn replan(&mut self, back: bool, facing: Option<f64>, feet: [f64; 3], t: f64) -> bool {
        let (true, Some(f)) = (back, facing) else {
            return false;
        };
        let due = self.replanned.is_none_or(|(t0, p, f0)| {
            t - t0 > REPLAN_AFTER
                && (ground(p, feet) > REPLAN_MOVED || angle_between(f, f0) > REPLAN_TURNED)
        });
        if due {
            self.replanned = Some((t, feet, f));
        }
        due
    }
}

/// Degrees between two bearings (0 to 180).
fn angle_between(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// Degrees off the facing beyond which the way's next turn is behind the
/// person (the window's `turn back`, `crate::words::cue_side`'s `behind
/// you`).
pub const TURN_BACK_CONE: f64 = 135.0;

/// Whether the way `points`'s next turn from `from` lies more than
/// [`TURN_BACK_CONE`] degrees off the direction from `from` toward
/// `facing` (a point the person faces).
pub fn turns_back(points: &[[f64; 3]], from: [f64; 3], facing: [f64; 3]) -> bool {
    let Some(t) = next_turn(points, from) else {
        return false;
    };
    let a = [facing[0] - from[0], facing[1] - from[1]];
    let b = [t.at[0] - from[0], t.at[1] - from[1]];
    let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
    la > 1e-6
        && lb >= 1.0
        && (a[0] * b[0] + a[1] * b[1]) / (la * lb) < TURN_BACK_CONE.to_radians().cos()
}

/// How near the feet (units on the ground) a turn of the way lying behind
/// the facing counts as passed ([`passed_turn_cut`]; a viewer's policy
/// since the fifty-sixth round, `play_turn_passed_cut_v1`).
pub const PASSED_NEAR: f64 = 400.0;

/// The way `points` with its next turn cut, when the person walked past
/// it (`play_turn_passed_cut_v1`; a viewer's policy since the fifty-sixth
/// round): the next turn ([`next_turn`]) lies more than
/// [`TURN_BACK_CONE`] degrees off the facing (`heading`, degrees from +X
/// toward +Y; the line would say `turn back`), within [`PASSED_NEAR`] of
/// the feet, and is not the way's end: the way from the feet straight to
/// the way's points after that turn. `None` otherwise. The sloppy person
/// from the fork walked a turn's distance and up to as much again, read
/// `turn back, next turn 219 units behind you`, walked back past the turn
/// by as much and read `turn back` again, eight times at one turn of the
/// town. The caller keeps the cut way only when a copy of the walker walks
/// it to its next turn ([`crate::walker::Walker::cut_passed_turn`]).
pub fn passed_turn_cut(points: &[[f64; 3]], feet: [f64; 3], heading: f64) -> Option<Vec<[f64; 3]>> {
    let t = next_turn(points, feet)?;
    let d = ground(feet, t.at);
    if t.last || !(1.0..=PASSED_NEAR).contains(&d) {
        return None;
    }
    let (sn, cs) = heading.to_radians().sin_cos();
    if !turns_back(points, feet, [feet[0] + cs, feet[1] + sn, feet[2]]) {
        return None;
    }
    let k = points.iter().position(|p| *p == t.at)?;
    let mut cut = vec![feet];
    cut.extend(points[k + 1..].iter().filter(|p| ground(**p, feet) > 1.0));
    (cut.len() >= 2).then_some(cut)
}

/// The way ahead ([`Ask::ahead`]): from `from` straight to the point
/// `ahead`, then the way `via` found from there, taken over `direct` (the
/// way from the feet, which begins with `turn back`) when `via` does not
/// turn back itself past the point and the whole costs no more than
/// [`ahead_margin`] over `direct` (twice `direct` after a return obeyed:
/// `after_return`); `None` otherwise.
pub fn way_ahead(
    direct: &Way,
    via: Way,
    from: [f64; 3],
    ahead: [f64; 3],
    after_return: bool,
) -> Option<Way> {
    let first = ground(from, ahead);
    let margin = if after_return {
        direct.length
    } else {
        ahead_margin(direct.length)
    };
    let beyond = [2.0 * ahead[0] - from[0], 2.0 * ahead[1] - from[1], ahead[2]];
    if turns_back(&via.points, ahead, beyond) || via.length + first > direct.length + margin {
        return None;
    }
    let mut v = via;
    v.points.insert(0, from);
    v.length += first;
    Some(v)
}

/// How much longer (game units) a way ahead may be than the way that
/// begins with `turn back` for it to be taken ([`Ask::ahead`]; a viewer's
/// policy since the forty-seventh round): a quarter of the way behind,
/// at least [`AHEAD_MARGIN_LEAST`] and at most [`AHEAD_MARGIN_MOST`]. The
/// 45th F's later start opened with `turn back, next turn 1016 units
/// behind you`, and after obeying a return of 529 units it read another of
/// 561 units with the large bridge straight ahead.
pub fn ahead_margin(behind: f64) -> f64 {
    (AHEAD_MARGIN_SHARE * behind).clamp(AHEAD_MARGIN_LEAST, AHEAD_MARGIN_MOST)
}
pub const AHEAD_MARGIN_SHARE: f64 = 0.25;
pub const AHEAD_MARGIN_LEAST: f64 = 400.0;
pub const AHEAD_MARGIN_MOST: f64 = 1500.0;

/// Byte 16's bit read as water under `play_objective_route_water_flag_v1`:
/// in the postwar town's meshes 8,860 of the 8,884 triangles setting it lie
/// in cells that store a water height and 5,783 of them more than 64 units
/// below it, against 178 of 200,168 triangles whose byte 16 is 0 (round
/// 37's `nav_flag_probe`). A reading of the data, not a rule the game is
/// known to follow.
pub const WATER_BIT: u8 = 0x04;
/// The weight of a water triangle under that rule: a dry way up to this
/// many times longer is taken instead (a viewer's policy).
pub const WATER_WEIGHT: f64 = 8.0;

/// Byte 16's bit read as a road under `play_objective_route_road_flag_v1`:
/// over the postwar town between the lower town and the house street the
/// triangles setting it (0x02) lie in narrow bands that join the lower
/// town's streets, the road up the hill and the residential streets, and
/// the wooded slopes between carry 0x00 (round 43's `nav_point_probe`
/// map). A reading of the data, not a rule the game is known to follow.
pub const ROAD_BIT: u8 = 0x02;
/// What entering a triangle that does not read as a road costs against
/// one that does under that rule: a way along the roads up to this many
/// times longer than one across open ground is taken (a viewer's policy:
/// a person reads a road, not a line through brush).
pub const OFF_ROAD_WEIGHT: f64 = 2.0;

/// How near a refused place a triangle (a corner or its centre, on the
/// ground, within [`SNAP_RISE`] in height) is left out of the next search
/// (game units; a viewer's policy).
pub const AVOID_RADIUS: f64 = 96.0;

/// How near the walker's place on the meshes (game units on the ground) a
/// triangle is never left out for a refused place (a viewer's policy).
pub const START_KEPT: f64 = 64.0;

/// Whether triangle `t` of `m` lies near one of `avoid` ([`AVOID_RADIUS`]).
pub fn near_avoided(m: &Navmesh, t: usize, avoid: &[[f64; 3]]) -> bool {
    near_within(m, t, avoid, AVOID_RADIUS)
}

/// Whether a corner or the centre of triangle `t` of `m` lies within
/// `radius` of one of `points` on the ground (and [`SNAP_RISE`] in
/// height), or one of them lies in its footprint at that height.
pub fn near_within(m: &Navmesh, t: usize, points: &[[f64; 3]], radius: f64) -> bool {
    let avoid = points;
    let Some(c) = m.corners(t) else {
        return false;
    };
    let c = c.map(|v| v.map(f64::from));
    let centre = [
        (c[0][0] + c[1][0] + c[2][0]) / 3.0,
        (c[0][1] + c[1][1] + c[2][1]) / 3.0,
        (c[0][2] + c[1][2] + c[2][2]) / 3.0,
    ];
    avoid.iter().any(|p| {
        c.iter()
            .chain(std::iter::once(&centre))
            .any(|v| ground(*v, *p) <= radius && (v[2] - p[2]).abs() <= SNAP_RISE)
            || (fo4_nav::path::height_in(&c.map(|v| v.map(|x| x as f32)), p[0], p[1])
                .is_some_and(|z| (z - p[2]).abs() <= SNAP_RISE))
    })
}

/// What the router thread keeps between requests: the exterior cells of
/// each world read, and each cell's meshes.
#[derive(Default)]
pub struct Cache {
    worlds: HashMap<FormKey, BTreeMap<[i32; 2], FormKey>>,
    cells: HashMap<FormKey, Rc<Vec<Mesh>>>,
}

impl Cache {
    /// A cell's meshes, read once (each read in a scope of its own: a
    /// cell's meshes are kept by the cache, not charged to the search). A
    /// cell whose read failed is not kept and gives none.
    fn meshes(&mut self, store: &Store, cell: &FormKey, b: &Budget) -> Rc<Vec<Mesh>> {
        if self.cells.len() > MAX_CELLS {
            self.cells.clear();
        }
        let k = norm(cell);
        if let Some(m) = self.cells.get(&k) {
            return m.clone();
        }
        match cell_meshes(store, cell, &b.child()) {
            Ok(m) => self.cells.entry(k).or_insert(Rc::new(m)).clone(),
            Err(_) => Rc::new(Vec::new()),
        }
    }

    /// The way for `ask`: an interior cell's meshes, or a world's cells
    /// between the two points (widened once when no way is found); with
    /// [`Ask::ahead`], the way through the point ahead where the way from
    /// the feet begins with `turn back` and the one ahead does not and
    /// costs no more than [`ahead_margin`] over it (its first leg, the feet
    /// to the point, counted).
    pub fn way(&mut self, store: &Store, ask: &Ask, b: &Budget) -> Result<Way, String> {
        let direct = self.way_from(store, ask, b);
        let (Some(a), Ok(d)) = (ask.ahead, direct.as_ref()) else {
            return direct;
        };
        if !turns_back(&d.points, ask.from, a) {
            return direct;
        }
        let via = Ask {
            from: a,
            ahead: None,
            after_return: false,
            ..ask.clone()
        };
        match self.way_from(store, &via, b) {
            Ok(v) => {
                Ok(way_ahead(d, v, ask.from, a, ask.after_return).unwrap_or_else(|| d.clone()))
            }
            Err(_) => direct,
        }
    }

    /// [`Cache::way`] without the way ahead.
    fn way_from(&mut self, store: &Store, ask: &Ask, b: &Budget) -> Result<Way, String> {
        let b = &b.child();
        match store.kind(&ask.space) {
            Some(CellKind::Interior) => {
                let ms = self.meshes(store, &ask.space, b);
                let refs: Vec<&Mesh> = ms.iter().collect();
                let mut w = way_over(
                    &refs,
                    store,
                    ask.from,
                    ask.to,
                    &ask.avoid,
                    ask.wet,
                    ask.off_road,
                    b,
                )?;
                w.cells = 1;
                Ok(w)
            }
            _ if store.signature(&ask.space) == Some(*b"WRLD") => {
                let world = norm(&ask.space);
                if !self.worlds.contains_key(&world) {
                    let cells = world_cells(store, &world, b);
                    self.worlds.insert(world.clone(), cells);
                }
                let mut last = Err("no stored mesh about the walker".to_string());
                for margin in [MARGIN, WIDE_MARGIN] {
                    let squares = squares_between(ask.from, ask.to, margin);
                    let keys: Vec<FormKey> = {
                        let grid = &self.worlds[&world];
                        squares
                            .iter()
                            .filter_map(|s| grid.get(s).cloned())
                            .collect()
                    };
                    if keys.len() > MAX_CELLS {
                        return Err(format!("{} cells between them: too many", keys.len()));
                    }
                    let held: Vec<Rc<Vec<Mesh>>> =
                        keys.iter().map(|k| self.meshes(store, k, b)).collect();
                    let refs: Vec<&Mesh> = held.iter().flat_map(|v| v.iter()).collect();
                    last = way_over(
                        &refs,
                        store,
                        ask.from,
                        ask.to,
                        &ask.avoid,
                        ask.wet,
                        ask.off_road,
                        &b.child(),
                    )
                    .map(|mut w| {
                        w.cells = keys.len();
                        w
                    });
                    if last.is_ok() {
                        break;
                    }
                }
                last
            }
            _ => Err("the walker's space is neither an interior cell nor a world".into()),
        }
    }
}

/// The most a way of an actor's walk ([`Cache::actor_way`]) may run
/// (game units): a longer one stays a jump (a viewer's policy).
pub const ACTOR_WAY_MOST: f64 = 6000.0;
/// The most an actor's place may lie from the meshes on the ground for its
/// walk to start or end there (game units; a viewer's policy).
pub const ACTOR_SNAP_MOST: f64 = 128.0;
/// The step (game units on the ground) at which an actor's way is read
/// again on the meshes for its height ([`Cache::actor_way`]).
pub const ACTOR_HEIGHT_STEP: f64 = 32.0;
/// How far on the ground a point of an actor's way may lie from a triangle
/// for its height to be read there.
pub const ACTOR_HEIGHT_REACH: f64 = 24.0;

/// The points of an actor's way (its two places first and last, the
/// search's points between) read again every [`ACTOR_HEIGHT_STEP`] on
/// `meshes` for their height: each point, the two places included, takes
/// the height of the triangle nearest its own within [`ACTOR_HEIGHT_REACH`]
/// on the ground and [`SNAP_RISE`] in height; a point with none keeps its
/// own. Until the sixty-second round the two places kept their stored
/// heights: a place stored 46 units under the raised floor its meshes lie
/// on (an actor the window stands on a platform's part on arrival) drew
/// the last stretch of the walk sinking into that floor.
pub fn actor_heights(meshes: &[&Navmesh], mut points: Vec<[f64; 3]>) -> Vec<[f64; 3]> {
    points.dedup_by(|a, b| ground(*a, *b) < 1e-6 && (a[2] - b[2]).abs() < 1e-6);
    fo4_scene::timeline::walk::densify(&points, ACTOR_HEIGHT_STEP)
        .into_iter()
        .map(
            |p| match snap_within(meshes, p, ACTOR_HEIGHT_REACH, SNAP_RISE) {
                Some((_, q)) => [p[0], p[1], q[2]],
                None => p,
            },
        )
        .collect()
}

impl Cache {
    /// The way an actor walks from `from` to `to` in `space` under
    /// `timeline_move_walks_navmesh_v1` (the sixty-first round; drawing
    /// only): the objective aid's search ([`Cache::way`]) with no refused
    /// places, no weights and no way ahead; its points read again every
    /// [`ACTOR_HEIGHT_STEP`] on the meshes it was found over for their
    /// height (the triangle under each nearest in height, within
    /// [`ACTOR_HEIGHT_REACH`]), and the actor's own two places put first and
    /// last, their heights also read there ([`actor_heights`]). A place more than [`ACTOR_SNAP_MOST`] off the meshes, or a way
    /// longer than [`ACTOR_WAY_MOST`], gives an error named for the count of
    /// jumps (`off the meshes`, `too far`); no way, `no way`.
    pub fn actor_way(
        &mut self,
        store: &Store,
        space: &FormKey,
        from: [f64; 3],
        to: [f64; 3],
        b: &Budget,
    ) -> Result<Way, String> {
        let ask = Ask {
            space: space.clone(),
            from,
            to,
            avoid: Vec::new(),
            wet: 1.0,
            off_road: 1.0,
            ahead: None,
            after_return: false,
        };
        let mut w = self
            .way_from(store, &ask, b)
            .map_err(|e| format!("no way: {e}"))?;
        if w.snapped[0] > ACTOR_SNAP_MOST || w.snapped[1] > ACTOR_SNAP_MOST {
            return Err(format!(
                "off the meshes: {:.0} and {:.0} units",
                w.snapped[0], w.snapped[1]
            ));
        }
        if w.length > ACTOR_WAY_MOST {
            return Err(format!("too far: a way of {:.0} units", w.length));
        }
        let held = self.meshes_about(store, space, from, to, b);
        let meshes: Vec<&Navmesh> = held
            .iter()
            .flat_map(|v| v.iter().map(|m| &m.mesh))
            .collect();
        let mut points = vec![from];
        points.extend(w.points.iter().copied());
        points.push(to);
        w.points = actor_heights(&meshes, points);
        w.length = w
            .points
            .windows(2)
            .map(|p| ground(p[0], p[1]).hypot(p[1][2] - p[0][2]))
            .sum();
        Ok(w)
    }

    /// The meshes a way between `a` and `b` in `space` is searched over:
    /// the interior cell's, or the world's cells of the squares the two
    /// span widened by [`MARGIN`].
    fn meshes_about(
        &mut self,
        store: &Store,
        space: &FormKey,
        a: [f64; 3],
        b: [f64; 3],
        budget: &Budget,
    ) -> Vec<Rc<Vec<Mesh>>> {
        match store.kind(space) {
            Some(CellKind::Interior) => vec![self.meshes(store, space, budget)],
            _ if store.signature(space) == Some(*b"WRLD") => {
                let world = norm(space);
                if !self.worlds.contains_key(&world) {
                    let cells = world_cells(store, &world, budget);
                    self.worlds.insert(world.clone(), cells);
                }
                let keys: Vec<FormKey> = {
                    let grid = &self.worlds[&world];
                    squares_between(a, b, MARGIN)
                        .iter()
                        .filter_map(|s| grid.get(s).cloned())
                        .collect()
                };
                keys.iter().map(|k| self.meshes(store, k, budget)).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// An answer: the request and the way or why there is none, with the
/// search's wall seconds.
pub type Answer = (Ask, Result<Way, String>, f64);

/// One thread that finds the way for the newest of what it is asked
/// (older requests still queued are dropped), over the run's records.
pub struct Router {
    to: Option<Sender<Ask>>,
    from: Receiver<Answer>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Requests sent, answers taken.
    pub counts: [u64; 2],
}

impl Router {
    /// Starts the thread; its records are the run's (`fo4_plugin::shared`),
    /// opened there from `m` when no thread holds them.
    pub fn spawn(m: Manifest) -> Result<Self, String> {
        let (to, requests) = channel::<Ask>();
        let (answers, from) = channel::<Answer>();
        let thread = std::thread::Builder::new()
            .name("play objective route".into())
            .spawn(move || {
                // The run's records when the run holds them (one store for
                // every thread, `fo4_plugin::shared`), else opened here.
                let opened = fo4_plugin::shared::open(&m).map_err(|e| e.to_string());
                let store = opened.as_ref().map(|o| &*o.store).map_err(Clone::clone);
                let mut cache = Cache::default();
                while let Ok(mut next) = requests.recv() {
                    while let Ok(newer) = requests.try_recv() {
                        next = newer;
                    }
                    let started = std::time::Instant::now();
                    let r = match &store {
                        Ok(store) => {
                            let b = Budget::new(m.limits.max_memory);
                            cache.way(store, &next, &b)
                        }
                        Err(e) => Err(e.clone()),
                    };
                    let secs = started.elapsed().as_secs_f64();
                    if answers.send((next, r, secs)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("PlayObjectiveRoute: {e}"))?;
        Ok(Self {
            to: Some(to),
            from,
            thread: Some(thread),
            counts: [0; 2],
        })
    }

    /// Sends a request.
    pub fn ask(&mut self, ask: Ask) {
        if let Some(to) = &self.to {
            if to.send(ask).is_ok() {
                self.counts[0] += 1;
            }
        }
    }

    /// The newest answer arrived since the last call, if any.
    pub fn poll(&mut self) -> Option<Answer> {
        let mut last = None;
        while let Ok(a) = self.from.try_recv() {
            self.counts[1] += 1;
            last = Some(a);
        }
        last
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        self.to = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(points: Vec<[f64; 3]>) -> Way {
        let length = points.windows(2).map(|w| ground(w[0], w[1])).sum();
        Way {
            points,
            length,
            cells: 0,
            meshes: 0,
            triangles: 0,
            expanded: 0,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: Vec::new(),
            narrow_half: Vec::new(),
        }
    }

    /// The 45th F's later start opened with `turn back, next turn 1016
    /// units behind you` while a way on ahead was hardly longer: the way
    /// through the point ahead is taken within the margin, not when it is
    /// much longer or turns back itself; after a return obeyed, up to
    /// twice the way behind.
    /// `play_turn_passed_cut_v1`: the next turn behind the facing within
    /// `PASSED_NEAR` of the feet, not the way's end, is cut: the way from
    /// the feet to the points after it. Ahead, too far, or the end: kept.
    #[test]
    fn a_turn_behind_near_the_feet_is_cut_to_the_points_after_it() {
        let way = [
            [0.0, 0.0, 0.0],
            [1000.0, 0.0, 0.0],
            [1000.0, 1500.0, 0.0],
            [2000.0, 1500.0, 0.0],
        ];
        let feet = [700.0, 0.0, 0.0];
        assert_eq!(
            passed_turn_cut(&way, feet, 180.0),
            Some(vec![feet, way[2], way[3]])
        );
        assert_eq!(passed_turn_cut(&way, feet, 0.0), None);
        assert_eq!(passed_turn_cut(&way, [500.0, 0.0, 0.0], 180.0), None);
        assert_eq!(passed_turn_cut(&way[..2], feet, 180.0), None);
    }

    #[test]
    fn a_way_ahead_is_taken_over_one_that_turns_back_within_the_margin() {
        let from = [0.0; 3];
        let ahead = [256.0, 0.0, 0.0];
        // Facing +X; the way from the feet goes back -X then up to the goal.
        let direct = plain(vec![from, [-1000.0, 0.0, 0.0], [-1000.0, 3000.0, 0.0]]);
        assert!(turns_back(&direct.points, from, ahead));
        // Ahead, then up and round: 256 + 3000 + 1256 = 4512 against 4000.
        let via = plain(vec![ahead, [256.0, 3000.0, 0.0], [-1000.0, 3000.0, 0.0]]);
        let v = way_ahead(&direct, via.clone(), from, ahead, false).expect("taken");
        assert_eq!(v.points[0], from);
        assert!(!turns_back(&v.points, from, ahead));
        assert!((v.length - 4512.0).abs() < 1e-6);
        // A way ahead 1861 longer is not taken, but after a return obeyed it is.
        let long = plain(vec![ahead, [256.0, 4000.0, 0.0], [-1000.0, 3000.0, 0.0]]);
        assert!(long.length + 256.0 > direct.length + ahead_margin(direct.length));
        assert!(way_ahead(&direct, long.clone(), from, ahead, false).is_none());
        assert!(way_ahead(&direct, long, from, ahead, true).is_some());
        // One that turns back past the point: never.
        let back = plain(vec![ahead, [-1000.0, 0.0, 0.0], [-1000.0, 3000.0, 0.0]]);
        assert!(way_ahead(&direct, back, from, ahead, true).is_none());
        assert_eq!(ahead_margin(400.0), AHEAD_MARGIN_LEAST);
        assert_eq!(ahead_margin(40000.0), AHEAD_MARGIN_MOST);
    }

    /// A `turn back` the facing turns round from is obeyed; for 20 s after
    /// it, on the way, the line is planned again as soon as it would say
    /// another, not every frame.
    #[test]
    fn a_return_obeyed_is_noted_and_the_line_planned_again() {
        let mut r = Returns::default();
        let feet = [0.0; 3];
        r.update(true, Some(0.0), feet, 1.0);
        assert!(!r.quiet(1.0, 0.0));
        r.update(true, Some(90.0), feet, 1.5);
        assert!(r.obeyed.is_none());
        r.update(false, Some(180.0), feet, 2.0);
        assert_eq!(r.obeyed.map(|o| o.0), Some(2.0));
        assert!(r.quiet(10.0, 50.0));
        assert!(!r.quiet(10.0, KEEP_OFF_WAY_FAR + 1.0));
        assert!(!r.quiet(30.0, 0.0));
        // Planned again when the way turns back, then not before 2 s and
        // a move or a turn.
        assert!(!r.replan(false, Some(180.0), feet, 3.0));
        assert!(r.replan(true, Some(180.0), feet, 3.0));
        assert!(!r.replan(true, Some(180.0), feet, 3.5));
        assert!(!r.replan(true, Some(180.0), feet, 6.0));
        assert!(r.replan(true, Some(180.0), [100.0, 0.0, 0.0], 6.0));
        assert!(r.replan(true, Some(0.0), [100.0, 0.0, 0.0], 8.5));
    }

    /// A mesh from triangles given by corner points (shared corners
    /// merged), neighbour words from shared edges, no links.
    fn mesh(tris: &[[[f32; 3]; 3]]) -> Navmesh {
        let mut vertices: Vec<[f32; 3]> = Vec::new();
        let mut idx = |p: [f32; 3]| -> u16 {
            if let Some(i) = vertices.iter().position(|v| *v == p) {
                return i as u16;
            }
            vertices.push(p);
            (vertices.len() - 1) as u16
        };
        let tv: Vec<[u16; 3]> = tris.iter().map(|t| t.map(&mut idx)).collect();
        let edge_of = |t: [u16; 3], e: usize| {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            (a.min(b), a.max(b))
        };
        let triangles = tv
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut edges = [-1i16; 3];
                for (e, slot) in edges.iter_mut().enumerate() {
                    let me = edge_of(*t, e);
                    for (j, u) in tv.iter().enumerate() {
                        if j != i && (0..3).any(|f| edge_of(*u, f) == me) {
                            *slot = j as i16;
                        }
                    }
                }
                fo4_nav::Triangle {
                    vertices: *t,
                    edges,
                    word: 0.0,
                    flags: [0; 5],
                }
            })
            .collect();
        Navmesh {
            version: fo4_nav::VERSION,
            magic: fo4_nav::MAGIC,
            world: 0,
            parent: 0,
            vertices,
            triangles,
            edge_links: Vec::new(),
            doors: Vec::new(),
            cover: Vec::new(),
            cover_map: Vec::new(),
            waypoints: Vec::new(),
            grid: fo4_nav::Grid {
                divisions: 0,
                size: [0.0; 2],
                min: [0.0; 3],
                max: [0.0; 3],
                starts: Vec::new(),
                triangles: Vec::new(),
            },
            parts: fo4_nav::Parts::default(),
        }
    }

    /// Two squares of floor, joined by a narrow neck at the far end of a
    /// wall between them: the straight line from one square to the other
    /// crosses the wall; the way turns at the neck.
    fn u_floor() -> Navmesh {
        let q = |x0: f32, y0: f32, x1: f32, y1: f32| {
            [
                [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0]],
                [[x0, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
            ]
        };
        let mut t = Vec::new();
        // Left strip x 0..100, y 0..1000; right strip x 300..400; neck at
        // the top joining them, y 900..1000, x 100..300.
        for y in 0..10 {
            let y0 = y as f32 * 100.0;
            t.extend(q(0.0, y0, 100.0, y0 + 100.0));
            t.extend(q(300.0, y0, 400.0, y0 + 100.0));
        }
        t.extend(q(100.0, 900.0, 200.0, 1000.0));
        t.extend(q(200.0, 900.0, 300.0, 1000.0));
        mesh(&t)
    }

    /// `timeline_move_walks_navmesh_v1` (the sixty-second round): an
    /// actor's way onto a raised floor whose place is stored under that
    /// floor ends on the floor's meshes, not at the stored height; a point
    /// off the meshes keeps its own height.
    #[test]
    fn an_actors_way_ends_on_its_meshes_height_not_its_stored_one() {
        let q = |x0: f32, x1: f32, z: f32| {
            [
                [[x0, 0.0, z], [x1, 0.0, z], [x1, 100.0, z]],
                [[x0, 0.0, z], [x1, 100.0, z], [x0, 100.0, z]],
            ]
        };
        // Level floor from x 0 to 200, a floor raised 46 units from 200 to
        // 300 (no ramp: only the heights are read here).
        let mut t = Vec::new();
        t.extend(q(0.0, 100.0, 0.0));
        t.extend(q(100.0, 200.0, 0.0));
        t.extend(q(200.0, 300.0, 46.0));
        let m = mesh(&t);
        let points = vec![[10.0, 50.0, 0.0], [250.0, 50.0, 46.0], [290.0, 50.0, 0.0]];
        let h = actor_heights(&[&m], points);
        assert_eq!(h.first(), Some(&[10.0, 50.0, 0.0]));
        let last = h.last().unwrap();
        assert_eq!([last[0], last[1]], [290.0, 50.0]);
        assert!((last[2] - 46.0).abs() < 1e-6, "{h:?}");
        // Every point past the raised floor's edge stands on it.
        assert!(h
            .iter()
            .filter(|p| p[0] > 200.5)
            .all(|p| (p[2] - 46.0).abs() < 1e-6));
        // A place far off the meshes keeps its stored height.
        let off = actor_heights(&[&m], vec![[10.0, 50.0, 0.0], [10.0, 900.0, -30.0]]);
        assert_eq!(off.last(), Some(&[10.0, 900.0, -30.0]));
    }

    #[test]
    fn the_way_turns_where_the_meshes_go_round_and_the_line_names_that_turn() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let from = [50.0, 50.0, 0.0];
        let to = [350.0, 50.0, 0.0];
        let w = way_with(vec![&m], |_, _| None, from, to, &[], &b).unwrap();
        // Up the left strip, across the neck, down the right one: well
        // over the 300 units of the straight line.
        assert!(w.length > 1600.0, "{w:?}");
        assert!(w.points.len() >= 4);
        let t = next_turn(&w.points, from).unwrap();
        // The first turn is up at the neck, not toward the goal.
        assert!(t.at[1] >= 800.0, "{t:?}");
        assert!(!t.last);
        assert!((t.left - w.length).abs() < 1.0);
        // Past the neck the next turn is the goal itself.
        let t2 = next_turn(&w.points, [350.0, 700.0, 0.0]).unwrap();
        assert!(t2.last);
        assert_eq!(t2.at, w.points[w.points.len() - 1]);
    }

    /// The 39th F's way back: short legs each their own cue. A leg on
    /// shorter than a few steps is folded into the next turn while the
    /// folded corner stays near the straight line; a long leg is not.
    #[test]
    fn a_short_leg_is_folded_into_the_next_turn() {
        let feet = [0.0, 0.0, 0.0];
        // A jog of 40 units at 500, then on to 900.
        let jog = [
            feet,
            [500.0, 0.0, 0.0],
            [540.0, 30.0, 0.0],
            [900.0, 30.0, 0.0],
            [900.0, 800.0, 0.0],
        ];
        let t = next_turn_folding(&jog, feet, true, false).unwrap();
        assert_eq!(t.at, [540.0, 30.0, 0.0], "{t:?}");
        // The way left counts from the feet to that corner and on.
        assert!((t.left - (ground(feet, [540.0, 30.0, 0.0]) + 360.0 + 770.0)).abs() < 1e-6);
        // Since the forty-third round the straight run after the jog is
        // folded too: the jog's corners lie near the line to its end.
        let t = next_turn(&jog, feet).unwrap();
        assert_eq!(t.at, [900.0, 30.0, 0.0], "{t:?}");
        assert!((t.left - (ground(feet, [900.0, 30.0, 0.0]) + 770.0)).abs() < 1e-6);
        // A long leg after the corner: no fold.
        let long = [feet, [500.0, 0.0, 0.0], [500.0, 400.0, 0.0]];
        assert_eq!(next_turn(&long, feet).unwrap().at, [500.0, 0.0, 0.0]);
        // A short leg, but its corner far off the line to the one after
        // (a doorway's turn): no fold.
        let door = [
            feet,
            [500.0, 0.0, 0.0],
            [500.0, 100.0, 0.0],
            [0.0, 100.0, 0.0],
        ];
        assert_eq!(next_turn(&door, feet).unwrap().at, [500.0, 0.0, 0.0]);
    }

    /// The 41st F's way up the hill: long legs bending a little left and
    /// right by turns, each its own cue. Every corner within a few steps
    /// of the straight line to a farther one is folded into it; the first
    /// corner that bends away more is named.
    #[test]
    fn corners_near_the_straight_line_are_folded_whatever_their_legs() {
        let feet = [0.0, 0.0, 0.0];
        let zigzag = [
            feet,
            [300.0, 30.0, 0.0],
            [600.0, -20.0, 0.0],
            [900.0, 25.0, 0.0],
            [1200.0, 0.0, 0.0],
            [1200.0, 600.0, 0.0],
        ];
        let t = next_turn(&zigzag, feet).unwrap();
        assert_eq!(t.at, [1200.0, 0.0, 0.0], "{t:?}");
        // Round 42's folding named the first bend.
        let old = next_turn_folding(&zigzag, feet, true, false).unwrap();
        assert_eq!(old.at, [300.0, 30.0, 0.0]);
        // A bend farther off than FOLD_OFF is still named.
        let bend = [feet, [300.0, 100.0, 0.0], [600.0, 0.0, 0.0]];
        assert_eq!(next_turn(&bend, feet).unwrap().at, [300.0, 100.0, 0.0]);
        // A turn about a hundred units off (stopped short of it or beside
        // it): the one after it is named (TURN_REACHED); round 42 named it
        // again.
        let square = [
            feet,
            [500.0, 0.0, 0.0],
            [500.0, 500.0, 0.0],
            [1000.0, 500.0, 0.0],
        ];
        let near = [420.0, 30.0, 0.0];
        assert_eq!(next_turn(&square, near).unwrap().at, [500.0, 500.0, 0.0]);
        assert_eq!(
            next_turn_folding(&square, near, true, false).unwrap().at,
            [500.0, 0.0, 0.0]
        );
    }

    /// Holds at one place add up across a step back; a hold elsewhere
    /// starts again; a cleared tally starts from nothing.
    #[test]
    fn holds_at_one_place_add_up() {
        let mut h = HeldTally::default();
        let p = [100.0, 0.0, 0.0];
        assert_eq!(h.update(Some(p), 10.0), 0.0);
        assert!((h.update(Some(p), 11.0) - 1.0).abs() < 1e-9);
        assert!((h.update(None, 11.5) - 1.0).abs() < 1e-9);
        // Back at the hold a second later, held another 0.8 s.
        assert!((h.update(Some([110.0, 5.0, 0.0]), 12.5) - 1.0).abs() < 1e-9);
        assert!((h.update(Some(p), 13.3) - 1.8).abs() < 1e-9);
        h.clear();
        assert!((h.update(Some(p), 13.5) - 0.2).abs() < 1e-9);
        // Holds 80 units apart (a person between two of them) add up.
        assert!((h.update(Some([180.0, 0.0, 0.0]), 13.9) - 0.6).abs() < 1e-9);
        assert_eq!(h.update(Some([400.0, 0.0, 0.0]), 14.0), 0.0);
    }

    /// The round-41 pocket past the lift yard: the walker held at a fence
    /// at its feet, and every way asked there left through the triangles
    /// about the start, never left out, and the held place. Since the
    /// forty-third round those of them lying toward a place refused at the
    /// feet are left out with it, and the way goes round.
    #[test]
    fn a_place_refused_at_the_feet_is_not_passed_through_the_start_s_triangles() {
        let q = |x0: f32, y0: f32, x1: f32, y1: f32| {
            [
                [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0]],
                [[x0, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
            ]
        };
        let mut t = Vec::new();
        // Rows of 100-unit squares below y 100 and a middle row y 100..200
        // whose second square is one long one (x 100..600) beside the
        // walker's.
        for y in -3..1 {
            for x in 0..10 {
                let (x0, y0) = (x as f32 * 100.0, y as f32 * 100.0);
                t.extend(q(x0, y0, x0 + 100.0, y0 + 100.0));
            }
        }
        t.extend(q(0.0, 100.0, 100.0, 200.0));
        t.extend(q(100.0, 100.0, 600.0, 200.0));
        for x in 6..10 {
            let x0 = x as f32 * 100.0;
            t.extend(q(x0, 100.0, x0 + 100.0, 200.0));
        }
        let m = mesh(&t);
        let b = Budget::new(1 << 24);
        let (from, to) = ([90.0, 150.0, 0.0], [950.0, 150.0, 0.0]);
        // Held 40 units ahead.
        let held = [130.0, 150.0, 0.0];
        let w = way_with(vec![&m], |_, _| None, from, to, &[held], &b).unwrap();
        assert!(w.points.iter().any(|p| p[1] < 100.0), "{:?}", w.points);
        // Nothing refused: straight along the long square.
        let w = way_with(vec![&m], |_, _| None, from, to, &[], &b).unwrap();
        assert!(w.points.iter().all(|p| p[1] >= 100.0), "{:?}", w.points);
    }

    /// Too many refused places to pass round: the newer ones are still
    /// passed round, not none (the 39th B's walk past the yard came back
    /// to the meshes' own way, refused, five times a request).
    #[test]
    fn with_no_way_round_every_refused_place_the_newer_ones_still_count() {
        // A ring of 300-unit squares round a hole: along the bottom, or
        // up, across the top and down.
        let q = |x0: f32, y0: f32| {
            let (x1, y1) = (x0 + 300.0, y0 + 300.0);
            [
                [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0]],
                [[x0, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
            ]
        };
        let mut t = Vec::new();
        for (x, y) in [
            (0, 0),
            (1, 0),
            (2, 0),
            (0, 1),
            (2, 1),
            (0, 2),
            (1, 2),
            (2, 2),
        ] {
            t.extend(q(x as f32 * 300.0, y as f32 * 300.0));
        }
        let m = mesh(&t);
        let b = Budget::new(1 << 24);
        let (from, to) = ([150.0, 150.0, 0.0], [750.0, 150.0, 0.0]);
        let plain = way_with(vec![&m], |_, _| None, from, to, &[], &b).unwrap();
        let bottom = [450.0, 150.0, 0.0];
        assert!(
            plain.points.iter().all(|p| p[1] < 300.0),
            "{:?}",
            plain.points
        );
        // An old place at the goal closes every way; a newer one on the
        // bottom: the way goes round the newer alone, over the top.
        let old = [750.0, 160.0, 0.0];
        let w = way_with(vec![&m], |_, _| None, from, to, &[old, bottom], &b).unwrap();
        assert!(w.points.iter().any(|p| p[1] > 600.0), "{:?}", w.points);
    }

    /// Doors open and actors move: a place one of them held is not kept.
    #[test]
    fn a_place_held_by_a_door_or_an_actor_is_not_kept() {
        assert!(kept_kind(Some(*b"REFR"), Some(*b"STAT")));
        assert!(kept_kind(None, None));
        assert!(!kept_kind(Some(*b"REFR"), Some(*b"DOOR")));
        assert!(!kept_kind(Some(*b"ACHR"), Some(*b"NPC_")));
        assert!(!kept_kind(Some(*b"ACHR"), None));
    }

    /// The 39th B's back yard: a place refused is kept for the session in
    /// its space, once, at most `KEPT`, the oldest first out.
    #[test]
    fn a_refused_place_is_kept_for_the_session_in_its_space() {
        let a = FormKey {
            plugin: "a.esm".into(),
            object_id: 0x3c,
        };
        let b = FormKey {
            plugin: "a.esm".into(),
            object_id: 0x3d,
        };
        let mut r = Refused::default();
        assert!(r.is_empty());
        assert!(r.remember(&a, [100.0, 0.0, 0.0]));
        assert!(!r.remember(&a, [110.0, 5.0, 0.0]), "the same place");
        assert!(r.remember(&a, [100.0, 0.0, 900.0]), "another floor");
        assert!(r.remember(&b, [100.0, 0.0, 0.0]));
        assert_eq!(r.of(&a).len(), 2);
        assert_eq!(r.of(&b), vec![[100.0, 0.0, 0.0]]);
        assert_eq!(r.of(&a), vec![[100.0, 0.0, 0.0], [100.0, 0.0, 900.0]]);
        assert_eq!(r.len(), 3);
        for i in 0..Refused::KEPT + 5 {
            r.remember(&b, [1000.0 + 100.0 * i as f64, 0.0, 0.0]);
        }
        assert_eq!(r.of(&b).len(), Refused::KEPT);
        assert!(
            !r.of(&b).contains(&[100.0, 0.0, 0.0]),
            "the oldest first out"
        );
    }

    /// The 39th F's `343 units to the left` then `341 units to the
    /// right`: a newer answer asked as the walker walked on does not
    /// replace the shown way unless it is shorter by more than
    /// `KEEP_SHORTER` or the feet left the shown way.
    #[test]
    fn the_shown_way_stays_unless_a_newer_one_is_shorter_or_the_feet_left_it() {
        let shown = [[0.0, 0.0, 0.0], [400.0, 300.0, 0.0], [400.0, 2000.0, 0.0]];
        let other = [[150.0, 100.0, 0.0], [600.0, 0.0, 0.0], [400.0, 2000.0, 0.0]];
        let feet = [150.0, 100.0, 0.0];
        assert!(off_way(&shown, feet) < KEEP_OFF_WAY);
        // The other way is longer from the feet: the shown one stays.
        assert!(keeps_shown(&shown, &other, feet));
        // Much shorter: taken.
        let short = [
            [150.0, 100.0, 0.0],
            [400.0, 900.0, 0.0],
            [400.0, 1200.0, 0.0],
        ];
        assert!(!keeps_shown(&shown, &short, feet));
        // The feet 200 units off the shown way: taken.
        let off = [350.0, -100.0, 0.0];
        assert!(off_way(&shown, off) > KEEP_OFF_WAY);
        assert!(!keeps_shown(&shown, &other, off));
        // A newer answer the check refused: the shown way stays even
        // against a shorter one, while the feet are on it.
        assert!(keeps_shown_over(&shown, &short, feet, true));
        assert!(!keeps_shown_over(&shown, &short, feet, false));
        assert!(!keeps_shown_over(&shown, &short, off, true));
    }

    /// The lift's yard in the 47th L and the sloppy walks of the
    /// forty-eighth round: a refused short way gave way to a refused way
    /// round half as long again. Of two refused ways the shorter one stays,
    /// up to `KEEP_OFF_WAY_FAR` off it; a clearly shorter newer one is
    /// taken.
    #[test]
    fn a_refused_way_stays_over_a_longer_refused_one() {
        let shown = [[0.0, 0.0, 0.0], [0.0, 1000.0, 0.0], [0.0, 2000.0, 0.0]];
        let round = [
            [0.0, 0.0, 0.0],
            [-1500.0, 0.0, 0.0],
            [-1500.0, 2000.0, 0.0],
            [0.0, 2000.0, 0.0],
        ];
        let feet = [250.0, 300.0, 0.0];
        assert!(off_way(&shown, feet) > KEEP_OFF_WAY);
        assert!(keeps_refused_shown(&shown, &round, feet));
        // Before the forty-ninth round only an unrefused shown way stayed
        // and only within KEEP_OFF_WAY over a refused answer.
        assert!(!keeps_shown_over(&shown, &round, feet, true));
        // Too far off it, or a newer way clearly shorter: the newer one.
        assert!(!keeps_refused_shown(&shown, &round, [500.0, 300.0, 0.0]));
        let much = [[250.0, 300.0, 0.0], [250.0, 320.0, 0.0]];
        assert!(!keeps_refused_shown(&shown, &much, feet));
        // The way round is more than JUMP_MOST times the shown one's rest.
        assert!(much_longer(&shown, &round, feet));
        assert!(!much_longer(&shown, &shown, feet));
        // Over a newer way the check passes: only while the hold is far on.
        assert!(keeps_refused_far(&shown, &round, feet, [0.0, 1900.0, 0.0]));
        assert!(!keeps_refused_far(&shown, &round, feet, [0.0, 500.0, 0.0]));
    }

    /// A held place counts down along the way and is gone once passed or
    /// when the way runs more than `HOLD_KEPT_OFF` from it.
    #[test]
    fn a_held_place_counts_down_along_the_way_until_passed() {
        let w = [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]];
        let at = [400.0, 30.0, 0.0];
        assert!((ahead_along(&w, [0.0; 3], at).unwrap() - 400.0).abs() < 1e-6);
        assert!((ahead_along(&w, [300.0, 0.0, 0.0], at).unwrap() - 100.0).abs() < 1e-6);
        assert_eq!(ahead_along(&w, [450.0, 0.0, 0.0], at), None);
        assert_eq!(ahead_along(&w, [0.0; 3], [400.0, 200.0, 0.0]), None);
        let space = FormKey {
            plugin: "a.esm".into(),
            object_id: 0x3c,
        };
        let h = HoldSaid {
            space: space.clone(),
            at,
            side: None,
        };
        assert!(h.left(&space, &w, [100.0, 0.0, 0.0]).is_some());
        let other = FormKey {
            plugin: "a.esm".into(),
            object_id: 0x3d,
        };
        assert_eq!(h.left(&other, &w, [100.0, 0.0, 0.0]), None);
    }

    #[test]
    fn the_ways_corners_stand_clear_of_the_edge_they_turn_round() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let w = way_with(
            vec![&m],
            |_, _| None,
            [50.0, 50.0, 0.0],
            [350.0, 50.0, 0.0],
            &[],
            &b,
        )
        .unwrap();
        // The neck's inner corners (the wall's ends) at (100, 900) and
        // (300, 900): no corner of the way within 40 units of either.
        for p in &w.points[1..w.points.len() - 1] {
            for c in [[100.0, 900.0], [300.0, 900.0]] {
                assert!(
                    (p[0] - c[0]).hypot(p[1] - c[1]) > 40.0,
                    "{p:?} {:?}",
                    w.points
                );
            }
        }
        // Moved toward the portals' other ends: a lone corner on one
        // portal goes halfway at most.
        let mut pts = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0]];
        clear_corners(&mut pts, &[[[10.0, 0.0, 0.0], [10.0, 30.0, 0.0]]], 64.0);
        assert_eq!(pts[1], [10.0, 15.0, 0.0]);
    }

    #[test]
    fn points_off_the_meshes_are_put_on_them_only_within_reach() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        // 150 units outside the left strip: put on it.
        let (_, on) = snap(&[&m], [-150.0, 500.0, 10.0]).unwrap();
        assert!((on[0] - 0.0).abs() < 1e-6 && (on[1] - 500.0).abs() < 1e-6);
        // Far off, or far above: on no mesh.
        assert!(snap(&[&m], [-1000.0, 500.0, 0.0]).is_none());
        assert!(snap(&[&m], [50.0, 500.0, 900.0]).is_none());
        let e = way_with(
            vec![&m],
            |_, _| None,
            [-1000.0, 0.0, 0.0],
            [350.0, 50.0, 0.0],
            &[],
            &b,
        );
        assert!(e.unwrap_err().contains("no stored mesh"));
    }

    /// On the large wooden deck's approach the feet were put on a triangle
    /// 149 units below them, under the deck, and the way went down there:
    /// the feet are put on the meshes at about their height when any lie
    /// within reach (forty-eighth round), else as before.
    #[test]
    fn the_feet_are_put_on_the_meshes_at_their_height_before_those_below() {
        // A low floor under the feet, a deck 149 units up 250 units off.
        let low = mesh(&[[[0.0, -100.0, 0.0], [400.0, -100.0, 0.0], [0.0, 100.0, 0.0]]]);
        let deck = mesh(&[[
            [250.0, -100.0, 149.0],
            [600.0, -100.0, 149.0],
            [250.0, 100.0, 149.0],
        ]]);
        let feet = [50.0, 0.0, 149.0];
        let (n, on) = snap(&[&low, &deck], feet).unwrap();
        assert_eq!((n.mesh, on[2]), (0, 0.0));
        let (n, on) = snap_feet(&[&low, &deck], feet).unwrap();
        assert_eq!(n.mesh, 1, "{on:?}");
        assert!(
            (on[2] - 149.0).abs() < 1e-6 && (on[0] - 250.0).abs() < 1e-6,
            "{on:?}"
        );
        // Nothing at its height: below, as before.
        let (n, _) = snap_feet(&[&low], feet).unwrap();
        assert_eq!(n.mesh, 0);
    }

    /// A place the walking world refused (a post) leaves its triangles
    /// out: on a floor with room round it, the way goes round.
    #[test]
    fn a_refused_place_is_left_out_of_the_next_search() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let (from, to) = ([50.0, 50.0, 0.0], [350.0, 50.0, 0.0]);
        let neck = [200.0, 950.0, 0.0];
        assert!(way_with(vec![&m], |_, _| None, from, to, &[], &b).is_ok());
        let _ = neck;
        // A wide floor: the way passes the refused place by.
        let mut t = Vec::new();
        for i in 0..10 {
            for j in 0..10 {
                let (x, y) = (f32::from(i as u8) * 100.0, f32::from(j as u8) * 100.0);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                ]);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                    [x, y + 100.0, 0.0],
                ]);
            }
        }
        let wide = mesh(&t);
        let (a, z) = ([50.0, 500.0, 0.0], [950.0, 500.0, 0.0]);
        let post = [500.0, 500.0, 0.0];
        let w = way_with(vec![&wide], |_, _| None, a, z, &[post], &b).unwrap();
        let near = w
            .points
            .windows(2)
            .map(|s| ground(nearest_on_segment(post, s[0], s[1]).0, post))
            .fold(f64::INFINITY, f64::min);
        assert!(near > 50.0, "{:?}", w.points);
        let straight = way_with(vec![&wide], |_, _| None, a, z, &[], &b).unwrap();
        let near_plain = straight
            .points
            .windows(2)
            .map(|s| ground(nearest_on_segment(post, s[0], s[1]).0, post))
            .fold(f64::INFINITY, f64::min);
        assert!(near_plain < 50.0, "{:?}", straight.points);
    }

    /// The 35th session's channel: the way waded across where a footbridge
    /// stands further along. With the water's weight the dry way is taken
    /// while one exists; without it, the straight wade.
    #[test]
    fn a_dry_way_is_taken_over_water_while_one_exists() {
        let mut t = Vec::new();
        for i in 0..10 {
            for j in 0..10 {
                let (x, y) = (f32::from(i as u8) * 100.0, f32::from(j as u8) * 100.0);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                ]);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                    [x, y + 100.0, 0.0],
                ]);
            }
        }
        let mut m = mesh(&t);
        // A channel along x from 400 to 600, a bridge across it at y 800.
        for (i, tri) in t.iter().enumerate() {
            let cx = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
            let cy = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
            if (400.0..600.0).contains(&cx) && !(800.0..900.0).contains(&cy) {
                m.triangles[i].flags[0] |= WATER_BIT;
            }
        }
        let b = Budget::new(1 << 24);
        let (a, z) = ([150.0, 150.0, 0.0], [850.0, 150.0, 0.0]);
        let wade = way_weighed(vec![&m], |_, _| None, a, z, &[], 1.0, &b).unwrap();
        assert!(
            wade.points.iter().all(|p| p[1] < 400.0),
            "{:?}",
            wade.points
        );
        let dry = way_weighed(vec![&m], |_, _| None, a, z, &[], WATER_WEIGHT, &b).unwrap();
        assert!(dry.points.iter().any(|p| p[1] > 750.0), "{:?}", dry.points);
        assert!(dry.length > wade.length);
        // The wade crosses the channel once, from about x 400 to 600; the
        // dry way crosses no water.
        assert_eq!(wade.crossings.len(), 1, "{:?}", wade.crossings);
        let [ein, eout] = wade.crossings[0];
        assert!((350.0..=450.0).contains(&ein[0]), "{ein:?}");
        assert!((550.0..=650.0).contains(&eout[0]), "{eout:?}");
        assert!(dry.crossings.is_empty(), "{:?}", dry.crossings);
        // Said from the feet while ahead within the distance, from inside
        // it while in it, not once left behind.
        let (at, l) = crossing_ahead(&wade, [200.0, 150.0, 0.0], CROSSING_SAID_WITHIN).unwrap();
        assert_eq!(at, ein);
        assert!((150.0..=250.0).contains(&l), "{l}");
        assert!(crossing_ahead(&wade, [200.0, 150.0, 0.0], 100.0).is_none());
        assert_eq!(
            crossing_ahead(&wade, [500.0, 150.0, 0.0], CROSSING_SAID_WITHIN)
                .unwrap()
                .1,
            0.0
        );
        assert!(crossing_ahead(&wade, [800.0, 150.0, 0.0], CROSSING_SAID_WITHIN).is_none());
    }

    /// The 41st session's F: the way back from the fork cut across a wooded
    /// slope while a road climbed the same hill. With the off-road weight a
    /// way along the triangles read as road is taken while it is not much
    /// longer; without it, the way across the open ground; and a road far
    /// longer than that is not taken.
    #[test]
    fn a_way_along_the_road_is_taken_while_not_much_longer() {
        let mut t = Vec::new();
        for i in 0..10 {
            for j in 0..10 {
                let (x, y) = (f32::from(i as u8) * 100.0, f32::from(j as u8) * 100.0);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                ]);
                t.push([
                    [x, y, 0.0],
                    [x + 100.0, y + 100.0, 0.0],
                    [x, y + 100.0, 0.0],
                ]);
            }
        }
        let mut m = mesh(&t);
        // A road along the bottom row and up the right column: an L from
        // the walker's corner to the goal's.
        for (i, tri) in t.iter().enumerate() {
            let cx = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
            let cy = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
            if cy < 100.0 || cx > 900.0 {
                m.triangles[i].flags[0] |= ROAD_BIT;
            }
        }
        let b = Budget::new(1 << 24);
        let (a, z) = ([50.0, 50.0, 0.0], [950.0, 950.0, 0.0]);
        let open = way_weighed_roads(vec![&m], |_, _| None, a, z, &[], 1.0, 1.0, &b).unwrap();
        // Without the weight: about the diagonal, across the open ground.
        assert!(open.length < 1400.0, "{}", open.length);
        let road =
            way_weighed_roads(vec![&m], |_, _| None, a, z, &[], 1.0, OFF_ROAD_WEIGHT, &b).unwrap();
        // With it: along the bottom row, then up the right column.
        assert!(
            road.points.iter().all(|p| p[1] <= 100.0 || p[0] >= 900.0),
            "{:?}",
            road.points
        );
        assert!(road.length > open.length);
        // A road more than the weight's times longer is not followed: the
        // walker's corner to a goal across the open ground beside it.
        let (a2, z2) = ([50.0, 550.0, 0.0], [850.0, 550.0, 0.0]);
        let w = way_weighed_roads(vec![&m], |_, _| None, a2, z2, &[], 1.0, OFF_ROAD_WEIGHT, &b)
            .unwrap();
        assert!(w.length < 1000.0, "{:?}", w.points);
    }

    /// A place refused where the walker stands keeps the triangles about it
    /// (the 35th A's walk stood with no way left a few streets from the
    /// house), and with no way round the refused places the meshes' own way
    /// is given.
    #[test]
    fn a_place_refused_at_the_walker_does_not_cut_it_off() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let (from, to) = ([50.0, 50.0, 0.0], [350.0, 50.0, 0.0]);
        let w = way_with(vec![&m], |_, _| None, from, to, &[[52.0, 55.0, 0.0]], &b).unwrap();
        assert!(w.length > 1600.0);
        // The neck refused: no way round it, the meshes' way.
        let neck = [200.0, 950.0, 0.0];
        let w = way_with(vec![&m], |_, _| None, from, to, &[neck], &b).unwrap();
        assert!(w.points.iter().any(|p| p[1] > 800.0));
    }

    #[test]
    fn a_place_on_the_way_is_counted_along_it_from_the_feet() {
        let pts = [[0.0, 0.0, 0.0], [0.0, 400.0, 0.0], [1000.0, 400.0, 0.0]];
        // Up the first leg 400, along the second to x 300: 700 from the
        // start, 600 from y 100, 0 once there.
        assert!((along(&pts, [0.0, 0.0, 0.0], [300.0, 400.0, 0.0]) - 700.0).abs() < 1e-6);
        assert!((along(&pts, [0.0, 100.0, 0.0], [300.0, 400.0, 0.0]) - 600.0).abs() < 1e-6);
        assert!(along(&pts, [300.0, 400.0, 0.0], [300.0, 400.0, 0.0]).abs() < 1e-6);
        // Off the way by 20: the 20 counted.
        assert!((along(&pts, [20.0, 100.0, 0.0], [300.0, 400.0, 0.0]) - 620.0).abs() < 1e-6);
    }

    #[test]
    fn two_meshes_not_joined_give_no_way() {
        let a = mesh(&[[[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]]]);
        let c = mesh(&[[[500.0, 0.0, 0.0], [600.0, 0.0, 0.0], [500.0, 100.0, 0.0]]]);
        let b = Budget::new(1 << 24);
        let e = way_with(
            vec![&a, &c],
            |_, _| None,
            [20.0, 20.0, 0.0],
            [520.0, 20.0, 0.0],
            &[],
            &b,
        );
        assert_eq!(e.unwrap_err(), "no stored way joins them");
    }

    #[test]
    fn the_squares_between_two_points_are_widened_by_the_margin() {
        let s = squares_between([10.0, 10.0, 0.0], [5000.0, 10.0, 0.0], 1);
        // Squares 0 and 1 on x, 0 on y, widened by one: 4 by 3.
        assert_eq!(s.len(), 12);
        assert!(s.contains(&[-1, -1]) && s.contains(&[2, 1]));
    }

    #[test]
    fn the_shown_way_stays_farther_off_it_unless_a_newer_one_is_clearly_shorter() {
        let shown = [[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [2000.0, 2000.0, 0.0]];
        let feet = [500.0, 150.0, 0.0];
        // A newer way about as long as the shown one's rest: kept, 150 off
        // it.
        let same = [feet, [2100.0, 150.0, 0.0], [2000.0, 2000.0, 0.0]];
        assert!(!keeps_shown(&shown, &same, feet));
        assert!(keeps_shown_far(&shown, &same, feet));
        // A newer way clearly shorter: taken.
        let short = [feet, [2000.0, 2000.0, 0.0]];
        assert!(!keeps_shown_far(&shown, &short, feet));
        // Too far off the shown way: taken.
        let far = [500.0, 600.0, 0.0];
        let from_far = [far, [2000.0, 600.0, 0.0], [2000.0, 2000.0, 0.0]];
        assert!(!keeps_shown_far(&shown, &from_far, far));
        // Its rest from the feet: the feet, then its next turn on.
        assert_eq!(rest_from(&shown, feet), vec![feet, shown[1], shown[2]]);
    }
}
