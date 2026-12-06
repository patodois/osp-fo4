#![forbid(unsafe_code)]
//! A quest run driven by input (`spec/play.md`). `quest_run new-game` runs
//! the scripts along a track its caller wrote; here the track comes slice
//! by slice from a [`Driver`] (the walker over the cell's collision, fed by
//! a scripted input or by a window's keyboard and mouse), with the
//! player's activations, and the run advances to each slice's second
//! before the next is asked for.
//!
//! The new-game code is `quest_run`'s own, `fo4_vm::run`'s library run;
//! a driver steps its clock loop with a horizon
//! (`fo4_vm::run::NewGame::advance_to`). Without a driver [`new_game`] is
//! `quest_run` itself. Every behaviour reading the play
//! mode adds is a pending rule of `spec/hypotheses.tsv` ([`rules`]); the
//! reach of an activation and the walker's speed are the caller's.
use fo4_plugin::{typed::Store, FormKey};
use fo4_scene::timeline::Timeline;
use fo4_vm::Vm;

pub mod ahead;
pub mod elevator;
pub mod input;
pub mod lines;
pub mod link;
pub mod live;
pub mod objective;
pub mod options;
pub mod pick;
pub mod report;
pub mod route;
mod run;
pub mod setup;
pub mod situation;
pub mod state;
pub mod step;
pub mod waits;
pub mod walker;
pub mod words;
pub mod world;

pub use fo4_vm::player::Action as PlayerAction;
pub use fo4_vm::track::Point;

