//! Cell loading and output files. The loading sequence is the `render`
//! example's (crates/fo4-unpack/examples/render.rs), so both renderers see the
//! same draw list; the output rules are that example's too.
use fo4_core::{Budget, Manifest};
use fo4_render::draw::{Build, BuildOptions};
use fo4_scene::{Loader, RuleLevel};
use std::{
    io::Write,
    path::{Component, Path, PathBuf},
};

pub type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;

pub struct Loaded {
    pub build: Build,
    pub data_root: PathBuf,
    /// The cell's placed collision as a walking world, when asked for,
    /// with the terrain of the cell and its neighbours when it loads.
    pub walk: Option<fo4_walk::World>,
    /// `--actor-clip`: what the window needs to pose the actors again.
    pub animation: Option<crate::clip::Animation>,
    /// `--timeline`: the frame's camera and overlay.
    pub timeline: Option<crate::timeline::Drawn>,
    /// The light switches: the frame's light and which draws it lights
    /// (`fo4_render::Lighting`); `None` with every switch off.
    pub light: Option<(fo4_scene::light::Light, Vec<bool>)>,
    /// With `--walk`, for the play mode's activation: the placed reference
    /// of each source of the walking world and the object bounds of the
    /// scene's references it holds no collision for.
    #[cfg(feature = "script-event")]
    pub pick: Option<(Vec<Option<fo4_plugin::FormKey>>, fo4_play::pick::Boxes)>,
    /// With `--play-live-world`: what the window's live world needs (the
    /// dormant collision, the references' knowledge, the space, the drawn
    /// references by instance tag).
    #[cfg(feature = "script-event")]
    pub live: Option<crate::play::LiveLoad>,
    /// `--draw-water`: each drawn water square's grid and height.
    pub water: Vec<([i32; 2], f64)>,
    /// `--draw-held-doors`: each draw of a loaded door's model, its door
    /// and its world transform posed open ([`held_door_draws`]).
    pub doors: Vec<(
        usize,
        fo4_plugin::FormKey,
        Option<fo4_scene::transform::Transform>,
    )>,
    /// `--play-door-skin-posed` with `--draw-held-doors`: each skinned draw
    /// of a loaded door's model with its skin at rest and posed open
    /// ([`door_skin_draws`]).
    pub door_skins: Vec<DoorSkinDraw>,
    /// `--draw-static-leaves`: each draw a static's leaf turns
    /// ([`leaf_draws`]).
    pub leaves: Vec<LeafDraw>,
    /// `--draw-platform-skins`: each skinned draw of a named platform with
    /// its skin read at rest ([`skin_draws`]).
    pub skins: Vec<SkinDraw>,
    /// `--draw-ride-cuts-terrain` (`play_ride_terrain_cut_v1`): the
    /// terrain's draws (indices into the build's draw list); empty
    /// otherwise.
    pub terrain: Vec<usize>,
}

/// One skinned draw of a named platform's model, with its skin and each
/// bone's matrix at rest (`play_platform_skin_follows_parts_v1`,
/// `--draw-platform-skins`).
#[derive(Debug, Clone)]
pub struct SkinDraw {
    /// Index into the build's draw list.
    pub draw: usize,
    pub shape: fo4_scene::actor::pose::SkinnedShape,
    pub rest: Vec<fo4_scene::actor::pose::Affine>,
}

/// The largest distance, in model units, between a skinned draw's mesh
/// vertex and the same vertex skinned again at rest by [`skin_draws`]'s
/// reading for the reading to be used (else the draw stays as built).
pub const SKIN_REST_TOLERANCE: f64 = 1e-3;

/// `--draw-platform-skins` (`play_platform_skin_follows_parts_v1`): each
/// skinned draw of a named platform (a chain with bones,
/// `fo4_render::draw::DrawChain::bones`) with its skin and its bones'
/// matrices at rest (`fo4_scene::platform::skin_at_rest`), kept only when
/// skinning it again at rest gives the draw's mesh vertex for vertex within
/// [`SKIN_REST_TOLERANCE`]; one log line.
fn skin_draws(
    build: &Build,
    loader: &Loader<'_>,
    doors: &[DoorSkinDraw],
    limits: &fo4_core::Limits,
    b: &Budget,
) -> fo4_core::Result<Vec<SkinDraw>> {
    let mut out = Vec::new();
    let mut refused = Vec::new();
    // A held door's skinned draw is posed by its own reading
    // ([`door_skin_draws`]), not by a platform's parts.
    for c in build
        .chains
        .iter()
        .filter(|c| !c.bones.is_empty() && !doors.iter().any(|d| d.draw == c.draw))
    {
        let (Some(d), Some(&shape)) = (build.list.draws.get(c.draw), c.blocks.last()) else {
            continue;
        };
        let Some(asset) = loader.assets.nodes.iter().position(|n| n.path == c.model) else {
            refused.push(format!("draw {}: model not among the assets", c.draw));
            continue;
        };
        let Some((skin, rest)) =
            fo4_scene::platform::skin_at_rest(loader, asset, shape, limits, b)?
        else {
            refused.push(format!("draw {}: no skin", c.draw));
            continue;
        };
        let Some(mesh) = build.list.meshes.get(d.mesh) else {
            continue;
        };
        let mut again = Vec::new();
        skin.positions(&rest, &mut again);
        let far = if again.len() == mesh.vertices.len() {
            again
                .iter()
                .zip(&mesh.vertices)
                .map(|(a, v)| {
                    (0..3)
                        .map(|i| (a[i] - v.position[i]).abs())
                        .fold(0.0, f64::max)
                })
                .fold(0.0, f64::max)
        } else {
            f64::INFINITY
        };
        if far > SKIN_REST_TOLERANCE {
            refused.push(format!(
                "draw {}: skinned again at rest {} of {} vertices, {far:.2e} units off",
                c.draw,
                again.len(),
                mesh.vertices.len()
            ));
            continue;
        }
        out.push(SkinDraw {
            draw: c.draw,
            shape: skin,
            rest,
        });
    }
    println!(
        "platforms: {} skinned draws read for their bones to follow the parts (play_platform_skin_follows_parts_v1), {} not{}",
        out.len(),
        refused.len(),
        if refused.is_empty() {
            String::new()
        } else {
            format!(": {}", refused.join("; "))
        }
    );
    Ok(out)
}

/// One skinned draw of a held door's model, with its skin and each bone's
/// matrix at rest and posed by the model's sequence named Open at its last
/// key (`play_door_skin_posed_v1`, `--play-door-skin-posed`).
#[derive(Debug, Clone)]
pub struct DoorSkinDraw {
    /// Index into the build's draw list.
    pub draw: usize,
    /// The placed door (normalised key).
    pub reference: fo4_plugin::FormKey,
    pub shape: fo4_scene::actor::pose::SkinnedShape,
    pub rest: Vec<fo4_scene::actor::pose::Affine>,
    pub open: Vec<fo4_scene::actor::pose::Affine>,
}

/// `--play-door-skin-posed` (`play_door_skin_posed_v1`): each skinned draw
/// of a door of `keys` (a chain with bones whose instance is the door's)
/// with its skin read at rest and posed by the model's sequence named Open
/// (`fo4_scene::platform::skin_posed`), kept only when skinning it again
/// at rest gives the draw's mesh vertex for vertex within
/// [`SKIN_REST_TOLERANCE`] and the sequence sets a node; one log line.
fn door_skin_draws(
    build: &Build,
    loader: &Loader<'_>,
    keys: &[fo4_plugin::FormKey],
    limits: &fo4_core::Limits,
    b: &Budget,
) -> fo4_core::Result<Vec<DoorSkinDraw>> {
    use fo4_scene::timeline::norm;
    let wanted: std::collections::BTreeSet<fo4_plugin::FormKey> = keys.iter().map(norm).collect();
    let refs: std::collections::BTreeMap<u32, fo4_plugin::FormKey> = build
        .instances
        .iter()
        .map(|i| (i.index, norm(&i.reference)))
        .collect();
    let mut out = Vec::new();
    let mut refused = Vec::new();
    for c in build.chains.iter().filter(|c| !c.bones.is_empty()) {
        let (Some(d), Some(&shape)) = (build.list.draws.get(c.draw), c.blocks.last()) else {
            continue;
        };
        let Some(k) = refs.get(&d.instance).filter(|k| wanted.contains(*k)) else {
            continue;
        };
        let Some(asset) = loader.assets.nodes.iter().position(|n| n.path == c.model) else {
            refused.push(format!("draw {}: model not among the assets", c.draw));
            continue;
        };
        let Some((skin, rest, open)) =
            fo4_scene::platform::skin_posed(loader, asset, shape, "Open", limits, b)?
        else {
            refused.push(format!("draw {}: no skin", c.draw));
            continue;
        };
        let Some(open) = open else {
            refused.push(format!("draw {}: no Open sequence setting a node", c.draw));
            continue;
        };
        let Some(mesh) = build.list.meshes.get(d.mesh) else {
            continue;
        };
        let mut again = Vec::new();
        skin.positions(&rest, &mut again);
        let far = if again.len() == mesh.vertices.len() {
            again
                .iter()
                .zip(&mesh.vertices)
                .map(|(a, v)| {
                    (0..3)
                        .map(|i| (a[i] - v.position[i]).abs())
                        .fold(0.0, f64::max)
                })
                .fold(0.0, f64::max)
        } else {
            f64::INFINITY
        };
        if far > SKIN_REST_TOLERANCE {
            refused.push(format!(
                "draw {}: skinned again at rest {} of {} vertices, {far:.2e} units off",
                c.draw,
                again.len(),
                mesh.vertices.len()
            ));
            continue;
        }
        out.push(DoorSkinDraw {
            draw: c.draw,
            reference: k.clone(),
            shape: skin,
            rest,
            open,
        });
    }
    let doors: std::collections::BTreeSet<&fo4_plugin::FormKey> =
        out.iter().map(|d| &d.reference).collect();
    println!(
        "doors: {} skinned draws of {} doors posed by their sequence named Open (play_door_skin_posed_v1), {} not{}",
        out.len(),
        doors.len(),
        refused.len(),
        if refused.is_empty() {
            String::new()
        } else {
            format!(": {}", refused.join("; "))
        }
    );
    Ok(out)
}

/// One draw of a static's model that its leaf turns
/// (`play_static_leaf_two_pose_v1`, `--draw-static-leaves`).
#[derive(Debug, Clone, PartialEq)]
pub struct LeafDraw {
    /// Index into the build's draw list.
    pub draw: usize,
    /// The placed static.
    pub reference: fo4_plugin::FormKey,
    /// The draw's world transform with the leaf at its keyed pose (the
    /// rotation key farthest from the stored one).
    pub keyed: fo4_scene::transform::Transform,
    /// The world-axis box of the static's object bounds (OBND) placed by
    /// its reference: the collision marker boxes that meet it decide the
    /// pose.
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// The mean of the static's turned draws' vertices in the world, with
    /// the leaf stored and keyed: the pose nearer the boxes that meet the
    /// static is the one that holds the way.
    pub stored_at: [f64; 3],
    pub keyed_at: [f64; 3],
}

