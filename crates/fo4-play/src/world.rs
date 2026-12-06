//! The walking world of a cell for the play mode: the placed collision of
//! the cell and the cells about it with their terrain (what `play_run` has
//! walked on since the live window step), and, for the live world
//! ([`crate::live`]), the collision of the references the run may enable
//! (the cell's initially disabled references and the instances an enable
//! parent disables at load) kept apart, each reference's enable chain and
//! stored position, and the load doors among the loaded references.
use crate::live::{Piece, RefInfo};
use crate::pick;
use fo4_core::{Budget, Manifest};
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::timeline::norm;
use fo4_scene::{Loader, RuleLevel};
use fo4_vfs::Vfs;
use fo4_walk::World;
use std::collections::{BTreeMap, BTreeSet};

type E = Box<dyn std::error::Error>;

/// The grid square of an exterior cell, world units.
pub const CELL_SIZE: f64 = 4096.0;

/// The record flag of a box's base that makes the box solid in the walking
/// world under `play_collision_marker_boxes_v1`: set on the collision
/// marker's base, absent from the base of the light volumes that store the
/// same box primitive.
pub const BOX_OBSTACLE_FLAG: u32 = 0x0200_0000;

/// The collision layer words (a placed reference's `XTRI`) read under
/// `play_collision_marker_box_layer_passed_v1` as layers a walking
/// character passes through: 39 to 44 and 49 in the engine's layer list as
/// prior knowledge has it (camera pick, item pick, line of sight, path
/// pick, two custom picks; the navigation cutter).
pub const PASSED_LAYERS: [u32; 7] = [39, 40, 41, 42, 43, 44, 49];

/// The collision layer index of a walking character's body under
/// `play_collision_marker_box_layer_records_v1`: the character
/// controller's layer in the engine's layer list as prior knowledge has it.
pub const CHARACTER_LAYER: u32 = 30;

/// The layers a box's collision layer word is passed on: the constant
/// [`PASSED_LAYERS`], or the set the load order's layer records give
/// ([`passed_layers_from_records`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Passed {
    Constant,
    Records(BTreeSet<u32>),
}

impl Passed {
    /// Whether a box storing layer word `w` stays out.
    pub fn contains(&self, w: u32) -> bool {
        match self {
            Passed::Constant => PASSED_LAYERS.contains(&w),
            Passed::Records(set) => set.contains(&w),
        }
    }
}

/// The passed layers the load order's collision layer records give under
/// `play_collision_marker_box_layer_records_v1`: the index of every layer
/// record that the record of index [`CHARACTER_LAYER`] does not list as one
/// it collides with (`CNAM`; `fo4_plugin::coll`). `None` when the load
/// order holds no layer record or none of that index; a record that does
/// not read is an error.
pub fn passed_layers_from_records(store: &Store, b: &Budget) -> Result<Option<BTreeSet<u32>>, E> {
    let layers = fo4_plugin::coll::read_all(store, b)?;
    Ok(passed_from_relation(&fo4_plugin::coll::relation(&layers)?))
}

/// [`passed_layers_from_records`] from the layers' relation by index
/// (`fo4_plugin::coll::relation`).
pub fn passed_from_relation(relation: &BTreeMap<u32, BTreeSet<u32>>) -> Option<BTreeSet<u32>> {
    let listed = relation.get(&CHARACTER_LAYER)?;
    Some(
        relation
            .keys()
            .copied()
            .filter(|i| !listed.contains(i))
            .collect(),
    )
}

/// How a records' passed set differs from [`PASSED_LAYERS`]: the constant's
/// words the records do not pass (boxes that would stand), and the words
/// the records pass that the constant does not (boxes that would stay out).
pub fn passed_difference(records: &BTreeSet<u32>) -> (Vec<u32>, Vec<u32>) {
    let constant: BTreeSet<u32> = PASSED_LAYERS.into_iter().collect();
    (
        constant.difference(records).copied().collect(),
        records.difference(&constant).copied().collect(),
    )
}

/// Why a collision marker's box `mb`, whose base's record flags are
/// `base_flags`, stays out of the walking world under
/// `play_collision_marker_boxes_v1` (its base lacks the obstacle flag, or
/// it is placed initially disabled or under an enable parent) and, with
/// `layers` (`play_collision_marker_box_layer_passed_v1`,
/// `--play-marker-box-layers`), when its reference's `XTRI` word is one of
/// [`PASSED_LAYERS`]; `None`: it stands. A box storing no `XTRI` stands.
pub fn marker_box_left_out(
    base_flags: Option<u32>,
    mb: &fo4_walk::platform::MarkerBox,
    layers: bool,
) -> Option<&'static str> {
    marker_box_left_out_with(base_flags, mb, layers.then_some(&Passed::Constant))
}

/// [`marker_box_left_out`] with the passed layers given: `None` reads no
/// layer word, [`Passed::Records`] the set the layer records give
/// (`play_collision_marker_box_layer_records_v1`).
pub fn marker_box_left_out_with(
    base_flags: Option<u32>,
    mb: &fo4_walk::platform::MarkerBox,
    passed: Option<&Passed>,
) -> Option<&'static str> {
    if base_flags.is_none_or(|f| f & BOX_OBSTACLE_FLAG == 0) {
        return Some("their base does not carry the obstacle flag");
    }
    if let Some(p) = passed {
        if mb.layer.is_some_and(|w| p.contains(w)) {
            return Some(match p {
                Passed::Constant => {
                    "their collision layer word is one a walking character passes (39 to 44, 49)"
                }
                Passed::Records(_) => "their collision layer word is one the layer records do not list with the character's layer",
            });
        }
    }
    if mb.initially_disabled || mb.enable_parent {
        return Some("initially disabled or under an enable parent");
    }
    None
}

/// What [`build`] reads besides the walking world itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Exterior cells about the cell (grid steps), with their terrain.
    pub around: u32,
    /// Read what the live world needs ([`Built::live`]).
    pub live: bool,
    /// Read the load doors among the loaded references ([`Built::doors`]).
    pub doors: bool,
    /// The drawing side's collision readiness readings the cell build
    /// takes (`fo4_scene::readiness::Switches`, given to the loader with
    /// `Loader::set_collision_switches`; `--play-collision-off-chain`,
    /// `--play-collision-reference-alpha`, `--play-collision-static-fields`).
    /// All off: the loader's default.
    pub collision: fo4_scene::readiness::Switches,
    /// An enable parent chain left open only by records below its root
    /// carrying their own flag 0x800, each agreeing with the chain, decides
    /// the reference's collision as for any other chain
    /// (`xesp_child_flag_agrees_chain_v1`, given to the loader with
    /// `Loader::set_collision_child_flag_agrees`;
    /// `--play-collision-child-flag-agrees`). Off: the loader's default.
    pub child_flag_agrees: bool,
    /// The boxes of the collision markers among the loaded references and
    /// the worldspace's persistent references nearby stand in the walking
    /// world as those references' collision (`play_collision_marker_boxes_v1`
    /// over `walk_collision_marker_box_v1`; `--play-marker-boxes`). Off: no
    /// box, as before.
    pub marker_boxes: bool,
    /// With [`Options::marker_boxes`], a box whose reference's collision
    /// layer word (`XTRI`) is one of [`PASSED_LAYERS`] is left out
    /// (`play_collision_marker_box_layer_passed_v1`,
    /// `--play-marker-box-layers`). Off: every box of the obstacle base
    /// stands, as before.
    pub marker_box_layers: bool,
    /// With [`Options::marker_box_layers`], the passed layers are those the
    /// load order's collision layer records give
    /// ([`passed_layers_from_records`],
    /// `play_collision_marker_box_layer_records_v1`,
    /// `--play-marker-box-layer-records`), [`PASSED_LAYERS`] when they give
    /// none. Off: [`PASSED_LAYERS`], as before.
    pub marker_box_layer_records: bool,
    /// The boxes of the loaded doors' object bounds, kept in the live
    /// world's dormant piece and shown while the run's scripts hold the
    /// door closed with its activation blocked
    /// (`play_door_closed_blocked_holds_v1`, `--play-held-doors`; with
    /// [`Options::live`]). Off: none, as before.
    pub held_doors: bool,
    /// With [`Options::held_doors`], the held doors whose reference stores
    /// no `ONAM` are read as closed at load ([`Built::closed_at_load`];
    /// `play_door_closed_at_load_v1`, `--play-held-doors-at-load`). Off:
    /// none, as before.
    pub held_at_load: bool,
    /// A loaded door whose collision the readiness refuses stands in the
    /// walking world by its model's collision in its open pose: the parts
    /// no controller sequence moves (its frame) as stored, the parts a
    /// sequence moves where the model's sequence named Open leaves them;
    /// a door with no frame stays out (`play_door_collision_open_pose_v1`,
    /// `--play-door-open-collision`,
    /// [`crate::elevator::open_door_collision`]). Off: no door collision,
    /// as before.
    pub door_open: bool,
    /// With [`Options::held_doors`], a held door whose reference stores
    /// `ONAM` (published as open by default) and whose collision is not in
    /// the walking world is open for the held doors' reading from load
    /// ([`Built::stored_open`]; `play_door_stored_open_v1`,
    /// `--play-door-stored-open`). Off: such a door has no state at load,
    /// as before.
    pub stored_open: bool,
    /// With [`Options::door_open`], a door whose model's sequence named
    /// Open moves only skinned shapes is not kept in
    /// [`Built::drawn_still`]: a window that poses such a door's skinned
    /// shapes by the bones that sequence moves draws it as it stands
    /// (`play_door_skin_posed_v1`, `--play-door-skin-posed`). Off: such a
    /// door is kept there, as in the fifty-third round.
    pub door_skin_posed: bool,
    /// With [`Options::door_skin_posed`] and [`Options::held_doors`], a
    /// door whose model's sequence named Open moves only skinned shapes is
    /// held, while the held doors' reading holds it, by its moving
    /// collision parts as stored (where the drawn leaf stands shut) in
    /// place of the box of its object bounds, and its parts in their open
    /// pose are out of the walking world meanwhile ([`Built::open_leaves`];
    /// `play_door_shut_leaf_collision_v1`, `--play-door-shut-leaf`). Off:
    /// the box, with the open pose standing too, as in the fifty-fourth
    /// round.
    pub door_shut_leaf: bool,
    /// With [`Options::around`] above 0, the worldspace's persistent
    /// references standing in the loaded grid squares join the cell build
    /// before its collision is read, as the drawing joins them
    /// (`fo4_scene::grid::absorb_persistent`): their collision stands in
    /// the walking world as any loaded reference's, under the same
    /// readiness (`play_world_persistent_refs_walk_in_square_v1`,
    /// `--play-collision-persistent`). Off: a cell build reads its own
    /// groups only, as before.
    pub persistent: bool,
    /// The placed references whose base is a movable static (MSTT) and
    /// whose object bounds, placed, are at most [`LIGHT_MOVABLE_MAX`] along
    /// every axis ([`light_movable`]) have no collision in the walking
    /// world: the walker passes them; the drawing keeps them
    /// (`play_light_movable_static_passed_v1`, `--play-light-movables`).
    /// Off: their collision stands, as before.
    pub light_movables: bool,
    /// The statics whose model is a leaf (`fo4_scene::leaf::read`) are
    /// listed with their placed object bounds ([`Built::leaves`]) for the
    /// live world, which takes a leaf's own collision out while the
    /// collision marker boxes meeting it are all down
    /// (`play_static_leaf_collision_follows_drawing_v1`,
    /// `--play-static-leaf-collision`). Off: none listed, as before.
    pub static_leaves: bool,
}