/// Names of the play mode's rules in `spec/hypotheses.tsv`.
pub mod rules {
    /// The window's objective aid points at the nearest target of the
    /// displayed objective whose alias holds a placed reference, in the
    /// walker's space, else at the load door toward one
    /// (`--play-objective-aim`, [`crate::objective`]).
    pub const OBJECTIVE_AIM: &str = "play_objective_target_nearest_v1";
    /// Under `OBJECTIVE_AIM`, the aid gives the way over the stored
    /// navigation meshes to the point it aims at and that way's next turn
    /// (`--play-objective-route`, [`crate::route`]).
    pub const OBJECTIVE_ROUTE: &str = "play_objective_route_navmesh_v1";
    /// Under `OBJECTIVE_ROUTE`, a stored triangle whose flag byte 16 sets
    /// bit 2 is water and the way avoids it while a dry way exists
    /// (`--play-objective-route-dry`, [`crate::route::WATER_BIT`]).
    pub const OBJECTIVE_ROUTE_DRY: &str = "play_objective_route_water_flag_v1";
    /// Under `OBJECTIVE_ROUTE`, a stored triangle whose flag byte 16 sets
    /// bit 1 is a road and the way keeps to the roads while a way along
    /// them is not much longer (`--play-objective-route-roads`,
    /// [`crate::route::ROAD_BIT`]).
    pub const OBJECTIVE_ROUTE_ROADS: &str = "play_objective_route_road_flag_v1";
    /// A static whose model is a leaf has its own collision out of the
    /// walking world while the collision marker boxes meeting it are all
    /// down (`--play-static-leaf-collision`, [`crate::live::Live::with_leaves`]).
    pub const STATIC_LEAF_COLLISION: &str = "play_static_leaf_collision_follows_drawing_v1";
    /// Under `OBJECTIVE_AIM`, at the objective's target the aid names what
    /// the quest's next stages not done wait for, from the stage-setter
    /// table (`--play-objective-waits`, [`crate::waits`]).
    pub const OBJECTIVE_WAITS: &str = "play_objective_waits_setters_v1";
    /// Under `OBJECTIVE_WAITS`, with no objective displayed the aid names
    /// what the next stages of the quest whose stage the run set last wait
    /// for (`--play-objective-waits-latest`,
    /// [`crate::waits::latest_stage_quest`]).
    pub const OBJECTIVE_WAITS_LATEST: &str = "play_objective_waits_latest_stage_v1";
    /// Under `OBJECTIVE_WAITS`, a stage a dialogue line a scene plays sets
    /// waits on the scene, not on the person's talk, and the stages read go
    /// on to the first that wait on an act
    /// (`--play-objective-waits-scene-lines`, [`crate::waits::scene_lines`]).
    pub const OBJECTIVE_WAITS_SCENE_LINES: &str = "play_objective_waits_scene_lines_v1";
    /// Under `OBJECTIVE_AIM`, a target whose stored conditions are false
    /// for the run's quest state is not pointed at
    /// (`--play-objective-target-conditions`,
    /// [`crate::objective::target_holds`]).
    pub const OBJECTIVE_TARGET_CONDITIONS: &str = "play_objective_target_conditions_v1";
    /// The window's aid reads a distance registration the run holds
    /// between the player and a placed reference, not raised yet, as a
    /// place the run waits for the walker to come within, and gives the
    /// step into it (`--play-objective-distance`, [`crate::step`]).
    pub const OBJECTIVE_DISTANCE: &str = "play_objective_distance_registration_v1";
    /// The run's player point is the walker's feet, sampled at each of the
    /// walker's ticks and joined by straight moves.
    pub const PLAYER_FEET: &str = "play_player_point_walker_feet_v1";
    /// The run's real-time clock is the play clock: one second of input
    /// (a scripted second, a window frame's wall time) is one second of
    /// the run.
    pub const RUN_CLOCK: &str = "play_run_clock_input_seconds_v1";
    /// The activation input activates the first placed reference whose
    /// collision the eye's ray meets within the caller's reach.
    pub const ACTIVATE_RAY: &str = "play_activate_collision_ray_v1";
    /// The ray also meets the object bounds (OBND) of placed references
    /// the walking world holds no collision for, placed by the reference's
    /// transform (`--play-pick-bounds`).
    pub const ACTIVATE_BOUNDS: &str = "play_activate_object_bounds_v1";
    /// The walking world follows the run's state at each slice as a
    /// timeline frame at that second does: the collision of a reference
    /// the frame would not draw leaves, of one it would draw enters, of a
    /// moved one moves by the move's translation (`--play-live-world`).
    pub const LIVE_COLLISION: &str = "play_live_collision_follows_run_v1";
    /// The activation of a placed door whose `XTEL` names a door puts the
    /// walker at the `XTEL` position in that door's space at the
    /// activation's second (`--play-load-doors`).
    pub const LOAD_DOOR: &str = "play_load_door_activation_v1";
    /// The run reads trigger volumes and placed actors about the walker's
    /// points as it reaches them, as it reads them about the caller's track
    /// (`--play-region-walker`).
    pub const REGION: &str = "play_region_around_walker_v1";
    /// Under the object bounds reading, the boxes of references whose base
    /// is a static, a static collection or a movable static are left out
    /// (`--play-pick-bounds-activatable`).
    pub const BOUNDS_NOT_STATIC: &str = "play_activate_bounds_not_static_v1";
    /// The record types `BOUNDS_NOT_STATIC` leaves out.
    pub const STATIC_KINDS: [[u8; 4]; 3] = [*b"STAT", *b"SCOL", *b"MSTT"];
    /// The collision of a reference the caller names, placed as stored and
    /// split by the nodes its model's sequences move, follows the
    /// translation keys of each sequence the run's animation graph starts
    /// on it from the second the run starts it; before any, its stored
    /// transforms (`--play-elevator REF`).
    pub const ELEVATOR_RUN_SEQUENCE: &str = "play_elevator_run_sequence_v1";
    /// When a ride that carried the walker ends, the load door placed
    /// nearest the walker's feet among those inside the named reference's
    /// collision box (grown by the activation's reach) takes the walker
    /// through, as an activation of it would (`--play-elevator-door`).
    pub const ELEVATOR_END_DOOR: &str = "play_elevator_end_load_door_v1";
    /// Under `ELEVATOR_RUN_SEQUENCE`, a node a sequence controls with a
    /// transform interpolator but no translation keys moves, from the
    /// second the run starts the sequence, to the translation the
    /// interpolator holds it at (the drawing side's
    /// `nif_sequence_interpolator_held_pose_v1`) and stays there after, as a
    /// keyed node holds its last key (`--play-elevator-held-pose`).
    pub const ELEVATOR_HELD_POSE: &str = "play_elevator_held_pose_v1";
    /// Under `ELEVATOR_RUN_SEQUENCE`, in place of the translations: a named
    /// reference's collision sources go by the deepest node of their
    /// body's chain that any of the model's sequences sets through a
    /// transform interpolator, and each such part moves, from the second
    /// the run starts a sequence, by the rigid motion the sequence gives
    /// its chain up to that node (the drawing side's
    /// `nif_sequence_chain_pose_v1` and `walk_platform_rigid_motion_v1`),
    /// holding the last motion after; a part the sequence does not set
    /// keeps its motion (`--play-elevator-rigid`).
    pub const ELEVATOR_RIGID: &str = "play_elevator_rigid_v1";
    /// Under `ELEVATOR_END_DOOR`, the load doors whose `XTEL` leads into
    /// the space the walker left by its last change of space (a load door,
    /// a `MoveTo` or a sit) are left out: a ride's end does not take the
    /// walker back where it came from (`--play-elevator-door-onward`).
    pub const ELEVATOR_END_DOOR_ONWARD: &str = "play_elevator_end_door_onward_v1";
    /// Under `ELEVATOR_END_DOOR`, a ride that carried the walker and whose
    /// last key passed while the walker was in the air (it lost the piece
    /// under its feet for a moment, pushing against the shaft) ends for
    /// the walker when it next stands on the ride's piece; standing on
    /// anything else first drops it (`--play-elevator-door-landing`).
    pub const ELEVATOR_END_LANDING: &str = "play_elevator_end_landing_v1";
    /// A load door whose place (its XTEL position) lies where a rigid part
    /// of a named reference of the new space stands at its started track's
    /// last key, while that part is still on its way there, puts the walker
    /// on the part where it stands now: the place carried back with the
    /// part (`--play-elevator-door-arrival`).
    pub const ELEVATOR_DOOR_ARRIVAL: &str = "play_elevator_door_arrival_on_ride_v1";
    /// The box of a collision marker (`walk_collision_marker_box_v1`)
    /// placed enabled with no enable parent, among a walking world's loaded
    /// references or the worldspace's persistent references within one
    /// grid square more than the cells read, stands in the walking world as
    /// that reference's collision; the live world takes it out when the run
    /// disables the reference (`--play-marker-boxes`).
    pub const MARKER_BOXES: &str = "play_collision_marker_boxes_v1";
    /// Under `MARKER_BOXES`, a box whose reference stores a collision layer
    /// word (`XTRI`) of a layer a walking character passes (the ray picks'
    /// 39 to 44 and the navigation cutter's 49, `world::PASSED_LAYERS`)
    /// stays out of the walking world; a box with no word, or another,
    /// stands as before (`--play-marker-box-layers`).
    pub const MARKER_BOX_LAYER_PASSED: &str = "play_collision_marker_box_layer_passed_v1";
    /// Under `MARKER_BOX_LAYER_PASSED`, the passed layers are the indexes of
    /// the load order's collision layer records that the record of the
    /// character's layer (`world::CHARACTER_LAYER`) does not list as ones
    /// it collides with; `world::PASSED_LAYERS` when the records give none
    /// (`--play-marker-box-layer-records`).
    pub const MARKER_BOX_LAYER_RECORDS: &str = "play_collision_marker_box_layer_records_v1";
    /// A `MoveTo` the run calls on the player with zero offsets and a
    /// target whose place the world model settles puts the walker at the
    /// target's position in the target's space (the walking world of its
    /// cell built), at the walker's second when the run asks for the next
    /// slice (`--play-player-moveto`).
    pub const PLAYER_MOVETO: &str = "play_player_moveto_v1";
    /// A sit the run gives the player (a script's activation of a
    /// furniture read as a sit, or the caller's sit) in a furniture placed
    /// in another space than the walker's puts the walker at the furniture
    /// reference's stored position in that space, as `PLAYER_MOVETO` puts
    /// it at a target; in the walker's own space it is not followed (the
    /// walk stands for the way there) (`--play-player-sits`).
    pub const PLAYER_SIT: &str = "play_player_sit_furniture_v1";
    /// The furniture a followed sit puts the walker in has no collision in
    /// the walking world while the walker's feet stand inside its object
    /// bounds (OBND through the reference's stored transform, widened by
    /// the walker's radius); once they stand outside, its collision is
    /// back (`--play-sit-passable`, with `--play-player-sits`).
    pub const SIT_PASSABLE: &str = "play_sit_furniture_passable_until_left_v1";
    /// A followed sit (`PLAYER_SIT`) puts the walker at the furniture's
    /// marker nearest the furniture's stored position (its SNAM entry read
    /// under `furniture_marker_snam_v1`, through the placement's stored
    /// transform) instead of the stored position itself
    /// (`--play-player-sit-marker`, with `--play-player-sits`).
    pub const PLAYER_SIT_MARKER: &str = "play_player_sit_marker_v1";
    /// The caller's timed open of a reference it names (`--assume-open
    /// REF@SECONDS`, with its `--action-after` gate) is the walker's
    /// activation of that reference: the run gets the open with the
    /// activation, at its second, and no timed open
    /// (`--play-activate-opens REF`).
    pub const ACTIVATE_OPENS: &str = "play_activate_opens_v1";
    /// The caller's timed activation of a reference it names
    /// (`--assume-activate REF@SECONDS`, with its `--action-after` gate) is
    /// the walker's activation of that reference: the run gets the
    /// activation when the person makes it, and no timed one
    /// (`--play-activate-person REF`).
    pub const ACTIVATE_PERSON: &str = "play_activate_person_v1";
    /// The activation's ray meets what it enters first: a box or a body
    /// the eye stands inside (met at distance 0) only when the ray meets
    /// nothing from outside, the named platforms through their collision,
    /// their object bounds left out, and no box of a base that names no
    /// model (`--play-pick-first-met`).
    pub const ACTIVATE_FIRST_MET: &str = "play_activate_ray_first_met_v1";
    /// The activation's ray meets the run's actors in the walker's space,
    /// each an upright box of [`crate::walker::ACTOR_BOX_HALF_WIDTH`] and
    /// [`crate::walker::ACTOR_BOX_HEIGHT`] standing where the run last put
    /// it (`--play-pick-actors`).
    pub const ACTIVATE_ACTOR_BOX: &str = "play_activate_actor_box_v1";
    /// The walker's open or activation of a reference whose caller's timed
    /// open or activation it replaces (`ACTIVATE_OPENS`, `ACTIVATE_PERSON`)
    /// stands for that action as written: a stage it sets takes the
    /// written second as the reference from which the actions held until
    /// that stage keep their offset (`fo4_vm`'s
    /// `caller_action_after_keeps_offset_v1`; `--play-action-after-offset`).
    pub const ACTIVATE_WRITTEN_SECOND: &str = "play_activate_written_second_v1";
    /// A placed door that the run's scripts last closed
    /// (`ObjectReference.SetOpen(false)`) and whose activation they last
    /// blocked (`ObjectReference.BlockActivation` with its first argument
    /// true) stands in the walking world as the box of its base's object
    /// bounds placed by the reference, until a script opens it, unblocks
    /// its activation or disables it (`--play-held-doors`).
    pub const HELD_DOORS: &str = "play_door_closed_blocked_holds_v1";
    /// Under `HELD_DOORS`, a door the person opens (a reference
    /// `--play-activate-opens` names) whose reference stores no `ONAM` (the
    /// field xEdit publishes as "Open by Default") is closed at load: its
    /// open state, until a script's `SetOpen` or the person's open of it,
    /// is closed. Any other door keeps no state until a script sets one,
    /// as before (`--play-held-doors-at-load`).
    pub const HELD_DOORS_AT_LOAD: &str = "play_door_closed_at_load_v1";
    /// The window draws a loaded door the walker's held doors' reading has
    /// held by its model as stored while its box stands, posed at the last
    /// key of its model's sequence named Open once the box left, and not
    /// before the reading first holds it (`fo4-view --draw-held-doors`).
    pub const DOOR_DRAWN: &str = "play_door_drawn_as_held_v1";
    /// A loaded door whose collision the readiness refuses stands in every
    /// walking world by its model's collision in its open pose: the parts
    /// whose body chain no controller sequence of the model sets (its
    /// frame) as stored, each part a sequence sets where the model's
    /// sequence named Open leaves it at its last key; a door with no frame,
    /// or whose Open moves no part of its collision, stays out
    /// (`--play-door-open-collision`).
    pub const DOOR_OPEN_COLLISION: &str = "play_door_collision_open_pose_v1";
    /// A door whose collision stands in its open pose is open for the held
    /// doors' reading (drawn open, its prompt close); the person's
    /// activation of a door that reading shows open closes it (its box
    /// stands, the run given the activation alone), and of one the person
    /// closed opens it again (`--play-door-toggle`).
    pub const DOOR_TOGGLE: &str = "play_door_activation_toggles_v1";
    /// A door whose activation the run's scripts last blocked
    /// (`BlockActivation(true)`) is left as it stands by the person's
    /// activation while the held doors' reading shows it open: no close,
    /// no open given to the run, the activation itself still given; its
    /// prompt shows its name alone (`--play-door-toggle-blocked`).
    pub const DOOR_TOGGLE_BLOCKED: &str = "play_door_toggle_blocked_unchanged_v1";
    /// A held door whose reference stores `ONAM` (published as open by
    /// default) and whose collision is not in the walking world is open
    /// for the held doors' reading from load: no box, drawn at its Open
    /// sequence's last key, its prompt close; the person's activation
    /// closes it under the toggle (`--play-door-stored-open`).
    pub const DOOR_STORED_OPEN: &str = "play_door_stored_open_v1";
    /// A door whose model's sequence named Open moves only skinned shapes
    /// (no drawn shape without a skin under the nodes it sets) is drawn
    /// with those shapes skinned by the model's own nodes, each node that
    /// sequence sets through a transform interpolator taking its local
    /// transform at the sequence's last key once the held doors' reading
    /// shows the door open, as stored while it shows it closed; the
    /// window offers its prompt and the objective aid's way uses it like
    /// any other door (`--play-door-skin-posed`).
    pub const DOOR_SKIN_POSED: &str = "play_door_skin_posed_v1";
    /// Under `DOOR_SKIN_POSED`, a door whose sequence named Open moves
    /// only skinned shapes holds the walker while shut by its moving
    /// collision parts as stored (where its leaf is drawn shut), not by
    /// the box of its object bounds, and its parts in their open pose
    /// stand only while it is open (`--play-door-shut-leaf`).
    pub const DOOR_SHUT_LEAF: &str = "play_door_shut_leaf_collision_v1";
    /// Under `DOOR_SHUT_LEAF`, with such a door standing open: a hold
    /// at its open leaf or a post near its gap's line is answered by the
    /// step along the line to the gap's middle, and a way crossing the gap
    /// crosses at its middle (viewer words; `--play-door-gap-aside`).
    pub const DOOR_GAP_ASIDE: &str = "play_door_gap_aside_v1";
    /// The objective aid's next turn lying behind the facing near the
    /// feet (the person walked past it) gives way to the turn after it
    /// when a copy of the walker walks straight there (viewer words;
    /// `--play-turn-passed`).
    pub const TURN_PASSED_CUT: &str = "play_turn_passed_cut_v1";
    /// Under `DOOR_GAP_ASIDE`: a hold by any part of such a door standing
    /// open, whatever the facing, is told the gap's side and units, and
    /// that the objective aid's way does not go through the gate when it
    /// does not cross the gap (viewer words; `--play-door-gap-leaf`).
    pub const DOOR_GAP_OPEN_LEAF: &str = "play_door_gap_open_leaf_v1";
    /// Under `DOOR_GAP_ASIDE`: the step into an open gap is said as a turn
    /// in eighths of a full turn and the units to the point in front of
    /// the gap's middle, then the turn through it, as the walker's keys
    /// walk it (viewer words; `--play-door-gap-bearing`).
    pub const DOOR_GAP_BEARING: &str = "play_door_gap_bearing_v1";
    /// An open gate's step said only when a person keying its words as
    /// they read them gets through (viewer words; `--play-door-gap-keyed`).
    pub const DOOR_GAP_KEYED: &str = "play_door_gap_keyed_v1";
    /// Under `DOOR_GAP_ASIDE`: a hold by a part of such a door held shut
    /// that the person's activation opens is told to open it, and whether
    /// the way goes through it (viewer words; `--play-door-shut-open`).
    pub const DOOR_SHUT_OPEN: &str = "play_door_shut_open_said_v1";
    /// The objective aid's way giving way to one whose next turn lies
    /// behind the person is said as a change, with why in a word, before
    /// the turn (viewer words; `--play-way-changed`).
    pub const WAY_CHANGED: &str = "play_way_changed_said_v1";
    /// A next turn a long leg away said as `ahead, bear left` or `ahead,
    /// bear right` up to an eighth and a half of a turn off the facing
    /// (viewer words; `--play-long-leg-bearing`, not in the play preset:
    /// measured in round 58 and not taken).
    pub const LONG_LEG_BEARING: &str = "play_long_leg_bearing_v1";
    /// A narrow stretch entered on the leg after the next turn, within
    /// a reach of the turn, said with that turn however far the feet are
    /// (viewer words; `--play-narrow-next-leg`).
    pub const NARROW_NEXT_LEG: &str = "play_narrow_after_turn_leg_v1";
    /// The drop words about a next turn and the way's end read from the
    /// walk the line's own side words say, as far as a person overshoots
    /// (viewer words; `--play-drop-literal`).
    pub const DROP_LITERAL: &str = "play_drop_literal_walk_v1";
    /// The window's way round asked for a hold one slice before the held
    /// cue comes up, and for a hold let go that had stood that long
    /// (viewer words; `--play-held-answer-early`).
    pub const HELD_ANSWER_EARLY: &str = "play_hold_answered_before_cue_v1";
    /// The worldspace's persistent references (those of its cells'
    /// persistent groups) whose stored position lies in a grid square the
    /// walking world loads join that build's scene before its collision
    /// is read, as `world_persistent_refs_drawn_in_square_v1` joins them
    /// to the drawing: their collision stands as any loaded reference's
    /// (`--play-collision-persistent`).
    pub const WORLD_PERSISTENT_COLLISION: &str = "play_world_persistent_refs_walk_in_square_v1";
    /// A placed reference whose base is a movable static (MSTT) and whose
    /// object bounds, placed, are no longer than
    /// `crate::world::LIGHT_MOVABLE_MAX` along any axis has no collision in
    /// the walking world: the walker passes it, and it stays drawn
    /// (`--play-light-movables`).
    pub const LIGHT_MOVABLE_PASSED: &str = "play_light_movable_static_passed_v1";
    /// In a worldspace, a tick that would take the walker's feet from a
    /// grid square whose terrain the walking world loaded into one of the
    /// follow grid whose terrain it did not (no cell, no LAND, a refused
    /// terrain) is not taken: the walker stands, held (`--play-land-edge`).
    pub const LAND_EDGE: &str = "play_walk_held_at_land_edge_v1";
    /// Every rule above.
    pub const ALL: [&str; 60] = [
        PLAYER_FEET,
        RUN_CLOCK,
        ACTIVATE_RAY,
        ACTIVATE_BOUNDS,
        LIVE_COLLISION,
        LOAD_DOOR,
        REGION,
        BOUNDS_NOT_STATIC,
        ELEVATOR_RUN_SEQUENCE,
        ELEVATOR_END_DOOR,
        ELEVATOR_HELD_POSE,
        ELEVATOR_RIGID,
        ELEVATOR_END_DOOR_ONWARD,
        ELEVATOR_END_LANDING,
        ELEVATOR_DOOR_ARRIVAL,
        MARKER_BOXES,
        MARKER_BOX_LAYER_PASSED,
        MARKER_BOX_LAYER_RECORDS,
        PLAYER_MOVETO,
        PLAYER_SIT,
        SIT_PASSABLE,
        PLAYER_SIT_MARKER,
        ACTIVATE_OPENS,
        ACTIVATE_PERSON,
        ACTIVATE_FIRST_MET,
        ACTIVATE_ACTOR_BOX,
        ACTIVATE_WRITTEN_SECOND,
        HELD_DOORS,
        HELD_DOORS_AT_LOAD,
        DOOR_DRAWN,
        DOOR_OPEN_COLLISION,
        DOOR_TOGGLE,
        DOOR_TOGGLE_BLOCKED,
        DOOR_STORED_OPEN,
        DOOR_SKIN_POSED,
        DOOR_SHUT_LEAF,
        DOOR_GAP_ASIDE,
        DOOR_GAP_OPEN_LEAF,
        DOOR_GAP_BEARING,
        DOOR_GAP_KEYED,
        DOOR_SHUT_OPEN,
        WAY_CHANGED,
        LONG_LEG_BEARING,
        NARROW_NEXT_LEG,
        DROP_LITERAL,
        HELD_ANSWER_EARLY,
        TURN_PASSED_CUT,
        WORLD_PERSISTENT_COLLISION,
        LIGHT_MOVABLE_PASSED,
        LAND_EDGE,
        OBJECTIVE_AIM,
        OBJECTIVE_ROUTE,
        OBJECTIVE_ROUTE_DRY,
        OBJECTIVE_ROUTE_ROADS,
        STATIC_LEAF_COLLISION,
        OBJECTIVE_WAITS,
        OBJECTIVE_WAITS_LATEST,
        OBJECTIVE_WAITS_SCENE_LINES,
        OBJECTIVE_TARGET_CONDITIONS,
        OBJECTIVE_DISTANCE,
    ];
}

