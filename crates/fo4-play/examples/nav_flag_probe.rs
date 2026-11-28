#![forbid(unsafe_code)]
//! Measurement only (for notes, never versioned output): what the stored
//! navigation meshes' triangle flag bytes go with, over the exterior cells
//! of one world within a square range.
//!
//! ```text
//! nav_flag_probe MANIFEST WORLD X0 Y0 X1 Y1
//! ```
//!
//! For each value of byte 16 and of byte 17's bit 6 (`spec/navmesh.md`,
//! Triangles: not interpreted), how many triangles carry it and how many of
//! those lie below their cell's stored water height (XCLW) by more than 64
//! units (centre of the triangle), and for each edge-link kind how many links
//! join triangles whose centres differ in height by more than 64 units, and
//! the median of that difference. Counts only.
use fo4_core::{Budget, Manifest};
use fo4_plugin::typed::Store;
use std::collections::BTreeMap;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn main() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "nav_flag_probe MANIFEST WORLD X0 Y0 X1 Y1";
    if a.len() != 6 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let world = fo4_vm::player::parse_key(&a[1]).ok_or(usage)?;
    let n: Vec<i32> = a[2..6]
        .iter()
        .map(|x| x.parse())
        .collect::<Result<_, _>>()?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let cells = fo4_play::route::world_cells(&store, &world, &b);
    // (flag kind, value) -> (triangles, below water, in a cell with water).
    let mut flags: BTreeMap<(String, u8), [u64; 3]> = BTreeMap::new();
    // link kind -> (links, with a rise above 64, rises).
    let mut links: BTreeMap<u32, (u64, u64, Vec<f64>)> = BTreeMap::new();
    let centre = |c: [[f32; 3]; 3]| {
        [0, 1, 2].map(|i| (f64::from(c[0][i]) + f64::from(c[1][i]) + f64::from(c[2][i])) / 3.0)
    };
    for (sq, cell) in &cells {
        if sq[0] < n[0] || sq[0] > n[2] || sq[1] < n[1] || sq[1] > n[3] {
            continue;
        }
        let water = fo4_scene::water::cell_water(&store, cell, &b.child())?.map(|w| w.height);
        let meshes = fo4_play::route::cell_meshes(&store, cell, &b)?;
        for mesh in &meshes {
            let mm = &mesh.mesh;
            for (t, tri) in mm.triangles.iter().enumerate() {
                let Some(c) = mm.corners(t) else { continue };
                let z = centre(c)[2];
                let below = water.is_some_and(|h| z < h - 64.0);
                for (kind, v) in [
                    ("byte 16".to_string(), tri.flags[0]),
                    ("byte 17 bit 6".to_string(), tri.flags[1] & 0x40),
                    ("byte 18".to_string(), tri.flags[2]),
                ] {
                    let e = flags.entry((kind, v)).or_default();
                    e[0] += 1;
                    e[1] += u64::from(below);
                    e[2] += u64::from(water.is_some());
                }
                for e in 0..3 {
                    if !tri.is_link(e) {
                        continue;
                    }
                    let Some(l) = usize::try_from(tri.edges[e])
                        .ok()
                        .and_then(|i| mm.edge_links.get(i))
                    else {
                        continue;
                    };
                    // Only links within this mesh (kinds 1 and 2 mostly).
                    let far = (l.navmesh & 0x00ff_ffff) == mesh.key.object_id;
                    let rise = if far {
                        mm.corners(usize::from(l.triangle))
                            .map(|c2| (centre(c2)[2] - z).abs())
                    } else {
                        None
                    };
                    let e = links.entry(l.kind).or_default();
                    e.0 += 1;
                    if let Some(r) = rise {
                        e.1 += u64::from(r > 64.0);
                        e.2.push(r);
                    }
                }
            }
        }
    }
    println!("flag\tvalue\ttriangles\tbelow water by 64\tin a cell with water");
    for ((k, v), c) in &flags {
        println!("{k}\t0x{v:02X}\t{}\t{}\t{}", c[0], c[1], c[2]);
    }
    println!(
        "link kind\tlinks\tlinks within the mesh with a rise above 64\tmedian rise within the mesh"
    );
    for (k, (all, high, mut r)) in links {
        r.sort_by(f64::total_cmp);
        let med = r.get(r.len() / 2).copied().unwrap_or(0.0);
        println!("{k}\t{all}\t{high} of {}\t{med:.1}", r.len());
    }
    Ok(())
}
