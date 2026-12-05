//! `--actor-clip`: every drawn actor whose skeleton the clip's binding fits
//! is posed by the clip (`fo4_scene::actor::clip`, `spec/actor.md`, Clip
//! pose): at `--actor-clip-time` in a headless frame, looping in the
//! window, CPU-skinned again every frame on the main thread. Which clip an
//! actor plays in the game is behaviour-graph logic that is not read; the
//! clip is the one named on the command line.
use crate::load::AnyResult;
use bevy::prelude::*;
use fo4_core::{Budget, Limits};
use fo4_render::draw::SkinnedMesh;
use fo4_scene::actor::{
    clip::{self, Clip, HkSkeleton, Rig},
    pose::{Affine, Skeleton},
};
use fo4_scene::{DecodedAsset, Loader, RuleLevel};
use std::collections::BTreeMap;

/// The clip named by `--actor-clip` and the time of `--actor-clip-time`.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub path: String,
    pub time: f64,
}

/// One skeleton asset posed by the clip.
pub struct Posed {
    pub asset: usize,
    pub file: String,
    pub skeleton: HkSkeleton,
    pub rig: Rig,
}

/// What the window needs to pose the actors again at any time.
pub struct Animation {
    pub file: String,
    pub clip: Clip,
    pub skeletons: Vec<Posed>,
    pub meshes: Vec<SkinnedMesh>,
    pub start: f64,
}
impl Animation {
    /// The pose of every posed skeleton at clip time `t`.
    pub fn poses(&self, t: f64) -> fo4_core::Result<BTreeMap<usize, Skeleton>> {
        let mut out = BTreeMap::new();
        for p in &self.skeletons {
            let locals = self.clip.locals(&p.skeleton, t);
            let worlds = clip::worlds(&p.skeleton, &locals, &p.file)?;
            out.insert(p.asset, p.rig.pose(&worlds));
        }
        Ok(out)
    }
}

/// Reads the clip and, for each skeleton asset of the actors drawable at
/// `level`, the Havok skeleton beside it; returns the poses at `o.time` of
/// those the clip's binding fits, and prints a line for each skeleton.
#[allow(clippy::too_many_arguments)]
pub fn prepare(
    o: &Options,
    actors: &fo4_scene::actor::Actors,
    loader: &Loader<'_>,
    vfs: &fo4_vfs::Vfs,
    level: RuleLevel,
    limits: &Limits,
    budget: &Budget,
) -> AnyResult<(BTreeMap<usize, Skeleton>, Animation)> {
    let state = clip::state(budget)?;
    if !state.ready_at(level) {
        return Err(format!(
            "ActorClipRuleLevel: --actor-clip relies on the pending rules {:?} (--under-hypotheses)",
            state.hypotheses()
        )
        .into());
    }
    let key = fo4_core::path_key(&o.path)?;
    let scope = budget.child();
    let bytes = vfs.read(&key, &scope)?;
    let clip = Clip::read(&bytes, &key, &scope)?;
    drop(bytes);
    println!(
        "actor clip {key}: {:.3} s, {} frames, {} blocks, {} tracks, skeleton name {}; posed at {:.3} s",
        clip.duration(),
        clip.animation.frames,
        clip.animation.blocks.len(),
        clip.tracks.len(),
        String::from_utf8_lossy(&clip.skeleton_name),
        o.time,
    );
    let mut assets: Vec<usize> = actors
        .drawable(level)
        .filter_map(|a| a.plan.as_ref().map(|p| p.skeleton_asset))
        .collect();
    assets.sort_unstable();
    assets.dedup();
    let mut skeletons = Vec::new();
    for asset in assets {
        let nif = loader.assets.nodes[asset].path.clone();
        let nif_name = String::from_utf8_lossy(&nif).into_owned();
        let Some(hkx) = clip::skeleton_hkx_path(&nif) else {
            println!("  skeleton {nif_name}: not posed: not a .nif path");
            continue;
        };
        let hkx = String::from_utf8_lossy(&hkx).into_owned();
        let read = vfs
            .read(&hkx, &scope)
            .and_then(|b| HkSkeleton::read(&b, &hkx, &scope));
        let hk = match read {
            Ok(s) => s,
            Err(e) => {
                println!("  skeleton {nif_name}: not posed: {hkx}: {}", e.code);
                continue;
            }
        };
        if !clip.fits(&hk) {
            println!(
                "  skeleton {nif_name}: not posed: the clip's binding does not fit {hkx} ({} bones, name {})",
                hk.bones.len(),
                String::from_utf8_lossy(&hk.name)
            );
            continue;
        }
        let rig = loader.assets.with_decoded(asset, &budget.child(), |d| {
            let DecodedAsset::Model(n) = d else {
                return Err(fo4_core::Error::new(
                    "ActorClipSkeletonKind",
                    &nif_name,
                    0,
                    "model",
                    "other asset",
                ));
            };
            Rig::new(&n, &nif_name, &hk, limits, budget)
        })?;
        println!(
            "  skeleton {nif_name}: posed with {hkx}: {} bones, {} of them named in the NIF",
            hk.bones.len(),
            rig.matched()
        );
        skeletons.push(Posed {
            asset,
            file: hkx,
            skeleton: hk,
            rig,
        });
    }
    let animation = Animation {
        file: key,
        clip,
        skeletons,
        meshes: Vec::new(),
        start: o.time,
    };
    let poses = animation.poses(o.time)?;
    Ok((poses, animation))
}

