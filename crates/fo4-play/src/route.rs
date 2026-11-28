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

/// [`snap`] with the reach and rise given.
pub fn snap_within(
    meshes: &[&Navmesh],
    p: [f64; 3],
    reach: f64,
    rise_most: f64,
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
            if h > reach || rise > rise_most {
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
}

/// The way from `from` to `to` over `meshes` (`resolve` maps an edge
/// link's stored navmesh FormID, read from mesh `i`, to a mesh index).
pub fn way_over(
    meshes: &[&Mesh],
    store: &Store,
    from: [f64; 3],
    to: [f64; 3],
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
    way_with(
        meshes.iter().map(|m| &m.mesh).collect(),
        resolve,
        from,
        to,
        b,
    )
}

/// [`way_over`] on bare meshes with the caller's link resolution.
pub fn way_with(
    meshes: Vec<&Navmesh>,
    resolve: impl Fn(usize, u32) -> Option<usize>,
    from: [f64; 3],
    to: [f64; 3],
    b: &Budget,
) -> Result<Way, String> {
    let triangles = meshes.iter().map(|m| m.triangles.len()).sum();
    let n = meshes.len();
    let (s, start) = snap(&meshes, from).ok_or("the walker stands on no stored mesh")?;
    let (g, goal) = snap_within(&meshes, to, GOAL_REACH, GOAL_RISE)
        .ok_or("the aimed point is on no stored mesh")?;
    let graph =
        NavGraph::build(meshes, resolve, |k| k == LINK_KIND, b).map_err(|e| e.to_string())?;
    let c = graph
        .find_path_between(s, start, g, goal, b)
        .map_err(|e| match e {
            fo4_nav::PathError::NoPath { .. } => "no stored way joins them".to_string(),
            other => format!("{other:?}"),
        })?;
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
    })
}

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
/// them (the aimed point at the latest), whether it is the way's end, and
/// the way left from the feet (to that corner and on along the way).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub at: [f64; 3],
    pub last: bool,
    pub left: f64,
}

pub fn next_turn(points: &[[f64; 3]], feet: [f64; 3]) -> Option<Turn> {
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
    while k + 1 < points.len() && ground(feet, points[k]) < ARRIVE {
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

/// A request: the walker's space, its feet and the aimed point.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub space: FormKey,
    pub from: [f64; 3],
    pub to: [f64; 3],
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
    /// between the two points (widened once when no way is found).
    pub fn way(&mut self, store: &Store, ask: &Ask, b: &Budget) -> Result<Way, String> {
        let b = &b.child();
        match store.kind(&ask.space) {
            Some(CellKind::Interior) => {
                let ms = self.meshes(store, &ask.space, b);
                let refs: Vec<&Mesh> = ms.iter().collect();
                let mut w = way_over(&refs, store, ask.from, ask.to, b)?;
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
                    last = way_over(&refs, store, ask.from, ask.to, &b.child()).map(|mut w| {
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

/// An answer: the request and the way or why there is none, with the
/// search's wall seconds.
pub type Answer = (Ask, Result<Way, String>, f64);

/// One thread that finds the way for the newest of what it is asked
/// (older requests still queued are dropped), with records of its own.
pub struct Router {
    to: Option<Sender<Ask>>,
    from: Receiver<Answer>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Requests sent, answers taken.
    pub counts: [u64; 2],
}

impl Router {
    /// Starts the thread; its records are opened there from `m`.
    pub fn spawn(m: Manifest) -> Result<Self, String> {
        let (to, requests) = channel::<Ask>();
        let (answers, from) = channel::<Answer>();
        let thread = std::thread::Builder::new()
            .name("play objective route".into())
            .spawn(move || {
                let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))
                    .map_err(|e| e.to_string());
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

    #[test]
    fn the_way_turns_where_the_meshes_go_round_and_the_line_names_that_turn() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let from = [50.0, 50.0, 0.0];
        let to = [350.0, 50.0, 0.0];
        let w = way_with(vec![&m], |_, _| None, from, to, &b).unwrap();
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

    #[test]
    fn the_ways_corners_stand_clear_of_the_edge_they_turn_round() {
        let m = u_floor();
        let b = Budget::new(1 << 24);
        let w = way_with(
            vec![&m],
            |_, _| None,
            [50.0, 50.0, 0.0],
            [350.0, 50.0, 0.0],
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
            &b,
        );
        assert!(e.unwrap_err().contains("no stored mesh"));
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
}
