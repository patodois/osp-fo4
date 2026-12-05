#![forbid(unsafe_code)]
//! Measurement only (`spec/character-graph.md`, The walking clip): for the
//! run timeline's actors whose start clip walk reaches a clip, each state
//! machine on that walk's path, the transitions out of the state the walk
//! took (local and wildcard: event index, target state, whether a condition
//! is linked, the four words), the clips `char_graph::walk_clips` reaches
//! from the target states and `char_graph::walk_clip`'s choice at two walk
//! speeds; for each clip, its motion read from the decoded
//! bones: the root bone's travel over the clip and the two lowest bones of
//! the reference pose (one each side of the model's x = 0), their lowest
//! height, the share of the clip they stand within 2 units of it and their
//! mean velocity then (the ground speed a planted foot gives).
//! `walk_clip_probe MANIFEST TIMELINE OUT.txt`. OUT.txt names the clips'
//! archive files and the actors' form ids, so it is never versioned. No
//! event or clip is chosen by its name.
use fo4_core::{Budget, Manifest, SourceSpan};
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::{
    actor::{self, clip as aclip, gait},
    anim_graph::key_under,
    char_graph::{self, Switches},
    timeline::{self as tl, Timeline, What},
    Loader, RuleLevel,
};
use fo4_vfs::Vfs;
use std::{collections::BTreeSet, fmt::Write as _, path::Path};

type E = Box<dyn std::error::Error>;

struct Ctx<'a> {
    vfs: &'a Vfs,
    max: u64,
}

/// Motion of a clip on a skeleton.
fn motion(ctx: &Ctx<'_>, clip_key: &str, sk: &aclip::HkSkeleton, hkx: &str) -> String {
    let b = Budget::new(ctx.max);
    let bytes = match ctx.vfs.read(clip_key, &b) {
        Ok(x) => x,
        Err(e) => return format!("unread {}", e.code),
    };
    let c = match aclip::Clip::read(&bytes, clip_key, &b) {
        Ok(x) => x,
        Err(e) => return format!("refused {}", e.code),
    };
    if !c.fits(sk) {
        return "does not fit the skeleton".into();
    }
    // Feet: the lowest bone of the reference pose on each side of x = 0.
    let rest = match aclip::worlds(sk, &sk.reference, hkx) {
        Ok(x) => x,
        Err(e) => return format!("rest {}", e.code),
    };
    let lowest = |side: f64| {
        rest.iter()
            .enumerate()
            .filter(|(_, a)| a.translation[0] * side > 1.0)
            .min_by(|a, b| a.1.translation[2].total_cmp(&b.1.translation[2]))
            .map(|(i, _)| i)
    };
    let feet = [lowest(1.0), lowest(-1.0)];
    let d = c.duration();
    let n = ((d * 60.0).round() as usize).max(2);
    let mut root = Vec::new();
    let mut tracks: [Vec<[f64; 3]>; 2] = [Vec::new(), Vec::new()];
    for i in 0..=n {
        let t = d * i as f64 / n as f64;
        let w = match aclip::worlds(sk, &c.locals(sk, t), hkx) {
            Ok(x) => x,
            Err(e) => return format!("pose {}", e.code),
        };
        root.push(w[0].translation);
        for (k, f) in feet.iter().enumerate() {
            if let Some(f) = f {
                tracks[k].push(w[*f].translation);
            }
        }
    }
    let dt = d / n as f64;
    let r0 = root[0];
    let r1 = root[n];
    let mut out = format!(
        "len {d:.3} s; root travel ({:.1}, {:.1}, {:.1})",
        r1[0] - r0[0],
        r1[1] - r0[1],
        r1[2] - r0[2]
    );
    for (k, tr) in tracks.iter().enumerate() {
        if tr.is_empty() {
            continue;
        }
        let zmin = tr.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let zmax = tr.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        let ymin = tr.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let ymax = tr.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let mut vs = Vec::new();
        for i in 0..n {
            if tr[i][2] < zmin + 2.0 && tr[i + 1][2] < zmin + 2.0 {
                vs.push([
                    (tr[i + 1][0] - tr[i][0]) / dt,
                    (tr[i + 1][1] - tr[i][1]) / dt,
                ]);
            }
        }
        let share = vs.len() as f64 / n as f64;
        let mean = |j: usize| vs.iter().map(|v| v[j]).sum::<f64>() / vs.len().max(1) as f64;
        let _ = write!(
            out,
            "; foot{k} bone {} z {zmin:.1}..{zmax:.1} y {ymin:.1}..{ymax:.1} down {:.0}% v ({:.1}, {:.1})",
            feet[k].unwrap_or(0),
            share * 100.0,
            mean(0),
            mean(1)
        );
    }
    out
}

