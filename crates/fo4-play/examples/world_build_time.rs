#![forbid(unsafe_code)]
//! Measurement only (for notes, never a test): the wall seconds of the
//! walking world builds of the play mode, one cell after another, with the
//! play options the walker builds them with.
//!
//! ```text
//! world_build_time MANIFEST CELL [CELL...] [-- play options]
//! ```
//!
//! Each CELL is a `plugin:XXXXXXXX` key. Prints one line per build: the
//! cell, the seconds and the world's report line.
use fo4_core::{Budget, Manifest};
use fo4_play::options::Play;
use fo4_plugin::typed::Store;
use fo4_vfs::Vfs;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn main() -> Result<(), E> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let (head, rest) = args.split_at(split);
    let [manifest, cells @ ..] = head else {
        return Err("world_build_time MANIFEST CELL [CELL...] [-- play options]".into());
    };
    let (play, left) = Play::parse(rest.get(1..).unwrap_or(&[]))?;
    if !left.is_empty() {
        return Err(format!("not play options: {left:?}").into());
    }
    let m = Manifest::load(Path::new(manifest))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let vfs = Vfs::mount(&m, &Budget::new(m.limits.max_vfs_memory))?;
    let options = play.world_options();
    // Each cell fresh, then all again in order from one kept graph: the
    // seconds of each and whether the two worlds are the same.
    let mut fresh = Vec::new();
    for c in cells {
        let key = fo4_vm::player::parse_key(c).ok_or("CELL as plugin:XXXXXXXX")?;
        let started = std::time::Instant::now();
        let built = fo4_play::world::build(&m, &store, &vfs, &key, options)?;
        let first = built.report.lines().next().unwrap_or("").to_string();
        println!(
            "fresh\t{c}\t{:.2} s\t{first}",
            started.elapsed().as_secs_f64()
        );
        fresh.push(digest(&built));
    }
    let mut kept = fo4_play::world::KeptGraph::default();
    for (c, d) in cells.iter().zip(&fresh) {
        let key = fo4_vm::player::parse_key(c).ok_or("CELL as plugin:XXXXXXXX")?;
        let started = std::time::Instant::now();
        let built = fo4_play::world::build_kept(&m, &store, &vfs, &key, options, Some(&mut kept))?;
        println!(
            "kept\t{c}\t{:.2} s\tgraph {:.1} MiB\t{}",
            started.elapsed().as_secs_f64(),
            kept.memory_used() as f64 / f64::from(1u32 << 20),
            if digest(&built) == *d {
                "the same world"
            } else {
                "ANOTHER WORLD"
            }
        );
    }
    Ok(())
}

/// What a build gave, as text: the world, its references, boxes, doors,
/// counts, report and the live world's parts.
fn digest(b: &fo4_play::world::Built) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!(
        "{:?}{:?}{:?}{:?}{:?}{}{:?}{:?}{:?}{:?}{:?}{:?}{:?}",
        b.world,
        b.refs,
        b.boxes,
        b.doors,
        b.counts,
        b.report,
        b.live
            .as_ref()
            .map(|(p, i)| (format!("{:?}", p.world), p.refs.clone(), i.len())),
        b.unpicked,
        b.held,
        b.closed_at_load,
        b.open_pose,
        b.stored_open,
        b.land
    )
    .hash(&mut h);
    h.finish()
}