/// `--draw-static-leaves` (`play_static_leaf_two_pose_v1`): for each
/// instance of `scene` drawn under the rule, its model's leaf
/// (`fo4_scene::leaf::read`), and each of its draws whose node chain passes
/// through the leaf's node with its world transform at the leaf's keyed
/// pose (`fo4_scene::leaf::key_motion`, turned into the world by the
/// static's placement); one log line per static.
fn leaf_draws(
    build: &Build,
    scene: &fo4_scene::Scene,
    loader: &Loader<'_>,
    b: &Budget,
) -> fo4_core::Result<Vec<LeafDraw>> {
    use fo4_scene::timeline::norm;
    use fo4_scene::transform::Transform;
    let mut placed = std::collections::BTreeMap::new();
    for i in &scene.instances {
        if !i
            .state
            .hypotheses()
            .contains(&fo4_scene::hypotheses::STATIC_LEAF_TWO_POSE)
        {
            continue;
        }
        let (Some(base), Some(t)) = (&i.base, i.reference.data.transform) else {
            continue;
        };
        let Some(&asset) = base.assets.first() else {
            continue;
        };
        let Ok(r) = Transform::euler(t, i.reference.data.scale.unwrap_or(1.0)) else {
            continue;
        };
        // The object bounds placed: the box of their eight corners.
        let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        if let Some(o) = base.common.bounds {
            for k in 0..8 {
                let c = [0, 1, 2].map(|a| f64::from(o[a + if k & (1 << a) != 0 { 3 } else { 0 }]));
                let w = r.apply(c);
                for a in 0..3 {
                    min[a] = min[a].min(w[a]);
                    max[a] = max[a].max(w[a]);
                }
            }
        }
        placed.insert(norm(&i.reference.key), (asset, r, min, max));
    }
    if placed.is_empty() {
        return Ok(Vec::new());
    }
    let refs: std::collections::BTreeMap<u32, fo4_plugin::FormKey> = build
        .instances
        .iter()
        .map(|i| (i.index, norm(&i.reference)))
        .collect();
    let mut out = Vec::new();
    for (k, (asset, r, min, max)) in &placed {
        let chains: Vec<&fo4_render::draw::DrawChain> = build
            .chains
            .iter()
            .filter(|c| {
                build
                    .list
                    .draws
                    .get(c.draw)
                    .and_then(|d| refs.get(&d.instance))
                    == Some(k)
            })
            .collect();
        let read = loader.assets.with_decoded(*asset, &b.child(), |d| {
            let fo4_scene::DecodedAsset::Model(n) = d else {
                return Ok(None);
            };
            let Ok(leaf) = fo4_scene::leaf::read(&n, b)? else {
                return Ok(None);
            };
            let mut turned = Vec::new();
            for c in &chains {
                if !c.bones.is_empty() {
                    continue;
                }
                if let Some(m) = fo4_scene::leaf::key_motion(&n, &leaf, &c.blocks) {
                    turned.push((c.draw, m));
                }
            }
            Ok(Some((leaf.key_time, leaf.key_angle, turned)))
        })?;
        let Some((time, angle, turned)) = read else {
            println!(
                "leaves: {} drawn under play_static_leaf_two_pose_v1 but its leaf does not read: drawn as stored",
                fo4_scene::timeline::key_text(k)
            );
            continue;
        };
        // Each turned draw's world transform keyed, and the mean of the
        // turned draws' vertices stored and keyed.
        let mut posed = Vec::new();
        let (mut stored_sum, mut keyed_sum, mut n) = ([0.0; 3], [0.0; 3], 0usize);
        for (draw, m) in &turned {
            let Some(d) = build.list.draws.get(*draw) else {
                continue;
            };
            let keyed = r
                .compose(*m)
                .compose(fo4_scene::leaf::inverse(*r))
                .compose(d.world);
            if let Some(mesh) = build.list.meshes.get(d.mesh) {
                for v in &mesh.vertices {
                    let (a, b) = (d.world.apply(v.position), keyed.apply(v.position));
                    for i in 0..3 {
                        stored_sum[i] += a[i];
                        keyed_sum[i] += b[i];
                    }
                    n += 1;
                }
            }
            posed.push((*draw, keyed));
        }
        let mean = |v: [f64; 3]| v.map(|x| x / n.max(1) as f64);
        let (stored_at, keyed_at) = (mean(stored_sum), mean(keyed_sum));
        for (draw, keyed) in posed {
            out.push(LeafDraw {
                draw,
                reference: k.clone(),
                keyed,
                min: *min,
                max: *max,
                stored_at,
                keyed_at,
            });
        }
        println!(
            "leaves: {} drawn as stored, {} of its {} draws turned by {:.1} degrees (its farthest key, at {:.3} s) for its other pose; the turned draws' mean at ({:.0}, {:.0}, {:.0}) stored, ({:.0}, {:.0}, {:.0}) keyed; the collision marker boxes meeting its bounds ({:.0}, {:.0}, {:.0}) to ({:.0}, {:.0}, {:.0}) pick the pose (play_static_leaf_two_pose_v1)",
            fo4_scene::timeline::key_text(k),
            turned.len(),
            chains.len(),
            angle.to_degrees(),
            time,
            stored_at[0],
            stored_at[1],
            stored_at[2],
            keyed_at[0],
            keyed_at[1],
            keyed_at[2],
            min[0],
            min[1],
            min[2],
            max[0],
            max[1],
            max[2]
        );
    }
    Ok(out)
}

/// The inverse of a transform with an orthonormal rotation and a scale
/// that is not 0 (`Transform::apply` is `t + s R^T p`).
fn inverse(t: fo4_scene::transform::Transform) -> fo4_scene::transform::Transform {
    let r = t.rotation;
    let s = 1.0 / t.scale;
    fo4_scene::transform::Transform {
        rotation: std::array::from_fn(|i| std::array::from_fn(|j| r[j][i])),
        translation: std::array::from_fn(|i| {
            -s * (0..3).map(|j| r[i][j] * t.translation[j]).sum::<f64>()
        }),
        scale: s,
    }
}

/// The motion in the model's space that its sequence named `Open` gives a
/// draw's node chain at the sequence's last key (`play_door_drawn_as_held_v1`
/// over `nif_sequence_chain_pose_v1`): the chain posed, after the chain as
/// stored undone. `None` when the model has no such sequence or it sets no
/// block of the chain.
fn open_motion(
    loader: &Loader<'_>,
    asset: usize,
    chain: &[usize],
    b: &Budget,
) -> fo4_core::Result<Option<fo4_scene::transform::Transform>> {
    loader.assets.with_decoded(asset, &b.child(), |d| {
        let fo4_scene::DecodedAsset::Model(n) = d else {
            return Ok(None);
        };
        let seqs = fo4_scene::sequence::sequences(&n);
        let Some(s) = seqs.iter().find(|s| s.name == "Open") else {
            return Ok(None);
        };
        Ok(
            fo4_scene::sequence::chain_pose(&n, s, chain, false, f64::from(s.stop), b)?
                .map(|p| p.posed.compose(inverse(p.stored))),
        )
    })
}

/// `--draw-held-doors` (`play_door_drawn_as_held_v1`): each draw of a
/// door of `keys` with its node chain, the door, and the draw's world
/// transform with the chain posed open ([`open_motion`], turned into the
/// world by the door's placement); `None` when no open pose is read.
fn held_door_draws(
    build: &Build,
    scene: &fo4_scene::Scene,
    loader: &Loader<'_>,
    keys: &[fo4_plugin::FormKey],
    b: &Budget,
) -> fo4_core::Result<
    Vec<(
        usize,
        fo4_plugin::FormKey,
        Option<fo4_scene::transform::Transform>,
    )>,
> {
    use fo4_scene::timeline::norm;
    let wanted: std::collections::BTreeSet<fo4_plugin::FormKey> = keys.iter().map(norm).collect();
    let mut placed = std::collections::BTreeMap::new();
    for i in &scene.instances {
        let k = norm(&i.reference.key);
        if !wanted.contains(&k) {
            continue;
        }
        let (Some(base), Some(t)) = (&i.base, i.reference.data.transform) else {
            continue;
        };
        let Some(&asset) = base.assets.first() else {
            continue;
        };
        let Ok(r) =
            fo4_scene::transform::Transform::euler(t, i.reference.data.scale.unwrap_or(1.0))
        else {
            continue;
        };
        placed.insert(k, (asset, r));
    }
    let refs: std::collections::BTreeMap<u32, fo4_plugin::FormKey> = build
        .instances
        .iter()
        .map(|i| (i.index, norm(&i.reference)))
        .collect();
    let mut out = Vec::new();
    for c in &build.chains {
        let Some(d) = build.list.draws.get(c.draw) else {
            continue;
        };
        let Some(k) = refs.get(&d.instance).filter(|k| wanted.contains(*k)) else {
            continue;
        };
        let open = match placed.get(k) {
            Some((asset, r)) if c.bones.is_empty() => open_motion(loader, *asset, &c.blocks, b)?
                .map(|m| r.compose(m).compose(inverse(*r)).compose(d.world)),
            _ => None,
        };
        out.push((c.draw, k.clone(), open));
    }
    Ok(out)
}

/// The manifest with its data root, the plugins and the mounted archives:
/// shared read-only with every other thread of the process that opened the
/// same manifest (`fo4_plugin::shared`; in the scripted play window the
/// run's, the walker's build-ahead thread's and the way's search's).
pub struct Sources {
    pub manifest: Manifest,
    pub store: std::sync::Arc<fo4_plugin::typed::Store>,
    pub vfs: std::sync::Arc<fo4_vfs::Vfs>,
}

/// Opens the plugins and mounts the archives of `manifest` with `data` as
/// its root, or takes the ones another thread holds for it.
pub fn open(manifest: &str, data: &str) -> AnyResult<Sources> {
    let mut manifest = Manifest::load(Path::new(manifest))?;
    manifest.root = canonical(Path::new(data))?;
    let fo4_plugin::shared::Opened { store, vfs, .. } = fo4_plugin::shared::open(&manifest)?;
    if !store.diagnostics.is_empty() {
        return Err("PluginDiagnostics: inspect records with fo4-unpack before rendering".into());
    }
    vfs.check_complete()?;
    Ok(Sources {
        manifest,
        store,
        vfs,
    })
}

/// The rules walk mode relies on before any collision is placed: the
/// controller's own (every movement number, triangle sidedness).
pub fn walk_rules() -> Vec<&'static str> {
    let mut rules = fo4_walk::rules::PARAMS.to_vec();
    rules.push(fo4_walk::rules::TRIANGLE_SIDES);
    rules
}

/// Stored bytes the viewer keeps as blocks at most, apart from the decoded
/// textures' budget of the reference options. 640 MiB since the poses step:
/// the town frame of the museum step's furthest run at 1470 s keeps 539 MiB
/// of blocks with every actor drawn (`--memory-report`; 512 MiB refused 9
/// of its actors). A viewer bound, not a claim about the game.
pub const BLOCK_BYTES: u64 = 640 << 20;

/// Build options of a texture policy at `level`.
pub fn build_options(textures: crate::cli::Textures, level: RuleLevel) -> BuildOptions {
    match textures {
        crate::cli::Textures::Reference => BuildOptions::reference(level),
        crate::cli::Textures::Blocks {
            cap,
            alpha_tested_cap,
        } => BuildOptions::with_blocks(
            level,
            fo4_render::draw::BlockOptions {
                max_dimension: cap,
                max_alpha_tested_dimension: alpha_tested_cap,
                max_bytes: BLOCK_BYTES,
            },
        ),
    }
}

/// Named in the error when the scene's credits exceed `--scene-memory`.
pub const SCENE_MEMORY: &str = "credits of the loaded scene; raise with --scene-memory MIB";

