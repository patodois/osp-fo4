//! `DrawList` to GPU-ready data, with no Bevy world involved.
//!
//! Every value here is read from the draw list exactly as the CPU rasterizer
//! (`fo4_render::render`) reads it, and the same validations run first, so a
//! list the CPU refuses is refused here too. Meshes keep the draw list's
//! sharing; textures are uploaded once each; identical surfaces share one
//! material.
use crate::coords;
use bevy::math::{Quat, Vec3};
use bevy::render::render_resource::BlendFactor;
use fo4_render::{Alpha, BlockFormat, DrawList, RenderOptions};
use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct GpuMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Option<Vec<[f32; 4]>>,
    /// Model-space vertex normals, kept for falloff draws
    /// (`fo4_render::Mesh::normals`).
    pub normals: Option<Vec<[f32; 3]>>,
    pub indices: Vec<u16>,
}

/// Texel layout of a [`GpuTexture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexelFormat {
    /// Decoded texels converted to RGBA16F.
    Rgba16Float,
    /// Stored blocks uploaded as they are (`fo4_render::Blocks`).
    Blocks(BlockFormat),
}

/// Texels, base level first, then each coarser level in order.
pub struct GpuTexture {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub format: TexelFormat,
    /// Sampled alpha is replaced by 1 (`fo4_render::Blocks::opaque`).
    pub opaque: bool,
    /// Moved into the GPU image at upload.
    pub bytes: Vec<u8>,
}

/// Alpha test as the CPU's `Alpha::passes` evaluates it.
pub const TEST_ALWAYS: u32 = 9;
/// No comparison function (BGSM): the CPU reference policy `alpha*255 >= ref`.
pub const TEST_REFERENCE_THRESHOLD: u32 = 8;

/// Per-surface values the fragment shader needs. Plain data, hashed by bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceParams {
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
    /// `NiAlphaProperty` function 0..=7, `TEST_REFERENCE_THRESHOLD` or `TEST_ALWAYS`.
    pub test_function: u32,
    pub test_ref: f32,
    pub opacity: f32,
    /// The CPU skips a blended sample whose alpha is exactly zero when the
    /// source factor is code 6 (source alpha).
    pub skip_zero_alpha: bool,
    /// The texture's sampled alpha is replaced by 1 before anything else.
    pub opaque_texture: bool,
    /// An effect falloff (`fo4_render::Falloff`): start and stop angle
    /// (cosines), start and stop opacity.
    pub falloff: Option<[f32; 4]>,
    /// The palette lookups of `Surface::palette` (`fo4_render::Palette`):
    /// bit 0 colour, bit 1 alpha.
    pub palette: u32,
    /// `fo4_render::Draw::colour`: an RGB multiplier after the vertex
    /// colour (1 without one).
    pub colour: Option<[f32; 3]>,
    /// Lit by the scene's light (`GpuScene::light`), as the CPU's
    /// `fo4_render::Lighting::lit` marks the draw.
    pub lit: bool,
    /// Lit with the mesh's vertex normals (a lit draw whose mesh keeps
    /// normals: `light_vertex_normals_v1`), as the CPU's raster does.
    pub smooth: bool,
    /// `fo4_render::Draw::soft_depth` (`effect_soft_depth_fade_linear_v1`):
    /// the alpha fades by the gap to the opaque depth the window copied
    /// after its opaque pass over this depth.
    pub soft_depth: Option<f32>,
}
/// Words of [`SurfaceParams::bits`].
pub const PARAM_WORDS: usize = 20;
impl SurfaceParams {
    pub fn bits(&self) -> [u32; PARAM_WORDS] {
        let falloff = self.falloff.unwrap_or([0.; 4]);
        let colour = self.colour.unwrap_or([1.; 3]);
        [
            self.uv_scale[0].to_bits(),
            self.uv_scale[1].to_bits(),
            self.uv_offset[0].to_bits(),
            self.uv_offset[1].to_bits(),
            self.test_function,
            self.test_ref.to_bits(),
            self.opacity.to_bits(),
            u32::from(self.skip_zero_alpha),
            u32::from(self.opaque_texture),
            u32::from(self.falloff.is_some()),
            falloff[0].to_bits(),
            falloff[1].to_bits(),
            falloff[2].to_bits(),
            falloff[3].to_bits(),
            self.palette,
            colour[0].to_bits(),
            colour[1].to_bits(),
            colour[2].to_bits(),
            u32::from(self.lit) | u32::from(self.smooth) << 1,
            self.soft_depth.unwrap_or(0.).to_bits(),
        ]
    }
}

/// The pipeline-level part of a surface: blend factors (colour and alpha use
/// the same pair, as in the CPU `blend`) and back-face culling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceKey {
    pub blend: Option<(BlendFactor, BlendFactor)>,
    pub cull_back: bool,
    /// `Draw::overlay`: a sample at exactly the stored depth is kept.
    pub overlay: bool,
}

/// Hashes as the two-field key did before `overlay` existed when it is
/// false, so the pipelines and their order (which decides exact depth ties
/// between draws) stay those of a list without overlays.
impl std::hash::Hash for SurfaceKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.blend.hash(state);
        self.cull_back.hash(state);
        if self.overlay {
            self.overlay.hash(state);
        }
    }
}

pub struct Surface {
    pub texture: usize,
    /// The palette texture of an effect surface's palette lookup, an index
    /// into the same textures as `texture`.
    pub palette: Option<usize>,
    pub params: SurfaceParams,
    pub key: SurfaceKey,
}

pub struct Instance {
    pub mesh: usize,
    pub surface: usize,
    /// `Draw::instance`, the CPU frame's per-pixel tag.
    pub tag: u32,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// `base` with the clock fields of animated surface `a` at `seconds` of
/// the game clock: UV offset, UV scale, opacity, and the colour and falloff
/// where their tracks exist.
pub fn animated_params(
    base: SurfaceParams,
    a: &Animated,
    seconds: f64,
) -> Result<SurfaceParams, String> {
    let f = a
        .animation
        .fields(seconds, a.held)
        .map_err(|e| e.to_string())?;
    Ok(SurfaceParams {
        uv_offset: f.uv_offset.map(|v| v as f32),
        uv_scale: f.uv_scale.map(|v| v as f32),
        opacity: f.opacity,
        colour: f.colour,
        falloff: f
            .falloff
            .map(|f| [f.start_angle, f.stop_angle, f.start_opacity, f.stop_opacity]),
        ..base
    })
}

/// A surface whose fields the game clock drives (`fo4_render::Animation`):
/// a surface of its own, never shared, its params set again at any time
/// from the same tracks and held values as the CPU's `DrawList::at_time`.
pub struct Animated {
    pub surface: usize,
    pub animation: fo4_render::Animation,
    /// The draw's clock fields as converted: the values of the fields
    /// without a track.
    pub held: fo4_render::ClockFields,
}

/// An instance whose world transform free-running transform controllers
/// move on the game clock (`fo4_render::Motion`): its transform is set
/// again at any time from the same chain as the CPU's `DrawList::at_time`.
pub struct Moving {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    pub motion: fo4_render::Motion,
}
/// The instance transform (translation, rotation, scale in Bevy's axes) of
/// `motion` at `seconds` of the game clock.
pub fn moving_transform(
    motion: &fo4_render::Motion,
    seconds: f64,
) -> Result<(Vec3, Quat, Vec3), String> {
    let world = motion.world(seconds).map_err(|e| e.to_string())?;
    coords::instance_transform(&world)
        .ok_or_else(|| format!("UnsupportedInstanceShear: moving instance {world:?}"))
}

/// A drawn instance of a named platform's model shape
/// (`fo4_play::elevator::Platform`): the scripted play window draws it
/// where the part its node chain goes with stands.
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformInstance {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    /// The placed reference (normalised key).
    pub reference: fo4_plugin::FormKey,
    /// The model's asset path, lower case with `/`.
    pub model: String,
    /// The model's blocks from the root to the shape.
    pub chain: Vec<usize>,
    /// For a skinned shape drawn on the model's own nodes: each bone's
    /// chain from the root (`DrawChain::bones`); empty for a rigid shape.
    pub bones: Vec<Vec<usize>>,
    /// The draw's world transform as built (the parts as stored).
    pub world: fo4_scene::transform::Transform,
    /// `--draw-platform-nearest-part` (`play_platform_shape_nearest_part_v1`):
    /// a chain whose deepest set node holds no part goes with the part of
    /// the nearest set node above it that holds one ([`part_of`]).
    pub nearest_part: bool,
}

/// The part of `p` a node chain goes with (`Platform::part_of`); with
/// `nearest` (`play_platform_shape_nearest_part_v1`, the rigid reading's
/// parts only), a chain whose deepest set node holds no part goes with the
/// part of the nearest set node above it that holds one: a shape a
/// sequence sets on its own node (no collision under it) is carried by the
/// part its parent node moves, its own node's motion not drawn.
#[cfg(feature = "script-event")]
pub fn part_of(p: &fo4_play::elevator::Platform, chain: &[usize], nearest: bool) -> Option<usize> {
    if let Some(k) = p.part_of(chain) {
        return Some(k);
    }
    if !nearest {
        return None;
    }
    chain
        .iter()
        .rev()
        .filter(|b| p.set.binary_search(b).is_ok())
        .find_map(|b| {
            p.parts.iter().position(
                |q| matches!(&q.members, fo4_play::elevator::Members::Deepest(d) if d == b),
            )
        })
}

/// The part of `p` a drawn platform shape goes with: a rigid shape by its
/// node chain (`Platform::part_of`); a skinned shape (on its model's own
/// nodes) by the part every one of its bones goes with. The second value:
/// the skinned shape's bones go with different parts, or some with none, so
/// it stays where it was built.
#[cfg(feature = "script-event")]
pub fn platform_part(
    p: &fo4_play::elevator::Platform,
    d: &PlatformInstance,
) -> (Option<usize>, bool) {
    if d.bones.is_empty() {
        return (part_of(p, &d.chain, d.nearest_part), false);
    }
    let parts: Vec<Option<usize>> = d
        .bones
        .iter()
        .map(|b| part_of(p, b, d.nearest_part))
        .collect();
    if parts.windows(2).all(|w| w[0] == w[1]) {
        (parts.first().copied().flatten(), false)
    } else {
        (None, true)
    }
}

/// The instances of `gpu` drawn from a model shape of a reference `named`
/// names, with the node chains the build kept (`BuildOptions::chains`).
pub fn platform_instances(
    build: &fo4_render::draw::Build,
    gpu: &GpuScene,
    named: &[fo4_plugin::FormKey],
) -> Vec<PlatformInstance> {
    use fo4_scene::timeline::norm;
    let named: Vec<fo4_plugin::FormKey> = named.iter().map(norm).collect();
    let refs: BTreeMap<u32, fo4_plugin::FormKey> = build
        .instances
        .iter()
        .map(|i| (i.index, norm(&i.reference)))
        .collect();
    let chains: BTreeMap<usize, &fo4_render::draw::DrawChain> =
        build.chains.iter().map(|c| (c.draw, c)).collect();
    let mut out = Vec::new();
    for (k, di) in gpu.draws.iter().enumerate() {
        let (Some(c), Some(i)) = (chains.get(di), gpu.instances.get(k)) else {
            continue;
        };
        let Some(r) = refs.get(&i.tag).filter(|r| named.contains(r)) else {
            continue;
        };
        let Some(d) = build.list.draws.get(*di) else {
            continue;
        };
        out.push(PlatformInstance {
            instance: k,
            reference: r.clone(),
            model: String::from_utf8_lossy(&c.model)
                .replace('\\', "/")
                .to_ascii_lowercase(),
            chain: c.blocks.clone(),
            bones: c.bones.clone(),
            world: d.world,
            nearest_part: false,
        });
    }
    out
}

/// One drawn instance of a held door's model (`--draw-held-doors`,
/// `play_door_drawn_as_held_v1`): its world transform as built (the model
/// as stored: closed) and, when the model has a sequence named Open whose
/// last key poses the draw's chain, its world transform so posed (open).
#[derive(Debug, Clone, PartialEq)]
pub struct DoorInstance {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    /// The placed door (normalised key).
    pub reference: fo4_plugin::FormKey,
    pub closed: fo4_scene::transform::Transform,
    pub open: Option<fo4_scene::transform::Transform>,
}

/// The instances of `gpu` converted from the draws `doors` lists (draw
/// index, door, open world transform; `crate::load::Loaded::doors`).
pub fn door_instances(
    build: &fo4_render::draw::Build,
    gpu: &GpuScene,
    doors: &[(
        usize,
        fo4_plugin::FormKey,
        Option<fo4_scene::transform::Transform>,
    )],
) -> Vec<DoorInstance> {
    let by_draw: BTreeMap<usize, usize> =
        gpu.draws.iter().enumerate().map(|(k, d)| (*d, k)).collect();
    doors
        .iter()
        .filter_map(|(draw, reference, open)| {
            let instance = *by_draw.get(draw)?;
            let d = build.list.draws.get(*draw)?;
            Some(DoorInstance {
                instance,
                reference: fo4_scene::timeline::norm(reference),
                closed: d.world,
                open: *open,
            })
        })
        .collect()
}

/// A held door's skinned draw that the scripted play window draws with its
/// mesh skinned at rest while the held doors' reading holds the door and
/// posed by its sequence named Open once it let it go
/// (`play_door_skin_posed_v1`, `--play-door-skin-posed`).
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub struct DoorSkinInstance {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    /// Index into `GpuScene::meshes` (the mesh the instance draws).
    pub mesh: usize,
    /// The placed door (normalised key).
    pub reference: fo4_plugin::FormKey,
    pub shape: fo4_scene::actor::pose::SkinnedShape,
    pub rest: Vec<fo4_scene::actor::pose::Affine>,
    pub open: Vec<fo4_scene::actor::pose::Affine>,
}

/// The skinned door draws of `doors` (`crate::load::Loaded::door_skins`)
/// with the mesh each draws in `gpu`.
pub fn door_skin_instances(
    build: &fo4_render::draw::Build,
    gpu: &GpuScene,
    doors: &[crate::load::DoorSkinDraw],
) -> Vec<DoorSkinInstance> {
    let by_draw: BTreeMap<usize, usize> =
        gpu.draws.iter().enumerate().map(|(k, d)| (*d, k)).collect();
    doors
        .iter()
        .filter_map(|s| {
            let instance = *by_draw.get(&s.draw)?;
            let d = build.list.draws.get(s.draw)?;
            let mesh = *gpu.draw_meshes.get(&d.mesh)?;
            Some(DoorSkinInstance {
                instance,
                mesh,
                reference: s.reference.clone(),
                shape: s.shape.clone(),
                rest: s.rest.clone(),
                open: s.open.clone(),
            })
        })
        .collect()
}

/// A door's skinned mesh posed open: each vertex skinned by the open
/// matrices, each normal turned by the blend of its bones' turns from rest
/// to open (`play_door_skin_posed_v1`). The normals given are the mesh's
/// at rest, in the same order as the skin's vertices.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn door_open_mesh(
    shape: &fo4_scene::actor::pose::SkinnedShape,
    rest: &[fo4_scene::actor::pose::Affine],
    open: &[fo4_scene::actor::pose::Affine],
    normals: Option<&[[f32; 3]]>,
) -> (Vec<[f32; 3]>, Option<Vec<[f32; 3]>>) {
    let mut at = Vec::new();
    shape.positions(open, &mut at);
    let positions = at.iter().map(|v| v.map(|x| x as f32)).collect();
    // Each bone's turn from rest to open: open rows times rest rows
    // transposed (rotations; the scale cancels for a normal).
    let turns: Vec<[[f64; 3]; 3]> = rest
        .iter()
        .zip(open)
        .map(|(r, o)| {
            std::array::from_fn(|i| {
                std::array::from_fn(|j| (0..3).map(|k| o.rows[i][k] * r.rows[j][k]).sum())
            })
        })
        .collect();
    let normals = normals.map(|ns| {
        ns.iter()
            .zip(&shape.vertices)
            .map(|(n, v)| {
                let mut acc = [0f64; 3];
                for (w, bone) in v.weights.iter().zip(v.bones) {
                    let Some(t) = turns.get(usize::from(bone)).filter(|_| *w != 0.) else {
                        continue;
                    };
                    for (i, a) in acc.iter_mut().enumerate() {
                        *a +=
                            f64::from(*w) * (0..3).map(|k| t[i][k] * f64::from(n[k])).sum::<f64>();
                    }
                }
                let len = acc.iter().map(|x| x * x).sum::<f64>().sqrt();
                if len > 0.0 {
                    acc.map(|x| (x / len) as f32)
                } else {
                    *n
                }
            })
            .collect()
    });
    (positions, normals)
}

