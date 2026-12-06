//! `FO4_VIEW_FRAME_PARTS=MS` (measurement only, off by default): where a
//! long frame's time goes. For each frame of the render world that takes
//! at least MS milliseconds, one line: its parts between Bevy's render
//! sets (the render assets' preparation, where new textures and meshes are
//! created and written; specializing and queueing, where new pipelines are
//! asked for; the preparation set in four parts: its resources, the
//! phases' batches and buffers, the flush of those buffers and the bind
//! groups; the render set, where the pipeline cache takes finished
//! pipelines and the frame is encoded, submitted and presented), how many
//! textures and meshes the render world holds and how many pipelines are
//! queued, being created, ready or refused. A system of the preparation
//! set outside its four named sets counts in whichever part it ran. Since
//! W2 the line also says when, within the render assets' preparation, the
//! textures', the meshes' and the surface materials' preparation had ended
//! (`assets ended: ...`: Bevy prepares them in parallel, the meshes after
//! the textures, the materials after both) and how many prepared materials
//! the render world holds: the long frames on the street on the two-core
//! machine (2 to 3 s, in that part) are to say which of them it is. For each main-world update that takes at least MS
//! milliseconds, one line of its parts around the scripted play's systems.
//! The marks order the sets they stand between as Bevy already orders
//! them; nothing is drawn differently.
use bevy::pbr::{MeshMaterial3d, PreparedMaterial};
use bevy::prelude::*;
use bevy::render::{
    erased_render_asset::{prepare_erased_assets, ErasedRenderAssets},
    mesh::RenderMesh,
    render_asset::{prepare_assets, RenderAssets},
    render_resource::{CachedPipelineState, PipelineCache},
    texture::GpuImage,
    Render, RenderApp, RenderSystems,
};
use std::time::Instant;

/// The threshold in milliseconds (`FO4_VIEW_FRAME_PARTS`), `None` when
/// unset, unread or not above 0.
pub fn threshold_ms() -> Option<f64> {
    std::env::var("FO4_VIEW_FRAME_PARTS")
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
}

/// The render world's marks of the frame being drawn.
#[derive(Resource)]
pub struct RenderParts {
    threshold: f64,
    marks: [Option<Instant>; 8],
    /// When the textures', the meshes' and the surface materials'
    /// preparation had ended, in that order ([`ASSET_KINDS`]).
    ends: [Option<Instant>; 3],
    frame: u64,
    images: usize,
    meshes: usize,
    materials: usize,
}

/// The render assets whose preparation's end is marked.
const ASSET_KINDS: [&str; 3] = ["textures", "meshes", "materials"];

/// `assets ended: textures A, meshes B, materials C` (milliseconds from the
/// frame's start, each kind whose end was marked), `None` when none was.
fn asset_ends(start: Option<Instant>, ends: &[Option<Instant>]) -> Option<String> {
    let parts: Vec<String> = ASSET_KINDS
        .iter()
        .zip(ends)
        .filter_map(|(n, e)| ms(start, *e).map(|t| format!("{n} {t:.1}")))
        .collect();
    (!parts.is_empty()).then(|| format!("assets ended: {}", parts.join(", ")))
}

#[cfg(feature = "script-event")]
/// The main world's marks of the update being run.
#[derive(Resource)]
pub struct MainParts {
    threshold: f64,
    marks: [Option<Instant>; 5],
    frame: u64,
}

/// The parts' names, between two marks in turn.
const RENDER_PARTS: [&str; 7] = [
    "assets",
    "specialize and queue",
    "prepare resources",
    "batches",
    "flush",
    "bind groups",
    "render set",
];
#[cfg(feature = "script-event")]
const MAIN_PARTS: [&str; 4] = [
    "before the play",
    "the play",
    "the cast spawned",
    "the rest",
];

fn ms(a: Option<Instant>, b: Option<Instant>) -> Option<f64> {
    Some(b?.duration_since(a?).as_secs_f64() * 1e3)
}

/// One line of parts: the total, then each part that has both marks.
fn line(
    kind: &str,
    frame: u64,
    names: &[&str],
    marks: &[Option<Instant>],
) -> Option<(f64, String)> {
    let total = ms(marks[0], *marks.last()?)?;
    let parts: Vec<String> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| ms(marks[i], marks[i + 1]).map(|t| format!("{n} {t:.1}")))
        .collect();
    Some((
        total,
        format!(
            "frame parts: {kind} frame {frame}: {total:.1} ms ({})",
            parts.join(", ")
        ),
    ))
}

fn render_mark<const I: usize>(mut p: ResMut<RenderParts>) {
    p.marks[I] = Some(Instant::now());
}

fn render_ended<const I: usize>(mut p: ResMut<RenderParts>) {
    p.ends[I] = Some(Instant::now());
}