/// The viewer's allocation account: `scene_memory` bounds what the scene
/// keeps, and the manifest's `max_memory` each child scope (one cell read,
/// one asset decode, one terrain piece's textures).
pub fn scene_budget(scene_memory: u64, limits: &fo4_core::Limits) -> Budget {
    Budget::metered(scene_memory)
        .with_scope_limit(limits.max_memory)
        .named(SCENE_MEMORY)
}

/// `f` in a child scope of `budget`, whose charges `budget` keeps when `f`
/// succeeds: what one cell or one piece reads is bounded by the scope
/// limit, and what the scene keeps of it by the scene's ceiling.
fn scoped<T>(
    budget: &Budget,
    f: impl FnOnce(&Budget) -> fo4_core::Result<T>,
) -> fo4_core::Result<T> {
    let scope = budget.child();
    let out = f(&scope)?;
    scope.commit(budget)?;
    Ok(out)
}

/// One line: how many placed actors the scene has, how many are drawn and
/// how many are left out.
pub fn actor_summary(actors: &fo4_scene::actor::Actors, build: &fo4_render::draw::Build) -> String {
    let omitted: std::collections::BTreeSet<u32> =
        build.omitted.iter().map(|o| o.instance).collect();
    let drawn = build.actors.iter().filter(|i| !omitted.contains(i)).count();
    format!(
        "actors: {} placed ({} more initially disabled, {} distant), {} drawn, {} left out; {} rigid shapes of drawn models not drawn",
        actors.actors.len(),
        actors.disabled,
        actors.distant,
        drawn,
        build.actors.len() - drawn,
        build.actor_rigid_shapes,
    )
}
/// One line per placed actor: drawn with what, or why not.
pub fn actor_lines(
    actors: &fo4_scene::actor::Actors,
    build: &fo4_render::draw::Build,
) -> Vec<String> {
    let mut out = Vec::new();
    for (a, index) in actors.actors.iter().zip(&build.actors) {
        let id = format!("{}:{:06x}", a.reference.plugin, a.reference.object_id);
        let omission = build.omitted.iter().find(|o| o.instance == *index);
        let notes = if a.notes.is_empty() {
            String::new()
        } else {
            format!("; {}", a.notes.join("; "))
        };
        let head: Vec<String> = build
            .actor_head_omissions
            .iter()
            .filter(|o| o.instance == *index)
            .flat_map(|o| o.causes.iter().map(|e| format!("{} {}", e.code, e.found)))
            .collect();
        let head = if head.is_empty() {
            String::new()
        } else {
            format!("; head parts left out: {}", head.join(", "))
        };
        match (omission, &a.plan) {
            (None, Some(plan)) => out.push(format!(
                "actor {id} (tag {index}): drawn, section {}, {} parts{notes}{head}",
                plan.section + 1,
                plan.parts.len()
            )),
            (Some(o), Some(_)) => {
                let causes: Vec<String> = o
                    .causes
                    .iter()
                    .map(|e| match e.code.as_str() {
                        "ActorNotDrawable" => format!("{} at this level", e.code),
                        _ => format!("{} {}", e.code, e.found),
                    })
                    .collect();
                out.push(format!(
                    "actor {id} (tag {index}): not drawn: {}{notes}",
                    causes.join(", ")
                ))
            }
            (Some(_), None) => out.push(format!("actor {id} (tag {index}): not drawn{notes}")),
            (None, None) => out.push(format!("actor {id} (tag {index}): not drawn{notes}")),
        }
    }
    out
}

/// Where a cell load's time goes, step by step (the play window's
/// measurement line; it changes nothing loaded).
pub(crate) struct Steps {
    last: std::time::Instant,
    /// This thread's archive clock at the last mark (`fo4_vfs::archive_clock`).
    files: (f64, f64),
    /// (step, seconds, of them reading stored archive bytes, of them
    /// inflating them).
    out: Vec<(&'static str, f64, f64, f64)>,
}

impl Steps {
    pub(crate) fn new() -> Steps {
        Steps {
            last: std::time::Instant::now(),
            files: fo4_vfs::archive_clock::now(),
            out: Vec::new(),
        }
    }

