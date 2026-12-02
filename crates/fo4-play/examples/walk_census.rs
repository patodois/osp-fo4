#![forbid(unsafe_code)]
//! Measurement only (for notes; outputs never versioned): every change of
//! an actor's place in a run timeline (`fo4_scene::timeline::walk::moves`)
//! and what `timeline_move_walks_navmesh_v1` makes of it: a walk along the
//! way `fo4_play::route::Cache::actor_way` finds (its units, and its seconds
//! at the speed given), or a jump and why (a place open, another space, a
//! place off the meshes, no way, a way too long).
//!
//! ```text
//! walk_census MANIFEST TIMELINE SPEED
//! ```
//!
//! One line a change: second, actor, walk or jump, units on the ground
//! between the two places, way units, seconds, why; then the counts. With
//! `FO4_WALK_CENSUS_POINTS=1` each walk's points follow its line.
use fo4_core::{Budget, Manifest};
use fo4_plugin::typed::Store;
use fo4_scene::timeline::{self as tl, walk};
use std::collections::BTreeMap;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn main() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "walk_census MANIFEST TIMELINE SPEED";
    if a.len() != 3 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let timeline = tl::Timeline::parse(&std::fs::read_to_string(&a[1])?)?;
    let speed: f64 = a[2].parse()?;
    let points = std::env::var("FO4_WALK_CENSUS_POINTS").is_ok_and(|v| v == "1");
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let mut cache = fo4_play::route::Cache::default();
    let mut walks = 0;
    let mut lengths = Vec::new();
    let mut jumps: BTreeMap<String, usize> = BTreeMap::new();
    println!("second\tactor\tkind\tapart\tway\tseconds\twhy");
    for c in walk::moves(&timeline) {
        match c {
            walk::Change::Jump { reference, t, why } => {
                println!(
                    "{t:.3}\t{}\tjump\t-\t-\t-\t{}",
                    tl::key_text(&reference),
                    why.words()
                );
                *jumps.entry(why.words().to_string()).or_default() += 1;
            }
            walk::Change::Move(mv) => {
                let apart = (mv.to[0] - mv.from[0]).hypot(mv.to[1] - mv.from[1]);
                let b = Budget::new(m.limits.max_memory);
                let started = std::time::Instant::now();
                let way = cache.actor_way(&store, &mv.space, mv.from, mv.to, &b);
                let secs = started.elapsed().as_secs_f64();
                match way.map(|w| walk::Walk::new(mv.t, w.points, speed)) {
                    Ok(Some(w)) => {
                        walks += 1;
                        lengths.push(w.length);
                        println!(
                            "{:.3}\t{}\twalk\t{apart:.0}\t{:.0}\t{:.1}\tsearch {secs:.2} s",
                            mv.t,
                            tl::key_text(&mv.reference),
                            w.length,
                            w.seconds()
                        );
                        if points {
                            let p: Vec<String> = w
                                .points
                                .iter()
                                .map(|p| format!("{:.0},{:.0},{:.0}", p[0], p[1], p[2]))
                                .collect();
                            println!("#\t{}", p.join(" "));
                        }
                    }
                    Ok(None) => {
                        println!(
                            "{:.3}\t{}\tjump\t{apart:.0}\t-\t-\tno way",
                            mv.t,
                            tl::key_text(&mv.reference)
                        );
                        *jumps.entry("no way".into()).or_default() += 1;
                    }
                    Err(e) => {
                        let why = e.split(':').next().unwrap_or("no way").to_string();
                        println!(
                            "{:.3}\t{}\tjump\t{apart:.0}\t-\t-\t{e}",
                            mv.t,
                            tl::key_text(&mv.reference)
                        );
                        *jumps.entry(why).or_default() += 1;
                    }
                }
            }
        }
    }
    lengths.sort_by(f64::total_cmp);
    let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0.0);
    println!(
        "changes: {}; walks {walks} (way units median {median:.0}, most {:.0}); jumps {} ({})",
        walks + jumps.values().sum::<usize>(),
        lengths.last().copied().unwrap_or(0.0),
        jumps.values().sum::<usize>(),
        jumps
            .iter()
            .map(|(w, n)| format!("{n} {w}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(())
}
