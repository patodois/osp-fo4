#![forbid(unsafe_code)]
//! What the stored navigation meshes give along a walked track, for
//! measurement notes: `route_census MANIFEST TRACK GOALS [STEP]` reads a
//! play track (`SECONDS SPACE X Y Z` lines, as `play-track.txt`) and a
//! goals file (`SECONDS REF...` lines: from that second the displayed
//! objective's targets are those placed references; `SECONDS -`: none),
//! and at a sample every STEP seconds of the track (default 20) and at
//! each change of space prints: the walker's space, the stored meshes
//! about the feet (an interior cell's; a world's 3 by 3 cells), whether
//! the feet are put on a triangle (`fo4_play::route::snap`) and how far,
//! and, when a target stands in the walker's space or a load door of it
//! leads straight to one (`fo4_play::objective`), the way the objective
//! aid's search finds (`fo4_play::route::Cache::way`): its length against
//! the straight line, its corners, the next turn, the search's seconds,
//! or why there is none. A summary by space ends it. Output goes to
//! standard output; it is never versioned. With a fifth argument SECONDS,
//! the way of the first sample at or after that second is printed point by
//! point (`point X Y Z` lines) after its line.
use fo4_core::{Budget, Manifest};
use fo4_play::objective::{aim, doors_toward, place_of, Aim};
use fo4_play::route::{next_turn, snap, Ask, Cache};
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::timeline::{key_text, norm};
use std::collections::BTreeMap;
use std::path::Path;

type E = Box<dyn std::error::Error>;