    /// The seconds since the last mark, under `name`, with the part of them
    /// this thread spent reading and inflating archive bytes.
    pub(crate) fn mark(&mut self, name: &'static str) {
        let now = std::time::Instant::now();
        let files = fo4_vfs::archive_clock::now();
        self.out.push((
            name,
            now.duration_since(self.last).as_secs_f64(),
            files.0 - self.files.0,
            files.1 - self.files.1,
        ));
        self.last = now;
        self.files = files;
    }

    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub(crate) fn line(&self) -> String {
        self.out
            .iter()
            .map(|(n, s, _, _)| format!("{n} {s:.2} s"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The steps whose archive reads took a hundredth of a second or more:
    /// `step read R s, inflate I s, rest X s` (the rest: parsing, building
    /// and everything else of the step on this thread).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub(crate) fn files_line(&self) -> String {
        let parts: Vec<String> = self
            .out
            .iter()
            .filter(|(_, _, r, i)| r + i >= 0.01)
            .map(|(n, s, r, i)| {
                format!(
                    "{n} read {r:.2} s, inflate {i:.2} s, rest {:.2} s",
                    (s - r - i).max(0.0)
                )
            })
            .collect();
        if parts.is_empty() {
            "no step read archive bytes for 0.01 s".to_string()
        } else {
            parts.join("; ")
        }
    }
}

/// What one cell load leaves for the next (viewer policy: the play window's
/// cell loads, `crate::play`): the scene assets (models, materials and
/// textures as read from the archives), from which a load whose path
/// policy and clock switches are the same starts instead of an empty
/// cache, so the cells shared by neighbouring grid squares are not read
/// again; and the cells the named platforms are placed in
/// (`fo4_scene::platform::PlacedCells`), so the store's placements are
/// read once per name. What the load builds is what an empty slot gives.
#[derive(Default)]
pub struct KeptAssets<'s> {
    pub assets: Option<fo4_scene::Assets<'s>>,
    pub placed: fo4_scene::platform::PlacedCells,
}

/// The most memory the kept assets may hold for the next load to start from
/// them (else the next load starts empty).
pub const KEPT_ASSETS_MAX: u64 = 768 << 20;

/// The most bytes of files the kept assets keep for the next read of the
/// same asset (`fo4_scene::Assets::keep_files`; viewer policy). At 512 MiB
/// the opening's first outdoor square and the casts between the loads
/// already filled it, and each next square read most of its files again
/// (the fifteenth sessions: 960 of them at the first crossing); at 1 GiB
/// the headless replay of those loads reads about 140 files a load from
/// the archives, the process's peak 2.5 GB against 2.4. 640 MiB since the
/// thirty-eighth round, with the age ([`KEPT_LOADS`]): over the 36th A in
/// the window the aged files sat at 450 to 750 MiB after the first squares
/// and the loads read at most about a hundred files again. 320 MiB since
/// the fiftieth round: on the 48th F's record the window's peak at the
/// fork's hand-over was 4954 to 5010 MB with 640 MiB of files and 192 of
/// models kept, 4389 MB with 320 and 96 (`FO4_VIEW_KEPT_FILES_MIB`,
/// `FO4_VIEW_MODEL_MEMO_MIB`), the next loads' times within a second.
pub const KEPT_FILES_MAX: u64 = 320 << 20;

/// [`KEPT_FILES_MAX`], or `FO4_VIEW_KEPT_FILES_MIB` mebibytes when set
/// (measurement only).
pub fn kept_files_max() -> u64 {
    std::env::var("FO4_VIEW_KEPT_FILES_MIB")
        .ok()
        .and_then(|x| x.parse::<u64>().ok())
        .map_or(KEPT_FILES_MAX, |m| m << 20)
}

/// The most the kept assets keep of the models they parsed for the next
/// read of the same model (`fo4_scene::Assets::keep_models`; viewer
/// policy): each model's file bytes and its parse's credits. Not counted
/// in [`KEPT_ASSETS_MAX`]'s measure. 192 MiB since the thirty-eighth
/// round (256 before), with the age ([`KEPT_LOADS`]); 96 MiB since the
/// fiftieth round (with [`KEPT_FILES_MAX`]'s halving).
pub const KEPT_MODELS_MAX: u64 = 96 << 20;

/// [`KEPT_MODELS_MAX`], or `FO4_VIEW_MODEL_MEMO_MIB` mebibytes when set
/// (`0`: no model kept; measurement only).
pub fn kept_models_max() -> u64 {
    std::env::var("FO4_VIEW_MODEL_MEMO_MIB")
        .ok()
        .and_then(|x| x.parse::<u64>().ok())
        .map_or(KEPT_MODELS_MAX, |m| m << 20)
}

/// The cell loads a kept file or model stays for unused (viewer policy):
/// the files and models the latest `KEPT_LOADS` cell loads of the play
/// window did not read leave at the next load's start, whatever room the
/// caps still have ([`fo4_scene::Assets::age_kept`]). A load reads the
/// squares about the walker, so what leaves is what the squares left
/// behind read; a file read again later is extracted again. Two since the
/// thirty-eighth round.
pub const KEPT_LOADS: u64 = 2;

/// [`KEPT_LOADS`], or `FO4_VIEW_KEPT_LOADS` when set (measurement only).
pub fn kept_loads() -> u64 {
    std::env::var("FO4_VIEW_KEPT_LOADS")
        .ok()
        .and_then(|x| x.parse::<u64>().ok())
        .map_or(KEPT_LOADS, |n| n.max(1))
}

/// Each loaded grid square of `--around`: its offset, its grid and the
/// cell that claims it (`-` when none), the centre first.
pub fn squares_line(a: &fo4_scene::grid::Around) -> String {
    let grid = |g: Option<[i32; 2]>| g.map_or("-".to_string(), |g| format!("[{}, {}]", g[0], g[1]));
    std::iter::once(format!(
        "[0, 0] grid {} cell {}",
        grid(a.grid),
        fo4_scene::timeline::key_text(&a.cell)
    ))
    .chain(a.neighbours.iter().map(|n| {
        format!(
            "{:?} grid {} cell {}",
            n.offset,
            grid(n.grid),
            n.cell
                .as_ref()
                .map_or("-".to_string(), fo4_scene::timeline::key_text)
        )
    }))
    .collect::<Vec<_>>()
    .join("; ")
}

/// The models, materials and textures a load parsed (`after` less
/// `before`, [`fo4_scene::assets::Assets::parses`]): one line, a
/// measurement of where the draw list's time goes.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn parses_line(before: [(u64, f64); 3], after: [(u64, f64); 3]) -> String {
    let names = ["models", "materials", "textures"];
    names
        .iter()
        .zip(before.iter().zip(after.iter()))
        .map(|(n, (b, a))| {
            format!(
                "{n} {} in {:.2} s",
                a.0.saturating_sub(b.0),
                (a.1 - b.1).max(0.0)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `loader` starts from the assets `slot` keeps when they were read the
/// same way (path policy, clock switches), hold at most
/// [`KEPT_ASSETS_MAX`] and fit in `budget`, the load's (`--scene-memory`),
/// which they are then charged to; else from empty ones. Either way they
/// keep the files they read, up to [`KEPT_FILES_MAX`].
pub fn take_kept<'s>(slot: &mut KeptAssets<'s>, loader: &mut Loader<'s>, budget: &Budget) {
    if let Some(mut a) = slot.assets.take() {
        if a.clock == loader.assets.clock
            && a.path_policy == loader.assets.path_policy
            && !a.unavailable()
            && a.memory_used() <= KEPT_ASSETS_MAX
            && a.account_to(budget).is_ok()
        {
            loader.assets = a;
        }
    }
    loader.assets.keep_files(kept_files_max());
    loader.assets.keep_models(kept_models_max());
}

#[allow(clippy::too_many_arguments)]
pub fn cell<'s>(
    sources: Option<&'s Sources>,
    manifest: &str,
    data: &str,
    cell: &str,
    level: RuleLevel,
    walk: bool,
    terrain: bool,
    around: u32,
    options: BuildOptions,
    scene_memory: u64,
    actors: bool,
    clip: Option<&crate::clip::Options>,
    script_event: Option<&crate::vm_event::ScriptEvent>,
    timeline: Option<(&crate::timeline::Args, &crate::timeline::Prepared)>,
    light: (fo4_scene::light::Switches, fo4_scene::light::Assumptions),
    play_live: bool,
    drawing: crate::cli::Drawing,
    platforms: &[fo4_plugin::FormKey],
    kept: Option<&mut KeptAssets<'s>>,
) -> AnyResult<Loaded> {
    // The game data a caller keeps open, else opened for this load (and no
    // assets kept: they would outlive the data they were read from).
    let Some(src) = sources else {
        let opened = open(manifest, data)?;
        return crate::load::cell(
            Some(&opened),
            manifest,
            data,
            cell,
            level,
            walk,
            terrain,
            around,
            options,
            scene_memory,
            actors,
            clip,
            script_event,
            timeline,
            light,
            play_live,
            drawing,
            platforms,
            None,
        );
    };
    #[cfg(not(feature = "script-event"))]
    let _ = play_live;
    #[cfg(feature = "script-event")]
    let load_started = std::time::Instant::now();
    if walk {
        fo4_walk::accept(&walk_rules(), level, fo4_scene::hypotheses::status)?;
    }
    #[cfg(feature = "script-event")]
    if script_event.is_some() && level != RuleLevel::Hypotheses {
        return Err(format!(
            "ScriptEventRuleLevel: --script-event relies on the pending rules {:?} (--under-hypotheses)",
            crate::vm_event::rules()
        )
        .into());
    }
    #[cfg(not(feature = "script-event"))]
    if script_event.is_some() {
        return Err("--script-event needs a viewer built with --features script-event".into());
    }
    // The game data a caller keeps open, else opened for this load.
    let Sources {
        manifest,
        store,
        vfs,
    } = src;
    let limits = &manifest.limits;
    let budget = scene_budget(scene_memory, limits);
    let mut loader = Loader::new(store, vfs, &manifest.language, level, &budget);
    // The clock's switches (off by default) change how models are read.
    if options.clock.any() {
        loader.set_clock_switches(options.clock, &budget);
    }
    // `--draw-child-flag-agrees` (off by default): render readiness reads
    // the agreeing own flags' chains (`xesp_child_flag_agrees_chain_v1`).
    if drawing.child_flag_agrees {
        loader.set_render_child_flag_agrees(true);
    }
    // `--draw-static-fields` and `--draw-static-leaves` (off by default):
    // render readiness sets a static's four reference fields and a leaf
    // model's animation blockers aside (`refr_static_fields_render_unchanged_v1`,
    // `play_static_leaf_two_pose_v1`).
    if drawing.static_fields {
        loader.set_render_static_fields(true);
    }
    if drawing.static_leaves {
        loader.set_render_static_leaves(true);
    }
    // `--draw-reference-alpha` (off by default): render readiness sets a
    // reference's unread `XALP` aside (`refr_xalp_render_unchanged_v1`).
    if drawing.reference_alpha {
        loader.set_render_reference_alpha(true);
    }
    // `--draw-scripted-as-stored` (off by default): render readiness sets
    // a reference's scripts' blocker aside (`refr_script_render_as_stored_v1`).
    if drawing.scripted {
        loader.set_render_scripted(true);
    }
    // `--draw-activator-fields` (off by default): render readiness sets an
    // activator's unread PNAM, FNAM and ATTX aside
    // (`acti_fields_render_unchanged_v1`).
    if drawing.activator_fields {
        loader.set_render_activator_fields(true);
    }
    // `--draw-activator-receiver` (off by default): render readiness sets
    // an activator's unread RADR and its reference's XLRT aside
    // (`acti_receiver_location_render_unchanged_v1`).
    if drawing.activator_receiver {
        loader.set_render_activator_receiver(true);
    }
    // `--draw-furniture-fields` (off by default): render readiness sets a
    // furniture's unread PNAM, FNAM, MNAM, SNAM and WBDT aside
    // (`furn_fields_render_unchanged_v1`).
    if drawing.furniture_fields {
        loader.set_render_furniture_fields(true);
    }
    // `--draw-furniture-template` (off by default): render readiness sets a
    // furniture's object template and activate text aside
    // (`furn_template_text_render_unchanged_v1`).
    if drawing.furniture_template {
        loader.set_render_furniture_template(true);
    }
    // `--draw-static-parts` (off by default): render readiness sets aside
    // a static's model blockers no rule covers when a shape of its model
    // stays, the draw leaving out the rest (`static_unmoved_parts_drawn_v1`).
    if drawing.static_parts {
        loader.set_render_static_parts(true);
    }
    // `--draw-activator-parts` (off by default; with --draw-static-parts):
    // an activator refused for its animation is drawn by its unmoved parts
    // (`acti_unmoved_parts_drawn_v1`).
    if drawing.activator_parts {
        loader.set_render_activator_parts(true);
    }
    // `--draw-furniture-parts` (off by default; with --draw-static-parts):
    // a furniture refused for its animation is drawn by its unmoved parts
    // (`furn_unmoved_parts_drawn_v1`).
    if drawing.furniture_parts {
        loader.set_render_furniture_parts(true);
        // `--draw-furniture-at-rest` (`furn_parts_drawn_at_rest_v1`): the
        // shapes a controller can drive kept at their stored transforms.
        loader.set_render_furniture_at_rest(drawing.furniture_at_rest);
    }
    // The assets the previous load left, when they were read the same way.
    let mut kept = kept;
    if let Some(slot) = kept.as_deref_mut() {
        take_kept(slot, &mut loader, &budget);
        // One round of the kept files and models a cell load: what the
        // loads before did not read again leaves (`KEPT_LOADS`).
        let [files, models] = loader.assets.age_kept(kept_loads());
        if files.0 + models.0 > 0 {
            let mib = |n: u64| n as f64 / f64::from(1u32 << 20);
            println!(
                "kept for the loads: {} files ({:.1} MiB) and {} models ({:.1} MiB) left, unused in the {} latest loads",
                files.0,
                mib(files.1),
                models.0,
                mib(models.1),
                kept_loads()
            );
        }
    }
    // The parses the load makes (`play: load parses`, measurement only).
    #[cfg(feature = "script-event")]
    let parses_before = loader.assets.parses();
    let mut steps = Steps::new();
    let mut cell_rule = None;
    // CELL as a record key (`plugin:XXXXXXXX`, as the timeline writes
    // keys): that cell (the play mode's change of space loads cells so).
    let by_key = fo4_scene::timeline::parse_key(cell);
    let mut scene = match (timeline, by_key) {
        // CELL -: the cell the player's track is in at the second.
        (Some((_, p)), _) if cell == "-" => {
            let (key, rule) = fo4_scene::timeline::player_cell(store, &p.frame, &budget)?;
            cell_rule = rule;
            scoped(&budget, |b| loader.cell(&key, b))?
        }
        (_, Some(key)) => scoped(&budget, |b| loader.cell(&key, b))?,
        _ => scoped(&budget, |b| loader.by_editor_id(cell, b))?,
    };
    steps.mark("cell");
    // --around N: the placed references of the exterior cells within N grid
    // steps join the scene, as in the CPU render. Without it nothing changes.
    let grid = if around > 0 {
        let started = std::time::Instant::now();
        // The cells about it and, with --draw-world-persistent, the
        // worldspace's persistent references standing in the loaded squares
        // (`world_persistent_refs_drawn_in_square_v1`): the play mode's
        // walking world makes the same choice (`absorb_about`).
        let about = fo4_scene::grid::absorb_about(
            &mut loader,
            &mut scene,
            around,
            drawing.world_persistent,
            &budget,
        )?;
        steps.mark("neighbours");
        let (a, loads) = (about.around, about.loads);
        if let Some(j) = about.persistent {
            println!(
                "persistent: {} of the worldspace's persistent references in the loaded squares joined the scene, {} initially disabled, {} already there, {} left out (no instance) in {:.2} s with the cells around (world_persistent_refs_drawn_in_square_v1)",
                j.added,
                j.disabled,
                j.already,
                j.failed,
                started.elapsed().as_secs_f64()
            );
        }
        let cells: Vec<String> = loads
            .iter()
            .map(|l| format!("{:?} {} {}", l.offset, l.outcome, l.instances))
            .collect();
        println!(
            "around {}: {} (searched {}, {} cells scanned, {:.2} s): {}",
            a.radius,
            if a.searched { "exterior" } else { "no grid" },
            a.searched,
            a.cells_scanned,
            started.elapsed().as_secs_f64(),
            cells.join(", ")
        );
        // Which square is which: each offset's grid and cell (measurement
        // only; the floating tuft's squares are read, not inferred).
        println!("around squares: {}", squares_line(&a));
        steps.mark("references");
        Some(a)
    } else {
        None
    };
    // --timeline: the run's changes at the second, before anything is
    // built. Without it nothing changes.
    let applied = match timeline {
        Some((_, p)) => {
            let mut a =
                fo4_scene::timeline::apply(&mut scene, &mut loader, &p.frame, level, &budget)?;
            a.rules.extend(cell_rule);
            println!(
                "timeline: second {} in cell {}; {} hidden, {} shown, {} enable children changed, {} moved, {} moved out",
                p.frame.second,
                fo4_scene::timeline::key_text(&scene.cell.key),
                a.hidden.len(),
                a.shown.len(),
                a.chain_changed,
                a.moved.len(),
                a.moved_out.len()
            );
            Some(a)
        }
        None => None,
    };
    // --script-event: the references the run disables leave the scene
    // before anything is built. Without it nothing changes.
    #[cfg(feature = "script-event")]
    let mut script_changes = None;
    #[cfg(feature = "script-event")]
    if let Some(ev) = script_event {
        script_changes = Some(crate::vm_event::apply(
            ev,
            store,
            vfs,
            limits.max_memory,
            &mut scene,
            &mut loader,
            &budget,
            level,
        )?);
    }
    let mut animation = None;
    if clip.is_some() && !actors {
        return Err("ActorClipWithoutActors: --actor-clip poses the drawn actors".into());
    }
    // --timeline: the frame's actors (markers, and with --timeline-cast the
    // characters, drawn with the build).
    let timeline_cast = match (timeline, &applied) {
        (Some((args, p)), Some(_)) => Some(crate::timeline::cast(
            p,
            args,
            &scene,
            &mut loader,
            level,
            &budget,
        )?),
        _ => None,
    };
    let mut timeline_cast = timeline_cast;
    // With a start clip flag, the actors their graph's clip poses
    // (`fo4_scene::timeline::cast::start_poses`); without one the build is
    // the rest-pose one.
    let poses = match (
        timeline,
        timeline_cast.as_mut().and_then(|c| c.cast.as_mut()),
    ) {
        (Some((args, p)), Some(c)) if args.pose.any() => {
            Some(fo4_scene::timeline::cast::start_poses(
                c,
                &loader,
                vfs,
                &args.pose,
                p.frame.second,
                level,
                limits,
                &budget,
            )?)
        }
        _ => None,
    };
    steps.mark("records");
    // --play-live-world: the references the run may enable drawn too (the
    // window hides them until it does), taken out again after the build.
    #[cfg(feature = "script-event")]
    let dormant_drawn = if play_live && walk {
        Some(crate::play::draw_dormant(&mut scene, &mut loader, &budget)?)
    } else {
        None
    };
    // --draw-platforms: the named platforms drawn by their models as stored
    // (`fo4_scene::platform`), their skinned shapes as actors on their
    // models' own nodes. Without it nothing changes.
    steps.mark("dormant");
    let mut placed = fo4_scene::platform::PlacedCells::default();
    let placed = match kept.as_deref_mut() {
        Some(slot) => &mut slot.placed,
        None => &mut placed,
    };
    #[allow(unused_mut)]
    let mut platform_actors = if drawing.platforms && !platforms.is_empty() {
        let (added, actors) =
            fo4_scene::platform::add_with(&mut scene, &mut loader, platforms, placed, &budget)?;
        let keys = |v: &[fo4_plugin::FormKey]| {
            v.iter()
                .map(fo4_scene::timeline::key_text)
                .collect::<Vec<_>>()
                .join(" ")
        };
        println!(
            "platforms: drawn as stored {} [{}], of them loaded for the drawing {} [{}], with skinned shapes on their own nodes {} [{}]",
            added.drawn.len(),
            keys(&added.drawn),
            added.loaded.len(),
            keys(&added.loaded),
            added.skinned.len(),
            keys(&added.skinned)
        );
        for (k, why) in &added.not {
            println!(
                "platforms: {} not drawn: {why}",
                fo4_scene::timeline::key_text(k)
            );
        }
        actors
    } else {
        Vec::new()
    };
    // --draw-held-doors: the loaded doors drawn by their models as stored
    // (`fo4_scene::platform`'s state, as a named platform), shown by the
    // window only while the walker's held doors' reading says so.
    steps.mark("platforms");
    let door_keys: Vec<fo4_plugin::FormKey> = if drawing.held_doors {
        scene
            .instances
            .iter()
            .filter(|i| {
                i.base
                    .as_ref()
                    .is_some_and(|b| b.record.signature == *b"DOOR")
            })
            .map(|i| i.reference.key.clone())
            .collect()
    } else {
        Vec::new()
    };
    if !door_keys.is_empty() {
        let (added, skinned) =
            fo4_scene::platform::add_with(&mut scene, &mut loader, &door_keys, placed, &budget)?;
        println!(
            "doors: {} of {} loaded doors drawn as stored for the held doors' reading (play_door_drawn_as_held_v1), {} not ({} with skinned shapes {})",
            added.drawn.len(),
            door_keys.len(),
            added.not.len(),
            skinned.len(),
            if drawing.held_door_skins {
                "drawn on their own nodes, posed by their sequence named Open (play_door_skin_posed_v1)"
            } else {
                "left out"
            }
        );
        // --play-door-skin-posed (`play_door_skin_posed_v1`): the doors'
        // skinned shapes drawn here, on their models' own nodes, and posed
        // by the held doors' reading ([`door_skin_draws`]); the cast leaves
        // them out (`crate::timeline`).
        if drawing.held_door_skins {
            platform_actors.extend(skinned);
        }
    }
    // --timeline-ride-model: the ride's model as one more actor of the
    // cast, posed with --timeline-ride.
    let mut poses = poses;
    if let (Some((args, p)), Some(c)) = (
        timeline,
        timeline_cast.as_mut().and_then(|c| c.cast.as_mut()),
    ) {
        if let Some(o) = &args.ride {
            if let Some((k, pose)) = fo4_scene::timeline::ride::add(
                c,
                &mut loader,
                &scene,
                &p.frame,
                o,
                p.frame.second,
                limits,
                &budget,
            )? {
                poses.get_or_insert_with(Default::default).insert(k, pose);
            }
        }
        // --skinned-models-own-nodes: every placement refused for its
        // skinned shapes as one more actor, after the ride.
        if args.skinned_models {
            fo4_scene::timeline::ride::add_skinned_with(
                c,
                &loader,
                &scene,
                level,
                args.ragdoll_left_out,
                &budget,
            )?;
        }
    }
    steps.mark("doors");
    let cast_actors = timeline_cast.as_ref().and_then(|c| c.cast.as_ref());
    let mut build = if let Some(c) = cast_actors {
        let build = match poses {
            Some(poses) => {
                fo4_render::draw::build_with_posed_actors(
                    &scene, &c.actors, poses, &loader, limits, options, &budget,
                )?
                .0
            }
            None => fo4_render::draw::build_with_actors(
                &scene, &c.actors, &loader, limits, options, &budget,
            )?,
        };
        println!("timeline cast: {}", actor_summary(&c.actors, &build));
        if let Some(f) = timeline.and_then(|(a, _)| a.memory_report.as_ref()) {
            std::fs::write(f, fo4_render::memory::report(&build))?;
        }
        for line in actor_lines(&c.actors, &build) {
            println!("  {line}");
        }
        build
    } else if actors {
        // Placed actors, drawn after the placed references (`--no-actors`
        // leaves them out and the draw list is the one before).
        let started = std::time::Instant::now();
        #[allow(unused_mut)]
        let mut actors = scoped(&budget, |b| {
            fo4_scene::actor::resolve(&scene, &mut loader, b)
        })?;
        #[cfg(feature = "script-event")]
        if let Some(c) = &script_changes {
            crate::vm_event::propagate_actors(&mut actors, c, level);
        }
        actors.actors.extend(platform_actors);
        let resolved = started.elapsed().as_secs_f64();
        let build = match clip {
            // Without --actor-clip the draw list is the rest-pose one.
            None => fo4_render::draw::build_with_actors(
                &scene, &actors, &loader, limits, options, &budget,
            )?,
            Some(o) => {
                let started = std::time::Instant::now();
                let (poses, mut a) =
                    crate::clip::prepare(o, &actors, &loader, vfs, level, limits, &budget)?;
                let (build, recorded) = fo4_render::draw::build_with_posed_actors(
                    &scene, &actors, poses, &loader, limits, options, &budget,
                )?;
                a.meshes = recorded;
                println!(
                    "actor clip read, posed and skinned in {:.2} s",
                    started.elapsed().as_secs_f64()
                );
                animation = Some(a);
                build
            }
        };
        println!("{}", actor_summary(&actors, &build));
        for line in actor_lines(&actors, &build) {
            println!("  {line}");
        }
        println!("actors resolved and their models read in {resolved:.2} s");
        build
    } else if !platform_actors.is_empty() {
        let actors = fo4_scene::actor::Actors {
            actors: platform_actors,
            disabled: 0,
            distant: 0,
        };
        fo4_render::draw::build_with_actors(&scene, &actors, &loader, limits, options, &budget)?
    } else {
        fo4_render::draw::build(&scene, &loader, limits, options, &budget)?
    };
    // The placements the build left out, for the prompt's cue
    // (`not_drawn`); with FO4_VIEW_OMITTED=FILE (measurement only) each
    // with its causes, appended per load.
    note_not_drawn(&build);
    omitted_lines(&scene, &build);
    blended_lines(&scene, &build);
    // --draw-static-parts: the statics drawn by their unmoved parts and
    // what the build left out of them.
    if drawing.static_parts {
        static_parts_line(&build);
    }
    // --draw-platforms: what the build left out of the named platforms.
    if drawing.platforms && !platforms.is_empty() {
        let named: Vec<_> = platforms.iter().map(fo4_scene::timeline::norm).collect();
        let platform_tags: std::collections::BTreeSet<u32> = build
            .instances
            .iter()
            .filter(|i| named.contains(&fo4_scene::timeline::norm(&i.reference)))
            .map(|i| i.index)
            .collect();
        let mut codes: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        let mut platform_left = 0;
        for (_, c) in build
            .left_out
            .iter()
            .filter(|(t, _)| platform_tags.contains(t))
        {
            *codes.entry(c.as_str()).or_default() += 1;
            platform_left += 1;
        }
        let omitted: Vec<String> = build
            .omitted
            .iter()
            .filter(|o| named.contains(&fo4_scene::timeline::norm(&o.reference)))
            .map(|o| {
                format!(
                    "{} {}",
                    fo4_scene::timeline::key_text(&o.reference),
                    o.causes.first().map_or("", |e| e.code.as_str())
                )
            })
            .collect();
        println!(
            "platforms: shapes left out by the build {} ({}); platforms the build refused: {}",
            platform_left,
            codes
                .iter()
                .map(|(c, n)| format!("{n} {c}"))
                .collect::<Vec<_>>()
                .join(", "),
            if omitted.is_empty() {
                "none".into()
            } else {
                omitted.join(", ")
            }
        );
        // Each platform draw: what it is and where it stands as built.
        let tags: std::collections::BTreeMap<u32, String> = build
            .instances
            .iter()
            .filter(|i| named.contains(&fo4_scene::timeline::norm(&i.reference)))
            .map(|i| (i.index, fo4_scene::timeline::key_text(&i.reference)))
            .collect();
        let skinned: std::collections::BTreeSet<usize> = build
            .chains
            .iter()
            .filter(|c| !c.bones.is_empty())
            .map(|c| c.draw)
            .collect();
        let effects: std::collections::BTreeSet<usize> =
            build.effect_draws.iter().copied().collect();
        for (k, d) in build.list.draws.iter().enumerate() {
            let Some(r) = tags.get(&d.instance) else {
                continue;
            };
            let Some(m) = build.list.meshes.get(d.mesh) else {
                continue;
            };
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for v in &m.vertices {
                let p = d.world.apply(v.position);
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            println!(
                "platforms: draw {k} of {r}: {} triangles, {}{}alpha {:?}, from ({:.0}, {:.0}, {:.0}) to ({:.0}, {:.0}, {:.0})",
                m.triangles.len(),
                if skinned.contains(&k) { "skinned on its own nodes, " } else { "rigid, " },
                if effects.contains(&k) { "effect surface, " } else { "" },
                d.alpha,
                lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
            );
        }
    }
    if drawing.furniture_fields {
        let n = scene
            .instances
            .iter()
            .filter(|i| {
                i.state
                    .hypotheses()
                    .contains(&fo4_scene::hypotheses::FURNITURE_FIELDS_RENDER)
            })
            .count();
        println!(
            "furniture: {n} placements ready with their unread fields set aside ({})",
            fo4_scene::hypotheses::FURNITURE_FIELDS_RENDER
        );
    }
    if drawing.furniture_template {
        let n = scene
            .instances
            .iter()
            .filter(|i| {
                i.state
                    .hypotheses()
                    .contains(&fo4_scene::hypotheses::FURNITURE_TEMPLATE_RENDER)
            })
            .count();
        println!(
            "furniture: {n} placements ready with their object template and activate text set aside ({})",
            fo4_scene::hypotheses::FURNITURE_TEMPLATE_RENDER
        );
    }
    steps.mark("draw list");
    let mut doors = if door_keys.is_empty() {
        Vec::new()
    } else {
        let d = held_door_draws(&build, &scene, &loader, &door_keys, &budget)?;
        println!(
            "doors: {} draws of the held doors' models, {} with an open pose",
            d.len(),
            d.iter().filter(|x| x.2.is_some()).count()
        );
        // FO4_VIEW_DOOR_DRAWS=1 (measurement only, since the fifty-second
        // round): each loaded door's draws and open poses.
        if std::env::var("FO4_VIEW_DOOR_DRAWS").is_ok_and(|v| v == "1") {
            for k in &door_keys {
                let n = fo4_scene::timeline::norm(k);
                let mine: Vec<_> = d.iter().filter(|x| x.1 == n).collect();
                println!(
                    "doors: door {} draws {} open poses {}",
                    fo4_scene::timeline::key_text(k),
                    mine.len(),
                    mine.iter().filter(|x| x.2.is_some()).count()
                );
            }
        }
        d
    };
    let door_skins = if drawing.held_door_skins && !door_keys.is_empty() {
        door_skin_draws(&build, &loader, &door_keys, limits, &budget)?
    } else {
        Vec::new()
    };
    // A door's skinned draw posed open keeps its world transform: its mesh
    // is skinned again instead (`crate::scene::DoorSkinInstance`).
    for (draw, _, open) in &mut doors {
        if door_skins.iter().any(|d| d.draw == *draw) {
            *open = build.list.draws.get(*draw).map(|d| d.world);
        }
    }
    let skins = if drawing.platform_skins && drawing.platforms && !platforms.is_empty() {
        skin_draws(&build, &loader, &door_skins, limits, &budget)?
    } else {
        Vec::new()
    };
    let leaves = if drawing.static_leaves {
        leaf_draws(&build, &scene, &loader, &budget)?
    } else {
        Vec::new()
    };
    #[cfg(feature = "script-event")]
    if let Some(d) = dormant_drawn {
        crate::play::undraw_dormant(&mut scene, d);
    }
    steps.mark("doors and leaves");
    // The terrain of the cell and, for walking, of its neighbours. Without
    // --terrain and --walk nothing is loaded and the draw list is unchanged.
    let terrain_from = build.list.draws.len();
    // `--draw-water`: each drawn water square's grid and height (the
    // frame's tint below the surface, `fo4_render::terrain::water_above_eye`).
    let mut water_squares: Vec<([i32; 2], f64)> = Vec::new();
    let ground = match (&grid, walk || terrain) {
        (Some(a), true) => Some(fo4_walk::terrain::load_with(store, a, level, &budget)?),
        (None, true) => Some(fo4_walk::terrain::load_around(
            store,
            &scene.cell.key,
            level,
            walk,
            &budget,
        )?),
        (_, false) => None,
    };
    let terrain_outcome = ground
        .as_ref()
        .and_then(|g| g.own())
        .map(|p| p.outcome.clone());
    if let (true, Some(g)) = (terrain && grid.is_some(), &ground) {
        // Every built piece, the cell first, tagged after the last placed
        // instance in piece order, as the CPU render does.
        let first = u32::try_from(build.instances.len())?;
        let mut last = first;
        let mut cache = fo4_render::terrain::TextureCache::new(options);
        let mut textured = Vec::new();
        for (k, t) in g.terrains.iter().enumerate() {
            last = first
                .checked_add(u32::try_from(k)?)
                .ok_or("TerrainTagOverflow")?;
            let r = scoped(&budget, |b| {
                fo4_render::terrain::append_textured_terrain(
                    &mut build.list,
                    t,
                    store,
                    &mut loader,
                    &mut cache,
                    last,
                    level,
                    limits,
                    b,
                )
            })?;
            textured.push(texture_line(&r));
        }
        let pieces: Vec<String> = g
            .pieces
            .iter()
            .map(|p| format!("{} {}", p.name, p.outcome))
            .collect();
        println!(
            "terrain drawn: {} pieces, tags {first} to {last}; {}",
            g.terrains.len(),
            pieces.join(", ")
        );
        if drawing.water {
            // `--draw-water` (`cell_water_height_plane_v1`): a surface over
            // each loaded square whose cell stores a water height, tagged
            // after the terrain's pieces.
            let mut drawn = Vec::new();
            let mut tag = last;
            for p in &g.pieces {
                let (Some(cell), Some(grid)) = (&p.cell, p.grid) else {
                    continue;
                };
                let Some(w) = scoped(&budget, |b| fo4_scene::water::cell_water(store, cell, b))?
                else {
                    continue;
                };
                tag = tag.checked_add(1).ok_or("TerrainTagOverflow")?;
                scoped(&budget, |b| {
                    fo4_render::terrain::append_water(
                        &mut build.list,
                        grid,
                        w.height,
                        fo4_render::terrain::WATER_RGBA,
                        tag,
                        b,
                    )
                })?;
                water_squares.push((grid, w.height));
                drawn.push(format!(
                    "{grid:?} at {:.1}{}",
                    w.height,
                    if w.water.is_some() {
                        " (type named)"
                    } else {
                        ""
                    }
                ));
            }
            println!(
                "water drawn (cell_water_height_plane_v1): {} squares of {}; {}",
                drawn.len(),
                g.pieces.len(),
                drawn.join(", ")
            );
        }
        println!(
            "terrain textures: {}; landscape textures {:?}; default textures {:?}",
            textured.join("; "),
            cache.outcomes(),
            cache.default_outcomes()
        );
    } else if terrain {
        let own = ground
            .as_ref()
            .filter(|g| g.own_built())
            .and_then(|g| g.terrains.first());
        match own {
            Some(t) => {
                // Tagged after every placed instance, as the CPU render does.
                let tag = u32::try_from(build.instances.len())?;
                let mut cache = fo4_render::terrain::TextureCache::new(options);
                let r = scoped(&budget, |b| {
                    fo4_render::terrain::append_textured_terrain(
                        &mut build.list,
                        t,
                        store,
                        &mut loader,
                        &mut cache,
                        tag,
                        level,
                        limits,
                        b,
                    )
                })?;
                println!("terrain drawn: grid {:?}, tag {tag}", t.grid);
                println!(
                    "terrain textures: {}; landscape textures {:?}; default textures {:?}",
                    texture_line(&r),
                    cache.outcomes(),
                    cache.default_outcomes()
                );
            }
            None => println!(
                "terrain not drawn: {}",
                terrain_outcome.as_deref().unwrap_or("unknown")
            ),
        }
    }
    // Draws before this index (the build's and the terrain's) are lit by
    // the light switches, but for effect shader surfaces; the markers after
    // it are not (as the CPU render).
    let lit_until = build.list.draws.len();
    // `--draw-ride-cuts-terrain`: the terrain's draws, for the play window
    // to cut over a ride (`play_ride_terrain_cut_v1`).
    let terrain_draws: Vec<usize> = if drawing.ride_cuts_terrain {
        (terrain_from..lit_until).collect()
    } else {
        Vec::new()
    };
    steps.mark("terrain");
    // --timeline: the actors' markers after every other draw, the camera
    // and the overlay.
    let mut drawn = match (timeline, &applied, timeline_cast) {
        (Some((args, p)), Some(a), Some(c)) => Some(crate::timeline::finish(
            p, args, c, level, a, &mut build, &budget,
        )?),
        _ => None,
    };
    // The light switches: the frame's light (`fo4_scene::light`).
    let light = match fo4_scene::light::frame(store, &scene, light.0, light.1, &budget)? {
        Some(mut l) => {
            let effects: std::collections::BTreeSet<usize> =
                build.effect_draws.iter().copied().collect();
            let lit: Vec<bool> = (0..build.list.draws.len())
                .map(|i| i < lit_until && !effects.contains(&i))
                .collect();
            // `--exposure-eye`: the mean light on what the timeline's
            // camera sees, measured with the reference frame's camera as the
            // CPU render measures it (with --eye: `main`).
            if let (true, Some(d)) = (l.exposure.eye, &drawn) {
                let size = fo4_scene::camera::REFERENCE_SIZE;
                let cam = fo4_scene::camera::look_at(
                    d.eye,
                    d.look,
                    fo4_scene::camera::reference_frustum(size),
                    size,
                )?;
                l.exposure.visible = drawing.exposure_visible;
                let points = if l.exposure.visible {
                    fo4_render::seen_visible(
                        &fo4_render::lit_faces(&build.list, &lit),
                        &cam,
                        fo4_render::VISIBLE_GRID,
                    )
                } else {
                    fo4_render::seen_lit_points(&build.list, &lit, &cam)
                };
                l.expose_seen(&points);
            }
            for line in &l.report {
                println!("light: {line}");
            }
            if let Some(d) = &mut drawn {
                d.overlay.push_str(&fo4_scene::light::overlay(&l));
            }
            Some((l, lit))
        }
        None => None,
    };
    steps.mark("light");
    #[cfg(feature = "script-event")]
    let mut pick = None;
    #[cfg(feature = "script-event")]
    let mut live = None;
    #[cfg(feature = "script-event")]
    let walk_started = std::time::Instant::now();
    let walk = if walk {
        // The same collision and world the `walk` report uses.
        let options = fo4_scene::collision::Options {
            level,
            body_placement: None,
        };
        let c = fo4_scene::collision::cell(&scene, &loader, limits, options, &budget)?;
        let placement = c
            .body_placement
            .ok_or("BodyPlacementRuleNotAccepted: no body placement level at this rule level")?;
        let mut world = fo4_walk::World::build(&c, placement, &budget)?;
        #[cfg(feature = "script-event")]
        {
            let refs = fo4_play::pick::references(&world, &c);
            let (boxes, _) = fo4_play::pick::object_bounds(&scene, &refs);
            if play_live {
                let mut counts = std::collections::BTreeMap::new();
                let (dormant, info) = fo4_play::world::dormant(
                    &mut loader,
                    &mut scene,
                    limits,
                    &refs,
                    placement,
                    // The window's own walking world: the play run's
                    // walker builds its own, where --play-light-movables
                    // applies.
                    false,
                    &mut counts,
                    &budget,
                )?;
                for (k, v) in &counts {
                    println!("play: {k}\t{v}");
                }
                live = Some(crate::play::LiveLoad {
                    dormant,
                    info,
                    space: fo4_scene::timeline::norm(&fo4_scene::timeline::scene_space(
                        store, &scene,
                    )),
                    tags: build
                        .instances
                        .iter()
                        .map(|i| (i.index, fo4_scene::timeline::norm(&i.reference)))
                        .collect(),
                    world: None,
                });
            }
            pick = Some((refs, boxes));
        }
        if let Some(mut g) = ground {
            g.add_to(&mut world, &budget)?;
            let pieces: Vec<String> = g
                .pieces
                .iter()
                .map(|p| format!("{} {}", p.name, p.outcome))
                .collect();
            println!("walk terrain: {}", pieces.join(", "));
        }
        fo4_walk::accept(&world.rules, level, fo4_scene::hypotheses::status)?;
        println!(
            "walk world: {} triangles, {} hulls, {} spheres, {} capsules from {} instances ({} not placed)",
            world.stats.triangles,
            world.stats.hulls,
            world.stats.spheres,
            world.stats.capsules,
            world.stats.instances,
            c.unplaced.len(),
        );
        // The play window's cell loads: where the load's time goes
        // (measurement only).
        #[cfg(feature = "script-event")]
        if play_live {
            println!(
                "play: load phases: {:.2} s to the walking world, {:.2} s for it",
                walk_started.duration_since(load_started).as_secs_f64(),
                walk_started.elapsed().as_secs_f64()
            );
            steps.mark("walking world");
            println!("play: load steps: {}", steps.line());
            println!("play: load steps' archive files: {}", steps.files_line());
            println!(
                "play: load parses: {}",
                parses_line(parses_before, loader.assets.parses())
            );
        }
        Some(world)
    } else {
        None
    };
    if around > 0 {
        let mib = |n: u64| n as f64 / f64::from(1u32 << 20);
        println!(
            "scene memory: {:.1} MiB of {:.0} MiB credits kept (--scene-memory), peak {:.1} MiB; each read within {:.0} MiB (manifest max_memory)",
            mib(budget.used()),
            mib(budget.max()),
            mib(budget.measurements().map_or(0, |m| m.peak)),
            mib(budget.scope_max()),
        );
    }
    // The terrain's sources come after the cell's: no reference.
    #[cfg(feature = "script-event")]
    if let (Some((refs, _)), Some(w)) = (pick.as_mut(), walk.as_ref()) {
        refs.resize(w.sources.len(), None);
    }
    if let Some(slot) = kept {
        let f = loader.assets.kept_files();
        println!(
            "files kept for the next load: {} files, {:.1} MiB (at most {} MiB); reads from them {} of {}; kept by new assets' visits {}",
            f.files,
            f.bytes as f64 / f64::from(1u32 << 20),
            kept_files_max() >> 20,
            f.hits,
            f.hits + f.reads,
            f.from_visits
        );
        let k = loader.assets.kept_models();
        println!(
            "models kept for the next load: {} models, {:.1} MiB (at most {} MiB); reads answered by a kept parse {}, models parsed {}",
            k.models,
            k.bytes as f64 / f64::from(1u32 << 20),
            kept_models_max() >> 20,
            k.hits,
            k.parsed
        );
        println!(
            "asset graph kept for the next load: {:.1} MiB of credits (taken under {} MiB)",
            loader.assets.memory_used() as f64 / f64::from(1u32 << 20),
            KEPT_ASSETS_MAX >> 20
        );
        slot.assets = Some(std::mem::replace(
            &mut loader.assets,
            fo4_scene::Assets::with_policy(vfs, &budget, level),
        ));
    }
    Ok(Loaded {
        build,
        data_root: manifest.root.clone(),
        walk,
        animation,
        timeline: drawn,
        light,
        #[cfg(feature = "script-event")]
        pick,
        #[cfg(feature = "script-event")]
        live,
        doors,
        door_skins,
        leaves,
        skins,
        terrain: terrain_draws,
        water: water_squares,
    })
}

/// One line of what a terrain piece's texture passes drew.
/// `--draw-static-parts`: one log line for the statics a build draws by
/// their unmoved parts (`static_unmoved_parts_drawn_v1`): how many, their
/// draws, and the parts left out by code.
/// The references a load's draw list left out, as `norm` keys, over every
/// load of the window (viewer policy: the E prompt says when what it names
/// is not drawn, `crate::play::prompt_cued`).
static NOT_DRAWN: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

fn note_not_drawn(build: &fo4_render::draw::Build) {
    if let Ok(mut set) = NOT_DRAWN.lock() {
        for o in &build.omitted {
            set.insert(fo4_scene::timeline::key_text(&fo4_scene::timeline::norm(
                &o.reference,
            )));
        }
        // A reference some load drew is drawn (an instance the same load
        // also omitted under another index is not).
        for i in &build.instances {
            let k = fo4_scene::timeline::key_text(&fo4_scene::timeline::norm(&i.reference));
            if !build.omitted.iter().any(|o| o.instance == i.index) {
                set.remove(&k);
            }
        }
    }
}

/// A play cast's build drew these references (the cast's actors and the
/// placements its skinned reading draws as actors, the crib's occupant
/// among them): the prompt no longer says they are not drawn (viewer
/// policy; [`not_drawn`]).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub(crate) fn note_drawn(build: &fo4_render::draw::Build) {
    if let Ok(mut set) = NOT_DRAWN.lock() {
        for i in &build.instances {
            if !build.omitted.iter().any(|o| o.instance == i.index) {
                set.remove(&fo4_scene::timeline::key_text(&fo4_scene::timeline::norm(
                    &i.reference,
                )));
            }
        }
    }
}

/// Whether the window's loads left this reference out of their draw lists.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub(crate) fn not_drawn(reference: &fo4_plugin::FormKey) -> bool {
    NOT_DRAWN.lock().is_ok_and(|set| {
        set.contains(&fo4_scene::timeline::key_text(&fo4_scene::timeline::norm(
            reference,
        )))
    })
}

/// `FO4_VIEW_OMITTED=FILE` (measurement only, off by default): appends
/// one line per placement the build left out: the cell, the reference, its
/// base and the base's record type, its stored place (`-` for a cast's
/// actor, which the cell's placements do not hold), and each cause's code,
/// expected and found, tab separated.
/// The smallest extent (game units) of a draw's world box that
/// [`blended_lines`] writes.
const BLENDED_MIN: f64 = 150.0;

/// With FO4_VIEW_BLENDED=FILE (measurement only): every draw of a load that
/// blends (alpha blending on) or is an effect surface and whose world box is
/// at least [`BLENDED_MIN`] across, appended per load: the load's cell, the
/// placed reference and its base, effect or not, the alpha fields, the
/// falloff, vertex colours (their least alpha), sidedness, the texture's
/// path and the world box.
pub(crate) fn blended_lines(scene: &fo4_scene::Scene, build: &fo4_render::draw::Build) {
    let Some(path) = std::env::var_os("FO4_VIEW_BLENDED") else {
        return;
    };
    let text = blended_text(scene, build);
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path);
    if let Err(e) = file.and_then(|mut f| f.write_all(text.as_bytes())) {
        eprintln!("play: FO4_VIEW_BLENDED: {e}");
    }
}

/// How near (game units) a triangle's corner is to FO4_VIEW_BLENDED_AT for
/// [`blended_lines`] to write it.
const BLENDED_NEAR: f64 = 1500.0;

/// FO4_VIEW_BLENDED_ALL=1 (measurement only): [`blended_lines`] writes
/// the opaque draws too.
fn blended_all() -> bool {
    std::env::var_os("FO4_VIEW_BLENDED_ALL").is_some()
}

/// FO4_VIEW_BLENDED_MIN=UNITS (measurement only): the smallest extent
/// [`blended_lines`] writes in place of [`BLENDED_MIN`].
fn blended_min() -> f64 {
    std::env::var("FO4_VIEW_BLENDED_MIN")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(BLENDED_MIN)
}

/// FO4_VIEW_BLENDED_AT=X,Y,Z (measurement only).
fn blended_at() -> Option<[f64; 3]> {
    let v = std::env::var("FO4_VIEW_BLENDED_AT").ok()?;
    let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    (p.len() == 3).then(|| [p[0], p[1], p[2]])
}

/// The lines [`blended_lines`] writes.
fn blended_text(scene: &fo4_scene::Scene, build: &fo4_render::draw::Build) -> String {
    let cell = fo4_scene::timeline::key_text(&scene.cell.key);
    let effects: std::collections::BTreeSet<usize> = build.effect_draws.iter().copied().collect();
    let mut text = String::new();
    for (i, d) in build.list.draws.iter().enumerate() {
        let effect = effects.contains(&i);
        if d.alpha.enabled == 0 && !effect && !blended_all() {
            continue;
        }
        let Some(mesh) = build.list.meshes.get(d.mesh) else {
            continue;
        };
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            let p = d.world.apply(v.position);
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let span = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
        if span.is_nan() || span < blended_min() {
            continue;
        }
        let who = build.instances.get(d.instance as usize).map_or_else(
            || "-\t-".to_string(),
            |id| {
                format!(
                    "{}\t{}",
                    fo4_scene::timeline::key_text(&id.reference),
                    id.base
                        .as_ref()
                        .map_or("-".into(), fo4_scene::timeline::key_text)
                )
            },
        );
        let least = mesh
            .vertex_colors
            .as_ref()
            .map(|c| c.iter().map(|v| v[3]).fold(f32::INFINITY, f32::min));
        let texture = build
            .texture_choices
            .get(d.texture)
            .map_or("-", |t| t.path.as_str());
        // FO4_VIEW_BLENDED_AT=X,Y,Z: the draw's triangles with a corner
        // within BLENDED_NEAR of that point, in world units, for a draw whose
        // box holds it.
        if let Some(at) = blended_at() {
            if (0..3).all(|k| lo[k] - BLENDED_NEAR <= at[k] && at[k] <= hi[k] + BLENDED_NEAR) {
                let near = |p: [f64; 3]| {
                    (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>().sqrt() <= BLENDED_NEAR
                };
                for t in &mesh.triangles {
                    let c = t.map(|v| {
                        mesh.vertices
                            .get(v as usize)
                            .map_or([f64::NAN; 3], |v| d.world.apply(v.position))
                    });
                    if c.iter().any(|p| near(*p)) {
                        text.push_str(&format!(
                            "tri\tdraw {i}\t{:.1},{:.1},{:.1}\t{:.1},{:.1},{:.1}\t{:.1},{:.1},{:.1}\n",
                            c[0][0], c[0][1], c[0][2], c[1][0], c[1][1], c[1][2], c[2][0], c[2][1], c[2][2]
                        ));
                    }
                }
            }
        }
        text.push_str(&format!(
            "{cell}\t{who}\tdraw {i}\t{}\talpha {} {} {} test {} opacity {}\tfalloff {:?}\tvertex alpha {:?}\t{:?}\t{texture}\tbox {:.0},{:.0},{:.0} {:.0},{:.0},{:.0}\n",
            if effect { "effect" } else { "lit" },
            d.alpha.enabled,
            d.alpha.source,
            d.alpha.destination,
            d.alpha.test_enabled,
            d.alpha.opacity,
            d.falloff.map(|f| (f.start_angle, f.stop_angle, f.start_opacity, f.stop_opacity)),
            least,
            d.sidedness,
            lo[0],
            lo[1],
            lo[2],
            hi[0],
            hi[1],
            hi[2]
        ));
    }
    text
}

pub(crate) fn omitted_lines(scene: &fo4_scene::Scene, build: &fo4_render::draw::Build) {
    let Some(path) = std::env::var_os("FO4_VIEW_OMITTED") else {
        return;
    };
    let cell = &scene.cell.key;
    let mut text = String::new();
    for o in &build.omitted {
        let placed = scene.instances.iter().find(|i| {
            fo4_scene::timeline::norm(&i.reference.key) == fo4_scene::timeline::norm(&o.reference)
        });
        let base = placed
            .and_then(|i| i.base.as_ref())
            .map_or("-".to_string(), |b| {
                format!(
                    "{} {}",
                    fo4_scene::timeline::key_text(&b.key),
                    String::from_utf8_lossy(&b.record.signature)
                )
            });
        let at = placed
            .and_then(|i| i.reference.data.transform)
            .map_or("-".to_string(), |t| {
                format!("{:.1},{:.1},{:.1}", t[0], t[1], t[2])
            });
        let causes: Vec<String> = o
            .causes
            .iter()
            .map(|e| format!("{}: {} / {}", e.code, e.expected, e.found))
            .collect();
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            fo4_scene::timeline::key_text(cell),
            fo4_scene::timeline::key_text(&o.reference),
            base,
            at,
            causes.join(" | ")
        ));
    }
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path);
    if let Err(e) = file.and_then(|mut f| f.write_all(text.as_bytes())) {
        eprintln!("play: FO4_VIEW_OMITTED: {e}");
    }
}