/// The longest extent (world units, along each of the object bounds' axes,
/// times the reference's scale) a movable static may have for
/// `play_light_movable_static_passed_v1` to let the walker pass it: an
/// assumption standing in for a mass the project does not read (the
/// physics system's mass properties are stored in a layout no public source
/// gives). A traffic cone's bounds are about 43 by 43 by 45.
pub const LIGHT_MOVABLE_MAX: f64 = 64.0;

/// Whether a placed reference is a light movable static under
/// `play_light_movable_static_passed_v1`: its base's record is a movable
/// static (`MSTT`) and its object bounds (OBND, six i16: low and high
/// corner in model units) times the reference's scale are at most
/// [`LIGHT_MOVABLE_MAX`] along each axis. `None` bounds: not light (its
/// size is not known).
pub fn light_movable(signature: [u8; 4], bounds: Option<[i16; 6]>, scale: f64) -> bool {
    let Some(b) = bounds else {
        return false;
    };
    signature == *b"MSTT"
        && (0..3).all(|i| {
            let d = (f64::from(b[i + 3]) - f64::from(b[i])).abs() * scale.abs();
            d <= LIGHT_MOVABLE_MAX
        })
}

/// The light movable statics among `instances` (normalised keys) under
/// `play_light_movable_static_passed_v1` ([`light_movable`]).
pub fn light_movables(instances: &[fo4_scene::Instance]) -> std::collections::BTreeSet<FormKey> {
    instances
        .iter()
        .filter(|i| {
            i.base.as_ref().is_some_and(|b| {
                light_movable(
                    b.record.signature,
                    b.common.bounds,
                    f64::from(i.reference.data.scale.unwrap_or(1.0)),
                )
            })
        })
        .map(|i| norm(&i.reference.key))
        .collect()
}

/// Takes the placed shapes of the references `out` names (normalised keys)
/// out of a cell's collision before its walking world is built: (the
/// references that had shapes, the number of shapes left out).
pub fn leave_out_references(
    c: &mut fo4_scene::collision::CellCollision,
    out: &std::collections::BTreeSet<FormKey>,
) -> (std::collections::BTreeSet<FormKey>, u64) {
    let placements = &c.placements;
    let before = c.instances.len();
    let mut passed = std::collections::BTreeSet::new();
    c.instances.retain(
        |ci| match placements.get(ci.placement).map(|p| norm(&p.reference)) {
            Some(r) if out.contains(&r) => {
                passed.insert(r);
                false
            }
            _ => true,
        },
    );
    (passed, (before - c.instances.len()) as u64)
}

/// A placed door whose `XTEL` names a door: where it takes the player
/// (`world_load_door_xtel_v1`'s reading of the subrecord).
#[derive(Debug, Clone, PartialEq)]
pub struct LoadDoor {
    /// The door the `XTEL` names.
    pub to: FormKey,
    /// The space of that door: its interior cell, or the worldspace of its
    /// exterior cell.
    pub space: FormKey,
    /// The teleport position and rotation the `XTEL` stores.
    pub pos: [f64; 3],
    pub rot: [f64; 3],
}

/// The walking world of a cell and what goes with it.
#[derive(Clone)]
pub struct Built {
    /// The cell the world was built about and its space (the worldspace of
    /// an exterior cell, else the cell).
    pub cell: FormKey,
    pub space: FormKey,
    /// The walking world, exactly as `play_run` built it before the live
    /// world: the cell's placed collision, then the terrain.
    pub world: World,
    /// The placed reference of each source of `world`.
    pub refs: Vec<Option<FormKey>>,
    /// The object bounds of the references with no collision in `world`.
    pub boxes: pick::Boxes,
    /// A report of what was built.
    pub report: String,
    /// With [`Options::live`]: the collision of the references the run may
    /// enable (one piece) and every reference's chain and stored place.
    pub live: Option<(Piece, BTreeMap<FormKey, RefInfo>)>,
    /// With [`Options::doors`]: the load doors among the loaded references
    /// (instances and initially disabled ones), by reference.
    pub doors: BTreeMap<FormKey, LoadDoor>,
    /// Counts of what was read, by text.
    pub counts: BTreeMap<String, u64>,
    /// Sources of `world` the activation's ray passes through: the
    /// collision markers' boxes (`play_collision_marker_boxes_v1`), which
    /// stop the walker, not the eye.
    pub unpicked: Vec<u32>,
    /// With [`Options::held_doors`]: each loaded door's box sources in the
    /// dormant piece ([`held_door_corners`]), by door.
    pub held: BTreeMap<FormKey, Vec<u32>>,
    /// With [`Options::held_at_load`]: of `held`, the doors whose
    /// reference stores no `ONAM` (closed at load).
    pub closed_at_load: std::collections::BTreeSet<FormKey>,
    /// With [`Options::door_open`]: the doors whose collision stands in
    /// `world` in its open pose (normalised keys).
    pub open_pose: std::collections::BTreeSet<FormKey>,
    /// Of `open_pose`, the doors whose model's sequence named Open moves
    /// no drawn shape without a skin, with where their moving parts stand
    /// as stored ([`crate::elevator::OpenDoor::drawn_still`]).
    pub drawn_still: BTreeMap<FormKey, [f64; 3]>,
    /// With [`Options::door_shut_leaf`]: by door, the sources of `world`
    /// that are its parts in their open pose, out of the walking world
    /// while the held doors' reading holds the door; that door's `held`
    /// sources are its parts as stored (`play_door_shut_leaf_collision_v1`).
    pub open_leaves: BTreeMap<FormKey, Vec<u32>>,
    /// With [`Options::stored_open`]: of `held`, the doors whose reference
    /// stores `ONAM` (normalised keys), open for the held doors' reading
    /// from load (`play_door_stored_open_v1`).
    pub stored_open: std::collections::BTreeSet<FormKey>,
    /// With [`Options::light_movables`]: the light movable statics whose
    /// collision the build left out (`play_light_movable_static_passed_v1`).
    pub light_passed: std::collections::BTreeSet<FormKey>,
    /// The grid squares of an exterior build whose terrain was built (the
    /// cell's and its searched neighbours'), for the walker's hold at the
    /// land's edge (`play_walk_held_at_land_edge_v1`); `None` when the
    /// neighbours were not searched (an interior cell, no grid).
    pub land: Option<std::collections::BTreeSet<[i32; 2]>>,
    /// With [`Options::static_leaves`]: the loaded statics whose model is
    /// a leaf, by reference, with their placed object bounds (world axes,
    /// min and max).
    pub leaves: BTreeMap<FormKey, ([f64; 3], [f64; 3])>,
}