/// A named platform's skinned draw that the scripted play window skins
/// again with each bone moved by its part (`--draw-platform-skins`,
/// `play_platform_skin_follows_parts_v1`).
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub struct SkinInstance {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    /// Index into `GpuScene::meshes` (the mesh the instance draws).
    pub mesh: usize,
    pub shape: fo4_scene::actor::pose::SkinnedShape,
    /// Each bone's matrix at rest, as the build skinned the mesh.
    pub rest: Vec<fo4_scene::actor::pose::Affine>,
}

/// The instances of `gpu` converted from the draws `skins` lists
/// (`crate::load::Loaded::skins`), with the mesh each draws.
pub fn skin_instances(
    build: &fo4_render::draw::Build,
    gpu: &GpuScene,
    skins: &[crate::load::SkinDraw],
) -> Vec<SkinInstance> {
    let by_draw: BTreeMap<usize, usize> =
        gpu.draws.iter().enumerate().map(|(k, d)| (*d, k)).collect();
    skins
        .iter()
        .filter_map(|s| {
            let instance = *by_draw.get(&s.draw)?;
            let d = build.list.draws.get(s.draw)?;
            let mesh = *gpu.draw_meshes.get(&d.mesh)?;
            Some(SkinInstance {
                instance,
                mesh,
                shape: s.shape.clone(),
                rest: s.rest.clone(),
            })
        })
        .collect()
}

/// The bones' matrices that skin a named platform's draw where its parts
/// stand (`play_platform_skin_follows_parts_v1`): each bone's matrix at
/// rest after the motion of the part its chain goes with
/// (`fo4_play::elevator::Platform::part_of`), carried into the draw's model
/// space by its world transform `world` (a bone under no part keeps its
/// rest matrix). `None` when no bone goes with a part.
#[cfg(feature = "script-event")]
pub fn skin_matrices(
    p: &fo4_play::elevator::Platform,
    d: &PlatformInstance,
    rest: &[fo4_scene::actor::pose::Affine],
) -> Option<Vec<fo4_scene::actor::pose::Affine>> {
    use fo4_scene::actor::pose::Affine;
    let affine = |t: fo4_scene::transform::Transform| Affine {
        rows: std::array::from_fn(|i| std::array::from_fn(|j| t.rotation[j][i])),
        translation: t.translation,
        scale: t.scale,
    };
    let inverse = fo4_scene::leaf::inverse(d.world);
    let mut any = false;
    let out = d
        .bones
        .iter()
        .zip(rest)
        .map(|(chain, m)| match part_of(p, chain, d.nearest_part) {
            Some(k) => {
                any = true;
                let moved = inverse
                    .compose(fo4_play::elevator::transform(&p.parts[k].motion))
                    .compose(d.world);
                affine(moved).compose(m)
            }
            None => *m,
        })
        .collect();
    any.then_some(out)
}

/// One drawn instance of a static's model that its leaf turns
/// (`--draw-static-leaves`, `play_static_leaf_two_pose_v1`): its world
/// transform as built (the leaf stored) and with the leaf at its keyed pose,
/// the world-axis box of the static's object bounds, and the mean of the
/// static's turned vertices under each pose.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafInstance {
    /// Index into `GpuScene::instances`.
    pub instance: usize,
    /// The placed static (normalised key).
    pub reference: fo4_plugin::FormKey,
    pub stored: fo4_scene::transform::Transform,
    pub keyed: fo4_scene::transform::Transform,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub stored_at: [f64; 3],
    pub keyed_at: [f64; 3],
}

/// The pose a leaf is drawn in ([`LeafInstance::pose`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafPose {
    /// As stored: no box meets the static.
    Stored,
    /// The pose nearer the boxes that meet the static, while one stands.
    Holding { keyed: bool },
    /// The other pose, once none of them stands.
    Let { keyed: bool },
}

impl LeafPose {
    /// Whether the leaf is drawn at its keyed pose.
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub fn keyed(self) -> bool {
        matches!(
            self,
            LeafPose::Holding { keyed: true } | LeafPose::Let { keyed: true }
        )
    }
}

impl LeafInstance {
    /// Whether a box of world-axis bounds `min`..`max` meets the static's.
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub fn meets(&self, min: [f64; 3], max: [f64; 3]) -> bool {
        (0..3).all(|a| min[a] <= self.max[a] && max[a] >= self.min[a])
    }

    /// The pose under the boxes (world-axis bounds, standing) that meet
    /// the static (`play_static_leaf_two_pose_v1`): none, as stored; else
    /// the pose whose turned vertices' mean lies nearer the boxes' centres'
    /// mean while one stands, the other once none stands.
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub fn pose(&self, boxes: &[([f64; 3], [f64; 3], bool)]) -> LeafPose {
        let met: Vec<&([f64; 3], [f64; 3], bool)> =
            boxes.iter().filter(|b| self.meets(b.0, b.1)).collect();
        if met.is_empty() {
            return LeafPose::Stored;
        }
        let centre: [f64; 3] = std::array::from_fn(|i| {
            met.iter().map(|b| (b.0[i] + b.1[i]) / 2.0).sum::<f64>() / met.len() as f64
        });
        let d = |p: [f64; 3]| (0..3).map(|i| (p[i] - centre[i]).powi(2)).sum::<f64>();
        let holding_keyed = d(self.keyed_at) < d(self.stored_at);
        if met.iter().any(|b| b.2) {
            LeafPose::Holding {
                keyed: holding_keyed,
            }
        } else {
            LeafPose::Let {
                keyed: !holding_keyed,
            }
        }
    }
}

/// The instances of `gpu` converted from the draws `leaves` lists
/// (`crate::load::Loaded::leaves`).
pub fn leaf_instances(
    build: &fo4_render::draw::Build,
    gpu: &GpuScene,
    leaves: &[crate::load::LeafDraw],
) -> Vec<LeafInstance> {
    let by_draw: BTreeMap<usize, usize> =
        gpu.draws.iter().enumerate().map(|(k, d)| (*d, k)).collect();
    leaves
        .iter()
        .filter_map(|l| {
            let instance = *by_draw.get(&l.draw)?;
            let d = build.list.draws.get(l.draw)?;
            Some(LeafInstance {
                instance,
                reference: fo4_scene::timeline::norm(&l.reference),
                stored: d.world,
                keyed: l.keyed,
                min: l.min,
                max: l.max,
                stored_at: l.stored_at,
                keyed_at: l.keyed_at,
            })
        })
        .collect()
}

/// The instances of `gpu` converted from the draws `draws` lists
/// (`crate::load::Loaded::terrain`), in instance order.
pub fn terrain_instances(gpu: &GpuScene, draws: &[usize]) -> Vec<usize> {
    let wanted: std::collections::BTreeSet<usize> = draws.iter().copied().collect();
    gpu.draws
        .iter()
        .enumerate()
        .filter(|(_, d)| wanted.contains(d))
        .map(|(k, _)| k)
        .collect()
}

/// `play_ride_terrain_cut_v1` (`--draw-ride-cuts-terrain`): the horizontal
/// box (`[x0, y0, x1, y1]`, world axes) of the named platforms' moving parts
/// the walker stands on now ([`fo4_play::elevator::PartMotion::carries`]),
/// each part's collision box where it stands
/// ([`fo4_play::elevator::PartMotion::box_now`]); `None` when it stands on
/// none (or the part holds no collision).
#[cfg(feature = "script-event")]
pub fn ride_cut(platforms: &[fo4_play::elevator::Platform]) -> Option<[f64; 4]> {
    let mut out: Option<[f64; 4]> = None;
    for part in platforms.iter().flat_map(|p| &p.parts) {
        if !part.carries {
            continue;
        }
        let Some((lo, hi)) = part.box_now() else {
            continue;
        };
        out = Some(match out {
            None => [lo[0], lo[1], hi[0], hi[1]],
            Some(b) => [
                b[0].min(lo[0]),
                b[1].min(lo[1]),
                b[2].max(hi[0]),
                b[3].max(hi[1]),
            ],
        });
    }
    out
}

/// `play_ride_terrain_cut_v1`: the triangles of `indices` (over
/// `positions`, world axes: the terrain's draws are not moved) kept in the
/// drawing under the cut box `cut` (`[x0, y0, x1, y1]`, [`ride_cut`]): those
/// whose horizontal extent (the box of their three corners' x and y) does
/// not meet it, a shared edge or corner counting as meeting. Every triangle
/// with `None`; a trailing part short of a triangle is dropped.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn terrain_kept(positions: &[[f32; 3]], indices: &[u16], cut: Option<[f64; 4]>) -> Vec<u16> {
    let triangles = indices.as_chunks::<3>().0;
    let Some(c) = cut else {
        return triangles.iter().flatten().copied().collect();
    };
    triangles
        .iter()
        .filter(|t| {
            let corners: Vec<[f64; 3]> = t
                .iter()
                .filter_map(|i| positions.get(usize::from(*i)))
                .map(|p| p.map(f64::from))
                .collect();
            if corners.len() < 3 {
                // A triangle naming a vertex the mesh lacks is not drawn
                // by the GPU either; keep it as it was.
                return true;
            }
            let lo = |k: usize| corners.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let hi = |k: usize| {
                corners
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            let meets = lo(0) <= c[2] && hi(0) >= c[0] && lo(1) <= c[3] && hi(1) >= c[1];
            !meets
        })
        .flatten()
        .copied()
        .collect()
}

#[derive(Default)]
pub struct GpuScene {
    /// `--draw-water`: each drawn water square's grid and height; the
    /// window tints the frame while the eye stands below the surface of
    /// the square it is in (`fo4_render::terrain::water_above_eye`).
    pub water: Vec<([i32; 2], f64)>,
    pub meshes: Vec<GpuMesh>,
    /// For each draw-list mesh that was converted, its index in `meshes`.
    pub draw_meshes: BTreeMap<usize, usize>,
    pub textures: Vec<GpuTexture>,
    pub surfaces: Vec<Surface>,
    pub instances: Vec<Instance>,
    /// Surfaces the game clock drives (empty without a build time).
    pub animated: Vec<Animated>,
    /// Instances the game clock moves (empty without a build time and the
    /// clock's transform switches).
    pub moving: Vec<Moving>,
    /// For each instance, the draw-list draw it was converted from.
    pub draws: Vec<usize>,
    /// The scripted play window's named platforms (`--play-input` with
    /// `--play-elevator`): the instances of their models' shapes, each to
    /// be drawn where its part's collision stands ([`platform_instances`];
    /// empty otherwise).
    pub platforms: Vec<PlatformInstance>,
    /// The scripted play window's held doors (`--draw-held-doors`): the
    /// instances of their models' shapes ([`door_instances`]; empty
    /// otherwise).
    pub doors: Vec<DoorInstance>,
    /// The scripted play window's held doors' skinned draws
    /// (`--play-door-skin-posed`; [`door_skin_instances`]; empty
    /// otherwise).
    pub door_skins: Vec<DoorSkinInstance>,
    /// The scripted play window's static leaves (`--draw-static-leaves`):
    /// the instances their leaves turn ([`leaf_instances`]; empty
    /// otherwise).
    pub leaves: Vec<LeafInstance>,
    /// The scripted play window's terrain with `--draw-ride-cuts-terrain`
    /// (`play_ride_terrain_cut_v1`): the instances of the terrain's draws
    /// ([`terrain_instances`]; empty otherwise).
    pub terrain: Vec<usize>,
    /// The scripted play window's named platforms' skinned draws whose
    /// bones go with several parts (`--draw-platform-skins`;
    /// [`skin_instances`]; empty otherwise).
    pub skins: Vec<SkinInstance>,
    /// The frame's light (`fo4_scene::light`) as the surface shader reads
    /// it ([`light_words`]); `None` without the light switches.
    pub light: Option<GpuLight>,
    /// The scripted play window with `--exposure-eye`: the exposure
    /// measured per view ([`ViewExposure`]); `None` otherwise.
    pub view_exposure: Option<ViewExposure>,
    /// A play cast: each drawn actor's tag, reference and place (empty
    /// otherwise).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_places: Vec<CastPlace>,
    /// A play cast drawn with `--draw-cast-on-platforms`.
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_ride: bool,
    /// With it, `--draw-cast-keeps-its-part`: each actor rides the part it
    /// stands on ([`stand_on_platform_part`]).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_keep: bool,
    /// A play cast drawn with `--draw-cast-keeps-clear`
    /// (`play_cast_kept_clear_of_walker_v1`): an actor whose drawn body
    /// at the eye's height comes within [`cast_clear_circle`]'s reach of
    /// the eye is drawn moved out of it ([`ease_cast_clear`]).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_clear: bool,
    /// A play cast drawn with `--draw-cast-walk-ground`
    /// (`play_cast_walk_on_ground_v1`).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_walk_ground: bool,
    /// A play cast: the space of the cell it was built for (the cell's
    /// worldspace, or the interior cell itself); only the named platforms
    /// placed in it are stood on ([`stand_on_platform_part`]).
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub cast_space: Option<fo4_plugin::FormKey>,
    /// The play window's loads: each texture's content key
    /// (`crate::stream::texture_key`), so that its upload takes the GPU
    /// image of a texture already drawn with the same content (empty
    /// otherwise: every texture uploaded).
    pub texture_keys: Vec<crate::stream::AssetKey>,
}

/// One actor of a play cast: the instance tag its draws carry, its
/// reference and its place in the run (`play_cast_stands_on_platform_v1`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub struct CastPlace {
    pub tag: u32,
    pub reference: fo4_plugin::FormKey,
    pub place: [f64; 3],
    /// Its drawn body's horizontal extent by height ([`cast_body`]).
    pub body: CastBody,
    /// With `--draw-cast-settles`: whether it may be stood on the ground
    /// under its place ([`settle_z`]): standing (not seated or lying) at a
    /// place the run took from its stored placement or a package's
    /// location, not one a MoveTo or the caller put it at exactly.
    pub settle: bool,
}

/// Units above an actor's place from which [`settle_z`] looks down for
/// ground (`play_cast_settles_on_ground_v1`, an assumption).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const SETTLE_UP: f64 = 32.0;
/// Units below an actor's place within which [`settle_z`] takes ground
/// (`play_cast_settles_on_ground_v1`, an assumption).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const SETTLE_DOWN: f64 = 64.0;
/// Least upward part of the ground's normal [`settle_z`] stands an actor
/// on (60 degrees of slope; an assumption).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const SETTLE_MIN_UP: f64 = 0.5;

/// Whether a run's place source is one [`CastPlace::settle`] allows: the
/// stored placement or a package's location (`--draw-cast-settles`).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn settles_from(source: &str, standing: bool) -> bool {
    standing
        && (source == "world_actor_placed_position_v1" || source == "pack_location_destination_v1")
}