fn static_parts_line(build: &fo4_render::draw::Build) {
    println!("{}", static_parts_text(build));
}

/// The text of [`static_parts_line`].
pub fn static_parts_text(build: &fo4_render::draw::Build) -> String {
    let tags: std::collections::BTreeSet<u32> = build
        .instances
        .iter()
        .filter(|i| i.hypotheses.contains(&fo4_scene::hypotheses::STATIC_PARTS))
        .map(|i| i.index)
        .collect();
    let draws = build
        .list
        .draws
        .iter()
        .filter(|d| tags.contains(&d.instance))
        .count();
    let mut codes: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (_, c) in build.left_out.iter().filter(|(t, _)| tags.contains(t)) {
        *codes.entry(c.as_str()).or_default() += 1;
    }
    format!(
        "static parts: {} placements drawn by their unmoved parts (static_unmoved_parts_drawn_v1), {draws} draws; parts left out {} ({})",
        tags.len(),
        codes.values().sum::<usize>(),
        codes
            .iter()
            .map(|(c, n)| format!("{n} {c}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn texture_line(r: &fo4_render::terrain::TexturedReport) -> String {
    match &r.refusal {
        Some(refusal) => format!("{:?} untextured ({})", r.grid, refusal.code),
        None => format!(
            "{:?} {} quadrants textured, {} untextured {:?}, {} layers, {} passes, weight {:?}, texture refusals {:?}, default {}, vertex colours {}",
            r.grid,
            r.quadrants_textured,
            r.quadrants_untextured,
            r.quadrant_refusals,
            r.layers,
            r.passes,
            r.weight_share,
            r.texture_refusals,
            r.default_texture.as_deref().unwrap_or("none"),
            r.vertex_colors
        ),
    }
}

/// `path` made absolute with its links resolved. On Windows the drive form
/// (`C:\...`) is kept instead of the verbatim one `canonicalize` gives
/// (`\\?\C:\...`), which no path a person writes starts with: an output
/// under `build` given as an absolute path would be refused, and a path
/// inside the game data would not be seen to be inside it.
pub fn canonical(path: &Path) -> std::io::Result<std::path::PathBuf> {
    let c = path.canonicalize()?;
    #[cfg(windows)]
    {
        if let Some(rest) = c.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            if rest.as_bytes().get(1) == Some(&b':') {
                return Ok(std::path::PathBuf::from(rest));
            }
        }
    }
    Ok(c)
}

/// A new file for `arg`: under `./build`, no `..`, no symbolic link on the
/// way, outside the game data, never overwriting.
pub fn output_file(arg: &str, data_root: Option<&Path>) -> AnyResult<std::fs::File> {
    let cwd = canonical(&std::env::current_dir()?)?;
    let path = Path::new(arg);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("RenderOutputParentTraversal".into());
    }
    let out = if path.is_absolute() {
        path.to_owned()
    } else {
        cwd.join(path)
    };
    if !out.starts_with(cwd.join("build")) {
        return Err("RenderOutputOutsideBuild".into());
    }
    for ancestor in out.ancestors() {
        if let Ok(m) = std::fs::symlink_metadata(ancestor) {
            if m.file_type().is_symlink() {
                return Err("RenderOutputSymlink".into());
            }
        }
    }
    if data_root.is_some_and(|root| out.starts_with(root)) {
        return Err("RenderOutputInsideInputRoot".into());
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&out)
        .map_err(|e| format!("{}: {e}", out.display()))?)
}