/// One player action of a slice: an activation (or another action of
/// `fo4_vm::player`) of a placed reference at a second of the run.
#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    pub at: f64,
    pub action: PlayerAction,
    pub reference: FormKey,
}

/// The input up to a second: the player's track points after the last one
/// the run has (none when the player stood still), the player's actions,
/// and the second `until` the run may advance to. The player stands at the
/// last point from its second until `until`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slice {
    pub points: Vec<Point>,
    pub until: f64,
    pub actions: Vec<Act>,
}

/// What a driver gives when the run asks for more input.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    /// More input.
    Slice(Slice),
    /// The input is over: the player stays at the last point and the run
    /// goes on to its end as `quest_run` does after the track's end.
    Finish,
    /// End the run now (a window closed): what is due later does not
    /// happen; the outputs are written as they stand.
    Stop,
}

/// The run as a driver sees it when the run asks for input.
pub struct View<'a, 'v> {
    pub vm: &'a Vm<'v>,
    pub store: &'a Store,
    pub(crate) sources: (&'a fo4_core::Manifest, &'a fo4_vfs::Vfs),
    pub(crate) loaded: Option<&'a fo4_vm::track::Track>,
    pub(crate) timeline: &'a dyn Fn() -> Option<Timeline>,
}
impl View<'_, '_> {
    /// The run's present second.
    pub fn now(&self) -> f64 {
        self.vm.world.now[fo4_vm::world::Clock::Real as usize]
    }
    /// The manifest and the mounted files the run reads.
    pub fn sources(&self) -> (&fo4_core::Manifest, &fo4_vfs::Vfs) {
        self.sources
    }
    /// The caller's track as the run loaded it (`--track`, with the points
    /// `--load-doors` adds), before the play mode cut it at the start.
    pub fn loaded_track(&self) -> Option<&fo4_vm::track::Track> {
        self.loaded
    }
    /// The second of the last point of the run's track.
    pub fn track_end(&self) -> Option<f64> {
        self.vm
            .world
            .place
            .track
            .as_ref()
            .and_then(|t| t.points.last())
            .map(|p| p.t)
    }
    /// The run's timeline so far with line texts
    /// (`fo4_vm::timeline::Recorder::finish`); `None` without
    /// `--timeline`. It reads labels and strings: call it when something
    /// changed, not every slice.
    pub fn timeline(&self) -> Option<Timeline> {
        (self.timeline)()
    }
}