/// The height an actor at `place` is drawn standing at with
/// `--draw-cast-settles` (`play_cast_settles_on_ground_v1`): `hit` is the
/// highest surface of the walking world at or below `place` raised by
/// [`SETTLE_UP`] on the vertical line through it (its height and the
/// upward part of its normal). Ground within [`SETTLE_UP`] above or
/// [`SETTLE_DOWN`] below the place and no steeper than [`SETTLE_MIN_UP`]
/// gives its height; anything else keeps the place's (`None`).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn settle_z(place: [f64; 3], hit: Option<(f64, f64)>) -> Option<f64> {
    let (z, up) = hit?;
    let d = z - place[2];
    ((-SETTLE_DOWN..=SETTLE_UP + 1e-9).contains(&d) && up >= SETTLE_MIN_UP && z.is_finite())
        .then_some(z)
}

/// Where a play cast's instance is drawn while its actor walks
/// (`--timeline-walk`, `timeline_move_walks_navmesh_v1`): the instance
/// spawned at `base` with `rotation` for an actor standing at `place` (game
/// units) is moved so that `place` lands on `at` and turned about it by
/// `turn` radians of placement rotation about Z (a turn from the facing the
/// cast gave to the way's, `timeline_actor_faces_way_v1`). A placement's
/// rotation about Z turns a model clockwise seen from above, Bevy's about
/// +Y counter-clockwise (`coords`): the turn is about Bevy +Y by `-turn`.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn walk_transform(
    place: [f64; 3],
    base: Vec3,
    rotation: Quat,
    at: [f64; 3],
    turn: f64,
) -> (Vec3, Quat) {
    let v = |p: [f64; 3]| {
        let b = coords::game_to_bevy(p);
        Vec3::new(b[0] as f32, b[1] as f32, b[2] as f32)
    };
    let (pb, ab) = (v(place), v(at));
    let q = Quat::from_rotation_y(-(turn as f32));
    (ab + q * (base - pb), q * rotation)
}

/// Height of one slice of a [`CastBody`], in game units.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const BODY_SLICE: f64 = 8.0;

/// An actor's drawn body as the play window keeps it clear of the eye
/// (`play_cast_kept_clear_of_walker_v1`): for each [`BODY_SLICE`] of
/// height above its place (the slice's index, `floor(dz / BODY_SLICE)`),
/// the horizontal box, in game X and Y relative to its place, of the
/// vertices of its draws that lie in it. Empty when it draws nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CastBody {
    pub slices: BTreeMap<i32, [f64; 4]>,
}

impl CastBody {
    /// Adds a vertex at `p` (game X, Y, Z relative to the place).
    pub fn add(&mut self, p: [f64; 3]) {
        if !p.iter().all(|v| v.is_finite()) {
            return;
        }
        let k = (p[2] / BODY_SLICE).floor().clamp(-4096.0, 4096.0) as i32;
        let b = self.slices.entry(k).or_insert([p[0], p[1], p[0], p[1]]);
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }

    /// The horizontal box (min X, min Y, max X, max Y relative to the
    /// place) of the slices that overlap `low..high` of height above the
    /// place; `None` when none does.
    pub fn band(&self, low: f64, high: f64) -> Option<[f64; 4]> {
        let from = (low / BODY_SLICE).floor().clamp(-4096.0, 4096.0) as i32;
        let to = (high / BODY_SLICE).floor().clamp(-4096.0, 4096.0) as i32;
        self.slices
            .range(from..=to)
            .map(|(_, b)| *b)
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
    }
}

/// The drawn body of the actor whose draws carry `tag` in `scene`, its
/// vertices taken to game coordinates by each instance's transform and
/// made relative to `place` ([`CastBody`]).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn cast_body(scene: &GpuScene, tag: u32, place: [f64; 3]) -> CastBody {
    let mut body = CastBody::default();
    for i in scene.instances.iter().filter(|i| i.tag == tag) {
        let Some(mesh) = scene.meshes.get(i.mesh) else {
            continue;
        };
        for v in &mesh.positions {
            let w = i.translation + i.rotation * (i.scale * Vec3::from_array(*v));
            // Bevy (x, y, z) is game (x, -z, y) (`coords`).
            body.add([
                f64::from(w.x) - place[0],
                -f64::from(w.z) - place[1],
                f64::from(w.y) - place[2],
            ]);
        }
    }
    body
}

/// Half the height of the band of an actor's body kept clear of the eye
/// ([`cast_clear_target`]), in game units.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const EYE_BAND: f64 = 24.0;

/// `play_cast_kept_clear_of_walker_v1` (`--draw-cast-keeps-clear`): the
/// circle, in game X and Y, the eye must stay out of for an actor drawn at
/// `place` (with its feet drawn `dz` above it) and `body`: the centre and
/// radius of the box of its body's slices within [`EYE_BAND`] of the eye's
/// height, widened by the walk's capsule radius (`walk_capsule_radius_v1`'s
/// placeholder). `None` when no slice lies at the eye's height. An actor
/// that draws nothing (an empty body) has the circle of its place: two
/// capsule radii, within a capsule's height of the eye's feet.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn cast_clear_circle(
    place: [f64; 3],
    dz: f64,
    body: &CastBody,
    eye: [f64; 3],
) -> Option<([f64; 2], f64)> {
    let p = fo4_walk::Params::PROVISIONAL;
    if body.slices.is_empty() {
        let feet = eye[2] - p.eye_height;
        return ((place[2] + dz - feet).abs() < p.height)
            .then_some(([place[0], place[1]], 2.0 * p.radius));
    }
    let h = eye[2] - (place[2] + dz);
    let b = body.band(h - EYE_BAND, h + EYE_BAND)?;
    let c = [
        place[0] + (b[0] + b[2]) / 2.0,
        place[1] + (b[1] + b[3]) / 2.0,
    ];
    let r = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0;
    Some((c, r + p.radius))
}

/// Most degrees a second an actor drawn clear of the eye is carried round
/// it ([`ease_cast_clear`]); viewer policy.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const CLEAR_TURN_DEGREES: f64 = 180.0;
/// Most units a second an actor drawn clear of the eye comes nearer it or
/// moves away beyond its circle ([`ease_cast_clear`]); viewer policy.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const CLEAR_SPEED: f64 = 120.0;

/// One frame of an actor drawn clear of the eye
/// (`play_cast_kept_clear_of_walker_v1`): from `shown`, the offset of the
/// frame before (game X and Y, added to the place), towards the offset
/// that puts the circle's centre `centre` (from [`cast_clear_circle`], the
/// unmoved centre) just out of `radius` of the eye, straight away from it,
/// or no offset when the eye is out of it already (`circle` `None`: no
/// offset). The centre moves round the eye at most [`CLEAR_TURN_DEGREES`]
/// a second and nearer or farther at most [`CLEAR_SPEED`] a second over
/// `dt` seconds, never inside the radius: so it never passes through the
/// eye nor jumps to its other side.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn ease_cast_clear(
    shown: [f64; 2],
    circle: Option<([f64; 2], f64)>,
    eye: [f64; 2],
    dt: f64,
) -> [f64; 2] {
    let Some((centre, radius)) = circle else {
        // Nothing at the eye's height: back towards the place.
        let d = shown[0].hypot(shown[1]);
        let step = CLEAR_SPEED * dt.max(0.0);
        if d <= step || d < 1e-9 {
            return [0.0; 2];
        }
        return [shown[0] * (1.0 - step / d), shown[1] * (1.0 - step / d)];
    };
    let rel = |o: [f64; 2]| [centre[0] + o[0] - eye[0], centre[1] + o[1] - eye[1]];
    // The target: unmoved when clear, else straight away out to the radius.
    let unmoved = rel([0.0; 2]);
    let du = unmoved[0].hypot(unmoved[1]);
    let target = if du >= radius {
        [0.0; 2]
    } else if du > 1e-6 {
        [
            unmoved[0] / du * (radius - du),
            unmoved[1] / du * (radius - du),
        ]
    } else {
        [radius, 0.0]
    };
    let (a, b) = (rel(shown), rel(target));
    let (ra, rb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
    if ra < 1e-6 {
        // Shown on the eye (the frame the actor first comes in): out to
        // the radius at once, along the target's side.
        let (ux, uy) = if rb > 1e-6 {
            (b[0] / rb, b[1] / rb)
        } else {
            (1.0, 0.0)
        };
        let r = radius;
        return [eye[0] + ux * r - centre[0], eye[1] + uy * r - centre[1]];
    }
    let dt = dt.max(0.0);
    let (ta, tb) = (a[1].atan2(a[0]), b[1].atan2(b[0]));
    let mut turn = tb - ta;
    while turn > std::f64::consts::PI {
        turn -= std::f64::consts::TAU;
    }
    while turn < -std::f64::consts::PI {
        turn += std::f64::consts::TAU;
    }
    let most = CLEAR_TURN_DEGREES.to_radians() * dt;
    let th = ta + turn.clamp(-most, most);
    let step = CLEAR_SPEED * dt;
    // The target is never inside the radius: neither is the step.
    let r = (ra + (rb - ra).clamp(-step, step)).max(radius);
    [
        eye[0] + th.cos() * r - centre[0],
        eye[1] + th.sin() * r - centre[1],
    ]
}

/// Where an actor at `place` whose feet were drawn at height `was` the
/// frame before stands (`play_cast_stands_on_platform_v1`): the highest top
/// under its x and y of the named platforms' parts' boxes where they stand
/// now that lies no higher than `reach` above `was`; `None` (its place)
/// when no such part is under it.
#[cfg(all(test, feature = "script-event"))]
pub fn stand_on_platforms(
    platforms: &[fo4_play::elevator::Platform],
    place: [f64; 3],
    was: f64,
    reach: f64,
) -> Option<f64> {
    stand_on_platform_part(platforms, None, place, was, reach, None).map(|(z, _)| z)
}

/// A named platform's part: its platform's reference and the part's index
/// among [`fo4_play::elevator::Platform::parts`].
#[cfg(feature = "script-event")]
pub type PartKey = (fo4_plugin::FormKey, usize);

/// The top of `part`'s box where it stands now, when its x and y span
/// holds `place`'s.
#[cfg(feature = "script-event")]
fn part_top_under(part: &fo4_play::elevator::PartMotion, place: [f64; 3]) -> Option<f64> {
    let (lo, hi) = part.stored?;
    let (mut a, mut b) = ([f64::MAX; 3], [f64::MIN; 3]);
    for k in 0..8 {
        let c = [
            if k & 1 == 0 { lo[0] } else { hi[0] },
            if k & 2 == 0 { lo[1] } else { hi[1] },
            if k & 4 == 0 { lo[2] } else { hi[2] },
        ];
        let m = part.motion.apply(c);
        for i in 0..3 {
            a[i] = a[i].min(m[i]);
            b[i] = b[i].max(m[i]);
        }
    }
    let over = place[0] >= a[0] && place[0] <= b[0] && place[1] >= a[1] && place[1] <= b[1];
    over.then_some(b[2])
}

/// The named platforms' parts whose box spans `place`'s x and y, each as
/// `REFERENCE#INDEX top Z`, for the window's log (a report).
#[cfg(feature = "script-event")]
pub fn parts_under(
    platforms: &[fo4_play::elevator::Platform],
    space: Option<&fo4_plugin::FormKey>,
    place: [f64; 3],
) -> String {
    let mut out = Vec::new();
    for p in platforms.iter().filter(|p| in_space(p, space)) {
        for (k, part) in p.parts.iter().enumerate() {
            if let Some(top) = part_top_under(part, place) {
                out.push(format!(
                    "{}#{k} top {top:.1}",
                    fo4_scene::timeline::key_text(&p.reference)
                ));
            }
        }
    }
    if out.is_empty() {
        "none".into()
    } else {
        out.join(", ")
    }
}

/// Whether a named platform is placed in `space` (`None`: any space).
/// Interior cells' coordinates overlap, so a platform of another space
/// may lie under an actor's x and y (the vault's exit lift under the
/// first lift's deck crowd).
#[cfg(feature = "script-event")]
fn in_space(p: &fo4_play::elevator::Platform, space: Option<&fo4_plugin::FormKey>) -> bool {
    space.is_none_or(|s| fo4_scene::timeline::norm(s) == fo4_scene::timeline::norm(&p.space))
}

/// Where an actor stands (`play_cast_stands_on_platform_v1`, as
/// `stand_on_platforms` says) with the part it stands on; with `kept` (the part
/// it stood on the frame before, `play_cast_keeps_its_part_v1`) that part's
/// top wherever it went while it is still under the actor's x and y, the
/// others not looked at; once it is not under it, as without. With
/// `space`, only the platforms placed in it are looked at.
#[cfg(feature = "script-event")]
pub fn stand_on_platform_part(
    platforms: &[fo4_play::elevator::Platform],
    space: Option<&fo4_plugin::FormKey>,
    place: [f64; 3],
    was: f64,
    reach: f64,
    kept: Option<&PartKey>,
) -> Option<(f64, PartKey)> {
    if let Some((reference, k)) = kept {
        let top = platforms
            .iter()
            .filter(|p| &p.reference == reference && in_space(p, space))
            .find_map(|p| p.parts.get(*k).and_then(|part| part_top_under(part, place)));
        if let Some(top) = top {
            return Some((top, (reference.clone(), *k)));
        }
    }
    let mut best: Option<(f64, &fo4_plugin::FormKey, usize)> = None;
    for p in platforms.iter().filter(|p| in_space(p, space)) {
        for (k, part) in p.parts.iter().enumerate() {
            let Some(top) = part_top_under(part, place) else {
                continue;
            };
            if top <= was + reach && best.is_none_or(|t| top > t.0) {
                best = Some((top, &p.reference, k));
            }
        }
    }
    best.map(|(z, r, k)| (z, (r.clone(), k)))
}

/// A frame's light for the surface shader: the storage buffer's values and
/// whether a sky fills the background.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuLight {
    pub words: Vec<f32>,
    pub sky: bool,
}

/// Row 14 of [`light_words`]: the exposure's scale, white, and flags (bit 0
/// scale, bit 1 white, bit 2 cinematic and tint) as a float.
pub fn exposure_row(x: &fo4_scene::light::Exposure) -> [f32; 4] {
    let flags = u8::from(x.scale.is_some())
        | u8::from(x.white.is_some()) << 1
        | u8::from(x.cinematic.is_some() || x.tint.is_some()) << 2;
    [
        x.scale.unwrap_or(1.),
        x.white.unwrap_or(1.),
        f32::from(flags),
        0.,
    ]
}

/// The scripted play window's exposure measured per view
/// (`frame_exposure_seen_light_v1` under `--exposure-eye`, a viewer
/// policy): the loaded cell's light, its points' grid, a sample of its lit
/// triangles kept at the load, and the light buffer's values, whose row 14
/// each measure rewrites.
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub struct ViewExposure {
    pub light: fo4_scene::light::Light,
    pub grid: Option<fo4_scene::light::Grid>,
    /// The lit draws' triangles the exposure is measured on.
    pub triangles: Seen,
    pub words: Vec<f32>,
    /// The eye, the unit view direction and the wall clock of the last
    /// measure.
    pub last: Option<([f64; 3], [f64; 3], std::time::Instant)>,
    pub measures: u64,
    /// With [`Seen::Faces`] in the window: the depth test of the last view
    /// asked for, on a thread of its own ([`ViewExposure::step`]).
    pub pending: Option<Pending>,
    /// With [`Seen::Faces`]: the draw of each face (`fo4_render::lit_face_draws`),
    /// empty when not known (every face then measured as loaded).
    pub face_draws: std::sync::Arc<Vec<u32>>,
    /// What the window draws apart from the load ([`DrawnNow`]): the faces
    /// of hidden draws left out, those of moved draws measured where they
    /// are drawn (viewer policy: the light is measured on what is drawn).
    pub drawn: std::sync::Arc<DrawnNow>,
    /// The drawn state changed since the last measure was asked for.
    pub drawn_changed: bool,
}