#[derive(Default)]
struct Sums {
    samples: u64,
    on_mesh: u64,
    asked: u64,
    found: u64,
    longer: u64,
    secs: f64,
}

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "route_census MANIFEST TRACK GOALS [STEP]";
    if a.len() < 3 {
        return Err(usage.into());
    }
    let step: f64 = a.get(3).map(|s| s.parse()).transpose()?.unwrap_or(20.0);
    let mut dump: Option<f64> = a.get(4).map(|s| s.parse()).transpose()?;
    let m = Manifest::load(Path::new(&a[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let cells = fo4_vm::track::Cells::read(&store);
    let mut track: Vec<(f64, FormKey, [f64; 3])> = Vec::new();
    for line in std::fs::read_to_string(&a[1])?.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() != 5 || line.starts_with('#') {
            continue;
        }
        let Some(k) = fo4_vm::player::parse_key(w[1]) else {
            continue;
        };
        track.push((
            w[0].parse()?,
            k,
            [w[2].parse()?, w[3].parse()?, w[4].parse()?],
        ));
    }
    let mut goals: Vec<(f64, Vec<FormKey>)> = Vec::new();
    for line in std::fs::read_to_string(&a[2])?.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.is_empty() || line.starts_with('#') {
            continue;
        }
        let refs = w[1..]
            .iter()
            .filter_map(|s| fo4_vm::player::parse_key(s))
            .collect();
        goals.push((w[0].parse()?, refs));
    }
    let mut places: BTreeMap<FormKey, Option<(FormKey, [f64; 3])>> = BTreeMap::new();
    let mut doors: BTreeMap<(FormKey, FormKey), Vec<[f64; 3]>> = BTreeMap::new();
    let mut cache = Cache::default();
    let mut grids: BTreeMap<FormKey, BTreeMap<[i32; 2], FormKey>> = BTreeMap::new();
    let mut sums: BTreeMap<String, Sums> = BTreeMap::new();
    let mut last: Option<(f64, FormKey)> = None;
    for (t, space, feet) in &track {
        let space = norm(space);
        let due = match &last {
            None => true,
            Some((lt, ls)) => *ls != space || *t >= lt + step,
        };
        if !due {
            continue;
        }
        last = Some((*t, space.clone()));
        let s = sums.entry(key_text(&space)).or_default();
        s.samples += 1;
        // The meshes about the feet.
        let about: Vec<FormKey> =
            if store.kind(&space) == Some(fo4_plugin::typed::CellKind::Interior) {
                vec![space.clone()]
            } else {
                let grid = grids
                    .entry(space.clone())
                    .or_insert_with(|| fo4_play::route::world_cells(&store, &space, &b));
                let sq = fo4_scene::grid::square_of(*feet);
                std::iter::once([0, 0])
                    .chain(fo4_scene::grid::offsets(1))
                    .filter_map(|o| grid.get(&[sq[0] + o[0], sq[1] + o[1]]).cloned())
                    .collect()
            };
        let held: Vec<Vec<fo4_play::route::Mesh>> = about
            .iter()
            .map(|c| fo4_play::route::cell_meshes(&store, c, &b.child()).unwrap_or_default())
            .collect();
        let meshes: Vec<&fo4_nav::Navmesh> = held.iter().flatten().map(|m| &m.mesh).collect();
        let tris: usize = meshes.iter().map(|m| m.triangles.len()).sum();
        let on = snap(&meshes, *feet);
        if on.is_some() {
            s.on_mesh += 1;
        }
        let mut line = format!(
            "{t:.1}\t{}\t{:.0} {:.0} {:.0}\tcells {} meshes {} triangles {}\ton mesh {}",
            key_text(&space),
            feet[0],
            feet[1],
            feet[2],
            about.len(),
            meshes.len(),
            tris,
            match on {
                Some((_, p)) => format!(
                    "yes ({:.0} on the ground, {:.0} in height)",
                    (p[0] - feet[0]).hypot(p[1] - feet[1]),
                    (p[2] - feet[2]).abs()
                ),
                None => "no".into(),
            }
        );
        // The objective's targets at this second.
        let refs = goals
            .iter()
            .rev()
            .find(|g| g.0 <= *t)
            .map(|g| g.1.clone())
            .unwrap_or_default();
        let at: Vec<(FormKey, [f64; 3])> = refs
            .iter()
            .filter_map(|k| {
                places
                    .entry(k.clone())
                    .or_insert_with(|| place_of(&store, &cells, k, &b).ok())
                    .clone()
            })
            .collect();
        let aimed = aim(&space, *feet, &at, |to| {
            doors
                .entry((space.clone(), to.clone()))
                .or_insert_with(|| doors_toward(&store, &cells, &space, to, &b))
                .clone()
        });
        let to = match &aimed {
            Some(Aim::Target(p)) => Some(("target", *p)),
            Some(Aim::Door(p)) => Some(("door", *p)),
            Some(Aim::Elsewhere) => {
                line += "\tobjective elsewhere";
                None
            }
            None => None,
        };
        let mut points = String::new();
        if let Some((what, to)) = to {
            s.asked += 1;
            let straight = (to[0] - feet[0]).hypot(to[1] - feet[1]);
            let started = std::time::Instant::now();
            let ask = Ask {
                space: space.clone(),
                from: *feet,
                to,
                avoid: Vec::new(),
                wet: 1.0,
                off_road: 1.0,
                ahead: None,
                after_return: false,
            };
            let r = cache.way(&store, &ask, &b.child());
            let secs = started.elapsed().as_secs_f64();
            s.secs += secs;
            match r {
                Ok(w) => {
                    s.found += 1;
                    if w.length > straight * 1.1 {
                        s.longer += 1;
                    }
                    let turn = next_turn(&w.points, *feet);
                    if dump.is_some_and(|d| *t >= d) {
                        dump = None;
                        for p in &w.points {
                            points += &format!("point {:.1} {:.1} {:.1}\n", p[0], p[1], p[2]);
                        }
                    }
                    line += &format!(
                        "\t{what} {straight:.0} straight: way {:.0} ({:.2}x), {} corners, next turn {} ({} cells, {} meshes, {} triangles, put on {:.0}/{:.0}, {:.2} s)",
                        w.length,
                        w.length / straight.max(1.0),
                        w.points.len().saturating_sub(2),
                        match turn {
                            Some(tn) => format!(
                                "{:.0} away{}",
                                (tn.at[0] - feet[0]).hypot(tn.at[1] - feet[1]),
                                if tn.last { " (the end)" } else { "" }
                            ),
                            None => "-".into(),
                        },
                        w.cells,
                        w.meshes,
                        w.triangles,
                        w.snapped[0],
                        w.snapped[1],
                        secs
                    );
                }
                Err(e) => {
                    line += &format!("\t{what} {straight:.0} straight: no way: {e} ({secs:.2} s)")
                }
            }
        }
        println!("{line}");
        print!("{points}");
    }
    println!("# by space: samples, feet on a stored mesh, ways asked, found, longer than the straight line by 10%, search seconds");
    for (k, s) in &sums {
        println!(
            "{k}\t{}\t{}\t{}\t{}\t{}\t{:.2}",
            s.samples, s.on_mesh, s.asked, s.found, s.longer, s.secs
        );
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("route_census: {e}");
        std::process::exit(1);
    }
}
