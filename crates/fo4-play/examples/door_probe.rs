#![forbid(unsafe_code)]
//! The skinned doors near a point, their drawn leaf against the shapes
//! that stop the walker (a report of the play mode, no rule): the walking
//! world of CELL built with the play options as `play_run` builds it, the
//! live world made from it as the play mode makes it, and for every loaded
//! door within RADIUS of (X, Y) whose model's sequence named Open moves
//! only skinned shapes (`fo4_play::elevator::OpenDoor::drawn_still`):
//!
//! - the drawn leaf, each skinned shape skinned at rest and at the Open
//!   sequence's last key (`fo4_scene::platform::skin_posed`, as the window
//!   draws it under `play_door_skin_posed_v1`), in the door's own frame;
//! - the shapes of the walking world that belong to the door and stand
//!   with the door shut (the person's close, `RunState::close_by_player`)
//!   and open (`RunState::open_by_player`), in the same frame;
//! - with `DOOR_PROBE_WALK` unset or 1, walks square to the leaf line: at
//!   the middle of each shut leaf from both sides (must stop) and through
//!   the middle of the open gap from both sides (must pass), with the
//!   controller settings of the play options.
//!
//! ```text
//! door_probe MANIFEST CELL X Y Z RADIUS [play options]
//! ```
//!
//! CELL may also be `WORLDSPACE@` (the cell of that worldspace whose grid
//! square holds (X, Y)). Prints record keys and positions: for notes,
//! never versioned.
use fo4_core::{Budget, Manifest};
use fo4_play::live::{Live, RunState, BASE, DORMANT};
use fo4_play::options::Play;
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::transform::Transform;
use fo4_scene::{Loader, RuleLevel};
use fo4_vfs::Vfs;
use fo4_walk::world::Prim;
use std::collections::BTreeMap;
use std::path::Path;

type E = Box<dyn std::error::Error>;

fn key(k: &FormKey) -> String {
    fo4_vm::bind::record_key(k)
}

/// A point in the door's own frame (the inverse of the reference's
/// placement transform).
fn local(f: &Transform, w: [f64; 3]) -> [f64; 3] {
    let d = [0, 1, 2].map(|i| w[i] - f.translation[i]);
    std::array::from_fn(|i| (0..3).map(|j| f.rotation[i][j] * d[j]).sum::<f64>() / f.scale)
}

/// The corners or ends of one primitive of a world.
fn prim_points(w: &fo4_walk::World, p: &Prim) -> Vec<[f64; 3]> {
    match *p {
        Prim::Triangle(t) => t.to_vec(),
        Prim::Sphere { center, .. } => vec![center],
        Prim::Capsule { points, .. } => points.to_vec(),
        Prim::Hull { start, count, .. } => {
            w.points[start as usize..(start + count) as usize].to_vec()
        }
    }
}

/// Box (min, max) of points.
fn bounds(ps: &[[f64; 3]]) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in ps {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo[0] <= hi[0]).then_some((lo, hi))
}

fn show(b: Option<([f64; 3], [f64; 3])>) -> String {
    match b {
        Some((lo, hi)) => format!(
            "x {:.1}..{:.1} y {:.1}..{:.1} z {:.1}..{:.1}",
            lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
        ),
        None => "none".to_string(),
    }
}

/// The model asset of an instance's model path.
fn model_asset(loader: &Loader<'_>, inst: &fo4_scene::Instance) -> Option<usize> {
    let model = inst.base.as_ref()?.common.model.path.clone()?;
    let want = format!("meshes/{}", model.replace('\\', "/")).to_ascii_lowercase();
    inst.assets.iter().copied().find(|&i| {
        let a = &loader.assets.nodes[i];
        a.kind == fo4_scene::AssetKind::Model
            && String::from_utf8_lossy(&a.path)
                .replace('\\', "/")
                .to_ascii_lowercase()
                == want
    })
}