pub fn write(arg: &str, data_root: Option<&Path>, bytes: &[u8]) -> AnyResult<()> {
    let mut f = output_file(arg, data_root)?;
    f.write_all(bytes)?;
    Ok(())
}

/// PNG of RGBA8 pixels (alpha dropped), through the reference encoder.
pub fn png_rgba8(size: [u32; 2], rgba: &[u8]) -> AnyResult<Vec<u8>> {
    let pixels: Vec<[f32; 4]> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p.map(|v| f32::from(v) / 255.))
        .collect();
    let budget = Budget::new(64 << 20);
    Ok(fo4_render::png::encode(size, &pixels, &budget)?)
}

pub fn read_png(path: &str) -> AnyResult<fo4_render::png::Png> {
    let bytes = std::fs::read(path)?;
    Ok(fo4_render::png::decode(
        &bytes,
        &fo4_core::Limits::default(),
        &Budget::new(256 << 20),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fiftieth round: the kept files and models together stay within
    /// 416 MiB (the 48th F's record: the window's peak at the fork's
    /// hand-over 4954 to 5010 MB with 832 MiB of them, 4389 MB with 416).
    #[test]
    fn the_kept_files_and_models_stay_within_the_hand_over_budget() {
        // Without the measurement's environment the caps are the constants.
        if std::env::var_os("FO4_VIEW_KEPT_FILES_MIB").is_none()
            && std::env::var_os("FO4_VIEW_MODEL_MEMO_MIB").is_none()
        {
            assert!(kept_files_max() + kept_models_max() <= 416 << 20);
        }
    }

    #[test]
    fn a_load_names_its_parses_and_its_squares() {
        assert_eq!(
            parses_line(
                [(1, 0.5), (2, 0.0), (0, 0.0)],
                [(4, 1.25), (2, 0.0), (7, 0.5)]
            ),
            "models 3 in 0.75 s, materials 0 in 0.00 s, textures 7 in 0.50 s"
        );
        let key = |id: u32| fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        let a = fo4_scene::grid::Around {
            cell: key(0x10),
            grid: Some([-20, 22]),
            world: Some(key(1)),
            radius: 1,
            searched: true,
            neighbours: vec![
                fo4_scene::grid::Neighbour {
                    offset: [1, 0],
                    grid: Some([-19, 22]),
                    cell: Some(key(0x11)),
                    outcome: "cell",
                },
                fo4_scene::grid::Neighbour {
                    offset: [-1, 0],
                    grid: Some([-21, 22]),
                    cell: None,
                    outcome: "no_cell",
                },
            ],
            cells_scanned: 3,
            same_grid_cells: 0,
        };
        let l = squares_line(&a);
        assert!(l.starts_with("[0, 0] grid [-20, 22] cell "), "{l}");
        assert!(l.contains("; [1, 0] grid [-19, 22] cell "), "{l}");
        assert!(l.ends_with("; [-1, 0] grid [-21, 22] cell -"), "{l}");
    }

    /// code-6a L1: the assets kept from the load before are charged to the
    /// new load's budget (`--scene-memory`), and a load whose budget has no
    /// room for them starts from empty ones.
    #[test]
    fn kept_assets_count_against_the_next_loads_budget() {
        let temp = fo4_core::TestDir::new("view-kept-budget");
        let root = temp.join("Data");
        std::fs::create_dir_all(&root).unwrap();
        let mut tes4 = b"TES4".to_vec();
        let hedr = [
            b"HEDR".as_slice(),
            &12u16.to_le_bytes(),
            &0.95f32.to_le_bytes(),
            &[0; 8],
        ]
        .concat();
        for n in [hedr.len() as u32, 1, 0, 0] {
            tes4.extend(n.to_le_bytes());
        }
        tes4.extend(131u16.to_le_bytes());
        tes4.extend(0u16.to_le_bytes());
        tes4.extend(hedr);
        std::fs::write(root.join("base.esm"), tes4).unwrap();
        let manifest = Manifest {
            game: fo4_core::Game::Fallout4,
            archive_invalidation: None,
            root,
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "base.esm".into(),
                path: "base.esm".into(),
            }],
            mounts: vec![],
            required_masters: vec![],
            excluded: vec![],
            build: Some("synthetic".into()),
            limits: fo4_core::Limits::default(),
        };
        let open = Budget::new(64 << 20);
        let store = fo4_plugin::typed::Store::open(&manifest, &open).unwrap();
        let vfs = fo4_vfs::Vfs::mount(&manifest, &open).unwrap();
        let level = RuleLevel::Hypotheses;
        let first = Budget::new(64 << 20);
        let mut loader = Loader::new(&store, &vfs, "english", level, &first);
        // A model no archive holds: a node of the graph, with its blocker.
        let _ = loader
            .assets
            .load(fo4_scene::AssetKind::Model, b"meshes\\absent.nif", &first);
        let held = loader.assets.memory_used();
        assert!(held > 0);
        let mut slot = KeptAssets {
            assets: Some(loader.assets),
            ..KeptAssets::default()
        };
        // No room for them: the next load starts empty.
        let tight = Budget::new(held - 1);
        let mut next = Loader::new(&store, &vfs, "english", level, &tight);
        take_kept(&mut slot, &mut next, &tight);
        assert_eq!(next.assets.memory_used(), 0);
        assert!(next.assets.nodes.is_empty() && slot.assets.is_none());
        // Room: they are the next load's, charged to its budget.
        let mut loader = Loader::new(&store, &vfs, "english", level, &first);
        let _ = loader
            .assets
            .load(fo4_scene::AssetKind::Model, b"meshes\\absent.nif", &first);
        slot.assets = Some(loader.assets);
        let roomy = Budget::new(64 << 20);
        let mut next = Loader::new(&store, &vfs, "english", level, &roomy);
        take_kept(&mut slot, &mut next, &roomy);
        assert_eq!(next.assets.nodes.len(), 1);
        assert_eq!(next.assets.memory_used(), held);
        assert!(roomy.used() >= held, "{} of {held}", roomy.used());
    }

    #[test]
    fn a_placement_and_its_inverse_compose_to_the_identity() {
        // `play_door_drawn_as_held_v1`: the open pose is turned into the
        // world by the door's placement and its inverse.
        let t =
            fo4_scene::transform::Transform::euler([10., -20., 30., 0.3, -0.2, 1.1], 1.5).unwrap();
        // The placement's rotation is computed with binary32 sine and
        // cosine, so it is orthonormal to about 1e-7 only.
        for m in [inverse(t).compose(t), t.compose(inverse(t))] {
            let id = fo4_scene::transform::Transform::IDENTITY;
            let near = (0..3).all(|i| {
                (0..3).all(|j| (m.rotation[i][j] - id.rotation[i][j]).abs() < 1e-5)
                    && m.translation[i].abs() < 1e-4
            }) && (m.scale - 1.0).abs() < 1e-9;
            assert!(near, "{m:?}");
        }
    }
    #[test]
    fn rgba8_round_trips_through_the_reference_png_codec() {
        let rgba: Vec<u8> = (0..=255u8).flat_map(|v| [v, 255 - v, v / 2, 255]).collect();
        let png = png_rgba8([16, 16], &rgba).unwrap();
        let back =
            fo4_render::png::decode(&png, &fo4_core::Limits::default(), &Budget::new(16 << 20))
                .unwrap();
        assert_eq!(back.size, [16, 16]);
        assert_eq!(back.rgba, rgba);
    }
    #[test]
    fn output_outside_build_or_with_parent_steps_is_refused() {
        assert!(output_file("elsewhere/a.png", None).is_err());
        assert!(output_file("build/../a.png", None).is_err());
    }
    #[test]
    fn an_absolute_output_under_build_is_taken() {
        let cwd = canonical(&std::env::current_dir().unwrap()).unwrap();
        assert!(!cwd.to_string_lossy().starts_with(r"\\?\"), "{cwd:?}");
        let name = format!("output-file-absolute-{}.txt", std::process::id());
        let path = std::env::current_dir().unwrap().join("build").join(&name);
        let f = output_file(path.to_str().unwrap(), Some(Path::new("elsewhere")));
        assert!(f.is_ok(), "{:?}", f.err());
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }
}