/// One animated GPU mesh: the recorded skin and the mesh's other attributes.
struct Target {
    shape: usize,
    handle: Handle<Mesh>,
    uvs: Vec<[f32; 2]>,
    colors: Option<Vec<[f32; 4]>>,
    indices: Vec<u16>,
}

/// The window's clip loop, inserted once the scene is uploaded.
#[derive(Resource)]
pub struct Playing {
    animation: Animation,
    targets: Vec<Target>,
    started: Option<f64>,
    matrices: Vec<Affine>,
    positions: Vec<[f64; 3]>,
    /// Per report: frames, total and largest seconds spent posing and skinning.
    frames: u64,
    total: f64,
    largest: f64,
    vertices: usize,
}
impl Playing {
    /// The animated meshes of `scene` (`GpuScene::draw_meshes` maps the
    /// draw list's meshes) and their uploaded handles.
    pub fn new(
        animation: Animation,
        scene: &crate::scene::GpuScene,
        handles: &[Handle<Mesh>],
    ) -> Self {
        let mut targets = Vec::new();
        let mut vertices = 0;
        for (k, m) in animation.meshes.iter().enumerate() {
            let Some(&g) = scene.draw_meshes.get(&m.mesh) else {
                continue;
            };
            let (Some(gpu), Some(handle)) = (scene.meshes.get(g), handles.get(g)) else {
                continue;
            };
            vertices += m.shape.vertices.len();
            targets.push(Target {
                shape: k,
                handle: handle.clone(),
                uvs: gpu.uvs.clone(),
                colors: gpu.colors.clone(),
                indices: gpu.indices.clone(),
            });
        }
        println!(
            "actor clip: {} skinned meshes ({} vertices) posed every frame, looping {:.3} s",
            targets.len(),
            vertices,
            animation.clip.duration()
        );
        Self {
            animation,
            targets,
            started: None,
            matrices: Vec::new(),
            positions: Vec::new(),
            frames: 0,
            total: 0.0,
            largest: 0.0,
            vertices,
        }
    }
}

/// Frames between two lines of the skinning cost.
const REPORT_FRAMES: u64 = 60;

/// Each frame: the clip time (looping from `--actor-clip-time`), the pose of
/// each skeleton, then every animated mesh skinned again and replaced.
pub fn animate(
    time: Res<Time>,
    playing: Option<ResMut<Playing>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(mut p) = playing else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let started = *p.started.get_or_insert(now);
    let duration = p.animation.clip.duration();
    let t = if duration > 0.0 {
        (p.animation.start + now - started).rem_euclid(duration)
    } else {
        0.0
    };
    let clock = std::time::Instant::now();
    let poses = match p.animation.poses(t) {
        Ok(poses) => poses,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let Playing {
        animation,
        targets,
        matrices,
        positions,
        ..
    } = &mut *p;
    for target in targets.iter() {
        let m = &animation.meshes[target.shape];
        let Some(pose) = poses.get(&m.skeleton) else {
            continue;
        };
        if let Err(e) = m.shape.matrices(pose, &animation.file, matrices) {
            eprintln!("{e}");
            std::process::exit(2);
        }
        m.shape.positions(matrices, positions);
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            positions
                .iter()
                .map(|v| v.map(|x| x as f32))
                .collect::<Vec<[f32; 3]>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, target.uvs.clone())
        .with_inserted_indices(bevy::mesh::Indices::U16(target.indices.clone()));
        if let Some(c) = &target.colors {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, c.clone());
        }
        if let Err(e) = meshes.insert(target.handle.id(), mesh) {
            eprintln!("ActorClipMesh: {e}");
            std::process::exit(2);
        }
    }
    let spent = clock.elapsed().as_secs_f64();
    p.frames += 1;
    p.total += spent;
    p.largest = p.largest.max(spent);
    if p.frames == REPORT_FRAMES {
        println!(
            "actor clip: posing and skinning {} vertices: mean {:.3} ms, largest {:.3} ms over {} frames (clip time {:.3} s)",
            p.vertices,
            1e3 * p.total / p.frames as f64,
            1e3 * p.largest,
            p.frames,
            t
        );
        p.frames = 0;
        p.total = 0.0;
        p.largest = 0.0;
    }
}