/// The draws the scripted play window draws apart from its load, by their
/// index in the load's draw list: hidden (the live world's absent
/// references, a door not held, a draw with no instance), or moved (the
/// live world's moves, the named platforms' parts, the doors and leaves
/// posed), each by the motion from where it was loaded to where it is
/// drawn, three rows of a game-axes affine map, or given anew (a skinned
/// shape skinned again).
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub struct DrawnNow {
    pub hidden: std::collections::BTreeSet<u32>,
    pub moved: std::collections::BTreeMap<u32, [[f64; 4]; 3]>,
    /// Draws whose mesh the window replaced (a named platform's skinned
    /// shape skinned again): their faces as drawn, world axes.
    pub replaced: std::collections::BTreeMap<u32, std::sync::Arc<Vec<[[f32; 3]; 3]>>>,
}

#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
impl DrawnNow {
    /// Whether every draw is drawn as loaded.
    pub fn as_loaded(&self) -> bool {
        self.hidden.is_empty() && self.moved.is_empty() && self.replaced.is_empty()
    }

    /// What the eye sees of `faces` (`fo4_render::seen_visible_of`) as the
    /// window draws them: the faces of hidden draws left out, those of
    /// moved draws given again where they are drawn. `draws` is each
    /// face's draw; with none known every face is measured as loaded.
    pub fn seen(
        &self,
        faces: &[[[f32; 3]; 3]],
        draws: &[u32],
        camera: &fo4_scene::camera::Camera,
        grid: [u32; 2],
    ) -> Vec<([f64; 3], [f64; 3])> {
        if self.as_loaded() || draws.len() != faces.len() {
            return fo4_render::seen_visible(faces, camera, grid);
        }
        let keep = |fi: usize| {
            let d = draws[fi];
            !self.hidden.contains(&d)
                && !self.moved.contains_key(&d)
                && !self.replaced.contains_key(&d)
        };
        let mut extra = Vec::new();
        for (d, f) in &self.replaced {
            if !self.hidden.contains(d) {
                extra.extend_from_slice(f);
            }
        }
        if !self.moved.is_empty() {
            for (f, d) in faces.iter().zip(draws) {
                if let Some(m) = self.moved.get(d) {
                    extra.push(f.map(|p| {
                        std::array::from_fn(|r| {
                            (m[r][0] * f64::from(p[0])
                                + m[r][1] * f64::from(p[1])
                                + m[r][2] * f64::from(p[2])
                                + m[r][3]) as f32
                        })
                    }));
                }
            }
        }
        fo4_render::seen_visible_of(faces, &keep, &extra, camera, grid)
            .into_iter()
            .map(|(_, p, n)| (p, n))
            .collect()
    }
}

/// The lit triangles kept for the exposure per view: centroids and unit
/// face normals, every k-th in draw order, at most
/// [`ViewExposure::TRIANGLES`] (`fo4_render::lit_triangles`); or with
/// `--exposure-eye-visible` every one's corners, which the measure depth-tests
/// (`fo4_render::lit_faces`, `fo4_render::seen_visible`).
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub enum Seen {
    Centroids(Vec<([f64; 3], [f64; 3])>),
    Faces(std::sync::Arc<Vec<[[f32; 3]; 3]>>),
}

#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
impl Seen {
    pub fn len(&self) -> usize {
        match self {
            Seen::Centroids(v) => v.len(),
            Seen::Faces(v) => v.len(),
        }
    }
}

#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
impl ViewExposure {
    /// Lit triangles kept at a load at most (a viewer bound).
    pub const TRIANGLES: usize = 400_000;
    /// The view changed enough to measure again: the eye moved this many
    /// units, or the view direction turned this many degrees, since the
    /// last measure...
    pub const MOVE: f64 = 64.0;
    pub const TURN_DEGREES: f64 = 10.0;
    /// ...and at least this many seconds of the window's clock passed.
    pub const PERIOD: f64 = 0.25;

    pub fn new(light: &fo4_scene::light::Light, triangles: Seen, words: Vec<f32>) -> Self {
        ViewExposure {
            light: light.clone(),
            grid: fo4_scene::light::Grid::of(&light.points),
            triangles,
            words,
            last: None,
            measures: 0,
            pending: None,
            face_draws: std::sync::Arc::new(Vec::new()),
            drawn: std::sync::Arc::new(DrawnNow::default()),
            drawn_changed: false,
        }
    }

    /// The draw of each kept face (`fo4_render::lit_face_draws`), so that
    /// the measure follows what the window hides and moves.
    pub fn with_face_draws(mut self, draws: Vec<u32>) -> Self {
        self.face_draws = std::sync::Arc::new(draws);
        self
    }

    /// What the window draws apart from its load now; a change makes the
    /// view due again ([`ViewExposure::due`]).
    pub fn set_drawn(&mut self, d: DrawnNow) {
        if *self.drawn != d {
            self.drawn = std::sync::Arc::new(d);
            self.drawn_changed = true;
        }
    }

    /// Whether the view `(eye, look)` is to be measured at `now`: never
    /// measured, or moved or turned enough at least [`Self::PERIOD`] after
    /// the last measure.
    pub fn due(&self, eye: [f64; 3], look: [f64; 3], now: std::time::Instant) -> bool {
        let Some((e, d, at)) = &self.last else {
            return true;
        };
        if now.duration_since(*at).as_secs_f64() < Self::PERIOD {
            return false;
        }
        let moved = (0..3).map(|i| (eye[i] - e[i]).powi(2)).sum::<f64>().sqrt();
        let dir = unit(eye, look);
        let cos = (0..3).map(|i| dir[i] * d[i]).sum::<f64>().clamp(-1., 1.);
        moved >= Self::MOVE || cos.acos().to_degrees() >= Self::TURN_DEGREES || self.drawn_changed
    }

    /// Measures the exposure from `(eye, look)` with the reference frame's
    /// camera (as the headless frame measures it) over the kept triangles
    /// in view, and writes row 14 of the buffer's values. The measure's
    /// line, or why there is none.
    pub fn measure(&mut self, eye: [f64; 3], look: [f64; 3], now: std::time::Instant) -> String {
        self.last = Some((eye, unit(eye, look), now));
        self.drawn_changed = false;
        let cam = match view_camera(eye, look) {
            Ok(c) => c,
            Err(e) => {
                self.measures += 1;
                return e;
            }
        };
        let points = match &self.triangles {
            Seen::Centroids(t) => fo4_render::seen_of(t, &cam),
            Seen::Faces(f) => self
                .drawn
                .seen(f, &self.face_draws, &cam, fo4_render::VISIBLE_GRID),
        };
        self.apply(&points)
    }

    /// The window's frame: with centroids, [`ViewExposure::measure`] when
    /// [`ViewExposure::due`]; with faces (`--exposure-eye-visible`) the
    /// depth test runs on a thread of its own (it reads every lit
    /// triangle), asked for when due and none is running, its points
    /// applied in a later frame. The measure's line when one was applied.
    pub fn step(
        &mut self,
        eye: [f64; 3],
        look: [f64; 3],
        now: std::time::Instant,
    ) -> Option<String> {
        let Seen::Faces(faces) = &self.triangles else {
            return self
                .due(eye, look, now)
                .then(|| self.measure(eye, look, now));
        };
        if let Some(rx) = &self.pending {
            let got = rx.lock().ok().map(|r| r.try_recv());
            return match got {
                Some(Ok(points)) => {
                    self.pending = None;
                    Some(self.apply(&points))
                }
                Some(Err(std::sync::mpsc::TryRecvError::Empty)) => None,
                _ => {
                    self.pending = None;
                    None
                }
            };
        }
        if !self.due(eye, look, now) {
            return None;
        }
        self.last = Some((eye, unit(eye, look), now));
        self.drawn_changed = false;
        let cam = view_camera(eye, look).ok()?;
        let (faces, (tx, rx)) = (faces.clone(), std::sync::mpsc::channel());
        let (draws, drawn) = (self.face_draws.clone(), self.drawn.clone());
        let spawned = std::thread::Builder::new()
            .name("fo4-view exposure".into())
            .spawn(move || {
                let _ = tx.send(drawn.seen(&faces, &draws, &cam, fo4_render::VISIBLE_GRID));
            });
        if spawned.is_ok() {
            self.pending = Some(std::sync::Arc::new(std::sync::Mutex::new(rx)));
        }
        None
    }

    /// The exposure of `points` written to row 14; its line.
    fn apply(&mut self, points: &[([f64; 3], [f64; 3])]) -> String {
        self.measures += 1;
        self.light.exposure.scale = None;
        self.light.report.clear();
        self.light.expose_seen_with(points, self.grid.as_ref());
        let row = exposure_row(&self.light.exposure);
        self.words[4 * 14..4 * 15].copy_from_slice(&row);
        self.light.report.last().cloned().unwrap_or_default()
    }
}

/// A depth test running on its own thread: its points when done.
pub type Pending =
    std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<Vec<([f64; 3], [f64; 3])>>>>;

/// The reference frame's camera at `(eye, look)`, as the headless frame
/// measures the exposure.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
fn view_camera(eye: [f64; 3], look: [f64; 3]) -> Result<fo4_scene::camera::Camera, String> {
    let size = fo4_scene::camera::REFERENCE_SIZE;
    fo4_scene::camera::look_at(eye, look, fo4_scene::camera::reference_frustum(size), size)
        .map_err(|e| format!("no camera: {}", e.code))
}

#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
fn unit(eye: [f64; 3], look: [f64; 3]) -> [f64; 3] {
    let d: [f64; 3] = std::array::from_fn(|i| look[i] - eye[i]);
    let l = d.iter().map(|x| x * x).sum::<f64>().sqrt();
    if l > 0. {
        d.map(|x| x / l)
    } else {
        [1., 0., 0.]
    }
}

/// Rows of four values before the first point in [`light_words`].
pub const LIGHT_HEADER_ROWS: usize = 17;

/// The storage buffer of `surface.wesl` for `light`, rows of four f32 in
/// game axes: 0 ambient and the point count; 1 the directional colour and
/// whether there is one; 2 the direction toward it and whether anything
/// lights surfaces (`Light::lit`; else only the fog applies); 3 to 8 the ambient
/// cube's entries for a normal toward +X, -X, +Y, -Y, +Z, -Z (row 3's
/// fourth value: whether there is one); 9 the fog colour and whether there
/// is fog; 10 its near, far and maximum; 11 to 13 the sky's zenith (and
/// whether there is a sky), lower sky (and the elevation sine of its stop)
/// and horizon; 14 the exposure (`fo4_scene::light::Exposure`): scale,
/// white, and flags (bit 0 scale, bit 1 white, bit 2 cinematic and tint) as
/// a float; 15 saturation, brightness, contrast, tint amount; 16 the tint's
/// colour and the row of the points' grid (0 without one); then two rows
/// per point: position and radius, colour; then the points' grid
/// (`fo4_scene::light::Grid`, when the light lights and has points): its
/// origin and cube side, its cube counts along X, Y, Z and the rows of its
/// cube table; the cube table, two cubes per row (first index, count); the
/// point indices, four per row. The grid is an exact bound: the surface
/// shader sums only the points listed at a position's cube, in the same
/// order, and every point it leaves out adds nothing there.
pub fn light_words(light: &fo4_scene::light::Light) -> Vec<f32> {
    let mut w = vec![0f32; 4 * (LIGHT_HEADER_ROWS + 2 * light.points.len())];
    let row = |r: usize, v: [f32; 4], w: &mut Vec<f32>| w[4 * r..4 * r + 4].copy_from_slice(&v);
    let rgb = |c: [f32; 3], x: f32| [c[0], c[1], c[2], x];
    let count = if light.lit { light.points.len() } else { 0 };
    row(0, rgb(light.ambient, count as f32), &mut w);
    let lit = if light.lit { 1. } else { 0. };
    match (light.lit, light.directional) {
        (true, Some((c, d))) => {
            row(1, rgb(c, 1.), &mut w);
            row(2, [d[0] as f32, d[1] as f32, d[2] as f32, lit], &mut w);
        }
        _ => row(2, [0., 0., 0., lit], &mut w),
    }
    if let (true, Some(cube)) = (light.lit, light.cube) {
        for (k, e) in cube.iter().enumerate() {
            row(3 + k, rgb(*e, if k == 0 { 1. } else { 0. }), &mut w);
        }
    }
    if let Some(f) = light.fog {
        row(9, rgb(f.colour, 1.), &mut w);
        row(10, [f.near as f32, f.far as f32, f.max, 0.], &mut w);
    }
    if let Some(s) = light.sky {
        row(11, rgb(s.zenith, 1.), &mut w);
        row(12, rgb(s.lower, fo4_scene::light::Sky::LOWER_AT), &mut w);
        row(13, rgb(s.horizon, 0.), &mut w);
    }
    let x = &light.exposure;
    row(14, exposure_row(x), &mut w);
    let [sat, bright, contrast] = x.cinematic.unwrap_or([1.; 3]);
    let [amount, tr, tg, tb] = x.tint.unwrap_or([0., 1., 1., 1.]);
    row(15, [sat, bright, contrast, amount], &mut w);
    row(16, [tr, tg, tb, 0.], &mut w);
    // The points' grid after the points (only when they light anything).
    let grid = if count > 0 {
        fo4_scene::light::Grid::of(&light.points)
    } else {
        None
    };
    if let Some(g) = &grid {
        let at = LIGHT_HEADER_ROWS + 2 * light.points.len();
        let table = g.cells.len().div_ceil(2);
        let rows = 2 + table + g.indices.len().div_ceil(4);
        w.resize(4 * (at + rows), 0.);
        w[4 * 16 + 3] = at as f32;
        row(
            at,
            [
                g.origin[0] as f32,
                g.origin[1] as f32,
                g.origin[2] as f32,
                g.cell as f32,
            ],
            &mut w,
        );
        row(
            at + 1,
            [
                g.dims[0] as f32,
                g.dims[1] as f32,
                g.dims[2] as f32,
                table as f32,
            ],
            &mut w,
        );
        for (c, (first, n)) in g.cells.iter().enumerate() {
            let i = 4 * (at + 2 + c / 2) + 2 * (c % 2);
            w[i] = *first as f32;
            w[i + 1] = *n as f32;
        }
        for (j, k) in g.indices.iter().enumerate() {
            w[4 * (at + 2 + table) + j] = *k as f32;
        }
    }
    for (k, p) in light.points.iter().enumerate() {
        let r = LIGHT_HEADER_ROWS + 2 * k;
        row(
            r,
            [
                p.position[0] as f32,
                p.position[1] as f32,
                p.position[2] as f32,
                p.radius as f32,
            ],
            &mut w,
        );
        row(r + 1, rgb(p.colour, 0.), &mut w);
    }
    w
}
impl GpuScene {
    /// Sets every animated surface's params to their values at `seconds`
    /// (the window sets its materials' the same way, `gpu::advance_clock`).
    #[cfg(test)]
    pub fn at_time(&mut self, seconds: f64) -> Result<(), String> {
        for a in &self.animated {
            let base = self
                .surfaces
                .get(a.surface)
                .ok_or_else(|| format!("RenderSurfaceIndex: {}", a.surface))?
                .params;
            self.surfaces[a.surface].params = animated_params(base, a, seconds)?;
        }
        for m in &self.moving {
            let (translation, rotation, scale) = moving_transform(&m.motion, seconds)?;
            let i = self
                .instances
                .get_mut(m.instance)
                .ok_or_else(|| format!("RenderInstanceIndex: {}", m.instance))?;
            i.translation = translation;
            i.rotation = rotation;
            i.scale = scale;
        }
        Ok(())
    }
    pub fn blended_instances(&self) -> usize {
        self.instances
            .iter()
            .filter(|i| self.surfaces[i.surface].key.blend.is_some())
            .count()
    }
}