/// The placed object bounds of an instance (the box of its base's OBND
/// corners placed by the reference's transform and scale, world axes).
fn placed_bounds(i: &fo4_scene::Instance) -> Option<([f64; 3], [f64; 3])> {
    let o = i.base.as_ref()?.common.bounds?;
    let t = i.reference.data.transform?;
    let r =
        fo4_scene::transform::Transform::euler(t, i.reference.data.scale.unwrap_or(1.0)).ok()?;
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for k in 0..8 {
        let c = [0, 1, 2].map(|a| f64::from(o[a + if k & (1 << a) != 0 { 3 } else { 0 }]));
        let w = r.apply(c);
        for a in 0..3 {
            min[a] = min[a].min(w[a]);
            max[a] = max[a].max(w[a]);
        }
    }
    Some((min, max))
}

/// The loaded statics of `scene` whose model is a leaf
/// (`fo4_scene::leaf::read`), with their placed object bounds.
fn static_leaves(
    scene: &fo4_scene::Scene,
    loader: &Loader<'_>,
    b: &Budget,
) -> BTreeMap<FormKey, ([f64; 3], [f64; 3])> {
    let mut out = BTreeMap::new();
    for i in &scene.instances {
        let Some(base) = &i.base else { continue };
        if base.record.signature != *b"STAT" || i.editor_marker {
            continue;
        }
        let Some(&asset) = base.assets.first() else {
            continue;
        };
        let is_leaf = loader
            .assets
            .with_decoded(asset, &b.child(), |d| {
                let fo4_scene::DecodedAsset::Model(n) = d else {
                    return Ok(false);
                };
                Ok(fo4_scene::leaf::read(&n, b)?.is_ok())
            })
            .unwrap_or(false);
        if let (true, Some(bounds)) = (is_leaf, placed_bounds(i)) {
            out.insert(norm(&i.reference.key), bounds);
        }
    }
    out
}

/// Whether the placed reference `key` stores an `ONAM` subrecord (the
/// field xEdit publishes as "Open by Default"; `spec/record-layouts.tsv`,
/// `REFR.ONAM`, no bytes): `None` when the record does not read.
pub fn stores_onam(store: &Store, key: &FormKey, b: &Budget) -> Option<bool> {
    let (r, _) = store.raw_with_plugin(key, b).ok()??;
    Some(r.subrecords.iter().any(|s| &s.signature == b"ONAM"))
}

/// The eight corners of a door's box under `play_door_closed_blocked_holds_v1`:
/// its base's object bounds (`lo`, `hi`, the model's units) placed by the
/// reference's transform.
pub fn held_door_corners(
    frame: fo4_scene::transform::Transform,
    lo: [f64; 3],
    hi: [f64; 3],
) -> [[f64; 3]; 8] {
    std::array::from_fn(|k| {
        let pick = |i: usize| if k & (1 << i) != 0 { hi[i] } else { lo[i] };
        frame.apply([pick(0), pick(1), pick(2)])
    })
}

/// The cell under a point: the interior cell itself, or the exterior cell
/// of the worldspace whose grid square holds it.
pub fn start_cell(store: &Store, space: &FormKey, pos: [f64; 3], b: &Budget) -> Result<FormKey, E> {
    match store.signature(space) {
        Some(s) if s == *b"CELL" => Ok(space.clone()),
        Some(s) if s == *b"WRLD" => {
            let g = square(pos);
            for c in store.cells() {
                if store.world(&c).as_ref() != Some(space) {
                    continue;
                }
                if fo4_scene::grid::grid_of(store, &c, &b.child())? == Some(g) {
                    return Ok(c);
                }
            }
            Err(format!("PlayStartCell: no exterior cell at grid {g:?}").into())
        }
        _ => Err("PlayStartCell: the track's space names no winning CELL or WRLD".into()),
    }
}

/// The middle of an exterior grid square, on the ground plane (where the
/// build-ahead thread finds a square's cell, [`start_cell`]).
pub fn square_middle(sq: [i32; 2]) -> [f64; 3] {
    [
        (f64::from(sq[0]) + 0.5) * CELL_SIZE,
        (f64::from(sq[1]) + 0.5) * CELL_SIZE,
        0.0,
    ]
}

/// The exterior grid square holding a position.
pub fn square(p: [f64; 3]) -> [i32; 2] {
    [
        (p[0] / CELL_SIZE).floor() as i32,
        (p[1] / CELL_SIZE).floor() as i32,
    ]
}

/// The space a placed reference stands in: its interior cell, or the
/// worldspace of its exterior cell.
pub fn space_of(store: &Store, k: &FormKey) -> Option<FormKey> {
    let w = store.overrides().winner(k)?;
    let cell = store.placement_cell_of(w)?;
    match store.world(&cell) {
        Some(world) => Some(world),
        None => Some(cell),
    }
}

/// The centre of a placed reference's object bounds (its base's OBND, six
/// i16: the low and high corner in model units) placed by its stored
/// transform and scale; its stored position when the base has no bounds.
/// `None` when the reference has no placement.
pub fn bounds_centre(store: &Store, k: &FormKey, b: &Budget) -> Option<[f64; 3]> {
    let r = store.get::<fo4_plugin::typed::Refr>(k, b).ok()??;
    let t = r.data.transform?;
    let scale = r.data.scale.unwrap_or(1.0);
    let at = [t[0], t[1], t[2]].map(f64::from);
    let base = r.data.base.as_ref().and_then(|f| f.key.clone());
    let local = base
        .and_then(|base| store.raw(&base, b).ok().flatten())
        .and_then(|rec| {
            let s = rec.subrecords.iter().find(|s| s.signature == *b"OBND")?;
            let d = rec.data(s);
            (d.len() == 12).then(|| {
                let v: Vec<f64> = (0..6)
                    .map(|i| f64::from(i16::from_le_bytes([d[2 * i], d[2 * i + 1]])))
                    .collect();
                [
                    (v[0] + v[3]) / 2.0,
                    (v[1] + v[4]) / 2.0,
                    (v[2] + v[5]) / 2.0,
                ]
            })
        });
    match local {
        Some(c) => fo4_scene::transform::Transform::euler(t, scale)
            .ok()
            .map(|f| f.apply(c)),
        None => Some(at),
    }
}

/// A placed reference's object bounds (its base's OBND, six i16: the low
/// and high corner in model units) and the reference's stored transform
/// and scale that place them.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundsBox {
    pub frame: fo4_scene::transform::Transform,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

impl BoundsBox {
    /// Whether the horizontal place of `p` (world units) stands inside the
    /// box widened by `margin` world units on every side, read in the
    /// box's own axes (heights not read: the feet may stand below the
    /// box's floor).
    pub fn holds(&self, p: [f64; 3], margin: f64) -> bool {
        let f = &self.frame;
        if !(f.scale.is_finite() && f.scale > 0.0) {
            return false;
        }
        let d = [
            p[0] - f.translation[0],
            p[1] - f.translation[1],
            p[2] - f.translation[2],
        ];
        // `Transform::apply` gives world = t + s R^T p: the local point is
        // R d / s.
        let local: [f64; 3] =
            std::array::from_fn(|j| (0..3).map(|i| f.rotation[j][i] * d[i]).sum::<f64>() / f.scale);
        let m = margin / f.scale;
        (0..2).all(|k| local[k] >= self.lo[k] - m && local[k] <= self.hi[k] + m)
    }
}