#[cfg(feature = "script-event")]
/// The play window's cast clips (`--actor-clip-play-clock`,
/// `char_graph_clip_play_clock_v1`): each pose of the cast's build kept
/// with its clip (`fo4_scene::timeline::cast::PoseClip`), the build's
/// skinned meshes of those poses, and how a bone the skeleton lacks is
/// skinned (as the build skinned it).
pub struct CastClips {
    /// The run's second the cast was built at.
    pub second: f64,
    pub poses: Vec<fo4_scene::timeline::cast::PoseClip>,
    pub meshes: Vec<SkinnedMesh>,
    pub missing: fo4_scene::actor::pose::MissingBones,
}
#[cfg(feature = "script-event")]
impl CastClips {
    /// One line for the log: poses, clips and skinned meshes kept.
    pub fn line(&self) -> String {
        let clips: std::collections::BTreeSet<&str> = self
            .poses
            .iter()
            .map(|p| p.generator.clip.as_str())
            .collect();
        let vertices: usize = self.meshes.iter().map(|m| m.shape.vertices.len()).sum();
        let walking: Vec<String> = self
            .poses
            .iter()
            .filter_map(|p| p.walk.as_ref())
            .map(|w| {
                format!(
                    "{} from {:.3} to {:.3} s at {:.3} clip seconds a run second",
                    fo4_scene::timeline::key_text(&w.reference),
                    w.stride.start,
                    w.stride.end,
                    w.rate
                )
            })
            .collect();
        format!(
            "built at {:.3} s: {} poses of {} clips posed again at the play clock ({} skinned meshes, {} vertices; {}){}",
            self.second,
            self.poses.len(),
            clips.len(),
            self.meshes.len(),
            vertices,
            fo4_scene::hypotheses::CHAR_GRAPH_CLIP_PLAY_CLOCK,
            if walking.is_empty() {
                String::new()
            } else {
                format!(
                    "; {} of them walking in a walking clip ({}: {})",
                    walking.len(),
                    fo4_scene::hypotheses::CHAR_GRAPH_WALK_MOTION,
                    walking.join("; ")
                )
            }
        )
    }
    /// The pose of every kept pose key at the run's `second`.
    pub fn poses_at(&self, second: f64) -> fo4_core::Result<BTreeMap<usize, Skeleton>> {
        self.poses_at_with(second, &BTreeMap::new())
    }
    /// [`CastClips::poses_at`], a walking actor's walking clip
    /// (`--actor-walk-clip`) read along its walk from the second the
    /// window first drew it (`starts`: by actor and the move's second, as
    /// the window's walks keep them; the move's own second when absent).
    pub fn poses_at_with(
        &self,
        second: f64,
        starts: &BTreeMap<(fo4_plugin::FormKey, u64), f64>,
    ) -> fo4_core::Result<BTreeMap<usize, Skeleton>> {
        let mut out = BTreeMap::new();
        for p in &self.poses {
            let walk_second = match &p.walk {
                Some(w) => match starts.get(&(w.reference.clone(), w.stride.start.to_bits())) {
                    Some(first) => w.stride.start + (second - first),
                    None => second,
                },
                None => second,
            };
            out.insert(p.key, p.pose_at_walk(second, walk_second)?);
        }
        Ok(out)
    }
    /// The largest distance (units, the skeleton's model space) any bone of
    /// a pose moves between two seconds of the run, per pose key
    /// (measurement: the joint movement between two pictures).
    pub fn joint_movement(&self, a: f64, b: f64) -> fo4_core::Result<BTreeMap<usize, f64>> {
        let (pa, pb) = (self.poses_at(a)?, self.poses_at(b)?);
        Ok(pa
            .iter()
            .map(|(k, s)| {
                let most = s
                    .bones
                    .iter()
                    .filter_map(|(name, x)| {
                        let y = pb.get(k)?.bones.get(name)?;
                        Some(
                            (0..3)
                                .map(|i| (x.translation[i] - y.translation[i]).powi(2))
                                .sum::<f64>()
                                .sqrt(),
                        )
                    })
                    .fold(0.0, f64::max);
                (*k, most)
            })
            .collect())
    }
}