/// The CPU `blend` factor codes 0..=10 as wgpu factors. Colour and alpha
/// components follow the same table (code 10 gives alpha 1 in both).
pub fn blend_factor(code: u32) -> Result<BlendFactor, String> {
    Ok(match code {
        0 => BlendFactor::One,
        1 => BlendFactor::Zero,
        2 => BlendFactor::Src,
        3 => BlendFactor::OneMinusSrc,
        4 => BlendFactor::Dst,
        5 => BlendFactor::OneMinusDst,
        6 => BlendFactor::SrcAlpha,
        7 => BlendFactor::OneMinusSrcAlpha,
        8 => BlendFactor::DstAlpha,
        9 => BlendFactor::OneMinusDstAlpha,
        10 => BlendFactor::SrcAlphaSaturated,
        _ => return Err(format!("UnsupportedBlendFactor: {code}")),
    })
}

fn surface_params(alpha: Alpha, uv_offset: [f64; 2], uv_scale: [f64; 2]) -> SurfaceParams {
    SurfaceParams {
        uv_scale: uv_scale.map(|v| v as f32),
        uv_offset: uv_offset.map(|v| v as f32),
        test_function: if alpha.test_enabled == 0 {
            TEST_ALWAYS
        } else {
            alpha
                .nif_test_function
                .map_or(TEST_REFERENCE_THRESHOLD, u32::from)
        },
        test_ref: f32::from(alpha.test_ref),
        opacity: alpha.opacity,
        skip_zero_alpha: alpha.enabled == 1 && alpha.source == 6,
        opaque_texture: false,
        falloff: None,
        palette: 0,
        colour: None,
        lit: false,
        smooth: false,
        soft_depth: None,
    }
}

fn to_f16_bytes(rgba: &[f32], out: &mut Vec<u8>) {
    for v in rgba {
        out.extend_from_slice(&half::f16::from_f32(*v).to_le_bytes());
    }
}

/// `t` has passed validation (see `convert`), with its stored blocks when
/// it has them; their bytes are moved out, not copied.
fn texture(
    t: &fo4_render::Texture,
    blocks: Option<&mut fo4_render::Blocks>,
) -> Result<GpuTexture, String> {
    if let Some(blocks) = blocks {
        return Ok(GpuTexture {
            width: t.width,
            height: t.height,
            levels: blocks.levels,
            format: TexelFormat::Blocks(blocks.format),
            opaque: blocks.opaque,
            bytes: std::mem::take(&mut blocks.bytes),
        });
    }
    let total: usize = std::iter::once(t.rgba.len())
        .chain(t.mips.iter().map(|m| m.rgba.len()))
        .try_fold(0usize, |a, n| a.checked_add(n))
        .and_then(|n| n.checked_mul(2))
        .ok_or("TextureSizeOverflow")?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(total).map_err(|e| e.to_string())?;
    to_f16_bytes(&t.rgba, &mut bytes);
    // `Texture::validate` guarantees each listed mip is the next coarser level
    // of the chosen base (`m.mip` strictly increasing, sizes halving), and the
    // builder lists them from `base.mip + 1` without gaps, which is what a GPU
    // mip chain requires; a gap is refused rather than filled.
    for (k, m) in t.mips.iter().enumerate() {
        let expected = t.mip.checked_add(k as u32 + 1).ok_or("MipOverflow")?;
        if m.mip != expected {
            return Err(format!(
                "NonContiguousMipChain: base {} lists mip {} at position {k}",
                t.mip, m.mip
            ));
        }
        to_f16_bytes(&m.rgba, &mut bytes);
    }
    Ok(GpuTexture {
        width: t.width,
        height: t.height,
        levels: 1 + t.mips.len() as u32,
        format: TexelFormat::Rgba16Float,
        opaque: false,
        bytes,
    })
}

fn mesh(m: &fo4_render::Mesh) -> Result<GpuMesh, String> {
    if let Some(colors) = &m.vertex_colors {
        if colors.len() != m.vertices.len() || colors.iter().flatten().any(|v| !v.is_finite()) {
            return Err(format!("RenderVertexColorLayout: {}", colors.len()));
        }
    }
    let mut indices = Vec::new();
    let count = m
        .triangles
        .len()
        .checked_mul(3)
        .ok_or("RenderIndexCountOverflow")?;
    indices
        .try_reserve_exact(count)
        .map_err(|e| e.to_string())?;
    for tri in &m.triangles {
        for &i in tri {
            if usize::from(i) >= m.vertices.len() {
                return Err(format!("RenderVertexIndex: {i}"));
            }
            indices.push(i);
        }
    }
    let normals = match &m.normals {
        Some(n) => {
            if n.len() != m.vertices.len() || n.iter().flatten().any(|v| !v.is_finite()) {
                return Err(format!("RenderFalloffNormals: {}", n.len()));
            }
            Some(n.iter().map(|v| v.map(|x| x as f32)).collect())
        }
        None => None,
    };
    let mut positions = Vec::with_capacity(m.vertices.len());
    let mut uvs = Vec::with_capacity(m.vertices.len());
    for v in &m.vertices {
        if v.position.iter().chain(&v.uv).any(|x| !x.is_finite()) {
            return Err("RenderNonFiniteVertex".into());
        }
        positions.push(v.position.map(|x| x as f32));
        uvs.push(v.uv.map(|x| x as f32));
    }
    Ok(GpuMesh {
        positions,
        uvs,
        colors: m.vertex_colors.clone(),
        normals,
        indices,
    })
}

/// Convert a validated draw list. `options` must be the CPU options the GPU
/// frame is compared with; only bilinear filtering is implemented. Stored
/// blocks are moved out of `list`, which no CPU render can then draw.
pub fn convert(list: &mut DrawList, options: &RenderOptions) -> Result<GpuScene, String> {
    convert_lit(list, options, None)
}