/// The points of every source of the live world that belongs to door `k`
/// and is not hidden, in world space, by piece.
fn door_points(live: &Live, k: &FormKey) -> Vec<(String, Vec<[f64; 3]>)> {
    let mut out = Vec::new();
    for (pk, w, (_, first)) in live.space().pieces() {
        let mut by: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
        for e in &w.entries {
            if live.space().is_hidden(pk, e.source) {
                continue;
            }
            if live.reference_of_source(first + e.source).as_ref() != Some(k) {
                continue;
            }
            by.entry(e.source)
                .or_default()
                .extend(prim_points(w, &e.prim));
        }
        for (s, ps) in by {
            let label = w.sources[s as usize]
                .label
                .clone()
                .unwrap_or_else(|| "unlabelled".into());
            let piece = if *pk == BASE {
                "base"
            } else if *pk == DORMANT {
                "dormant"
            } else {
                "other"
            };
            out.push((format!("{piece} source {s} {label}"), ps));
        }
    }
    out
}

struct Walk {
    crossed: bool,
    end_side: f64,
    least: f64,
    wall: String,
}

/// A character standing `d` units off the line at `mid` on the side
/// `sign`, walking square across it for `ticks`.
#[allow(clippy::too_many_arguments)]
fn walk(
    live: &Live,
    play: &Play,
    mid: [f64; 3],
    n: [f64; 2],
    sign: f64,
    d: f64,
    ticks: u32,
) -> Result<Walk, E> {
    let opts = play.walker_options();
    let start = [mid[0] + sign * d * n[0], mid[1] + sign * d * n[1], mid[2]];
    let space = live.space();
    let z = space
        .ray_down(start[0], start[1], mid[2] + 100.0)
        .map_or(mid[2], |h| h.z);
    let mut c = fo4_walk::Character::new(opts.params, opts.settings, [start[0], start[1], z])?;
    c.settle(space, 120);
    let heading = (-sign * n[1]).atan2(-sign * n[0]);
    let input = fo4_walk::Input {
        forward: 1.0,
        right: 0.0,
        heading,
        run: false,
    };
    let side = |p: [f64; 3]| (p[0] - mid[0]) * n[0] + (p[1] - mid[1]) * n[1];
    let mut least = side(c.feet) * sign;
    let mut wall = String::new();
    for _ in 0..ticks {
        let s = c.tick(space, input);
        least = least.min(side(s.feet) * sign);
        if let Some(w) = s.wall {
            wall = live.describe_source(w.source);
        }
        if side(s.feet) * sign < -d {
            break;
        }
    }
    let end_side = side(c.feet) * sign;
    Ok(Walk {
        crossed: end_side < 0.0,
        end_side,
        least,
        wall,
    })
}