/// Gives the run its input.
pub trait Driver {
    /// The next slice: called when everything due before the last slice's
    /// second has run.
    fn next(&mut self, run: &View<'_, '_>) -> Next;
    /// The run as it ended (its clocks stopped or the input stopped it),
    /// before its outputs are written: a reader of the final state (the
    /// headless read-outs of a jump) looks here. Nothing by default.
    fn ended(&mut self, _run: &View<'_, '_>) {}
    /// The run's `--next-blockers` stage-setter table when the driver
    /// already has it from the same records and scripts
    /// (`fo4_vm::run::Stepper::setters_table`; since W2f the play window's
    /// rows' process builds it during play). `None`, the default, has the
    /// run build it.
    fn setters_table(&mut self, _story: bool, _outer: bool) -> Option<fo4_vm::setters::Table> {
        None
    }
}

/// The play mode's counts by text.
pub type Counts = std::collections::BTreeMap<String, u64>;

/// What a run gives back: its driver and the play counts.
pub type Played = (Option<Box<dyn Driver>>, Counts);

/// The play mode's own switches for the run (the walker's are its
/// driver's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Read trigger volumes and placed actors about the walker's points as
    /// it reaches them (`--play-region-walker`,
    /// `play_region_around_walker_v1`).
    pub region: bool,
    /// When the track grows, compute again the function 1 marks of the
    /// scenes waiting on a distance condition
    /// (`fo4_vm::scene::recheck_distance_marks`) instead of offering them
    /// their completion again (`--play-recheck-marks`; a policy of the
    /// play mode, no game claim: it makes the stepped run log what
    /// `quest_run` logs).
    pub recheck_marks: bool,
    /// The caller's process ends soon after the run's outputs are written
    /// (since W2h, the play window's policy at its close): the run leaves
    /// what it would only drop to the process's exit
    /// (`fo4_vm::run::Stepper::leave_to_exit`); the outputs are the same.
    pub leave_to_exit: bool,
}