/// [`convert`] with a frame's light: the draws `lit` marks get lit
/// surfaces of their own and the scene keeps the light's buffer, as the
/// CPU's `fo4_render::render_lit` lights them.
pub fn convert_lit(
    list: &mut DrawList,
    options: &RenderOptions,
    light: Option<(&fo4_scene::light::Light, &[bool])>,
) -> Result<GpuScene, String> {
    if let Some((_, lit)) = light {
        if lit.len() != list.draws.len() {
            return Err(format!(
                "RenderLighting: {} lit flags for {} draws",
                lit.len(),
                list.draws.len()
            ));
        }
    }
    if !options.bilinear {
        return Err(
            "UnsupportedViewerOption: the GPU path implements bilinear sampling only".into(),
        );
    }
    // The CPU validates every texture of the list before drawing; stored
    // blocks are validated as such.
    for i in 0..list.textures.len() {
        list.validate_texture(i).map_err(|e| e.to_string())?;
    }
    list.validate_overlays().map_err(|e| e.to_string())?;
    let mut out = GpuScene::default();
    let mut mesh_index = BTreeMap::new();
    let mut texture_index = BTreeMap::new();
    // Texture, palette, parameter bits, raw blend codes, culling, overlay,
    // and for a draw the clock drives its index (a surface of its own).
    type SurfaceIdentity = (
        usize,
        Option<usize>,
        [u32; PARAM_WORDS],
        Option<(u32, u32)>,
        bool,
        bool,
        Option<usize>,
    );
    let animations: BTreeMap<usize, &fo4_render::Animation> =
        list.animations.iter().map(|a| (a.draw, a)).collect();
    if animations.len() != list.animations.len()
        || animations.keys().any(|d| *d >= list.draws.len())
    {
        return Err("RenderAnimationDraws: one animation per draw of the list".into());
    }
    let mut surface_index: BTreeMap<SurfaceIdentity, usize> = BTreeMap::new();
    for (di, draw) in list.draws.iter().enumerate() {
        draw.alpha.validate().map_err(|e| e.to_string())?;
        let source = list
            .meshes
            .get(draw.mesh)
            .ok_or_else(|| format!("RenderMeshIndex: {}", draw.mesh))?;
        if draw.texture >= list.textures.len() {
            return Err(format!("RenderTextureIndex: {}", draw.texture));
        }
        if draw
            .uv_offset
            .iter()
            .chain(&draw.uv_scale)
            .any(|x| !x.is_finite())
            || !draw.world.scale.is_finite()
            || draw
                .world
                .rotation
                .iter()
                .flatten()
                .chain(&draw.world.translation)
                .any(|x| !x.is_finite())
        {
            return Err(format!("RenderNonFiniteTransform: {di}"));
        }
        if source.triangles.is_empty() {
            continue;
        }
        // As the CPU: a falloff reads the mesh's normals, a palette its
        // texture.
        if let Some(f) = draw.falloff {
            f.validate().map_err(|e| e.to_string())?;
            if source.normals.is_none() {
                return Err(format!("RenderFalloffNormals: {di}"));
            }
        }
        if let Some(p) = draw.palette {
            if p.texture >= list.textures.len() || list.blocks.contains_key(&p.texture) {
                return Err(format!("RenderPaletteTexture: {}", p.texture));
            }
        }
        let mesh_slot = match mesh_index.get(&draw.mesh) {
            Some(&i) => i,
            None => {
                out.meshes.push(mesh(source)?);
                mesh_index.insert(draw.mesh, out.meshes.len() - 1);
                out.meshes.len() - 1
            }
        };
        let mut slot = |t: usize, out: &mut GpuScene| -> Result<usize, String> {
            Ok(match texture_index.get(&t) {
                Some(&i) => i,
                None => {
                    out.textures
                        .push(texture(&list.textures[t], list.blocks.get_mut(&t))?);
                    texture_index.insert(t, out.textures.len() - 1);
                    out.textures.len() - 1
                }
            })
        };
        let texture_slot = slot(draw.texture, &mut out)?;
        let palette_slot = match draw.palette {
            Some(p) => Some(slot(p.texture, &mut out)?),
            None => None,
        };
        // The CPU culls only when asked, and then fails on a draw without a
        // sidedness declaration; the same error is raised here.
        let cull_back =
            options.backface_cull && !draw.sidedness.double_sided().map_err(|e| e.to_string())?;
        let blend_codes =
            (draw.alpha.enabled == 1).then_some((draw.alpha.source, draw.alpha.destination));
        let params = SurfaceParams {
            opaque_texture: out.textures[texture_slot].opaque,
            falloff: draw
                .falloff
                .map(|f| [f.start_angle, f.stop_angle, f.start_opacity, f.stop_opacity]),
            palette: draw
                .palette
                .map_or(0, |p| u32::from(p.colour) | u32::from(p.alpha) << 1),
            colour: draw.colour,
            soft_depth: draw.soft_depth,
            lit: light.is_some_and(|(l, lit)| (l.lit || l.fog.is_some()) && lit[di]),
            smooth: light.is_some_and(|(l, lit)| (l.lit || l.fog.is_some()) && lit[di])
                && draw.falloff.is_none()
                && source.normals.is_some(),
            ..surface_params(draw.alpha, draw.uv_offset, draw.uv_scale)
        };
        let moved = animations.get(&di).and_then(|a| a.motion.clone());
        // A surface of its own only where a surface field is tracked.
        let animated = animations.get(&di).copied().filter(|a| a.has_tracks());
        let surface_key = (
            texture_slot,
            palette_slot,
            params.bits(),
            blend_codes,
            cull_back,
            list.is_overlay(di),
            animated.map(|_| di),
        );
        let surface = match surface_index.get(&surface_key) {
            Some(&i) => i,
            None => {
                let blend = match blend_codes {
                    Some((s, d)) => Some((blend_factor(s)?, blend_factor(d)?)),
                    None => None,
                };
                out.surfaces.push(Surface {
                    texture: texture_slot,
                    palette: palette_slot,
                    params,
                    key: SurfaceKey {
                        blend,
                        cull_back,
                        overlay: list.is_overlay(di),
                    },
                });
                surface_index.insert(surface_key, out.surfaces.len() - 1);
                if let Some(a) = animated {
                    out.animated.push(Animated {
                        surface: out.surfaces.len() - 1,
                        animation: a.clone(),
                        held: draw.clock_fields(),
                    });
                }
                out.surfaces.len() - 1
            }
        };
        let (translation, rotation, scale) = coords::instance_transform(&draw.world)
            .ok_or_else(|| format!("UnsupportedInstanceShear: draw {di} {:?}", draw.world))?;
        out.instances.push(Instance {
            mesh: mesh_slot,
            surface,
            tag: draw.instance,
            translation,
            rotation,
            scale,
        });
        out.draws.push(di);
        if let Some(motion) = moved {
            out.moving.push(Moving {
                instance: out.instances.len() - 1,
                motion,
            });
        }
    }
    out.draw_meshes = mesh_index;
    out.light = light.map(|(l, _)| GpuLight {
        words: light_words(l),
        sky: l.sky.is_some(),
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walking actor's instance (round 61): moved so its place lands on
    /// the way's point and turned so that a model facing +Y (placement
    /// rotation 0) walking along game +X (`heading_along` gives a quarter
    /// turn) faces game +X; a vertex beside the place moves with it.
    #[test]
    fn a_walking_actor_is_drawn_at_its_way_s_point_facing_along_it() {
        let place = [100.0, 200.0, 10.0];
        let b = coords::game_to_bevy(place);
        let base = Vec3::new(b[0] as f32, b[1] as f32, b[2] as f32);
        let turn = f64::from(fo4_scene::timeline::walk::heading_along([1.0, 0.0]).unwrap());
        let (t, r) = walk_transform(place, base, Quat::IDENTITY, [150.0, 200.0, 12.0], turn);
        let at = coords::game_to_bevy([150.0, 200.0, 12.0]);
        assert!((t - Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32)).length() < 1e-3);
        // The model's forward, game +Y, now points along game +X.
        let fwd = coords::game_to_bevy([0.0, 1.0, 0.0]);
        let got = r * Vec3::new(fwd[0] as f32, fwd[1] as f32, fwd[2] as f32);
        let want = coords::game_to_bevy([1.0, 0.0, 0.0]);
        assert!(
            (got - Vec3::new(want[0] as f32, want[1] as f32, want[2] as f32)).length() < 1e-5,
            "{got}"
        );
        // An instance whose vertices are in world space (spawned at the
        // origin) turns about the place: the place's own point lands on
        // the way's point.
        let (t0, r0) = walk_transform(
            place,
            Vec3::ZERO,
            Quat::IDENTITY,
            [150.0, 200.0, 12.0],
            turn,
        );
        let moved = t0 + r0 * base;
        assert!((moved - Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32)).length() < 1e-2);
    }

    #[test]
    fn a_standing_actor_settles_onto_ground_within_reach_only() {
        let place = [0.0, 0.0, 100.0];
        // 19 units above a slope of about 27 degrees: drawn on it.
        let up = 27f64.to_radians().cos();
        assert_eq!(settle_z(place, Some((81.0, up))), Some(81.0));
        // Ground just above the feet (sunk into a floor): raised onto it.
        assert_eq!(settle_z(place, Some((120.0, 1.0))), Some(120.0));
        // Too far below, too steep, or nothing: the place's height.
        assert_eq!(
            settle_z(place, Some((100.0 - SETTLE_DOWN - 1.0, 1.0))),
            None
        );
        assert_eq!(settle_z(place, Some((90.0, 0.3))), None);
        assert_eq!(settle_z(place, None), None);
        // Only standing actors at stored or package places.
        assert!(settles_from("world_actor_placed_position_v1", true));
        assert!(settles_from("pack_location_destination_v1", true));
        assert!(!settles_from("pack_location_destination_v1", false));
        assert!(!settles_from("world_moveto_target_v1", true));
        assert!(!settles_from("caller assumption --assume-actor-at", true));
    }
    use fo4_render::{Draw, Mesh, Mip, Sidedness, Texture, Vertex};
    use fo4_scene::transform::Transform;

    #[test]
    fn an_actors_body_at_the_eyes_height_is_kept_clear_of_the_eye() {
        // `play_cast_kept_clear_of_walker_v1`: the body's box within the
        // eye band, widened by the capsule radius (16).
        let place = [100.0, 200.0, 50.0];
        let mut body = CastBody::default();
        // Legs at the place, a head leaning 20 units towards -X at 120.
        body.add([-4.0, -4.0, 10.0]);
        body.add([4.0, 4.0, 10.0]);
        body.add([-26.0, -6.0, 116.0]);
        body.add([-14.0, 6.0, 128.0]);
        assert_eq!(body.band(100.0, 140.0), Some([-26.0, -6.0, -14.0, 6.0]));
        assert_eq!(body.band(40.0, 60.0), None);
        // The eye 120 above the feet, at the place's height.
        let eye = [60.0, 200.0, 170.0];
        let (c, r) = cast_clear_circle(place, 0.0, &body, eye).unwrap();
        assert_eq!(c, [80.0, 200.0]);
        assert!((r - (6.0f64.hypot(6.0) + 16.0)).abs() < 1e-9, "{r}");
        // Ridden 200 up: no slice at the eye's height.
        assert_eq!(cast_clear_circle(place, 200.0, &body, eye), None);
        // An actor that draws nothing: its place, two capsule radii.
        let none = CastBody::default();
        assert_eq!(
            cast_clear_circle(place, 0.0, &none, eye),
            Some(([100.0, 200.0], 32.0))
        );
        assert_eq!(
            cast_clear_circle(place, 0.0, &none, [0.0, 0.0, 420.0]),
            None
        );
    }

    #[test]
    fn an_actor_kept_clear_is_carried_round_the_eye_not_through_it() {
        // The eye at the origin, a circle of radius 30.
        let eye = [0.0, 0.0];
        let dist = |c: [f64; 2], o: [f64; 2]| (c[0] + o[0]).hypot(c[1] + o[1]);
        // Clear already: no offset.
        assert_eq!(
            ease_cast_clear([0.0; 2], Some(([50.0, 0.0], 30.0)), eye, 0.1),
            [0.0; 2]
        );
        // Within reach: out to the radius at once, straight away.
        let o = ease_cast_clear([0.0; 2], Some(([10.0, 0.0], 30.0)), eye, 0.0);
        assert!((o[0] - 20.0).abs() < 1e-9 && o[1].abs() < 1e-9, "{o:?}");
        // The eye walked past the centre: the target is on the other side,
        // the shown body goes round, 180 degrees a second, never nearer
        // than the radius, and never jumps.
        let centre: [f64; 2] = [-1.0, 0.0];
        let mut shown: [f64; 2] = [31.0, 0.0];
        let mut last = [centre[0] + shown[0], centre[1] + shown[1]];
        let mut frames = 0;
        while (centre[0] + shown[0] + 30.0).abs() > 1e-6 && frames < 200 {
            shown = ease_cast_clear(shown, Some((centre, 30.0)), eye, 1.0 / 60.0);
            let at = [centre[0] + shown[0], centre[1] + shown[1]];
            assert!(dist(centre, shown) >= 30.0 - 1e-9, "{frames}: {at:?}");
            // At most pi * 30 / 60 (about 1.6) units a frame round the eye.
            assert!((at[0] - last[0]).hypot(at[1] - last[1]) < 1.6, "{frames}");
            last = at;
            frames += 1;
        }
        assert!((55..=65).contains(&frames), "{frames}");
        // Nothing at the eye's height: back to the place, 120 a second.
        let o = ease_cast_clear([30.0, 40.0], None, eye, 0.25);
        assert!(
            (o[0] - 12.0).abs() < 1e-9 && (o[1] - 16.0).abs() < 1e-9,
            "{o:?}"
        );
        assert_eq!(ease_cast_clear([3.0, 4.0], None, eye, 0.25), [0.0; 2]);
    }

    #[test]
    fn a_leafs_pose_is_the_one_nearer_its_boxes_while_one_stands() {
        // `play_static_leaf_two_pose_v1`: the leaf keyed lies at x = 5, in
        // the gap the box holds; stored it lies at x = -50.
        let l = LeafInstance {
            instance: 0,
            reference: fo4_plugin::FormKey {
                plugin: "a.esm".into(),
                object_id: 1,
            },
            stored: Transform::IDENTITY,
            keyed: Transform::IDENTITY,
            min: [-100.0, 0.0, 0.0],
            max: [10.0, 10.0, 10.0],
            stored_at: [-50.0, 5.0, 5.0],
            keyed_at: [5.0, 5.0, 5.0],
        };
        assert!(l.meets([5.0, 5.0, 5.0], [6.0, 6.0, 6.0]));
        assert!(l.meets([10.0, -5.0, 0.0], [20.0, 0.0, 1.0]), "touching");
        assert!(!l.meets([11.0, 0.0, 0.0], [20.0, 5.0, 5.0]));
        let gap = ([4.0, 0.0, 0.0], [6.0, 10.0, 10.0]);
        let far = ([50.0, 0.0, 0.0], [60.0, 10.0, 10.0]);
        assert_eq!(l.pose(&[]), LeafPose::Stored);
        assert_eq!(l.pose(&[(far.0, far.1, true)]), LeafPose::Stored);
        let held = l.pose(&[(gap.0, gap.1, true), (far.0, far.1, false)]);
        assert_eq!(held, LeafPose::Holding { keyed: true });
        assert!(held.keyed());
        let let_go = l.pose(&[(gap.0, gap.1, false)]);
        assert_eq!(let_go, LeafPose::Let { keyed: false });
        assert!(!let_go.keyed());
    }

    #[cfg(feature = "script-event")]
    #[test]
    fn a_skinned_platform_draw_moves_each_bone_by_its_part() {
        // `play_platform_skin_follows_parts_v1`: parts read by blocks 5
        // and 7, moved 10 along x and along y; a third bone under neither.
        use fo4_play::elevator::{Members, PartMotion, Platform};
        use fo4_scene::actor::pose::{Affine, SkinnedShape, SkinnedVertex};
        let key = fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: 2,
        };
        let p = Platform {
            reference: key.clone(),
            space: key.clone(),
            model: "meshes/m.nif".into(),
            set: vec![5, 7],
            second: 1.0,
            parts: vec![
                PartMotion {
                    members: Members::Deepest(5),
                    motion: fo4_walk::motion::Motion::translation([10.0, 0.0, 0.0]),
                    stored: None,
                    carries: false,
                },
                PartMotion {
                    members: Members::Deepest(7),
                    motion: fo4_walk::motion::Motion::translation([0.0, 10.0, 0.0]),
                    stored: None,
                    carries: false,
                },
            ],
            moves_until: None,
            carried_until: None,
            carried_moving: false,
            carried_starts: None,
            started: None,
            after_activation: false,
        };
        let d = PlatformInstance {
            instance: 0,
            reference: key,
            model: "meshes/m.nif".into(),
            chain: vec![0, 9],
            bones: vec![vec![0, 5], vec![0, 7], vec![0, 3]],
            // Placed 100 along x, turned a quarter about z.
            world: Transform::euler(
                [100.0, 0.0, 0.0, 0.0, 0.0, std::f32::consts::FRAC_PI_2],
                1.0,
            )
            .unwrap(),
            nearest_part: false,
        };
        let rest = vec![Affine::IDENTITY; 3];
        let m = skin_matrices(&p, &d, &rest).unwrap();
        // A vertex at the model's origin weighted half on each moving bone
        // goes half of each part's world motion, carried into the model's
        // axes; one on the still bone stays.
        let shape = SkinnedShape {
            bones: Vec::new(),
            vertices: vec![
                SkinnedVertex {
                    position: [0.0; 3],
                    weights: [0.5, 0.5, 0.0, 0.0],
                    bones: [0, 1, 0, 0],
                },
                SkinnedVertex {
                    position: [1.0, 2.0, 3.0],
                    weights: [1.0, 0.0, 0.0, 0.0],
                    bones: [2, 0, 0, 0],
                },
            ],
        };
        let mut out = Vec::new();
        shape.positions(&m, &mut out);
        let world = d.world.apply(out[0]);
        assert!(
            (world[0] - 105.0).abs() < 1e-4
                && (world[1] - 5.0).abs() < 1e-4
                && world[2].abs() < 1e-4,
            "{world:?}"
        );
        assert!((0..3).all(|i| (out[1][i] - [1.0, 2.0, 3.0][i]).abs() < 1e-9));
        // No bone under a part: nothing to skin again.
        let still = PlatformInstance {
            bones: vec![vec![0, 3]],
            ..d
        };
        assert_eq!(skin_matrices(&p, &still, &rest[..1]), None);
    }

    fn alpha(enabled: u8, source: u32, destination: u32, test: Option<(u8, Option<u8>)>) -> Alpha {
        Alpha {
            enabled,
            source,
            destination,
            test_enabled: u8::from(test.is_some()),
            test_ref: test.map_or(0, |t| t.0),
            nif_test_function: test.and_then(|t| t.1),
            opacity: 0.5,
            nif_flags: None,
        }
    }
    fn draw(instance: u32, mesh: usize, texture: usize, alpha: Alpha) -> Draw {
        Draw {
            sidedness: Sidedness {
                material_two_sided: Some(0),
                nif_shader_flags_2: None,
            },
            instance,
            mesh,
            texture,
            world: Transform {
                translation: [instance as f64, 0., 0.],
                ..Transform::IDENTITY
            },
            alpha,
            uv_offset: [0.25, 0.],
            uv_scale: [2., 1.],
            raw_tile_flags: None,
            falloff: None,
            palette: None,
            colour: None,
            soft_depth: None,
        }
    }
    fn list() -> DrawList {
        let vertices = vec![
            Vertex {
                position: [0., 0., 0.],
                uv: [0., 0.],
            },
            Vertex {
                position: [1., 0., 0.],
                uv: [1., 0.],
            },
            Vertex {
                position: [0., 1., 0.],
                uv: [0., 1.],
            },
        ];
        DrawList {
            meshes: vec![Mesh {
                vertex_colors: None,
                normals: None,
                vertices,
                triangles: vec![[0, 1, 2]],
            }],
            textures: vec![Texture {
                mips: vec![Mip {
                    width: 1,
                    height: 1,
                    rgba: vec![0.5; 4],
                    mip: 1,
                }],
                width: 2,
                height: 2,
                rgba: vec![0.25; 16],
                mip: 0,
                srgb: false,
            }],
            draws: vec![
                draw(7, 0, 0, alpha(0, 0, 0, Some((128, None)))),
                draw(8, 0, 0, alpha(0, 0, 0, Some((128, None)))),
                draw(9, 0, 0, alpha(1, 6, 7, None)),
            ],
            overlays: Vec::new(),
            blocks: Default::default(),
            animations: Vec::new(),
        }
    }

    #[test]
    fn meshes_textures_and_equal_surfaces_are_shared() {
        let scene = convert(&mut list(), &RenderOptions::REFERENCE).unwrap();
        assert_eq!(scene.meshes.len(), 1);
        assert_eq!(scene.textures.len(), 1);
        assert_eq!(scene.surfaces.len(), 2);
        assert_eq!(scene.instances.len(), 3);
        assert_eq!(scene.instances[0].surface, scene.instances[1].surface);
        assert_eq!(
            scene.instances.iter().map(|i| i.tag).collect::<Vec<_>>(),
            [7, 8, 9]
        );
        assert_eq!(scene.blended_instances(), 1);
        let t = &scene.textures[0];
        assert_eq!((t.width, t.height, t.levels), (2, 2, 2));
        assert_eq!(t.bytes.len(), (16 + 4) * 2);
        assert_eq!(&t.bytes[..2], &half::f16::from_f32(0.25).to_le_bytes());
        assert_eq!(&t.bytes[32..34], &half::f16::from_f32(0.5).to_le_bytes());
    }

    #[test]
    fn a_named_platforms_draws_keep_their_chains_and_instances() {
        let mut l = list();
        let scene = convert(&mut l, &RenderOptions::REFERENCE).unwrap();
        assert_eq!(scene.draws, [0, 1, 2]);
        let key = |id: u32| fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        let identity = |index: u32, id: u32| fo4_render::draw::Identity {
            index,
            reference: key(id),
            base: None,
            hypotheses: Vec::new(),
            editor_marker: false,
        };
        let chain = |draw: usize, blocks: Vec<usize>| fo4_render::draw::DrawChain {
            draw,
            model: b"Meshes\\A\\Lift.nif".to_vec(),
            blocks,
            bones: Vec::new(),
        };
        let build = fo4_render::draw::Build {
            skipped_editor_marker_subtrees: 0,
            actors: Vec::new(),
            actor_rigid_shapes: 0,
            actor_head_omissions: Vec::new(),
            list: l,
            instances: vec![identity(7, 0x70), identity(8, 0x80), identity(9, 0x70)],
            omitted: Vec::new(),
            texture_choices: Vec::new(),
            effect_draws: Vec::new(),
            chains: vec![chain(0, vec![0, 3, 5]), chain(2, vec![0, 4])],
            left_out: Vec::new(),
        };
        // Reference 0x70 (instances 7 and 9) is named; draw 1 is of 0x80.
        let p = platform_instances(&build, &scene, &[key(0x70)]);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].instance, p[1].instance), (0, 2));
        assert_eq!(p[0].chain, [0, 3, 5]);
        assert_eq!(p[0].model, "meshes/a/lift.nif");
        assert_eq!(p[1].world.translation, [9., 0., 0.]);
        assert!(platform_instances(&build, &scene, &[key(0x90)]).is_empty());
    }

    #[test]
    fn the_light_buffer_s_grid_lists_every_point_the_shader_would_sum() {
        use fo4_scene::light::{Exposure, Light, Point};
        let mut seed = 99u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / f64::from(1u32 << 31)
        };
        let points: Vec<Point> = (0..200)
            .map(|_| Point {
                position: [
                    -80000. + next() * 3000.,
                    90000. + next() * 3000.,
                    next() * 600.,
                ],
                radius: 40. + next() * 700.,
                colour: [1.; 3],
            })
            .collect();
        let light = Light {
            ambient: [0.; 3],
            cube: None,
            directional: None,
            points: points.clone(),
            fog: None,
            sky: None,
            lit: true,
            rules: Default::default(),
            report: Vec::new(),
            exposure: Exposure::default(),
        };
        let w = light_words(&light);
        let at = |r: usize| [w[4 * r], w[4 * r + 1], w[4 * r + 2], w[4 * r + 3]];
        // The header names the grid's row, after the points.
        let g = at(16)[3] as usize;
        assert_eq!(g, LIGHT_HEADER_ROWS + 2 * points.len());
        let (head, dims) = (at(g), at(g + 1));
        // What `surface.wesl`'s `light_at` reads, in single precision.
        for _ in 0..4000 {
            let p = [
                (-80300. + next() * 3600.) as f32,
                (89700. + next() * 3600.) as f32,
                (-200. + next() * 1000.) as f32,
            ];
            let rel: [f32; 3] = std::array::from_fn(|i| (p[i] - head[i]) / head[3]);
            let inside = (0..3).all(|i| rel[i] >= 0. && rel[i] < dims[i]);
            let mut listed = Vec::new();
            if inside {
                let n: [u32; 3] = std::array::from_fn(|i| dims[i] as u32);
                let c: [u32; 3] = std::array::from_fn(|i| (rel[i] as u32).min(n[i] - 1));
                let cube = (c[0] + n[0] * (c[1] + n[1] * c[2])) as usize;
                let row = at(g + 2 + cube / 2);
                let span = if cube % 2 == 1 {
                    [row[2], row[3]]
                } else {
                    [row[0], row[1]]
                };
                let indices = g + 2 + dims[3] as usize;
                for i in 0..span[1] as usize {
                    let j = span[0] as usize + i;
                    listed.push(at(indices + j / 4)[j % 4] as usize);
                }
            }
            assert!(listed.windows(2).all(|x| x[0] < x[1]));
            for k in 0..points.len() {
                let a = at(LIGHT_HEADER_ROWS + 2 * k);
                let d = (0..3).map(|i| (a[i] - p[i]).powi(2)).sum::<f32>().sqrt();
                if d < a[3] && d > 0. {
                    assert!(listed.contains(&k), "point {k} at {d} of {}", a[3]);
                }
            }
        }
        // Without points (or unlit) no grid: row 16's fourth value stays 0.
        let unlit = Light {
            lit: false,
            ..light.clone()
        };
        assert_eq!(light_words(&unlit)[4 * 16 + 3], 0.);
    }

    #[test]
    fn the_window_measures_the_exposure_when_the_view_changed_enough() {
        use fo4_scene::light::{Exposure, Light};
        let light = Light {
            ambient: [0.5; 3],
            cube: None,
            directional: None,
            points: Vec::new(),
            fog: None,
            sky: None,
            lit: true,
            rules: Default::default(),
            report: Vec::new(),
            exposure: Exposure {
                eye: true,
                ..Exposure::default()
            },
        };
        let words = light_words(&light);
        assert_eq!(words[4 * 14], 1.);
        // Triangles 100 units ahead along +X, facing the eye.
        let triangles = vec![([100., 0., 0.], [-1., 0., 0.]); 10];
        let mut v = ViewExposure::new(&light, Seen::Centroids(triangles), words.clone());
        let t0 = std::time::Instant::now();
        let (eye, look) = ([0.; 3], [10., 0., 0.]);
        assert!(v.due(eye, look, t0));
        let line = v.measure(eye, look, t0);
        assert!(line.contains("times 2.0000"), "{line}");
        assert_eq!(v.words[4 * 14], 2.);
        assert_eq!(v.words[4 * 14 + 2], 1., "the scale's flag");
        // Not again before the period, nor for a small move or turn after.
        let later = t0 + std::time::Duration::from_secs(1);
        assert!(!v.due([1., 0., 0.], [11., 0., 0.], t0));
        assert!(!v.due([10., 0., 0.], [20., 1., 0.], later));
        assert!(v.due([70., 0., 0.], [80., 0., 0.], later));
        assert!(v.due(eye, [10., 3., 0.], later));
        // Looking away: nothing lit in view, no scale (the flag cleared).
        v.measure(eye, [-10., 0., 0.], later);
        assert_eq!(v.words[4 * 14 + 2], 0.);
        assert_eq!(v.measures, 2);
        // --exposure-eye-visible: a wall 100 units ahead filling the view
        // is what is measured; its light names the rule and the points.
        let mut light = light;
        light.exposure.visible = true;
        let (y, z) = (1000f32, 1000f32);
        let faces = vec![
            [[100., -y, -z], [100., y, -z], [100., y, z]],
            [[100., -y, -z], [100., y, z], [100., -y, z]],
        ];
        let mut v = ViewExposure::new(&light, Seen::Faces(std::sync::Arc::new(faces)), words);
        let line = v.measure(eye, look, t0);
        assert!(line.contains("times 2.0000"), "{line}");
        assert!(
            line.contains("5184 points of lit faces the eye sees"),
            "{line}"
        );
        assert!(v
            .light
            .rules
            .contains(fo4_scene::hypotheses::EXPOSURE_VISIBLE));
        // In the window the depth test runs on a thread: asked for when
        // due, its line in a later frame.
        let at = t0 + std::time::Duration::from_secs(5);
        let (e2, l2) = ([70., 0., 0.], [80., 0., 0.]);
        assert!(v.step(e2, l2, at).is_none());
        let mut line = None;
        for _ in 0..5000 {
            if let Some(l) = v.step(e2, l2, at) {
                line = Some(l);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(line.unwrap().contains("times 2.0000"));
        assert_eq!(v.measures, 2);
    }

    #[cfg(feature = "script-event")]
    #[test]
    fn the_terrain_over_a_ride_is_cut_while_the_walker_rides() {
        use fo4_play::elevator::{Members, PartMotion, Platform};
        use fo4_walk::motion::Motion;
        let platform = |carries: [bool; 2]| Platform {
            reference: fo4_plugin::FormKey {
                plugin: "a.esm".into(),
                object_id: 1,
            },
            space: fo4_plugin::FormKey {
                plugin: "a.esm".into(),
                object_id: 2,
            },
            model: "meshes/a/lift.nif".into(),
            set: vec![1, 2],
            second: 0.0,
            parts: vec![
                // A deck 200 wide stored at z 0, ridden 3,000 units down.
                PartMotion {
                    members: Members::Deepest(1),
                    motion: Motion::translation([0.0, 0.0, -3000.0]),
                    stored: Some(([-100.0, -100.0, -10.0], [100.0, 100.0, 0.0])),
                    carries: carries[0],
                },
                // A cover slid 500 east.
                PartMotion {
                    members: Members::Deepest(2),
                    motion: Motion::translation([500.0, 0.0, 0.0]),
                    stored: Some(([-100.0, -100.0, 50.0], [100.0, 100.0, 60.0])),
                    carries: carries[1],
                },
            ],
            moves_until: None,
            carried_until: None,
            carried_moving: false,
            carried_starts: None,
            started: None,
            after_activation: false,
        };
        // Standing on nothing, or not riding: no cut.
        assert_eq!(ride_cut(&[]), None);
        assert_eq!(ride_cut(&[platform([false, false])]), None);
        // On the deck: its box where it stands, horizontally.
        assert_eq!(
            ride_cut(&[platform([true, false])]),
            Some([-100.0, -100.0, 100.0, 100.0])
        );
        // On the cover: its box moved east.
        assert_eq!(
            ride_cut(&[platform([false, true])]),
            Some([400.0, -100.0, 600.0, 100.0])
        );
        // A part with no collision cuts nothing.
        let mut bare = platform([true, false]);
        bare.parts[0].stored = None;
        assert_eq!(ride_cut(&[bare]), None);
        // Four triangles of a terrain strip, 128 apart: the first lies
        // inside the box, the second crosses its west side, the third
        // touches it at x 128 only by a corner beyond (kept: x from 128),
        // the fourth lies far east. Heights do not count.
        let positions: Vec<[f32; 3]> = vec![
            [-50.0, -50.0, 5000.0],
            [50.0, -50.0, 9000.0],
            [0.0, 50.0, 100.0],
            [-228.0, 0.0, 0.0],
            [-90.0, 0.0, 0.0],
            [-228.0, 128.0, 0.0],
            [128.0, 0.0, 0.0],
            [256.0, 0.0, 0.0],
            [128.0, 128.0, 0.0],
            [1000.0, 0.0, 0.0],
            [1128.0, 0.0, 0.0],
            [1000.0, 128.0, 0.0],
        ];
        let indices: Vec<u16> = (0..12).collect();
        let cut = Some([-100.0, -100.0, 100.0, 100.0]);
        assert_eq!(terrain_kept(&positions, &indices, None), indices);
        assert_eq!(
            terrain_kept(&positions, &indices, cut),
            vec![6, 7, 8, 9, 10, 11]
        );
        // A shared side counts as meeting: a triangle from x 100 is cut.
        let edge: Vec<[f32; 3]> = vec![[100.0, 0.0, 0.0], [200.0, 0.0, 0.0], [100.0, 50.0, 0.0]];
        assert!(terrain_kept(&edge, &[0, 1, 2], cut).is_empty());
        // A short trailing part is dropped; an index past the mesh keeps its
        // triangle as it was.
        assert_eq!(
            terrain_kept(&positions, &[9, 10, 11, 0], cut),
            vec![9, 10, 11]
        );
        assert_eq!(terrain_kept(&positions, &[0, 1, 40], cut), vec![0, 1, 40]);
    }

    #[cfg(feature = "script-event")]
    #[test]
    fn an_actor_stands_on_the_platform_part_under_it() {
        use fo4_play::elevator::{Members, PartMotion, Platform};
        use fo4_walk::motion::Motion;
        let key = fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: 1,
        };
        // A deck stored 5,000 units down, raised to a top of 8,971; a cover
        // slid aside.
        let deck = |z: f64| PartMotion {
            members: Members::Deepest(1),
            motion: Motion::translation([0.0, 0.0, z]),
            stored: Some(([-100.0, -100.0, 3890.0], [100.0, 100.0, 3971.0])),
            carries: false,
        };
        let cover = PartMotion {
            members: Members::Deepest(2),
            motion: Motion::translation([300.0, 0.0, 0.0]),
            stored: Some(([-100.0, -100.0, 8909.0], [100.0, 100.0, 8925.0])),
            carries: false,
        };
        let at = |z: f64| {
            vec![Platform {
                reference: key.clone(),
                space: key.clone(),
                model: "meshes/m.nif".into(),
                set: vec![1, 2],
                second: 0.0,
                parts: vec![deck(z), cover.clone()],
                moves_until: None,
                carried_until: None,
                carried_moving: false,
                carried_starts: None,
                started: None,
                after_activation: false,
            }]
        };
        let place = [10.0, 20.0, 8925.06];
        // Raised: the actor stands on the deck's top, 46 above its place.
        let top = stand_on_platforms(&at(5000.0), place, place[2], 128.0).unwrap();
        assert!((top - 8971.0).abs() < 1e-9);
        // Going down, it follows the deck from where it stood.
        let lower = stand_on_platforms(&at(3000.0), place, top, 128.0).unwrap();
        assert!((lower - 6971.0).abs() < 1e-9);
        // Out of the deck's footprint, or a part far above it: its place.
        assert_eq!(
            stand_on_platforms(&at(5000.0), [500.0, 0.0, 8925.0], 8925.0, 128.0),
            None
        );
        assert_eq!(
            stand_on_platforms(&at(5000.0), [0.0, 0.0, 6000.0], 6000.0, 128.0),
            None
        );
    }

    #[cfg(feature = "script-event")]
    #[test]
    fn an_actor_rides_the_part_it_stands_on_down_past_a_closed_cover() {
        use fo4_play::elevator::{Members, PartMotion, Platform};
        use fo4_walk::motion::Motion;
        let key = fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: 1,
        };
        // The deck raised to a top of 8,971 and going down; the covers
        // closed over the shaft as stored, their top 8,925 (the thirteenth
        // session: the crowd stopped there 33 units into the ride).
        let deck = |z: f64| PartMotion {
            members: Members::Deepest(1),
            motion: Motion::translation([0.0, 0.0, z]),
            stored: Some(([-100.0, -100.0, 3890.0], [100.0, 100.0, 3971.0])),
            carries: false,
        };
        let cover = PartMotion {
            members: Members::Deepest(2),
            motion: Motion::translation([0.0, 0.0, 0.0]),
            stored: Some(([-100.0, -100.0, 8909.0], [100.0, 100.0, 8925.0])),
            carries: false,
        };
        let at = |z: f64| {
            vec![Platform {
                reference: key.clone(),
                space: key.clone(),
                model: "meshes/m.nif".into(),
                set: vec![1, 2],
                second: 0.0,
                parts: vec![deck(z), cover.clone()],
                moves_until: None,
                carried_until: None,
                carried_moving: false,
                carried_starts: None,
                started: None,
                after_activation: false,
            }]
        };
        let place = [10.0, 20.0, 8925.06];
        // Raised: on the deck (part 0), its top above the covers'.
        let (top, part) =
            stand_on_platform_part(&at(5000.0), None, place, place[2], 128.0, None).unwrap();
        assert!((top - 8971.0).abs() < 1e-9);
        assert_eq!(part, (key.clone(), 0));
        // Without keeping its part, the deck below the covers' top hands
        // the actor to the covers, which stand still: left at the top.
        let mut was = top;
        for z in (4900..5000).rev().step_by(2) {
            was = stand_on_platforms(&at(f64::from(z)), place, was, 128.0).unwrap();
        }
        assert!((was - 8925.0).abs() < 1e-9, "{was}");
        // Keeping it, the actor rides the deck the whole way down.
        let (mut was, mut kept) = (top, Some(part));
        for z in (1000..=4998).rev().step_by(2) {
            let (t, k) =
                stand_on_platform_part(&at(f64::from(z)), None, place, was, 128.0, kept.as_ref())
                    .unwrap();
            assert_eq!(k, (key.clone(), 0));
            (was, kept) = (t, Some(k));
        }
        assert!((was - 4971.0).abs() < 1e-9, "{was}");
        // A kept part no longer under the actor: found again as without.
        let away = [500.0, 0.0, 8925.06];
        assert_eq!(
            stand_on_platform_part(&at(5000.0), None, away, 8971.0, 128.0, kept.as_ref()),
            None
        );
        // A platform placed in another space (interior cells' coordinates
        // overlap) is not stood on: the seventeenth session's deck crowd
        // taken by the vault exit lift's deck at the first lift's handoff.
        let other = fo4_plugin::FormKey {
            plugin: "a.esm".into(),
            object_id: 9,
        };
        let mut both = at(3000.0);
        both.push(Platform {
            reference: other.clone(),
            space: other.clone(),
            ..at(5000.0).remove(0)
        });
        let (_, part) = stand_on_platform_part(&both, None, place, place[2], 128.0, None).unwrap();
        assert_eq!(part, (other.clone(), 0));
        let (top, part) =
            stand_on_platform_part(&both, Some(&key), place, place[2], 128.0, None).unwrap();
        assert_eq!(part, (key.clone(), 1));
        assert!((top - 8925.0).abs() < 1e-9);
        assert!(parts_under(&both, Some(&key), place).starts_with("a.esm:00000001#0"));
        assert!(!parts_under(&both, Some(&key), place).contains("00000009"));
    }

    #[test]
    fn the_window_measures_the_exposure_on_what_it_draws() {
        use fo4_scene::light::{Exposure, Light, Point};
        // A light at the far wall: the far wall is lit, a near panel in
        // front of the eye is not (the light is behind it).
        let light = Light {
            ambient: [0.1; 3],
            cube: None,
            directional: None,
            points: vec![Point {
                position: [150., 0., 0.],
                radius: 100.,
                colour: [1.; 3],
            }],
            fog: None,
            sky: None,
            lit: true,
            rules: Default::default(),
            report: Vec::new(),
            exposure: Exposure {
                eye: true,
                visible: true,
                ..Exposure::default()
            },
        };
        let words = light_words(&light);
        let wall = |x: f32| {
            let (y, z) = (1000f32, 1000f32);
            [
                [[x, -y, -z], [x, y, -z], [x, y, z]],
                [[x, -y, -z], [x, y, z], [x, -y, z]],
            ]
        };
        // Draw 0: the far wall; draw 1: a panel 20 units ahead; draw 2: a
        // second panel the window moves.
        let mut faces = wall(200.).to_vec();
        faces.extend(wall(20.));
        faces.extend(wall(30.));
        let draws = vec![0, 0, 1, 1, 2, 2];
        let mut v = ViewExposure::new(
            &light,
            Seen::Faces(std::sync::Arc::new(faces.clone())),
            words,
        )
        .with_face_draws(draws.clone());
        let t0 = std::time::Instant::now();
        let (eye, look) = ([0.; 3], [10., 0., 0.]);
        // As loaded the panel is what the eye meets: only the ambient.
        let line = v.measure(eye, look, t0);
        assert!(line.contains("times 10.0000"), "{line}");
        // Both panels hidden: the far wall, lit; the change makes the view
        // due again after the period, without a move.
        let later = t0 + std::time::Duration::from_secs(1);
        assert!(!v.due(eye, look, later));
        v.set_drawn(DrawnNow {
            hidden: [1, 2].into(),
            ..DrawnNow::default()
        });
        assert!(v.due(eye, look, later));
        let line = v.measure(eye, look, later);
        assert!(!line.contains("times 10.0000"), "{line}");
        let lit = v.words[4 * 14];
        assert!(lit < 5., "{line}");
        assert!(!v.due(eye, look, later + std::time::Duration::from_secs(1)));
        // The second panel moved 300 units away (behind the far wall): the
        // same as hidden.
        let mut moved = DrawnNow {
            hidden: [1].into(),
            ..DrawnNow::default()
        };
        moved
            .moved
            .insert(2, [[1., 0., 0., 300.], [0., 1., 0., 0.], [0., 0., 1., 0.]]);
        let size = fo4_scene::camera::REFERENCE_SIZE;
        let cam =
            fo4_scene::camera::look_at(eye, look, fo4_scene::camera::reference_frustum(size), size)
                .unwrap();
        let grid = [16, 9];
        let seen = moved.seen(&faces, &draws, &cam, grid);
        assert!(seen.iter().all(|(p, _)| (p[0] - 200.).abs() < 1e-3));
        // Moved 10 units nearer it is met again, where it is drawn.
        moved
            .moved
            .insert(2, [[1., 0., 0., -10.], [0., 1., 0., 0.], [0., 0., 1., 0.]]);
        let seen = moved.seen(&faces, &draws, &cam, grid);
        assert!(seen.iter().all(|(p, _)| (p[0] - 20.).abs() < 1e-3));
        // A draw given anew (a skinned shape skinned again) is met by its
        // new faces only.
        let mut replaced = DrawnNow {
            hidden: [2].into(),
            ..DrawnNow::default()
        };
        replaced
            .replaced
            .insert(1, std::sync::Arc::new(wall(100.).to_vec()));
        let seen = replaced.seen(&faces, &draws, &cam, grid);
        assert!(seen.iter().all(|(p, _)| (p[0] - 100.).abs() < 1e-3));
        // As loaded, or without each face's draw, every face as before.
        assert_eq!(
            DrawnNow::default().seen(&faces, &draws, &cam, grid),
            fo4_render::seen_visible(&faces, &cam, grid)
        );
        assert_eq!(
            replaced.seen(&faces, &[], &cam, grid),
            fo4_render::seen_visible(&faces, &cam, grid)
        );
    }

    #[cfg(feature = "script-event")]
    #[test]
    fn a_skinned_platform_shape_goes_with_the_part_of_all_its_bones() {
        use fo4_play::elevator::{Members, PartMotion, Platform};
        let p = Platform {
            reference: fo4_plugin::FormKey {
                plugin: "a.esm".into(),
                object_id: 1,
            },
            space: fo4_plugin::FormKey {
                plugin: "a.esm".into(),
                object_id: 2,
            },
            model: "meshes/a/lift.nif".into(),
            set: vec![3, 4],
            second: 0.,
            moves_until: None,
            carried_until: None,
            carried_moving: false,
            carried_starts: None,
            started: None,
            after_activation: false,
            parts: vec![
                PartMotion {
                    members: Members::Deepest(3),
                    motion: fo4_walk::Motion::IDENTITY,
                    stored: None,
                    carries: false,
                },
                PartMotion {
                    members: Members::Deepest(4),
                    motion: fo4_walk::Motion::IDENTITY,
                    stored: None,
                    carries: false,
                },
            ],
        };
        let d = |chain: Vec<usize>, bones: Vec<Vec<usize>>| PlatformInstance {
            instance: 0,
            reference: p.reference.clone(),
            model: p.model.clone(),
            chain,
            bones,
            world: fo4_scene::transform::Transform::IDENTITY,
            nearest_part: false,
        };
        // Rigid: by its own chain.
        assert_eq!(
            platform_part(&p, &d(vec![0, 4, 9], vec![])),
            (Some(1), false)
        );
        assert_eq!(platform_part(&p, &d(vec![0, 9], vec![])), (None, false));
        // Skinned: its own chain is not read, its bones' are.
        let one = d(vec![0, 9], vec![vec![0, 3], vec![0, 3, 7]]);
        assert_eq!(platform_part(&p, &one), (Some(0), false));
        let split = d(vec![0, 3], vec![vec![0, 3], vec![0, 4]]);
        assert_eq!(platform_part(&p, &split), (None, true));
        let some_still = d(vec![0, 3], vec![vec![0, 3], vec![0, 8]]);
        assert_eq!(platform_part(&p, &some_still), (None, true));
        let all_still = d(vec![0, 3], vec![vec![0, 8], vec![0]]);
        assert_eq!(platform_part(&p, &all_still), (None, false));
        // A shape on a node a sequence sets (9) with no part of its own,
        // under the part of 4: still, or with the nearest part (the
        // rigid reading's), carried by 4's; a chain with no part above
        // its set node stays still either way.
        let p9 = Platform {
            set: vec![3, 4, 9],
            ..p.clone()
        };
        let own = d(vec![0, 4, 9], vec![]);
        assert_eq!(platform_part(&p9, &own), (None, false));
        let near = PlatformInstance {
            nearest_part: true,
            ..own
        };
        assert_eq!(platform_part(&p9, &near), (Some(1), false));
        let orphan = PlatformInstance {
            chain: vec![0, 9],
            ..near.clone()
        };
        assert_eq!(platform_part(&p9, &orphan), (None, false));
        // A skinned shape's bones read the same way.
        let bones = PlatformInstance {
            bones: vec![vec![0, 4, 9], vec![0, 4]],
            ..near
        };
        assert_eq!(platform_part(&p9, &bones), (Some(1), false));
    }

    #[test]
    fn falloff_and_palette_draws_carry_their_terms_and_need_their_data() {
        let falloff = fo4_render::Falloff {
            start_angle: 1.,
            stop_angle: 0.,
            start_opacity: 1.,
            stop_opacity: 0.,
        };
        let mut l = list();
        l.draws[1].falloff = Some(falloff);
        // Without normals the draw is refused, as by the CPU.
        let e = convert(&mut l, &RenderOptions::REFERENCE).err().unwrap();
        assert!(e.starts_with("RenderFalloffNormals"), "{e}");
        l.meshes[0].normals = Some(vec![[0., 0., 1.]; 3]);
        l.textures.push(Texture {
            mips: Vec::new(),
            width: 2,
            height: 1,
            rgba: vec![0., 0., 0., 0., 1., 1., 1., 1.],
            mip: 0,
            srgb: false,
        });
        l.draws[1].palette = Some(fo4_render::Palette {
            texture: 1,
            colour: false,
            alpha: true,
        });
        let scene = convert(&mut l, &RenderOptions::REFERENCE).unwrap();
        assert_eq!(
            scene.instances.iter().map(|i| i.tag).collect::<Vec<_>>(),
            [7, 8, 9]
        );
        assert_eq!(scene.meshes[0].normals.as_ref().unwrap()[0], [0., 0., 1.]);
        let s = &scene.surfaces[scene.instances[1].surface];
        assert_eq!(s.params.falloff, Some([1., 0., 1., 0.]));
        assert_eq!(s.params.palette, 2);
        let palette = s.palette.unwrap();
        assert_eq!(scene.textures[palette].width, 2);
        assert_ne!(palette, s.texture);
        // The other draws keep their shared surface without either term.
        let plain = &scene.surfaces[scene.instances[0].surface];
        assert_eq!((plain.params.falloff, plain.palette), (None, None));
        assert_ne!(scene.instances[0].surface, scene.instances[1].surface);
        // A soft depth is its surface's last word, 0 without one, and
        // gives the draw a surface of its own.
        assert_eq!(plain.params.bits()[PARAM_WORDS - 1], 0);
        let mut l = list();
        l.draws[2].soft_depth = Some(2048.);
        let soft = convert(&mut l, &RenderOptions::REFERENCE).unwrap();
        let s = &soft.surfaces[soft.instances[2].surface];
        assert_eq!(s.params.soft_depth, Some(2048.));
        assert_eq!(s.params.bits()[PARAM_WORDS - 1], 2048f32.to_bits());
        assert_ne!(soft.instances[2].surface, soft.instances[0].surface);
        // A palette kept as stored blocks is refused: the lookup reads
        // decoded texels.
        let mut l = list();
        l.draws[0].palette = Some(fo4_render::Palette {
            texture: 5,
            colour: true,
            alpha: false,
        });
        let e = convert(&mut l, &RenderOptions::REFERENCE).err().unwrap();
        assert!(e.starts_with("RenderPaletteTexture"), "{e}");
    }

    #[test]
    fn stored_blocks_are_moved_and_carry_their_opaque_alpha() {
        let mut l = list();
        l.textures.push(Texture {
            mips: Vec::new(),
            width: 8,
            height: 4,
            rgba: Vec::new(),
            mip: 1,
            srgb: false,
        });
        l.blocks.insert(
            1,
            fo4_render::Blocks {
                format: BlockFormat::Bc1,
                levels: 3,
                bytes: (0..32).collect(),
                opaque: true,
            },
        );
        l.draws[2].texture = 1;
        let scene = convert(&mut l, &RenderOptions::REFERENCE).unwrap();
        let t = &scene.textures[1];
        assert_eq!(
            (t.width, t.height, t.levels, t.format, t.opaque),
            (8, 4, 3, TexelFormat::Blocks(BlockFormat::Bc1), true)
        );
        assert_eq!(t.bytes, (0..32).collect::<Vec<u8>>());
        assert!(l.blocks[&1].bytes.is_empty());
        assert!(
            scene.surfaces[scene.instances[2].surface]
                .params
                .opaque_texture
        );
        assert!(
            !scene.surfaces[scene.instances[0].surface]
                .params
                .opaque_texture
        );
        assert_eq!(scene.textures[0].format, TexelFormat::Rgba16Float);
        // Blocks that do not fit their texture are refused.
        let mut bad = list();
        bad.blocks.insert(
            0,
            fo4_render::Blocks {
                format: BlockFormat::Bc1,
                levels: 1,
                bytes: vec![0; 8],
                opaque: false,
            },
        );
        assert!(convert(&mut bad, &RenderOptions::REFERENCE)
            .err()
            .unwrap()
            .contains("InvalidBlockTexture"));
    }

    #[test]
    fn alpha_fields_follow_the_cpu_reading() {
        let scene = convert(&mut list(), &RenderOptions::REFERENCE).unwrap();
        let tested = &scene.surfaces[scene.instances[0].surface];
        assert_eq!(tested.params.test_function, TEST_REFERENCE_THRESHOLD);
        assert_eq!(tested.params.test_ref, 128.);
        assert_eq!(tested.params.uv_scale, [2., 1.]);
        assert_eq!(tested.params.uv_offset, [0.25, 0.]);
        assert_eq!(tested.key.blend, None);
        assert!(!tested.params.skip_zero_alpha);
        let blended = &scene.surfaces[scene.instances[2].surface];
        assert_eq!(blended.params.test_function, TEST_ALWAYS);
        assert_eq!(
            blended.key.blend,
            Some((BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha))
        );
        assert!(blended.params.skip_zero_alpha);
        let nif = surface_params(alpha(0, 0, 0, Some((10, Some(4)))), [0.; 2], [1.; 2]);
        assert_eq!(nif.test_function, 4);
    }

    #[test]
    fn culling_follows_the_cpu_option_and_its_errors() {
        let mut options = RenderOptions::REFERENCE;
        let scene = convert(&mut list(), &options).unwrap();
        assert!(scene.surfaces.iter().all(|s| !s.key.cull_back));
        options.backface_cull = true;
        let scene = convert(&mut list(), &options).unwrap();
        assert!(scene.surfaces.iter().all(|s| s.key.cull_back));
        let mut undeclared = list();
        undeclared.draws[0].sidedness = Sidedness::default();
        let e = convert(&mut undeclared, &options).err().unwrap();
        assert!(e.contains("MissingCullDeclarations"), "{e}");
    }

    #[test]
    fn overlay_draws_get_their_own_surface_and_keep_the_old_hash_otherwise() {
        use std::hash::{BuildHasher, Hash, Hasher};
        let mut l = list();
        l.overlays = vec![2];
        let scene = convert(&mut l, &RenderOptions::REFERENCE).unwrap();
        let keys: Vec<_> = scene
            .instances
            .iter()
            .map(|i| scene.surfaces[i.surface].key.overlay)
            .collect();
        assert_eq!(keys, [false, false, true]);
        for bad in [vec![2, 2], vec![3]] {
            l.overlays = bad;
            let e = convert(&mut l, &RenderOptions::REFERENCE).err().unwrap();
            assert!(e.contains("InvalidOverlayDraws"), "{e}");
        }
        // Without overlay the key hashes as the two-field key did, so the
        // pipelines of a list without overlays are unchanged.
        let state = std::hash::RandomState::new();
        let key = SurfaceKey {
            blend: Some((BlendFactor::SrcAlpha, BlendFactor::One)),
            cull_back: true,
            overlay: false,
        };
        let a = state.hash_one(key);
        let mut b = state.build_hasher();
        key.blend.hash(&mut b);
        key.cull_back.hash(&mut b);
        assert_eq!(a, b.finish());
        let c = state.hash_one(SurfaceKey {
            overlay: true,
            ..key
        });
        assert_ne!(a, c);
    }

    #[test]
    fn cpu_refusals_are_refusals_here() {
        let mut bad = list();
        bad.meshes[0].triangles[0][2] = 3;
        assert!(convert(&mut bad, &RenderOptions::REFERENCE)
            .err()
            .unwrap()
            .contains("RenderVertexIndex"));
        let mut bad = list();
        bad.draws[0].alpha.source = 11;
        bad.draws[0].alpha.enabled = 1;
        assert!(convert(&mut bad, &RenderOptions::REFERENCE).is_err());
        let mut gap = list();
        gap.textures[0].mips[0].mip = 2;
        gap.textures[0].mips[0].width = 1;
        assert!(convert(&mut gap, &RenderOptions::REFERENCE).is_err());
        let mut nearest = RenderOptions::REFERENCE;
        nearest.bilinear = false;
        assert!(convert(&mut list(), &nearest).is_err());
    }

    #[test]
    fn every_cpu_blend_code_has_a_factor() {
        let expected = [
            BlendFactor::One,
            BlendFactor::Zero,
            BlendFactor::Src,
            BlendFactor::OneMinusSrc,
            BlendFactor::Dst,
            BlendFactor::OneMinusDst,
            BlendFactor::SrcAlpha,
            BlendFactor::OneMinusSrcAlpha,
            BlendFactor::DstAlpha,
            BlendFactor::OneMinusDstAlpha,
            BlendFactor::SrcAlphaSaturated,
        ];
        for (code, want) in expected.iter().enumerate() {
            assert_eq!(blend_factor(code as u32).unwrap(), *want);
        }
        assert!(blend_factor(11).is_err());
    }

    /// A door leaf skinned to one bone that its Open turns a quarter about
    /// Z (`play_door_skin_posed_v1`): the open mesh's vertex and normal are
    /// turned with it.
    #[test]
    fn a_door_leaf_mesh_posed_open_turns_its_vertices_and_normals() {
        use fo4_scene::actor::pose::{Affine, SkinnedShape, SkinnedVertex};
        let rest = vec![Affine::IDENTITY];
        let open = vec![Affine {
            rows: [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]],
            ..Affine::IDENTITY
        }];
        let leaf = SkinnedShape {
            bones: vec![(b"leaf".to_vec(), Affine::IDENTITY)],
            vertices: vec![SkinnedVertex {
                position: [10., 0., 0.],
                weights: [1., 0., 0., 0.],
                bones: [0; 4],
            }],
        };
        let (p, n) = door_open_mesh(&leaf, &rest, &open, Some(&[[1., 0., 0.]]));
        assert!(
            (p[0][0]).abs() < 1e-6 && (p[0][1] - 10.).abs() < 1e-6,
            "{p:?}"
        );
        let n = n.unwrap();
        assert!(
            (n[0][0]).abs() < 1e-6 && (n[0][1] - 1.).abs() < 1e-6,
            "{n:?}"
        );
        // At rest nothing turns.
        let (p, n) = door_open_mesh(&leaf, &rest, &rest, Some(&[[1., 0., 0.]]));
        assert_eq!((p, n), (vec![[10., 0., 0.]], Some(vec![[1., 0., 0.]])));
    }
}
