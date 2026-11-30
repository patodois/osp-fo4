#![forbid(unsafe_code)]
//! Measurement only (for notes, never versioned output): what the stored
//! navigation-mesh triangle under each given point carries, over the
//! exterior cells of one world.
//!
//! ```text
//! nav_point_probe MANIFEST WORLD POINTS_FILE
//! nav_point_probe MANIFEST WORLD map X0 Y0 X1 Y1 STEP
//! ```
//!
//! With `NAV_MAP_HEIGHT=BASE` the `map` form prints the highest
//! triangle's height in 50-unit steps above BASE instead of byte 16.
//!
//! The `map` form prints a character grid (north up, one character a
//! STEP-unit cell) of byte 16 of the triangle whose footprint holds each
//! cell's centre (the highest such): `.` none, `0` 0x00, `2` 0x02, `4`
//! 0x04, `1` 0x01, `h` 0x10, `x` another value.
//!
//! `POINTS_FILE` holds one point a line (`X Y Z`, other columns ignored,
//! `#` lines skipped). For each point: the triangle `fo4_play::route::snap`
//! puts it on (over the meshes of the point's grid square and the eight
//! about it), the ground distance to it, the triangle's area on the
//! ground, its slope in degrees, its open edges, bytes 16 to 20 and the
//! word of bytes 12 to 15 (`spec/navmesh.md`, Triangles). Counts only.
use fo4_core::{Budget, Manifest};
use fo4_plugin::typed::Store;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn main() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let usage = "nav_point_probe MANIFEST WORLD POINTS_FILE | map X0 Y0 X1 Y1 STEP";
    if a.len() == 8 && a[2] == "map" {
        return map(&a);
    }
    if a.len() != 3 {
        return Err(usage.into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let world = fo4_vm::player::parse_key(&a[1]).ok_or(usage)?;
    let text = std::fs::read_to_string(&a[2])?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let cells = fo4_play::route::world_cells(&store, &world, &b);
    let mut held: std::collections::BTreeMap<[i32; 2], Vec<fo4_play::route::Mesh>> =
        Default::default();
    println!("x\ty\tz\toff\tarea\tslope\topen edges\tb16\tb17\tb18\tb19\tword");
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let v: Vec<f64> = line
            .split_whitespace()
            .take(3)
            .filter_map(|x| x.trim_matches(',').parse().ok())
            .collect();
        let [x, y, z] = v[..] else { continue };
        let p = [x, y, z];
        let squares = fo4_play::route::squares_between(p, p, 1);
        for s in &squares {
            if !held.contains_key(s) {
                let ms = match cells.get(s) {
                    Some(c) => fo4_play::route::cell_meshes(&store, c, &b.child())?,
                    None => Vec::new(),
                };
                held.insert(*s, ms);
            }
        }
        let refs: Vec<&fo4_nav::Navmesh> = squares
            .iter()
            .flat_map(|s| held[s].iter().map(|m| &m.mesh))
            .collect();
        let Some((n, on)) = fo4_play::route::snap(&refs, p) else {
            println!("{x:.0}\t{y:.0}\t{z:.0}\tnone");
            continue;
        };
        let mesh = refs[n.mesh as usize];
        let t = usize::from(n.triangle);
        let tri = &mesh.triangles[t];
        let c = mesh
            .corners(t)
            .unwrap_or_default()
            .map(|v| v.map(f64::from));
        let u = [c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]];
        let w = [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]];
        let nx = u[1] * w[2] - u[2] * w[1];
        let ny = u[2] * w[0] - u[0] * w[2];
        let nz = u[0] * w[1] - u[1] * w[0];
        let area = nz.abs() / 2.0;
        let slope = (nx.hypot(ny)).atan2(nz.abs()).to_degrees();
        let open = tri.edges.iter().filter(|e| **e == -1).count();
        println!(
            "{x:.0}\t{y:.0}\t{z:.0}\t{:.0}\t{area:.0}\t{slope:.1}\t{open}\t0x{:02X}\t0x{:02X}\t0x{:02X}\t0x{:02X}\t{}",
            (on[0] - x).hypot(on[1] - y),
            tri.flags[0],
            tri.flags[1],
            tri.flags[2],
            tri.flags[3],
            if tri.word >= f32::MAX { "max".to_string() } else { format!("{:.0}", tri.word) }
        );
    }
    Ok(())
}