/// A placed reference's [`BoundsBox`]; `None` when it has no placement or
/// its base no usable bounds.
pub fn bounds_box(store: &Store, k: &FormKey, b: &Budget) -> Option<BoundsBox> {
    let r = store.get::<fo4_plugin::typed::Refr>(k, b).ok()??;
    let t = r.data.transform?;
    let scale = r.data.scale.unwrap_or(1.0);
    let base = r.data.base.as_ref().and_then(|f| f.key.clone())?;
    let rec = store.raw(&base, b).ok().flatten()?;
    let s = rec.subrecords.iter().find(|s| s.signature == *b"OBND")?;
    let d = rec.data(s);
    if d.len() != 12 {
        return None;
    }
    let v: Vec<f64> = (0..6)
        .map(|i| f64::from(i16::from_le_bytes([d[2 * i], d[2 * i + 1]])))
        .collect();
    let (lo, hi) = ([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
    if (0..3).any(|i| hi[i] < lo[i]) {
        return None;
    }
    let frame = fo4_scene::transform::Transform::euler(t, scale).ok()?;
    Some(BoundsBox { frame, lo, hi })
}

fn bump(counts: &mut BTreeMap<String, u64>, k: &str) {
    *counts.entry(k.to_string()).or_default() += 1;
}

/// The load door a placed reference is: a door base and an `XTEL` whose
/// door resolves to a placed reference with a space; `Ok(None)` when it is
/// not one.
pub fn load_door(store: &Store, key: &FormKey, b: &Budget) -> Result<Option<LoadDoor>, String> {
    let Some((r, plugin)) = store.raw_with_plugin(key, b).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let Some(tp) = fo4_vm::track::teleport_of(store, &r, plugin).map_err(String::from)? else {
        return Ok(None);
    };
    let base = fo4_vm::bind::base_of(store, key, b).ok().flatten();
    if base.and_then(|k| store.signature(&k)) != Some(*b"DOOR") {
        return Err("an XTEL on a reference whose base is not a door".into());
    }
    let space = space_of(store, &tp.door).ok_or("the XTEL's door is not placed in a cell")?;
    Ok(Some(LoadDoor {
        to: tp.door,
        space: norm(&space),
        pos: tp.pos,
        rot: tp.rot,
    }))
}

/// The worldspace's persistent references (those of its cells' persistent
/// groups) standing within `radius` grid squares of the square `centre`.
pub fn persistent_refs(
    store: &Store,
    space: &FormKey,
    centre: [i32; 2],
    radius: i32,
    b: &Budget,
) -> Result<Vec<FormKey>, E> {
    let mut out = Vec::new();
    for c in store.cells() {
        if store.world(&c).map(|w| norm(&w)) != Some(norm(space)) {
            continue;
        }
        let cb = b.child();
        let ch = store.children(&c, &cb)?;
        for kid in ch.active.iter().chain(&ch.disabled) {
            if kid.group_kind != 8 || kid.signature != *b"REFR" {
                continue;
            }
            let rb = b.child();
            let Some(r) = store.get::<fo4_plugin::typed::Refr>(&kid.key, &rb)? else {
                continue;
            };
            let Some(t) = r.data.transform else { continue };
            let sq = square([t[0], t[1], t[2]].map(f64::from));
            if (sq[0] - centre[0]).abs() > radius || (sq[1] - centre[1]).abs() > radius {
                continue;
            }
            out.push(norm(&kid.key));
        }
    }
    Ok(out)
}

/// The load doors among a worldspace's persistent references (those of its
/// cells' persistent groups) standing within `radius` grid squares of the
/// square `centre`: (reference, stored position, the door). A worldspace's
/// load doors are kept there, not among its grid cells' references.
pub fn persistent_load_doors(
    store: &Store,
    space: &FormKey,
    centre: [i32; 2],
    radius: i32,
    counts: &mut BTreeMap<String, u64>,
    b: &Budget,
) -> Result<Vec<(FormKey, [f64; 3], LoadDoor)>, E> {
    let mut out = Vec::new();
    for c in store.cells() {
        if store.world(&c).map(|w| norm(&w)) != Some(norm(space)) {
            continue;
        }
        let cb = b.child();
        let ch = store.children(&c, &cb)?;
        for kid in ch.active.iter().chain(&ch.disabled) {
            if kid.group_kind != 8 || kid.signature != *b"REFR" {
                continue;
            }
            let rb = b.child();
            let Some(r) = store.get::<fo4_plugin::typed::Refr>(&kid.key, &rb)? else {
                continue;
            };
            let Some(t) = r.data.transform else { continue };
            let at = [t[0], t[1], t[2]].map(f64::from);
            let sq = square(at);
            if (sq[0] - centre[0]).abs() > radius || (sq[1] - centre[1]).abs() > radius {
                continue;
            }
            match load_door(store, &kid.key, &rb) {
                Ok(Some(d)) => out.push((kid.key.clone(), at, d)),
                Ok(None) => {}
                Err(why) => bump(counts, &format!("load doors left out\t{why}")),
            }
        }
    }
    Ok(out)
}

/// The asset graph one walking world build read, kept for the next build
/// on the same records and files ([`build_kept`]; a play-mode policy, as
/// the window's kept assets): a model, material or texture the next build
/// cites again is not extracted and parsed again. The worlds built are the
/// same with and without it.
#[derive(Default)]
pub struct KeptGraph<'s> {
    assets: Option<fo4_scene::Assets<'s>>,
    /// Builds that started from a kept graph, and from none.
    pub counts: [u64; 2],
}

/// The most memory a kept graph may hold for the next build to start from
/// it (else the next build starts empty; a play-mode policy).
pub const KEPT_GRAPH_MAX: u64 = 512 << 20;

/// The most a kept graph keeps of the models it parsed
/// (`fo4_scene::Assets::keep_models`), for the collision read of the next
/// build; a play-mode policy.
pub const KEPT_GRAPH_MODELS_MAX: u64 = 128 << 20;

/// The builds a kept model stays for unused (`fo4_scene::Assets::age_kept`;
/// a play-mode policy): a crossing asks up to three squares ahead, so six
/// builds are about two crossings.
pub const KEPT_GRAPH_BUILDS: u64 = 6;

impl<'s> KeptGraph<'s> {
    /// The memory the kept graph holds now (0 when none is kept).
    pub fn memory_used(&self) -> u64 {
        self.assets
            .as_ref()
            .map_or(0, fo4_scene::Assets::memory_used)
    }

    /// Gives `loader` the kept graph when it was read with the loader's
    /// policies, is whole and fits [`KEPT_GRAPH_MAX`] (its credits moved to
    /// `budget`); the loader keeps its own empty one otherwise.
    fn give(&mut self, loader: &mut Loader<'s>, budget: &Budget) {
        let mut given = false;
        if let Some(mut a) = self.assets.take() {
            if a.clock == loader.assets.clock
                && a.path_policy == loader.assets.path_policy
                && !a.unavailable()
                && a.memory_used() <= KEPT_GRAPH_MAX
                && a.account_to(budget).is_ok()
            {
                loader.assets = a;
                given = true;
            }
        }
        self.counts[usize::from(!given)] += 1;
        loader.assets.keep_models(KEPT_GRAPH_MODELS_MAX);
        // The models the latest builds did not read leave (squares left
        // behind), whatever room the cap still has.
        loader.assets.age_kept(KEPT_GRAPH_BUILDS);
    }
}

/// The walking world of `cell` and the cells about it.
pub fn build(
    m: &Manifest,
    store: &Store,
    vfs: &Vfs,
    cell: &FormKey,
    o: Options,
) -> Result<Built, E> {
    build_kept(m, store, vfs, cell, o, None)
}

/// [`build`], starting from the asset graph `kept` holds and leaving the
/// graph this build read there for the next: the same world.
pub fn build_kept<'s>(
    m: &'s Manifest,
    store: &'s Store,
    vfs: &'s Vfs,
    cell: &FormKey,
    o: Options,
    kept: Option<&mut KeptGraph<'s>>,
) -> Result<Built, E> {
    let level = RuleLevel::Hypotheses;
    let limits = &m.limits;
    let budget = Budget::new(8 << 30).with_scope_limit(limits.max_memory);
    let mut loader = Loader::new(store, vfs, &m.language, level, &budget);
    if o.collision.any() {
        loader.set_collision_switches(o.collision);
    }
    if o.child_flag_agrees {
        loader.set_collision_child_flag_agrees(true);
    }
    let mut kept = kept;
    if let Some(k) = kept.as_deref_mut() {
        k.give(&mut loader, &budget);
    }
    let built = build_with(m, store, cell, o, &mut loader, &budget);
    if let Some(k) = kept {
        // What this build read stays for the next (a failed build's
        // graph too: a refused read leaves no node behind).
        k.assets = Some(std::mem::replace(
            &mut loader.assets,
            fo4_scene::Assets::with_policy(vfs, &budget, level),
        ));
    }
    built
}