#[cfg(feature = "script-event")]
/// One cast mesh the window skins again: the recorded skin, its pose key
/// and the mesh's other attributes, as uploaded.
struct CastTarget {
    shape: usize,
    handle: Handle<Mesh>,
    uvs: Vec<[f32; 2]>,
    colors: Option<Vec<[f32; 4]>>,
    normals: Option<Vec<[f32; 3]>>,
    indices: Vec<u16>,
}

#[cfg(feature = "script-event")]
/// The drawn cast's clips playing (`--actor-clip-play-clock`), inserted
/// with each cast drawn and replaced by the next.
#[derive(Resource)]
pub struct CastPlay {
    clips: CastClips,
    targets: Vec<CastTarget>,
    matrices: Vec<Affine>,
    positions: Vec<[f64; 3]>,
    /// The second last posed, so a frame at the same second does nothing.
    last: Option<f64>,
    /// Per report: frames posed, total and largest seconds spent.
    frames: u64,
    total: f64,
    largest: f64,
    vertices: usize,
}
#[cfg(feature = "script-event")]
impl CastPlay {
    /// The mesh slots of `scene` the clips skin again
    /// (`GpuScene::draw_meshes` maps the draw list's meshes): their data
    /// is kept after the upload.
    pub fn slots(clips: &CastClips, scene: &crate::scene::GpuScene) -> Vec<usize> {
        clips
            .meshes
            .iter()
            .filter_map(|m| scene.draw_meshes.get(&m.mesh).copied())
            .collect()
    }
    /// The cast's skinned meshes of `scene` and their uploaded handles.
    pub fn new(clips: CastClips, scene: &crate::scene::GpuScene, handles: &[Handle<Mesh>]) -> Self {
        let mut targets = Vec::new();
        let mut vertices = 0;
        for (k, m) in clips.meshes.iter().enumerate() {
            let Some(&g) = scene.draw_meshes.get(&m.mesh) else {
                continue;
            };
            let (Some(gpu), Some(handle)) = (scene.meshes.get(g), handles.get(g)) else {
                continue;
            };
            // A mesh whose data moved into its upload is not posed again.
            if gpu.positions.len() != m.shape.vertices.len() {
                continue;
            }
            vertices += m.shape.vertices.len();
            targets.push(CastTarget {
                shape: k,
                handle: handle.clone(),
                uvs: gpu.uvs.clone(),
                colors: gpu.colors.clone(),
                normals: gpu.normals.clone(),
                indices: gpu.indices.clone(),
            });
        }
        println!(
            "play: cast clips: {} skinned meshes ({vertices} vertices) of {} poses posed again at every drawn frame ({})",
            targets.len(),
            clips.poses.len(),
            fo4_scene::hypotheses::CHAR_GRAPH_CLIP_PLAY_CLOCK
        );
        // `FO4_VIEW_CLIP_JOINTS=S1,S2,...` (measurement only): per pose,
        // the largest bone movement between consecutive seconds given.
        if let Ok(v) = std::env::var("FO4_VIEW_CLIP_JOINTS") {
            let at: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            for w in at.windows(2) {
                match clips.joint_movement(w[0], w[1]) {
                    Ok(m) => {
                        for p in &clips.poses {
                            println!(
                                "play: cast clips: joints of pose {} ({}, {:.3} s long) moved at most {:.2} units from {:.3} s to {:.3} s of the run",
                                usize::MAX - p.key,
                                p.generator.clip,
                                p.clip.duration(),
                                m.get(&p.key).copied().unwrap_or(0.0),
                                w[0],
                                w[1]
                            );
                        }
                    }
                    Err(e) => println!("play: cast clips: joints: {e}"),
                }
            }
        }
        Self {
            clips,
            targets,
            matrices: Vec::new(),
            positions: Vec::new(),
            last: None,
            frames: 0,
            total: 0.0,
            largest: 0.0,
            vertices,
        }
    }
}