/// [`new_game`] with the play mode's own switches.
pub fn new_game_with(
    args: Vec<String>,
    driver: Option<Box<dyn Driver>>,
    options: Options,
) -> Result<Played, Box<dyn std::error::Error>> {
    run::new_game(args, driver, options)
}

/// Runs `quest_run` with these arguments (`MANIFEST new-game OUT_DIR
/// [switches...]`): with a driver, its clock loop is stepped by the
/// driver's input; without, it is `quest_run` unchanged. The run's
/// `--track FILE` gives the start (its first point) and the area the world
/// model reads (the cells about its points, as without play); its points
/// after the start are replaced by the driver's. Returns the driver and
/// the play counts.
pub fn new_game(
    args: Vec<String>,
    driver: Option<Box<dyn Driver>>,
) -> Result<Played, Box<dyn std::error::Error>> {
    run::new_game(args, driver, Options::default())
}

/// A driver that gives the run its own track back slice by slice (the
/// play mode's check: the stepped run of a track against `quest_run` with
/// it): the caller's track as the run loaded it ([`View::loaded_track`]).
/// Each slice holds the points up to `step` seconds after the run's
/// present second, and at least one point; it ends at its last point.
#[derive(Debug, Clone)]
pub struct Replay {
    pub step: f64,
    points: Option<Vec<Point>>,
    next: usize,
}
impl Replay {
    pub fn new(step: f64) -> Replay {
        Replay {
            step,
            points: None,
            next: 0,
        }
    }
}
impl Driver for Replay {
    fn next(&mut self, run: &View<'_, '_>) -> Next {
        let now = run.now();
        if self.points.is_none() {
            // The points the run kept at its start are its own.
            let end = run.track_end().unwrap_or(f64::NEG_INFINITY);
            let points = run
                .loaded_track()
                .map(|t| t.points.clone())
                .unwrap_or_default();
            self.next = points.iter().take_while(|p| p.t <= end).count();
            self.points = Some(points);
        }
        let points_all = self.points.as_deref().unwrap_or_default();
        let Some(first) = points_all.get(self.next) else {
            return Next::Finish;
        };
        let end = first.t.max(now + self.step);
        let mut points = Vec::new();
        while let Some(p) = points_all.get(self.next) {
            if p.t > end && !points.is_empty() {
                break;
            }
            points.push(p.clone());
            self.next += 1;
        }
        let until = points.last().map_or(end, |p| p.t);
        Next::Slice(Slice {
            points,
            until,
            actions: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_play_rule_is_registered_pending_with_seven_columns() {
        let registry = include_str!("../../../spec/hypotheses.tsv");
        let index = include_str!("../../../spec/README.md");
        for rule in super::rules::ALL {
            let rows: Vec<&str> = registry
                .lines()
                .filter(|l| l.split('\t').next() == Some(rule))
                .collect();
            assert_eq!(rows.len(), 1, "{rule} registered once");
            let cols: Vec<&str> = rows[0].split('\t').collect();
            assert_eq!(cols.len(), 7, "{rule}");
            assert_eq!(cols[5], "pending", "{rule}");
            assert!(index.contains(&format!("| `{rule}` | pending |")), "{rule}");
        }
    }

    #[test]
    fn every_rule_constant_is_in_all() {
        // Each `pub const NAME: &str = "..._vN";` of this file is listed.
        let source = include_str!("lib.rs");
        let mut n = 0;
        for l in source.lines() {
            let Some(v) = l
                .trim_start()
                .strip_prefix("pub const ")
                .and_then(|r| r.split_once(": &str = \""))
                .and_then(|(_, r)| r.strip_suffix("\";"))
            else {
                continue;
            };
            n += 1;
            assert!(super::rules::ALL.contains(&v), "{v} is not in rules::ALL");
        }
        assert_eq!(n, super::rules::ALL.len());
    }
}