/// The body of [`build_kept`] over a loader set up for it.
fn build_with<'s>(
    m: &'s Manifest,
    store: &'s Store,
    cell: &FormKey,
    o: Options,
    loader: &mut Loader<'s>,
    budget: &Budget,
) -> Result<Built, E> {
    let level = RuleLevel::Hypotheses;
    let limits = &m.limits;
    let mut scene = loader.cell(cell, budget)?;
    let mut grid = None;
    let mut joined = None;
    if o.around > 0 {
        // The cells about it and, with `persistent`, the worldspace's
        // persistent references in the loaded squares
        // (`play_world_persistent_refs_walk_in_square_v1`): the window's
        // drawing load makes the same choice (`absorb_about`).
        let about =
            fo4_scene::grid::absorb_about(loader, &mut scene, o.around, o.persistent, budget)?;
        grid = Some(about.around);
        joined = about.persistent;
    }
    let options = fo4_scene::collision::Options {
        level,
        body_placement: None,
    };
    let mut c = fo4_scene::collision::cell(&scene, &*loader, limits, options, budget)?;
    // The light movable statics leave the collision before the world is
    // built (`play_light_movable_static_passed_v1`); their drawing stays.
    let mut light_counts: Option<(u64, u64)> = None;
    let mut light_passed = std::collections::BTreeSet::new();
    if o.light_movables {
        let (passed, shapes) = leave_out_references(&mut c, &light_movables(&scene.instances));
        light_counts = Some((passed.len() as u64, shapes));
        light_passed = passed;
    }
    let placement = c
        .body_placement
        .ok_or("PlayWalkWorld: no body placement level")?;
    let mut world = World::build(&c, placement, budget)?;
    let refs_before = pick::references(&world, &c);
    let mut ground = match &grid {
        Some(a) => fo4_walk::terrain::load_with(store, a, level, budget)?,
        None => fo4_walk::terrain::load_around(store, &scene.cell.key, level, true, budget)?,
    };
    ground.add_to(&mut world, budget)?;
    let land = land_squares(&ground);
    // Terrain sources come after the cell's: no reference.
    let mut refs = refs_before;
    refs.resize(world.sources.len(), None);
    let mut counts = BTreeMap::new();
    if let Some((refs_passed, shapes)) = light_counts {
        counts.insert(
            "light movable statics passed (play_light_movable_static_passed_v1)\treferences"
                .to_string(),
            refs_passed,
        );
        counts.insert(
            "light movable statics passed (play_light_movable_static_passed_v1)\tshapes"
                .to_string(),
            shapes,
        );
    }
    if let Some(j) = joined {
        for (what, n) in [
            ("joined as instances", j.added),
            ("joined as initially disabled", j.disabled),
            ("already loaded", j.already),
            ("left out (no instance)", j.failed),
        ] {
            if n > 0 {
                counts.insert(
                    format!("persistent references of the loaded squares\t{what}"),
                    n as u64,
                );
            }
        }
    }
    // The collision markers' boxes come after the terrain, each with its
    // reference (`play_collision_marker_boxes_v1`).
    let space_key = norm(&fo4_scene::timeline::scene_space(store, &scene));
    let mut marked: Vec<(FormKey, [f64; 3], u32)> = Vec::new();
    if o.marker_boxes {
        let passed = match (o.marker_box_layers, o.marker_box_layer_records) {
            (false, _) => None,
            (true, false) => Some(Passed::Constant),
            (true, true) => Some(match passed_layers_from_records(store, budget) {
                Ok(Some(set)) => {
                    let (stand, out) = passed_difference(&set);
                    let words =
                        |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
                    let line = if stand.is_empty() && out.is_empty() {
                        "the same as the constant".to_string()
                    } else {
                        format!(
                            "not the constant: passed by the constant, not by the records: {}; passed by the records, not by the constant: {}",
                            words(&stand),
                            words(&out)
                        )
                    };
                    bump(
                        &mut counts,
                        &format!("marker box layers from the layer records\t{line}"),
                    );
                    Passed::Records(set)
                }
                Ok(None) => {
                    bump(
                        &mut counts,
                        "marker box layers from the constant\tno layer record of the character's layer",
                    );
                    Passed::Constant
                }
                Err(e) => {
                    bump(
                        &mut counts,
                        &format!("marker box layers from the constant\tthe layer records do not read: {e}"),
                    );
                    Passed::Constant
                }
            }),
        };
        let mut keys: Vec<FormKey> = scene
            .instances
            .iter()
            .map(|i| norm(&i.reference.key))
            .collect();
        if let (Some(s), Some(g)) = (
            store.signature(&space_key),
            fo4_scene::grid::grid_of(store, cell, budget)?,
        ) {
            if s == *b"WRLD" {
                let r = o.around as i32 + 1;
                keys.extend(persistent_refs(store, &space_key, g, r, budget)?);
            }
        }
        keys.sort();
        keys.dedup();
        for k in keys {
            let mb = match fo4_walk::platform::marker_box(store, &k, &budget.child()) {
                Ok(Some(mb)) => mb,
                Ok(None) => continue,
                Err(_) => {
                    bump(
                        &mut counts,
                        "marker boxes left out\tthe reference does not read",
                    );
                    continue;
                }
            };
            // Only a box whose base carries the obstacle flag: the record
            // flag a collision marker's base sets and a light volume's
            // base does not (both are statics with no model).
            let base_flags = store
                .get::<fo4_plugin::typed::Refr>(&k, &budget.child())?
                .and_then(|r| r.data.base.and_then(|f| f.key))
                .and_then(|base| store.raw(&base, &budget.child()).ok().flatten())
                .map(|r| r.flags);
            if let Some(why) = marker_box_left_out_with(base_flags, &mb, passed.as_ref()) {
                bump(&mut counts, &format!("marker boxes left out\t{why}"));
                continue;
            }
            let at = [mb.placement[0], mb.placement[1], mb.placement[2]].map(f64::from);
            let added = fo4_walk::platform::add_boxes(&mut world, &[mb], budget)?;
            refs.resize(world.sources.len(), None);
            for s in added {
                refs[s as usize] = Some(k.clone());
                marked.push((k.clone(), at, s));
            }
            bump(&mut counts, "marker boxes in the walking world");
        }
    }
    // The object bounds of the placed references with no collision in the
    // world (used under --play-pick-bounds).
    let (mut boxes, no_bounds) = pick::object_bounds(&scene, &refs);
    // The loaded doors whose collision is not placed, in their open pose
    // (`play_door_collision_open_pose_v1`), after the boxes: a door keeps
    // its object bounds for the activation and the held doors.
    let mut open_pose = std::collections::BTreeSet::new();
    let mut drawn_still = BTreeMap::new();
    // `play_door_shut_leaf_collision_v1`: per door, its parts in the open
    // pose (sources of `world`) and its parts as stored.
    let mut open_leaves: BTreeMap<FormKey, Vec<u32>> = BTreeMap::new();
    let mut shut_leaves: BTreeMap<FormKey, Vec<World>> = BTreeMap::new();
    if o.door_open {
        let placed: std::collections::BTreeSet<FormKey> = refs.iter().flatten().map(norm).collect();
        for i in &scene.instances {
            let door = i.base.as_ref().map(|b| b.record.signature) == Some(*b"DOOR");
            let k = norm(&i.reference.key);
            if !door || i.editor_marker || i.disabled_by_enable_parent() || placed.contains(&k) {
                continue;
            }
            match crate::elevator::open_door_collision(&*loader, i, limits, placement, &budget.child())
            {
                Ok(Some(open)) => {
                    let label = format!(
                        "door open {}:{:08x} ({})",
                        k.plugin,
                        k.object_id,
                        crate::rules::DOOR_OPEN_COLLISION
                    );
                    let added = world.append(&open.world, &label, budget)?;
                    refs.resize(world.sources.len(), None);
                    for s in &added {
                        refs[*s as usize] = Some(k.clone());
                    }
                    let skinned = open.drawn_still.is_some();
                    if o.door_shut_leaf && o.door_skin_posed && o.held_doors && skinned {
                        // The parts' sources come after the still ones.
                        let moving: usize = open.parts.iter().map(|(w, _)| w.sources.len()).sum();
                        let leaf = added[added.len().saturating_sub(moving)..].to_vec();
                        if !leaf.is_empty() {
                            open_leaves.insert(k.clone(), leaf);
                            shut_leaves.insert(
                                k.clone(),
                                open.parts.iter().map(|(w, _)| w.clone()).collect(),
                            );
                        }
                    }
                    open_pose.insert(k.clone());
                    // Not counted in the report: the run's outputs stay
                    // as before (only the window and the aid read it).
                    if let Some(at) = open.drawn_still.filter(|_| !o.door_skin_posed) {
                        drawn_still.insert(k.clone(), at);
                    }
                    bump(&mut counts, "doors in their open pose in the walking world");
                }
                Ok(None) => bump(
                    &mut counts,
                    "doors left out of the walking world\tno frame, or no collision part the sequence named Open moves",
                ),
                Err(_) => bump(
                    &mut counts,
                    "doors left out of the walking world\tthe collision does not read",
                ),
            }
        }
    }
    let why: BTreeMap<String, usize> = c.unplaced.iter().fold(Default::default(), |mut m, u| {
        *m.entry(u.code.clone()).or_default() += 1;
        m
    });
    let report = format!(
        "walk world: {} triangles, {} hulls, {} spheres, {} capsules from {} instances ({} not placed); {} sources, {} with a placed reference",
        world.stats.triangles,
        world.stats.hulls,
        world.stats.spheres,
        world.stats.capsules,
        world.stats.instances,
        c.unplaced.len(),
        refs.len(),
        refs.iter().filter(|r| r.is_some()).count()
    ) + &format!(
        "\nreferences with no collision in the world and object bounds: {} ({} without usable bounds); collision not placed, by code: {why:?}; placed models with no collision object: {}",
        boxes.items.len(),
        no_bounds,
        c.without_collision.len()
    );
    let leaves = if o.static_leaves {
        static_leaves(&scene, loader, budget)
    } else {
        BTreeMap::new()
    };
    if !leaves.is_empty() {
        counts.insert(
            "static leaves listed for the live world (play_static_leaf_collision_follows_drawing_v1)"
                .to_string(),
            leaves.len() as u64,
        );
    }
    let space = space_key;
    let mut doors = BTreeMap::new();
    if o.doors {
        let keys: Vec<FormKey> = scene
            .instances
            .iter()
            .map(|i| i.reference.key.clone())
            .chain(scene.disabled.iter().map(|c| c.key.clone()))
            .collect();
        for k in keys {
            match load_door(store, &k, &budget.child()) {
                Ok(Some(d)) => {
                    bump(&mut counts, "load doors among the loaded references");
                    doors.insert(norm(&k), d);
                }
                Ok(None) => {}
                Err(why) => bump(&mut counts, &format!("load doors left out\t{why}")),
            }
        }
        // A worldspace keeps its load doors among its persistent
        // references: those near the walking world, with their object
        // bounds for the activation (they have no collision here).
        if let (Some(s), Some(g)) = (
            store.signature(&space),
            fo4_scene::grid::grid_of(store, cell, budget)?,
        ) {
            if s == *b"WRLD" {
                let r = o.around as i32 + 1;
                for (k, _, d) in persistent_load_doors(store, &space, g, r, &mut counts, budget)? {
                    let nk = norm(&k);
                    if doors.contains_key(&nk) {
                        continue;
                    }
                    bump(
                        &mut counts,
                        "load doors among the worldspace's persistent references nearby",
                    );
                    let scope = budget.child();
                    if let Ok(i) = loader.instance(&k, &scope) {
                        if let (Some(bounds), Some(t)) = (
                            i.base.as_ref().and_then(|b| b.common.bounds),
                            i.reference.data.transform,
                        ) {
                            if let Ok(f) = fo4_scene::transform::Transform::euler(
                                t,
                                i.reference.data.scale.unwrap_or(1.0),
                            ) {
                                if boxes.push(k.clone(), f, bounds) {
                                    boxes.kinds.resize(boxes.items.len() - 1, None);
                                    boxes.kinds.push(Some(*b"DOOR"));
                                }
                            }
                        }
                    }
                    doors.insert(nk, d);
                }
            }
        }
    }
    let mut live = if o.live {
        Some(dormant(
            loader,
            &mut scene,
            limits,
            &refs,
            placement,
            o.light_movables,
            &mut counts,
            budget,
        )?)
    } else {
        None
    };
    // The loaded doors' boxes, hidden in the dormant piece until the run
    // holds the door (`play_door_closed_blocked_holds_v1`).
    let mut held: BTreeMap<FormKey, Vec<u32>> = BTreeMap::new();
    let mut closed_at_load = std::collections::BTreeSet::new();
    let mut stored_open = std::collections::BTreeSet::new();
    if o.held_doors {
        if let Some((piece, _)) = live.as_mut() {
            for (i, (k, frame, lo, hi)) in boxes.items.iter().enumerate() {
                if boxes.kinds.get(i).copied().flatten() != Some(*b"DOOR") {
                    continue;
                }
                let label = format!(
                    "held door box {}:{:08x} (play_door_closed_blocked_holds_v1)",
                    k.plugin, k.object_id
                );
                // `play_door_shut_leaf_collision_v1`: the door's moving
                // parts as stored stand for its box.
                let leaf = shut_leaves.get(&norm(k));
                if let Some(parts) = leaf {
                    let label = format!(
                        "held door leaf {}:{:08x} ({})",
                        k.plugin,
                        k.object_id,
                        crate::rules::DOOR_SHUT_LEAF
                    );
                    let mut srcs = Vec::new();
                    for w in parts {
                        srcs.extend(piece.world.append(w, &label, budget)?);
                    }
                    piece.refs.resize(piece.world.sources.len(), None);
                    for s in &srcs {
                        piece.refs[*s as usize] = Some(norm(k));
                    }
                    held.entry(norm(k)).or_default().extend(srcs);
                    bump(
                        &mut counts,
                        "held doors whose shut leaf is their collision parts as stored (play_door_shut_leaf_collision_v1)",
                    );
                }
                let corners = held_door_corners(*frame, *lo, *hi);
                let as_box = match leaf {
                    Some(_) => Ok(None),
                    None => piece.world.add_hull(&corners, 0., &label, budget).map(Some),
                };
                match as_box {
                    Ok(src) => {
                        if let Some(src) = src {
                            piece.refs.resize(piece.world.sources.len(), None);
                            piece.refs[src as usize] = Some(norm(k));
                            held.entry(norm(k)).or_default().push(src);
                            bump(&mut counts, "held door boxes in the dormant piece");
                        }
                        if o.stored_open && stores_onam(store, k, &budget.child()) == Some(true) {
                            stored_open.insert(norm(k));
                            bump(
                                &mut counts,
                                "held doors storing ONAM open from load (play_door_stored_open_v1)",
                            );
                        }
                        if o.held_at_load {
                            match stores_onam(store, k, &budget.child()) {
                                Some(false) => {
                                    closed_at_load.insert(norm(k));
                                    bump(&mut counts, "held doors closed at load (no ONAM; play_door_closed_at_load_v1)");
                                }
                                Some(true) => {
                                    bump(&mut counts, "held doors storing ONAM (no state at load)")
                                }
                                None => bump(
                                    &mut counts,
                                    "held doors whose record does not read (no state at load)",
                                ),
                            }
                        }
                    }
                    Err(_) => bump(
                        &mut counts,
                        "held door boxes left out\tthe box does not build",
                    ),
                }
            }
        }
    }
    // A box whose reference is not one of the scene's instances (a
    // persistent reference) is known to the live world by its own record.
    if let Some((_, info)) = live.as_mut() {
        for (k, at, s) in &marked {
            let i = info.entry(k.clone()).or_insert_with(|| RefInfo {
                piece: 0,
                listed_disabled: false,
                enable: None,
                stored: Some(*at),
                sources: Vec::new(),
            });
            if !i.sources.contains(s) {
                i.sources.push(*s);
            }
        }
    }
    Ok(Built {
        cell: cell.clone(),
        space,
        world,
        refs,
        boxes,
        report,
        live,
        doors,
        counts,
        unpicked: marked.iter().map(|(_, _, s)| *s).collect(),
        held,
        closed_at_load,
        open_pose,
        drawn_still,
        open_leaves,
        stored_open,
        light_passed,
        land,
        leaves,
    })
}