fn map(a: &[String]) -> Result<(), E> {
    let m = Manifest::load(Path::new(&a[0]))?;
    let world = fo4_vm::player::parse_key(&a[1]).ok_or("world")?;
    let n: Vec<f64> = a[3..8]
        .iter()
        .map(|x| x.parse())
        .collect::<Result<_, _>>()?;
    let (x0, y0, x1, y1, step) = (n[0], n[1], n[2], n[3], n[4]);
    let w = ((x1 - x0) / step).ceil() as usize;
    let h = ((y1 - y0) / step).ceil() as usize;
    let mut grid = vec![(f64::NEG_INFINITY, b'.'); w * h];
    // `NAV_MAP_HEIGHT=BASE`: the highest triangle's height in steps of 50
    // units above BASE (`0`-`9`, then `a`-`z`) instead of byte 16.
    let height_base: Option<f64> = std::env::var("NAV_MAP_HEIGHT")
        .ok()
        .and_then(|v| v.parse().ok());
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let b = Budget::new(m.limits.max_memory);
    let cells = fo4_play::route::world_cells(&store, &world, &b);
    for s in fo4_play::route::squares_between([x0, y0, 0.0], [x1, y1, 0.0], 0) {
        let Some(c) = cells.get(&s) else { continue };
        for mesh in fo4_play::route::cell_meshes(&store, c, &b.child())? {
            let mm = &mesh.mesh;
            for (t, tri) in mm.triangles.iter().enumerate() {
                let Some(c) = mm.corners(t) else { continue };
                let lo = c
                    .iter()
                    .map(|v| f64::from(v[0]))
                    .fold(f64::INFINITY, f64::min);
                let hi = c
                    .iter()
                    .map(|v| f64::from(v[0]))
                    .fold(f64::NEG_INFINITY, f64::max);
                let ly = c
                    .iter()
                    .map(|v| f64::from(v[1]))
                    .fold(f64::INFINITY, f64::min);
                let hy = c
                    .iter()
                    .map(|v| f64::from(v[1]))
                    .fold(f64::NEG_INFINITY, f64::max);
                let i0 = (((lo - x0) / step).floor().max(0.0)) as usize;
                let i1 = (((hi - x0) / step).ceil().max(0.0) as usize).min(w);
                let j0 = (((ly - y0) / step).floor().max(0.0)) as usize;
                let j1 = (((hy - y0) / step).ceil().max(0.0) as usize).min(h);
                for j in j0..j1 {
                    for i in i0..i1 {
                        let px = x0 + (i as f64 + 0.5) * step;
                        let py = y0 + (j as f64 + 0.5) * step;
                        let Some(z) = fo4_nav::path::height_in(&c, px, py) else {
                            continue;
                        };
                        let ch = match height_base {
                            Some(base) => {
                                b"0123456789abcdefghijklmnopqrstuvwxyz"
                                    [((z - base) / 50.0).clamp(0.0, 35.0) as usize]
                            }
                            None => match tri.flags[0] {
                                0x00 => b'0',
                                0x02 => b'2',
                                0x04 => b'4',
                                0x01 => b'1',
                                0x10 => b'h',
                                _ => b'x',
                            },
                        };
                        let g = &mut grid[j * w + i];
                        if z > g.0 {
                            *g = (z, ch);
                        }
                    }
                }
            }
        }
    }
    for j in (0..h).rev() {
        let row: String = (0..w).map(|i| grid[j * w + i].1 as char).collect();
        println!("{:>7.0} {row}", y0 + j as f64 * step);
    }
    Ok(())
}