#[cfg(feature = "script-event")]
/// Each drawn frame of the play window with `--actor-clip-play-clock`: the
/// pose of every kept pose at the run's `second` (a walking actor's along
/// its walk from `starts`, [`CastClips::poses_at_with`]), then every cast mesh of
/// those poses skinned again and replaced (the normals as the build drew
/// them). Errors are said once a report and leave the meshes as they are.
pub fn animate_cast(
    second: f64,
    starts: &BTreeMap<(fo4_plugin::FormKey, u64), f64>,
    p: &mut CastPlay,
    meshes: &mut Assets<Mesh>,
) {
    if p.last == Some(second) || p.targets.is_empty() {
        return;
    }
    p.last = Some(second);
    let clock = std::time::Instant::now();
    let poses = match p.clips.poses_at_with(second, starts) {
        Ok(poses) => poses,
        Err(e) => {
            if p.frames == 0 {
                eprintln!("play: cast clips at {second:.3} s: {e}");
            }
            return;
        }
    };
    let CastPlay {
        clips,
        targets,
        matrices,
        positions,
        ..
    } = &mut *p;
    for target in targets.iter() {
        let m = &clips.meshes[target.shape];
        let Some(pose) = poses.get(&m.skeleton) else {
            continue;
        };
        if m.shape
            .matrices_with(pose, "cast clip", clips.missing, matrices)
            .is_err()
        {
            continue;
        }
        m.shape.positions(matrices, positions);
        let mut mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            positions
                .iter()
                .map(|v| v.map(|x| x as f32))
                .collect::<Vec<[f32; 3]>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, target.uvs.clone())
        .with_inserted_indices(bevy::mesh::Indices::U16(target.indices.clone()));
        if let Some(c) = &target.colors {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, c.clone());
        }
        if let Some(n) = &target.normals {
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n.clone());
        }
        if let Err(e) = meshes.insert(target.handle.id(), mesh) {
            eprintln!("play: cast clips: {e}");
        }
    }
    let spent = clock.elapsed().as_secs_f64();
    p.frames += 1;
    p.total += spent;
    p.largest = p.largest.max(spent);
    if p.frames == REPORT_FRAMES {
        println!(
            "play: cast clips: posing and skinning {} vertices: mean {:.3} ms, largest {:.3} ms over {} frames (at {second:.3} s of the run)",
            p.vertices,
            1e3 * p.total / p.frames as f64,
            1e3 * p.largest,
            p.frames,
        );
        p.frames = 0;
        p.total = 0.0;
        p.largest = 0.0;
    }
}

/// The most the cast's second runs on past the play clock between two
/// slices (seconds): one slice of the play preset's `--play-slice 0.25`
/// (viewer policy).
#[cfg(feature = "script-event")]
pub const CAST_LEAD_MOST: f64 = 0.25;

#[cfg(feature = "script-event")]
/// The run's second a drawn frame poses the cast at
/// (`--actor-clip-play-clock`): the play clock, carried on by the window's
/// own clock while the play clock stands between two slices, by at most
/// `slice` seconds; the play clock alone while the window does not let it
/// run (`running` false: paused, loading, held).
pub fn cast_second(play_clock: f64, standing_for: Option<f64>, slice: f64, running: bool) -> f64 {
    match standing_for {
        Some(s) if running && s.is_finite() && s > 0.0 => play_clock + s.min(slice.max(0.0)),
        _ => play_clock,
    }
}

#[cfg(all(test, feature = "script-event"))]
mod tests {
    use super::*;

    /// `--actor-clip-play-clock`: between two slices the cast's second
    /// runs on with the window's clock, by at most one slice, and stands
    /// with the play clock while the window does not let it run.
    #[test]
    fn the_cast_second_runs_on_between_slices_by_one_slice_at_most() {
        assert_eq!(cast_second(10.0, None, 0.25, true), 10.0);
        assert_eq!(cast_second(10.0, Some(0.1), 0.25, true), 10.1);
        assert_eq!(cast_second(10.0, Some(3.0), 0.25, true), 10.25);
        assert_eq!(cast_second(10.0, Some(0.1), 0.25, false), 10.0);
        assert_eq!(cast_second(10.0, Some(f64::NAN), 0.25, true), 10.0);
    }
}