fn run() -> Result<(), E> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let usage = "door_probe MANIFEST CELL X Y Z RADIUS [play options]";
    let (play, rest) = Play::parse(&all)?;
    if rest.len() != 6 {
        return Err(usage.into());
    }
    let n: Vec<f64> = rest[2..]
        .iter()
        .map(|x| x.parse::<f64>())
        .collect::<Result<_, _>>()?;
    let (at, z, radius) = ([n[0], n[1]], n[2], n[3]);
    let m = Manifest::load(Path::new(&rest[0]))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let cell = match rest[1].strip_suffix('@') {
        Some(space) => {
            let space = fo4_vm::player::parse_key(space).ok_or(usage)?;
            let b = Budget::new(m.limits.max_memory);
            fo4_play::world::start_cell(&store, &space, [at[0], at[1], z], &b)?
        }
        None => fo4_vm::player::parse_key(&rest[1]).ok_or(usage)?,
    };
    println!("cell {}", key(&cell));
    let vfs = Vfs::mount(&m, &Budget::new(m.limits.max_vfs_memory))?;
    let built = fo4_play::world::build(&m, &store, &vfs, &cell, play.world_options())?;
    println!("{}", built.report);
    for (k, v) in &built.counts {
        if k.contains("door") {
            println!("count\t{k}\t{v}");
        }
    }
    // The live world as the play mode makes it (`options::Play::walker`).
    let Some((dormant, info)) = built.live.clone() else {
        return Err("door_probe needs --play-live-world".into());
    };
    let mut live = Live::new(
        built.world.clone(),
        built.refs.clone(),
        dormant,
        info,
        built.space.clone(),
        false,
    )?
    .with_child_flag_agrees(play.world_options().child_flag_agrees)
    .with_unpicked(&built.unpicked)
    .with_held_doors(built.held.clone())
    .with_closed_at_load(built.closed_at_load.clone())
    .with_open_pose(built.open_pose.clone())
    .with_drawn_still(built.drawn_still.clone())
    .with_stored_open(built.stored_open.clone())
    .with_open_leaves(built.open_leaves.clone());
    let budget = Budget::new(8 << 30).with_scope_limit(m.limits.max_memory);
    let level = RuleLevel::Hypotheses;
    let mut loader = Loader::new(&store, &vfs, &m.language, level, &budget);
    let wo = play.world_options();
    if wo.collision.any() {
        loader.set_collision_switches(wo.collision);
    }
    if wo.child_flag_agrees {
        loader.set_collision_child_flag_agrees(true);
    }
    let mut scene = loader.cell(&cell, &budget)?;
    if wo.around > 0 {
        let a = fo4_scene::grid::around(&store, &scene.cell.key, wo.around, &budget)?;
        fo4_scene::grid::absorb_around(&mut loader, &mut scene, &a, &budget)?;
        if wo.persistent && a.searched {
            fo4_scene::grid::absorb_persistent(&mut loader, &mut scene, &a, &budget)?;
        }
    }
    let options = fo4_scene::collision::Options {
        level,
        body_placement: None,
    };
    let c = fo4_scene::collision::cell(&scene, &loader, &m.limits, options, &budget)?;
    let Some(placement) = c.body_placement else {
        return Err("no body placement".into());
    };
    let walks = std::env::var("DOOR_PROBE_WALK").map_or(true, |v| v == "1");
    println!("\n# table\tdoor\tcheck\tside\twhere\tresult\tend side\tleast side\twall");
    let mut seen = 0;
    for i in &scene.instances {
        if i.base.as_ref().map(|b| b.record.signature) != Some(*b"DOOR")
            || i.editor_marker
            || i.disabled_by_enable_parent()
        {
            continue;
        }
        let Some(t) = i.reference.data.transform else {
            continue;
        };
        if (f64::from(t[0]) - at[0]).hypot(f64::from(t[1]) - at[1]) > radius {
            continue;
        }
        let k = fo4_scene::timeline::norm(&i.reference.key);
        let open = match fo4_play::elevator::open_door_collision(
            &loader, i, &m.limits, placement, &budget,
        ) {
            Ok(Some(o)) => o,
            _ => continue,
        };
        if open.drawn_still.is_none() {
            println!("\n# door {}: rigid leaf (not skinned)", key(&k));
            continue;
        }
        seen += 1;
        let frame = Transform::euler(t, i.reference.data.scale.unwrap_or(1.0))?;
        println!(
            "\n# door {} at [{:.1}, {:.1}, {:.1}] turn z {:.4} model {:?} in open pose {} held {}",
            key(&k),
            t[0],
            t[1],
            t[2],
            t[5],
            i.base.as_ref().and_then(|b| b.common.model.path.clone()),
            built.open_pose.contains(&k),
            built.held.contains_key(&k)
        );
        if let Some(o) = i.base.as_ref().and_then(|b| b.common.bounds) {
            println!(
                "object bounds (own frame): x {}..{} y {}..{} z {}..{}",
                o[0], o[3], o[1], o[4], o[2], o[5]
            );
        }
        // The drawn leaf: every skinned shape, rest and open, by its
        // vertices' heaviest bone.
        let Some(asset) = model_asset(&loader, i) else {
            println!("no model asset");
            continue;
        };
        let blocks: usize = loader.assets.with_decoded(asset, &budget.child(), |d| {
            Ok(match d {
                fo4_scene::DecodedAsset::Model(nif) => nif.blocks.len(),
                _ => 0,
            })
        })?;
        let mut rest_all = Vec::new();
        let mut open_all = Vec::new();
        // Leaves: by shape and heaviest moved bone, their rest points.
        let mut leaves: BTreeMap<(usize, u8), Vec<[f64; 3]>> = BTreeMap::new();
        // The moved vertices alone, rest and open, in the door's frame.
        let (mut leaf_rest, mut leaf_open) = (Vec::new(), Vec::new());
        for s in 0..blocks {
            // Blocks that are not skinned shapes do not read as one.
            let Ok(Some((skin, rest, Some(posed)))) =
                fo4_scene::platform::skin_posed(&loader, asset, s, "Open", &m.limits, &budget)
            else {
                continue;
            };
            let (mut r, mut o) = (Vec::new(), Vec::new());
            skin.positions(&rest, &mut r);
            skin.positions(&posed, &mut o);
            for ((v, a), b) in skin.vertices.iter().zip(&r).zip(&o) {
                let (wa, wb) = (frame.apply(*a), frame.apply(*b));
                rest_all.push(local(&frame, wa));
                open_all.push(local(&frame, wb));
                let mut best = 0;
                for q in 1..4 {
                    if v.weights[q] > v.weights[best] {
                        best = q;
                    }
                }
                let bone = v.bones[best];
                let moved = rest
                    .get(bone as usize)
                    .zip(posed.get(bone as usize))
                    .is_some_and(|(x, y)| x != y);
                if moved {
                    leaves.entry((s, bone)).or_default().push(wa);
                    leaf_rest.push(local(&frame, wa));
                    leaf_open.push(local(&frame, wb));
                }
            }
        }
        println!("drawn leaf at rest: {}", show(bounds(&rest_all)));
        println!("drawn leaf open:    {}", show(bounds(&open_all)));
        println!("drawn moving leaf at rest: {}", show(bounds(&leaf_rest)));
        println!("drawn moving leaf open:    {}", show(bounds(&leaf_open)));
        for (n, (w, tracks)) in open.parts.iter().enumerate() {
            if let Some((_, last)) = tracks.get("Open").and_then(|t| t.last()) {
                let all: Vec<u32> = (0..w.sources.len() as u32).collect();
                let moved = w.copy_sources_moved(&all, last, &budget)?;
                let ps: Vec<[f64; 3]> = moved
                    .entries
                    .iter()
                    .flat_map(|e| prim_points(&moved, &e.prim))
                    .map(|p| local(&frame, p))
                    .collect();
                println!("collision part {n} open:      {}", show(bounds(&ps)));
            }
        }
        for (n, (w, _)) in open.parts.iter().enumerate() {
            let ps: Vec<[f64; 3]> = w
                .entries
                .iter()
                .flat_map(|e| prim_points(w, &e.prim))
                .map(|p| local(&frame, p))
                .collect();
            println!("collision part {n} as stored: {}", show(bounds(&ps)));
        }
        // The walking world's shapes of the door, shut and open.
        let mut state = RunState::reading_doors(true);
        let mut shut_open = Vec::new();
        for shut in [true, false] {
            if shut {
                state.close_by_player(k.clone());
            } else {
                state.open_by_player(k.clone());
            }
            live.apply(&state, &budget)?;
            let what = if shut { "shut" } else { "open" };
            println!(
                "walking world with the door {what} (holding {}):",
                live.holding().contains(&k)
            );
            for (label, ps) in door_points(&live, &k) {
                let lp: Vec<[f64; 3]> = ps.iter().map(|p| local(&frame, *p)).collect();
                println!("    {label}: {}", show(bounds(&lp)));
            }
            shut_open.push(live.clone());
        }
        if !walks {
            continue;
        }
        // The leaf line: the long horizontal axis of the drawn leaf at
        // rest, through its middle.
        let Some((lo, hi)) = bounds(&rest_all) else {
            continue;
        };
        let along_x = hi[0] - lo[0] >= hi[1] - lo[1];
        let axis = |v: [f64; 3]| {
            let o = frame.apply([0.0; 3]);
            let p = frame.apply(v);
            let d = [p[0] - o[0], p[1] - o[1]];
            let l = d[0].hypot(d[1]);
            [d[0] / l, d[1] / l]
        };
        let u = if along_x {
            axis([1.0, 0.0, 0.0])
        } else {
            axis([0.0, 1.0, 0.0])
        };
        let n = [-u[1], u[0]];
        let mid_of = |ps: &[[f64; 3]]| {
            bounds(ps).map(|(a, b)| {
                let m = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
                [m[0], m[1], a[2]]
            })
        };
        let world_rest: Vec<[f64; 3]> = rest_all.iter().map(|p| frame.apply(*p)).collect();
        let Some(gap) = mid_of(&world_rest) else {
            continue;
        };
        let ticks = 150;
        let d = 60.0;
        let shut_live = &shut_open[0];
        let open_live = &shut_open[1];
        for ((s, bone), ps) in &leaves {
            // Along the leaf line through the gap's middle: the leaf's
            // middle and 12 units in from each of its ends.
            let along: Vec<f64> = ps
                .iter()
                .map(|p| (p[0] - gap[0]) * u[0] + (p[1] - gap[1]) * u[1])
                .collect();
            let (a0, a1) = along
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(*v), b.max(*v))
                });
            for (name, t) in [
                ("middle", (a0 + a1) / 2.0),
                ("end", a0 + 12.0),
                ("end", a1 - 12.0),
            ] {
                let on = [gap[0] + t * u[0], gap[1] + t * u[1], gap[2]];
                for sign in [1.0, -1.0] {
                    let w = walk(shut_live, &play, on, n, sign, d, ticks)?;
                    println!(
                        "table\t{}\tshut leaf {name} (shape {s} bone {bone})\t{}\t{t:.1} along\t{}\t{:.1}\t{:.1}\t{}",
                        key(&k),
                        if sign > 0.0 { "front" } else { "back" },
                        if w.crossed { "PASSED (wrong)" } else { "stopped" },
                        w.end_side,
                        w.least,
                        w.wall
                    );
                }
            }
        }
        // With the door shut, across where its leaf stands open (its
        // middle, square to the open leaf): nothing should stand there.
        if let Some((a, b)) = bounds(&leaf_open) {
            let c = frame.apply([0, 1, 2].map(|i| (a[i] + b[i]) / 2.0));
            let at = [c[0], c[1], gap[2]];
            for sign in [1.0, -1.0] {
                let w = walk(shut_live, &play, at, u, sign, d, ticks)?;
                println!(
                    "table\t{}\tshut, where the leaf stands open\t{}\t-\t{}\t{:.1}\t{:.1}\t{}",
                    key(&k),
                    if sign > 0.0 { "one side" } else { "other side" },
                    if w.crossed {
                        "passed"
                    } else {
                        "STOPPED (wrong)"
                    },
                    w.end_side,
                    w.least,
                    w.wall
                );
            }
        }
        for sign in [1.0, -1.0] {
            let w = walk(open_live, &play, gap, n, sign, d, ticks)?;
            println!(
                "table\t{}\topen gap\t{}\t0.0 along\t{}\t{:.1}\t{:.1}\t{}",
                key(&k),
                if sign > 0.0 { "front" } else { "back" },
                if w.crossed {
                    "passed"
                } else {
                    "STOPPED (wrong)"
                },
                w.end_side,
                w.least,
                w.wall
            );
        }
        // Back to how the build left it.
        live = shut_open.pop().unwrap_or(live);
    }
    println!("\nskinned doors within {radius}: {seen}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
