#![forbid(unsafe_code)]
//! Measurement only (for notes; outputs never versioned): whether the
//! stored navigation meshes join along a walked track. `mesh_join_probe
//! MANIFEST WORLD TRACK T0 T1 STEP X Y Z` reads the exterior cells of world
//! WORLD whose grid squares the track's samples between seconds T0 and T1
//! and the point (X, Y, Z) span (two squares wider), joins their meshes as
//! the objective aid's search does (`fo4_play::route`: neighbour words and
//! kind-0 edge links) and again with every edge-link kind, and prints for a
//! sample every STEP seconds the triangle the feet are put on
//! (`route::snap`), its open edges and its connected component in both
//! graphs, and the point's component. Where the component changes from one
//! sample to the next, the two triangles' edges are printed with what lies
//! across each.
use fo4_core::{Budget, Manifest};
use fo4_nav::{Edge, NavGraph, NodeId};
use fo4_play::route::{self, Mesh};
use fo4_plugin::typed::Store;
use fo4_scene::timeline::{key_text, norm};
use std::collections::HashMap;
use std::path::Path;

type E = Box<dyn std::error::Error>;

/// A triangle's component in the kind-0 graph and in the graph of every kind.
type Components = (Option<u32>, Option<u32>);

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "mesh_join_probe MANIFEST WORLD TRACK T0 T1 STEP X Y Z";
    let [manifest, world, track, t0, t1, step, x, y, z] = a.as_slice() else {
        return Err(usage.into());
    };
    let (t0, t1, step): (f64, f64, f64) = (t0.parse()?, t1.parse()?, step.parse()?);
    let goal = [x.parse()?, y.parse()?, z.parse()?];
    let world = fo4_vm::player::parse_key(world).ok_or("bad WORLD key")?;
    let m = Manifest::load(Path::new(manifest))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let mut samples: Vec<(f64, [f64; 3])> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    for line in std::fs::read_to_string(track)?.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() != 5 || line.starts_with('#') {
            continue;
        }
        let t: f64 = w[0].parse()?;
        if t < t0 || t > t1 || t < last + step {
            continue;
        }
        last = t;
        samples.push((t, [w[2].parse()?, w[3].parse()?, w[4].parse()?]));
    }
    let grid = route::world_cells(&store, &norm(&world), &b);
    let mut squares = std::collections::BTreeSet::new();
    for (_, p) in &samples {
        for s in route::squares_between(*p, goal, route::MARGIN) {
            squares.insert(s);
        }
    }
    let mut held: Vec<Mesh> = Vec::new();
    for s in &squares {
        if let Some(c) = grid.get(s) {
            held.extend(route::cell_meshes(&store, c, &b.child()).unwrap_or_default());
        }
    }
    let index: HashMap<_, usize> = held
        .iter()
        .enumerate()
        .map(|(i, m)| (norm(&m.key), i))
        .collect();
    let resolve = |mi: usize, id: u32| {
        let m = &held[mi];
        let k = store
            .order()
            .remap(m.plugin, id, &m.key.plugin, 0)
            .ok()
            .flatten()?;
        index.get(&norm(&k)).copied()
    };
    let meshes: Vec<&fo4_nav::Navmesh> = held.iter().map(|m| &m.mesh).collect();
    let g0 = NavGraph::build(meshes.clone(), resolve, |k| k == route::LINK_KIND, &b)?;
    let ga = NavGraph::build(meshes.clone(), resolve, |_| true, &b)?;
    let (c0, _) = g0.components(&b)?;
    let (ca, _) = ga.components(&b)?;
    let flat = |g: &NavGraph, n: NodeId| -> Option<u32> {
        (0..g.node_count() as u32).find(|i| g.node(*i) == n)
    };
    println!(
        "{} squares, {} meshes, {} triangles; kind-0 graph {:?}; every kind {:?}",
        squares.len(),
        held.len(),
        meshes.iter().map(|m| m.triangles.len()).sum::<usize>(),
        g0.stats,
        ga.stats
    );
    let goal_on = route::snap_within(&meshes, goal, route::GOAL_REACH, route::GOAL_RISE);
    let comp = |n: NodeId| {
        let i = flat(&g0, n);
        (i.map(|i| c0[i as usize]), i.map(|i| ca[i as usize]))
    };
    if let Some((n, on)) = goal_on {
        println!(
            "point on mesh {} triangle {} at {:.0},{:.0},{:.0}: components {:?}",
            key_text(&held[n.mesh as usize].key),
            n.triangle,
            on[0],
            on[1],
            on[2],
            comp(n)
        );
    }
    let describe = |n: NodeId| {
        let m = meshes[n.mesh as usize];
        let t = &m.triangles[usize::from(n.triangle)];
        let mut out = String::new();
        for e in 0..3 {
            let [va, vb] = t.edge_vertices(e);
            let (pa, pb) = (m.vertices[usize::from(va)], m.vertices[usize::from(vb)]);
            let what = match t.edge(e, m.triangles.len(), m.edge_links.len()) {
                Edge::Open => "open".to_string(),
                Edge::Triangle(u) => format!("triangle {u}"),
                Edge::Link(k) => {
                    let l = m.edge_links[usize::from(k)];
                    format!(
                        "link kind {} to {:08X} triangle {}",
                        l.kind, l.navmesh, l.triangle
                    )
                }
                Edge::Invalid(w) => format!("invalid {w}"),
            };
            out.push_str(&format!(
                "\n\t  edge {e} {:.0},{:.0},{:.0} - {:.0},{:.0},{:.0}: {what}",
                pa[0], pa[1], pa[2], pb[0], pb[1], pb[2]
            ));
        }
        out
    };
    let mut prev: Option<(NodeId, Components)> = None;
    for (t, p) in &samples {
        match route::snap(&meshes, *p) {
            Some((n, on)) => {
                let c = comp(n);
                let tri = &meshes[n.mesh as usize].triangles[usize::from(n.triangle)];
                println!(
                    "{t:.1}\tfeet {:.0},{:.0},{:.0}\tmesh {} triangle {} (put {:.0} off)\tcomponents {:?}\tbyte 16 {:#04x}{}",
                    p[0],
                    p[1],
                    p[2],
                    key_text(&held[n.mesh as usize].key),
                    n.triangle,
                    (on[0] - p[0]).hypot(on[1] - p[1]),
                    c,
                    tri.flags[0],
                    if tri.flags[0] & route::WATER_BIT != 0 { " (read as water)" } else { "" }
                );
                if let Some((pn, pc)) = prev {
                    if pc.0 != c.0 {
                        println!(
                            "\tchange of kind-0 component between triangle {} of {} and triangle {} of {}:{}{}",
                            pn.triangle,
                            key_text(&held[pn.mesh as usize].key),
                            n.triangle,
                            key_text(&held[n.mesh as usize].key),
                            describe(pn),
                            describe(n)
                        );
                    }
                }
                prev = Some((n, c));
            }
            None => println!(
                "{t:.1}\tfeet {:.0},{:.0},{:.0}\ton no mesh",
                p[0], p[1], p[2]
            ),
        }
    }
    // `FO4_PROBE_WAY=X,Y,Z[;X,Y,Z...]`: the search's way from the first
    // point to the point (X, Y, Z) of the arguments over these meshes, and
    // the ways through each further point in turn, with their lengths.
    if let Ok(v) = std::env::var("FO4_PROBE_WAY") {
        let pts: Vec<[f64; 3]> = v
            .split(';')
            .filter_map(|p| {
                let c: Vec<f64> = p.split(',').filter_map(|x| x.parse().ok()).collect();
                (c.len() == 3).then(|| [c[0], c[1], c[2]])
            })
            .collect();
        let refs: Vec<&Mesh> = held.iter().collect();
        let way = |a: [f64; 3], z: [f64; 3]| {
            route::way_over(
                &refs,
                &store,
                a,
                z,
                &[],
                route::WATER_WEIGHT,
                1.0,
                &b.child(),
            )
        };
        if let Some(first) = pts.first() {
            match way(*first, goal) {
                Ok(w) => {
                    println!(
                        "way straight to the point: {:.0} units, {} corners",
                        w.length,
                        w.points.len()
                    );
                    for p in &w.points {
                        println!("\tpoint {:.0} {:.0} {:.0}", p[0], p[1], p[2]);
                    }
                }
                Err(e) => println!("way straight to the point: {e}"),
            }
            let mut legs: Vec<[f64; 3]> = pts.clone();
            legs.push(goal);
            let mut total = 0.0;
            for l in legs.windows(2) {
                match way(l[0], l[1]) {
                    Ok(w) => {
                        total += w.length;
                        println!(
                            "way {:.0},{:.0} to {:.0},{:.0}: {:.0} units, {} corners",
                            l[0][0],
                            l[0][1],
                            l[1][0],
                            l[1][1],
                            w.length,
                            w.points.len()
                        );
                    }
                    Err(e) => println!(
                        "way {:.0},{:.0} to {:.0},{:.0}: {e}",
                        l[0][0], l[0][1], l[1][0], l[1][1]
                    ),
                }
            }
            println!("through the points: {total:.0} units");
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