fn render_end(
    mut p: ResMut<RenderParts>,
    cache: Option<Res<PipelineCache>>,
    images: Option<Res<RenderAssets<GpuImage>>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
    materials: Option<Res<ErasedRenderAssets<PreparedMaterial>>>,
) {
    p.marks[7] = Some(Instant::now());
    let now = images.map_or(0, |i| i.iter().count());
    let added = now as i64 - p.images as i64;
    p.images = now;
    let mesh_now = meshes.map_or(0, |m| m.iter().count());
    let mesh_added = mesh_now as i64 - p.meshes as i64;
    p.meshes = mesh_now;
    let material_now = materials.map_or(0, |m| m.iter().count());
    let material_added = material_now as i64 - p.materials as i64;
    p.materials = material_now;
    if let Some((total, text)) = line("render", p.frame, &RENDER_PARTS, &p.marks) {
        if total >= p.threshold {
            let mut n = [0usize; 4];
            for c in cache.iter().flat_map(|c| c.pipelines()) {
                n[match c.state {
                    CachedPipelineState::Queued => 0,
                    CachedPipelineState::Creating(_) => 1,
                    CachedPipelineState::Ok(_) => 2,
                    CachedPipelineState::Err(_) => 3,
                }] += 1;
            }
            let ends = asset_ends(p.marks[0], &p.ends)
                .map(|e| format!("; {e}"))
                .unwrap_or_default();
            println!(
                "{text}{ends}; textures {now} ({added:+}); meshes {mesh_now} ({mesh_added:+}); materials {material_now} ({material_added:+}); pipelines queued {}, being created {}, ready {}, refused {}",
                n[0], n[1], n[2], n[3]
            );
        }
    }
    p.frame += 1;
    p.marks = [None; 8];
    p.ends = [None; 3];
}

#[cfg(feature = "script-event")]
fn main_mark<const I: usize>(mut p: ResMut<MainParts>) {
    p.marks[I] = Some(Instant::now());
}

#[cfg(feature = "script-event")]
fn main_end(mut p: ResMut<MainParts>) {
    p.marks[4] = Some(Instant::now());
    if let Some((total, text)) = line("main", p.frame, &MAIN_PARTS, &p.marks) {
        if total >= p.threshold {
            println!("{text}");
        }
    }
    p.frame += 1;
    p.marks = [None; 5];
}

/// The render world's marks, with [`threshold_ms`].
pub fn add_render(app: &mut App, threshold: f64) {
    println!("window: frames of {threshold} ms or more say where their time went (FO4_VIEW_FRAME_PARTS, measurement only)");
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .insert_resource(RenderParts {
            threshold,
            marks: [None; 8],
            ends: [None; 3],
            frame: 0,
            images: 0,
            meshes: 0,
            materials: 0,
        })
        .add_systems(
            Render,
            (
                render_mark::<0>.before(RenderSystems::ExtractCommands),
                render_mark::<1>
                    .after(RenderSystems::PrepareAssets)
                    .before(RenderSystems::PrepareMeshes),
                render_ended::<0>
                    .in_set(RenderSystems::PrepareAssets)
                    .after(prepare_assets::<GpuImage>),
                render_ended::<1>
                    .in_set(RenderSystems::PrepareAssets)
                    .after(prepare_assets::<RenderMesh>),
                render_ended::<2>
                    .in_set(RenderSystems::PrepareAssets)
                    .after(prepare_erased_assets::<MeshMaterial3d<crate::gpu::SurfaceMaterial>>),
                render_mark::<2>
                    .after(RenderSystems::PhaseSort)
                    .before(RenderSystems::Prepare),
                render_mark::<3>
                    .after(RenderSystems::PrepareResources)
                    .before(RenderSystems::PrepareResourcesBatchPhases),
                render_mark::<4>
                    .after(RenderSystems::PrepareResourcesCollectPhaseBuffers)
                    .before(RenderSystems::PrepareResourcesFlush),
                render_mark::<5>
                    .after(RenderSystems::PrepareResourcesFlush)
                    .before(RenderSystems::PrepareBindGroups),
                render_mark::<6>
                    .after(RenderSystems::Prepare)
                    .before(RenderSystems::Render),
                render_end
                    .after(RenderSystems::Render)
                    .before(RenderSystems::Cleanup),
            ),
        );
}

#[cfg(feature = "script-event")]
/// The main world's marks around three systems run in turn (the scripted
/// play's own, the cast's spawn and its animation).
pub fn add_main<A, B, C, MA, MB, MC>(app: &mut App, threshold: f64, play: A, spawn: B, animate: C)
where
    A: bevy::ecs::schedule::IntoSystemSet<MA> + Copy,
    B: bevy::ecs::schedule::IntoSystemSet<MB> + Copy,
    C: bevy::ecs::schedule::IntoSystemSet<MC> + Copy,
{
    app.insert_resource(MainParts {
        threshold,
        marks: [None; 5],
        frame: 0,
    })
    .add_systems(First, main_mark::<0>)
    .add_systems(
        Update,
        (
            main_mark::<1>.before(play),
            main_mark::<2>.after(play).before(spawn),
            main_mark::<3>.after(spawn).before(animate),
        ),
    )
    .add_systems(Last, main_end);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// W2: the line names each kind whose preparation's end was marked, in
    /// milliseconds from the frame's start, in the kinds' order.
    #[test]
    fn the_assets_ends_are_said_from_the_frame_s_start() {
        let t0 = Instant::now();
        let at = |ms: u64| Some(t0 + Duration::from_millis(ms));
        assert_eq!(
            asset_ends(Some(t0), &[at(12), at(30), at(2500)]).unwrap(),
            "assets ended: textures 12.0, meshes 30.0, materials 2500.0"
        );
        assert_eq!(
            asset_ends(Some(t0), &[None, at(7), None]).unwrap(),
            "assets ended: meshes 7.0"
        );
        assert!(asset_ends(Some(t0), &[None, None, None]).is_none());
        assert!(asset_ends(None, &[at(1), at(2), at(3)]).is_none());
    }
}