/// The grid squares whose terrain a build loaded ([`Built::land`]):
/// `None` unless the neighbours were searched.
pub fn land_squares(
    ground: &fo4_walk::terrain::TerrainSet,
) -> Option<std::collections::BTreeSet<[i32; 2]>> {
    ground.neighbours_searched.then(|| {
        ground
            .pieces
            .iter()
            .filter(|p| p.outcome.starts_with("built:"))
            .filter_map(|p| p.grid)
            .collect()
    })
}

/// The live world's pieces for a loaded scene whose walking world is
/// built (`refs`: the placed reference of each of its sources): the
/// collision of the cell's initially disabled references (loaded as any
/// placed reference) and of the instances an enable parent disables at
/// load (built as if enabled), in one world, and every reference's chain,
/// stored position and sources. The scene is left as it was.
#[allow(clippy::too_many_arguments)]
pub fn dormant(
    loader: &mut Loader<'_>,
    scene: &mut fo4_scene::Scene,
    limits: &fo4_core::Limits,
    refs: &[Option<FormKey>],
    placement: fo4_scene::collision::BodyPlacement,
    light: bool,
    counts: &mut BTreeMap<String, u64>,
    budget: &Budget,
) -> Result<(Piece, BTreeMap<FormKey, RefInfo>), E> {
    let stored = |i: &fo4_scene::Instance| {
        i.reference
            .data
            .transform
            .map(|t| [t[0], t[1], t[2]].map(f64::from))
    };
    let mut info: BTreeMap<FormKey, RefInfo> = BTreeMap::new();
    for i in &scene.instances {
        info.insert(
            norm(&i.reference.key),
            RefInfo {
                piece: 0,
                listed_disabled: false,
                enable: i.enable.clone(),
                stored: stored(i),
                sources: Vec::new(),
            },
        );
    }
    for (s, r) in refs.iter().enumerate() {
        if let Some(x) = r.as_ref().and_then(|k| info.get_mut(&norm(k))) {
            x.sources.push(s as u32);
        }
    }
    // The dormant scene: the initially disabled references, loaded, and
    // the instances an enable parent disables, enabled for the build.
    let mut dormant = Vec::new();
    for child in &scene.disabled {
        let scope = budget.child();
        match loader.instance(&child.key, &scope) {
            Ok(i) => {
                scope.commit(budget)?;
                bump(counts, "live world: initially disabled references loaded");
                dormant.push(i);
            }
            Err(e) => bump(
                counts,
                &format!(
                    "live world: initially disabled references not loaded\t{}",
                    e.code
                ),
            ),
        }
    }
    let loaded = dormant.len();
    let all = std::mem::take(&mut scene.instances);
    let mut slots: Vec<Option<fo4_scene::Instance>> = Vec::with_capacity(all.len());
    let mut moved: Vec<(usize, Option<bool>)> = Vec::new();
    for mut i in all {
        if i.disabled_by_enable_parent() {
            let was = i.enable.as_ref().and_then(|p| p.enabled);
            i.set_enabled(Some(true));
            moved.push((slots.len(), was));
            slots.push(None);
            dormant.push(i);
        } else {
            slots.push(Some(i));
        }
    }
    let options = fo4_scene::collision::Options {
        level: RuleLevel::Hypotheses,
        body_placement: Some(placement),
    };
    // The light movable statics among them stay out of the dormant piece
    // too (`play_light_movable_static_passed_v1`).
    let light_set = if light {
        light_movables(&dormant)
    } else {
        std::collections::BTreeSet::new()
    };
    scene.instances = dormant;
    let built = fo4_scene::collision::cell(scene, loader, limits, options, budget);
    // Put the scene back as it was, whatever the build gave.
    let mut dormant = std::mem::take(&mut scene.instances);
    let mut back: Vec<fo4_scene::Instance> = Vec::new();
    for (k, (_, was)) in moved.iter().enumerate().rev() {
        let mut i = dormant.remove(loaded + k);
        i.set_enabled(*was);
        back.push(i);
    }
    back.reverse();
    let mut back = back.into_iter();
    scene.instances = slots
        .into_iter()
        .map(|s| s.unwrap_or_else(|| back.next().expect("a moved instance")))
        .collect();
    let mut dc = built?;
    if light {
        let (r, shapes) = leave_out_references(&mut dc, &light_set);
        *counts
            .entry("live world: light movable statics passed (play_light_movable_static_passed_v1)\treferences".into())
            .or_default() += r.len() as u64;
        *counts
            .entry("live world: light movable statics passed (play_light_movable_static_passed_v1)\tshapes".into())
            .or_default() += shapes;
    }
    let world = World::build(&dc, placement, budget)?;
    let drefs = pick::references(&world, &dc);
    for i in &dormant {
        info.insert(
            norm(&i.reference.key),
            RefInfo {
                piece: 1,
                listed_disabled: true,
                enable: i.enable.clone(),
                stored: stored(i),
                sources: Vec::new(),
            },
        );
    }
    for (k, _) in &moved {
        if let Some(i) = scene.instances.get(*k) {
            if let Some(x) = info.get_mut(&norm(&i.reference.key)) {
                x.piece = 1;
            }
        }
    }
    for (s, r) in drefs.iter().enumerate() {
        if let Some(x) = r.as_ref().and_then(|k| info.get_mut(&norm(k))) {
            if x.piece == 1 {
                x.sources.push(s as u32);
            }
        }
    }
    *counts
        .entry("live world: dormant collision sources".into())
        .or_default() += world.sources.len() as u64;
    *counts
        .entry("live world: instances an enable parent disables at load, built as enabled".into())
        .or_default() += moved.len() as u64;
    Ok((Piece { world, refs: drefs }, info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fo4_walk::platform::{add_boxes, MarkerBox};

    fn sub(sig: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        v.extend((data.len() as u16).to_le_bytes());
        v.extend(data);
        v
    }
    fn record(sig: &[u8; 4], id: u32, data: &[u8]) -> Vec<u8> {
        let mut v = sig.to_vec();
        for n in [data.len() as u32, 0, id, 0] {
            v.extend(n.to_le_bytes());
        }
        v.extend(131u16.to_le_bytes());
        v.extend(0u16.to_le_bytes());
        v.extend(data);
        v
    }
    fn group(kind: u32, id: u32, data: &[u8]) -> Vec<u8> {
        let mut v = b"GRUP".to_vec();
        v.extend((data.len() as u32 + 24).to_le_bytes());
        v.extend(id.to_le_bytes());
        v.extend(kind.to_le_bytes());
        v.extend([0; 8]);
        v.extend(data);
        v
    }
    /// A model file with a header and no blocks.
    fn empty_nif() -> Vec<u8> {
        let mut v = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
        v.extend(0x14020007u32.to_le_bytes());
        v.push(1);
        for n in [12u32, 0, 130] {
            v.extend(n.to_le_bytes());
        }
        v.extend([0; 4]);
        v.extend(0u16.to_le_bytes());
        for n in [0u32, 0, 0, 0] {
            v.extend(n.to_le_bytes());
        }
        v
    }

    /// A synthetic data folder: one interior cell holding one placed
    /// static whose model is a loose file.
    fn one_room() -> (fo4_core::TestDir, Manifest) {
        let temp = fo4_core::TestDir::new("play-kept-graph");
        let root = temp.join("Data");
        std::fs::create_dir_all(root.join("meshes")).unwrap();
        std::fs::write(root.join("meshes/a.nif"), empty_nif()).unwrap();
        let mut cell = sub(b"EDID", b"SyntheticRoom\0");
        cell.extend(sub(b"DATA", &1u16.to_le_bytes()));
        let mut rf = sub(b"NAME", &0x801u32.to_le_bytes());
        let mut tr = Vec::new();
        for f in [12.5f32, -2., 3., 0., 0., 0.] {
            tr.extend(f.to_le_bytes());
        }
        rf.extend(sub(b"DATA", &tr));
        let refs = group(9, 0x800, &record(b"REFR", 0x802, &rf));
        let mut body = group(
            2,
            0,
            &[record(b"CELL", 0x800, &cell), group(6, 0x800, &refs)].concat(),
        );
        body.extend(record(b"STAT", 0x801, &sub(b"MODL", b"a.nif\0")));
        let mut hedr = 0.95f32.to_le_bytes().to_vec();
        hedr.extend(0u32.to_le_bytes());
        hedr.extend(0x900u32.to_le_bytes());
        let mut plugin = record(b"TES4", 0, &sub(b"HEDR", &hedr));
        plugin[8..12].copy_from_slice(&1u32.to_le_bytes());
        plugin.extend(body);
        std::fs::write(root.join("base.esm"), plugin).unwrap();
        let m = Manifest {
            game: fo4_core::Game::Fallout4,
            archive_invalidation: None,
            root,
            language: "english".into(),
            plugins: vec![fo4_core::PluginSpec {
                name: "base.esm".into(),
                path: "base.esm".into(),
            }],
            mounts: vec![fo4_core::Mount::Loose {
                plugin: None,
                base: None,
                files: vec!["meshes/a.nif".into()],
            }],
            required_masters: vec![],
            excluded: vec![],
            build: Some("synthetic".into()),
            limits: fo4_core::Limits::default(),
        };
        (temp, m)
    }

    /// One store and archive index per manifest for every thread
    /// (`fo4_plugin::shared`): a thread asking while another holds them
    /// takes the same ones, a build over them gives the same world as over
    /// its own, and they are dropped with their last holder.
    #[test]
    fn the_threads_share_one_store_and_index_dropped_with_the_last_holder() {
        let (_temp, m) = one_room();
        let first = fo4_plugin::shared::open(&m).unwrap();
        let m2 = m.clone();
        let other = std::thread::spawn(move || fo4_plugin::shared::open(&m2).unwrap())
            .join()
            .unwrap();
        assert!(std::sync::Arc::ptr_eq(&first.store, &other.store));
        assert!(std::sync::Arc::ptr_eq(&first.vfs, &other.vfs));
        let cell = FormKey {
            plugin: "base.esm".into(),
            object_id: 0x800,
        };
        let o = Options::default();
        let own = Store::open(&m, &Budget::new(1 << 26)).unwrap();
        let own_vfs = Vfs::mount(&m, &Budget::new(1 << 26)).unwrap();
        let a = build_kept(&m, &own, &own_vfs, &cell, o, None).unwrap();
        let b = build_kept(&m, &other.store, &other.vfs, &cell, o, None).unwrap();
        assert_eq!(format!("{:?}", a.world), format!("{:?}", b.world));
        let (store, vfs) = (
            std::sync::Arc::downgrade(&first.store),
            std::sync::Arc::downgrade(&first.vfs),
        );
        drop((first, other));
        assert!(store.upgrade().is_none() && vfs.upgrade().is_none());
        let again = fo4_plugin::shared::open(&m).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&again.store), 1);
    }

    /// The asset graph a build leaves is taken by the next: the model is
    /// not read again (its file gone, the kept build is still the first
    /// one's, a fresh build is not), and the world is the same.
    #[test]
    fn a_kept_graph_gives_the_next_build_the_same_world_without_reading_again() {
        let (_temp, m) = one_room();
        let store = Store::open(&m, &Budget::new(1 << 26)).unwrap();
        let vfs = Vfs::mount(&m, &Budget::new(1 << 26)).unwrap();
        let cell = FormKey {
            plugin: "base.esm".into(),
            object_id: 0x800,
        };
        let o = Options::default();
        let mut kept = KeptGraph::default();
        let first = build_kept(&m, &store, &vfs, &cell, o, Some(&mut kept)).unwrap();
        assert_eq!(kept.counts, [0, 1]);
        assert!(kept.memory_used() > 0);
        let fresh = build(&m, &store, &vfs, &cell, o).unwrap();
        assert_eq!(fresh.report, first.report);
        std::fs::remove_file(m.root.join("meshes/a.nif")).unwrap();
        let again = build_kept(&m, &store, &vfs, &cell, o, Some(&mut kept)).unwrap();
        assert_eq!(kept.counts, [1, 1]);
        assert_eq!(again.report, first.report);
        assert_eq!(again.refs, first.refs);
        assert_eq!(format!("{:?}", again.world), format!("{:?}", first.world));
        let without = build(&m, &store, &vfs, &cell, o);
        assert!(without.map_or(true, |b| b.report != first.report));
    }

    #[test]
    fn a_bounds_box_holds_a_place_read_in_its_own_axes_widened_by_the_margin() {
        // A box 20 wide (x -10..10) and 100 deep (y -50..50), placed at
        // (100, 200, 5) turned a quarter about z and scaled by 2.
        let frame = fo4_scene::transform::Transform::euler(
            [100.0, 200.0, 5.0, 0.0, 0.0, std::f32::consts::FRAC_PI_2],
            2.0,
        )
        .unwrap();
        let b = BoundsBox {
            frame,
            lo: [-10.0, -50.0, 0.0],
            hi: [10.0, 50.0, 40.0],
        };
        let at = |x: f64, y: f64, z: f64| frame.apply([x, y, z]);
        assert!(b.holds(at(9.0, 49.0, 0.0), 0.0));
        assert!(b.holds(at(0.0, 0.0, -500.0), 0.0), "heights not read");
        // The long side lies across the world's y after the turn.
        let far = at(0.0, 45.0, 0.0);
        assert!((far[0] - 100.0).abs() > 80.0 || (far[1] - 200.0).abs() > 80.0);
        assert!(!b.holds(at(13.0, 0.0, 0.0), 0.0));
        // Widened by 6 world units, 3 model units at scale 2.
        assert!(b.holds(at(12.9, 0.0, 0.0), 6.0));
        assert!(!b.holds(at(13.1, 0.0, 0.0), 6.0));
        assert!(!b.holds(at(0.0, -53.5, 0.0), 6.0));
    }

    fn marker(layer: Option<u32>) -> MarkerBox {
        MarkerBox {
            reference: FormKey {
                plugin: "base.esm".into(),
                object_id: 0x900,
            },
            placement: [0., 0., 0., 0., 0., 0.],
            scale: 1.,
            half: [50., 10., 100.],
            enable_parent: false,
            initially_disabled: false,
            layer,
        }
    }

    /// The boxes the walking world places, as `build` keeps them.
    fn placed(boxes: &[MarkerBox], layers: bool) -> usize {
        let b = Budget::new(1 << 24);
        let kept: Vec<MarkerBox> = boxes
            .iter()
            .filter(|m| marker_box_left_out(Some(BOX_OBSTACLE_FLAG), m, layers).is_none())
            .cloned()
            .collect();
        let mut w = World::new();
        add_boxes(&mut w, &kept, &b).unwrap().len()
    }

    /// `play_collision_marker_box_layer_passed_v1`: with the reading, a box
    /// whose reference stores the word of a layer a walking character
    /// passes stays out; a box with
    /// no word, or another word, stands; without it every box stands.
    /// The 30th sessions: a traffic cone (a movable static about 43 by 43
    /// by 45 units) on the line to the lift's apron held the walker; the
    /// crate beside it (a static) must still hold it.
    #[test]
    fn a_small_movable_static_is_light_and_a_static_or_a_large_one_is_not() {
        let cone = Some([-21, -21, 0, 22, 22, 45]);
        assert!(light_movable(*b"MSTT", cone, 1.0));
        // A static of the same size, a large movable static, a scaled-up
        // cone, a movable static of unknown size: not light.
        assert!(!light_movable(*b"STAT", cone, 1.0));
        assert!(!light_movable(
            *b"MSTT",
            Some([-60, -35, 0, 60, 35, 41]),
            1.0
        ));
        assert!(!light_movable(*b"MSTT", cone, 2.0));
        assert!(!light_movable(*b"MSTT", None, 1.0));
        // Exactly the limit is light.
        let edge = LIGHT_MOVABLE_MAX as i16;
        assert!(light_movable(
            *b"MSTT",
            Some([0, 0, 0, edge, edge, edge]),
            1.0
        ));
        assert!(!light_movable(
            *b"MSTT",
            Some([0, 0, 0, edge + 1, 1, 1]),
            1.0
        ));
    }

    /// Only the shapes of the references named leave the cell's collision.
    #[test]
    fn leaving_references_out_takes_only_their_shapes() {
        use fo4_scene::collision::{CellCollision, CollisionInstance, ModelPlacement, ShapeClass};
        let t = fo4_scene::transform::Transform {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0; 3],
            scale: 1.0,
        };
        let key = |id: u32| FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        let placement = |id: u32| ModelPlacement {
            reference: key(id),
            base: key(100 + id),
            model: 0,
            frame: t,
            scene_rules: Vec::new(),
        };
        let shape = |placement: usize| CollisionInstance {
            placement,
            body: 0,
            leaf: 0,
            kind: ShapeClass::ConvexPolytope,
            world: t,
            rules: Vec::new(),
        };
        let mut c = CellCollision {
            level: fo4_scene::RuleLevel::default(),
            body_placement: None,
            models: Vec::new(),
            placements: vec![placement(1), placement(2)],
            instances: vec![shape(0), shape(1), shape(0), shape(1)],
            unplaced: Vec::new(),
            without_collision: Vec::new(),
        };
        let out = std::collections::BTreeSet::from([norm(&key(2))]);
        assert_eq!(leave_out_references(&mut c, &out), (out.clone(), 2));
        assert!(c.instances.iter().all(|i| i.placement == 0));
        assert_eq!(c.instances.len(), 2);
        assert_eq!(
            leave_out_references(&mut c, &std::collections::BTreeSet::new()),
            (std::collections::BTreeSet::new(), 0)
        );
    }

    #[test]
    fn a_box_on_a_passed_layer_stays_out_only_with_the_reading() {
        let item_pick = marker(Some(40));
        let collision_box = marker(Some(35));
        let none = marker(None);
        let why = marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &item_pick, true);
        assert_eq!(
            why,
            Some("their collision layer word is one a walking character passes (39 to 44, 49)")
        );
        assert_eq!(
            marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &item_pick, false),
            None
        );
        for w in [39, 44, 49] {
            assert!(marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &marker(Some(w)), true).is_some());
        }
        for w in [0, 1, 31, 35, 38, 45, 48, 50] {
            assert!(marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &marker(Some(w)), true).is_none());
        }
        let all = [item_pick, collision_box, none];
        assert_eq!(placed(&all, false), 3);
        assert_eq!(placed(&all, true), 2);
    }

    /// `play_collision_marker_box_layer_records_v1`: the passed set the
    /// layer records give is every record's index the character's layer
    /// does not list, read through `fo4_plugin::coll`'s relation; a box's
    /// word is left out by that set, not by the constant.
    #[test]
    fn the_layer_records_give_the_layers_the_characters_layer_does_not_list() {
        let records: BTreeSet<u32> = [6, 40, 49].into_iter().collect();
        let passed = Passed::Records(records.clone());
        for (w, out) in [(40, true), (49, true), (6, true), (39, false), (35, false)] {
            assert_eq!(
                marker_box_left_out_with(Some(BOX_OBSTACLE_FLAG), &marker(Some(w)), Some(&passed))
                    .is_some(),
                out,
                "{w}"
            );
        }
        assert_eq!(
            marker_box_left_out_with(Some(BOX_OBSTACLE_FLAG), &marker(Some(40)), Some(&passed)),
            Some("their collision layer word is one the layer records do not list with the character's layer")
        );
        // Without a reading of the word, every box of the obstacle base stands.
        assert!(
            marker_box_left_out_with(Some(BOX_OBSTACLE_FLAG), &marker(Some(40)), None).is_none()
        );
        // The constant reading is the old one.
        assert_eq!(
            marker_box_left_out_with(
                Some(BOX_OBSTACLE_FLAG),
                &marker(Some(41)),
                Some(&Passed::Constant)
            ),
            marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &marker(Some(41)), true)
        );
        // The difference from the constant, both ways.
        assert_eq!(
            passed_difference(&records),
            (vec![39, 41, 42, 43, 44], vec![6])
        );
        let same: BTreeSet<u32> = PASSED_LAYERS.into_iter().collect();
        assert_eq!(passed_difference(&same), (vec![], vec![]));
        // The set from the relation of three layer records.
        let k = |id: u32| FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        };
        let layer = |index: u32, id: u32, list: &[u32]| fo4_plugin::coll::Layer {
            key: k(id),
            editor_id: Vec::new(),
            name: Vec::new(),
            description: None,
            index,
            color: [0; 4],
            flags: 0,
            count: list.len() as u32,
            raw_collides: list.to_vec(),
            collides: list.iter().map(|i| k(*i)).collect(),
        };
        let layers = [
            layer(CHARACTER_LAYER, 1, &[1, 2]),
            layer(35, 2, &[1]),
            layer(40, 3, &[]),
        ];
        let r = fo4_plugin::coll::relation(&layers).unwrap();
        assert_eq!(passed_from_relation(&r), Some(BTreeSet::from([40])));
        // No record of the character's layer: none (the constant stands).
        let r = fo4_plugin::coll::relation(&[layer(35, 2, &[]), layer(40, 3, &[])]).unwrap();
        assert_eq!(passed_from_relation(&r), None);
    }

    /// The readings the layer one leaves as they were: the obstacle flag of
    /// the base and the box's own state.
    #[test]
    fn a_box_without_the_obstacle_base_or_enabled_placement_stays_out_as_before() {
        let m = marker(None);
        assert_eq!(
            marker_box_left_out(None, &m, false),
            Some("their base does not carry the obstacle flag")
        );
        assert_eq!(
            marker_box_left_out(Some(0x0080_0000), &marker(Some(40)), true),
            Some("their base does not carry the obstacle flag")
        );
        let off = MarkerBox {
            initially_disabled: true,
            ..m.clone()
        };
        assert_eq!(
            marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &off, true),
            Some("initially disabled or under an enable parent")
        );
        let parent = MarkerBox {
            enable_parent: true,
            ..m
        };
        assert_eq!(
            marker_box_left_out(Some(BOX_OBSTACLE_FLAG), &parent, false),
            Some("initially disabled or under an enable parent")
        );
    }
}