fn run() -> Result<(), E> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 3 {
        return Err("walk_clip_probe MANIFEST TIMELINE OUT.txt".into());
    }
    let m = Manifest::load(Path::new(&a[0]))?;
    let vfs = Vfs::mount(&m, &Budget::new(m.limits.max_vfs_memory))?;
    let store = Store::open(&m, &Budget::new(m.limits.max_override_memory))?;
    let max = m.limits.max_memory;
    let ctx = Ctx { vfs: &vfs, max };
    let timeline = Timeline::parse(&std::fs::read_to_string(&a[1])?)?;
    let mut keys: Vec<FormKey> = Vec::new();
    for e in &timeline.events {
        if let What::Actor { reference, .. } = &e.what {
            let k = tl::norm(reference);
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let mut loader = Loader::new(
        &store,
        &vfs,
        &m.language,
        RuleLevel::Hypotheses,
        &Budget::new(max),
    );
    let switches = Switches {
        start: true,
        subgraph: true,
        folder: true,
        cycle: true,
        sit: false,
        flag_one: true,
        walk: false,
    };
    let mut out = String::new();
    let mut done: BTreeSet<(String, String)> = BTreeSet::new();
    for k in &keys {
        let b = Budget::new(max);
        let x = actor::resolve_reference(&mut loader, k, &SourceSpan::new("timeline", 0, 0), &b)?;
        let Some(p) = &x.plan else { continue };
        let Some(base) = &x.base else { continue };
        let kw = char_graph::actor_keywords(&store, base, &p.race, &b)?;
        let input = char_graph::Actor {
            race: &p.race,
            section: p.section,
            keywords: kw.as_ref().map_err(|s| s.as_str()),
        };
        let Ok(start) = char_graph::start_clip(&vfs, &store, &input, &switches, &b)? else {
            continue;
        };
        let skel = String::from_utf8_lossy(&p.skeleton).into_owned();
        if !done.insert((skel.clone(), start.clip.clone())) {
            continue;
        }
        let hkx = aclip::skeleton_hkx_path(&p.skeleton)
            .map(|x| String::from_utf8_lossy(&x).into_owned())
            .unwrap_or_default();
        let hkx = if hkx.to_ascii_lowercase().starts_with("meshes") {
            key_under("", &hkx)
                .map(|x| x.trim_start_matches('/').to_string())
                .unwrap_or(hkx)
        } else {
            key_under("meshes", &hkx).unwrap_or(hkx)
        };
        let sk = match vfs
            .read(&hkx, &b)
            .and_then(|bytes| aclip::HkSkeleton::read(&bytes, &hkx, &b))
        {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(out, "# skeleton {hkx}: {}", e.code);
                continue;
            }
        };
        let _ = writeln!(
            out,
            "## actor {}:{:08X} skeleton {hkx} start clip {} ({} steps)",
            k.plugin,
            k.object_id,
            start.clip,
            start.steps.len()
        );
        let _ = writeln!(
            out,
            "start clip motion: {}",
            motion(&ctx, &start.clip, &sk, &hkx)
        );
        let (cands, refused) = char_graph::walk_clips(&vfs, &store, &input, &switches, &start, &b)?;
        let _ = writeln!(
            out,
            "walking clip search: {} clips looked at, {refused} walks refused",
            cands.len()
        );
        let mut gait_of = |clip: &str| -> Result<gait::Gait, String> {
            let bb = Budget::new(max);
            let bytes = vfs.read(clip, &bb).map_err(|e| e.code.to_string())?;
            let c = aclip::Clip::read(&bytes, clip, &bb).map_err(|e| e.code.to_string())?;
            if !c.fits(&sk) {
                return Err("does not fit".into());
            }
            gait::read(&c, &sk, &hkx)
                .map_err(|e| e.code.to_string())?
                .ok_or_else(|| "no feet".to_string())
        };
        for c in &cands {
            let g = gait_of(&c.clip);
            let _ = writeln!(
                out,
                "  step {} event {} state {} mode {} speed {}: {} {}",
                c.step,
                c.event,
                c.to_state,
                c.generator.mode,
                c.generator.playback_speed,
                c.clip,
                match &g {
                    Ok(g) => format!(
                        "ground {:.1} (feet {:.1} {:.1}; stand {:.0}% {:.0}%; side {:.1} {:.1}; len {:.3}; runs {:?} {:?}) {}",
                        g.speed(),
                        g.feet[0].speed(),
                        g.feet[1].speed(),
                        g.feet[0].stands * 100.0,
                        g.feet[1].stands * 100.0,
                        g.feet[0].velocity[0],
                        g.feet[1].velocity[0],
                        g.duration,
                        g.feet[0].runs,
                        g.feet[1].runs,
                        g.refused().unwrap_or_else(|| "GAIT".into())
                    ),
                    Err(e) => format!("unread {e}"),
                }
            );
        }
        if let Ok(dbg) = std::env::var("WALK_PROBE_TRACK") {
            if let Some(c) = cands.iter().find(|c| c.clip.contains(dbg.as_str())) {
                let bb = Budget::new(max);
                let bytes = vfs.read(&c.clip, &bb)?;
                let clip = aclip::Clip::read(&bytes, &c.clip, &bb)?;
                let rest = aclip::worlds(&sk, &sk.reference, &hkx)?;
                let mut low: Vec<(usize, [f64; 3])> =
                    rest.iter().map(|a| a.translation).enumerate().collect();
                low.sort_by(|a, b| a.1[2].total_cmp(&b.1[2]));
                for (i, p) in low.iter().take(8) {
                    let _ = writeln!(
                        out,
                        "  low bone {i} parent {} rest ({:.1}, {:.1}, {:.1})",
                        sk.parents[*i], p[0], p[1], p[2]
                    );
                }
                let feet = gait::feet(&sk, &hkx)?.unwrap_or([0, 0]);
                let d = clip.duration();
                for i in 0..=74 {
                    let t = d * i as f64 / 74.0;
                    let w = aclip::worlds(&sk, &clip.locals(&sk, t), &hkx)?;
                    let a = w[feet[0]].translation;
                    let bpos = w[feet[1]].translation;
                    let _ = writeln!(out, "  t {t:.3} f0 y {:.1} z {:.1} | f1 y {:.1} z {:.1} | root ({:.1},{:.1},{:.1}) bone1 ({:.1},{:.1},{:.1})", a[1], a[2], bpos[1], bpos[2], w[0].translation[0], w[0].translation[1], w[0].translation[2], w[1].translation[0], w[1].translation[1], w[1].translation[2]);
                }
            }
        }
        for speed in [100.0, 300.0] {
            match char_graph::walk_clip(&cands, refused, speed, &mut gait_of) {
                Ok(w) => {
                    let _ = writeln!(
                        out,
                        "CHOSEN at {speed}: {} (step {} event {} state {}) ground {:.1} rate {:.3} slide per step {:.2} units (rate 1: {:.2}); {} gaits",
                        w.clip,
                        w.step,
                        w.event,
                        w.to_state,
                        w.gait.speed(),
                        w.rate,
                        w.gait.slide(w.rate, speed),
                        w.gait.slide(1.0, speed),
                        w.gaits
                    );
                }
                Err(e) => {
                    let _ = writeln!(out, "REFUSED at {speed}: {e}");
                }
            }
        }
        if done.len() >= 6 {
            break;
        }
    }
    std::fs::write(&a[2], out)?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
