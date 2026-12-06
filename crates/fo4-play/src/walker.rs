//! The headless play mode's driver: the scripted input moves the walker
//! (`fo4_walk`) over the cell's collision, and each of the walker's ticks
//! gives the run the player's point (`play_player_point_walker_feet_v1`)
//! at the second the tick ends (`play_run_clock_input_seconds_v1`); the
//! activation key gives the run the activation of the reference the eye's
//! ray meets first (`play_activate_collision_ray_v1`, [`crate::pick`]).
//!
//! The walker steps in its fixed tick; a command between two ticks cuts
//! the tick at the command's second (a shorter tick), so the input's
//! seconds are kept exactly. While no key is held and the walker stands
//! still on the ground, the slice runs to the next command with no point:
//! the player stands at the last one.
use crate::input::{Command, Controls, Event, Script};
use crate::live::{Decision, Live, RunState};
use crate::world::LoadDoor;
use crate::{pick, Act, Driver, Next, PlayerAction, Point, Slice, View};
use fo4_core::Budget;
use fo4_plugin::FormKey;
use fo4_scene::timeline::norm;
use fo4_walk::{Character, Params, Settings, World};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

mod round;
pub use round::{GoRoundAsk, GoRoundSearch, KeysOut, Pending};

/// A tick that moves the walker's feet less than this (world units) from
/// the last point gives no point: the ground probe's rounding is not a
/// move (a numerical setting).
pub const STILL: f64 = 1e-6;

/// `play_activate_actor_box_v1`: half the width of an actor's box (world
/// units; an assumption, no data of this step gives an actor's
/// activation shape).
pub const ACTOR_BOX_HALF_WIDTH: i16 = 20;
/// `play_activate_actor_box_v1`: an actor's box height above its place
/// (world units; an assumption).
pub const ACTOR_BOX_HEIGHT: i16 = 120;

/// Each actor's space and position (`play_activate_actor_box_v1`).
pub type ActorPlaces = BTreeMap<FormKey, (FormKey, [f64; 3])>;

/// `play_activate_actor_box_v1`: where the run last put each actor, read
/// without changing the run: its stored place, then the caller's or a
/// package's moves applied so far and the places a `MoveTo` with zero
/// offsets gave an actor, in the order of their seconds (keys as
/// [`norm`] gives them; the space and the position).
pub fn actor_places(
    place: &fo4_vm::track::Place,
    moved: &[(f64, FormKey, FormKey, [f64; 3])],
) -> ActorPlaces {
    let mut out = BTreeMap::new();
    for a in &place.actors {
        out.insert(norm(&a.key), (norm(&a.space), a.pos));
    }
    let applied = place.actor_cursor.min(place.actor_moves.len());
    let mut later: Vec<(f64, FormKey, FormKey, [f64; 3])> = place.actor_moves[..applied]
        .iter()
        .map(|m| (m.t, norm(&m.actor), norm(&m.space), m.pos))
        .collect();
    later.extend(moved.iter().map(|(t, k, s, p)| (*t, norm(k), norm(s), *p)));
    later.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, k, space, pos) in later {
        out.insert(k, (space, pos));
    }
    out
}

/// What the actor boxes the ray meets are built from
/// ([`actor_boxes`] with the walker's boxes): the actors' places, the count
/// of changes of the walker's boxes, the walker's space and the actors of
/// `places` the run disabled. The boxes are built again when it changes.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorPick {
    pub places: ActorPlaces,
    pub boxes_changed: u64,
    pub space: Option<FormKey>,
    pub disabled: Vec<FormKey>,
}
impl ActorPick {
    pub fn of(
        places: ActorPlaces,
        boxes_changed: u64,
        space: Option<&FormKey>,
        disabled: &dyn Fn(&FormKey) -> bool,
    ) -> Self {
        let disabled = places.keys().filter(|k| disabled(k)).cloned().collect();
        Self {
            places,
            boxes_changed,
            space: space.cloned(),
            disabled,
        }
    }
}

/// `play_activate_actor_box_v1`: the boxes of the actors of `places`
/// standing in `space` that `skip` keeps (a disabled actor is not met).
pub fn actor_boxes(
    places: &ActorPlaces,
    space: &FormKey,
    skip: &dyn Fn(&FormKey) -> bool,
) -> pick::Boxes {
    let mut boxes = pick::Boxes::default();
    let (w, h) = (ACTOR_BOX_HALF_WIDTH, ACTOR_BOX_HEIGHT);
    for (k, (s, pos)) in places {
        if s != space || skip(k) {
            continue;
        }
        let mut frame = fo4_scene::transform::Transform::IDENTITY;
        frame.translation = *pos;
        if boxes.push(k.clone(), frame, [-w, -w, 0, w, w, h]) {
            boxes.kinds.push(Some(*b"ACHR"));
            boxes.modelled.push(Some(true));
        }
    }
    boxes
}

/// The caller's choices for the walker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub params: Params,
    pub settings: Settings,
    /// How far the activation key reaches from the eye (world units): the
    /// caller's number (no data of this step gives it); `None` refuses an
    /// input with `activate`.
    pub reach: Option<f64>,
    /// Ticks the walker may take to settle on the ground under the start
    /// point before the input begins.
    pub settle_ticks: u64,
    /// The shortest slice given to the run (seconds; `--play-slice`): the
    /// walker's ticks are joined into one slice until it lasts this long,
    /// a command or an activation ends it (0: one tick a slice). The run's
    /// outcome does not depend on it; the live world and the walking world
    /// change only between slices.
    pub slice: f64,
    /// The collision readiness readings every walking world the walker
    /// builds again takes (a load door, the moving grid), as the first one
    /// took them ([`crate::world::Options::collision`]).
    pub collision: fo4_scene::readiness::Switches,
    /// `xesp_child_flag_agrees_chain_v1` in every walking world the walker
    /// builds again and in its live world's decisions, as the first one
    /// took it ([`crate::world::Options::child_flag_agrees`],
    /// [`Live::with_child_flag_agrees`];
    /// `--play-collision-child-flag-agrees`).
    pub child_flag_agrees: bool,
    /// The collision markers' boxes in every walking world the walker
    /// builds ([`crate::world::Options::marker_boxes`];
    /// `play_collision_marker_boxes_v1`, `--play-marker-boxes`).
    pub marker_boxes: bool,
    /// With `marker_boxes`, the boxes whose collision layer word is one a
    /// walking character passes left out in every walking world the walker builds
    /// ([`crate::world::Options::marker_box_layers`];
    /// `play_collision_marker_box_layer_passed_v1`, `--play-marker-box-layers`).
    pub marker_box_layers: bool,
    /// With `marker_box_layers`, the passed layers from the load order's
    /// collision layer records
    /// ([`crate::world::Options::marker_box_layer_records`];
    /// `play_collision_marker_box_layer_records_v1`,
    /// `--play-marker-box-layer-records`).
    pub marker_box_layer_records: bool,
    /// The loaded doors' boxes in every walking world the walker builds,
    /// standing while the run holds a door closed with its activation
    /// blocked ([`crate::world::Options::held_doors`];
    /// `play_door_closed_blocked_holds_v1`, `--play-held-doors`).
    pub held_doors: bool,
    /// With `held_doors`, a held door whose reference stores no `ONAM` is
    /// closed at load, and the walker's open of a door
    /// ([`Walker::with_opens`]) opens it
    /// ([`crate::world::Options::held_at_load`];
    /// `play_door_closed_at_load_v1`, `--play-held-doors-at-load`).
    pub held_at_load: bool,
    /// The loaded doors' collision in their open pose in every walking
    /// world the walker builds ([`crate::world::Options::door_open`];
    /// `play_door_collision_open_pose_v1`, `--play-door-open-collision`).
    pub door_open: bool,
    /// With `door_open`: a door whose Open moves only skinned shapes is
    /// drawn posed by its bones, so it is not kept among the doors drawn
    /// still ([`crate::world::Options::door_skin_posed`];
    /// `play_door_skin_posed_v1`, `--play-door-skin-posed`).
    pub door_skin_posed: bool,
    /// With `door_skin_posed`: such a door is held while shut by its
    /// collision parts as stored, its open pose out meanwhile
    /// ([`crate::world::Options::door_shut_leaf`];
    /// `play_door_shut_leaf_collision_v1`, `--play-door-shut-leaf`).
    pub door_shut_leaf: bool,
    /// With `door_shut_leaf`: a hold at a part of a door standing open is
    /// answered by the step to its gap's middle, and the way crosses an
    /// open gap at its middle ([`Walker::gap_aside`],
    /// [`Walker::way_through_gaps`]; `play_door_gap_aside_v1`,
    /// `--play-door-gap-aside`).
    pub door_gap: bool,
    /// With `door_gap`: a hold by any part of such a door standing open,
    /// whatever the facing, is told the gap's side and units, and that the
    /// way does not go through when it does not ([`Walker::gap_aside`];
    /// `play_door_gap_open_leaf_v1`, `--play-door-gap-leaf`).
    pub door_gap_leaf: bool,
    /// With `door_gap`: the gap's step is said as a bearing from the
    /// facing and the units to the point in front of the gap's middle,
    /// then the turn through it, each checked by the walker's own keys
    /// ([`Walker::gap_aside`], [`GateStep`];
    /// `play_door_gap_bearing_v1`, `--play-door-gap-bearing`).
    pub door_gap_bearing: bool,
    /// With `door_gap_bearing`: the gap's step said only when a person
    /// keying its words as they read them gets through
    /// ([`Walker::gate_keyed`]: a quarter turn for `sharp`, the forward key
    /// held for the units' time), turned in quarters and bears only, and
    /// the gap the way does not go through said only when the person
    /// keying its words gets to it ([`Walker::gap_bearing`];
    /// `play_door_gap_keyed_v1`, `--play-door-gap-keyed`).
    pub door_gap_keyed: bool,
    /// With `door_shut_leaf`: a hold by a part of such a door held shut
    /// that the person's activation opens is told to open it (the
    /// prompt's key), and that the way does not go through when it does
    /// not cross the door's line ([`Walker::gap_aside`], [`GateStep::open`];
    /// `play_door_shut_open_said_v1`, `--play-door-shut-open`).
    pub door_shut_open: bool,
    /// The objective aid's way replaced by one whose next turn lies
    /// behind the person: the line says the way changed and why
    /// ([`crate::words::way_changed_said`]; `play_way_changed_said_v1`,
    /// `--play-way-changed`).
    pub way_changed: bool,
    /// A next turn [`crate::words::LONG_LEG`] units or more away said as
    /// `ahead, bear left` or `ahead, bear right` up to
    /// [`crate::words::LONG_LEG_BEAR`] degrees off the facing
    /// ([`crate::words::long_leg_side`]; `play_long_leg_bearing_v1`,
    /// `--play-long-leg-bearing`).
    pub long_leg_bearing: bool,
    /// A narrow stretch entered on the leg after the next turn, within
    /// [`crate::route::NARROW_SAID_WITHIN`] of the turn, said with that
    /// turn ([`crate::words::narrow_next_leg`];
    /// `play_narrow_after_turn_leg_v1`, `--play-narrow-next-leg`).
    pub narrow_next_leg: bool,
    /// The drop words read from the person's own walk: the turn the side
    /// words say (`bear` or a quarter turn) walked as far as a person
    /// overshoots a turn ([`crate::words::edges_with`],
    /// [`crate::words::Literal`]; `play_drop_literal_walk_v1`,
    /// `--play-drop-literal`).
    pub drop_literal: bool,
    /// The window's way round asked for a hold once it has stood the held
    /// cue's half second less one slice (`slice`), and for a hold let go
    /// that had stood that long, so that the side to go round is found by
    /// the slice before the cue comes up (the window's
    /// `fo4_play::words::go_round_answered` with
    /// [`crate::words::answer_held_seconds`]; `play_hold_answered_before_cue_v1`,
    /// `--play-held-answer-early`).
    pub held_answer_early: bool,
    /// The way's next turn passed: a turn behind the facing near the feet
    /// gives way to the turn after it when a copy walks straight there
    /// ([`Walker::cut_passed_turn`]; `play_turn_passed_cut_v1`,
    /// `--play-turn-passed`).
    pub turn_passed: bool,
    /// With `held_doors` and `door_open`: a door standing in its open pose
    /// is open for the held doors' reading, and the person's activation
    /// closes a door that reading shows open and opens again one the
    /// person closed ([`Walker::held_door_states`], [`door_toggle`];
    /// `play_door_activation_toggles_v1`, `--play-door-toggle`).
    pub door_toggle: bool,
    /// With `door_toggle`: a door whose activation the run last blocked is
    /// left as it stands by the person's activation while the held doors'
    /// reading shows it open ([`door_toggle`];
    /// `play_door_toggle_blocked_unchanged_v1`, `--play-door-toggle-blocked`).
    pub door_toggle_blocked: bool,
    /// With `door_toggle`: a held door whose reference stores `ONAM` is open
    /// for the held doors' reading from load ([`Walker::held_door_states`];
    /// `play_door_stored_open_v1`, `--play-door-stored-open`).
    pub door_stored_open: bool,
    /// The worldspace's persistent references of the loaded squares in
    /// every walking world the walker builds
    /// ([`crate::world::Options::persistent`];
    /// `play_world_persistent_refs_walk_in_square_v1`,
    /// `--play-collision-persistent`).
    pub persistent: bool,
    /// The small movable statics stay out of the walking worlds the walker
    /// builds again ([`crate::world::Options::light_movables`];
    /// `play_light_movable_static_passed_v1`, `--play-light-movables`).
    pub light_movables: bool,
    /// The static leaves listed for the live world in the walking worlds
    /// the walker builds again ([`crate::world::Options::static_leaves`];
    /// `play_static_leaf_collision_follows_drawing_v1`).
    pub static_leaves: bool,
    /// The longest standing slice (seconds; `--play-stand`), and how far
    /// ahead the walker looks for a moving platform before it stands: a
    /// policy of the play mode, no game claim. `None` (the default): a
    /// standing slice runs to the next command and the walker looks that
    /// far. Commands that arrive while the walker runs ([`Arrivals`]) need
    /// it: the next command is not known beyond the present.
    pub stand: Option<f64>,
    /// The activation's ray meets what it enters first: a box or a body the
    /// eye stands inside only when it meets nothing else, and the named
    /// platforms through their collision, not their object bounds
    /// (`play_activate_ray_first_met_v1`, `--play-pick-first-met`).
    pub first_met: bool,
    /// `--play-pick-actors` (`play_activate_actor_box_v1`): the ray meets
    /// the run's actors as upright boxes ([`actor_boxes`]).
    pub pick_actors: bool,
    /// Record each stretch of blocked ticks with what blocked it
    /// ([`Log::walls`]; `--play-report-walls`, a report only).
    pub report_walls: bool,
    /// Record each change of what the named platforms' parts do under the
    /// walker ([`Log::platforms`]; `--play-report-platforms`, a report only).
    pub report_platforms: bool,
    /// Keep the walker's hold against a blocking shape ([`Held`],
    /// [`Walker::held`]; `--play-held-cue`, a viewer aid).
    pub held_cue: bool,
    /// `play_walk_held_at_land_edge_v1` (`--play-land-edge`): in a
    /// worldspace, a tick that would take the feet from a grid square with
    /// loaded terrain into one without it is not taken.
    pub land_edge: bool,
    /// `--play-build-ahead` (a play-mode policy that changes no outcome):
    /// in a worldspace with the follow grid, the walking world of the grid
    /// square the walker nears is built on a thread of its own
    /// ([`crate::ahead`]) and taken when the walker crosses into it.
    pub build_ahead: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            params: Params::PROVISIONAL,
            settings: Settings::DEFAULT,
            reach: None,
            settle_ticks: 600,
            slice: 0.0,
            collision: fo4_scene::readiness::Switches::default(),
            child_flag_agrees: false,
            marker_boxes: false,
            marker_box_layers: false,
            marker_box_layer_records: false,
            held_doors: false,
            held_at_load: false,
            door_open: false,
            door_skin_posed: false,
            door_shut_leaf: false,
            door_gap: false,
            door_gap_leaf: false,
            door_gap_bearing: false,
            door_gap_keyed: false,
            door_shut_open: false,
            way_changed: false,
            long_leg_bearing: false,
            narrow_next_leg: false,
            drop_literal: false,
            held_answer_early: false,
            turn_passed: false,
            door_toggle: false,
            door_toggle_blocked: false,
            door_stored_open: false,
            persistent: false,
            light_movables: false,
            static_leaves: false,
            stand: None,
            first_met: false,
            pick_actors: false,
            report_walls: false,
            report_platforms: false,
            held_cue: false,
            land_edge: false,
            build_ahead: false,
        }
    }
}

/// Commands that arrive while the walker runs, from a person at a window
/// (`fo4-view --play-keys`): the same commands as a scripted input's
/// ([`crate::input::Command`]), at seconds of the play clock, known for
/// good up to a second the source names (its horizon). The walker asks for
/// them only as far as its next step needs to know them, so it takes the
/// same ticks and gives the run the same slices as it does when the same
/// commands come from a file ([`Script`]): a source and a file holding its
/// commands drive one walker the same way.
pub trait Arrivals {
    /// Waits until every command up to `until` is known; gives the
    /// commands that arrived since the last call, in time order and each
    /// after the horizon the last call gave, and the horizon now (at least
    /// `until`). `None`: the source closed (the window closed) and the
    /// walker stops. `at` and `feet`: the walker's second and feet as it
    /// waits, for a source that shows them.
    fn wait(&mut self, until: f64, at: f64, feet: Option<[f64; 3]>) -> Option<(Vec<Event>, f64)>;

    /// The named platforms where their collision stands at the second
    /// [`Arrivals::wait`] gives next, before each wait while the walker has
    /// any (for a source that shows them with the feet: a window draws
    /// the moving parts and their riders at the tick the feet stand at,
    /// not at the last slice's end). Nothing by default; reads only.
    fn platforms(&mut self, _platforms: Vec<crate::elevator::Platform>) {}

    /// With `--play-held-cue`: the walker's hold ([`Held`]) at the second
    /// [`Arrivals::wait`] gives next, before each wait. Nothing by default.
    fn held(&mut self, _held: Option<Held>) {}
}

/// How far (units, across) the walker's feet must get from where a hold
/// began for the hold to end ([`next_held`]; viewer aid, no rule).
pub const HELD_PROGRESS: f64 = 8.0;

/// How far (units) beyond the capsule a shape may stand and still count as
/// touching it for [`held_top`]: the controller pushes a held capsule out
/// to the shape's surface, so a unit takes every shape that holds it.
pub const HELD_TOUCH: f64 = 1.0;

/// How high above `feet` the shapes holding the walker reach (the held
/// cue's "low obstacle", a viewer aid): the highest point at which a
/// primitive too steep to stand on (beyond the walker's slope limit)
/// touches the capsule standing at `feet`, within [`HELD_TOUCH`]
/// ([`fo4_walk::WorldSet::highest_steep_touch`]); `None` when none does.
/// Before round 34 this was the top of the box of the one primitive the
/// tick met last: one low triangle of a tall rock's or machine's mesh, or
/// a rail's low hull beside its post, read as a low obstacle.
pub fn held_top<K: Ord>(
    space: &fo4_walk::WorldSet<K>,
    c: &Character,
    feet: [f64; 3],
) -> Option<f64> {
    let cos = c.params.max_slope_degrees.to_radians().cos();
    space
        .highest_steep_touch(c.segment(feet), c.params.radius, HELD_TOUCH, cos)
        .map(|z| z - feet[2])
}

/// The walker held against a blocking shape (`--play-held-cue`, a viewer
/// aid that claims nothing about the game): a direction key held, a tick
/// blocked, and the feet no further than [`HELD_PROGRESS`] across from
/// where it began since.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// The second the hold began.
    pub since: f64,
    /// The feet where it began.
    pub at: [f64; 3],
    /// How far the top of the box of the primitive the walker last met
    /// while blocked stands above the feet (units); `None` when not known.
    pub top: Option<f64>,
    /// The last blocked tick was held at the edge of the loaded land
    /// (`play_walk_held_at_land_edge_v1`), not by a shape.
    pub edge: bool,
    /// Where the holding contact lies from the feet on the ground: the unit
    /// horizontal direction against the normal of the wall contact the
    /// last blocked tick recorded ([`toward_contact`]); `None` when none
    /// was recorded or it faced up or down.
    pub toward: Option<[f64; 2]>,
    /// The walking world's source of that wall contact (the last blocked
    /// tick's), for naming what holds the walker ([`Walker::held_reference`]).
    pub source: Option<u32>,
}

/// How many of the walker's radii a check of the way ([`Walker::check_way`])
/// lets its copy slide off a leg (along a wall it brushes) before the leg
/// counts as refused (a viewer's policy). One since the thirty-eighth
/// round (four before): a turn the check passed only by sliding along a
/// wall for several radii is one a person following the line cannot take.
pub const CHECK_SLIDE_RADII: f64 = 1.0;

/// How far a shown corner is kept from solids where the walking world
/// allows (a viewer's policy, [`Walker::settle_way`]): a walker's width
/// (two radii) between the walker standing there and any steep solid.
pub const CORNER_CLEAR_RADII: f64 = 2.0;

/// How far a crowded corner may be moved off the solids it meets (units
/// on the ground), in steps of [`CORNER_STEP`].
pub const CORNER_MOVE_MOST: f64 = 96.0;
pub const CORNER_STEP: f64 = 8.0;

/// A way that comes back within this many units (on the ground) of a
/// point it passed, after more than [`LOOP_LONGER`] times that far along
/// it, returns to a place it passed: the part between is cut
/// ([`Walker::settle_way`]; a viewer's policy).
pub const LOOP_NEAR: f64 = 96.0;
pub const LOOP_LONGER: f64 = 4.0;

/// What [`Walker::settle_way`] changed: corners moved clear, corners left
/// crowded (no clear place within reach), loops cut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settled {
    pub moved: usize,
    pub crowded: usize,
    pub loops: usize,
}

/// How far along a leg (units) the samples [`Walker::bend_point`] looks
/// for a brushed solid at are spaced.
pub const LEG_STEP: f64 = 8.0;

/// How near a leg's ends (units on the ground) [`Walker::bend_point`]
/// leaves its samples out: the corners there were settled already.
pub const LEG_END_KEPT: f64 = 48.0;

/// Cuts out of `points` each stretch after which the way comes back within
/// [`LOOP_NEAR`] of a point it passed, more than [`LOOP_LONGER`] times that
/// distance further along it (the ends kept). Returns how many were cut.
pub fn cut_loops(points: &mut Vec<[f64; 3]>) -> usize {
    let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut cut = 0;
    let mut i = 0;
    while i + 2 < points.len() {
        let mut along = 0.0;
        let mut back = None;
        for j in i + 1..points.len() {
            along += ground(points[j - 1], points[j]);
            let d = ground(points[i], points[j]);
            if j > i + 1 && d <= LOOP_NEAR && along > LOOP_LONGER * d.max(LOOP_NEAR) {
                back = Some(j);
            }
        }
        match back {
            Some(j) => {
                points.drain(i + 1..j);
                cut += 1;
            }
            None => i += 1,
        }
    }
    cut
}

/// What [`Walker::check_way`] found: the units its copy walked along the
/// way, whether it reached the way's end, and where it was refused (its
/// feet then, why, and the placed reference whose collision held it).
#[derive(Debug, Clone, PartialEq)]
pub struct WayCheck {
    pub checked: f64,
    pub whole: bool,
    pub refused: Option<(
        [f64; 3],
        Option<fo4_walk::controller::ProbeStop>,
        Option<FormKey>,
    )>,
    /// The normal (from the shape toward the walker) of the wall contact
    /// that held the copy where it was refused, when one was recorded: the
    /// side the solid stands on, for a window's words.
    pub wall: Option<[f64; 3]>,
    /// Where a walk round the place it was refused found room
    /// ([`Walker::room_beside`]); `None` until looked.
    pub room: Option<Room>,
    /// The first leg walked again after its straight walk slid off
    /// ([`Walker::check_way_more`]), when that walk passed: what the copy
    /// walked instead of the straight leg.
    pub rewalk: Option<Rewalk>,
}

/// The first leg of a checked way walked again ([`WayCheck::rewalk`]):
/// where its straight walk slid off, and the places the copy walked to
/// instead, in order (the way's own corners folded into the first turn
/// told of, with a bend off a brushed solid before any of them,
/// [`Walker::bend_point`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Rewalk {
    /// The copy's feet where the straight walk slid off.
    pub slid: [f64; 3],
    /// The way's index of the first corner walked to.
    pub from: usize,
    /// The way's index of the turn told of (the last corner walked to).
    pub to: usize,
    /// The places walked to, in order: the way's corners `from..=to` with
    /// bends among them.
    pub walked: Vec<[f64; 3]>,
    /// Of those, the bends (no corner of the way).
    pub bends: Vec<[f64; 3]>,
}

/// Of the ways a request's searches found and the check refused, the one
/// whose way left past its held place is shortest (a viewer's policy, the
/// thirty-ninth round: the 37th A's yard showed the last of five searches,
/// which led back past the booth with its hold 4318 units on); `None` when
/// there is none. Takes them.
pub fn best_refused(
    tried: &mut Vec<(crate::route::Way, WayCheck)>,
) -> Option<(crate::route::Way, WayCheck)> {
    let left = |x: &(crate::route::Way, WayCheck)| x.0.length - x.1.checked;
    let i = (0..tried.len()).min_by(|&a, &b| left(&tried[a]).total_cmp(&left(&tried[b])))?;
    let out = tried.swap_remove(i);
    tried.clear();
    Some(out)
}

/// A leg's end in [`Walker::walk_path_trace`]: the copy's feet, whether it
/// got there, why it stopped.
pub type LegEnd = ([f64; 3], bool, Option<fo4_walk::controller::ProbeStop>);

/// The walks round a held place ([`Walker::room_plans`]): where they start
/// and, for each, its side and the three points it walks to.
pub type RoomPlans = ([f64; 3], Vec<(Room, [[f64; 3]; 3])>);

/// The side of a held way a walk round the place found room on (a
/// viewer's words: `pass it on the left`, `on the right`, or back off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    Left,
    Right,
    /// No walk round the place passed; from the walker's feet a copy got
    /// past it after backing off `units` along its facing, then on the
    /// side `left` names (`None`: no side within [`GO_ROUND_BACK`]'s
    /// last distance; [`Walker::go_round`], since the forty-fifth round).
    Back {
        units: u16,
        left: Option<bool>,
    },
    /// No side and no back-off the walker's keys walk; from its feet the
    /// way out is a turn of `turn` degrees from the facing (left positive;
    /// [`GoRound::turn`], since the forty-seventh round).
    Out {
        turn: i16,
    },
    Neither,
}

/// Where a walker held at its feet gets past what holds it, from its own
/// collision test ([`Walker::go_round`]): back off `back` units along the
/// facing (0: from where it stands), then step to the side `left` names
/// (`None`: no side passed from any distance tried).
///
/// `turn` (degrees, left positive; since the forty-sixth round): with no
/// side and no straight step back at all, the turn from the facing after
/// which a straight walk gets out ([`GO_ROUND_OUT`]); 0 otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoRound {
    pub back: f64,
    pub left: Option<bool>,
    pub turn: f64,
    /// A step aside of this many units to the side `left` names into an
    /// open door's gap, then on through it (`play_door_gap_aside_v1`,
    /// [`Walker::gap_aside`]); 0 otherwise.
    pub aside: f64,
    /// With `aside`: the objective aid's way from the feet does not cross
    /// that gap (`play_door_gap_open_leaf_v1`, [`Walker::gap_aside`]): said
    /// as the gap's side and units and that the way does not go through.
    pub not_through: bool,
    /// An open gate's gap said as a bearing and the units to the point in
    /// front of its middle, then the turn through it
    /// (`play_door_gap_bearing_v1`), or a shut gate the person's
    /// activation opens (`play_door_shut_open_said_v1`); `None` otherwise
    /// ([`Walker::gap_aside`]).
    pub gate: Option<GateStep>,
}

/// What a held person is told at a gate ([`GoRound::gate`], since the
/// fifty-eighth round). Headings are degrees from +X toward +Y on the
/// ground, so the words can be said again from another facing
/// ([`GateStep::words`]).
///
/// An open gate's gap (`play_door_gap_bearing_v1`): turn from the facing
/// to `bearing`, walk `walk` units (on the ground, from the feet, along
/// that bearing; 0: the feet already stand in front of the gap), which
/// ends at a point in front of the gap's middle (on the person's side of
/// its line, square off the middle by the walker's radius and
/// [`GAP_FRONT`], within the gap's width less a radius), then turn to
/// `through` and walk straight through. The turns are said in eighths of a
/// full turn ([`gate_turn_class`]: `bear` 45 degrees, `turn` 90, `turn
/// sharp` 135, `turn back` 180), and the walk the walker's own keys check
/// is the said one: from the feet, the said turn, the said units, the
/// said second turn, then on through ([`Walker::gap_aside`]).
///
/// A shut gate (`open`, `play_door_shut_open_said_v1`): the person's
/// activation opens it; said as `press E to open it`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateStep {
    /// Units to back off with the back key first (0: none).
    pub back: f64,
    /// A first leg before the bearing's (since the fifty-eighth round):
    /// its heading and units ([`GAP_PRE_WALKS`]); `None`: none.
    pub pre: Option<(f64, f64)>,
    pub bearing: f64,
    pub walk: f64,
    pub through: f64,
    /// The heading toward the gap's middle (for the words when the way
    /// does not go through; its units are [`GoRound::aside`]).
    pub middle: f64,
    pub open: bool,
    /// The facing the step was found and checked from.
    pub from: f64,
    /// Turns said as a person keys them (`play_door_gap_keyed_v1`,
    /// [`keyed_turn_class`]: no `turn sharp`).
    pub keyed: bool,
    /// A shut gate ([`GateStep::open`], since the sixty-second round):
    /// when the activation ray from the eye as it looks now meets no part
    /// of the gate within the reach, the least turn (degrees, left
    /// positive) whose ray does at the same pitch ([`Walker::gate_aim`]);
    /// `None` when the ray meets it already, or no turn within
    /// [`GATE_AIM_MOST`] does.
    pub aim: Option<f64>,
}

/// The most degrees each side [`Walker::gate_aim`] turns the activation
/// ray to find a shut gate.
pub const GATE_AIM_MOST: i32 = 90;

/// The words of a shut gate's aim ([`GateStep::aim`]): `look a little
/// left to it first` (a turn up to 22.5 degrees), `look left to it first`.
pub fn gate_aim_words(turn: f64) -> String {
    let lr = if turn > 0.0 { "left" } else { "right" };
    if turn.abs() <= 22.5 {
        format!("look a little {lr} to it first")
    } else {
        format!("look {lr} to it first")
    }
}

/// Where a person keying a gate's words ends ([`Walker::gate_keyed`]):
/// whether it passes, whether the words lead through the gate (else only
/// to its gap), whether the keys crossed the gap's line between its ends,
/// came to the gap, fell; the feet at the end and in the gap's frame
/// (along its line from the middle, across it), and the units on the
/// ground each forward or back hold moved the feet.
#[derive(Debug, Clone, PartialEq)]
pub struct GateKeyed {
    pub pass: bool,
    pub through: bool,
    pub crossed: bool,
    /// The keys crossed before the hold `through the gate`.
    pub early: bool,
    pub reached: bool,
    pub fell: bool,
    pub end: [f64; 3],
    pub along: f64,
    pub across: f64,
    pub moved: Vec<f64>,
}

/// How far in front of an open gap's line (units on the ground, besides
/// the walker's radius) the point the person is sent to stands, the
/// least walk worth saying, and how far inside the gap's width (besides a
/// radius) that point must lie ([`GateStep`]; viewer policy since the
/// fifty-eighth round).
pub const GAP_FRONT: f64 = 40.0;
pub const GAP_FRONTS: [f64; 3] = [GAP_FRONT, 70.0, 20.0];
pub const GAP_WALK_LEAST: f64 = 20.0;
pub const GAP_INSIDE: f64 = 6.0;
/// The back-offs (units, the back key) tried before the bearing step when
/// none walks from the feet ([`Walker::gap_bearing`]).
pub const GAP_BACKS: [f64; 3] = [0.0, 30.0, 60.0];
/// The units of a first leg away from the gap's line tried when no step
/// walks from the feet or after a back-off ([`Walker::gap_bearing`]).
pub const GAP_PRE_WALKS: [f64; 3] = [80.0, 140.0, 200.0];
/// Degrees the facing may turn from the one a gate's step with a back-off
/// was found from for the step to be said again ([`GateStep::words`]).
pub const GO_ROUND_FACING_GATE: f64 = 45.0;

/// The words of a shut gate the person's activation opens
/// (`play_door_shut_open_said_v1`, [`GateStep::open`]).
pub const GATE_OPEN: &str = "press E to open it";
/// The lead of an open gate's bearing words (`play_door_gap_bearing_v1`).
pub const GATE_GAP: &str = "the gap: ";

/// A turn from a facing (degrees, left positive) said in eighths of a full
/// turn: 0, 45, 90, 135 each side, or 180 ([`GateStep`]).
pub fn gate_turn_class(rel: f64) -> f64 {
    let r = (rel + 180.0).rem_euclid(360.0) - 180.0;
    if r.abs() > 157.5 {
        180.0
    } else {
        (r / 45.0).round() * 45.0
    }
}

/// A turn from a facing (degrees, left positive) as `play_door_gap_keyed_v1`
/// says it: 0, 45 or 90 each side, or 180 (a person reads `turn sharp` as a
/// quarter turn, so a turn of three eighths is said as the nearer of a
/// quarter turn and a turn back).
pub fn keyed_turn_class(rel: f64) -> f64 {
    let r = (rel + 180.0).rem_euclid(360.0) - 180.0;
    match r.abs() {
        a if a <= 22.5 => 0.0,
        a if a <= 67.5 => 45.0 * r.signum(),
        a if a <= 135.0 => 90.0 * r.signum(),
        _ => 180.0,
    }
}

/// The words of a turn class ([`gate_turn_class`]): `straight on`, `bear
/// left`, `turn left`, `turn sharp left`, `turn back`.
pub fn gate_turn_words(class: f64) -> String {
    let lr = if class > 0.0 { "left" } else { "right" };
    match class.abs().round() as i64 {
        0 => "straight on".into(),
        45 => format!("bear {lr}"),
        90 => format!("turn {lr}"),
        135 => format!("turn sharp {lr}"),
        _ => "turn back".into(),
    }
}

impl GateStep {
    /// The words from the facing `heading` (degrees): `press E to open
    /// it`; `the gap: turn sharp right, walk 50 units, then turn left
    /// through the gate`; `the gap: walk 40 units ahead, then ...`; `the
    /// gap: turn left through the gate` (no walk); with `not_through`, the
    /// gap's units and side and that the way does not go through
    /// ([`GAP_NOT_THROUGH`]).
    pub fn words(&self, heading: f64, not_through: bool, middle_units: f64) -> String {
        if self.open {
            let open = match self.aim {
                Some(t) => format!("{GATE_OPEN} ({})", gate_aim_words(t)),
                None => GATE_OPEN.to_string(),
            };
            return if not_through {
                format!("{open}, {GAP_NOT_THROUGH}")
            } else {
                open
            };
        }
        let rel = |to: f64, from: f64| (to - from + 180.0).rem_euclid(360.0) - 180.0;
        if not_through {
            let m = rel(self.middle, heading);
            let side = match m.abs() {
                a if a <= 30.0 => "ahead",
                a if a <= 150.0 && m > 0.0 => "on the left",
                a if a <= 150.0 => "on the right",
                _ => "behind you",
            };
            return format!(
                "the gate's gap is {:.0} units {side}, {GAP_NOT_THROUGH}",
                middle_units
            );
        }
        // A back-off or a first leg said from another facing would lead
        // elsewhere: the gap's units and side alone.
        if (self.back > 0.0 || self.pre.is_some())
            && rel(heading, self.from).abs() > GO_ROUND_FACING_GATE
        {
            let m = rel(self.middle, heading);
            let side = match m.abs() {
                a if a <= 30.0 => "ahead",
                a if a <= 150.0 && m > 0.0 => "on the left",
                a if a <= 150.0 => "on the right",
                _ => "behind you",
            };
            return format!("the gate's gap is {middle_units:.0} units {side}");
        }
        let back = if self.back > 0.0 {
            format!("back off {:.0} units, ", self.back)
        } else {
            String::new()
        };
        let leg = |c: f64, units: f64| {
            if c == 0.0 {
                format!("walk {units:.0} units ahead")
            } else {
                format!("{}, walk {units:.0} units", gate_turn_words(c))
            }
        };
        let class = |r: f64| {
            if self.keyed {
                keyed_turn_class(r)
            } else {
                gate_turn_class(r)
            }
        };
        let mut h = heading;
        let mut parts = Vec::new();
        if let Some((ph, pw)) = self.pre {
            let c = class(rel(ph, h));
            parts.push(leg(c, pw));
            h += c;
        }
        if self.walk >= 1.0 {
            let c1 = class(rel(self.bearing, h));
            parts.push(leg(c1, self.walk));
            h += c1;
        }
        let c2 = class(rel(self.through, h));
        parts.push(if c2 == 0.0 && !parts.is_empty() {
            "on through the gate".to_string()
        } else {
            format!("{} through the gate", gate_turn_words(c2))
        });
        format!("{GATE_GAP}{back}{}", parts.join(", then "))
    }
}

/// How far to the side (units on the ground) a copy of the walker steps
/// from its feet before it walks on past what holds it
/// ([`Walker::go_round`]; a viewer's policy since the forty-fifth round),
/// how far on it walks, and from how far back along the facing it tries.
pub const GO_ROUND_ASIDE: [f64; 4] = [48.0, 96.0, 160.0, 240.0];
pub const GO_ROUND_ON: f64 = 160.0;
pub const GO_ROUND_BACK: [f64; 4] = [0.0, 64.0, 128.0, 192.0];
/// The turns from the facing (degrees, each to the left and to the right)
/// a walker with no side and no step back tries for a way out
/// ([`Walker::go_round`]; a viewer's policy since the forty-sixth round).
pub const GO_ROUND_OUT: [f64; 3] = [45.0, 90.0, 135.0];
/// How much of each leg of a way round the walker's own keys must walk
/// for it to be said ([`Walker::go_round_with`]; a viewer's policy since
/// the forty-seventh round), the farthest back-off swept with the back
/// key, the least back-off worth saying (units), and how far off the
/// facing (degrees) a hold's contact lies for the walker to be held from
/// behind.
pub const GO_ROUND_KEYS: f64 = 0.75;
/// How far ahead of the feet (units on the ground, the farthest first) a
/// request's way ahead may begin ([`Walker::ahead_point`]).
pub const AHEAD_STEPS: [f64; 2] = [256.0, 128.0];
pub const GO_ROUND_BACK_MOST: f64 = 200.0;
pub const GO_ROUND_BACK_LEAST: f64 = 60.0;
pub const GO_ROUND_BEHIND: f64 = 120.0;
/// How far below where they left the ground (units) the feet of a walk of
/// the keys may come down before it is a fall the walker cannot climb back
/// ([`Walker::keys_walk`]; a viewer's policy since the forty-eighth round:
/// the sloppy person from the fork backed off `back off 200 units` as the
/// back key's sweep said and fell over 400 units off the deck's approach,
/// the sweep having counted the fall as walked), and how many ticks a last
/// leg's feet in the air are let come down to tell.
pub const KEYS_FALL: f64 = 150.0;
pub const KEYS_FALL_SETTLE: usize = 240;

/// A walk of the forward key ([`Walker::keys_fall`]) walked a number of
/// ticks at a time ([`Walker::keys_fall_begin`], [`Walker::keys_fall_on`]).
#[derive(Debug, Clone)]
pub struct FallWalk {
    c: Character,
    from: [f64; 3],
    heading: f64,
    dir: [f64; 2],
    run: bool,
    units: f64,
    /// The walk's ticks, and those walked.
    ticks: usize,
    walked: usize,
    got: f64,
    /// Where the feet left the ground: what the walk had gained then and
    /// their height.
    aloft: Option<(f64, f64)>,
    /// The ticks of letting the feet come down, once the walk ended.
    settled: Option<usize>,
    answer: Option<bool>,
}

impl Room {
    /// The words a person is told for this room at a hold: `pass it on the
    /// left`, `pass it on the right`, `back off 60 units, then pass it on
    /// the left`, `back off 200 units`; `None` for [`Room::Neither`].
    pub fn words(&self) -> Option<String> {
        match *self {
            Room::Left => Some("pass it on the left".into()),
            Room::Right => Some("pass it on the right".into()),
            Room::Back { units, left } => {
                let g = GoRound {
                    back: f64::from(units),
                    left,
                    turn: 0.0,
                    aside: 0.0,
                    not_through: false,
                    gate: None,
                };
                Some(match left {
                    Some(_) if units == 0 => format!("pass it {}", g.words()),
                    Some(_) => g.words().replacen(", then on", ", then pass it on", 1),
                    None => g.words(),
                })
            }
            Room::Out { turn } => Some(
                GoRound {
                    back: 0.0,
                    left: None,
                    turn: f64::from(turn),
                    aside: 0.0,
                    not_through: false,
                    gate: None,
                }
                .words(),
            ),
            Room::Neither => None,
        }
    }
}

impl GoRound {
    /// The words a person is told: `on the left`, `on the right`, `back
    /// off 64 units, then on the left`, `back off 200 units` (the distance
    /// rounded to tens; the last tried rounded up when no side passed).
    pub fn words(&self) -> String {
        let side = |l: bool| if l { "on the left" } else { "on the right" };
        if let Some(g) = &self.gate {
            return g.words(g.from, self.not_through, self.aside);
        }
        if let (Some(l), true, true) = (self.left, self.aside > 0.0, self.not_through) {
            return format!(
                "the gate's gap is {:.0} units {}, {GAP_NOT_THROUGH}",
                self.aside,
                side(l)
            );
        }
        if let (Some(l), true) = (self.left, self.aside > 0.0) {
            return format!(
                "step {:.0} units aside {}, through the gate",
                self.aside,
                side(l)
            );
        }
        if self.left.is_none() && self.turn != 0.0 {
            let lr = if self.turn > 0.0 { "left" } else { "right" };
            return match self.turn.abs() {
                a if a <= 60.0 => format!("way out: bear {lr}"),
                a if a <= 110.0 => format!("way out: to the {lr}"),
                _ => format!("way out: sharp {lr}"),
            };
        }
        match self.left {
            Some(l) if self.back < 1.0 => side(l).to_string(),
            Some(l) => format!(
                "back off {:.0} units, then {}",
                (self.back / 10.0).round() * 10.0,
                side(l)
            ),
            // A step back said as it walked (since the forty-sixth round;
            // since the forty-seventh never rounded up).
            None => format!("back off {:.0} units", (self.back / 10.0).floor() * 10.0),
        }
    }
}

/// How near the line of an open gap (units on the ground, besides the
/// walker's radius) the feet stand, and the least facing across it
/// (degrees off square), for a hold there to be answered by the step to
/// the gap's middle; how near the middle the feet may already stand
/// ([`Walker::gap_aside`]; a viewer's policy since the fifty-fifth round).
pub const GAP_NEAR_LINE: f64 = 40.0;
pub const GAP_FACING: f64 = 60.0;
pub const GAP_MIDDLE_NEAR: f64 = 8.0;

/// Where the leg from `p` to `q` crosses the gap from `a` to `b` on the
/// ground: the gap's middle (at the leg's height there), or `None`.
pub fn gap_crossing(p: [f64; 3], q: [f64; 3], a: [f64; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let d = [q[0] - p[0], q[1] - p[1]];
    let e = [b[0] - a[0], b[1] - a[1]];
    let den = d[0] * e[1] - d[1] * e[0];
    if den.abs() < 1e-9 {
        return None;
    }
    let w = [a[0] - p[0], a[1] - p[1]];
    let t = (w[0] * e[1] - w[1] * e[0]) / den;
    let s = (w[0] * d[1] - w[1] * d[0]) / den;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&s) {
        return None;
    }
    let z = p[2] + (q[2] - p[2]) * t;
    Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, z])
}

/// Whether the objective aid's way `way` from `feet` (its rest:
/// [`crate::route::rest_from`]) crosses the line of an open gap between its
/// ends `a` and `b` ([`gap_crossing`]); true with no way (nothing to say
/// against the gate).
fn way_crosses(way: Option<&[[f64; 3]]>, feet: [f64; 3], a: [f64; 3], b: [f64; 3]) -> bool {
    let Some(w) = way else {
        return true;
    };
    let rest = crate::route::rest_from(w, feet);
    rest.is_empty()
        || rest
            .windows(2)
            .any(|l| gap_crossing(l[0], l[1], a, b).is_some())
}

/// The words of a way round an open gate's gap the objective aid's way does
/// not cross ([`GoRound::not_through`]); the line goes on with the way's
/// piece after `: ` ([`crate::words::blocked_with_way`]).
pub const GAP_NOT_THROUGH: &str = "but the way does not go through this gate";

/// The unit direction on the ground from `a` to `b`; `None` when they
/// stand together.
fn unit2(a: [f64; 3], b: [f64; 3]) -> Option<[f64; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    (l > 1e-9).then(|| [d[0] / l, d[1] / l])
}

/// The distance on the ground (x and y) from `p` to the box `b` (0 inside
/// it, over or under it).
fn box_ground_distance(b: ([f64; 3], [f64; 3]), p: [f64; 3]) -> f64 {
    let d = |i: usize| (b.0[i] - p[i]).max(p[i] - b.1[i]).max(0.0);
    d(0).hypot(d(1))
}

/// The ground distance between two points.
fn ground2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The angle (degrees, seen from the feet) between the shown way's next
/// turn and a newer answer's beyond which the newer one is a reversal
/// ([`Walker::keeps_leg`]).
pub const KEEP_LEG_TURN: f64 = 90.0;

/// The point `along` units on along the way `points` (on the ground) from
/// the way's point nearest `from`, at the way's end when it is shorter; its
/// height `from`'s (a walk round rejoins the way on the ground it walks).
pub fn point_along(points: &[[f64; 3]], from: [f64; 3], along: f64) -> [f64; 3] {
    if points.len() < 2 {
        return from;
    }
    let mut best = (f64::INFINITY, 0usize, 0.0f64);
    for (i, w) in points.windows(2).enumerate() {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        let u = if len2 > 1e-9 {
            (((from[0] - w[0][0]) * d[0] + (from[1] - w[0][1]) * d[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dist = (from[0] - w[0][0] - d[0] * u).hypot(from[1] - w[0][1] - d[1] * u);
        if dist < best.0 {
            best = (dist, i, u);
        }
    }
    let (_, mut i, u) = best;
    let seg = |k: usize| (points[k + 1][0] - points[k][0]).hypot(points[k + 1][1] - points[k][1]);
    let mut left = along + u * seg(i);
    while i + 1 < points.len() - 1 && left > seg(i) {
        left -= seg(i);
        i += 1;
    }
    let (a, b) = (points[i], points[i + 1]);
    let l = seg(i);
    let t = if l > 1e-9 { (left / l).min(1.0) } else { 1.0 };
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, from[2]]
}

/// How far to the side (units on the ground) a walk round a held place
/// steps before it walks on past it ([`Walker::room_beside`]; a viewer's
/// policy), and how far past it walks.
pub const ROOM_ASIDE: [f64; 5] = [48.0, 96.0, 160.0, 240.0, 320.0];
pub const ROOM_PAST: f64 = 160.0;
/// How far before a held place (units along the way's leg) the second walk
/// round it begins ([`Walker::room_plans_back`]; a viewer's policy since
/// the forty-fourth round): six of the walker's radii, where a person told
/// of a hold a few steps ahead steps aside.
pub const ROOM_BACK: f64 = 96.0;
/// How far off the leg's line (units on the ground) a walker steered past
/// a held place may slide and still pass it ([`Walker::room_by_slide`];
/// four radii, the check's own allowance before the thirty-eighth round),
/// and how far to one side it must stand where it passes for that side to
/// be said.
pub const ROOM_SLIDE: f64 = 64.0;
pub const ROOM_SLIDE_SIDE: f64 = 4.0;

/// A check of a way being walked ([`Walker::check_way_start`],
/// [`Walker::check_way_more`]): the walker's copy, the next corner, what
/// it found so far and whether it is done.
#[derive(Debug, Clone)]
pub struct WayWalk {
    c: Character,
    next: usize,
    /// The way's own first corner after the leg nearest the feet, when the
    /// next turn told of lies past it (corners folded into the turn).
    own: Option<usize>,
    /// The first leg (from the feet) not walked yet.
    first: bool,
    pub out: WayCheck,
    pub done: bool,
}

/// The unit horizontal direction from the walker toward a wall contact
/// whose normal (from the shape toward the walker) is `normal`: the
/// normal's horizontal part reversed; `None` when it has almost none (a
/// floor or ceiling).
pub fn toward_contact(normal: [f64; 3]) -> Option<[f64; 2]> {
    let h = normal[0].hypot(normal[1]);
    (h > 0.05).then(|| [-normal[0] / h, -normal[1] / h])
}

/// Whether a tick from `from` to `to` leaves the loaded land: `from`'s
/// grid square has loaded terrain and `to`'s has none
/// (`play_walk_held_at_land_edge_v1`).
pub fn off_land(land: &std::collections::BTreeSet<[i32; 2]>, from: [f64; 3], to: [f64; 3]) -> bool {
    let (a, b) = (crate::world::square(from), crate::world::square(to));
    a != b && land.contains(&a) && !land.contains(&b)
}

/// The hold after one tick ([`Held`]): `keys`, whether a direction key is
/// held; `blocked`, whether the tick was blocked; `feet`, where the tick
/// left the feet; `top`, the met primitive's top above the feet when
/// blocked. No key ends a hold; feet further than [`HELD_PROGRESS`] across
/// from its start end it (a blocked tick then starts another); otherwise a
/// hold goes on through ticks that are not blocked (a wedged walker's
/// step-up tries). `edge`: the tick was held at the land's edge.
/// `toward`: where the tick's wall contact lies ([`toward_contact`]).
#[allow(clippy::too_many_arguments)]
pub fn next_held(
    prev: Option<Held>,
    t: f64,
    keys: bool,
    blocked: bool,
    feet: [f64; 3],
    top: Option<f64>,
    edge: bool,
    toward: Option<[f64; 2]>,
) -> Option<Held> {
    if !keys {
        return None;
    }
    let across = |a: [f64; 3]| (a[0] - feet[0]).hypot(a[1] - feet[1]);
    match prev {
        Some(h) if across(h.at) <= HELD_PROGRESS => Some(Held {
            top: if blocked { top.or(h.top) } else { h.top },
            edge: if blocked { edge } else { h.edge },
            toward: if blocked {
                toward.or(h.toward)
            } else {
                h.toward
            },
            ..h
        }),
        _ => blocked.then_some(Held {
            since: t,
            at: feet,
            top,
            edge,
            toward,
            source: None,
        }),
    }
}

/// The walker sliding along what it meets over the presses of its keys
/// (`--play-held-cue`, a viewer aid; since the forty-sixth round): the
/// 44th B pressed the forward key three times for 0.7 s into a wall at a
/// slant and slid about 33 units along it; each press's hold ([`Held`])
/// ended as the feet slid [`HELD_PROGRESS`] across, so none lasted the
/// half second the held cue needs. A slide counts the seconds a
/// direction key was held on blocked ticks and the units gained along the
/// keys' direction on them, across presses (letting the keys go does not
/// end it), while the feet stay within [`SLIDE_REACH`] of where it began;
/// a tick that gains freely, or [`SLIDE_FORGET`] seconds without a blocked
/// tick, ends it. Once [`SLIDE_SECONDS`] were keyed with a gain of at most
/// [`SLIDE_GAIN`] of what the keys would walk, it is a hold
/// ([`Slide::slides`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slide {
    /// The second it began and the feet then.
    pub since: f64,
    pub at: [f64; 3],
    /// Seconds keyed on blocked ticks and units gained along the keys'
    /// direction on them.
    pub keyed: f64,
    pub gain: f64,
    /// The second of its last blocked tick.
    pub last: f64,
}

/// How far (units on the ground) the feet may slide from where a slide
/// began and it still count as one ([`Slide`]), how many seconds of keys
/// on blocked ticks make it a hold, the most it may gain (a fraction of
/// what the keys walk), and how long without a blocked tick it is kept.
pub const SLIDE_REACH: f64 = 64.0;
pub const SLIDE_SECONDS: f64 = 0.5;
pub const SLIDE_GAIN: f64 = 0.25;
pub const SLIDE_FORGET: f64 = 10.0;

impl Slide {
    /// Whether the slide is a hold: [`SLIDE_SECONDS`] keyed, at most
    /// [`SLIDE_GAIN`] of what the keys walk at `speed` gained.
    pub fn slides(&self, speed: f64) -> bool {
        self.keyed >= SLIDE_SECONDS && self.gain <= SLIDE_GAIN * speed * self.keyed
    }
}

/// The unit direction on the ground the held keys walk (forward, back
/// and the strafe keys with the heading); `None` with none held or when
/// they cancel.
pub fn key_direction(c: &crate::input::Controls) -> Option<[f64; 2]> {
    let i = c.walker();
    let (sin, cos) = i.heading.sin_cos();
    // Forward along the heading; right is the heading turned clockwise.
    let d = [
        i.forward * cos + i.right * sin,
        i.forward * sin - i.right * cos,
    ];
    let l = d[0].hypot(d[1]);
    (l > 1e-9).then(|| [d[0] / l, d[1] / l])
}

/// The slide after one tick of `dt` seconds ending at `t` ([`Slide`]):
/// `keys`, whether a direction key is held; `blocked`, whether the tick
/// was; the feet `before` and after it; `toward`, the keys' direction
/// ([`key_direction`]); `speed`, what the keys walk a second.
#[allow(clippy::too_many_arguments)]
pub fn next_slide(
    prev: Option<Slide>,
    t: f64,
    dt: f64,
    keys: bool,
    blocked: bool,
    before: [f64; 3],
    feet: [f64; 3],
    toward: Option<[f64; 2]>,
    speed: f64,
) -> Option<Slide> {
    let prev = prev.filter(|s| t - s.last <= SLIDE_FORGET);
    if !keys {
        return prev;
    }
    let gain = toward.map_or(0.0, |d| {
        (feet[0] - before[0]) * d[0] + (feet[1] - before[1]) * d[1]
    });
    if !blocked {
        // Walking freely ends it; a tick that barely moves keeps it.
        return if gain >= 0.5 * speed * dt { None } else { prev };
    }
    let across = |a: [f64; 3]| (a[0] - feet[0]).hypot(a[1] - feet[1]);
    Some(match prev {
        Some(s) if across(s.at) <= SLIDE_REACH => Slide {
            keyed: s.keyed + dt,
            gain: s.gain + gain.max(0.0),
            last: t,
            ..s
        },
        _ => Slide {
            since: t,
            at: before,
            keyed: dt,
            gain: gain.max(0.0),
            last: t,
        },
    })
}

/// A direction key held while the feet barely move, whatever the ticks
/// say (`--play-held-cue`, a viewer aid; since the forty-ninth round: the
/// 47th L held the forward key 3.1 s against a fence and moved under 3
/// units, its ticks stepping up and settling back, none blocked, so no
/// hold began and the line went on saying `next turn 942 units ahead`):
/// the second the keys went down (or the feet last left [`STALL_REACH`] of
/// where it began) and the feet then. Once [`STALL_SECONDS`] were keyed
/// within [`STALL_REACH`] it is a hold ([`Stall::stalls`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stall {
    pub since: f64,
    pub at: [f64; 3],
}

/// How long (seconds) a direction key held with the feet within
/// [`STALL_REACH`] (units on the ground) of where it began makes a hold
/// ([`Stall`]).
pub const STALL_SECONDS: f64 = 1.0;
pub const STALL_REACH: f64 = 30.0;

impl Stall {
    /// Whether the stall is a hold at second `t`.
    pub fn stalls(&self, t: f64) -> bool {
        t - self.since >= STALL_SECONDS - 1e-9
    }
}

/// The stall after one tick ending at `t` ([`Stall`]): `keys`, whether a
/// direction key is held; the feet `before` the tick and after it.
pub fn next_stall(
    prev: Option<Stall>,
    t: f64,
    dt: f64,
    keys: bool,
    before: [f64; 3],
    feet: [f64; 3],
) -> Option<Stall> {
    if !keys {
        return None;
    }
    let across = |a: [f64; 3]| (a[0] - feet[0]).hypot(a[1] - feet[1]);
    match prev {
        Some(s) if across(s.at) < STALL_REACH => Some(s),
        _ => Some(Stall {
            since: t - dt,
            at: before,
        }),
    }
}

/// How far the way's height may lie from the ground under it for that
/// ground to be read as narrow ([`Walker::narrows`]; a viewer's policy since
/// the forty-ninth round, 16 before: the way's corners on the creek's banks
/// lie some 30 units above the footbridge's planks between them, and the
/// 47th L's line never named the footbridge), and how high above the
/// ground a side is looked at again when nothing lies under the first look
/// (the ground there rises above it: a gully, no drop; the 47th L read
/// `narrow crossing 721 units ahead` for a gully on the slope 2,900 units
/// before the footbridge).
pub const NARROW_WAY_OFF: f64 = 48.0;
/// How far from a corner of the way (units) a drop beside it moves the
/// corner off it (`Walker::settle_way`, since the forty-ninth round).
pub const CORNER_DROP_CLEAR: f64 = 96.0;
pub const NARROW_RISE: f64 = 400.0;

/// How the walker looks for narrow ground along a way ([`Walker::narrows`];
/// a viewer's policy): every this many units along it, this far to either
/// side across it, from this high above the ground under the way (below a
/// rail, above a kerb), a side this far below the ground counting as a
/// drop, and a stretch at least this long.
pub const NARROW_STEP: f64 = 32.0;
pub const NARROW_SIDE: f64 = 128.0;
pub const NARROW_SIDE_FROM: f64 = 16.0;
pub const NARROW_DROP: f64 = 96.0;
pub const NARROW_MIN: f64 = 64.0;
/// How far before the feet's place along the way (units) narrow stretches
/// are still looked for ([`Walker::narrows_from`]), so that a stretch the
/// walker stands on keeps its entry.
pub const NARROW_BEHIND: f64 = 256.0;
/// The step (units) a narrow stretch's half width is measured in
/// ([`Walker::narrow_half_width`]).
pub const NARROW_WIDTH_STEP: f64 = 8.0;

/// Why the walker stopped when its commands' source closed.
pub const SOURCE_CLOSED: &str = "the commands' source closed";

/// One activation: (second, eye, direction, what the ray met: the
/// reference and the distance, or why nothing was activated).
pub type Activation = (f64, [f64; 3], [f64; 3], Result<(FormKey, f64), String>);

/// What the walker did, for the caller after the run.
#[derive(Debug, Clone, Default)]
pub struct Log {
    /// The start: the run's first point and the settled feet.
    pub start: Option<(Point, [f64; 3], u64)>,
    /// Ticks run (whole and cut).
    pub ticks: u64,
    /// Slices given to the run, and those with no point (standing).
    pub slices: u64,
    pub standing_slices: u64,
    /// Points given to the run.
    pub points: u64,
    /// The points, in order.
    pub track: Vec<Point>,
    /// Ticks the walker was blocked by a wall or climbed a step.
    pub blocked: u64,
    /// Ticks undone at the land's edge (`play_walk_held_at_land_edge_v1`).
    pub land_edge: u64,
    /// With the run's `--item-over-encumbered`: ticks the run had the
    /// player over-encumbered (walked at
    /// `fo4_vm::invstore::OVER_ENCUMBERED_SPEED`), ticks its state was
    /// open (walked as before), and ticks it was not over; `None` when the
    /// run never read the state.
    pub burden: Option<[u64; 3]>,
    /// `--play-build-ahead`: grid squares beyond the nearest edge asked
    /// ahead (independent of the thread's pace; the squares beyond the
    /// other near edge and the corner, asked with them, are not counted;
    /// how each crossing got its world is not kept here).
    pub ahead: u64,
    pub stepped: u64,
    /// Ticks the walker ended in the air.
    pub airborne: u64,
    /// Each activation: (second, eye, direction, what the ray met: the
    /// reference, the distance, or why nothing was activated).
    pub activations: Vec<Activation>,
    /// The controls after each command: (second, heading, pitch).
    pub looks: Vec<(f64, f64, f64)>,
    /// Each `toward` that arrived: (second, feet).
    pub arrivals: Vec<(f64, [f64; 3])>,
    /// Wall seconds spent in the walker's ticks.
    pub tick_seconds: f64,
    /// The live world's counts and costs, kept across load doors: (applies,
    /// references entered, left, moved, seconds, longest).
    pub live: Option<crate::live::Stats>,
    /// Each load door crossed: (second, door, the door it names, the
    /// space, the teleport position, the settled feet, wall seconds to
    /// build the new walking world, its report).
    pub doors: Vec<Crossed>,
    /// Each time the walking world was built again about the walker
    /// (`--play-follow-grid`): (second, cell, feet, wall seconds).
    pub grid: Vec<(f64, FormKey, [f64; 3], f64)>,
    /// Rules relied on.
    pub rules: std::collections::BTreeSet<&'static str>,
    /// The moving platforms (`--play-elevator`): their build report and
    /// what they did, (second, text).
    pub elevators: Vec<(f64, String)>,
    /// The run's `MoveTo` calls and sits of the player the walker did not
    /// follow (`--play-player-moveto`, `--play-player-sits`): (second, why).
    pub player_moves: Vec<(f64, String)>,
    /// The held doors' boxes (`--play-held-doors`): (second, door, whether
    /// its box entered the walking world or left it, and why).
    pub held_doors: Vec<(f64, FormKey, bool, HeldWhy)>,
    /// The static leaves (`--play-static-leaf-collision`): (second, leaf,
    /// whether its collision left the walking world or came back).
    pub leaves: Vec<(f64, FormKey, bool)>,
    /// With [`Options::report_walls`]: each stretch of blocked ticks
    /// against the same source, (first second, last second, ticks, what
    /// blocked: [`Live::describe_source`], the highest the shapes holding
    /// the walker reached above its feet in the stretch: [`held_top`]).
    pub walls: Vec<(f64, f64, u64, String, Option<f64>)>,
    /// With [`Options::report_platforms`]: each change of a named
    /// platform's state under the walker, (second, reference, what:
    /// [`platform_state`]).
    pub platforms: Vec<(f64, FormKey, String)>,
    /// The light movable statics the walking worlds built left out
    /// (`play_light_movable_static_passed_v1`), all builds together.
    pub light_passed: std::collections::BTreeSet<FormKey>,
}

/// Why a held door's box entered or left the walking world
/// ([`Log::held_doors`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldWhy {
    /// The run's scripts (or, for a box that left, anything but the
    /// person's activation under `--play-door-toggle`).
    Run,
    /// Closed at load: no script has set its open state
    /// (`--play-held-doors-at-load`).
    AtLoad,
    /// The person's activation closed or opened it (`--play-door-toggle`).
    Person,
}

/// One load door crossed, or one `MoveTo` of the player the walker
/// followed ([`Log::doors`]).
#[derive(Debug, Clone)]
pub struct Crossed {
    /// The rule that took the walker: [`crate::rules::LOAD_DOOR`] (`door`
    /// is the door activated), [`crate::rules::PLAYER_MOVETO`] (`door` is
    /// the `MoveTo`'s target) or [`crate::rules::PLAYER_SIT`] (`door` is the
    /// furniture).
    pub rule: &'static str,
    pub t: f64,
    pub door: FormKey,
    pub to: LoadDoor,
    pub cell: FormKey,
    pub feet: [f64; 3],
    pub seconds: f64,
    pub report: String,
}

/// How the walker crosses load doors (`--play-load-doors`,
/// `play_load_door_activation_v1`): the load doors of the walking world and
/// how to build the next one.
#[derive(Debug, Clone, Default)]
pub struct Doors {
    pub doors: BTreeMap<FormKey, LoadDoor>,
    /// Cells about the destination's cell (grid steps).
    pub around: u32,
}

/// The walking world follows the walker over a worldspace's grid
/// (`--play-follow-grid`): the cells `around` the walker's square, built
/// again when it stands in another square.
#[derive(Debug, Clone, Default)]
pub struct Grid {
    pub around: u32,
    centre: Option<(FormKey, [i32; 2])>,
}
impl Grid {
    pub fn new(around: u32) -> Grid {
        Grid {
            around,
            centre: None,
        }
    }
}

/// The moving platforms the caller names (`--play-elevator`,
/// [`crate::elevator`]).
#[derive(Debug, Clone, Default)]
pub struct Elevators {
    /// The references whose collision moves.
    pub references: Vec<FormKey>,
    /// Other references whose collision is placed as stored, still.
    pub also: Vec<FormKey>,
    /// Still references the caller gives to a named reference (the
    /// reference, the named one): they go into that one's walking worlds
    /// whatever their own space (`--play-elevator-also-with REF OWNER`).
    pub also_with: Vec<(FormKey, FormKey)>,
    /// A ride that carried the walker ends at the nearest load door within
    /// the reach (`--play-elevator-door`).
    pub door: bool,
    /// A node a sequence controls without translation keys moves to the
    /// translation the sequence holds it at (`--play-elevator-held-pose`,
    /// `play_elevator_held_pose_v1`).
    pub held_pose: bool,
    /// The end door leaves out the load doors that lead into the space the
    /// walker left by its last change of space (`--play-elevator-door-onward`,
    /// `play_elevator_end_door_onward_v1`).
    pub door_onward: bool,
    /// A ride that ended with the walker in the air ends for the walker
    /// when it next stands on the ride's piece (`--play-elevator-door-landing`,
    /// `play_elevator_end_landing_v1`).
    pub door_landing: bool,
    /// A load door that puts the walker where a moving part of a named
    /// reference of the new space is still on its way to puts it on that
    /// part where the part stands now (`--play-elevator-door-arrival`,
    /// `play_elevator_door_arrival_on_ride_v1`).
    pub door_arrival: bool,
    /// The parts move by the rigid motion their chain makes under each
    /// sequence, in place of the translations (`--play-elevator-rigid`,
    /// `play_elevator_rigid_v1`).
    pub rigid: bool,
    /// While the walker stands on a moving part, the walking world's
    /// terrain does not touch it (`--play-elevator-through-terrain`,
    /// `walk_ride_rider_passes_terrain_v1`): a deck whose shaft goes below
    /// the terrain carries its rider through it.
    pub through_terrain: bool,
}

/// The longest standing slice while moving platforms are named (seconds):
/// the run's graphs may start a sequence in it, which the platforms read
/// between slices (a setting of the play mode).
pub const ELEVATOR_STAND: f64 = 0.1;

/// Of the held doors closed at load, those the person opens
/// (`--play-activate-opens`; `play_door_closed_at_load_v1`): the reading
/// applies to them only. The run's scripts open other doors by natives the
/// held doors' reading does not read (a pod's door by its animation), so a
/// door closed at load that the person does not open keeps no state until
/// a script sets one.
pub fn persons_doors(
    closed: std::collections::BTreeSet<FormKey>,
    opens: &[FormKey],
) -> std::collections::BTreeSet<FormKey> {
    closed
        .into_iter()
        .filter(|k| opens.iter().any(|o| norm(o) == norm(k)))
        .collect()
}

/// What the person's activation of door `k` does under
/// `play_door_activation_toggles_v1` (`--play-door-toggle`): `Some(false)`
/// closes it, a door the held doors' reading shows open (`states`, as
/// [`Walker::held_door_states`] gives them: `false`, no box: a door
/// standing in its open pose, or a held door whose box left, the house's
/// front door among them); `Some(true)` opens it again, a door whose box
/// stands because the person closed it (`state`); `None` for anything else
/// (the activation as before). With `blocked_unchanged`
/// (`play_door_toggle_blocked_unchanged_v1`), `None` for a door whose
/// activation the run's scripts last blocked ([`door_blocked`]).
pub fn door_toggle(
    states: &std::collections::BTreeMap<FormKey, bool>,
    state: Option<&crate::live::DoorState>,
    k: &FormKey,
    blocked_unchanged: bool,
) -> Option<bool> {
    if blocked_unchanged && door_blocked(state) {
        return None;
    }
    match states.get(k) {
        Some(false) => Some(false),
        Some(true) if state.is_some_and(|d| d.person_closed) => Some(true),
        _ => None,
    }
}

/// Whether the run's scripts last blocked the door's activation
/// (`BlockActivation(true)`, [`crate::live::DoorState::blocked`]).
pub fn door_blocked(state: Option<&crate::live::DoorState>) -> bool {
    state.is_some_and(|d| d.blocked == Some(true))
}

/// The drawing side's rules the collision switches rely on.
fn collision_rules(o: &Options) -> std::collections::BTreeSet<&'static str> {
    let c = o.collision;
    let mut out = std::collections::BTreeSet::new();
    if o.child_flag_agrees {
        out.insert(fo4_scene::hypotheses::ENABLE_CHILD_FLAG_AGREES);
    }
    if o.marker_boxes {
        out.insert(crate::rules::MARKER_BOXES);
        out.insert(fo4_walk::platform::rules::COLLISION_MARKER_BOX);
    }
    if o.marker_boxes && o.marker_box_layers {
        out.insert(crate::rules::MARKER_BOX_LAYER_PASSED);
    }
    if o.marker_boxes && o.marker_box_layers && o.marker_box_layer_records {
        out.insert(crate::rules::MARKER_BOX_LAYER_RECORDS);
    }
    if o.held_doors {
        out.insert(crate::rules::HELD_DOORS);
    }
    if o.held_doors && o.held_at_load {
        out.insert(crate::rules::HELD_DOORS_AT_LOAD);
    }
    if o.held_doors && o.door_open && o.door_toggle {
        out.insert(crate::rules::DOOR_TOGGLE);
        if o.door_stored_open {
            out.insert(crate::rules::DOOR_STORED_OPEN);
        }
    }
    if o.door_open {
        out.insert(crate::rules::DOOR_OPEN_COLLISION);
        out.insert(fo4_scene::hypotheses::ANIMATED_COLLISION_AS_STORED);
        out.insert(crate::rules::ELEVATOR_RIGID);
    }
    if c.off_chain {
        out.insert(fo4_scene::hypotheses::COLLISION_OFF_CHAIN);
    }
    if c.reference_alpha {
        out.insert(fo4_scene::hypotheses::REFERENCE_ALPHA_COLLISION);
    }
    if c.static_fields {
        out.insert(fo4_scene::hypotheses::STATIC_REFERENCE_FIELDS_COLLISION);
    }
    if c.activator_fields {
        out.insert(fo4_scene::hypotheses::ACTIVATOR_FIELDS_COLLISION);
    }
    if c.furniture_fields {
        out.insert(fo4_scene::hypotheses::FURNITURE_FIELDS_COLLISION);
    }
    if c.furniture_at_rest {
        out.insert(fo4_scene::hypotheses::FURNITURE_COLLISION_AT_REST);
    }
    if o.persistent {
        out.insert(crate::rules::WORLD_PERSISTENT_COLLISION);
    }
    if o.light_movables {
        out.insert(crate::rules::LIGHT_MOVABLE_PASSED);
    }
    if o.settings.step_lookahead_unless_climbed {
        out.insert(fo4_walk::rules::STEP_LOOKAHEAD);
    }
    out
}

/// Where the run puts the player, for the walker to go to: (target,
/// place, rule).
pub type Place = (FormKey, LoadDoor, &'static str);

/// The place a `MoveTo` of the player gives (`play_player_moveto_v1`): its
/// target's settled spot when its offsets are zero; else why not.
pub fn move_place(m: &fo4_vm::track::PlayerMove) -> Result<Place, String> {
    match (&m.target, m.zero_offsets) {
        (
            fo4_vm::track::Spot::At {
                space, pos, record, ..
            },
            true,
        ) => {
            let to = LoadDoor {
                to: record.clone().unwrap_or_else(|| space.clone()),
                space: norm(space),
                pos: *pos,
                rot: [0.0; 3],
            };
            Ok((to.to.clone(), to, crate::rules::PLAYER_MOVETO))
        }
        (fo4_vm::track::Spot::At { .. }, false) => {
            Err("a MoveTo of the player not followed: offsets that are not zero".into())
        }
        (fo4_vm::track::Spot::Open(why), _) => Err(format!(
            "a MoveTo of the player not followed: target open: {why}"
        )),
    }
}

/// The place a sit of the player in the furniture reference `k` gives
/// (`play_player_sit_furniture_v1`): the furniture's stored place `at`
/// when it stands in another space than the walker's (`here`); in the
/// walker's own space the walk itself stands for the way to it, and the
/// sit is not followed.
pub fn sit_place(
    k: FormKey,
    at: Result<(FormKey, [f64; 3]), String>,
    here: Option<&FormKey>,
) -> Result<Place, String> {
    let (space, pos) =
        at.map_err(|e| format!("a sit of the player not followed: the furniture's place: {e}"))?;
    let space = norm(&space);
    if here.map(norm).as_ref() == Some(&space) {
        return Err(format!(
            "a sit of the player not followed: {} stands in the walker's space",
            fo4_vm::bind::record_key(&k)
        ));
    }
    Ok((
        k.clone(),
        LoadDoor {
            to: k,
            space,
            pos,
            rot: [0.0; 3],
        },
        crate::rules::PLAYER_SIT,
    ))
}

/// The furniture a followed sit put the walker in, under
/// `play_sit_furniture_passable_until_left_v1`: its key and its placed
/// object bounds.
#[derive(Debug, Clone)]
struct SatIn {
    furniture: FormKey,
    frame: crate::world::BoundsBox,
}

/// `play_player_sit_marker_v1`: moves `pos` (the furniture's stored
/// position) to the furniture's marker nearest it
/// (`fo4_scene::furniture::seat_near`, the markers read under
/// `furniture_marker_snam_v1`); a note for the log, saying where or why
/// `pos` is left as it is.
pub fn sit_marker(store: &fo4_plugin::typed::Store, k: &FormKey, pos: &mut [f64; 3]) -> String {
    let b = Budget::new(store.limits.max_memory);
    let what = match fo4_scene::furniture::seat_near(store, k, *pos, &b) {
        Ok(Ok(seat)) => {
            let from = *pos;
            *pos = seat.pos;
            format!(
                "at its marker {} of {}, {:?} (stored position {:?})",
                seat.index, seat.of, seat.pos, from
            )
        }
        Ok(Err(why)) => format!("at its stored position: {why}"),
        Err(e) => format!("at its stored position: {e}"),
    };
    format!(
        "a sit of the player in {}: the walker goes {what} ({})",
        fo4_vm::bind::record_key(k),
        crate::rules::PLAYER_SIT_MARKER
    )
}

/// Notes for the log: (second, text).
pub type Notes = Vec<(f64, String)>;

/// Of the places the run gave the player since the last look, (second,
/// place or why not), the last in the run's order (a stable sort by
/// second keeps the order of equal seconds), and the notes to log: the
/// places not followed, and those a later one replaces.
pub fn latest_place(mut found: Vec<(f64, Result<Place, String>)>) -> (Option<(f64, Place)>, Notes) {
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut last: Option<(f64, Place)> = None;
    let mut notes = Vec::new();
    for (t, r) in found {
        match r {
            Ok(x) => {
                if let Some((t0, (k, _, rule))) = &last {
                    notes.push((
                        *t0,
                        format!(
                            "replaced by a later place at {t} s ({}, {rule})",
                            fo4_vm::bind::record_key(k)
                        ),
                    ));
                }
                last = Some((t, x));
            }
            Err(why) => notes.push((t, why)),
        }
    }
    (last, notes)
}

/// The walker driven by a scripted input.
/// How long after a load door (run seconds) the walker looks for a named
/// platform's part set on its way to the door's place
/// (`play_elevator_door_arrival_on_ride_v1`). Viewer policy of the play
/// mode: the run starts such a sequence in the slices right after the
/// crossing.
pub const ARRIVAL_WAIT: f64 = 1.0;

pub struct Walker {
    elevator_options: Option<Elevators>,
    elevators: Vec<crate::elevator::Elevator>,
    grid: Option<Grid>,
    live: Live,
    /// The run's state as the live world reads it (`--play-live-world`).
    state: RunState,
    /// The held doors whose boxes the log last gave as standing.
    held_logged: std::collections::BTreeSet<FormKey>,
    /// The static leaves whose collision the walker last logged as out.
    leaves_logged: std::collections::BTreeSet<FormKey>,
    /// `--play-report-platforms`: each named platform's state the log last
    /// gave ([`platform_state`]).
    platforms_logged: Vec<String>,
    /// `--play-held-cue`: the walker's hold now ([`Held`]), and its slide
    /// along what it meets over the presses of its keys ([`Slide`]).
    held: Option<Held>,
    slide: Option<Slide>,
    stall: Option<Stall>,
    /// The grid squares of the walking world whose terrain is loaded
    /// (`crate::world::Built::land`), for `--play-land-edge`.
    land: Option<std::collections::BTreeSet<[i32; 2]>>,
    /// The doors the person's activation opened since the log last read
    /// the boxes (`--play-door-toggle`).
    toggled_open: std::collections::BTreeSet<FormKey>,
    nowait: bool,
    doors: Option<Doors>,
    door: Option<(FormKey, LoadDoor)>,
    /// Follow the run's `MoveTo` calls on the player
    /// (`play_player_moveto_v1`): the calls read so far and the one to
    /// follow.
    player_moves: Option<usize>,
    /// Follow the run's sits of the player (`play_player_sit_furniture_v1`):
    /// the sits and get-ups read so far.
    player_sits: Option<usize>,
    /// Where the run last put the player, to go to: (target, place, rule).
    moved: Option<Place>,
    /// `--play-sit-passable` (`play_sit_furniture_passable_until_left_v1`):
    /// on, and the furniture a followed sit put the walker in whose
    /// collision stands hidden until the walker's feet leave its box.
    sit_passable: bool,
    sat_in: Option<SatIn>,
    /// `play_elevator_door_arrival_on_ride_v1`: the last load door's place
    /// and second, while a named platform's part may still be set on its
    /// way there by the run's graph (the run starts the part's sequence
    /// once the walker has crossed).
    arrival: Option<([f64; 3], f64)>,
    /// `--play-player-sit-marker` (`play_player_sit_marker_v1`): a followed
    /// sit puts the walker at the furniture's marker.
    sit_marker: bool,
    boxes: Option<pick::Boxes>,
    /// `--play-pick-actors`: what the actors' boxes were last built from
    /// and the boxes the ray meets with them ([`Walker::boxes`] and the
    /// actors' boxes), built again when any of it changes.
    actor_pick: Option<(ActorPick, pick::Boxes)>,
    /// Counts each change of [`Walker::boxes`].
    boxes_changed: u64,
    /// Boxes of statics left out (`play_activate_bounds_not_static_v1`),
    /// also in the walking worlds built later.
    statics_out: bool,
    script: Script,
    /// Commands arriving while the walker runs (`None`: the script holds
    /// every command) and the second up to which they are known (infinite
    /// with a script).
    arrivals: Option<Box<dyn Arrivals>>,
    known: f64,
    opts: Options,
    next_event: usize,
    controls: Controls,
    character: Option<Character>,
    space: Option<FormKey>,
    /// The space the walker left by its last change of space (a load
    /// door, a `MoveTo`, a sit), for `play_elevator_end_door_onward_v1`.
    left: Option<FormKey>,
    /// The second of the walker's first activation that met a reference
    /// since its last change of space ([`Walker::platforms`]).
    activated: Option<f64>,
    t: f64,
    last: Option<Point>,
    still: bool,
    /// The run's over-encumbered state at the last slice
    /// (`fo4_vm::invstore::Inventories::burden`).
    burden: Option<Result<bool, &'static str>>,
    visibility: crate::state::Visibility,
    end: f64,
    pub log: Rc<RefCell<Log>>,
    /// The walking worlds last built, as built (before the live world
    /// and the platforms take them), by cell and build options: the
    /// present one and the one before it. A world built again about a cell
    /// the walker just left is the kept one ([`Walker::load_with`]): the same
    /// build of the same records, so the same world.
    kept: [Option<(FormKey, crate::world::Options, crate::world::Built)>; 2],
    /// Wall seconds spent waiting for arriving commands (measurement only:
    /// a slow slice's own work is its wall time less this).
    waited: f64,
    /// `--play-build-ahead`: the thread building the square the walker
    /// nears, started at the first need.
    ahead: Option<crate::ahead::Ahead<AheadKey, crate::world::Built>>,
    /// The squares beyond the nearest edge asked since the last crossing,
    /// for play.txt's count ([`Log::ahead`]).
    ahead_counted: Vec<AheadKey>,
    /// The platforms ([`Walker::elevators`], by index) whose ride carried
    /// the walker since the last slice looked (`--play-build-ahead`: the
    /// walking world beyond the doors the ride's end can take it through is
    /// asked of the thread meanwhile, [`Walker::ask_ride_doors_ahead`]).
    riding: Vec<usize>,
    /// Told when a walking world is about to be built about a cell
    /// (`Some`) and when it is built (`None`): a window that draws what the
    /// walker walks in can start loading that cell at once.
    on_load: Option<OnLoad>,
    /// Told when the world beyond a ride's load door is first asked of
    /// the build-ahead thread (since W2d): a window can start drawing it.
    on_ahead: Option<OnAhead>,
    /// References whose activation also opens them
    /// (`play_activate_opens_v1`, `--play-activate-opens`).
    opens: Vec<FormKey>,
    /// References whose caller's timed activation the walker's activation
    /// stands for (`play_activate_person_v1`, `--play-activate-person`).
    persons: Vec<FormKey>,
    /// Whether those activations and opens stand for the caller's actions
    /// as written (`play_activate_written_second_v1`,
    /// `--play-action-after-offset`): only the rule is noted here, the run
    /// reads the seconds from its switches.
    written: bool,
}

/// What a world built ahead is asked by: the worldspace, the grid square
/// and the options of the build.
pub type AheadKey = (FormKey, [i32; 2], crate::world::Options);

/// How near (units) the feet come to a grid square's edge before the
/// square beyond it is built ahead (`--play-build-ahead`): about 4.4 s of
/// running at 350 units a second, more than the 3.5 s a warm build took at
/// the first bridge. A play-mode policy, nothing about the game.
pub const AHEAD_LEAD: f64 = 1536.0;

/// How near (units on the ground, to its box as stored) the feet come to a
/// named platform in an interior before the world beyond the load doors
/// its end can take the walker through is asked of the build-ahead thread,
/// when the thread has nothing else asked (`--play-build-ahead` with
/// `--play-elevator-door`; W2c: the ride up from the vault took 9.7 s and
/// the surface's build 25 s on the two-core machine, so it was asked at
/// the ride's start and waited for 15.7 s at its end). Only in an interior:
/// there no grid square waits behind it. A play-mode policy, nothing about
/// the game: the world is the one a build at the crossing gives.
pub const RIDE_AHEAD_NEAR: f64 = 2048.0;

/// The grid square beyond the edge of `sq` nearest the feet, when the feet
/// stand within [`AHEAD_LEAD`] of it (`--play-build-ahead`); `None` in the
/// square's middle.
pub fn ahead_square(feet: [f64; 3], sq: [i32; 2]) -> Option<[i32; 2]> {
    ahead_squares(feet, sq).first().copied()
}

/// The grid squares the feet near (`--play-build-ahead`): beyond each edge
/// of `sq` within [`AHEAD_LEAD`] of the feet, the nearest edge first, then
/// the square beyond the corner when two edges are that near (a walker
/// turning along the nearer edge crosses the other one).
pub fn ahead_squares(feet: [f64; 3], sq: [i32; 2]) -> Vec<[i32; 2]> {
    let side = crate::world::CELL_SIZE;
    let local = [
        feet[0] - f64::from(sq[0]) * side,
        feet[1] - f64::from(sq[1]) * side,
    ];
    let near = |v: f64| -> (f64, i32) {
        if v < side - v {
            (v, -1)
        } else {
            (side - v, 1)
        }
    };
    let (dx, sx) = near(local[0]);
    let (dy, sy) = near(local[1]);
    let mut edges = [(dx, [sq[0] + sx, sq[1]]), (dy, [sq[0], sq[1] + sy])];
    // Ties go to the x edge, as the single square ahead always did.
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<[i32; 2]> = edges
        .iter()
        .filter(|(d, _)| *d < AHEAD_LEAD)
        .map(|(_, q)| *q)
        .collect();
    if out.len() == 2 {
        out.push([sq[0] + sx, sq[1] + sy]);
    }
    out
}

/// What [`Walker::with_on_load`] calls: the cell a walking world is about
/// to be built about, then `None` when it is built.
pub type OnLoad = Box<dyn FnMut(Option<&FormKey>) + Send>;

/// What [`Walker::with_on_ahead`] calls: the space beyond a ride's load
/// door (an interior cell, or a worldspace) and the grid square of the
/// door's place in it, and the run's second it was asked at.
pub type OnAhead = Box<dyn FnMut(&FormKey, [i32; 2], f64) + Send>;

impl Walker {
    /// `refs`: the placed reference of each source of `world`
    /// ([`pick::references`]). The input is over at its `end`, else at its
    /// last command.
    pub fn new(
        world: World,
        refs: Vec<Option<FormKey>>,
        script: Script,
        opts: Options,
    ) -> Result<Walker, String> {
        opts.params.validate().map_err(|e| e.to_string())?;
        opts.settings.validate().map_err(|e| e.to_string())?;
        if opts.stand.is_some_and(|s| !(s.is_finite() && s > 0.0)) {
            return Err(
                "PlayStand: the longest standing slice is a positive number of seconds".into(),
            );
        }
        let activates = script.events.iter().any(|e| e.command == Command::Activate);
        if activates && !opts.reach.is_some_and(|r| r.is_finite() && r > 0.0) {
            return Err("PlayReach: the input activates; give the reach (--play-reach UNITS, the caller's assumption)".into());
        }
        // A script `closed` at a second without an `end` is not over: the
        // walker knows no command after that second and stops when it next
        // needs one, as a window's source that closed there.
        let end = match (script.end(), script.closed) {
            (Some(e), _) => e,
            (None, Some(_)) => f64::INFINITY,
            (None, None) => script.events.last().map_or(0.0, |e| e.t),
        };
        let known = script.closed.unwrap_or(f64::INFINITY);
        let live = Live::fixed(world, refs).map_err(|e| e.to_string())?;
        Ok(Walker {
            elevator_options: None,
            elevators: Vec::new(),
            grid: None,
            live,
            state: RunState::reading_doors(opts.held_doors),
            held_logged: Default::default(),
            leaves_logged: Default::default(),
            platforms_logged: Vec::new(),
            held: None,
            slide: None,
            stall: None,
            land: None,
            toggled_open: Default::default(),
            nowait: false,
            doors: None,
            door: None,
            player_moves: None,
            player_sits: None,
            sit_passable: false,
            sat_in: None,
            arrival: None,
            sit_marker: false,
            moved: None,
            boxes: None,
            actor_pick: None,
            boxes_changed: 0,
            statics_out: false,
            script,
            arrivals: None,
            known,
            opts,
            next_event: 0,
            controls: Controls::default(),
            character: None,
            space: None,
            left: None,
            activated: None,
            t: 0.0,
            last: None,
            still: true,
            burden: None,
            visibility: Default::default(),
            end,
            log: Rc::new(RefCell::new(Log {
                rules: collision_rules(&opts),
                ..Log::default()
            })),
            kept: [None, None],
            waited: 0.0,
            ahead: None,
            ahead_counted: Vec::new(),
            riding: Vec::new(),
            on_load: None,
            on_ahead: None,
            opens: Vec::new(),
            persons: Vec::new(),
            written: false,
        })
    }

    /// The walker's activation of one of `opens` gives the run the open
    /// too, at the same second, after the activation
    /// (`play_activate_opens_v1`: the caller's timed open of it left out
    /// of the run's switches, `crate::options::Play::run_args`).
    pub fn with_opens(mut self, opens: Vec<FormKey>) -> Walker {
        self.opens = opens;
        self
    }

    /// Tells `f` when a walking world is about to be built again about a
    /// cell and when it is built (a grid square left, a load door, a
    /// `MoveTo`, a sit): what a window uses to load the cell's drawing
    /// while the walker builds. Changes nothing the walker does.
    pub fn with_on_load(mut self, f: OnLoad) -> Walker {
        self.on_load = Some(f);
        self
    }

    /// Tells `f` when the walking world beyond a ride's load door is first
    /// asked of the build-ahead thread ([`Walker::ask_ride_doors_ahead`]):
    /// the space and grid square asked, and the second. What a window uses
    /// to draw that cell ahead of the crossing (since W2d). Changes nothing
    /// the walker does.
    pub fn with_on_ahead(mut self, f: OnAhead) -> Walker {
        self.on_ahead = Some(f);
        self
    }

    /// Lets the activation meet the object bounds of references with no
    /// collision (`play_activate_object_bounds_v1`, `--play-pick-bounds`).
    pub fn with_boxes(mut self, boxes: pick::Boxes) -> Walker {
        self.boxes = Some(self.platform_boxes_out(boxes));
        self.boxes_changed += 1;
        self
    }

    /// The walker's activation of one of `persons` is the run's activation
    /// of it in place of the caller's timed one, left out of the run's
    /// switches (`play_activate_person_v1`: `crate::options::Play::run_args`).
    pub fn with_persons(mut self, persons: Vec<FormKey>) -> Walker {
        self.persons = persons.iter().map(norm).collect();
        self
    }

    /// The activations and opens of `persons` and `opens` stand for the
    /// caller's actions they replace as written
    /// (`play_activate_written_second_v1`: the run's `--input-action-at`,
    /// `crate::options::Play::run_args`).
    pub fn with_written_seconds(mut self) -> Walker {
        self.written = true;
        self
    }

    /// With `first_met`, the object bounds of the named platforms (moving
    /// and still) left out: the walking world holds their collision
    /// (`play_activate_ray_first_met_v1`).
    fn platform_boxes_out(&self, boxes: pick::Boxes) -> pick::Boxes {
        match (&self.elevator_options, self.opts.first_met) {
            (Some(e), true) => {
                let mut keys: Vec<FormKey> = e.references.clone();
                keys.extend(e.also.iter().cloned());
                keys.extend(e.also_with.iter().map(|(k, _)| k.clone()));
                let keys: Vec<FormKey> = keys.iter().map(norm).collect();
                let kept = boxes.without_references(&keys);
                if kept.items.len() < boxes.items.len() {
                    self.log
                        .borrow_mut()
                        .rules
                        .insert(crate::rules::ACTIVATE_FIRST_MET);
                }
                kept
            }
            _ => boxes,
        }
    }

    /// Leaves out the object bounds of statics in the walking worlds built
    /// later too (`play_activate_bounds_not_static_v1`); the caller filters
    /// the boxes it gives [`Walker::with_boxes`].
    pub fn with_static_boxes_left_out(mut self) -> Walker {
        self.statics_out = true;
        self
    }

    /// Walks a live world instead (`--play-live-world`,
    /// `play_live_collision_follows_run_v1`): the run's state at each slice
    /// changes what the walker collides with and what the activation meets;
    /// `nowait` reads the NoWait forms as the plain natives.
    pub fn with_live(mut self, live: Live, nowait: bool) -> Walker {
        self.live = live;
        self.nowait = nowait;
        self
    }

    /// Crosses the load doors the activation meets
    /// (`play_load_door_activation_v1`).
    pub fn with_doors(mut self, doors: Doors) -> Walker {
        self.doors = Some(doors);
        self
    }

    /// The grid squares of the first walking world whose terrain is loaded
    /// (`crate::world::Built::land`; read under `--play-land-edge`).
    pub fn with_land(mut self, land: Option<std::collections::BTreeSet<[i32; 2]>>) -> Walker {
        self.land = land;
        self
    }

    /// Builds the walking world again about the walker's grid square when
    /// it leaves it (`--play-follow-grid`).
    pub fn with_grid(mut self, grid: Grid) -> Walker {
        self.grid = Some(grid);
        self
    }

    /// Moving platforms (`--play-elevator`, `play_elevator_run_sequence_v1`):
    /// built at the first slice beside the walking world.
    pub fn with_elevators(mut self, e: Elevators) -> Walker {
        self.elevator_options = Some(e);
        self
    }

    /// Follows the run's `MoveTo` calls on the player
    /// (`--play-player-moveto`, `play_player_moveto_v1`).
    pub fn with_player_moves(mut self) -> Walker {
        self.player_moves = Some(0);
        self
    }

    /// Follows the run's sits of the player (`--play-player-sits`,
    /// `play_player_sit_furniture_v1`).
    pub fn with_player_sits(mut self) -> Walker {
        self.player_sits = Some(0);
        self
    }

    /// Leaves the furniture a followed sit puts the walker in without
    /// collision until the walker's feet leave its object bounds
    /// (`--play-sit-passable`, `play_sit_furniture_passable_until_left_v1`).
    pub fn with_sit_passable(mut self) -> Walker {
        self.sit_passable = true;
        self
    }

    /// Puts the walker a followed sit takes to another space at the
    /// furniture's marker (`--play-player-sit-marker`,
    /// `play_player_sit_marker_v1`) instead of its stored position.
    pub fn with_sit_marker(mut self) -> Walker {
        self.sit_marker = true;
        self
    }

    /// Takes its commands from a source as they arrive (a person at a
    /// window) instead of the script, which must hold none. Needs the
    /// longest standing slice ([`Options::stand`]); the input is over at
    /// the first `end` that arrives.
    pub fn with_arrivals(mut self, source: Box<dyn Arrivals>) -> Result<Walker, String> {
        if self.opts.stand.is_none() {
            return Err("PlayStand: commands that arrive while the walker runs need the longest standing slice (--play-stand SECONDS)".into());
        }
        if !self.script.events.is_empty() {
            return Err("PlayInput: a scripted input and arriving commands together".into());
        }
        self.arrivals = Some(source);
        self.known = f64::NEG_INFINITY;
        self.end = f64::INFINITY;
        Ok(self)
    }

    /// Knows every command up to `until`: with arriving commands, waits for
    /// them (a script knows all of its own).
    fn know(&mut self, until: f64) -> Result<(), String> {
        while self.known < until {
            let feet = self.character.as_ref().map(|c| c.feet);
            let platforms = (!self.elevators.is_empty()).then(|| self.platforms());
            let held = self.held;
            let held_cue = self.opts.held_cue;
            // No source past a script's `closed` second: closed, as a
            // window's source that closed there.
            let source = self.arrivals.as_mut().ok_or(SOURCE_CLOSED)?;
            if let Some(p) = platforms {
                source.platforms(p);
            }
            if held_cue {
                source.held(held);
            }
            let asked = std::time::Instant::now();
            let got = source.wait(until, self.t, feet);
            self.waited += asked.elapsed().as_secs_f64();
            let (events, horizon) = got.ok_or_else(|| SOURCE_CLOSED.to_string())?;
            for e in events {
                let last = self.script.events.last().map_or(f64::NEG_INFINITY, |l| l.t);
                if !(e.t.is_finite() && e.t > self.known && e.t >= last) {
                    return Err(format!(
                        "PlayArrival: a command at {} s after the commands known up to {} s",
                        e.t, self.known
                    ));
                }
                if e.command == Command::End && self.end.is_infinite() {
                    self.end = e.t;
                }
                self.script.events.push(e);
            }
            if horizon <= self.known {
                return Err("PlayArrival: the source's horizon did not move".into());
            }
            self.known = horizon;
        }
        Ok(())
    }

    /// The second of the next command not applied (or the input's end),
    /// knowing the commands up to `bound` at least: past `bound` the value
    /// says only that no command comes before it, and callers read it no
    /// further.
    fn next_due(&mut self, bound: f64) -> Result<f64, String> {
        self.know(bound)?;
        Ok(self
            .script
            .events
            .get(self.next_event)
            .map_or(self.end, |e| e.t)
            .min(self.end))
    }

    /// The reference the activation key would meet now and how far, read
    /// as an activation reads it (nothing logged): what is under the
    /// crosshair. `None` before the walker stands somewhere.
    pub fn aim(&self) -> Option<pick::Hit> {
        self.ray().and_then(|(_, _, hit)| hit)
    }

    /// Reads the `MoveTo` calls the run made on the player
    /// (`play_player_moveto_v1`) and the sits it gave the player
    /// (`play_player_sit_furniture_v1`) since the last look, each under its
    /// switch: the last of them in the run's order is the place the walker
    /// goes to; a `MoveTo` with an offset or an open target, and a sit in a
    /// furniture with no stored place, are logged as not followed.
    /// `--play-pick-actors` (`play_activate_actor_box_v1`): the run's
    /// actors' places read again, and the boxes the ray meets built again
    /// when they or the walker's boxes changed.
    fn follow_actor_places(&mut self, run: &View<'_, '_>) {
        let w = &run.vm.world;
        let moved: Vec<(f64, FormKey, FormKey, [f64; 3])> = w
            .place
            .native_at
            .iter()
            .filter_map(|(id, (t, space, pos))| {
                let k = w
                    .objects
                    .get(*id)?
                    .key
                    .as_deref()
                    .and_then(fo4_vm::player::parse_key)?;
                (run.store.signature(&k) == Some(*b"ACHR")).then(|| (*t, k, space.clone(), *pos))
            })
            .collect();
        let places = actor_places(&w.place, &moved);
        let vis = &self.visibility;
        let now = ActorPick::of(places, self.boxes_changed, self.space.as_ref(), &|k| {
            vis.disabled(k)
        });
        if self.actor_pick.as_ref().is_some_and(|(p, _)| *p == now) {
            return;
        }
        let mut boxes = match &self.space {
            Some(space) => actor_boxes(&now.places, space, &|k| vis.disabled(k)),
            None => pick::Boxes::default(),
        };
        if let Some(b) = &self.boxes {
            let mut all = b.clone();
            all.kinds.resize(all.items.len(), None);
            all.modelled.resize(all.items.len(), None);
            all.items.append(&mut boxes.items);
            all.kinds.append(&mut boxes.kinds);
            all.modelled.append(&mut boxes.modelled);
            boxes = all;
        }
        self.actor_pick = Some((now, boxes));
    }

    fn follow_player_places(&mut self, run: &View<'_, '_>) {
        let mut found: Vec<(f64, Result<Place, String>)> = Vec::new();
        if let Some(seen) = self.player_moves {
            let moves = &run.vm.world.place.player_moves;
            for m in moves.iter().skip(seen) {
                let r = move_place(m);
                found.push((m.t, r));
            }
            self.player_moves = Some(moves.len());
        }
        if let Some(seen) = self.player_sits {
            let w = &run.vm.world;
            let changes = &w.sits.changes;
            for (t, sitter, furniture, sits) in changes.iter().skip(seen) {
                if !*sits || w.player != Some(*sitter) {
                    continue;
                }
                let key = w.objects[*furniture]
                    .key
                    .as_deref()
                    .and_then(fo4_vm::player::parse_key);
                let r = match key {
                    Some(k) => {
                        let mut at = fo4_vm::track::stored_position(
                            run.store,
                            run.store.limits.max_memory,
                            &k,
                        )
                        .map_err(|e| e.to_string());
                        let mut note = None;
                        if self.sit_marker {
                            if let Ok((_, pos)) = &mut at {
                                note = Some(sit_marker(run.store, &k, pos));
                            }
                        }
                        let place = sit_place(k, at, self.space.as_ref());
                        // Only a followed sit's place is the marker's.
                        if let (Ok(_), Some(note)) = (&place, note) {
                            self.log.borrow_mut().player_moves.push((*t, note));
                        }
                        place
                    }
                    None => Err(
                        "a sit of the player not followed: the furniture is not a placed reference"
                            .into(),
                    ),
                };
                found.push((*t, r));
            }
            self.player_sits = Some(changes.len());
        }
        let mut log = self.log.borrow_mut();
        if self.character.is_none() {
            // Before the walker's start the caller's first point stands
            // for where the player is.
            for (t, _) in found {
                log.player_moves.push((
                    t,
                    "before the walker's start: the caller's first point stands for it".into(),
                ));
            }
            return;
        }
        let (last, notes) = latest_place(found);
        log.player_moves.extend(notes);
        if last.is_some() {
            if let (Some((k, _, rule)), Some((t, _))) = (&self.moved, &last) {
                log.player_moves.push((
                    *t,
                    format!(
                        "a later place replaces one not yet reached ({}, {rule})",
                        fo4_vm::bind::record_key(k)
                    ),
                ));
            }
            self.moved = last.map(|(_, x)| x);
        }
    }

    /// Whether a platform moves between two seconds.
    fn elevators_moving(&self, from: f64, to: f64) -> bool {
        self.elevators.iter().any(|e| e.moving(from, to))
    }

    /// Builds the platforms the caller named, once, and puts them into the
    /// walking world.
    fn build_elevators(&mut self, run: &View<'_, '_>) -> Result<(), String> {
        let Some(o) = self.elevator_options.clone() else {
            return Ok(());
        };
        if !self.elevators.is_empty() || o.references.is_empty() {
            return Ok(());
        }
        let (m, vfs) = run.sources;
        // The space the walking world stands in: the walker's, else the
        // run's first point's.
        let here = self.space.clone().or_else(|| {
            run.vm
                .world
                .place
                .track
                .as_ref()
                .and_then(|t| t.points.first())
                .map(|p| p.space.clone())
        });
        let here = here.map(|s| norm(&s));
        // Each still reference goes with the first named reference placed
        // in its own space; one in no named reference's space goes with
        // the first.
        let max = run.store.limits.max_memory;
        let space_of = |k: &FormKey| {
            fo4_vm::track::stored_position(run.store, max, k)
                .ok()
                .map(|(s, _)| norm(&s))
        };
        let spaces: Vec<Option<FormKey>> = o.references.iter().map(space_of).collect();
        let mut alsos: Vec<Vec<FormKey>> = vec![Vec::new(); o.references.len()];
        for k in &o.also {
            alsos[crate::elevator::still_owner(&spaces, &space_of(k))].push(k.clone());
        }
        for (k, owner) in &o.also_with {
            let i = o.references.iter().position(|r| r == owner).ok_or(
                "PlayElevator: --play-elevator-also-with names no --play-elevator reference",
            )?;
            alsos[i].push(k.clone());
        }
        for (i, k) in o.references.iter().enumerate() {
            let also: &[FormKey] = &alsos[i];
            let readings = crate::elevator::Readings {
                held_pose: o.held_pose,
                rigid: o.rigid,
            };
            let mut e =
                crate::elevator::Elevator::build(m, run.store, vfs, k, also, i as u32, readings)
                    .map_err(|e| format!("PlayElevator {}: {e}", fo4_vm::bind::record_key(k)))?;
            e.landing = o.door_landing;
            e.pass_terrain = o.through_terrain;
            if here.as_ref() == Some(&e.space) {
                e.insert(self.live.space_mut(), self.t)
                    .map_err(|e| e.to_string())?;
            }
            let mut log = self.log.borrow_mut();
            log.elevators.push((
                self.t,
                format!("{}: {}", fo4_vm::bind::record_key(k), e.summary()),
            ));
            log.rules.insert(crate::rules::ELEVATOR_RUN_SEQUENCE);
            log.rules
                .insert(fo4_scene::hypotheses::ANIMATED_COLLISION_AS_STORED);
            log.rules.insert(fo4_walk::platform::rules::PLATFORM_RIDE);
            if o.through_terrain {
                log.rules
                    .insert(fo4_walk::platform::rules::RIDE_PASSES_TERRAIN);
            }
            if o.rigid {
                log.rules.insert(crate::rules::ELEVATOR_RIGID);
                log.rules.insert(fo4_scene::hypotheses::SEQUENCE_CHAIN_POSE);
                log.rules.insert(fo4_walk::platform::rules::RIGID_MOTION);
            } else if o.held_pose {
                log.elevators.push((
                    self.t,
                    format!(
                        "{}: {} (node, sequence) track(s) from a held translation",
                        fo4_vm::bind::record_key(k),
                        e.held
                    ),
                ));
                log.rules.insert(crate::rules::ELEVATOR_HELD_POSE);
                log.rules.insert(fo4_scene::hypotheses::SEQUENCE_HELD_POSE);
            }
            drop(log);
            self.elevators.push(e);
        }
        Ok(())
    }

    /// Reads the sequences the run started on the platforms; with the end
    /// door, takes the walker through the nearest load door when a ride
    /// that carried it ended (`play_elevator_end_load_door_v1`).
    fn follow_elevators(&mut self, run: &View<'_, '_>) {
        let door = self.elevator_options.as_ref().is_some_and(|o| o.door);
        let onward = self
            .elevator_options
            .as_ref()
            .is_some_and(|o| o.door_onward);
        for e in &mut self.elevators {
            let before = e.log.len();
            e.follow(run.vm);
            let ended = e.ended.take();
            let mut log = self.log.borrow_mut();
            for (t, x) in &e.log[before..] {
                if x.ends_with("it landed on the ride") {
                    log.rules.insert(crate::rules::ELEVATOR_END_LANDING);
                }
                log.elevators.push((
                    *t,
                    format!("{}: {x}", fo4_vm::bind::record_key(&e.reference)),
                ));
            }
            let (Some(at), true, Some(c), Some(space), Some(doors)) =
                (ended, door, &self.character, &self.space, &self.doors)
            else {
                continue;
            };
            let (m, _) = run.sources;
            let reach = self.opts.reach.unwrap_or(0.0);
            let Some(bounds) = e.bounds() else {
                log.elevators.push((
                    at,
                    "the ride ended: the reference has no collision box".into(),
                ));
                continue;
            };
            // With the onward reading, the doors back into the space the
            // walker came from are left out.
            let onward_doors;
            let candidates = match (onward, &self.left) {
                (true, Some(left)) => {
                    onward_doors = crate::elevator::onward(&doors.doors, left);
                    let n = doors.doors.len() - onward_doors.len();
                    if n > 0 {
                        log.rules.insert(crate::rules::ELEVATOR_END_DOOR_ONWARD);
                        log.elevators.push((
                            at,
                            format!("the ride ended: {n} of the walking world's load doors lead back into the space the walker came from, left out"),
                        ));
                    }
                    &onward_doors
                }
                _ => &doors.doors,
            };
            match crate::elevator::nearest_door(
                run.store,
                m.limits.max_memory,
                candidates,
                space,
                c.feet,
                bounds,
                reach,
            ) {
                Some((k, d, dist)) => {
                    log.rules.insert(crate::rules::ELEVATOR_END_DOOR);
                    log.elevators.push((
                        at,
                        format!(
                            "the ride ended: load door {} at {dist:.1} units takes the walker",
                            fo4_vm::bind::record_key(k)
                        ),
                    ));
                    if self.door.is_none() {
                        self.door = Some((k.clone(), d.clone()));
                    }
                }
                None => log.elevators.push((
                    at,
                    "the ride ended: no load door inside the reference's collision box".into(),
                )),
            }
        }
    }

    /// `play_elevator_door_arrival_on_ride_v1`: within [`ARRIVAL_WAIT`]
    /// seconds of a load door, when a rigid part of a named reference of
    /// the walker's space is on its way to the door's place
    /// ([`crate::elevator::Elevator::arrival`]), the walker is put on that
    /// part where it stands now and settled there; looked for once a
    /// slice, then given up.
    fn arrive(&mut self) {
        let Some((place, at)) = self.arrival else {
            return;
        };
        if self.t - at > ARRIVAL_WAIT {
            self.arrival = None;
            return;
        }
        let Some(here) = self.space.as_ref().map(norm) else {
            return;
        };
        let reach = self.opts.params.step_height;
        let found = self
            .elevators
            .iter()
            .filter(|e| e.space == here)
            .find_map(|e| {
                e.arrival(place, self.t, reach)
                    .map(|(p, x)| (e.reference.clone(), p, x))
            });
        let Some((reference, part, put)) = found else {
            return;
        };
        self.arrival = None;
        let Ok(mut c) = Character::new(self.opts.params, self.opts.settings, put) else {
            return;
        };
        // The parts stand where their tracks put them now before the walker
        // settles on one.
        for e in &mut self.elevators {
            if e.space == here && e.advance(self.live.space_mut(), &mut c, self.t).is_err() {
                return;
            }
        }
        c.settle(self.live.space(), self.opts.settle_ticks);
        c.ticks = 0;
        let feet = c.feet;
        self.character = Some(c);
        let mut log = self.log.borrow_mut();
        log.rules.insert(crate::rules::ELEVATOR_DOOR_ARRIVAL);
        log.elevators.push((
            self.t,
            format!(
                "{}: the load door's place [{:.1}, {:.1}, {:.1}] is where part {part} arrives; the walker is put on it where it stands now, feet settled at [{:.1}, {:.1}, {:.1}] ({})",
                fo4_vm::bind::record_key(&reference),
                place[0],
                place[1],
                place[2],
                feet[0],
                feet[1],
                feet[2],
                crate::rules::ELEVATOR_DOOR_ARRIVAL
            ),
        ));
    }

    /// Whether the person's activation toggles doors
    /// ([`Options::door_toggle`], with the held doors and the open pose).
    fn toggles(&self) -> bool {
        self.opts.door_toggle && self.opts.held_doors && self.opts.door_open
    }

    /// With [`Options::door_toggle_blocked`] (and the toggle): whether the
    /// person's activation of door `k` leaves it as it stands, the held
    /// doors' reading showing it open while the run's scripts last blocked
    /// its activation (`play_door_toggle_blocked_unchanged_v1`), for a
    /// window's prompt. Reading it changes nothing.
    pub fn door_kept(&self, k: &FormKey) -> bool {
        let k = norm(k);
        self.toggles()
            && self.opts.door_toggle_blocked
            && door_blocked(self.state.doors.get(&k))
            && self.held_door_states().get(&k) == Some(&false)
    }

    /// The walker's options (read by a window or a measurement for the
    /// switches of the objective aid's words).
    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// The walking world as it stands.
    pub fn live(&self) -> &Live {
        &self.live
    }

    /// The held doors the walker's walking worlds have held so far
    /// (`--play-held-doors`), each with whether its box stands now, for a
    /// window to draw them so. Reading them changes nothing.
    ///
    /// With [`Options::door_toggle`], the doors the present walking world
    /// stands in their open pose come first as open (no box), until the
    /// log says otherwise (`play_door_activation_toggles_v1`).
    pub fn held_door_states(&self) -> std::collections::BTreeMap<FormKey, bool> {
        let mut out = std::collections::BTreeMap::new();
        if self.toggles() {
            for k in self.live.open_pose() {
                out.insert(k.clone(), false);
            }
            if self.opts.door_stored_open {
                for k in self.live.stored_open() {
                    out.insert(k.clone(), false);
                }
            }
        }
        for (_, k, held, _) in &self.log.borrow().held_doors {
            out.insert(k.clone(), *held);
        }
        out
    }

    /// The collision markers' boxes of the walking world as loaded, with
    /// their bounds and whether each stands now
    /// ([`crate::live::Live::marker_boxes`]), for a window to draw what
    /// they hold (`play_static_leaf_two_pose_v1`). Reading them changes
    /// nothing.
    pub fn marker_box_states(
        &self,
    ) -> std::collections::BTreeMap<FormKey, crate::live::MarkerBoxState> {
        self.live.marker_boxes()
    }

    /// With `--play-held-cue`: the walker's hold against a blocking shape
    /// now ([`Held`]); `None` without the switch.
    pub fn held(&self) -> Option<Held> {
        self.held
    }

    /// The placed reference whose collision holds the walker now
    /// (`--play-held-cue`): the hold's wall contact's source in the walking
    /// world; `None` with no hold, no contact or a source of no reference
    /// (terrain, a box).
    pub fn held_reference(&self) -> Option<FormKey> {
        self.live.reference_of_source(self.held?.source?)
    }

    /// The objective aid's way checked against the walking world
    /// (`--play-objective-route`, `play_objective_route_navmesh_v1`): a
    /// copy of the walker walks the way's legs from its feet, corner after
    /// corner ([`fo4_walk::controller::Character::walk_toward`]: walls,
    /// steps, slopes and drops as the walker meets them), as far as the
    /// walking world is loaded ([`Walker::loaded_at`]) and at most `most`
    /// units. Reading only: the walker is not moved. `None` with no
    /// character yet or a way of less than two points.
    pub fn check_way(&self, points: &[[f64; 3]], most: f64) -> Option<WayCheck> {
        self.check_way_with(points, most, CHECK_SLIDE_RADII)
    }

    /// [`Walker::check_way`] letting the copy slide `slide_radii` radii off
    /// a leg (a measurement's comparison with another policy).
    pub fn check_way_with(
        &self,
        points: &[[f64; 3]],
        most: f64,
        slide_radii: f64,
    ) -> Option<WayCheck> {
        let mut walk = self.check_way_start(points)?;
        self.check_way_more(points, &mut walk, most, slide_radii);
        Some(walk.out)
    }

    /// A check of the way begun ([`Walker::check_way_more`] walks it on):
    /// the walker's copy at the feet, the corners after the leg nearest
    /// them (as the next turn finds them). `None` before the walker stands
    /// or for a way of fewer than two points.
    pub fn check_way_start(&self, points: &[[f64; 3]]) -> Option<WayWalk> {
        let c = self.character.as_ref()?.clone();
        if points.len() < 2 {
            return None;
        }
        let next = crate::route::next_turn(points, c.feet)
            .and_then(|t| points.iter().position(|p| *p == t.at))
            .unwrap_or(1);
        let own = crate::route::first_corner(points, c.feet).filter(|&k| k < next);
        Some(WayWalk {
            c,
            next,
            own,
            first: true,
            out: WayCheck {
                checked: 0.0,
                whole: false,
                refused: None,
                wall: None,
                room: None,
                rewalk: None,
            },
            done: false,
        })
    }

    /// Walks a begun check on, leg by leg, until it has walked `until`
    /// units in all (a leg begun is walked whole), the walking world ends,
    /// a leg is refused or the way ends; whether it is done (stopped for
    /// another reason than `until`). A window may so spread one check over
    /// several slices; walked on to the same `until` it is the same check.
    pub fn check_way_more(
        &self,
        points: &[[f64; 3]],
        walk: &mut WayWalk,
        until: f64,
        slide_radii: f64,
    ) -> bool {
        if walk.done {
            return true;
        }
        let world = &self.way_space();
        let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        while let Some(to) = points.get(walk.next) {
            if !self.loaded_at(*to) {
                walk.done = true;
                return true;
            }
            if walk.out.checked >= until {
                return false;
            }
            let own = walk.own.take();
            let first = std::mem::replace(&mut walk.first, false);
            let next = walk.next;
            let c = &mut walk.c;
            let from = c.feet;
            // Brushing along a wall is walking: only a stop, a drop or a
            // slide of several radii off the leg refuses it. A leg the
            // straight walk slides off was refused whatever lay beside it
            // from the forty-fifth round (as before the forty-fourth: a
            // copy steered round the slide passed ways through narrow gaps
            // beside a creek, the refused place was not kept, and the 43rd
            // F's way by the wooden bridge was turned back twice where
            // round 43's way, round the gap, went on).
            let slide = slide_radii * c.params.radius;
            // Only the first leg from the feet, and only when its straight
            // walk slid off (not when a solid stopped it), is walked again
            // (since the fifty-third round). The way shown keeps the
            // straight legs: a person told one slides along what it brushes
            // and goes on, but one stopped head on stays held where the
            // check had walked round. Round 52 walked every refused leg
            // again: at the sloppy fork walks' first request the first leg,
            // stopped 1,468 units on, passed bent, another place was kept
            // refused and another way shown, and the ten walks met 222 holds
            // against round 51's 42 (`turn back` read 32 times against 16,
            // one walk held in a fence's nook to its end).
            let before = first.then(|| c.clone());
            let mut p = c.walk_toward_falls(world, *to, slide, KEYS_FALL);
            // Since the fifty-second round (a viewer's policy): the first
            // leg, when its straight walk slides off or is stopped by a
            // solid, is walked again along the way's own corners folded
            // into the first turn told of, each leg of it bent off the solid
            // it brushes when its straight walk is (`Walker::bend_point`: a
            // corner with a radius of room, on the leg's ground; round 52
            // bent every leg so, the fifty-third round the first only). The 50th L's
            // straight walk to the lift yard's way out slid 20 units along a
            // fixed piece of the opening, the place was kept refused for the
            // session and every later way went round the yard's west side;
            // later, every way through a garden gate standing open was
            // refused at the fence pieces either side of its opening and the
            // way shown led to the fence.
            if let (Some(mut k), false, Some(fo4_walk::controller::ProbeStop::Slid)) =
                (before, p.reached, p.stop)
            {
                let from_k = own.unwrap_or(next);
                let corners = &points[from_k..=next];
                let slid_at = p.feet;
                let mut walked = Vec::new();
                let mut bends = Vec::new();
                let mut q = None;
                for corner in corners {
                    if !self.loaded_at(*corner) {
                        break;
                    }
                    let start = k.clone();
                    let mut r = k.walk_toward_falls(world, *corner, slide, KEYS_FALL);
                    if let (
                        false,
                        Some(
                            fo4_walk::controller::ProbeStop::Slid
                            | fo4_walk::controller::ProbeStop::Blocked,
                        ),
                        Some(bend),
                    ) = (r.reached, r.stop, self.bend_point(start.feet, *corner))
                    {
                        let mut k2 = start;
                        if k2.walk_toward_falls(world, bend, slide, KEYS_FALL).reached {
                            let r2 = k2.walk_toward_falls(world, *corner, slide, KEYS_FALL);
                            if r2.reached {
                                k = k2;
                                r = r2;
                                walked.push(bend);
                                bends.push(bend);
                            }
                        }
                    }
                    walked.push(*corner);
                    let reached = r.reached;
                    q = Some(r);
                    if !reached {
                        break;
                    }
                }
                if let Some(r) = q.filter(|r| r.reached) {
                    *c = k;
                    p = r;
                    walk.out.rewalk = Some(Rewalk {
                        slid: slid_at,
                        from: from_k,
                        to: next,
                        walked,
                        bends,
                    });
                }
            }
            walk.out.checked += ground(from, p.feet);
            walk.next += 1;
            if !p.reached {
                let by = p.wall.and_then(|g| self.live.reference_of_source(g.source));
                walk.out.refused = Some((p.feet, p.stop, by));
                walk.out.wall = p.wall.map(|g| g.normal);
                walk.done = true;
                return true;
            }
        }
        walk.out.whole = true;
        walk.done = true;
        true
    }

    /// Whether a copy of the walker's character set down at `from` walks
    /// the legs to each of `points` in turn (a slide of
    /// [`CHECK_SLIDE_RADII`] radii allowed); `None` before the walker
    /// stands. Reading only.
    pub fn walks_path_from(&self, from: [f64; 3], points: &[[f64; 3]]) -> Option<bool> {
        self.walks_path_falls(from, points, KEYS_FALL)
    }

    /// [`Walker::walks_path_from`] with the fall it refuses given
    /// (`f64::INFINITY`: only a drop below a leg's lower end, as before the
    /// forty-eighth round).
    fn walks_path_falls(&self, from: [f64; 3], points: &[[f64; 3]], fall: f64) -> Option<bool> {
        let mut c = self.character.as_ref()?.clone();
        c.feet = from;
        c.velocity = [0.0; 3];
        c.grounded = true;
        let world = &self.way_space();
        let slide = CHECK_SLIDE_RADII * c.params.radius;
        for p in points {
            if !self.loaded_at(*p) || !c.walk_toward_falls(world, *p, slide, fall).reached {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Measurement only: [`Walker::walks_path_from`] with each leg's end
    /// (the copy's feet, whether it reached the point and why it stopped),
    /// up to the first refused leg. `None` before the walker stands.
    pub fn walk_path_trace(&self, from: [f64; 3], points: &[[f64; 3]]) -> Option<Vec<LegEnd>> {
        let mut c = self.character.as_ref()?.clone();
        c.feet = from;
        c.velocity = [0.0; 3];
        c.grounded = true;
        let world = &self.way_space();
        let slide = CHECK_SLIDE_RADII * c.params.radius;
        let mut out = Vec::new();
        for p in points {
            if !self.loaded_at(*p) {
                out.push((c.feet, false, None));
                break;
            }
            let w = c.walk_toward_falls(world, *p, slide, KEYS_FALL);
            out.push((w.feet, w.reached, w.stop));
            if !w.reached {
                break;
            }
        }
        Some(out)
    }

    /// Measurement only: a copy of the walker's character set down at
    /// `from` and run `ticks` probe ticks toward `to` as a walk probe runs
    /// them; each tick's feet and whether it stood on ground and was
    /// blocked. `None` before the walker stands.
    pub fn trace_leg(
        &self,
        from: [f64; 3],
        to: [f64; 3],
        ticks: usize,
    ) -> Option<Vec<([f64; 3], bool, bool)>> {
        let mut c = self.character.as_ref()?.clone();
        c.feet = from;
        c.velocity = [0.0; 3];
        c.grounded = true;
        let speed = c.params.run_speed.max(c.params.walk_speed);
        c.settings.tick = fo4_walk::controller::WALK_PROBE_TICK.min(0.5 * c.params.radius / speed);
        let world = &self.way_space();
        let mut out = Vec::new();
        for _ in 0..ticks {
            let heading = (to[1] - c.feet[1]).atan2(to[0] - c.feet[0]);
            let s = c.tick(
                world,
                fo4_walk::Input {
                    forward: 1.0,
                    right: 0.0,
                    heading,
                    run: true,
                },
            );
            out.push((s.feet, s.grounded, s.blocked));
        }
        Some(out)
    }

    /// The point straight ahead of `feet` facing `heading` (degrees from +X
    /// toward +Y) that a copy of the walker walks to, the farthest of
    /// [`AHEAD_STEPS`] that does, for a request's way ahead
    /// (`crate::route::Ask::ahead`; a viewer's policy since the
    /// forty-seventh round); `None` when none walks or before it stands.
    pub fn ahead_point(&self, feet: [f64; 3], heading: f64) -> Option<[f64; 3]> {
        let (sn, cs) = heading.to_radians().sin_cos();
        AHEAD_STEPS.iter().find_map(|d| {
            let p = [feet[0] + cs * d, feet[1] + sn * d, feet[2]];
            (self.walks_path_from(feet, &[p]) == Some(true)).then_some(p)
        })
    }

    /// The walker's own state now (feet, velocity, on the ground), for a
    /// measurement's notes; `None` before it stands.
    pub fn state(&self) -> Option<([f64; 3], [f64; 3], bool)> {
        self.character
            .as_ref()
            .map(|c| (c.feet, c.velocity, c.grounded))
    }

    /// A person's keys walked by a copy of the walker as it stands now (a
    /// viewer's policy since the forty-seventh round: the sloppy person
    /// from the lift read `go round on the left`, which a copy set down on
    /// the ground at the feet walked, and did not move): its state kept
    /// (on the ground or not, its velocity), its own tick and speed (the
    /// run key as held now), `legs` walked in turn, each a heading
    /// (degrees from +X toward +Y), the forward key (`1.0`) or the back key
    /// (`-1.0`) and the units the keys would walk on level ground; each
    /// leg's keys held that long and a quarter more, and stopped once the
    /// units are walked. The units each leg gained along its direction and
    /// the feet at the end; `None` before the walker stands. Reading only.
    pub fn keys_walk(&self, legs: &[(f64, f64, f64)]) -> Option<(Vec<f64>, [f64; 3])> {
        let c = self.character.as_ref()?.clone();
        self.keys_walk_with(c, legs)
    }

    fn keys_walk_with(
        &self,
        c: Character,
        legs: &[(f64, f64, f64)],
    ) -> Option<(Vec<f64>, [f64; 3])> {
        let (gained, feet, _) = self.keys_walk_falls(c, legs);
        Some((gained, feet))
    }

    /// [`Walker::keys_walk_with`], with the leg whose walk fell (since the
    /// forty-eighth round): once the feet leave the ground and come to lie
    /// more than [`KEYS_FALL`] below where they left it, the leg is cut to
    /// what it gained before they left the ground, less a radius, the legs
    /// after it gain nothing, and its index is returned. The last leg's
    /// feet still in the air are let come down (at most
    /// [`KEYS_FALL_SETTLE`] ticks without a key) to tell a fall from a
    /// step down.
    fn keys_walk_falls(
        &self,
        c: Character,
        legs: &[(f64, f64, f64)],
    ) -> (Vec<f64>, [f64; 3], Option<usize>) {
        self.keys_walk_fall_limit(c, legs, KEYS_FALL)
    }

    /// [`Walker::keys_walk_falls`] with the fall given (`f64::INFINITY`:
    /// no fall counted, the walks as before the forty-eighth round).
    fn keys_walk_fall_limit(
        &self,
        mut c: Character,
        legs: &[(f64, f64, f64)],
        fall: f64,
    ) -> (Vec<f64>, [f64; 3], Option<usize>) {
        let tick = self.opts.settings.tick;
        c.settings.tick = tick;
        let speed = if self.controls.run {
            self.opts.params.run_speed
        } else {
            self.opts.params.walk_speed
        };
        let r = c.params.radius;
        let world = &self.way_space();
        let mut gained = Vec::with_capacity(legs.len());
        let mut fell = None;
        // Where the feet left the ground: what the leg had gained then and
        // their height.
        let mut aloft: Option<(f64, f64)> = None;
        for (i, &(heading, key, units)) in legs.iter().enumerate() {
            if fell.is_some() {
                gained.push(0.0);
                continue;
            }
            let (sn, cs) = heading.to_radians().sin_cos();
            let dir = [cs * key.signum(), sn * key.signum()];
            let from = c.feet;
            let ticks = if speed > 0.0 && tick > 0.0 {
                (1.25 * units / (speed * tick)).ceil().clamp(1.0, 4000.0) as usize
            } else {
                0
            };
            let mut got = 0.0f64;
            // A leg begun in the air: its fall counts from its start.
            if let Some(a) = aloft.as_mut() {
                a.0 = 0.0;
            }
            for _ in 0..ticks {
                let (before, z0) = (got, c.feet[2]);
                let s = c.tick(
                    world,
                    fo4_walk::Input {
                        forward: key.signum(),
                        right: 0.0,
                        heading: heading.to_radians(),
                        run: self.controls.run,
                    },
                );
                got = (c.feet[0] - from[0]) * dir[0] + (c.feet[1] - from[1]) * dir[1];
                if s.grounded {
                    aloft = None;
                } else if aloft.is_none() {
                    aloft = Some((before, z0));
                }
                if let Some((g, z)) = aloft {
                    if z - c.feet[2] > fall {
                        got = (g - r).max(0.0);
                        fell = Some(i);
                        break;
                    }
                }
                if got >= units {
                    break;
                }
            }
            gained.push(got);
        }
        if fell.is_none() && fall.is_finite() {
            if let Some((g, z)) = aloft {
                for _ in 0..KEYS_FALL_SETTLE {
                    let s = c.tick(
                        world,
                        fo4_walk::Input {
                            forward: 0.0,
                            right: 0.0,
                            heading: 0.0,
                            run: false,
                        },
                    );
                    if z - c.feet[2] > fall {
                        let last = legs.len().saturating_sub(1);
                        if let Some(x) = gained.last_mut() {
                            *x = (g - r).max(0.0);
                        }
                        fell = Some(last);
                        break;
                    }
                    if s.grounded {
                        break;
                    }
                }
            }
        }
        (gained, c.feet, fell)
    }

    /// Whether the forward key held at `heading` (degrees from +X toward
    /// +Y) for `units` from `feet` (the walker as it stands when they are
    /// its feet, else a copy set down there at rest) falls more than
    /// [`KEYS_FALL`] ([`Walker::keys_walk`]'s keys; since the forty-eighth
    /// round, for the line's drop words). `None` before the walker stands.
    pub fn keys_fall(&self, feet: [f64; 3], heading: f64, units: f64) -> Option<bool> {
        self.keys_walk_from_falls(feet, &[(heading, 1.0, units)])
            .map(|(_, _, fell)| fell.is_some())
    }

    /// [`Walker::keys_fall`]'s walk begun, to be walked a number of ticks
    /// at a time ([`Walker::keys_fall_on`]): the copy, the run key and the
    /// speed as they are now. `None` before the walker stands.
    pub fn keys_fall_begin(&self, feet: [f64; 3], heading: f64, units: f64) -> Option<FallWalk> {
        let c = self.character.as_ref()?;
        let mut c = c.clone();
        if ground2(c.feet, feet) > 1.0 || (c.feet[2] - feet[2]).abs() > 1.0 {
            c.feet = feet;
            c.velocity = [0.0; 3];
            c.grounded = true;
        }
        let tick = self.opts.settings.tick;
        c.settings.tick = tick;
        let run = self.controls.run;
        let speed = if run {
            self.opts.params.run_speed
        } else {
            self.opts.params.walk_speed
        };
        let ticks = if speed > 0.0 && tick > 0.0 {
            (1.25 * units / (speed * tick)).ceil().clamp(1.0, 4000.0) as usize
        } else {
            0
        };
        let (sn, cs) = heading.to_radians().sin_cos();
        Some(FallWalk {
            from: c.feet,
            c,
            heading,
            dir: [cs, sn],
            run,
            units,
            ticks,
            walked: 0,
            got: 0.0,
            aloft: None,
            settled: None,
            answer: None,
        })
    }

    /// Walks a begun [`FallWalk`] on by at most `most` ticks (the walk's
    /// own, then those of letting a copy in the air come down); its answer
    /// once it has ended, the same as [`Walker::keys_fall`]'s for the same
    /// walking world (a viewer's bound since W3: in the vault's pod room
    /// one such walk took 1.5 s on the Mac and a line asks up to twenty).
    pub fn keys_fall_on(&self, w: &mut FallWalk, most: usize) -> Option<bool> {
        if w.answer.is_some() {
            return w.answer;
        }
        let world = &self.way_space();
        let r = w.c.params.radius;
        let mut left = most;
        while w.settled.is_none() && w.walked < w.ticks {
            if left == 0 {
                return None;
            }
            left -= 1;
            w.walked += 1;
            let (before, z0) = (w.got, w.c.feet[2]);
            let s = w.c.tick(
                world,
                fo4_walk::Input {
                    forward: 1.0,
                    right: 0.0,
                    heading: w.heading.to_radians(),
                    run: w.run,
                },
            );
            w.got = (w.c.feet[0] - w.from[0]) * w.dir[0] + (w.c.feet[1] - w.from[1]) * w.dir[1];
            if s.grounded {
                w.aloft = None;
            } else if w.aloft.is_none() {
                w.aloft = Some((before, z0));
            }
            if let Some((g, z)) = w.aloft {
                if z - w.c.feet[2] > KEYS_FALL {
                    w.got = (g - r).max(0.0);
                    w.answer = Some(true);
                    return w.answer;
                }
            }
            if w.got >= w.units {
                break;
            }
        }
        // The leg ended: feet still in the air are let come down.
        let Some((_, z)) = w.aloft else {
            w.answer = Some(false);
            return w.answer;
        };
        let settled = w.settled.get_or_insert(0);
        while *settled < KEYS_FALL_SETTLE {
            if left == 0 {
                return None;
            }
            left -= 1;
            *settled += 1;
            let s = w.c.tick(
                world,
                fo4_walk::Input {
                    forward: 0.0,
                    right: 0.0,
                    heading: 0.0,
                    run: false,
                },
            );
            if z - w.c.feet[2] > KEYS_FALL {
                w.answer = Some(true);
                return w.answer;
            }
            if s.grounded {
                break;
            }
        }
        w.answer = Some(false);
        w.answer
    }

    /// A token of what [`Walker::keys_fall`]'s answers depend on besides
    /// their start, bearing and length: the walking world's pieces and
    /// hidden sources, the live world's decisions and held doors so far,
    /// and the run key. Equal tokens: the walks answer as before (a
    /// window's cache of them, [`crate::words::EdgeCache::set_world`]).
    pub fn walks_token(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let set = self.live.space();
        (set.len(), set.entries(), set.hidden_count()).hash(&mut h);
        let s = &self.live.stats;
        (s.entered, s.left, s.moved, s.held, s.released).hash(&mut h);
        self.controls.run.hash(&mut h);
        h.finish()
    }

    /// Whether a way shown (`shown`) is kept over a newer answer (`new`)
    /// for the same goal (a viewer's policy, the thirty-ninth round): the
    /// newer way's next turn lies more than [`KEEP_LEG_TURN`] degrees from
    /// the shown way's next turn as seen from the feet (a reversal), and
    /// the walker's copy walks the leg to the shown next turn. A person
    /// half way along a leg is not sent back while the leg is walkable;
    /// at its end the next answer is taken on the same terms.
    pub fn keeps_leg(&self, shown: &[[f64; 3]], new: &[[f64; 3]]) -> bool {
        let Some(c) = self.character.as_ref() else {
            return false;
        };
        let feet = c.feet;
        let (Some(o), Some(n)) = (
            crate::route::next_turn(shown, feet),
            crate::route::next_turn(new, feet),
        ) else {
            return false;
        };
        let (a, b) = (
            [o.at[0] - feet[0], o.at[1] - feet[1]],
            [n.at[0] - feet[0], n.at[1] - feet[1]],
        );
        let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
        if la < 1e-6 || lb < 1e-6 {
            return false;
        }
        let cos = (a[0] * b[0] + a[1] * b[1]) / (la * lb);
        cos < KEEP_LEG_TURN.to_radians().cos() && self.walks_path_from(feet, &[o.at]) == Some(true)
    }

    /// Where a way held at `at` (the check's feet when refused) has room
    /// to be passed: from a radius back along the way's leg there, a step
    /// of [`ROOM_ASIDE`] units to one side, then [`ROOM_PAST`] units and as
    /// far again as the step on along the leg, and from there back onto the
    /// way itself, [`ROOM_PAST`] and twice the step along it from where the
    /// walk round began (the 38th session's side led beside the hold but
    /// not back to the deck; since the fortieth round), each side walked by
    /// a copy ([`Walker::walks_path_from`]), `first` (the side the
    /// contact's normal suggests, when known) tried first. [`Room::Neither`]
    /// when no walk passes, or before the walker stands. A viewer's words,
    /// nothing the game says.
    pub fn room_beside(&self, points: &[[f64; 3]], at: [f64; 3], first: Option<Room>) -> Room {
        let tries = [
            self.room_plans(points, at, first),
            self.room_plans_back(points, at, first),
        ];
        // How far past its start along the leg toward the place each side's
        // walks got, for a side to try when none passes.
        let mut far = [0.0f64; 2];
        for (start, plans) in tries.into_iter().flatten() {
            let d = [at[0] - start[0], at[1] - start[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let d = [d[0] / l, d[1] / l];
            for (side, legs) in plans {
                let Some(tr) = self.walk_path_trace(start, &legs) else {
                    return Room::Neither;
                };
                if tr.len() == legs.len() && tr.iter().all(|x| x.1) {
                    return side;
                }
                let got = tr
                    .iter()
                    .map(|x| (x.0[0] - start[0]) * d[0] + (x.0[1] - start[1]) * d[1])
                    .fold(0.0, f64::max);
                let k = usize::from(side != Room::Left);
                far[k] = far[k].max(got);
            }
        }
        if let Some(side) = self.room_by_slide(points, at) {
            return side;
        }
        // No walk round the place passes: what the walker's own collision
        // test finds from its feet toward the place (since the forty-fifth
        // round: round 44 said a side to try where no walk passed, and the
        // 43rd L at a creek tried `try passing it on the right` and only
        // moved sideways). The side whose walks round got farther is tried
        // first.
        let r = self.character.as_ref().map_or(0.0, |c| c.params.radius);
        let prefer = match far {
            [l, rr] if l.max(rr) > r && l >= rr + r => Some(true),
            [l, rr] if l.max(rr) > r && rr >= l + r => Some(false),
            _ => match first {
                Some(Room::Left) => Some(true),
                Some(Room::Right) => Some(false),
                _ => None,
            },
        };
        let Some(c) = self.character.as_ref() else {
            return Room::Neither;
        };
        // From the feet when they stand near the place, facing it; else
        // from a radius before it along the way's leg, facing along it.
        let Some((near, _)) = self.room_plans(points, at, None) else {
            return Room::Neither;
        };
        let to = [at[0] - c.feet[0], at[1] - c.feet[1]];
        let (from, d) = if to[0].hypot(to[1]) > 0.5 * r && ground2(c.feet, at) <= GO_ROUND_ON {
            (c.feet, to)
        } else {
            (near, [at[0] - near[0], at[1] - near[1]])
        };
        match self.go_round(from, d, prefer, Some(points)) {
            Some(GoRound {
                back,
                left: Some(l),
                ..
            }) if back < 1.0 => {
                if l {
                    Room::Left
                } else {
                    Room::Right
                }
            }
            // A way out by turning (since the forty-seventh round; a
            // back-off of 200 units before, which the keys may not walk).
            Some(g) if g.turn != 0.0 => Room::Out {
                turn: g.turn.round().clamp(-180.0, 180.0) as i16,
            },
            Some(g) => Room::Back {
                units: g.back.round().clamp(0.0, f64::from(u16::MAX)) as u16,
                left: g.left,
            },
            None => Room::Neither,
        }
    }

    /// Where the walker, held at `feet` facing `forward` (a horizontal
    /// direction, any length), gets past what holds it by its own
    /// collision test (a viewer's policy since the forty-fifth round: the
    /// 43rd F, held at a low piece, read `go round: ... bear right`, bore
    /// right and did not move, then read the same hold with `to the left`;
    /// left cleared it). From the feet, and then from [`GO_ROUND_BACK`]
    /// units back along the facing (a copy walking there first), a copy
    /// steps [`GO_ROUND_ASIDE`] units to one side and walks
    /// [`GO_ROUND_ON`] units on past the feet's line across the facing
    /// ([`Walker::walks_path_from`]), and with a way (`way`) on from there
    /// back onto it, [`GO_ROUND_ON`] and twice the step past where it began
    /// along it ([`point_along`]; a side that does not lead back to the way
    /// does not count, as for [`Walker::room_beside`]); the nearest step
    /// that passes wins, `prefer`'s side (`Some(true)`: left) first at the
    /// same step. No pass from any distance (or no straight step back): the
    /// last distance of [`GO_ROUND_BACK`] and no side, said as `back off 200
    /// units` (the person backs off the way it came). `None` before the
    /// walker stands or with no facing. Reading only.
    pub fn go_round(
        &self,
        feet: [f64; 3],
        forward: [f64; 2],
        prefer: Option<bool>,
        way: Option<&[[f64; 3]]>,
    ) -> Option<GoRound> {
        self.go_round_with(feet, forward, prefer, way, false)
    }

    /// [`Walker::go_round`], with `no_back` (since the forty-seventh round)
    /// leaving out every answer that backs off: a back-off said at this
    /// place was walked and the person met the hold again.
    ///
    /// Since the forty-seventh round every answer is one the walker's own
    /// keys walk ([`Walker::keys_walk`]: its state, its tick, its speed),
    /// the whole stated move: the back key held as far as the back-off
    /// says, then the step to the side, then on ([`GO_ROUND_KEYS`] of each
    /// leg at least). The back-off is swept with the back key first, up to
    /// [`GO_ROUND_BACK_MOST`]; only distances it walks are tried, and a
    /// back-off said alone is the distance it walks, rounded down to tens,
    /// at least [`GO_ROUND_BACK_LEAST`] (the 45th B read `back off 200
    /// units`, moved 21 units and read `blocked - behind you ... back off
    /// 200 units`). A walker held from behind (its hold's contact more than
    /// 120 degrees off its facing) is never told to back off. Where no
    /// back-off is said the way out is (the turn whose straight walk the
    /// keys complete), at once.
    ///
    /// Since the forty-eighth round a move whose walk falls more than
    /// [`KEYS_FALL`] is no answer; only where no move walks without one is
    /// the answer found as before (a fall counted as walked): the sloppy
    /// person from the fork held at the deck's approach where every move
    /// but one of 65 units falls stood for the rest of its walk.
    pub fn go_round_with(
        &self,
        feet: [f64; 3],
        forward: [f64; 2],
        prefer: Option<bool>,
        way: Option<&[[f64; 3]]>,
        no_back: bool,
    ) -> Option<GoRound> {
        self.go_round_held(self.held, feet, forward, prefer, way, no_back)
    }

    /// [`Walker::go_round_with`] for the hold `held` (since the
    /// fifty-seventh round): the hold the window's held cue says, which
    /// may have ended a moment before the answer is asked (the person let
    /// the key go while the cue lingers, `crate::words::answered_hold`).
    /// The 54th G's person held W 0.7 s into an open gate's leaf; the cue
    /// came up at half a second and lingered, but the window asked the
    /// way round only at its slices, the first after half a second came
    /// after the key was let go, with no hold standing, and the line said
    /// the way's piece alone (`go round: next turn ...`). What holds the
    /// walker (its source, an open gate's part) and from where are the
    /// hold's, not the walker's state now.
    pub fn go_round_held(
        &self,
        held: Option<Held>,
        feet: [f64; 3],
        forward: [f64; 2],
        prefer: Option<bool>,
        way: Option<&[[f64; 3]]>,
        no_back: bool,
    ) -> Option<GoRound> {
        if self.opts.door_gap {
            if let Some(g) = self.gap_aside_of(held, feet, forward, way) {
                return Some(g);
            }
        }
        self.go_round_falls(held, feet, forward, prefer, way, no_back, KEYS_FALL)
            .or_else(|| {
                self.go_round_falls(held, feet, forward, prefer, way, no_back, f64::INFINITY)
            })
    }

    /// `play_door_gap_aside_v1` (`--play-door-gap-aside`): the walker held
    /// by a part of a door whose leaf stands open
    /// ([`crate::live::Live::open_gap`]: its open leaf or a post), at its
    /// gap's line and facing across it: the step along the line to the
    /// gap's middle, then on across, when a copy of the walker walks it
    /// ([`Walker::walks_path_from`]); said as the units of that step to
    /// one side (rounded up to tens). `None` otherwise (the hold is
    /// answered as any other), or when the feet stand within
    /// [`GAP_MIDDLE_NEAR`] of the middle already.
    ///
    /// `play_door_gap_open_leaf_v1` (`--play-door-gap-leaf`, since the
    /// fifty-sixth round) widens the reach: a hold by any part of such a
    /// door standing open (the face of its open leaf, its end, a post),
    /// from either side and whatever the facing, the feet within the
    /// gap's width and a radius and [`GAP_NEAR_LINE`] of its line and
    /// within [`GAP_NEAR_LINE`] past its ends, is told the gap's side and
    /// units (to its middle, rounded up to tens) when a copy walks the
    /// step to the middle and across, or straight across through the
    /// middle; and when the objective aid's way from the feet (`way`)
    /// does not cross the gap, that it does not go through
    /// ([`GoRound::not_through`]). The 53rd G's person, walking from the
    /// yard into the face of an open leaf (feet 40 and 74 units off the
    /// gap's line, facing along it), read `go round: next turn 541 units
    /// to the right`; following such a turn left the person in the yard.
    pub fn gap_aside(
        &self,
        feet: [f64; 3],
        forward: [f64; 2],
        way: Option<&[[f64; 3]]>,
    ) -> Option<GoRound> {
        self.gap_aside_of(self.held, feet, forward, way)
    }

    /// [`Walker::gap_aside`] for the hold `held` (its source names the
    /// door's part; [`Walker::go_round_held`]).
    pub fn gap_aside_of(
        &self,
        held: Option<Held>,
        feet: [f64; 3],
        forward: [f64; 2],
        way: Option<&[[f64; 3]]>,
    ) -> Option<GoRound> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let source = held?.source?;
        if self.opts.door_shut_open {
            if let Some(g) = self.shut_gate(source, feet, forward, way) {
                return Some(g);
            }
        }
        let (_, a, b) = self.live.open_gap(source)?;
        let u = unit2(a, b)?;
        let n = [-u[1], u[0]];
        let half = ground2(a, b) / 2.0;
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, feet[2]];
        let d = [feet[0] - m[0], feet[1] - m[1]];
        let along = d[0] * u[0] + d[1] * u[1];
        let across = d[0] * n[0] + d[1] * n[1];
        let l = forward[0].hypot(forward[1]);
        if l <= 1e-9 {
            return None;
        }
        let f = [forward[0] / l, forward[1] / l];
        let facing_across = (f[0] * n[0] + f[1] * n[1]) * -across.signum();
        let near = across.abs() <= GAP_NEAR_LINE + r
            && along.abs() <= half + GAP_NEAR_LINE
            && along.abs() >= GAP_MIDDLE_NEAR
            && facing_across >= GAP_FACING.to_radians().cos();
        let wide = self.opts.door_gap_leaf
            && across.abs() <= 2.0 * half + r + GAP_NEAR_LINE
            && along.abs() <= half + GAP_NEAR_LINE
            && ground2(feet, m) >= GAP_MIDDLE_NEAR;
        if !(near || wide) {
            return None;
        }
        if self.opts.door_gap_bearing {
            return self.gap_bearing(feet, f, a, b, way, &std::cell::RefCell::new(None));
        }
        // Across to the far side of the line from the feet (the facing's
        // side when the feet stand on it).
        let to = if across.abs() > 1e-6 {
            -across.signum()
        } else if f[0] * n[0] + f[1] * n[1] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let p1 = [m[0] + n[0] * across, m[1] + n[1] * across, feet[2]];
        let beyond = to * (2.0 * r + GAP_NEAR_LINE);
        let p2 = [m[0] + n[0] * beyond, m[1] + n[1] * beyond, feet[2]];
        // Left of the facing is counter-clockwise of it.
        let left_of = |v: [f64; 2]| f[0] * v[1] - f[1] * v[0] > 0.0;
        if near && self.walks_path_from(feet, &[p1, p2]) == Some(true) {
            return Some(GoRound {
                back: 0.0,
                left: Some(left_of([-along * u[0], -along * u[1]])),
                turn: 0.0,
                aside: (along.abs() / 10.0).ceil() * 10.0,
                not_through: self.opts.door_gap_leaf && !way_crosses(way, feet, a, b),
                gate: None,
            });
        }
        if !wide {
            return None;
        }
        let walks = [vec![p1, p2], vec![p2]]
            .into_iter()
            .find(|p| self.walks_path_from(feet, p) == Some(true))?;
        let first = walks[0];
        let v = if ground2(feet, first) > 1.0 {
            [first[0] - feet[0], first[1] - feet[1]]
        } else {
            [p2[0] - feet[0], p2[1] - feet[1]]
        };
        // A step said along the facing (the middle ahead or behind): the
        // side of the far point instead.
        let side = if (f[0] * v[0] + f[1] * v[1]).abs() > 0.9 * v[0].hypot(v[1]) {
            left_of([p2[0] - feet[0], p2[1] - feet[1]])
        } else {
            left_of(v)
        };
        Some(GoRound {
            back: 0.0,
            left: Some(side),
            turn: 0.0,
            aside: (ground2(feet, m) / 10.0).ceil() * 10.0,
            not_through: !way_crosses(way, feet, a, b),
            gate: None,
        })
    }

    /// `play_door_gap_bearing_v1` (`--play-door-gap-bearing`, since the
    /// fifty-eighth round): the step into an open gap ([`GateStep`]) from
    /// the feet facing `f` (a unit direction on the ground), the gap from
    /// `a` to `b`. The point the person is sent to stands in front of the
    /// gap's middle on the feet's side of its line ([`GAP_FRONTS`] besides
    /// a radius off the line, the nearest first), within the gap's width
    /// less a radius and [`GAP_INSIDE`]; the bearing is the facing turned
    /// by an eighth of a full turn or a multiple ([`gate_turn_class`]), the
    /// one nearest the point's own bearing first; the walk is the units
    /// along that bearing to where it meets the line in front (rounded to
    /// tens); the second turn is the eighths nearest square across the
    /// gap's line. Said only when the walker's own keys walk exactly that
    /// (the said turn, the said units, the said second turn, then on
    /// [`GAP_NEAR_LINE`] and a radius past the line) and end past the
    /// gap's line within its width, without a fall. Feet already in front
    /// (within the width, on their side, no farther than the farthest
    /// front) are told the turn through alone. The 55th G's person, held
    /// facing an open leaf's face, read `step 110 units aside on the
    /// right` (a quarter turn right), turned right, walked it and stood by
    /// the hinge: the step was 36 units along the gap's line and 97 across
    /// it, said as one step to the side. `None` when nothing walks.
    fn gap_bearing(
        &self,
        feet: [f64; 3],
        f: [f64; 2],
        a: [f64; 3],
        b: [f64; 3],
        way: Option<&[[f64; 3]]>,
        trace: &std::cell::RefCell<Option<Vec<String>>>,
    ) -> Option<GoRound> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let u = unit2(a, b)?;
        let n = [-u[1], u[0]];
        let half = ground2(a, b) / 2.0;
        let clear = half - r - GAP_INSIDE;
        if clear <= 0.0 {
            return None;
        }
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, feet[2]];
        let frame = |p: [f64; 3]| {
            let d = [p[0] - m[0], p[1] - m[1]];
            (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1])
        };
        let (_, across) = frame(feet);
        // The feet's side of the line (the side the facing comes from when
        // they stand on it).
        let s = if across.abs() > 1e-6 {
            across.signum()
        } else if f[0] * n[0] + f[1] * n[1] >= 0.0 {
            -1.0
        } else {
            1.0
        };
        let deg = |v: [f64; 2]| v[1].atan2(v[0]).to_degrees();
        let rot = |v: [f64; 2], d: f64| {
            let (sn, cs) = d.to_radians().sin_cos();
            [v[0] * cs - v[1] * sn, v[0] * sn + v[1] * cs]
        };
        let rel = |to: f64, from: f64| (to - from + 180.0).rem_euclid(360.0) - 180.0;
        let facing = deg(f);
        let pass = deg([-s * n[0], -s * n[1]]);
        let not_through = !way_crosses(way, feet, a, b);
        let middle_units = (ground2(feet, m) / 10.0).ceil() * 10.0;
        let keyed = self.opts.door_gap_keyed;
        let class = |r: f64| {
            if keyed {
                keyed_turn_class(r)
            } else {
                gate_turn_class(r)
            }
        };
        let step =
            |back: f64, pre: Option<(f64, f64)>, bearing: f64, walk: f64, turn: f64| GoRound {
                back: 0.0,
                left: None,
                turn: match pre {
                    _ if back > 0.0 => 180.0,
                    Some((h, _)) => rel(h, facing),
                    None => turn,
                },
                aside: middle_units,
                not_through,
                gate: Some(GateStep {
                    back,
                    pre,
                    bearing,
                    walk,
                    through: pass,
                    middle: deg([m[0] - feet[0], m[1] - feet[1]]),
                    open: false,
                    from: facing,
                    keyed,
                    aim: None,
                }),
            };
        // `play_door_gap_keyed_v1`: the words said from the facing, keyed
        // as a person reads them, get through the gap (or, for a gap the
        // way does not go through, to it).
        let keyed_ok = |g: &GoRound| -> bool {
            let Some(gs) = g.gate else {
                return false;
            };
            let words = gs.words(facing, g.not_through, g.aside);
            let k = self.gate_keyed_at(a, b, feet, facing, &words);
            if let (Some(t), Some(k)) = (trace.borrow_mut().as_mut(), k.as_ref()) {
                t.push(format!(
                    "keyed {words}: moved {:.0?} end along {:.0} across {:.0} crossed {} reached {} fell {}: {}",
                    k.moved, k.along, k.across, k.crossed, k.reached, k.fell, k.pass
                ));
            }
            k.is_some_and(|k| k.pass)
        };
        if keyed && not_through {
            let g = step(0.0, None, facing, 0.0, 0.0);
            return keyed_ok(&g).then_some(g);
        }
        // The keys walk the legs and end past the line within the gap.
        let walks = |legs: &[(f64, f64, f64)]| -> bool {
            let got = self.keys_walk_from_limit(feet, legs, KEYS_FALL);
            let ok = got.as_ref().is_some_and(|(got, end, fell)| {
                let (ea, ec) = frame(*end);
                fell.is_none()
                    && got
                        .iter()
                        .zip(legs)
                        .take(legs.len() - 1)
                        .all(|(g, l)| *g >= GO_ROUND_KEYS * l.2 - 1e-6)
                    && -s * ec >= r
                    && ea.abs() <= half
            });
            if let (Some(t), Some((g, end, fell))) = (trace.borrow_mut().as_mut(), got) {
                let (ea, ec) = frame(end);
                t.push(format!(
                    "legs {legs:.0?} gained {g:.0?} end along {ea:.0} across {ec:.0} fell {fell:?}: {ok}"
                ));
            }
            ok
        };
        let farthest = GAP_FRONTS.iter().copied().fold(0.0, f64::max);
        // Where the step begins: the feet; else after a back-off with the
        // back key (the post or the leaf the person stands against is in
        // the way of every bearing); else after a first leg away from the
        // gap's line, a turn in eighths and [`GAP_PRE_WALKS`] units (the
        // person stands in the pocket between an open leaf and the fence
        // beside its hinge, the leaf across every way to the gap; since the
        // fifty-eighth round). Each as the walker's own keys walk it.
        let mut starts: Vec<(f64, Option<(f64, f64)>)> =
            GAP_BACKS.iter().map(|b| (*b, None)).collect();
        for c0 in [90.0, -90.0, 135.0, -135.0, 180.0, 45.0, -45.0] {
            let d = rot(f, c0);
            if s * (d[0] * n[0] + d[1] * n[1]) < 0.3 {
                continue;
            }
            for w0 in GAP_PRE_WALKS {
                starts.push((0.0, Some((facing + c0, w0))));
            }
        }
        for (back, pre) in starts {
            let lead = match pre {
                Some((h, w0)) => vec![(h, 1.0, w0)],
                None if back > 0.0 => vec![(facing, -1.0, back)],
                None => Vec::new(),
            };
            let (from, h) = if lead.is_empty() {
                (feet, facing)
            } else {
                let Some((got, end, fell)) = self.keys_walk_from_limit(feet, &lead, KEYS_FALL)
                else {
                    continue;
                };
                if fell.is_some() || got[0] < GO_ROUND_KEYS * lead[0].2 {
                    continue;
                }
                (end, pre.map_or(facing, |p| p.0))
            };
            let fh = [h.to_radians().cos(), h.to_radians().sin()];
            let (along, across) = frame(from);
            let legs = |more: &[(f64, f64, f64)]| {
                let mut v = lead.clone();
                v.extend_from_slice(more);
                v
            };
            // Already in front: the turn through alone.
            if along.abs() <= clear && s * across >= 0.0 && s * across <= r + farthest {
                let c2 = class(rel(pass, h));
                if keyed {
                    let g = step(back, pre, h, 0.0, c2);
                    if keyed_ok(&g) {
                        return Some(g);
                    }
                } else if walks(&legs(&[(h + c2, 1.0, s * across + r + GAP_NEAR_LINE)])) {
                    return Some(step(back, pre, h, 0.0, c2));
                }
            }
            for front in GAP_FRONTS {
                let line = s * (r + front);
                let to = [m[0] + n[0] * line, m[1] + n[1] * line];
                let exact = rel(deg([to[0] - from[0], to[1] - from[1]]), h);
                let mut turns: Vec<f64> = if keyed {
                    vec![0.0, 45.0, -45.0, 90.0, -90.0, 180.0]
                } else {
                    vec![0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0]
                };
                turns.sort_by(|x, y| rel(*x, exact).abs().total_cmp(&rel(*y, exact).abs()));
                for c1 in turns {
                    let d = rot(fh, c1);
                    if let Some(t) = trace.borrow_mut().as_mut() {
                        t.push(format!(
                            "back {back:.0} first {pre:.0?} front {front:.0} turn {c1:.0}"
                        ));
                    }
                    let (du, dn) = (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1]);
                    if dn.abs() < 0.2 {
                        continue;
                    }
                    let t = (line - across) / dn;
                    if t < GAP_WALK_LEAST {
                        continue;
                    }
                    let walk = (t / 10.0).round() * 10.0;
                    let (ea, ec) = (along + walk * du, across + walk * dn);
                    if ea.abs() > clear || s * ec < 0.0 {
                        continue;
                    }
                    let bearing = h + c1;
                    let c2 = class(rel(pass, bearing));
                    if keyed {
                        // The units said are the forward key's: from the
                        // ground's own first, then fewer (a climb the
                        // walker makes by its step carries it farther
                        // than the key's time at the walking speed), then
                        // a few more.
                        let mut units = vec![walk];
                        let mut less = walk - 10.0;
                        while less >= GAP_WALK_LEAST {
                            units.push(less);
                            less -= 10.0;
                        }
                        units.extend([walk + 10.0, walk + 20.0]);
                        for w in units {
                            let g = step(back, pre, bearing, w, c1);
                            if keyed_ok(&g) {
                                return Some(g);
                            }
                        }
                        continue;
                    }
                    let on = s * ec + r + GAP_NEAR_LINE;
                    if walks(&legs(&[(bearing, 1.0, walk), (bearing + c2, 1.0, on)])) {
                        return Some(step(back, pre, bearing, walk, c1));
                    }
                }
            }
        }
        None
    }

    /// A person keying a gate's words as they read them
    /// ([`crate::words::gate_keys`]: `sharp` a quarter turn, `bear` 40
    /// degrees, each walk the forward key held for the time its units take
    /// at the walking speed, `through the gate` the forward key held
    /// [`crate::words::KEYED_THROUGH`] units' time), from the feet facing
    /// `facing` (degrees), the walker's own ticks (measurement, and the
    /// check of `play_door_gap_keyed_v1`); the gap is the open door's whose
    /// part holds the walker (`held`). `None` when the hold is not at an
    /// open gate or the words are not a gate's way.
    pub fn gate_keyed(
        &self,
        held: Option<Held>,
        feet: [f64; 3],
        facing: f64,
        words: &str,
    ) -> Option<GateKeyed> {
        let (_, a, b) = held
            .and_then(|h| h.source)
            .and_then(|s| self.live.open_gap(s))?;
        self.gate_keyed_at(a, b, feet, facing, words)
    }

    /// [`Walker::gate_keyed`] for the gap from `a` to `b`: passes when the
    /// words lead through and the keys cross the gap's line between its
    /// ends from the feet's side while the forward key is held `through
    /// the gate` (not before: a walk that crosses earlier has the person
    /// turn away on the far side, as the 56th G's person did) and end a
    /// radius past it, or when the
    /// words lead only to the gap and the keys come within its width and a
    /// radius and [`GAP_NEAR_LINE`] of its line (or cross it); never with a
    /// fall of more than [`KEYS_FALL`].
    pub fn gate_keyed_at(
        &self,
        a: [f64; 3],
        b: [f64; 3],
        feet: [f64; 3],
        facing: f64,
        words: &str,
    ) -> Option<GateKeyed> {
        let (keys, through) = crate::words::gate_keys(words)?;
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let mut w = c.clone();
        if ground2(c.feet, feet) > 1.0 || (c.feet[2] - feet[2]).abs() > 1.0 {
            w.feet = feet;
            w.velocity = [0.0; 3];
            w.grounded = true;
        }
        let tick = self.opts.settings.tick;
        w.settings.tick = tick;
        let speed = if self.controls.run {
            self.opts.params.run_speed
        } else {
            self.opts.params.walk_speed
        };
        if speed <= 0.0 || tick <= 0.0 {
            return None;
        }
        let world = &self.way_space();
        let run = self.controls.run;
        let mut path = vec![w.feet];
        // The hold each point of the path ends (0: the feet).
        let mut leg_of = vec![0usize];
        let mut through_leg = None;
        let mut moved = Vec::new();
        let mut aloft: Option<f64> = None;
        let mut fell = false;
        let mut h = facing;
        let mut hold = |w: &mut Character, key: f64, h: f64, n: usize, path: &mut Vec<[f64; 3]>| {
            for _ in 0..n {
                let z0 = w.feet[2];
                let st = w.tick(
                    world,
                    fo4_walk::Input {
                        forward: key,
                        right: 0.0,
                        heading: h.to_radians(),
                        run,
                    },
                );
                path.push(w.feet);
                if st.grounded {
                    aloft = None;
                } else if aloft.is_none() {
                    aloft = Some(z0);
                }
                if aloft.is_some_and(|z| z - w.feet[2] > KEYS_FALL) {
                    return true;
                }
            }
            false
        };
        let ticks = |secs: f64| (secs / tick).round().clamp(1.0, 4000.0) as usize;
        for k in keys {
            let (key, n) = match k {
                crate::words::GateKey::Turn(t) => {
                    h += t;
                    continue;
                }
                crate::words::GateKey::Back(u) => (-1.0, ticks(u / speed)),
                crate::words::GateKey::Walk(u) => (1.0, ticks(u / speed)),
                crate::words::GateKey::Through => {
                    through_leg = Some(moved.len() + 1);
                    (1.0, ticks(crate::words::KEYED_THROUGH / speed))
                }
            };
            let from = w.feet;
            let done = hold(&mut w, key, h, n, &mut path);
            leg_of.resize(path.len(), moved.len() + 1);
            moved.push(ground2(from, w.feet));
            if done {
                fell = true;
                break;
            }
        }
        // Come to rest: a walk that ends in the air lands or falls.
        let mut rest = 0;
        while !fell && !w.grounded && rest < KEYS_FALL_SETTLE {
            fell = hold(&mut w, 0.0, h, 1, &mut path);
            rest += 1;
        }
        leg_of.resize(path.len(), moved.len() + 1);
        let u = unit2(a, b)?;
        let n = [-u[1], u[0]];
        let half = ground2(a, b) / 2.0;
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let frame = |p: [f64; 3]| {
            let d = [p[0] - m[0], p[1] - m[1]];
            (d[0] * u[0] + d[1] * u[1], d[0] * n[0] + d[1] * n[1])
        };
        let (_, ac0) = frame(feet);
        let s = if ac0.abs() > 1e-6 { ac0.signum() } else { 1.0 };
        // The holds during which the keys cross the gap's line between its
        // ends from the feet's side.
        let crossings: Vec<usize> = path
            .windows(2)
            .zip(&leg_of[1..])
            .filter(|(p, _)| {
                let ((a0, c0), (a1, c1)) = (frame(p[0]), frame(p[1]));
                if s * c0 > 0.0 && s * c1 <= 0.0 {
                    let t = c0 / (c0 - c1);
                    (a0 + (a1 - a0) * t).abs() <= half
                } else {
                    false
                }
            })
            .map(|(_, l)| *l)
            .collect();
        let crossed = !crossings.is_empty();
        let early = crossings.iter().any(|l| Some(*l) != through_leg);
        let reached = crossed
            || path.iter().any(|p| {
                let (al, ac) = frame(*p);
                al.abs() <= half && ac.abs() <= r + GAP_NEAR_LINE
            });
        let end = w.feet;
        let (along, across) = frame(end);
        // The way round said at a gate (since the sixtieth round): each
        // walk keyed gains most of its units (not held at the leaf).
        let round = crate::words::round_keys(words).map(|k| {
            k.iter()
                .filter_map(|g| match g {
                    crate::words::GateKey::Walk(u) | crate::words::GateKey::Back(u) => Some(*u),
                    _ => None,
                })
                .zip(&moved)
                .all(|(u, m)| *m >= GO_ROUND_KEYS * u)
                && moved.len()
                    == k.iter()
                        .filter(|g| !matches!(g, crate::words::GateKey::Turn(_)))
                        .count()
        });
        let pass = !fell
            && if let Some(r) = round {
                r
            } else if through {
                crossed && !early && -s * across >= r
            } else {
                reached
            };
        Some(GateKeyed {
            pass,
            through,
            crossed,
            early,
            reached,
            fell,
            end,
            along,
            across,
            moved,
        })
    }

    /// Measurement only: what [`Walker::gap_bearing`] tried for the hold
    /// `held` from the feet facing `forward` (each turn and walk, what the
    /// keys gained and where they ended in the gap's frame), the switch
    /// aside; empty when the hold is not at an open gap.
    pub fn gap_bearing_trace(
        &self,
        held: Option<Held>,
        feet: [f64; 3],
        forward: [f64; 2],
    ) -> Vec<String> {
        let Some((_, a, b)) = held
            .and_then(|h| h.source)
            .and_then(|s| self.live.open_gap(s))
        else {
            return Vec::new();
        };
        let l = forward[0].hypot(forward[1]);
        if l <= 1e-9 {
            return Vec::new();
        }
        let t = std::cell::RefCell::new(Some(Vec::new()));
        let _ = self.gap_bearing(feet, [forward[0] / l, forward[1] / l], a, b, None, &t);
        t.into_inner().unwrap_or_default()
    }

    /// `play_door_shut_open_said_v1` (`--play-door-shut-open`, since the
    /// fifty-eighth round): the walker held by a part of a door held shut
    /// by its leaf as stored ([`crate::live::Live::shut_gap`]) whose
    /// activation by the person opens it ([`Walker::door_opens`]), the
    /// feet within the gate's frame (as `play_door_gap_open_leaf_v1`'s
    /// reach: within twice the gap's width and a radius and
    /// [`GAP_NEAR_LINE`] of its line, within [`GAP_NEAR_LINE`] past its
    /// ends), from either side and whatever the facing: told to open it
    /// ([`GATE_OPEN`]), and that the objective aid's way does not go
    /// through it when the way from the feet does not cross its line. The
    /// 55th G's person closed each gate, walked into it with `E open Gate`
    /// on the screen and read a way round (`go round: next turn 631 units
    /// behind you`, `go round on the left, then next turn 741 units
    /// ahead`).
    fn shut_gate(
        &self,
        source: u32,
        feet: [f64; 3],
        forward: [f64; 2],
        way: Option<&[[f64; 3]]>,
    ) -> Option<GoRound> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let (k, a, b) = self.live.shut_gap(source)?;
        if !self.door_opens(&k) {
            return None;
        }
        let u = unit2(a, b)?;
        let n = [-u[1], u[0]];
        let half = ground2(a, b) / 2.0;
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, feet[2]];
        let d = [feet[0] - m[0], feet[1] - m[1]];
        let along = d[0] * u[0] + d[1] * u[1];
        let across = d[0] * n[0] + d[1] * n[1];
        if across.abs() > 2.0 * half + r + GAP_NEAR_LINE || along.abs() > half + GAP_NEAR_LINE {
            return None;
        }
        let l = forward[0].hypot(forward[1]);
        let facing = if l > 1e-9 {
            forward[1].atan2(forward[0]).to_degrees()
        } else {
            0.0
        };
        let middle = (m[1] - feet[1]).atan2(m[0] - feet[0]).to_degrees();
        Some(GoRound {
            back: 0.0,
            left: None,
            turn: 0.0,
            aside: (ground2(feet, m) / 10.0).ceil() * 10.0,
            not_through: !way_crosses(way, feet, a, b),
            gate: Some(GateStep {
                back: 0.0,
                pre: None,
                bearing: facing,
                walk: 0.0,
                through: facing,
                middle,
                open: true,
                from: facing,
                keyed: false,
                aim: self.gate_aim(&k),
            }),
        })
    }

    /// [`GateStep::aim`]: when the activation ray from the eye as it
    /// looks now (heading and pitch, within the reach `--play-reach`
    /// gives) meets no part of door `k`, the least turn left or right
    /// (whole degrees, up to [`GATE_AIM_MOST`]; the left one first of
    /// equal turns) whose ray at the same pitch meets it. The 57th G's
    /// person was held at the blue gate shut, told to press E, and the
    /// ray from where the person looked passed through the gate between
    /// its parts (no turn from 17 degrees right to 1 degree left of that
    /// facing met it); 2 degrees left did. A viewer policy of the line's
    /// words; reading only.
    pub fn gate_aim(&self, k: &FormKey) -> Option<f64> {
        let reach = self.opts.reach.filter(|r| *r > 0.0)?;
        let k = norm(k);
        let (h, p) = self.looking();
        let meets = |turn: f64| {
            self.ray_toward(h + turn, p, reach)
                .and_then(|r| r.2)
                .and_then(|hit| hit.reference)
                .is_some_and(|r| norm(&r) == k)
        };
        if meets(0.0) {
            return None;
        }
        (1..=GATE_AIM_MOST)
            .flat_map(|d| [f64::from(d), -f64::from(d)])
            .find(|t| meets(*t))
    }

    /// Whether the person's activation opens door `k` now: its leaf as
    /// stored holds the walker ([`crate::live::Live::holding`]) and either
    /// the person closed it under `play_door_activation_toggles_v1` (and
    /// its activation is not one the run last blocked under
    /// `play_door_toggle_blocked_unchanged_v1`) or the person's activation
    /// of it gives the run an open (`--play-activate-opens`) and the run
    /// did not last block it ([`door_toggle`], [`door_blocked`]). Reading
    /// only.
    pub fn door_opens(&self, k: &FormKey) -> bool {
        let k = norm(k);
        if !self.live.holding().contains(&k) {
            return false;
        }
        let state = self.state.doors.get(&k);
        let blocked = door_blocked(state);
        let toggled = self.toggles()
            && state.is_some_and(|d| d.person_closed)
            && !(self.opts.door_toggle_blocked && blocked);
        toggled || (self.opens.contains(&k) && !blocked)
    }

    /// `play_turn_passed_cut_v1` (`--play-turn-passed`): the way `points`
    /// cut at a next turn the person walked past
    /// ([`crate::route::passed_turn_cut`]: behind the facing `heading`
    /// within [`crate::route::PASSED_NEAR`] of the feet), when a copy of
    /// the walker walks the cut way from the feet to its next turn
    /// ([`Walker::walks_path_from`]: walls, steps and drops as the walker
    /// meets them); `None` with the switch off or otherwise. Reading only.
    pub fn cut_passed_turn(
        &self,
        points: &[[f64; 3]],
        feet: [f64; 3],
        heading: f64,
    ) -> Option<Vec<[f64; 3]>> {
        if !self.opts.turn_passed {
            return None;
        }
        let cut = crate::route::passed_turn_cut(points, feet, heading)?;
        let n = crate::route::next_turn(&cut, feet)?;
        let k = cut.iter().position(|p| *p == n.at)?;
        (self.walks_path_from(feet, &cut[1..=k]) == Some(true)).then_some(cut)
    }

    /// `play_door_gap_aside_v1`: each leg of `points` that crosses the
    /// line of a door's open gap ([`crate::live::Live::open_gaps`]) between
    /// its ends goes through the gap's middle (a corner put there).
    pub fn way_through_gaps(&self, points: &mut Vec<[f64; 3]>) -> usize {
        if !self.opts.door_gap {
            return 0;
        }
        let gaps = self.live.open_gaps();
        let mut put = 0;
        let mut i = 0;
        while i + 1 < points.len() {
            let (p, q) = (points[i], points[i + 1]);
            let mut at = None;
            for (_, a, b) in &gaps {
                if let Some(m) = gap_crossing(p, q, *a, *b) {
                    at = Some(m);
                    break;
                }
            }
            match at {
                Some(m) if ground2(m, p) > 1.0 && ground2(m, q) > 1.0 => {
                    points.insert(i + 1, m);
                    put += 1;
                    i += 2;
                }
                _ => i += 1,
            }
        }
        put
    }

    #[allow(clippy::too_many_arguments)]
    fn go_round_falls(
        &self,
        held: Option<Held>,
        feet: [f64; 3],
        forward: [f64; 2],
        prefer: Option<bool>,
        way: Option<&[[f64; 3]]>,
        no_back: bool,
        fall: f64,
    ) -> Option<GoRound> {
        // The walks at once never wait.
        self.go_round_falls_in(
            &mut round::AtOnce,
            held,
            feet,
            forward,
            prefer,
            way,
            no_back,
            fall,
        )
        .unwrap_or(None)
    }

    /// [`Walker::go_round_falls`] with its walks asked of `probes` (since
    /// W2d: at once, or walked a few ticks a slice and kept,
    /// [`round::GoRoundSearch`]); `Err` while a walk goes on. The same
    /// walks in the same order either way, so the same answer.
    #[allow(clippy::too_many_arguments)]
    fn go_round_falls_in(
        &self,
        probes: &mut dyn round::Probes,
        held: Option<Held>,
        feet: [f64; 3],
        forward: [f64; 2],
        prefer: Option<bool>,
        way: Option<&[[f64; 3]]>,
        no_back: bool,
        fall: f64,
    ) -> Result<Option<GoRound>, round::Pending> {
        let Some(c) = probes.character(self) else {
            return Ok(None);
        };
        let (c_feet, r) = (c.feet, c.params.radius);
        let l = forward[0].hypot(forward[1]);
        if l <= 1e-9 {
            return Ok(None);
        }
        let f = [forward[0] / l, forward[1] / l];
        let order = match prefer {
            Some(false) => [false, true],
            _ => [true, false],
        };
        let deg = |d: [f64; 2]| d[1].atan2(d[0]).to_degrees();
        let facing = deg(f);
        // The person's keys from `feet` (the walker's own state when they
        // are its feet).
        // Since the forty-eighth round a move whose keys fall
        // ([`KEYS_FALL`]) is no answer.
        let keys = |probes: &mut dyn round::Probes,
                    legs: &[(f64, f64, f64)]|
         -> Result<bool, round::Pending> {
            Ok(probes
                .keys(self, feet, legs, fall)?
                .is_some_and(|(got, _, fell)| {
                    fell.is_none()
                        && got
                            .iter()
                            .zip(legs)
                            .all(|(g, l)| *g >= GO_ROUND_KEYS * l.2 - 1e-6)
                }))
        };
        // Held from behind: no back-off at all.
        let behind = held.and_then(|h| h.toward).is_some_and(|t| {
            ground2(c_feet, feet) <= HELD_PROGRESS
                && t[0] * f[0] + t[1] * f[1] < GO_ROUND_BEHIND.to_radians().cos()
        });
        let may_back = !no_back && !behind;
        // How far the back key walks from the feet.
        let swept = if may_back {
            probes
                .keys(self, feet, &[(facing, -1.0, GO_ROUND_BACK_MOST)], fall)?
                .map_or(0.0, |(g, _, _)| g[0])
        } else {
            0.0
        };
        for back in GO_ROUND_BACK {
            if back > 0.0 && (back > swept || !may_back) {
                // No step back that far: no farther distance either.
                break;
            }
            let start = [feet[0] - f[0] * back, feet[1] - f[1] * back, feet[2]];
            if back > 0.0 && probes.path(self, feet, &[start], fall)? != Some(true) {
                break;
            }
            for o in GO_ROUND_ASIDE {
                for left in order {
                    // Left of the facing is a quarter turn counter-clockwise.
                    let s = if left { [-f[1], f[0]] } else { [f[1], -f[0]] };
                    let p1 = [start[0] + s[0] * o, start[1] + s[1] * o, start[2]];
                    let on = back + GO_ROUND_ON + r;
                    let p2 = [p1[0] + f[0] * on, p1[1] + f[1] * on, p1[2]];
                    let passes = match way.filter(|w| w.len() >= 2) {
                        Some(w) => {
                            let p3 = point_along(w, feet, GO_ROUND_ON + r + 2.0 * o);
                            probes.path(self, start, &[p1, p2, p3], fall)?
                        }
                        None => probes.path(self, start, &[p1, p2], fall)?,
                    };
                    if passes != Some(true) {
                        continue;
                    }
                    // The whole stated move by the keys.
                    let mut legs = Vec::with_capacity(3);
                    if back > 0.0 {
                        legs.push((facing, -1.0, back));
                    }
                    legs.push((deg(s), 1.0, o));
                    legs.push((facing, 1.0, GO_ROUND_ON));
                    if keys(probes, &legs)? {
                        return Ok(Some(GoRound {
                            back,
                            left: Some(left),
                            turn: 0.0,
                            aside: 0.0,
                            not_through: false,
                            gate: None,
                        }));
                    }
                }
            }
        }
        // No side: a back-off said alone is what the back key walks, when
        // that is worth saying.
        if may_back && swept >= GO_ROUND_BACK_LEAST {
            return Ok(Some(GoRound {
                back: (swept.min(GO_ROUND_BACK_MOST) / 10.0).floor() * 10.0,
                left: None,
                turn: 0.0,
                aside: 0.0,
                not_through: false,
                gate: None,
            }));
        }
        // The way out: the smallest turn from the facing after which a
        // straight walk of [`GO_ROUND_ON`] gets out (since the forty-sixth
        // round), the keys walking it too.
        for deg_out in GO_ROUND_OUT {
            for sign in if order[0] { [1.0, -1.0] } else { [-1.0, 1.0] } {
                let (sn, cs) = (deg_out * sign).to_radians().sin_cos();
                let d = [f[0] * cs - f[1] * sn, f[0] * sn + f[1] * cs];
                let on = GO_ROUND_ON + r;
                let to = [feet[0] + d[0] * on, feet[1] + d[1] * on, feet[2]];
                if probes.path(self, feet, &[to], fall)? == Some(true)
                    && keys(probes, &[(facing + deg_out * sign, 1.0, GO_ROUND_ON)])?
                {
                    return Ok(Some(GoRound {
                        back: 0.0,
                        left: None,
                        turn: deg_out * sign,
                        aside: 0.0,
                        not_through: false,
                        gate: None,
                    }));
                }
            }
        }
        // Nothing the copy walks: the turn the keys walk farthest, when
        // that is at least the shortest useful step.
        let mut best = (0.0f64, 0.0f64);
        for deg_out in GO_ROUND_OUT {
            for sign in [1.0, -1.0] {
                let got = probes
                    .keys(
                        self,
                        feet,
                        &[(facing + deg_out * sign, 1.0, GO_ROUND_ON)],
                        fall,
                    )?
                    .filter(|(_, _, fell)| fell.is_none())
                    .map_or(0.0, |(g, _, _)| g[0]);
                if got > best.0 + 1e-6 {
                    best = (got, deg_out * sign);
                }
            }
        }
        Ok((best.0 >= GO_ROUND_BACK_LEAST).then_some(GoRound {
            back: 0.0,
            left: None,
            turn: best.1,
            aside: 0.0,
            not_through: false,
            gate: None,
        }))
    }

    /// [`Walker::keys_walk`] from `feet`: the walker as it stands when they
    /// are its feet, else a copy set down there at rest on the ground.
    pub fn keys_walk_from(
        &self,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
    ) -> Option<(Vec<f64>, [f64; 3])> {
        self.keys_walk_from_falls(feet, legs)
            .map(|(g, f, _)| (g, f))
    }

    /// [`Walker::keys_walk_from`] with the leg whose walk fell
    /// ([`KEYS_FALL`]; since the forty-eighth round).
    pub fn keys_walk_from_falls(
        &self,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
    ) -> Option<(Vec<f64>, [f64; 3], Option<usize>)> {
        self.keys_walk_from_limit(feet, legs, KEYS_FALL)
    }

    fn keys_walk_from_limit(
        &self,
        feet: [f64; 3],
        legs: &[(f64, f64, f64)],
        fall: f64,
    ) -> Option<(Vec<f64>, [f64; 3], Option<usize>)> {
        let c = self.character.as_ref()?;
        let mut w = c.clone();
        if ground2(c.feet, feet) > 1.0 || (c.feet[2] - feet[2]).abs() > 1.0 {
            w.feet = feet;
            w.velocity = [0.0; 3];
            w.grounded = true;
        }
        Some(self.keys_walk_fall_limit(w, legs, fall))
    }

    /// The side a walker steering along the way past a held place slides
    /// by it on (a viewer's policy since the forty-fourth round): a copy
    /// set down a radius before the place, steered each tick toward the
    /// way's point [`ROOM_PAST`] units past it ([`Walker::trace_leg`]),
    /// that gets there within [`ROOM_SLIDE`] units of the leg's line, with
    /// no drop of more than its height, passed the place on the side its
    /// feet stood when they crossed the place's line across the leg. The
    /// way's check refuses a leg slid off by more than a radius
    /// ([`CHECK_SLIDE_RADII`]); a person following the way slides past a
    /// thin post the same way (the 42nd L walked through the fence's torn
    /// opening, past the post the check slid off, while the line said the
    /// hold with no side). `None` when it does not get there, strays, or
    /// passes straight through.
    pub fn room_by_slide(&self, points: &[[f64; 3]], at: [f64; 3]) -> Option<Room> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let (back, _) = self.room_plans(points, at, None)?;
        let d = [at[0] - back[0], at[1] - back[1]];
        let l = d[0].hypot(d[1]);
        if l <= 1e-9 {
            return None;
        }
        let d = [d[0] / l, d[1] / l];
        let to = point_along(points, back, r + ROOM_PAST);
        let ground = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let dist = ground(back, to);
        if dist <= r {
            return None;
        }
        let ticks = (dist / (0.5 * r)).ceil() as usize * 3 + 20;
        let low = back[2].min(to[2]) - c.params.height;
        let mut crossed = None;
        for (f, _, _) in self.trace_leg(back, to, ticks)? {
            let v = [f[0] - back[0], f[1] - back[1]];
            // Left of the leg's direction is positive.
            let off = d[0] * v[1] - d[1] * v[0];
            if off.abs() > ROOM_SLIDE || f[2] < low {
                return None;
            }
            if crossed.is_none() && d[0] * v[0] + d[1] * v[1] >= r {
                crossed = Some(off);
            }
            if ground(f, to) <= 0.5 * r {
                return match crossed {
                    Some(o) if o >= ROOM_SLIDE_SIDE => Some(Room::Left),
                    Some(o) if o <= -ROOM_SLIDE_SIDE => Some(Room::Right),
                    _ => None,
                };
            }
        }
        None
    }

    /// The walks round a held place [`Walker::room_beside`] tries, in
    /// order: where they start and, for each, its side and the three
    /// points it walks to. `None` before the walker stands or for a way of
    /// no leg.
    pub fn room_plans(
        &self,
        points: &[[f64; 3]],
        at: [f64; 3],
        first: Option<Room>,
    ) -> Option<RoomPlans> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        // The way's leg nearest the held place, as a unit direction.
        let mut best = (f64::INFINITY, [0.0, 0.0]);
        for w in points.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if len2 <= 1e-9 {
                continue;
            }
            let u = (((at[0] - w[0][0]) * d[0] + (at[1] - w[0][1]) * d[1]) / len2).clamp(0.0, 1.0);
            let dist = (at[0] - w[0][0] - d[0] * u).hypot(at[1] - w[0][1] - d[1] * u);
            if dist < best.0 {
                let l = len2.sqrt();
                best = (dist, [d[0] / l, d[1] / l]);
            }
        }
        let d = best.1;
        if !best.0.is_finite() {
            return None;
        }
        let back = [at[0] - d[0] * r, at[1] - d[1] * r, at[2]];
        let order = match first {
            Some(Room::Right) => [Room::Right, Room::Left],
            _ => [Room::Left, Room::Right],
        };
        let side_of = |side: Room| match side {
            // Left of the leg's direction is the direction turned a
            // quarter counter-clockwise.
            Room::Left => [-d[1], d[0]],
            _ => [d[1], -d[0]],
        };
        let mut plans = Vec::new();
        for side in order {
            let s = side_of(side);
            for o in ROOM_ASIDE {
                let p1 = [back[0] + s[0] * o, back[1] + s[1] * o, back[2]];
                let on = ROOM_PAST + o;
                let p2 = [p1[0] + d[0] * on, p1[1] + d[1] * on, p1[2]];
                let p3 = point_along(points, back, ROOM_PAST + 2.0 * o);
                plans.push((side, [p1, p2, p3]));
            }
        }
        Some((back, plans))
    }

    /// [`Walker::room_plans`] begun further back (since the forty-fourth
    /// round): from the way's leg [`ROOM_BACK`] units before the held place
    /// (no further back than the walker's feet, no nearer than a radius),
    /// the step aside taken there and the walk past as long again. The 42nd
    /// L's copy slid off a thin post beside a fence; a step aside from
    /// against the post met the post or the fence, both sides, and the line
    /// said `held 78 units ahead` with no side while the ground beside the
    /// post lay open to a person stepping aside before it.
    pub fn room_plans_back(
        &self,
        points: &[[f64; 3]],
        at: [f64; 3],
        first: Option<Room>,
    ) -> Option<RoomPlans> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let (near, plans) = self.room_plans(points, at, first)?;
        let d = [at[0] - near[0], at[1] - near[1]];
        let l = d[0].hypot(d[1]);
        if l <= 1e-9 {
            return None;
        }
        let d = [d[0] / l, d[1] / l];
        let feet = c.feet;
        let k = ROOM_BACK
            .min((at[0] - feet[0]).hypot(at[1] - feet[1]))
            .max(r);
        if k <= r + 1e-6 {
            return None;
        }
        let start = [at[0] - d[0] * k, at[1] - d[1] * k, at[2]];
        let out = plans
            .into_iter()
            .map(|(side, [p1, _, _])| {
                // The same side and step as the plan from near the place.
                let s = [p1[0] - near[0], p1[1] - near[1]];
                let o = s[0].hypot(s[1]);
                let q1 = [start[0] + s[0], start[1] + s[1], start[2]];
                let on = k + ROOM_PAST + o;
                let q2 = [q1[0] + d[0] * on, q1[1] + d[1] * on, q1[2]];
                let q3 = point_along(points, start, k + ROOM_PAST + 2.0 * o);
                (side, [q1, q2, q3])
            })
            .collect();
        Some((start, out))
    }

    /// The horizontal push away from the steep solids (walls, posts, not
    /// floors) that come within `clear` units of a walker standing with
    /// its feet at `p` (its capsule above the step height, widened by
    /// `clear`), summed over them; `None` when none does or before the
    /// walker stands.
    pub fn crowded(&self, p: [f64; 3], clear: f64) -> Option<[f64; 2]> {
        let c = self.character.as_ref()?;
        let r = c.params.radius;
        let lo = p[2] + c.params.step_height + r;
        let hi = (p[2] + c.params.height - r).max(lo);
        let (mut scratch, mut out) = (Vec::new(), Vec::new());
        fo4_walk::Space::contacts(
            &self.way_space(),
            [[p[0], p[1], lo], [p[0], p[1], hi]],
            r + clear,
            0.0,
            &mut scratch,
            &mut out,
        );
        let mut push = [0.0, 0.0];
        let mut any = false;
        for k in &out {
            if k.normal[2].abs() > 0.7 || k.depth <= 0.0 {
                continue;
            }
            let h = k.normal[0].hypot(k.normal[1]);
            if h > 1e-6 {
                push[0] += k.normal[0] / h * k.depth;
                push[1] += k.normal[1] / h * k.depth;
                any = true;
            }
        }
        any.then_some(push)
    }

    /// The way's corners kept a walker's width clear of solids where the
    /// walking world allows and its loops cut (a viewer's policy, before
    /// [`Walker::check_way`]): a corner (not the ends) the walking world
    /// has loaded with a steep solid within [`CORNER_CLEAR_RADII`] radii of
    /// a walker standing there is moved off along the solids' push, in
    /// steps of [`CORNER_STEP`] up to [`CORNER_MOVE_MOST`], to the first
    /// clear place; one with none is left (counted crowded). Then the
    /// stretches after which the way returns near a place it passed are cut
    /// ([`cut_loops`]).
    pub fn settle_way(&self, points: &mut Vec<[f64; 3]>) -> Settled {
        let mut out = Settled {
            loops: cut_loops(points),
            ..Settled::default()
        };
        // `play_door_gap_aside_v1`: through an open gap's middle.
        self.way_through_gaps(points);
        let Some(c) = self.character.as_ref() else {
            return out;
        };
        let clear = CORNER_CLEAR_RADII * c.params.radius;
        let n = points.len();
        for corner in points.iter_mut().take(n.saturating_sub(1)).skip(1) {
            let p = *corner;
            if !self.loaded_at(p) {
                continue;
            }
            let Some(push) = self.crowded(p, clear) else {
                continue;
            };
            let len = push[0].hypot(push[1]);
            if len <= 1e-9 {
                out.crowded += 1;
                continue;
            }
            let dir = [push[0] / len, push[1] / len];
            let mut moved = None;
            let mut d = CORNER_STEP;
            while d <= CORNER_MOVE_MOST + 1e-9 {
                let q = [p[0] + dir[0] * d, p[1] + dir[1] * d, p[2]];
                if self.crowded(q, clear).is_none() {
                    moved = Some(q);
                    break;
                }
                d += CORNER_STEP;
            }
            match moved {
                Some(q) => {
                    *corner = q;
                    out.moved += 1;
                }
                None => out.crowded += 1,
            }
        }
        // Since the forty-ninth round: a corner with a drop beside it is
        // moved off the drop.
        for i in 1..n.saturating_sub(1) {
            let p = points[i];
            if !self.loaded_at(p) {
                continue;
            }
            let along = [
                unit2(p, points[i + 1]).unwrap_or([0.0; 2]),
                unit2(p, points[i - 1]).unwrap_or([0.0; 2]),
            ];
            if let Some(q) = self.off_drop(p, along, clear) {
                points[i] = q;
                out.moved += 1;
            }
        }
        out
    }

    /// Where a leg from `a` to `b` is bent off a solid it brushes (since
    /// the fifty-second round, a viewer's policy, for the check of the
    /// way's first leg, [`Walker::check_way_more`]): the place along the leg
    /// ([`LEG_STEP`] apart, [`LEG_END_KEPT`] from its ends) where a walker
    /// standing on it touches a steep solid deepest (`Walker::crowded` with
    /// no room added), moved off across the leg along the solids' push, in
    /// steps of [`CORNER_STEP`] up to [`CORNER_MOVE_MOST`], to the first
    /// place with a radius of room (else the first one touching nothing) on
    /// the leg's ground (within [`NARROW_DROP`] of its height). `None` when
    /// the leg touches nothing, meets a solid head on (no push across it)
    /// or no such place is found.
    pub fn bend_point(&self, a: [f64; 3], b: [f64; 3]) -> Option<[f64; 3]> {
        let r = self.character.as_ref()?.params.radius;
        let ground = |q: [f64; 3]| self.ground_below_way([q[0], q[1], q[2] + NARROW_SIDE_FROM]);
        let len = ground2(a, b);
        let t = unit2(a, b)?;
        if len <= 2.0 * LEG_END_KEPT {
            return None;
        }
        // The deepest touch along the leg, its push across it.
        let mut best: Option<([f64; 3], [f64; 2], f64)> = None;
        let mut u = LEG_END_KEPT;
        while u <= len - LEG_END_KEPT {
            let f = u / len;
            let p = [
                a[0] + (b[0] - a[0]) * f,
                a[1] + (b[1] - a[1]) * f,
                a[2] + (b[2] - a[2]) * f,
            ];
            if !self.loaded_at(p) {
                break;
            }
            if let Some(push) = self.crowded(p, 0.0) {
                let along = push[0] * t[0] + push[1] * t[1];
                let across = [push[0] - along * t[0], push[1] - along * t[1]];
                let depth = across[0].hypot(across[1]);
                if depth > 1e-6 && best.is_none_or(|x| depth > x.2) {
                    best = Some((p, [across[0] / depth, across[1] / depth], depth));
                }
            }
            u += LEG_STEP;
        }
        let (p, dir, _) = best?;
        let (h, _) = ground(p)?;
        let mut first = None;
        let mut d = CORNER_STEP;
        while d <= CORNER_MOVE_MOST + 1e-9 {
            let q = [p[0] + dir[0] * d, p[1] + dir[1] * d, p[2]];
            if let Some((hq, _)) = ground(q) {
                if (hq - h).abs() <= NARROW_DROP {
                    let q = [q[0], q[1], p[2] + (hq - h)];
                    if self.crowded(q, 0.0).is_none() {
                        first = first.or(Some(q));
                        if self.crowded(q, r).is_none() {
                            return Some(q);
                        }
                    }
                }
            }
            d += CORNER_STEP;
        }
        first
    }

    /// Where a corner of the way at `p` stands off a drop beside it (a
    /// viewer's policy since the forty-ninth round: the sloppy person led
    /// over the large wooden deck walked a turn's distance and some more
    /// and stepped off the deck's broken end beside the corner): a drop
    /// (`Walker::side_drops`) within [`CORNER_DROP_CLEAR`] in one of eight
    /// directions not within 60 degrees of the way's legs from the corner
    /// (`along`: a way that goes down a drop keeps its corner at the top)
    /// moves the corner away from the drops, in steps of [`CORNER_STEP`] up
    /// to [`CORNER_MOVE_MOST`], to the first place on the corner's ground
    /// (within [`NARROW_DROP`] of its height) with no such drop and no
    /// solid within `clear`; `None` when none is beside it or none is
    /// found.
    fn off_drop(&self, p: [f64; 3], along: [[f64; 2]; 2], clear: f64) -> Option<[f64; 3]> {
        let ground = |q: [f64; 3]| self.ground_below_way([q[0], q[1], q[2] + NARROW_SIDE_FROM]);
        let (h, _) = ground(p)?;
        let dirs: Vec<[f64; 2]> = (0..8)
            .map(|k| {
                let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                [a.cos(), a.sin()]
            })
            .filter(|d| {
                along
                    .iter()
                    .all(|l| d[0] * l[0] + d[1] * l[1] < 60.0_f64.to_radians().cos())
            })
            .collect();
        let drops = |q: [f64; 3], hq: f64| -> [f64; 2] {
            let mut push = [0.0, 0.0];
            for d in &dirs {
                let mut o = CORNER_STEP * 2.0;
                while o <= CORNER_DROP_CLEAR + 1e-9 {
                    let x = [q[0] + d[0] * o, q[1] + d[1] * o, hq + NARROW_SIDE_FROM];
                    if self.side_drops(x, hq) {
                        push[0] -= d[0];
                        push[1] -= d[1];
                        break;
                    }
                    o += CORNER_STEP * 2.0;
                }
            }
            push
        };
        let push = drops(p, h);
        let len = push[0].hypot(push[1]);
        if len <= 1e-9 {
            return None;
        }
        let dir = [push[0] / len, push[1] / len];
        let mut d = CORNER_STEP;
        while d <= CORNER_MOVE_MOST + 1e-9 {
            let q = [p[0] + dir[0] * d, p[1] + dir[1] * d, p[2]];
            if let Some((hq, _)) = ground(q) {
                if (hq - h).abs() <= NARROW_DROP
                    && drops(q, hq) == [0.0, 0.0]
                    && self.crowded(q, clear).is_none()
                {
                    return Some([q[0], q[1], p[2] + (hq - h)]);
                }
            }
            d += CORNER_STEP;
        }
        None
    }

    /// How many units of `points` (from the leg nearest the feet on, as far
    /// as the walking world is loaded and at most `most`) run with a steep
    /// solid within one radius of a walker standing on them, sampled every
    /// [`CORNER_STEP`] units; and the units sampled. Measurement only.
    pub fn crowded_units(&self, points: &[[f64; 3]], most: f64) -> (f64, f64) {
        let Some(c) = self.character.as_ref() else {
            return (0.0, 0.0);
        };
        let r = c.params.radius;
        let (mut near, mut all) = (0.0, 0.0);
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let steps = (len / CORNER_STEP).ceil().max(1.0) as usize;
            for k in 0..steps {
                if all >= most {
                    return (near, all);
                }
                let u = (k as f64 + 0.5) / steps as f64;
                let p = [
                    a[0] + (b[0] - a[0]) * u,
                    a[1] + (b[1] - a[1]) * u,
                    a[2] + (b[2] - a[2]) * u,
                ];
                if !self.loaded_at(p) {
                    return (near, all);
                }
                let each = len / steps as f64;
                all += each;
                if self.crowded(p, r).is_some() {
                    near += each;
                }
            }
        }
        (near, all)
    }

    /// The walker's feet, its space and its present second (`None` before
    /// the first slice placed it).
    pub fn place(&self) -> Option<([f64; 3], FormKey, f64)> {
        Some((self.character.as_ref()?.feet, self.space.clone()?, self.t))
    }

    /// Adds a command to the input at its second (not before the walker's
    /// present one), after the commands already due then: for a driver
    /// that steers the walker as it goes (a measurement's autopilot; the
    /// person's own commands come through [`Walker::with_arrivals`]).
    pub fn push_command(&mut self, e: crate::input::Event) {
        let e = crate::input::Event {
            t: e.t.max(self.t),
            ..e
        };
        let events = &mut self.script.events;
        let at = self.next_event
            + events[self.next_event.min(events.len())..].partition_point(|x| x.t <= e.t);
        events.insert(at.min(events.len()), e);
    }

    /// Whether the walking world is loaded at `p`: inside an interior's
    /// world, or in one of the grid squares whose terrain an exterior
    /// build loaded.
    pub fn loaded_at(&self, p: [f64; 3]) -> bool {
        match &self.land {
            Some(squares) => squares.contains(&crate::world::square(p)),
            None => true,
        }
    }

    /// Whether the collision that holds the walker in its last hold stands
    /// fixed in the walking world (the world as built, or the collision
    /// the run enabled where it was stored) rather than on a piece that
    /// moves (a named platform's part, a reference the run moved); `None`
    /// when no source is known. For a viewer's kind word only.
    pub fn held_fixed(&self) -> Option<bool> {
        let (k, _) = self.live.space().source(self.held?.source?)?;
        Some(*k == crate::live::BASE || *k == crate::live::DORMANT)
    }

    /// The named platforms' moving parts where their collision stands
    /// (`--play-elevator`; empty before the first slice builds them), for a
    /// window to draw them there: per named reference, its model, the
    /// nodes the parts are read by and each part's rigid motion
    /// ([`crate::elevator::Platform`]). Reading them changes nothing.
    /// Each part says whether the walker stands on it now
    /// ([`crate::elevator::PartMotion::carries`]).
    ///
    /// Each is marked [`crate::elevator::Platform::after_activation`] when
    /// the run last started a sequence on it at or after an activation of
    /// a reference by the walker, no change of space between (the first
    /// such activation is kept, so pressing E again while it moves does
    /// not unmark it).
    pub fn platforms(&self) -> Vec<crate::elevator::Platform> {
        let ground = self.character.as_ref().and_then(|c| {
            let g = c.ground.filter(|_| c.grounded)?;
            self.live.space().source(g.source).map(|(k, _)| *k)
        });
        self.elevators
            .iter()
            .map(|e| {
                let mut p = e.platform_carrying(ground);
                p.after_activation =
                    matches!((p.started, self.activated), (Some(s), Some(a)) if s >= a);
                p
            })
            .collect()
    }

    /// Places the walker at the run's first point, settled on the ground.
    fn start(&mut self, now: f64, first: Option<&Point>) -> Result<Vec<Point>, String> {
        let first = first.ok_or("PlayNoTrack")?.clone();
        let mut c = Character::new(self.opts.params, self.opts.settings, first.pos)
            .map_err(|e| e.to_string())?;
        let ticks = c.settle(self.live.space(), self.opts.settle_ticks);
        c.ticks = 0;
        self.t = now;
        self.space = Some(first.space.clone());
        let mut log = self.log.borrow_mut();
        log.start = Some((first.clone(), c.feet, ticks));
        log.rules.insert(crate::rules::PLAYER_FEET);
        log.rules.insert(crate::rules::RUN_CLOCK);
        drop(log);
        let mut out = Vec::new();
        let p = Point {
            t: self.t,
            space: first.space.clone(),
            pos: c.feet,
            facing: None,
        };
        if p.pos != first.pos {
            out.push(p.clone());
        }
        self.last = Some(p);
        self.character = Some(c);
        Ok(out)
    }

    /// The references whose caller's timed activation the walker's
    /// activation stands for (`--play-activate-person`), normalised.
    pub fn persons(&self) -> &[FormKey] {
        &self.persons
    }

    /// Whether the straight segment from `from` to `to` meets no collision
    /// primitive of the walking world as the walker stands in it now (the
    /// sources shown, the references the run made absent passed through;
    /// terrain stops it). `None` before the walker has a world. Reads only;
    /// the window's cue asks it (viewer policy).
    pub fn clear_line(&self, from: [f64; 3], to: [f64; 3]) -> Option<bool> {
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 1e-6 {
            return Some(true);
        }
        let live = &self.live;
        let vis = &self.visibility;
        let hit = if live.follows() {
            live.pick(None, from, d, len, &|k| {
                live.decision(k) == Some(Decision::Absent)
            })
        } else {
            pick::met(
                live.base()?,
                live.base_refs(),
                None,
                from,
                d,
                len,
                &|_| true,
                &|k| vis.disabled(k),
                false,
            )
            .map(|(h, _)| h)
        };
        Some(hit.is_none())
    }

    /// Whether the walker's character, from where it stands now, walks the
    /// straight line on the ground to `to` in the walking world as it is
    /// (`fo4_walk::Character::walks_to`). `None` before the walker has a
    /// character. Reads only; the window's cue asks it (viewer policy).
    pub fn walks_to(&self, to: [f64; 3]) -> Option<bool> {
        let c = self.character.as_ref()?;
        Some(c.walks_to(&self.way_space(), to))
    }

    /// [`Walker::walks_to`]'s walk begun, to be walked a number of ticks at
    /// a time ([`Walker::walks_to_on`]): the copy as the walker stands now.
    /// `None` before the walker stands.
    pub fn walks_to_begin(&self, to: [f64; 3]) -> Option<fo4_walk::controller::WalkSteps> {
        Some(self.character.as_ref()?.walks_to_steps(to))
    }

    /// Walks a begun [`Walker::walks_to_begin`] on by at most `most` ticks
    /// in the walking world as it is now: its answer once it has ended, the
    /// same as [`Walker::walks_to`]'s for the same walking world (a
    /// viewer's bound since W2c: on the prewar street one cue asked 25 such
    /// walks of up to 1.9 s each on the Mac, 111 s on the two-core machine,
    /// and the play clock stood meanwhile).
    pub fn walks_to_on(&self, w: &mut fo4_walk::controller::WalkSteps, most: u64) -> Option<bool> {
        w.on(&self.way_space(), most).map(|p| p.reached)
    }

    /// The stretches of the way `points` (its first `most` units, as far
    /// as the walking world is loaded) where the walkable ground is narrow
    /// with a drop on both sides (a viewer's policy since the forty-sixth
    /// round: the 44th L stood at a creek reading `next turn 256 units
    /// ahead, bear left` with a small bridge to the right and could not
    /// tell it was the way): every [`NARROW_STEP`] units along it the
    /// ground under the way and, [`NARROW_SIDE`] units to either side across
    /// it, the highest surface below [`NARROW_SIDE_FROM`] above that ground;
    /// a place is narrow when both sides have none or lie more than
    /// [`NARROW_DROP`] below it, and a run of narrow places at least
    /// [`NARROW_MIN`] long is a stretch (where it begins and ends). Reads
    /// only.
    pub fn narrows(&self, points: &[[f64; 3]], most: f64) -> Vec<[[f64; 3]; 2]> {
        self.narrows_between(points, 0.0, most)
    }

    /// [`Walker::narrows`] looked for from where the feet stand along the
    /// way, not from its first point: from [`NARROW_BEHIND`] units before
    /// the feet's nearest point of the way ([`crate::route::place_along`])
    /// to `most` units past it (a viewer's policy since the fifty-first
    /// round: a way shown from far back stays shown while the walker walks
    /// it, and its first `most` units ended before the footbridge the 49th
    /// L crossed, so the line never said `narrow crossing` there). Reads
    /// only.
    pub fn narrows_from(
        &self,
        points: &[[f64; 3]],
        feet: [f64; 3],
        most: f64,
    ) -> Vec<[[f64; 3]; 2]> {
        let at = crate::route::place_along(points, feet);
        self.narrows_between(points, (at - NARROW_BEHIND).max(0.0), at + most)
    }

    /// [`Walker::narrows`] over the way's units from `begin` to `end`
    /// (along it from its first point).
    fn narrows_between(&self, points: &[[f64; 3]], begin: f64, end: f64) -> Vec<[[f64; 3]; 2]> {
        let mut out = Vec::new();
        let mut run: Option<([f64; 3], [f64; 3])> = None;
        let mut along = 0.0;
        let mut close = |run: &mut Option<([f64; 3], [f64; 3])>| {
            if let Some((a, z)) = run.take() {
                if ground2(a, z) >= NARROW_MIN {
                    out.push([a, z]);
                }
            }
        };
        'legs: for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = ground2(a, b);
            if len < 1e-6 {
                continue;
            }
            let d = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let n = [-d[1], d[0]];
            // The samples stay on each leg's own steps of NARROW_STEP,
            // wherever the look begins.
            let mut u = if along >= begin {
                0.0
            } else {
                ((begin - along) / NARROW_STEP).ceil() * NARROW_STEP
            };
            while u < len {
                if along + u > end {
                    break 'legs;
                }
                let p = [
                    a[0] + d[0] * u,
                    a[1] + d[1] * u,
                    a[2] + (b[2] - a[2]) * u / len,
                ];
                if self.loaded_at(p) && self.narrow_at(p, n) {
                    run = Some(match run {
                        Some((first, _)) => (first, p),
                        None => (p, p),
                    });
                } else {
                    close(&mut run);
                }
                u += NARROW_STEP;
            }
            along += len;
        }
        close(&mut run);
        out
    }

    /// Each narrow stretch's half width at its entry ([`Walker::narrow_half_width`]
    /// across the way's leg there), in the order of `narrows`.
    pub fn narrow_halves(&self, points: &[[f64; 3]], narrows: &[[[f64; 3]; 2]]) -> Vec<f64> {
        narrows
            .iter()
            .map(|[a, z]| {
                let d = [z[0] - a[0], z[1] - a[1]];
                let l = d[0].hypot(d[1]);
                let d = if l > 1e-6 {
                    [d[0] / l, d[1] / l]
                } else {
                    crate::route::leg_direction(points, *a).unwrap_or([1.0, 0.0])
                };
                self.narrow_half_width(*a, [-d[1], d[0]])
            })
            .collect()
    }

    /// How far across (units, the nearer side) from `p` on narrow ground
    /// the ground stays within [`NARROW_DROP`] of the ground at `p`, in
    /// steps of [`NARROW_WIDTH_STEP`] out to [`NARROW_SIDE`] (a viewer's
    /// policy since the forty-seventh round: the deck's half width, for
    /// lining up with it); `n` the unit direction across.
    pub fn narrow_half_width(&self, p: [f64; 3], n: [f64; 2]) -> f64 {
        let Some((h, _)) = self.ground_below_way([p[0], p[1], p[2] + NARROW_SIDE_FROM]) else {
            return 0.0;
        };
        [1.0, -1.0]
            .iter()
            .map(|s| {
                let mut w = 0.0;
                while w + NARROW_WIDTH_STEP <= NARROW_SIDE {
                    let o = w + NARROW_WIDTH_STEP;
                    let q = [
                        p[0] + s * o * n[0],
                        p[1] + s * o * n[1],
                        h + NARROW_SIDE_FROM,
                    ];
                    if self.side_drops(q, h) {
                        break;
                    }
                    w = o;
                }
                w
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the ground under the way at `p` is narrow ([`Walker::narrows`]),
    /// `n` the unit direction across the way.
    fn narrow_at(&self, p: [f64; 3], n: [f64; 2]) -> bool {
        let Some((h, _)) = self.ground_below_way([p[0], p[1], p[2] + NARROW_SIDE_FROM]) else {
            return false;
        };
        if (p[2] - h).abs() > NARROW_WAY_OFF {
            return false;
        }
        [1.0, -1.0].iter().all(|s| {
            let q = [
                p[0] + s * NARROW_SIDE * n[0],
                p[1] + s * NARROW_SIDE * n[1],
                h + NARROW_SIDE_FROM,
            ];
            self.side_drops(q, h)
        })
    }

    /// Whether the ground looked at from `q` (above the side of narrow
    /// ground at height `h`) drops: nothing under `q` and nothing above it
    /// within [`NARROW_RISE`] either (ground that rises above `q` is no
    /// drop; since the forty-ninth round), or ground more than
    /// [`NARROW_DROP`] below `h`.
    fn side_drops(&self, q: [f64; 3], h: f64) -> bool {
        match self.ground_below_way(q) {
            Some((z, _)) => z < h - NARROW_DROP,
            None => self
                .ground_below_way([q[0], q[1], q[2] + NARROW_RISE])
                .is_none_or(|(z, _)| z < h - NARROW_DROP),
        }
    }

    /// The walking world as reads of where a person will walk meet it: the
    /// terrain a ride hides from its rider shown
    /// ([`fo4_walk::TerrainShown`]; a viewer's policy since the
    /// fifty-first round). The walker's own steps never read it.
    pub fn way_space(&self) -> fo4_walk::TerrainShown<'_, crate::live::Key> {
        fo4_walk::TerrainShown(self.live.space())
    }

    /// [`Walker::ground_below`] in [`Walker::way_space`].
    pub fn ground_below_way(&self, at: [f64; 3]) -> Option<(f64, f64)> {
        self.way_space()
            .ray_down(at[0], at[1], at[2])
            .map(|h| (h.z, h.normal[2]))
    }

    /// The highest surface of the walking world as the walker stands in it
    /// now (hidden sources passed through) at or below `at` on the
    /// vertical line through it: its height and the upward part of its
    /// normal. `None` when nothing is there. Reads only; the window's cast
    /// asks it (`--draw-cast-settles`, viewer).
    pub fn ground_below(&self, at: [f64; 3]) -> Option<(f64, f64)> {
        self.live
            .space()
            .ray_down(at[0], at[1], at[2])
            .map(|h| (h.z, h.normal[2]))
    }

    /// [`Walker::ground_below`] with the placed reference whose collision
    /// it is (`None`: the terrain or no reference). Reads only.
    pub fn ground_reference_below(&self, at: [f64; 3]) -> Option<(f64, Option<FormKey>)> {
        let h = self.live.space().ray_down(at[0], at[1], at[2])?;
        Some((h.z, self.live.reference_of_source(h.source)))
    }

    /// Whether the run made the reference absent as the walker reads the
    /// run (the live world's decision when it follows, else the run's last
    /// enable or disable of it). Reads only; the window's use cue asks it
    /// (viewer policy).
    pub fn made_absent(&self, k: &FormKey) -> bool {
        if self.live.follows() {
            self.live.decision(k) == Some(Decision::Absent)
        } else {
            self.visibility.disabled(k) || self.visibility.disabled(&norm(k))
        }
    }

    /// The eye's height above the feet of the walker's character, when it
    /// stands in a world.
    pub fn eye_height(&self) -> Option<f64> {
        let c = self.character.as_ref()?;
        Some(c.eye()[2] - c.feet[2])
    }

    /// The eye, the look and what the activation's ray meets from there.
    fn ray(&self) -> Option<([f64; 3], [f64; 3], Option<pick::Hit>)> {
        self.ray_along(self.controls.look(), self.opts.reach.unwrap_or(0.0))
    }

    /// What the activation ray would meet from the eye along `heading`
    /// and `pitch` (degrees, as [`crate::input::Controls`] reads them)
    /// within `reach`: the eye, the direction and the hit (measurement:
    /// the shut-gate keyed check asks where E would meet the gate).
    pub fn ray_toward(
        &self,
        heading: f64,
        pitch: f64,
        reach: f64,
    ) -> Option<([f64; 3], [f64; 3], Option<pick::Hit>)> {
        let c = crate::input::Controls {
            heading,
            pitch,
            ..Default::default()
        };
        self.ray_along(c.look(), reach)
    }

    /// The facing and pitch the walker looks with now (degrees).
    pub fn looking(&self) -> (f64, f64) {
        (self.controls.heading, self.controls.pitch)
    }

    fn ray_along(
        &self,
        dir: [f64; 3],
        reach: f64,
    ) -> Option<([f64; 3], [f64; 3], Option<pick::Hit>)> {
        let c = self.character.as_ref()?;
        let eye = c.eye();
        let vis = &self.visibility;
        let live = &self.live;
        let first_met = self.opts.first_met;
        let boxes = match &self.actor_pick {
            Some((_, b)) => Some(b),
            None => self.boxes.as_ref(),
        };
        let hit = if live.follows() {
            live.pick_ranked(
                boxes,
                eye,
                dir,
                reach,
                &|k| live.decision(k) == Some(Decision::Absent),
                first_met,
            )
        } else {
            pick::met(
                live.base()?,
                live.base_refs(),
                boxes,
                eye,
                dir,
                reach,
                &|_| true,
                &|k| vis.disabled(k),
                first_met,
            )
            .map(|(h, _)| h)
        };
        Some((eye, dir, hit))
    }

    fn activate(&mut self) -> Option<Act> {
        let (eye, dir, hit) = self.ray()?;
        if let Some(pick::Hit {
            via: pick::Via::Bounds { .. },
            ..
        }) = &hit
        {
            let mut log = self.log.borrow_mut();
            log.rules.insert(crate::rules::ACTIVATE_BOUNDS);
            if self.statics_out {
                log.rules.insert(crate::rules::BOUNDS_NOT_STATIC);
            }
        }
        let mut log = self.log.borrow_mut();
        log.rules.insert(crate::rules::ACTIVATE_RAY);
        if self.opts.first_met {
            log.rules.insert(crate::rules::ACTIVATE_FIRST_MET);
        }
        if let Some(k) = hit.as_ref().and_then(|h| h.reference.as_ref()) {
            if self
                .actor_pick
                .as_ref()
                .is_some_and(|(p, _)| p.places.contains_key(&norm(k)))
            {
                log.rules.insert(crate::rules::ACTIVATE_ACTOR_BOX);
            }
            if self.persons.contains(&norm(k)) {
                log.rules.insert(crate::rules::ACTIVATE_PERSON);
                if self.written {
                    log.rules.insert(crate::rules::ACTIVATE_WRITTEN_SECOND);
                }
            }
        }
        let (record, act) = match hit {
            None => (Err("nothing within reach".to_string()), None),
            Some(h) => match h.reference {
                None => (
                    Err(format!(
                        "a primitive of no placed reference at {:.1} units",
                        h.distance
                    )),
                    None,
                ),
                Some(k) => {
                    if let Some(d) = self.doors.as_ref().and_then(|d| d.doors.get(&norm(&k))) {
                        self.door = Some((k.clone(), d.clone()));
                    }
                    self.activated.get_or_insert(self.t);
                    (
                        Ok((k.clone(), h.distance)),
                        Some(Act {
                            at: self.t,
                            action: PlayerAction::Activate,
                            reference: k,
                        }),
                    )
                }
            },
        };
        log.activations.push((self.t, eye, dir, record));
        act
    }

    /// The commands due by the walker's present second: the controls they
    /// change and the actions they make.
    fn commands(&mut self) -> Result<Vec<Act>, String> {
        self.know(self.t)?;
        let mut actions = Vec::new();
        while let Some(e) = self.script.events.get(self.next_event).copied() {
            if e.t > self.t {
                break;
            }
            self.next_event += 1;
            match e.command {
                Command::Activate => {
                    let act = self.activate();
                    // `play_door_activation_toggles_v1`: a door the held
                    // doors' reading shows open is closed, one the person
                    // closed is opened again.
                    // `play_door_toggle_blocked_unchanged_v1`: a door the
                    // reading shows open whose activation the run last
                    // blocked is left as it stands, no open given either.
                    let kept = match act.as_ref() {
                        Some(a) if self.toggles() && self.opts.door_toggle_blocked => {
                            let k = norm(&a.reference);
                            let kept = door_blocked(self.state.doors.get(&k))
                                && self.held_door_states().get(&k) == Some(&false);
                            if kept {
                                self.log
                                    .borrow_mut()
                                    .rules
                                    .insert(crate::rules::DOOR_TOGGLE_BLOCKED);
                            }
                            kept
                        }
                        _ => false,
                    };
                    let toggled = match act.as_ref() {
                        Some(a) if self.toggles() => {
                            let k = norm(&a.reference);
                            let t = door_toggle(
                                &self.held_door_states(),
                                self.state.doors.get(&k),
                                &k,
                                self.opts.door_toggle_blocked,
                            );
                            match t {
                                Some(false) => self.state.close_by_player(k),
                                Some(true) => {
                                    self.state.open_by_player(k.clone());
                                    self.toggled_open.insert(k);
                                }
                                None => {}
                            }
                            if t.is_some() {
                                self.log
                                    .borrow_mut()
                                    .rules
                                    .insert(crate::rules::DOOR_TOGGLE);
                            }
                            t
                        }
                        _ => None,
                    };
                    let opens = act
                        .as_ref()
                        .filter(|_| toggled != Some(false) && !kept)
                        .filter(|a| self.opens.contains(&norm(&a.reference)))
                        .map(|a| Act {
                            at: a.at,
                            action: PlayerAction::Open,
                            reference: a.reference.clone(),
                        });
                    actions.extend(act);
                    if let Some(o) = opens {
                        if self.opts.held_doors && self.opts.held_at_load {
                            // The open the run is given opens the door
                            // for the held doors' reading too.
                            self.state.open_by_player(norm(&o.reference));
                        }
                        let mut log = self.log.borrow_mut();
                        log.rules.insert(crate::rules::ACTIVATE_OPENS);
                        if self.written {
                            log.rules.insert(crate::rules::ACTIVATE_WRITTEN_SECOND);
                        }
                        drop(log);
                        actions.push(o);
                    }
                }
                Command::End => {}
                c => {
                    self.controls.apply(c);
                    self.still = false;
                    self.log.borrow_mut().looks.push((
                        e.t,
                        self.controls.heading,
                        self.controls.pitch,
                    ));
                }
            }
        }
        Ok(actions)
    }

    /// One slice: the walker from its present second to the next tick or
    /// command, with the commands due at the slice's end (an action at a
    /// second reaches the run in the slice that ends there, before the run
    /// does what else is due at it).
    ///
    /// `now` and `first`: the run's present second and its track's first
    /// point (read once, at the first slice).
    pub fn step(&mut self, now: f64, first: Option<&Point>) -> Result<Next, String> {
        self.leave_furniture();
        let from = self.t;
        let mut out = match self.step_one(now, first)? {
            Next::Slice(s) => s,
            n => return Ok(n),
        };
        // Join ticks while the slice is short, nothing was activated and
        // the walker moves (a standing slice already runs to the next
        // command).
        while self.opts.slice > 0.0
            && out.actions.is_empty()
            && self.door.is_none()
            && out.until - from < self.opts.slice
            && !out.points.is_empty()
        {
            match self.step_one(out.until, first)? {
                Next::Slice(s) => {
                    out.points.extend(s.points);
                    out.actions = s.actions;
                    out.until = s.until;
                }
                _ => break,
            }
        }
        Ok(Next::Slice(out))
    }

    /// `--play-sit-passable`: once the walker's feet stand outside the
    /// box of the furniture it was put in, the furniture's collision is
    /// back.
    fn leave_furniture(&mut self) {
        let (Some(s), Some(c)) = (&self.sat_in, &self.character) else {
            return;
        };
        if s.frame.holds(c.feet, self.opts.params.radius) {
            return;
        }
        let k = s.furniture.clone();
        self.sat_in = None;
        let n = self.live.set_reference_hidden(&k, false);
        self.log.borrow_mut().player_moves.push((
            self.t,
            format!(
                "the walker's feet left {}'s object bounds: its {n} source(s) shown again ({})",
                fo4_vm::bind::record_key(&k),
                crate::rules::SIT_PASSABLE
            ),
        ));
    }

    fn step_one(&mut self, now: f64, first: Option<&Point>) -> Result<Next, String> {
        let mut points = Vec::new();
        let mut actions = Vec::new();
        if self.character.is_none() {
            points = self.start(now, first)?;
            actions = self.commands()?;
        }
        if self.t >= self.end && points.is_empty() && actions.is_empty() {
            return Ok(Next::Finish);
        }
        let tick = self.opts.settings.tick;
        if self.controls.target.is_some() {
            let next_command = self.next_due(self.t + tick)?;
            if let Some(c) = &self.character {
                let speed = if self.controls.run {
                    self.opts.params.run_speed
                } else {
                    self.opts.params.walk_speed
                };
                let step = (next_command.max(self.t) - self.t).min(tick);
                if self.controls.steer(c.feet, 0.5 * speed * step.max(1e-9)) {
                    self.log.borrow_mut().arrivals.push((self.t, c.feet));
                }
            }
        }
        let keys = {
            let c = &self.controls;
            c.forward || c.back || c.left || c.right
        };
        let grounded = self.character.as_ref().is_some_and(|c| c.grounded);
        self.log.borrow_mut().slices += 1;
        // Standing: no key, on the ground and not moved by the last tick
        // (nor by a moving platform before the next command, or within the
        // longest standing slice).
        let may_stand = !keys && self.still && grounded;
        let bound = match (may_stand, self.opts.stand) {
            (false, _) => self.t + tick,
            (true, Some(s)) => self.t + s.max(tick),
            (true, None) => f64::INFINITY,
        };
        let next_command = self.next_due(bound)?;
        let ahead = match self.opts.stand {
            Some(s) => next_command.min(self.t + s),
            None => next_command,
        };
        if may_stand && !self.elevators_moving(self.t, ahead) {
            let mut until = next_command.max(self.t);
            if !self.elevators.is_empty() {
                until = until.min(self.t + ELEVATOR_STAND);
            }
            if let Some(s) = self.opts.stand {
                until = until.min(self.t + s);
            }
            self.t = until;
            self.held = None;
            self.stall = None;
            actions.extend(self.commands()?);
            self.report_platforms();
            let mut log = self.log.borrow_mut();
            log.standing_slices += 1;
            log.points += points.len() as u64;
            log.track.extend(points.iter().cloned());
            return Ok(Next::Slice(Slice {
                points,
                until,
                actions,
            }));
        }
        let to = (self.t + tick).min(next_command.max(self.t + 1e-9));
        let dt = to - self.t;
        let mut input = self.controls.walker();
        if let Some(b) = self.burden {
            let mut log = self.log.borrow_mut();
            let n = log.burden.get_or_insert([0; 3]);
            match b {
                Ok(true) => {
                    n[0] += 1;
                    input = over_encumbered_input(input, self.opts.params.walk_speed);
                }
                Err(_) => n[1] += 1,
                Ok(false) => n[2] += 1,
            }
        }
        let c = self.character.as_mut().ok_or("PlayNoWalker")?;
        for (i, e) in self.elevators.iter_mut().enumerate() {
            let carried = e
                .advance(self.live.space_mut(), c, to)
                .map_err(|e| e.to_string())?;
            if carried != 0.0 && !self.riding.contains(&i) {
                self.riding.push(i);
            }
        }
        c.settings.tick = dt;
        let before = (c.feet, c.velocity, c.grounded, c.ground);
        let started = std::time::Instant::now();
        let mut s = c.tick(self.live.space(), input);
        let took = started.elapsed().as_secs_f64();
        c.settings.tick = tick;
        // `play_walk_held_at_land_edge_v1`: a tick into a square of the
        // follow grid without loaded terrain, from one with it, is undone.
        let edge = self.opts.land_edge
            && self
                .land
                .as_ref()
                .is_some_and(|l| off_land(l, before.0, s.feet));
        if edge {
            (c.feet, c.velocity, c.grounded, c.ground) = before;
            s.feet = before.0;
            s.velocity = before.1;
            s.grounded = before.2;
            s.ground = before.3;
            s.blocked = keys;
            s.wall = None;
            self.log.borrow_mut().land_edge += 1;
        }
        let top = if s.blocked && (self.opts.held_cue || self.opts.report_walls) {
            held_top(self.live.space(), c, s.feet)
        } else {
            None
        };
        if self.opts.held_cue {
            let toward = s.wall.and_then(|w| toward_contact(w.normal));
            self.held = next_held(self.held, to, keys, s.blocked, s.feet, top, edge, toward);
            // A slide with little gain over the presses is a hold too
            // (since the forty-sixth round).
            let speed = if self.controls.run {
                self.opts.params.run_speed
            } else {
                self.opts.params.walk_speed
            };
            self.slide = next_slide(
                self.slide,
                to,
                dt,
                keys,
                s.blocked,
                before.0,
                s.feet,
                key_direction(&self.controls),
                speed,
            );
            // Through the slide's unblocked ticks too (a slide along a
            // face alternates them); a tick that gains freely ends the
            // slide itself.
            if let (true, Some(sl)) = (keys, self.slide.filter(|x| x.slides(speed))) {
                match self.held {
                    // The walker's own hold began no later: it stands.
                    Some(h) if h.since <= sl.since => {}
                    h => {
                        self.held = Some(Held {
                            since: sl.since,
                            at: s.feet,
                            top: top.or(h.and_then(|h| h.top)),
                            edge,
                            toward: toward.or(h.and_then(|h| h.toward)),
                            source: h.and_then(|h| h.source),
                        })
                    }
                }
            }
            // A key held with the feet barely moving is a hold too
            // (since the forty-ninth round).
            self.stall = next_stall(self.stall, to, dt, keys, before.0, s.feet);
            // The walker's own hold, when there is one, stands.
            if let (Some(st), None) = (self.stall.filter(|x| x.stalls(to)), self.held) {
                self.held = Some(Held {
                    since: st.since,
                    at: s.feet,
                    top,
                    edge,
                    toward,
                    source: None,
                });
            }
            if let (Some(h), true, Some(w)) = (self.held.as_mut(), s.blocked, s.wall) {
                h.source = Some(w.source);
            }
        }
        {
            let mut log = self.log.borrow_mut();
            log.tick_seconds += took;
            log.ticks += 1;
            log.blocked += u64::from(s.blocked);
            log.stepped += u64::from(s.stepped);
            log.airborne += u64::from(!s.grounded);
            if self.opts.report_walls && s.blocked {
                let what = s.wall.map_or_else(
                    || "no wall contact recorded".to_string(),
                    |w| {
                        let own = self.live.describe_source(w.source);
                        let platform = self.live.space().source(w.source).and_then(|(k, _)| {
                            self.elevators.iter().find_map(|e| e.describe_piece(*k))
                        });
                        // Rounded, and -0 read as 0, so that one
                        // stretch is not split by the normal's noise.
                        let n = w.normal.map(|x| (x * 10.0).round() / 10.0 + 0.0);
                        format!(
                            "{own}{}; normal ({:.1}, {:.1}, {:.1})",
                            platform.map(|p| format!(", {p}")).unwrap_or_default(),
                            n[0],
                            n[1],
                            n[2]
                        )
                    },
                );
                match log.walls.last_mut() {
                    Some(l) if l.3 == what && to - l.1 <= 3.0 * tick + 1e-9 => {
                        l.1 = to;
                        l.2 += 1;
                        l.4 = match (l.4, top) {
                            (Some(a), Some(b)) => Some(a.max(b)),
                            (a, b) => a.or(b),
                        };
                    }
                    _ => log.walls.push((to, to, 1, what, top)),
                }
            }
        }
        let space = self.space.clone().ok_or("PlayNoWalker")?;
        let last = self.last.clone().ok_or("PlayNoWalker")?;
        let moved = fo4_walk::geometry::length(fo4_walk::geometry::sub(s.feet, last.pos));
        if moved <= STILL {
            self.still = !keys && s.grounded;
        } else {
            if last.t < self.t {
                points.push(Point {
                    t: self.t,
                    ..last.clone()
                });
            }
            let p = Point {
                t: to,
                space,
                pos: s.feet,
                facing: None,
            };
            points.push(p.clone());
            self.last = Some(p);
            self.still = false;
        }
        self.t = to;
        actions.extend(self.commands()?);
        self.report_platforms();
        let mut log = self.log.borrow_mut();
        log.points += points.len() as u64;
        log.track.extend(points.iter().cloned());
        Ok(Next::Slice(Slice {
            points,
            until: to,
            actions,
        }))
    }
}

/// A named platform's state under the walker, as `--play-report-platforms`
/// gives it: whether a part carries the walker (its index), whether that
/// part moves now, when its next motion begins and when its motion last
/// changes, when the platform's motion ends, whether the run started its
/// move after the walker's activation. Seconds to a hundredth.
pub fn platform_state(p: &crate::elevator::Platform) -> String {
    let s = |x: Option<f64>| x.map_or_else(|| "-".to_string(), |x| format!("{x:.2}"));
    let carrying = p.parts.iter().position(|m| m.carries);
    format!(
        "carried by {}; {}; part starts {}, part ends {}; platform ends {}; after activation {}",
        carrying.map_or_else(|| "no part".to_string(), |i| format!("part {i}")),
        if p.carried_moving {
            "moving"
        } else {
            "standing"
        },
        s(p.carried_starts),
        s(p.carried_until),
        s(p.moves_until),
        p.after_activation
    )
}

impl Walker {
    /// `--play-report-platforms`: logs each named platform whose state
    /// ([`platform_state`]) changed since the log last gave it.
    fn report_platforms(&mut self) {
        if !self.opts.report_platforms || self.elevators.is_empty() {
            return;
        }
        let now: Vec<(FormKey, String)> = self
            .platforms()
            .iter()
            .map(|p| (p.reference.clone(), platform_state(p)))
            .collect();
        self.platforms_logged.resize(now.len(), String::new());
        let mut log = self.log.borrow_mut();
        for (i, (k, s)) in now.into_iter().enumerate() {
            if self.platforms_logged[i] != s {
                log.platforms.push((self.t, k, s.clone()));
                self.platforms_logged[i] = s;
            }
        }
    }

    /// Applies the run's state to the live world when it changed.
    fn follow(&mut self, vm: &fo4_vm::Vm<'_>) -> Result<(), String> {
        if !self.live.follows() || !self.state.update(vm) {
            return Ok(());
        }
        self.apply_state()
    }

    fn apply_state(&mut self) -> Result<(), String> {
        let b = Budget::new(1 << 32);
        self.live
            .apply(&self.state, &b)
            .map_err(|e| e.to_string())?;
        let mut log = self.log.borrow_mut();
        log.rules.insert(crate::rules::LIVE_COLLISION);
        if self.opts.held_doors {
            // Changes of the held doors this walking world loaded, against
            // what the walker last logged (a load keeps a door's state).
            let now = self.live.holding();
            for k in self.live.held_doors() {
                let was = self.held_logged.contains(k);
                let is = now.contains(k);
                if was != is {
                    // Held with no script's `SetOpen`: closed at load
                    // (`play_door_closed_at_load_v1`); closed or opened by
                    // the person (`play_door_activation_toggles_v1`).
                    let d = self.state.doors.get(k);
                    let why = if is && d.is_some_and(|d| d.person_closed) {
                        HeldWhy::Person
                    } else if is && d.is_none_or(|d| d.open.is_none()) {
                        HeldWhy::AtLoad
                    } else if !is && self.toggled_open.contains(k) {
                        HeldWhy::Person
                    } else {
                        HeldWhy::Run
                    };
                    log.held_doors.push((self.t, k.clone(), is, why));
                    if is {
                        self.held_logged.insert(k.clone());
                    } else {
                        self.held_logged.remove(k);
                    }
                }
            }
            self.toggled_open.clear();
        }
        if self.opts.static_leaves {
            let now = self.live.leaves_letting().clone();
            for k in now.symmetric_difference(&self.leaves_logged) {
                log.leaves.push((self.t, k.clone(), now.contains(k)));
            }
            self.leaves_logged = now;
        }
        Ok(())
    }

    /// Through a load door (or to a `MoveTo`'s target, under `rule`): the
    /// walking world of the destination, the walker settled at the
    /// teleport position, the point given to the run at the walker's
    /// present second.
    fn cross(
        &mut self,
        run: &View<'_, '_>,
        door: FormKey,
        to: LoadDoor,
        rule: &'static str,
    ) -> Result<Next, String> {
        let started = std::time::Instant::now();
        let (m, _) = run.sources;
        let b = Budget::new(m.limits.max_memory);
        // `--play-build-ahead`: the world beyond a door a ride's end took
        // the walker through, asked while the ride carried it
        // ([`Walker::ask_ride_doors_ahead`]), is taken from the thread (the
        // same world a build here gives); a door not asked is built here,
        // as before.
        let key = (
            to.space.clone(),
            crate::world::square(to.pos),
            self.world_options(),
        );
        let t = self.t;
        let asked = self.ahead.as_mut().is_some_and(|a| a.asked(&key));
        // W2c: a build still under way on the thread is waited for; the
        // window is told the cell now (as a build here tells it as it
        // starts), so it loads the cell's drawing meanwhile (the ride up's
        // 15.7 s wait came before the window's 24 s load of the surface).
        if asked && !self.ahead.as_mut().is_some_and(|a| a.ready(&key)) {
            let middle = crate::world::square_middle(key.1);
            if let (Ok(cell), Some(f)) = (
                crate::world::start_cell(run.store, &key.0, middle, &b),
                self.on_load.as_mut(),
            ) {
                f(Some(&cell));
            }
        }
        let ahead = match self.ahead.as_mut().filter(|_| asked) {
            Some(a) => {
                let ready = a.ready(&key);
                let waited = std::time::Instant::now();
                let (got, how) = match a.take(&key) {
                    Some(g) => (
                        Some(g),
                        if ready {
                            "finished before the crossing".to_string()
                        } else {
                            format!("waited for {:.2} s", waited.elapsed().as_secs_f64())
                        },
                    ),
                    None => {
                        let g = a.build_waiting(&key);
                        let how = format!(
                            "queued: built on the thread in {:.2} s",
                            waited.elapsed().as_secs_f64()
                        );
                        (g, how)
                    }
                };
                let how = format!("{how}{}", ahead_parts(a));
                // How it came depends on the thread's pace: the run's
                // outputs do not carry it.
                eprintln!(
                    "play: build ahead: the world beyond load door {} at {t:.3} s {how}",
                    fo4_vm::bind::record_key(&door)
                );
                got.transpose()?
            }
            None => None,
        };
        let cell = match &ahead {
            Some(built) => built.cell.clone(),
            None => crate::world::start_cell(run.store, &to.space, to.pos, &b)
                .map_err(|e| e.to_string())?,
        };
        let report = self.load_with(run, &cell, ahead)?;
        if let Some(g) = &mut self.grid {
            g.centre = (run.store.signature(&to.space) == Some(*b"WRLD"))
                .then(|| (to.space.clone(), crate::world::square(to.pos)));
        }
        self.sat_in = None;
        let mut passable = None;
        if self.sit_passable && rule == crate::rules::PLAYER_SIT {
            let hidden = self.live.set_reference_hidden(&door, true);
            let b = Budget::new(m.limits.max_memory);
            match crate::world::bounds_box(run.store, &door, &b) {
                Some(frame) if hidden > 0 => {
                    self.sat_in = Some(SatIn {
                        furniture: door.clone(),
                        frame,
                    });
                    passable = Some(format!(
                        "{} source(s) of {} hidden until the walker's feet leave its object bounds ({})",
                        hidden,
                        fo4_vm::bind::record_key(&door),
                        crate::rules::SIT_PASSABLE
                    ));
                }
                _ => {
                    self.live.set_reference_hidden(&door, false);
                    passable = Some(format!(
                        "{}: {} source(s) in the walking world, object bounds {}; nothing hidden ({})",
                        fo4_vm::bind::record_key(&door),
                        hidden,
                        if hidden > 0 { "unread" } else { "not needed" },
                        crate::rules::SIT_PASSABLE
                    ));
                }
            }
        }
        let mut c = Character::new(self.opts.params, self.opts.settings, to.pos)
            .map_err(|e| e.to_string())?;
        c.settle(self.live.space(), self.opts.settle_ticks);
        c.ticks = 0;
        // `play_elevator_door_arrival_on_ride_v1`: the run's graph sets a
        // part on its way to the door's place once it sees the walker
        // through the door; the walker's next slices look for it.
        self.arrival = self
            .elevator_options
            .as_ref()
            .is_some_and(|o| o.door_arrival)
            .then_some((to.pos, self.t));
        let p = Point {
            t: self.t,
            space: to.space.clone(),
            pos: c.feet,
            facing: None,
        };
        self.left = self.space.replace(to.space.clone());
        self.activated = None;
        self.last = Some(p.clone());
        self.still = false;
        let mut log = self.log.borrow_mut();
        log.rules.insert(rule);
        if let Some(note) = passable {
            if self.sat_in.is_some() {
                log.rules.insert(crate::rules::SIT_PASSABLE);
            }
            log.player_moves.push((self.t, note));
        }
        log.doors.push(Crossed {
            rule,
            t: self.t,
            door,
            to,
            cell,
            feet: c.feet,
            seconds: started.elapsed().as_secs_f64(),
            report,
        });
        log.points += 1;
        log.track.push(p.clone());
        drop(log);
        self.character = Some(c);
        Ok(Next::Slice(Slice {
            points: vec![p],
            until: self.t,
            actions: Vec::new(),
        }))
    }

    /// With `--play-follow-grid`: when the walker's feet stand in another
    /// grid square of a worldspace than the one the walking world was
    /// built about, the walking world is built again about the cell
    /// there (a policy of the play mode, as the viewer's moving grid).
    fn follow_grid(&mut self, run: &View<'_, '_>) -> Result<(), String> {
        let (Some(g), Some(c), Some(space)) = (&self.grid, &self.character, &self.space) else {
            return Ok(());
        };
        if run.store.signature(space) != Some(*b"WRLD") {
            return Ok(());
        }
        let sq = crate::world::square(c.feet);
        let here = Some((space.clone(), sq));
        if g.centre.is_none() {
            if let Some(g) = &mut self.grid {
                g.centre = here;
            }
            return Ok(());
        }
        if g.centre == here {
            if self.opts.build_ahead {
                let (space, feet) = (space.clone(), c.feet);
                self.ask_ahead(run, &space, feet, sq)?;
            }
            return Ok(());
        }
        let started = std::time::Instant::now();
        self.ahead_counted.clear();
        let (m, _) = run.sources;
        let b = Budget::new(m.limits.max_memory);
        let space = space.clone();
        let feet = c.feet;
        let options = self.world_options();
        // A world kept from a square crossed back into is taken as before.
        let kept_here = self.kept_square(run, &space, sq, options);
        let ahead = match self.ahead.as_mut().filter(|_| !kept_here) {
            Some(a) => {
                let key = (space.clone(), sq, options);
                let ready = a.ready(&key);
                let queued = a.asked(&key);
                let waited = std::time::Instant::now();
                let got = a.take(&key);
                // How it came depends on the thread's pace: the run's
                // outputs do not carry it.
                let (got, how) = match got {
                    Some(g) => (
                        Some(g),
                        if ready {
                            "finished before the crossing".to_string()
                        } else {
                            format!("waited for {:.2} s", waited.elapsed().as_secs_f64())
                        },
                    ),
                    // Not asked, or behind another build: built next on
                    // the thread, from the graph it keeps, and waited for
                    // (the same world a build here gives).
                    None => {
                        let g = a.build_waiting(&key);
                        let how = format!(
                            "{}: built on the thread in {:.2} s",
                            if queued {
                                "asked, still queued"
                            } else {
                                "not asked"
                            },
                            waited.elapsed().as_secs_f64()
                        );
                        (g, how)
                    }
                };
                let how = format!("{how}{}", ahead_parts(a));
                eprintln!("play: build ahead: square {sq:?} at {:.3} s {how}", self.t);
                got.transpose()?
            }
            None => None,
        };
        let cell = match &ahead {
            Some(built) => built.cell.clone(),
            None => {
                crate::world::start_cell(run.store, &space, feet, &b).map_err(|e| e.to_string())?
            }
        };
        self.load_with(run, &cell, ahead)?;
        if let Some(g) = &mut self.grid {
            g.centre = here;
        }
        self.log
            .borrow_mut()
            .grid
            .push((self.t, cell, feet, started.elapsed().as_secs_f64()));
        Ok(())
    }

    /// `--play-build-ahead`: asks for the walking world of the square the
    /// feet near ([`ahead_square`]), starting the thread at the first need
    /// over the run's own records and files (`fo4_plugin::shared`).
    fn ask_ahead(
        &mut self,
        run: &View<'_, '_>,
        space: &FormKey,
        feet: [f64; 3],
        sq: [i32; 2],
    ) -> Result<(), String> {
        let options = self.world_options();
        let wanted: Vec<[i32; 2]> = ahead_squares(feet, sq)
            .into_iter()
            .filter(|next| !self.kept_square(run, space, *next, options))
            .collect();
        // Since W2g: the squares still queued on the thread are built in
        // the order the feet near them now (W2f-X: the walker turned south
        // and the square there waited behind two to the north, 22.9 s).
        if let Some(a) = self.ahead.as_mut() {
            let order: Vec<AheadKey> = wanted
                .iter()
                .map(|q| (space.clone(), *q, options))
                .collect();
            a.prefer(&order);
        }
        if wanted.is_empty() {
            return Ok(());
        }
        self.ahead_thread(run)?;
        // play.txt counts the squares beyond the nearest edge asked since
        // the last crossing, as before the corners were asked too: the
        // count stays the run's, whatever the thread's pace.
        if let Some(first) = ahead_square(feet, sq).filter(|f| wanted.contains(f)) {
            let k = (space.clone(), first, options);
            if !self.ahead_counted.contains(&k) {
                self.ahead_counted.push(k);
                self.log.borrow_mut().ahead += 1;
            }
        }
        if let Some(a) = self.ahead.as_mut() {
            for next in wanted {
                a.ask((space.clone(), next, options));
            }
        }
        Ok(())
    }

    /// `--play-build-ahead` with the end door reading (`--play-elevator-door`):
    /// while a ride carries the walker, asks the thread for the walking
    /// world beyond each load door its end can take the walker through
    /// (the doors [`crate::elevator::doors_inside`] the platform's box, the
    /// onward reading applied as at the end), so the crossing at the ride's
    /// end takes it built (W2: the cold build at the ride up's end held the
    /// window's clock 32 s on a two-core machine). A play-mode policy that
    /// changes no outcome: the world is the one a build at the crossing
    /// gives, and nothing the run writes counts these asks.
    fn ask_ride_doors_ahead(&mut self, run: &View<'_, '_>) -> Result<(), String> {
        let mut riding = std::mem::take(&mut self.riding);
        let door = self.elevator_options.as_ref().is_some_and(|o| o.door);
        if !self.opts.build_ahead || !door {
            return Ok(());
        }
        // W2c: a platform near the walker in an interior, asked while the
        // thread has nothing else asked ([`RIDE_AHEAD_NEAR`]).
        let carrying = riding.len();
        let idle = self.ahead.as_mut().is_none_or(|a| a.idle());
        if let (true, Some(space), Some(c)) = (idle, &self.space, &self.character) {
            if run.store.signature(space) == Some(*b"CELL") {
                for (i, e) in self.elevators.iter().enumerate() {
                    if e.space != *space || riding.contains(&i) {
                        continue;
                    }
                    if e.bounds()
                        .is_some_and(|b| box_ground_distance(b, c.feet) <= RIDE_AHEAD_NEAR)
                    {
                        riding.push(i);
                    }
                }
            }
        }
        if riding.is_empty() {
            return Ok(());
        }
        let onward = self
            .elevator_options
            .as_ref()
            .is_some_and(|o| o.door_onward);
        let (Some(space), Some(doors)) = (&self.space, &self.doors) else {
            return Ok(());
        };
        let max = run.sources.0.limits.max_memory;
        let reach = self.opts.reach.unwrap_or(0.0);
        let onward_doors;
        let candidates = match (onward, &self.left) {
            (true, Some(left)) => {
                onward_doors = crate::elevator::onward(&doors.doors, left);
                &onward_doors
            }
            _ => &doors.doors,
        };
        let options = self.world_options();
        let mut wanted: Vec<AheadKey> = Vec::new();
        let mut near: Vec<AheadKey> = Vec::new();
        for (n, i) in riding.into_iter().enumerate() {
            let Some(bounds) = self.elevators.get(i).and_then(|e| e.bounds()) else {
                continue;
            };
            for (_, d) in
                crate::elevator::doors_inside(run.store, max, candidates, space, bounds, reach)
            {
                let k = (d.space.clone(), crate::world::square(d.pos), options);
                // A world kept from before is taken as it is.
                let kept = match run.store.signature(&d.space) {
                    Some(s) if s == *b"WRLD" => self.kept_square(run, &d.space, k.1, options),
                    _ => self
                        .kept
                        .iter()
                        .flatten()
                        .any(|(c, o, _)| *c == d.space && *o == options),
                };
                if !kept && !wanted.contains(&k) {
                    if n >= carrying {
                        near.push(k.clone());
                    }
                    wanted.push(k);
                }
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        self.ahead_thread(run)?;
        let t = self.t;
        if let Some(a) = self.ahead.as_mut() {
            for k in wanted {
                // Said once a round, on the error stream only: when it was
                // asked depends on nothing but the run, how soon it is
                // built on the thread's pace.
                if !a.asked(&k) {
                    eprintln!(
                        "play: build ahead: a ride {} the walker at {t:.3} s: the world beyond its load door into {} at square {:?} asked",
                        if near.contains(&k) { "near" } else { "carries" },
                        fo4_vm::bind::record_key(&k.0),
                        k.1
                    );
                    if let Some(f) = self.on_ahead.as_mut() {
                        f(&k.0, k.1, t);
                    }
                }
                a.ask(k);
            }
        }
        Ok(())
    }

    /// Starts the build-ahead thread at its first need, over the run's own
    /// records and files (`fo4_plugin::shared`).
    fn ahead_thread(&mut self, run: &View<'_, '_>) -> Result<(), String> {
        if self.ahead.is_none() {
            let m = run.sources.0.clone();
            self.ahead = Some(crate::ahead::Ahead::spawn_serving(
                move |serve: &mut crate::ahead::Serve<'_, AheadKey, crate::world::Built>| {
                    // The run's own records and archive index, shared
                    // read-only (`fo4_plugin::shared`): the run holds them
                    // while the thread lives.
                    let opened = fo4_plugin::shared::open(&m).map_err(|e| e.to_string());
                    // The asset graph each build leaves for the next (a
                    // play-mode policy: the same worlds, read faster).
                    let mut kept = crate::world::KeptGraph::default();
                    serve(&mut |k: &AheadKey| -> Result<crate::world::Built, String> {
                        let o = opened.as_ref().map_err(Clone::clone)?;
                        let (store, vfs) = (&*o.store, &*o.vfs);
                        let middle = crate::world::square_middle(k.1);
                        let b = Budget::new(m.limits.max_memory);
                        let cell = crate::world::start_cell(store, &k.0, middle, &b)
                            .map_err(|e| e.to_string())?;
                        let (from_kept, began) = (kept.counts[0], std::time::Instant::now());
                        let r =
                            crate::world::build_kept(&m, store, vfs, &cell, k.2, Some(&mut kept))
                                .map_err(|e| e.to_string());
                        // Measurement only (since W2f; the error stream,
                        // the thread's pace, never an output): whether the
                        // build started from the graph the last one kept,
                        // and what the graph holds after it.
                        eprintln!(
                            "play: build ahead: square {:?} built in {:.2} s from {} graph, {} MiB kept after",
                            k.1,
                            began.elapsed().as_secs_f64(),
                            if kept.counts[0] > from_kept {
                                "the kept"
                            } else {
                                "an empty"
                            },
                            kept.memory_used() >> 20
                        );
                        r
                    });
                },
            )?);
        }
        Ok(())
    }

    /// Whether a kept walking world ([`Walker::load_with`]) was built with
    /// `options` about the cell of grid square `sq` of `space`.
    fn kept_square(
        &self,
        run: &View<'_, '_>,
        space: &FormKey,
        sq: [i32; 2],
        options: crate::world::Options,
    ) -> bool {
        let b = Budget::new(1 << 20);
        self.kept.iter().flatten().any(|(cell, o, built)| {
            *o == options
                && built.space == *space
                && fo4_scene::grid::grid_of(run.store, cell, &b).ok().flatten() == Some(sq)
        })
    }

    /// The options the walking worlds are built with.
    fn world_options(&self) -> crate::world::Options {
        let around = self
            .grid
            .as_ref()
            .map(|g| g.around)
            .or(self.doors.as_ref().map(|d| d.around))
            .unwrap_or(0);
        let follows = self.live.follows();
        crate::world::Options {
            around,
            live: follows,
            doors: self.doors.is_some(),
            collision: self.opts.collision,
            child_flag_agrees: self.opts.child_flag_agrees,
            marker_boxes: self.opts.marker_boxes,
            marker_box_layers: self.opts.marker_box_layers,
            marker_box_layer_records: self.opts.marker_box_layer_records,
            held_doors: self.opts.held_doors,
            held_at_load: self.opts.held_at_load,
            door_open: self.opts.door_open,
            door_skin_posed: self.opts.door_skin_posed,
            door_shut_leaf: self.opts.door_shut_leaf,
            stored_open: self.opts.door_stored_open,
            persistent: self.opts.persistent,
            light_movables: self.opts.light_movables,
            static_leaves: self.opts.static_leaves,
        }
    }

    /// Builds the walking world about `cell` in place of the present one
    /// (the live world's state applied again), or takes the one built ahead
    /// for it when there is one (`--play-build-ahead`: the same world a
    /// build here gives); returns its report.
    fn load_with(
        &mut self,
        run: &View<'_, '_>,
        cell: &FormKey,
        ahead: Option<crate::world::Built>,
    ) -> Result<String, String> {
        let (m, vfs) = run.sources;
        let follows = self.live.follows();
        let options = self.world_options();
        if let Some(f) = self.on_load.as_mut() {
            f(Some(cell));
        }
        // A walking world built again shows every source.
        self.sat_in = None;
        let same = |k: &Option<(FormKey, crate::world::Options, crate::world::Built)>| {
            k.as_ref()
                .is_some_and(|(c, o, _)| c == cell && *o == options)
        };
        let mut built = match self.kept.iter().position(same) {
            Some(i) => self.kept[i].clone().map(|k| k.2),
            None => None,
        };
        if built.is_none() {
            built = ahead;
        }
        if built.is_none() {
            let b = crate::world::build(m, run.store, vfs, cell, options);
            built = Some(b.map_err(|e| e.to_string())?);
        }
        let mut built = built.ok_or("PlayWalkWorld: no world")?;
        if !same(&self.kept[0]) {
            self.kept[1] = self.kept[0].take();
            self.kept[0] = Some((cell.clone(), options, built.clone()));
        }
        if let Some(f) = self.on_load.as_mut() {
            f(None);
        }
        self.log
            .borrow_mut()
            .light_passed
            .extend(built.light_passed.iter().cloned());
        self.land = built.land.clone();
        let stats = self.live.stats.clone();
        self.live = match built.live.take() {
            Some((dormant, info)) => Live::new(
                built.world,
                built.refs,
                dormant,
                info,
                built.space.clone(),
                self.nowait,
            )
            .map(|l| {
                l.with_child_flag_agrees(self.opts.child_flag_agrees)
                    .with_unpicked(&built.unpicked)
                    .with_held_doors(std::mem::take(&mut built.held))
                    .with_closed_at_load(persons_doors(
                        std::mem::take(&mut built.closed_at_load),
                        &self.opens,
                    ))
                    .with_open_pose(std::mem::take(&mut built.open_pose))
                    .with_drawn_still(std::mem::take(&mut built.drawn_still))
                    .with_open_leaves(std::mem::take(&mut built.open_leaves))
                    .with_stored_open(std::mem::take(&mut built.stored_open))
                    .with_leaves(std::mem::take(&mut built.leaves))
            }),
            None => Live::fixed(built.world, built.refs),
        }
        .map_err(|e| e.to_string())?;
        self.live.stats = stats;
        if follows {
            self.apply_state()?;
        }
        if self.boxes.is_some() {
            let boxes = if self.statics_out {
                built.boxes.without_kinds(&crate::rules::STATIC_KINDS)
            } else {
                built.boxes
            };
            self.boxes = Some(self.platform_boxes_out(boxes));
            self.boxes_changed += 1;
        }
        if let Some(d) = &mut self.doors {
            d.doors = built.doors;
        }
        let t = self.t;
        let here = norm(&built.space);
        for e in &mut self.elevators {
            if e.space == here {
                e.insert(self.live.space_mut(), t)
                    .map_err(|e| e.to_string())?;
            } else {
                e.leave();
            }
        }
        Ok(built.report)
    }
}

/// Wall seconds above which the walker's part of a slice is said on the
/// error stream with its phases (`play: slow slice ...`; measurement only:
/// a slice this long stands the window's play clock).
pub const SLOW_SLICE: f64 = 0.25;

/// The phases of one slice of the walker and their wall seconds, the
/// longest first, as one line.
pub fn phases_line(phases: &[(&str, f64)]) -> String {
    let mut p: Vec<&(&str, f64)> = phases.iter().filter(|(_, s)| *s >= 0.005).collect();
    p.sort_by(|a, b| b.1.total_cmp(&a.1));
    p.iter()
        .map(|(n, s)| format!("{n} {s:.2} s"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The walker's input while the run has the player over-encumbered
/// (`inventory_over_encumbered_it1_v1`): no running, and the keys' wish
/// scaled so the ground speed is
/// [`fo4_vm::invstore::OVER_ENCUMBERED_SPEED`] (IT1's 92.5 units a second)
/// at the walk speed given; a walk speed at or below it is kept.
pub fn over_encumbered_input(mut i: fo4_walk::Input, walk_speed: f64) -> fo4_walk::Input {
    i.run = false;
    let l = i.forward.hypot(i.right);
    if l > 1.0 {
        i.forward /= l;
        i.right /= l;
    }
    if walk_speed > fo4_vm::invstore::OVER_ENCUMBERED_SPEED {
        let f = fo4_vm::invstore::OVER_ENCUMBERED_SPEED / walk_speed;
        i.forward *= f;
        i.right *= f;
    }
    i
}

impl Driver for Walker {
    fn next(&mut self, run: &View<'_, '_>) -> Next {
        let started = std::time::Instant::now();
        let waited0 = self.waited;
        let mut phases: Vec<(&'static str, f64)> = Vec::new();
        let mut lap = std::time::Instant::now();
        let mut mark = |phases: &mut Vec<(&'static str, f64)>, name: &'static str| {
            phases.push((name, lap.elapsed().as_secs_f64()));
            lap = std::time::Instant::now();
        };
        let _ = self.visibility.update(run.vm);
        self.burden = run.vm.world.runstate.items.burden;
        mark(&mut phases, "visibility");
        let mut followed = self.build_elevators(run);
        mark(&mut phases, "platforms built");
        if followed.is_ok() {
            followed = self.follow_grid(run);
        }
        mark(&mut phases, "follow grid");
        if followed.is_ok() {
            followed = self.follow(run.vm);
        }
        mark(&mut phases, "live world");
        if followed.is_ok() {
            self.follow_elevators(run);
            // Asking changes nothing in the run: a failure leaves the
            // crossing to build in place, as before.
            if let Err(why) = self.ask_ride_doors_ahead(run) {
                eprintln!("play: build ahead: a ride's load doors not asked: {why}");
            }
            mark(&mut phases, "platforms followed");
            self.arrive();
            self.follow_player_places(run);
            if self.opts.pick_actors {
                self.follow_actor_places(run);
            }
            mark(&mut phases, "places");
        }
        let next = match self.door.take() {
            Some((door, to)) => Some((door, to, crate::rules::LOAD_DOOR)),
            None => self.moved.take(),
        };
        let crossed = match (followed, next) {
            (Err(why), _) => Some(Err(why)),
            (Ok(()), Some((door, to, rule))) => Some(self.cross(run, door, to, rule)),
            (Ok(()), None) => None,
        };
        mark(&mut phases, "crossing");
        let t0 = self.t;
        let slow = |phases: &[(&str, f64)], waited: f64| {
            let all = started.elapsed().as_secs_f64() - waited;
            if all > SLOW_SLICE {
                eprintln!(
                    "play: slow slice at {t0:.3} s: the walker {all:.2} s ({}; waits for commands left out)",
                    phases_line(phases)
                );
            }
        };
        let stats = self.live.stats.clone();
        if self.live.follows() {
            self.log.borrow_mut().live = Some(stats);
        }
        match crossed {
            Some(Ok(n)) => {
                slow(&phases, self.waited - waited0);
                return n;
            }
            Some(Err(why)) => {
                self.log.borrow_mut().activations.push((
                    self.t,
                    [0.0; 3],
                    [0.0; 3],
                    Err(format!("the walker stopped: {why}")),
                ));
                return Next::Stop;
            }
            None => {}
        }
        let first = run
            .vm
            .world
            .place
            .track
            .as_ref()
            .and_then(|t| t.points.first());
        let waited1 = self.waited;
        let stepped = self.step(run.now(), first);
        mark(&mut phases, "steps");
        if let Some(p) = phases.last_mut() {
            p.1 -= self.waited - waited1;
        }
        slow(&phases, self.waited - waited0);
        match stepped {
            Ok(n) => n,
            Err(why) => {
                self.log.borrow_mut().activations.push((
                    self.t,
                    [0.0; 3],
                    [0.0; 3],
                    Err(format!("the walker stopped: {why}")),
                ));
                Next::Stop
            }
        }
    }
}

/// What a hand-over of the build-ahead thread adds to its line (W2c, on the
/// error stream only: the thread's pace, never an output): the wall seconds
/// from the ask to the hand-over and the build's own on the thread.
fn ahead_parts<K, T>(a: &crate::ahead::Ahead<K, T>) -> String
where
    K: PartialEq + Clone + Send + 'static,
    T: Send + 'static,
{
    // Since W2g: the builds of ended rounds the thread skipped so far.
    let skipped = a.skipped.load(std::sync::atomic::Ordering::Relaxed);
    let skipped = if skipped > 0 {
        format!("; {skipped} builds of ended rounds skipped so far")
    } else {
        String::new()
    };
    match (a.last_asked, a.last_seconds) {
        (Some(asked), Some(build)) => {
            format!(" (asked {asked:.2} s before, its build {build:.2} s on the thread{skipped})")
        }
        (None, Some(build)) => format!(" (its build {build:.2} s on the thread{skipped})"),
        _ => String::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_slice_names_its_phases_longest_first() {
        let line = phases_line(&[
            ("visibility", 0.001),
            ("follow grid", 0.4),
            ("live world", 0.7),
        ]);
        assert_eq!(line, "live world 0.70 s, follow grid 0.40 s");
    }

    #[test]
    fn the_closed_at_load_reading_keeps_the_doors_the_person_opens() {
        let k = |n: u32| FormKey {
            plugin: "a.esm".into(),
            object_id: n,
        };
        let closed: std::collections::BTreeSet<FormKey> = [k(1), k(2)].into();
        let opens = [FormKey {
            plugin: "A.ESM".into(),
            object_id: 2,
        }];
        assert_eq!(persons_doors(closed.clone(), &opens), [k(2)].into());
        assert!(persons_doors(closed, &[]).is_empty());
    }
    use fo4_core::Budget;

    fn k(n: u32) -> FormKey {
        FormKey {
            plugin: "a.esm".into(),
            object_id: n,
        }
    }

    #[test]
    fn a_moveto_with_zero_offsets_and_a_settled_target_is_a_place() {
        let at = fo4_vm::track::Spot::At {
            space: k(1),
            pos: [1.0, 2.0, 3.0],
            facing: Some(90.0),
            record: Some(k(7)),
        };
        let m = fo4_vm::track::PlayerMove {
            t: 4.0,
            target: at.clone(),
            zero_offsets: true,
        };
        let (key, to, rule) = move_place(&m).unwrap();
        assert_eq!(key, k(7));
        assert_eq!(
            (to.to, to.space, to.pos),
            (k(7), norm(&k(1)), [1.0, 2.0, 3.0])
        );
        assert_eq!(rule, crate::rules::PLAYER_MOVETO);
        let off = fo4_vm::track::PlayerMove {
            zero_offsets: false,
            ..m.clone()
        };
        assert!(move_place(&off).unwrap_err().contains("offsets"));
        let open = fo4_vm::track::PlayerMove {
            target: fo4_vm::track::Spot::Open("no track"),
            ..m
        };
        assert!(move_place(&open).unwrap_err().contains("no track"));
    }

    #[test]
    fn a_sit_is_followed_only_into_another_space() {
        let (key, to, rule) = sit_place(k(5), Ok((k(2), [1.0, 2.0, 3.0])), Some(&k(1))).unwrap();
        assert_eq!(
            (key, to.space, to.pos, rule),
            (k(5), k(2), [1.0, 2.0, 3.0], crate::rules::PLAYER_SIT)
        );
        assert!(sit_place(k(5), Ok((k(2), [0.0; 3])), None).is_ok());
        let same = sit_place(k(5), Ok((k(1), [0.0; 3])), Some(&k(1))).unwrap_err();
        assert!(same.contains("the walker's space"), "{same}");
        let open = sit_place(k(5), Err("unplaced".into()), Some(&k(1))).unwrap_err();
        assert!(open.contains("unplaced"), "{open}");
    }

    #[test]
    fn the_last_place_in_the_runs_order_wins() {
        let place = |n: u32, rule: &'static str| {
            Ok((
                k(n),
                LoadDoor {
                    to: k(n),
                    space: k(1),
                    pos: [0.0; 3],
                    rot: [0.0; 3],
                },
                rule,
            ))
        };
        assert_eq!(latest_place(Vec::new()), (None, Vec::new()));
        // A MoveTo, then a sit 0.04 s later, given out of order; one
        // refusal in between.
        let found = vec![
            (2.04, place(9, crate::rules::PLAYER_SIT)),
            (2.0, place(8, crate::rules::PLAYER_MOVETO)),
            (2.02, Err("not followed".to_string())),
        ];
        let (last, notes) = latest_place(found);
        let (t, (key, _, rule)) = last.unwrap();
        assert_eq!((t, key, rule), (2.04, k(9), crate::rules::PLAYER_SIT));
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0], (2.02, "not followed".to_string()));
        assert_eq!(notes[1].0, 2.0);
        assert!(notes[1]
            .1
            .starts_with("replaced by a later place at 2.04 s"));
        // Equal seconds keep the run's order.
        let (last, _) = latest_place(vec![
            (3.0, place(1, crate::rules::PLAYER_MOVETO)),
            (3.0, place(2, crate::rules::PLAYER_SIT)),
        ]);
        assert_eq!(last.unwrap().1 .0, k(2));
    }

    #[test]
    fn the_collision_switches_are_off_by_default_and_name_their_rules() {
        let o = Options::default();
        assert!(!o.collision.any());
        assert_eq!(crate::world::Options::default().collision, o.collision);
        assert!(!o.child_flag_agrees && !crate::world::Options::default().child_flag_agrees);
        assert!(collision_rules(&o).is_empty());
        assert!(!o.door_open && !crate::world::Options::default().door_open);
        let doors = collision_rules(&Options {
            door_open: true,
            ..Options::default()
        });
        assert!(doors.contains(crate::rules::DOOR_OPEN_COLLISION));
        assert!(doors.contains(fo4_scene::hypotheses::ANIMATED_COLLISION_AS_STORED));
        assert!(doors.contains(crate::rules::ELEVATOR_RIGID));
        let w = Walker::new(
            floor(),
            Vec::new(),
            Script::parse("1 forward on").unwrap(),
            o,
        )
        .unwrap();
        assert!(w.log.borrow().rules.is_empty());
        let on = Options {
            collision: fo4_scene::readiness::Switches {
                off_chain: true,
                reference_alpha: true,
                static_fields: false,
                activator_fields: false,
                furniture_fields: false,
                furniture_at_rest: false,
            },
            child_flag_agrees: true,
            ..Options::default()
        };
        let w = Walker::new(
            floor(),
            Vec::new(),
            Script::parse("1 forward on").unwrap(),
            on,
        )
        .unwrap();
        let rules: Vec<&str> = w.log.borrow().rules.iter().copied().collect();
        let mut want = vec![
            fo4_scene::hypotheses::COLLISION_OFF_CHAIN,
            fo4_scene::hypotheses::REFERENCE_ALPHA_COLLISION,
            fo4_scene::hypotheses::ENABLE_CHILD_FLAG_AGREES,
        ];
        want.sort();
        assert_eq!(rules, want);
    }

    fn floor() -> World {
        let b = Budget::new(1 << 24);
        let mut w = World::new();
        let (lo, hi) = (-2000.0, 2000.0);
        w.add_triangles(
            &[
                [[lo, lo, 0.0], [hi, lo, 0.0], [hi, hi, 0.0]],
                [[lo, lo, 0.0], [hi, hi, 0.0], [lo, hi, 0.0]],
            ],
            "floor",
            &b,
        )
        .unwrap();
        // A post at x = 300 with a reference of its own.
        w.add_sphere([300.0, 0.0, 120.0], 20.0, "post", &b).unwrap();
        w.rebuild(256.0, &b).unwrap();
        w
    }

    fn key(n: u32) -> FormKey {
        FormKey {
            plugin: "a.esm".into(),
            object_id: n,
        }
    }

    #[test]
    fn over_encumbered_walks_at_the_measured_speed_whatever_the_keys() {
        let w = floor();
        let mut params = fo4_walk::Params::PROVISIONAL;
        params.walk_speed = 300.0;
        let settings = fo4_walk::Settings::DEFAULT;
        let ticks = (1.0 / settings.tick).round() as usize;
        for (forward, right, run) in [(1.0, 0.0, false), (1.0, 1.0, true), (0.0, -1.0, true)] {
            let mut c = fo4_walk::Character::new(params, settings, [0.0, -500.0, 0.0]).unwrap();
            c.settle(&w, 600);
            let start = c.feet;
            let input = over_encumbered_input(
                fo4_walk::Input {
                    forward,
                    right,
                    heading: std::f64::consts::FRAC_PI_2,
                    run,
                },
                params.walk_speed,
            );
            assert!(!input.run);
            for _ in 0..ticks {
                c.tick(&w, input);
            }
            let moved = (c.feet[0] - start[0]).hypot(c.feet[1] - start[1]);
            assert!(
                (moved - fo4_vm::invstore::OVER_ENCUMBERED_SPEED).abs() < 1e-6,
                "{moved}"
            );
        }
        // A walk speed already below the measured one is kept.
        let slow = over_encumbered_input(
            fo4_walk::Input {
                forward: 1.0,
                ..fo4_walk::Input::default()
            },
            80.0,
        );
        assert_eq!(slow.forward, 1.0);
    }

    fn slices(w: &mut Walker, start: &Point) -> Vec<Slice> {
        let mut out = Vec::new();
        let mut now = start.t;
        for _ in 0..10_000 {
            match w.step(now, Some(start)).unwrap() {
                Next::Slice(s) => {
                    now = s.until;
                    out.push(s);
                }
                Next::Finish => return out,
                Next::Stop => panic!("stopped"),
            }
        }
        panic!("no end")
    }

    #[test]
    fn the_script_walks_the_walker_and_keeps_its_seconds() {
        let script =
            Script::parse("0 face 0\n1 forward on\n2.005 forward off\n2.5 activate\n3 end\n")
                .unwrap();
        let opts = Options {
            reach: Some(250.0),
            ..Options::default()
        };
        let refs = vec![None, Some(key(7))];
        let mut w = Walker::new(floor(), refs, script, opts).unwrap();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let s = slices(&mut w, &start);
        // The walker settled on the floor: a point at second 0.
        assert_eq!(s[0].points[0].t, 0.0);
        assert!(s[0].points[0].pos[2].abs() < 1e-6);
        // It stood until the command at 1 s (one slice, no point).
        assert!(s.iter().any(|x| x.points.is_empty() && x.until == 1.0));
        let pts: Vec<&Point> = s.iter().flat_map(|x| &x.points).collect();
        // The stand's end, then the moves; every second the input names is kept.
        assert!(pts.iter().any(|p| p.t == 1.0 && p.pos[0] == 0.0));
        assert!(pts.iter().any(|p| p.t == 2.005));
        let last = pts.last().unwrap();
        assert_eq!(last.t, 2.005);
        // 1.005 s at the provisional walking speed.
        let speed = Params::PROVISIONAL.walk_speed;
        assert!((last.pos[0] - 1.005 * speed).abs() < 1e-6, "{last:?}");
        // Seconds never go back and slices end where their points end.
        for x in &s {
            assert!(x.points.iter().all(|p| p.t <= x.until));
        }
        // The activation at 2.5 s meets the post's sphere (its reference).
        let acts: Vec<&Act> = s.iter().flat_map(|x| &x.actions).collect();
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].at, 2.5);
        assert_eq!(acts[0].reference, key(7));
        let log = w.log.borrow();
        assert_eq!(log.activations.len(), 1);
        assert!(log.rules.contains(crate::rules::ACTIVATE_RAY));
    }

    #[test]
    fn joined_slices_give_the_same_points_and_actions() {
        let text = "0 face 0\n1 forward on\n1.5 turn 30\n2.005 forward off\n2.5 activate\n3 toward 100 50\n5 end\n";
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let run = |slice: f64| {
            let opts = Options {
                reach: Some(250.0),
                slice,
                ..Options::default()
            };
            let mut w = Walker::new(
                floor(),
                vec![None, Some(key(7))],
                Script::parse(text).unwrap(),
                opts,
            )
            .unwrap();
            let s = slices(&mut w, &start);
            let n = s.len();
            let pts: Vec<Point> = s.iter().flat_map(|x| x.points.clone()).collect();
            let acts: Vec<Act> = s.iter().flat_map(|x| x.actions.clone()).collect();
            (n, pts, acts)
        };
        let (n1, p1, a1) = run(0.0);
        let (n2, p2, a2) = run(0.25);
        assert_eq!(p1, p2);
        assert_eq!(a1, a2);
        assert!(n2 * 3 < n1, "{n1} {n2}");
    }

    /// The holds a [`Window`] was handed, with its clock at each.
    type Handed = Rc<RefCell<Vec<(f64, Option<Held>)>>>;

    /// A person at a window, without the window: frames of uneven length
    /// (some as long as a busy run lets the window's clock run ahead),
    /// commands stamped at the second the frame ends as the window stamps
    /// them, the horizon moved as the window's clock moves; the events the
    /// walker received kept as the text a recording writes.
    struct Window {
        plan: Vec<(f64, Vec<Command>)>,
        frame: usize,
        clock: f64,
        written: Rc<RefCell<String>>,
        waits: Rc<RefCell<u64>>,
        /// Platforms handed over before a wait.
        platforms: Rc<RefCell<u64>>,
        /// The holds handed over before a wait, with the window's clock.
        held: Handed,
    }

    impl Arrivals for Window {
        fn wait(&mut self, until: f64, _: f64, _: Option<[f64; 3]>) -> Option<(Vec<Event>, f64)> {
            *self.waits.borrow_mut() += 1;
            let mut out = Vec::new();
            while self.clock < until {
                let (dt, commands) = self
                    .plan
                    .get(self.frame)
                    .cloned()
                    .unwrap_or((1.0 / 60.0, Vec::new()));
                self.frame += 1;
                self.clock += dt;
                for command in commands {
                    out.push(Event {
                        t: self.clock,
                        command,
                    });
                }
            }
            let mut w = self.written.borrow_mut();
            for e in &out {
                w.push_str(&format!("{e}\n"));
            }
            Some((out, self.clock))
        }

        fn platforms(&mut self, _: Vec<crate::elevator::Platform>) {
            *self.platforms.borrow_mut() += 1;
        }

        fn held(&mut self, held: Option<Held>) {
            self.held.borrow_mut().push((self.clock, held));
        }
    }

    /// Frames of uneven length from a fixed pseudo-random sequence, and the
    /// commands a person gives: looks with the mouse while walking, keys
    /// held and let go, running, strafing, the activation, the end.
    fn person_plan() -> Vec<(f64, Vec<Command>)> {
        use crate::input::Key;
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut plan = Vec::new();
        for n in 0..260_u32 {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let r = (seed >> 33) as f64 / f64::from(1u32 << 31);
            // Mostly 60 to 200 frames a second, now and then a long frame.
            let dt = if n % 37 == 36 {
                0.25
            } else {
                0.005 + 0.012 * r
            };
            let mut c = Vec::new();
            match n {
                3 => c.extend([Command::Face(10.0 + r), Command::Pitch(-5.0 - r)]),
                12 => c.push(Command::Key(Key::Forward, true)),
                20..=60 => c.push(Command::Face(10.0 + 0.37 * f64::from(n - 19) + r)),
                70 => c.push(Command::Key(Key::Run, true)),
                90 => c.push(Command::Key(Key::Left, true)),
                110 => c.extend([
                    Command::Key(Key::Left, false),
                    Command::Key(Key::Run, false),
                ]),
                130 => c.extend([Command::Key(Key::Forward, false), Command::Face(0.0)]),
                131 => c.push(Command::Activate),
                170 => c.push(Command::Key(Key::Back, true)),
                185 => c.extend([Command::Key(Key::Right, true), Command::Pitch(3.0)]),
                200 => c.extend([
                    Command::Key(Key::Back, false),
                    Command::Key(Key::Right, false),
                ]),
                201 => c.push(Command::Activate),
                250 => c.push(Command::End),
                _ => {}
            }
            plan.push((dt, c));
        }
        plan
    }

    #[test]
    fn commands_that_arrive_drive_the_walker_as_their_recording_does() {
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let opts = Options {
            reach: Some(400.0),
            slice: 0.25,
            stand: Some(0.1),
            ..Options::default()
        };
        let refs = vec![None, Some(key(7))];
        let written = Rc::new(RefCell::new(String::new()));
        let waits = Rc::new(RefCell::new(0));
        let handed = Rc::new(RefCell::new(0));
        let window = Window {
            plan: person_plan(),
            frame: 0,
            clock: 0.0,
            written: written.clone(),
            waits: waits.clone(),
            platforms: handed.clone(),
            held: Rc::new(RefCell::new(Vec::new())),
        };
        let mut live = Walker::new(floor(), refs.clone(), Script::default(), opts)
            .unwrap()
            .with_arrivals(Box::new(window))
            .unwrap();
        let a = slices(&mut live, &start);
        // The recording, read back as a scripted input.
        let text = written.borrow().clone();
        let script = Script::parse(&text).unwrap();
        assert!(script.events.len() > 50, "{text}");
        assert_eq!(script.end(), script.events.last().map(|e| e.t));
        let mut replay = Walker::new(floor(), refs, script, opts).unwrap();
        let b = slices(&mut replay, &start);
        // The same slices: points, seconds and activations, bit for bit.
        assert_eq!(a, b);
        let (la, lb) = (live.log.borrow(), replay.log.borrow());
        assert_eq!(la.track, lb.track);
        assert_eq!(la.looks, lb.looks);
        assert_eq!(
            (la.ticks, la.slices, la.standing_slices, la.points),
            (lb.ticks, lb.slices, lb.standing_slices, lb.points)
        );
        assert_eq!(la.activations.len(), 2);
        // It walked, stood, and the walker waited for the window often.
        assert!(la.points > 20 && la.standing_slices > 5, "{la:?}");
        assert!(*waits.borrow() > 50);
        // No named platform: none handed to the window.
        assert_eq!(*handed.borrow(), 0);
        // Standing slices last 0.1 s at most.
        let mut now = 0.0;
        for s in &a {
            if s.points.is_empty() && s.actions.is_empty() {
                assert!(s.until - now <= 0.1 + 1e-12, "{} {}", now, s.until);
            }
            now = s.until;
        }
    }

    /// The window's frame loop without the window (spec/play.md, One step
    /// for everything that moves): frames presented `frames` seconds
    /// apart (the pattern cycled) move the play clock as the window's gate
    /// moves it, and a recorded input's commands are handed to the walker
    /// as the clock passes their seconds, as the gate hands a record's
    /// commands (`--play-keys-after`) and a person's.
    struct FrameLoop {
        frames: Vec<f64>,
        next: usize,
        clock: f64,
        record: std::collections::VecDeque<Event>,
        presented: Rc<RefCell<u64>>,
    }

    impl Arrivals for FrameLoop {
        fn wait(&mut self, until: f64, _: f64, _: Option<[f64; 3]>) -> Option<(Vec<Event>, f64)> {
            while self.clock < until {
                self.clock += self.frames[self.next % self.frames.len()];
                self.next += 1;
                *self.presented.borrow_mut() += 1;
            }
            let mut out = Vec::new();
            while self.record.front().is_some_and(|e| e.t <= self.clock) {
                out.extend(self.record.pop_front());
            }
            Some((out, self.clock))
        }
    }

    /// What a run is given and what its triggers read, as text: each
    /// slice (points with their seconds and places, the second it reaches,
    /// the activations), the walker's hold and stall after it, the track
    /// as `play-track.txt` writes it, the walker's counts and the seconds
    /// two trigger boxes hold the player (`fo4_vm::track::intervals`, the
    /// run's own crossing reading).
    fn run_text(w: &mut Walker, start: &Point) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let mut now = start.t;
        for _ in 0..10_000 {
            match w.step(now, Some(start)).unwrap() {
                Next::Slice(s) => {
                    now = s.until;
                    let _ = writeln!(out, "{s:?} held {:?} stall {:?}", w.held(), w.stall);
                }
                Next::Finish => break,
                Next::Stop => panic!("stopped"),
            }
        }
        let log = w.log.borrow();
        out.push_str(&crate::report::track_text(&log.track));
        let _ = writeln!(
            out,
            "ticks {} points {} blocked {} looks {:?}",
            log.ticks, log.points, log.blocked, log.looks
        );
        let track = fo4_vm::track::Track {
            points: log.track.clone(),
        };
        for (n, (centre, half)) in [([200.0, 0.0, 0.0], 60.0), ([-150.0, 150.0, 0.0], 90.0)]
            .into_iter()
            .enumerate()
        {
            let v = fo4_vm::track::Volume {
                key: key(20 + n as u32),
                space: key(1),
                frame: fo4_scene::transform::Transform {
                    translation: centre,
                    ..fo4_scene::transform::Transform::IDENTITY
                },
                shape: fo4_vm::track::Shape::Box([half, half, 200.0]),
            };
            let _ = writeln!(
                out,
                "trigger {n}: {:?}",
                fo4_vm::track::intervals(&track, &v, None)
            );
        }
        out
    }

    /// The same recorded input through the frame loop at 30, 60 and 144
    /// frames a second and at uneven frames (some as long as the window
    /// lets one frame be) gives the run the same slices, positions,
    /// seconds, holds, activations and trigger crossings, byte for byte,
    /// as the input read whole from its file: the walker advances on its
    /// own step, and the frames decide only how far it may go and when.
    #[test]
    fn one_record_gives_one_run_at_every_frame_rate() {
        let text = "0 face 0\n0.2 pitch -3\n0.35 forward on\n4.6 forward off\n4.8 activate\n\
                    5.03 face 90\n5.2 run on\n5.21 forward on\n5.9 left on\n6.4 left off\n\
                    6.41 run off\n6.9 forward off\n7.2 toward -200 150\n13.3 face 200\n\
                    13.5 back on\n14.25 back off\n14.3 right on\n14.9 right off\n15.5 end\n";
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let opts = Options {
            reach: Some(250.0),
            slice: 0.25,
            stand: Some(0.1),
            held_cue: true,
            ..Options::default()
        };
        let refs = vec![None, Some(key(7))];
        let script = Script::parse(text).unwrap();
        let mut whole = Walker::new(floor(), refs.clone(), script.clone(), opts).unwrap();
        let expected = run_text(&mut whole, &start);
        // It walked into the post and was held, ran, stood and met the
        // post with the activation; both boxes were entered.
        assert!(expected.contains("held Some"), "{expected}");
        assert!(expected.contains("action: Activate"), "{expected}");
        assert!(!expected.contains("trigger 0: []"), "{expected}");
        assert!(!expected.contains("trigger 1: []"), "{expected}");
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let uneven: Vec<f64> = (0..97)
            .map(|n| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let r = (seed >> 33) as f64 / f64::from(1u32 << 31);
                if n % 23 == 22 {
                    0.25
                } else {
                    0.003 + 0.05 * r
                }
            })
            .collect();
        let mut presented = Vec::new();
        for frames in [
            vec![1.0 / 30.0],
            vec![1.0 / 60.0],
            vec![1.0 / 144.0],
            uneven,
        ] {
            let count = Rc::new(RefCell::new(0));
            let source = FrameLoop {
                frames,
                next: 0,
                clock: 0.0,
                record: script.events.iter().copied().collect(),
                presented: count.clone(),
            };
            let mut w = Walker::new(floor(), refs.clone(), Script::default(), opts)
                .unwrap()
                .with_arrivals(Box::new(source))
                .unwrap();
            let got = run_text(&mut w, &start);
            assert_eq!(got, expected);
            presented.push(*count.borrow());
        }
        // The frame loops presented different numbers of frames.
        assert!(
            presented[0] * 4 < presented[2] && presented[0] < presented[1],
            "{presented:?}"
        );
    }

    /// A window that closed its source (its graphics device lost, the
    /// window closed) while the run went on leaves a record of the
    /// commands it gave and `closed` at the last second it let the run
    /// know: the record read whole replays to the same slices, track and
    /// stop (the walker needs a command past that second and finds the
    /// source closed), whatever the second the window closed at.
    #[test]
    fn a_record_closed_where_the_window_stopped_replays_to_the_same_stop() {
        struct Closing {
            inner: FrameLoop,
            close: f64,
            given: Rc<RefCell<(Vec<Event>, f64)>>,
        }
        impl Arrivals for Closing {
            fn wait(
                &mut self,
                until: f64,
                at: f64,
                feet: Option<[f64; 3]>,
            ) -> Option<(Vec<Event>, f64)> {
                if self.inner.clock >= self.close {
                    return None;
                }
                let got = self.inner.wait(until, at, feet)?;
                let mut g = self.given.borrow_mut();
                g.0.extend(got.0.iter().copied());
                g.1 = got.1;
                Some(got)
            }
        }
        fn until_stop(w: &mut Walker, start: &Point) -> String {
            use std::fmt::Write as _;
            let mut out = String::new();
            let mut now = start.t;
            for _ in 0..10_000 {
                match w.step(now, Some(start)) {
                    Ok(Next::Slice(s)) => {
                        now = s.until;
                        let _ = writeln!(out, "{s:?} held {:?}", w.held());
                    }
                    Ok(n) => {
                        let _ = writeln!(out, "{n:?}");
                        break;
                    }
                    Err(e) => {
                        let _ = writeln!(out, "error {e}");
                        break;
                    }
                }
            }
            out.push_str(&crate::report::track_text(&w.log.borrow().track));
            out
        }
        let text = "0 face 0\n0.2 pitch -3\n0.35 forward on\n4.6 forward off\n4.8 activate\n\
                    5.03 face 90\n5.2 run on\n5.21 forward on\n5.9 left on\n6.4 left off\n\
                    6.41 run off\n6.9 forward off\n7.2 toward -200 150\n13.3 face 200\n";
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let opts = Options {
            reach: Some(250.0),
            slice: 0.25,
            stand: Some(0.1),
            held_cue: true,
            ..Options::default()
        };
        let refs = vec![None, Some(key(7))];
        let script = Script::parse(text).unwrap();
        for (close, frame) in [(5.5, 1.0 / 30.0), (9.07, 1.0 / 144.0), (0.5, 0.0213)] {
            let given = Rc::new(RefCell::new((Vec::new(), f64::NEG_INFINITY)));
            let source = Closing {
                inner: FrameLoop {
                    frames: vec![frame],
                    next: 0,
                    clock: 0.0,
                    record: script.events.iter().copied().collect(),
                    presented: Rc::new(RefCell::new(0)),
                },
                close,
                given: given.clone(),
            };
            let mut live = Walker::new(floor(), refs.clone(), Script::default(), opts)
                .unwrap()
                .with_arrivals(Box::new(source))
                .unwrap();
            let seen = until_stop(&mut live, &start);
            assert!(seen.contains(SOURCE_CLOSED), "{seen}");
            let (events, horizon) = given.borrow().clone();
            let record: String = events
                .iter()
                .map(|e| format!("{e}\n"))
                .chain([format!("{horizon} closed\n")])
                .collect();
            let mut replay =
                Walker::new(floor(), refs.clone(), Script::parse(&record).unwrap(), opts).unwrap();
            assert_eq!(until_stop(&mut replay, &start), seen, "closed at {close}");
        }
    }

    #[test]
    fn arriving_commands_need_the_standing_slice_and_no_script() {
        struct Never;
        impl Arrivals for Never {
            fn wait(&mut self, _: f64, _: f64, _: Option<[f64; 3]>) -> Option<(Vec<Event>, f64)> {
                None
            }
        }
        let w = Walker::new(floor(), vec![], Script::default(), Options::default()).unwrap();
        assert!(w.with_arrivals(Box::new(Never)).is_err());
        let opts = Options {
            stand: Some(0.1),
            ..Options::default()
        };
        let w = Walker::new(floor(), vec![], Script::parse("1 end").unwrap(), opts).unwrap();
        assert!(w.with_arrivals(Box::new(Never)).is_err());
        assert!(Walker::new(
            floor(),
            vec![],
            Script::default(),
            Options {
                stand: Some(0.0),
                ..Options::default()
            }
        )
        .is_err());
        // A source that closes stops the walker.
        let mut w = Walker::new(floor(), vec![], Script::default(), opts)
            .unwrap()
            .with_arrivals(Box::new(Never))
            .unwrap();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        assert_eq!(w.step(0.0, Some(&start)).unwrap_err(), SOURCE_CLOSED);
    }

    #[test]
    fn a_door_standing_open_is_shown_open_and_the_persons_activation_toggles_it() {
        // `play_door_activation_toggles_v1`.
        let pose: std::collections::BTreeSet<FormKey> = [key(3)].into();
        let walker = |toggle: bool| {
            let opts = Options {
                reach: Some(250.0),
                held_doors: true,
                door_open: true,
                door_toggle: toggle,
                ..Options::default()
            };
            let script = Script::parse("1 end\n").unwrap();
            let live = Live::fixed(floor(), vec![])
                .unwrap()
                .with_open_pose(pose.clone());
            Walker::new(World::new(), vec![], script, opts)
                .unwrap()
                .with_live(live, false)
        };
        // A door standing in its open pose is shown open (no box) with the
        // switch, not without.
        let on = walker(true);
        assert_eq!(
            on.held_door_states(),
            std::collections::BTreeMap::from([(key(3), false)])
        );
        assert!(on.log.borrow().rules.contains(crate::rules::DOOR_TOGGLE));
        assert!(walker(false).held_door_states().is_empty());
        // Shown open and standing open: E closes it.
        let states = on.held_door_states();
        assert_eq!(door_toggle(&states, None, &key(3), false), Some(false));
        // Its box standing because the person closed it: E opens it.
        let closed = std::collections::BTreeMap::from([(key(3), true)]);
        let d = crate::live::DoorState {
            person_closed: true,
            ..Default::default()
        };
        assert_eq!(door_toggle(&closed, Some(&d), &key(3), false), Some(true));
        // Held by the run's scripts, not the person: E as before.
        let d = crate::live::DoorState {
            open: Some(false),
            blocked: Some(true),
            person_closed: false,
        };
        assert_eq!(door_toggle(&closed, Some(&d), &key(3), false), None);
        // A door the reading never showed, or no door: E as before.
        assert_eq!(door_toggle(&states, None, &key(4), false), None);
        // A held door whose box left (the house's front door opened by the
        // person or a script), shown open: E closes it too.
        let released = std::collections::BTreeMap::from([(key(5), false)]);
        let opened = crate::live::DoorState {
            open: Some(true),
            blocked: Some(true),
            person_closed: false,
        };
        assert_eq!(
            door_toggle(&released, Some(&opened), &key(5), false),
            Some(false)
        );
        // `play_door_toggle_blocked_unchanged_v1`: the same door, its
        // activation blocked by the run, is left as it stands.
        assert_eq!(door_toggle(&released, Some(&opened), &key(5), true), None);
        assert!(door_blocked(Some(&opened)));
        // Unblocked again: E closes it under the switch too.
        let unblocked = crate::live::DoorState {
            blocked: Some(false),
            ..opened
        };
        assert_eq!(
            door_toggle(&released, Some(&unblocked), &key(5), true),
            Some(false)
        );
        assert!(!door_blocked(None) && !door_blocked(Some(&unblocked)));
    }

    #[test]
    fn a_door_storing_open_by_default_is_shown_open_with_its_switch() {
        // `play_door_stored_open_v1`.
        let walker = |stored: bool| {
            let opts = Options {
                reach: Some(250.0),
                held_doors: true,
                door_open: true,
                door_toggle: true,
                door_stored_open: stored,
                ..Options::default()
            };
            let live = Live::fixed(floor(), vec![])
                .unwrap()
                .with_stored_open([key(8)].into());
            Walker::new(
                World::new(),
                vec![],
                Script::parse("1 end\n").unwrap(),
                opts,
            )
            .unwrap()
            .with_live(live, false)
        };
        let on = walker(true);
        assert_eq!(
            on.held_door_states(),
            std::collections::BTreeMap::from([(key(8), false)])
        );
        assert!(on
            .log
            .borrow()
            .rules
            .contains(crate::rules::DOOR_STORED_OPEN));
        assert!(walker(false).held_door_states().is_empty());
        assert!(!walker(false)
            .log
            .borrow()
            .rules
            .contains(crate::rules::DOOR_STORED_OPEN));
        // Shown open: E closes it.
        assert_eq!(
            door_toggle(&on.held_door_states(), None, &key(8), true),
            Some(false)
        );
    }

    #[test]
    fn closing_a_door_the_person_opens_gives_the_run_the_activation_alone() {
        // `play_door_activation_toggles_v1` with `play_activate_opens_v1`:
        // the post (reference 7) stands for a door the person opens, shown
        // open; E closes it and the run gets no open.
        let script =
            Script::parse("0 face 0\n1 forward on\n2.005 forward off\n2.5 activate\n3 end\n")
                .unwrap();
        let run = |toggle: bool| {
            let opts = Options {
                reach: Some(250.0),
                held_doors: true,
                door_open: true,
                door_toggle: toggle,
                ..Options::default()
            };
            let live = Live::fixed(floor(), vec![None, Some(key(7))])
                .unwrap()
                .with_open_pose([norm(&key(7))].into());
            let mut w = Walker::new(World::new(), vec![], script.clone(), opts)
                .unwrap()
                .with_live(live, false)
                .with_opens(vec![key(7)]);
            w.state = RunState::reading_doors(true);
            let start = Point {
                t: 0.0,
                space: key(1),
                pos: [0.0, 0.0, 5.0],
                facing: None,
            };
            let acts: Vec<PlayerAction> = slices(&mut w, &start)
                .into_iter()
                .flat_map(|x| x.actions)
                .map(|a| a.action)
                .collect();
            let closed = w
                .state
                .doors
                .get(&norm(&key(7)))
                .is_some_and(|d| d.person_closed);
            (acts, closed)
        };
        assert_eq!(run(true), (vec![PlayerAction::Activate], true));
        // Without the switch: the activation and the open, as before.
        assert_eq!(
            run(false),
            (vec![PlayerAction::Activate, PlayerAction::Open], false)
        );
    }

    #[test]
    fn a_blocked_open_door_is_left_as_it_stands_and_given_no_open() {
        // `play_door_toggle_blocked_unchanged_v1`: the post (reference 7)
        // stands for the house's front door after the evacuation's script
        // blocked its activation and opened it.
        let script =
            Script::parse("0 face 0\n1 forward on\n2.005 forward off\n2.5 activate\n3 end\n")
                .unwrap();
        let run = |blocked_unchanged: bool| {
            let opts = Options {
                reach: Some(250.0),
                held_doors: true,
                door_open: true,
                door_toggle: true,
                door_toggle_blocked: blocked_unchanged,
                ..Options::default()
            };
            let live = Live::fixed(floor(), vec![None, Some(key(7))])
                .unwrap()
                .with_open_pose([norm(&key(7))].into());
            let mut w = Walker::new(World::new(), vec![], script.clone(), opts)
                .unwrap()
                .with_live(live, false)
                .with_opens(vec![key(7)]);
            w.state = RunState::reading_doors(true);
            w.state.doors.insert(
                norm(&key(7)),
                crate::live::DoorState {
                    open: Some(true),
                    blocked: Some(true),
                    person_closed: false,
                },
            );
            let start = Point {
                t: 0.0,
                space: key(1),
                pos: [0.0, 0.0, 5.0],
                facing: None,
            };
            let acts: Vec<PlayerAction> = slices(&mut w, &start)
                .into_iter()
                .flat_map(|x| x.actions)
                .map(|a| a.action)
                .collect();
            let closed = w
                .state
                .doors
                .get(&norm(&key(7)))
                .is_some_and(|d| d.person_closed);
            let rule = w
                .log
                .borrow()
                .rules
                .contains(crate::rules::DOOR_TOGGLE_BLOCKED);
            (acts, closed, rule)
        };
        // With the switch: the activation alone, the door left open.
        assert_eq!(run(true), (vec![PlayerAction::Activate], false, true));
        // Without it: closed by the person, as before.
        assert_eq!(run(false), (vec![PlayerAction::Activate], true, false));
    }

    #[test]
    fn the_actors_boxes_stand_where_the_run_last_put_them_and_the_ray_meets_them() {
        // `play_activate_actor_box_v1`.
        let space = k(1);
        let mut place = fo4_vm::track::Place::default();
        place.actors.push(fo4_vm::track::PlacedActor {
            key: k(10),
            space: space.clone(),
            pos: [100.0, 0.0, 0.0],
        });
        place.actors.push(fo4_vm::track::PlacedActor {
            key: k(11),
            space: k(2),
            pos: [150.0, 0.0, 0.0],
        });
        place.actors.push(fo4_vm::track::PlacedActor {
            key: k(12),
            space: space.clone(),
            pos: [150.0, 50.0, 0.0],
        });
        // An applied move, then one not yet applied.
        for (t, x) in [(5.0, 200.0), (9.0, 900.0)] {
            place.actor_moves.push(fo4_vm::track::ActorMove {
                t,
                actor: k(10),
                space: space.clone(),
                pos: [x, 0.0, 0.0],
            });
        }
        place.actor_cursor = 1;
        let places = actor_places(&place, &[]);
        assert_eq!(places[&k(10)], (space.clone(), [200.0, 0.0, 0.0]));
        // A later MoveTo wins over an earlier move.
        let moved = [(7.0, k(10), space.clone(), [180.0, 0.0, 0.0])];
        assert_eq!(actor_places(&place, &moved)[&k(10)].1, [180.0, 0.0, 0.0]);
        // Only the walker's space; a disabled actor is not met.
        let boxes = actor_boxes(&places, &space, &|r| *r == k(12));
        assert_eq!(boxes.items.len(), 1);
        assert_eq!(boxes.items[0].0, k(10));
        assert_eq!(boxes.kinds, vec![Some(*b"ACHR")]);
        // The eye's ray along x at 60 units up meets the actor's box at its
        // near face (x 180); without the boxes it meets nothing in reach.
        let world = floor();
        let refs: Vec<Option<FormKey>> = vec![None; 8];
        let ray = |b: Option<&pick::Boxes>| {
            pick::met(
                &world,
                &refs,
                b,
                [0.0, 0.0, 60.0],
                [1.0, 0.0, 0.0],
                250.0,
                &|_| true,
                &|_| false,
                true,
            )
            .map(|(h, _)| h)
        };
        let hit = ray(Some(&boxes)).unwrap();
        assert_eq!(hit.reference, Some(k(10)));
        assert!((hit.distance - 180.0).abs() < 1e-6, "{}", hit.distance);
        assert_eq!(ray(None), None);
        // Off by default.
        assert!(!Options::default().pick_actors);
    }

    /// code-5b P2: the actor boxes are built again when the walker's space
    /// or an actor's enabled state changes, not only when a place or the
    /// walker's boxes do.
    #[test]
    fn the_actor_boxes_follow_the_walkers_space_and_the_runs_disables() {
        let mut place = fo4_vm::track::Place::default();
        for (n, space) in [(10, 1), (11, 2)] {
            place.actors.push(fo4_vm::track::PlacedActor {
                key: k(n),
                space: k(space),
                pos: [100.0, 0.0, 0.0],
            });
        }
        let places = actor_places(&place, &[]);
        let none = |_: &FormKey| false;
        let first = ActorPick::of(places.clone(), 0, Some(&k(1)), &none);
        assert_eq!(first, ActorPick::of(places.clone(), 0, Some(&k(1)), &none));
        // Another space: built again.
        assert_ne!(first, ActorPick::of(places.clone(), 0, Some(&k(2)), &none));
        assert_ne!(first, ActorPick::of(places.clone(), 0, None, &none));
        // An actor the run disabled, or enabled again: built again.
        let off = ActorPick::of(places.clone(), 0, Some(&k(1)), &|r| *r == k(10));
        assert_ne!(first, off);
        assert_eq!(off.disabled, [k(10)]);
        // A reference that is no actor of the places changes nothing.
        assert_eq!(
            first,
            ActorPick::of(places.clone(), 0, Some(&k(1)), &|r| *r == k(99))
        );
        // The walker's boxes changed: built again.
        assert_ne!(first, ActorPick::of(places, 1, Some(&k(1)), &none));
    }

    #[test]
    fn an_activation_needs_the_callers_reach() {
        let script = Script::parse("1 activate\n").unwrap();
        assert!(Walker::new(floor(), vec![], script, Options::default()).is_err());
    }
    /// The person's path, not a record: keys that arrive from a window
    /// (frames of uneven length, the forward key held five seconds against
    /// a wall) hand the window a hold through `Arrivals::held` that began
    /// where the walker met the wall and lasts while the key is held, so
    /// the status line can say "blocked" (the 31st session's question:
    /// does the live window get the hold a replay gets?).
    #[test]
    fn keys_that_arrive_hand_the_window_the_hold_against_a_wall() {
        use crate::input::Key;
        let b = Budget::new(1 << 24);
        let mut world = floor();
        let (x, lo, hi) = (200.0, -500.0, 500.0);
        world
            .add_triangles(
                &[
                    [[x, lo, 0.0], [x, hi, 0.0], [x, hi, 400.0]],
                    [[x, lo, 0.0], [x, hi, 400.0], [x, lo, 400.0]],
                ],
                "wall",
                &b,
            )
            .unwrap();
        world.rebuild(256.0, &b).unwrap();
        let mut plan = Vec::new();
        for n in 0..900_u32 {
            let dt = if n % 3 == 0 { 0.009 } else { 0.019 };
            let c = match n {
                2 => vec![Command::Face(0.0)],
                10 => vec![Command::Key(Key::Forward, true)],
                // About five seconds later.
                350 => vec![Command::Key(Key::Forward, false)],
                400 => vec![Command::End],
                _ => Vec::new(),
            };
            plan.push((dt, c));
        }
        let handed = Rc::new(RefCell::new(Vec::new()));
        let window = Window {
            plan,
            frame: 0,
            clock: 0.0,
            written: Rc::new(RefCell::new(String::new())),
            waits: Rc::new(RefCell::new(0)),
            platforms: Rc::new(RefCell::new(0)),
            held: handed.clone(),
        };
        let opts = Options {
            stand: Some(0.1),
            held_cue: true,
            ..Options::default()
        };
        let mut live = Walker::new(world, vec![None, None], Script::default(), opts)
            .unwrap()
            .with_arrivals(Box::new(window))
            .unwrap();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        slices(&mut live, &start);
        let handed = handed.borrow();
        let holds: Vec<(f64, Held)> = handed
            .iter()
            .filter_map(|(t, h)| h.map(|h| (*t, h)))
            .collect();
        assert!(!holds.is_empty());
        // One hold, begun where the walker met the wall, handed on for
        // more than three seconds of the window's clock.
        let since = holds[0].1.since;
        assert!(holds.iter().all(|(_, h)| h.since == since), "{holds:?}");
        assert!(holds[0].1.at[0] > 150.0 && holds[0].1.at[0] < 200.0);
        let last = holds.last().unwrap().0;
        assert!(last - since > 3.0, "{since} {last}");
        // Let go: the hold ends (the window's linger takes over).
        assert!(handed.last().is_some_and(|(_, h)| h.is_none()));
    }

    /// A synthetic grid: ground over two squares, terrain loaded only in
    /// the first (the second has no LAND, as the 31st session's B found
    /// past the prewar town's edge). With `--play-land-edge` the walker
    /// stops at the square's edge, held, the hold marked as the land's
    /// edge; without it the walker walks on into the second square.
    #[test]
    fn the_walker_is_held_at_the_edge_of_the_loaded_land() {
        let b = Budget::new(1 << 24);
        let ground = || {
            let mut w = World::new();
            let (lo, hi) = (100.0, 8000.0);
            w.add_triangles(
                &[
                    [[lo, lo, 0.0], [hi, lo, 0.0], [hi, hi, 0.0]],
                    [[lo, lo, 0.0], [hi, hi, 0.0], [lo, hi, 0.0]],
                ],
                "ground",
                &b,
            )
            .unwrap();
            w.rebuild(256.0, &b).unwrap();
            w
        };
        let land: std::collections::BTreeSet<[i32; 2]> = [[0, 0]].into_iter().collect();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [3900.0, 1000.0, 5.0],
            facing: None,
        };
        let text = "0 face 0\n0.5 forward on\n6 forward off\n7 end\n";
        let run = |edge: bool| {
            let opts = Options {
                land_edge: edge,
                held_cue: true,
                ..Options::default()
            };
            let mut w = Walker::new(ground(), vec![None], Script::parse(text).unwrap(), opts)
                .unwrap()
                .with_land(Some(land.clone()));
            let mut held = Vec::new();
            let mut now = 0.0;
            loop {
                match w.step(now, Some(&start)).unwrap() {
                    Next::Slice(s) => {
                        now = s.until;
                        held.push(w.held());
                    }
                    Next::Finish => break,
                    Next::Stop => panic!("stopped"),
                }
            }
            let last = w.log.borrow().track.last().cloned().unwrap();
            let undone = w.log.borrow().land_edge;
            (last.pos, undone, held)
        };
        let (on, undone, held) = run(true);
        assert!(on[0] < 4096.0 && on[0] > 4000.0, "{on:?}");
        assert!(undone > 10);
        assert!(held.iter().flatten().any(|h| h.edge && h.since < 3.0));
        let (off, none, _) = run(false);
        assert!(off[0] > 4300.0, "{off:?}");
        assert_eq!(none, 0);
        // The square test alone.
        assert!(off_land(&land, [4095.0, 0.0, 0.0], [4097.0, 0.0, 0.0]));
        assert!(!off_land(&land, [4000.0, 0.0, 0.0], [4090.0, 0.0, 0.0]));
        assert!(!off_land(&land, [4097.0, 0.0, 0.0], [4200.0, 0.0, 0.0]));
    }

    /// The 35th sessions' way led into a street post and a bank the walker
    /// cannot climb: the way is checked against the walking world, leg by
    /// leg, as far as it is loaded, and the place that refuses it is said.
    /// The 49th L stood on the lift's deck with the terrain hidden from
    /// its rider (`walk_ride_rider_passes_terrain_v1`) and the check of
    /// every way through the yard walked off the deck into nothing and
    /// was refused as a drop (fifty-first round): the reads of where a
    /// person will walk meet the terrain the ride hides; the walker's own
    /// ground does not.
    #[test]
    fn the_way_is_checked_over_the_terrain_a_ride_hides_from_its_rider() {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        let quad = |x0: f64, x1: f64| {
            [
                [[x0, -2000.0, 0.0], [x1, -2000.0, 0.0], [x1, 2000.0, 0.0]],
                [[x0, -2000.0, 0.0], [x1, 2000.0, 0.0], [x0, 2000.0, 0.0]],
            ]
        };
        world.add_triangles(&quad(0.0, 400.0), "deck", &b).unwrap();
        let land_source = world
            .add_triangles(&quad(400.0, 4000.0), "terrain", &b)
            .unwrap();
        world.sources[land_source as usize].terrain = Some([0, 0]);
        world.rebuild(256.0, &b).unwrap();
        let land: std::collections::BTreeSet<[i32; 2]> = [[0, 0], [0, -1]].into_iter().collect();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [200.0, 0.0, 5.0],
            facing: None,
        };
        let mut w = Walker::new(
            world,
            vec![None, None],
            Script::parse("0 face 0\n2 end\n").unwrap(),
            Options::default(),
        )
        .unwrap()
        .with_land(Some(land));
        let _ = w.step(0.0, Some(&start)).unwrap();
        let feet = w.character.as_ref().unwrap().feet;
        let way = [feet, [1500.0, 0.0, 0.0], [1500.0, 800.0, 0.0]];
        assert!(w.check_way(&way, 4000.0).unwrap().refused.is_none());
        // The ride hides the terrain from its rider.
        assert!(w
            .live
            .space_mut()
            .set_hidden(&crate::live::BASE, land_source, true));
        assert!(w.ground_below([1000.0, 0.0, 50.0]).is_none());
        let c = w.check_way(&way, 4000.0).unwrap();
        assert!(c.refused.is_none() && c.whole, "{c:?}");
        assert!(w.walks_path_from(feet, &way[1..]) == Some(true));
        assert_eq!(w.keys_fall(feet, 0.0, 600.0), Some(false));
        assert!(w.ground_below_way([1000.0, 0.0, 50.0]).is_some());
        // A hidden source that is no terrain stays out of the reads.
        assert!(w
            .live
            .space_mut()
            .set_hidden(&crate::live::BASE, land_source, false));
        assert!(w.live.space_mut().set_hidden(&crate::live::BASE, 0, true));
        assert!(w.ground_below_way([200.0, 0.0, 50.0]).is_none());
    }

    #[test]
    fn a_way_is_checked_against_the_walking_world_as_far_as_it_is_loaded() {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        world
            .add_triangles(
                &[
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                    ],
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                        [0.0, 2000.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
        let post = world
            .add_hull(
                &(0..8)
                    .map(|i| {
                        [
                            if i & 1 == 0 { 980.0 } else { 1020.0 },
                            if i & 2 == 0 { -40.0 } else { 40.0 },
                            if i & 4 == 0 { 0.0 } else { 200.0 },
                        ]
                    })
                    .collect::<Vec<_>>(),
                0.0,
                "post",
                &b,
            )
            .unwrap();
        world.rebuild(256.0, &b).unwrap();
        let land: std::collections::BTreeSet<[i32; 2]> = [[0, 0], [0, -1]].into_iter().collect();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [500.0, 0.0, 5.0],
            facing: None,
        };
        let mut w = Walker::new(
            world,
            vec![None, Some(key(7))],
            Script::parse("0 face 0\n2 end\n").unwrap(),
            Options::default(),
        )
        .unwrap()
        .with_land(Some(land));
        let _ = w.step(0.0, Some(&start)).unwrap();
        let feet = w.character.as_ref().unwrap().feet;
        // Straight through the post: refused there, by the post.
        let through = [feet, [1500.0, 0.0, 0.0]];
        let c = w.check_way(&through, 4000.0).unwrap();
        let (at, why, by) = c.refused.clone().unwrap();
        assert!(at[0] > 900.0 && at[0] < 1000.0, "{c:?}");
        assert_eq!(why, Some(fo4_walk::controller::ProbeStop::Blocked));
        assert_eq!(by, Some(key(7)));
        // The post's face toward the walker holds it: its normal points back.
        assert!(c.wall.is_some_and(|n| n[0] < -0.5), "{c:?}");
        assert!(!c.whole);
        let _ = post;
        // Round it: walked whole.
        let round = [feet, [1000.0, 300.0, 0.0], [1500.0, 0.0, 0.0]];
        let c = w.check_way(&round, 4000.0).unwrap();
        assert!(c.whole && c.refused.is_none(), "{c:?}");
        // Walked a step at a time (a window's slices), the same check; a
        // step stops after the leg that passes it.
        let mut k = w.check_way_start(&round).unwrap();
        assert!(!w.check_way_more(&round, &mut k, 100.0, CHECK_SLIDE_RADII));
        assert!(!k.out.whole && k.out.checked > 100.0 && k.out.checked < c.checked);
        assert!(w.check_way_more(&round, &mut k, 4000.0, CHECK_SLIDE_RADII));
        assert_eq!(k.out, c);
        let mut k = w.check_way_start(&through).unwrap();
        assert!(w.check_way_more(&through, &mut k, 100.0, CHECK_SLIDE_RADII));
        assert_eq!(Some(k.out), w.check_way(&through, 4000.0));
        assert!(c.checked > 1000.0);
        // Beyond the loaded squares the check stops, neither whole nor
        // refused; the walker has not moved.
        let far = [feet, [1000.0, 300.0, 0.0], [6000.0, 300.0, 0.0]];
        let c = w.check_way(&far, 10000.0).unwrap();
        assert!(!c.whole && c.refused.is_none());
        assert!(c.checked > 500.0 && c.checked < 700.0, "{c:?}");
        assert_eq!(w.character.as_ref().unwrap().feet, feet);
    }

    /// The 36th A's return: the line's corners led into rubble, a siding
    /// and an awning's end, and a way looped. A corner within a walker's
    /// width of a post is moved off it to a clear place, one in the open
    /// stays, and a way that comes back to a place it passed is cut there.
    #[test]
    fn a_corner_is_kept_a_walkers_width_clear_and_a_loop_is_cut() {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        world
            .add_triangles(
                &[
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                    ],
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                        [0.0, 2000.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
        world
            .add_hull(
                &(0..8)
                    .map(|i| {
                        [
                            if i & 1 == 0 { 980.0 } else { 1020.0 },
                            if i & 2 == 0 { -40.0 } else { 40.0 },
                            if i & 4 == 0 { 0.0 } else { 200.0 },
                        ]
                    })
                    .collect::<Vec<_>>(),
                0.0,
                "post",
                &b,
            )
            .unwrap();
        world.rebuild(256.0, &b).unwrap();
        let land: std::collections::BTreeSet<[i32; 2]> = [[0, 0], [0, -1]].into_iter().collect();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [500.0, 0.0, 5.0],
            facing: None,
        };
        let mut w = Walker::new(
            world,
            vec![None, None],
            Script::parse("0 face 0\n2 end\n").unwrap(),
            Options::default(),
        )
        .unwrap()
        .with_land(Some(land));
        let _ = w.step(0.0, Some(&start)).unwrap();
        let feet = w.character.as_ref().unwrap().feet;
        let clear = CORNER_CLEAR_RADII * w.character.as_ref().unwrap().params.radius;
        // A corner 20 units off the post's face, one in the open.
        let mut way = vec![
            feet,
            [1000.0, 60.0, 0.0],
            [1500.0, 500.0, 0.0],
            [2000.0, 500.0, 0.0],
        ];
        assert!(w.crowded(way[1], clear).is_some());
        assert!(w.crowded(way[2], clear).is_none());
        let s = w.settle_way(&mut way);
        assert_eq!(
            s,
            Settled {
                moved: 1,
                crowded: 0,
                loops: 0
            }
        );
        assert!(
            way[1][1] >= 40.0 + clear && way[1][1] <= 40.0 + clear + CORNER_STEP + 16.0,
            "{way:?}"
        );
        assert!((way[1][0] - 1000.0).abs() < 1.0);
        assert!(w.crowded(way[1], clear).is_none());
        assert_eq!(way[2], [1500.0, 500.0, 0.0]);
        // The shown way's units within one radius of the post.
        let (near, all) = w.crowded_units(&[[900.0, 50.0, 0.0], [1100.0, 50.0, 0.0]], 1000.0);
        assert!(near > 50.0 && near < all, "{near} {all}");
        // A way out and back round a block: the stretch is cut.
        let mut looped = vec![
            [0.0, 0.0, 0.0],
            [500.0, 0.0, 0.0],
            [500.0, 400.0, 0.0],
            [40.0, 400.0, 0.0],
            [40.0, 60.0, 0.0],
            [0.0, 1000.0, 0.0],
        ];
        assert_eq!(cut_loops(&mut looped), 1);
        assert_eq!(
            looped,
            vec![[0.0, 0.0, 0.0], [40.0, 60.0, 0.0], [0.0, 1000.0, 0.0]]
        );
        let mut straight = vec![[0.0, 0.0, 0.0], [500.0, 0.0, 0.0], [500.0, 400.0, 0.0]];
        assert_eq!(cut_loops(&mut straight), 0);
    }

    /// A flat ground with a wall across +X at x 980..1020 spanning y from
    /// `y0` to `y1`, and a walker standing at (500, 0).
    fn walled(y0: f64, y1: f64) -> Walker {
        walled_hulls(&[[980.0, 1020.0, y0, y1]])
    }

    /// [`walled`] with boxes of these spans `[x0, x1, y0, y1]`, 200 high.
    fn walled_hulls(hulls: &[[f64; 4]]) -> Walker {
        let solids: Vec<Vec<[f64; 3]>> = hulls
            .iter()
            .map(|&[x0, x1, y0, y1]| {
                (0..8)
                    .map(|i| {
                        [
                            if i & 1 == 0 { x0 } else { x1 },
                            if i & 2 == 0 { y0 } else { y1 },
                            if i & 4 == 0 { 0.0 } else { 200.0 },
                        ]
                    })
                    .collect()
            })
            .collect();
        walled_solids(&solids)
    }

    /// An upright post of four sides about `[x, y]`, a corner toward each
    /// axis `r` from its centre, 200 high, as hull points.
    fn post(x: f64, y: f64, r: f64) -> Vec<[f64; 3]> {
        (0..8)
            .map(|i| {
                let a = (i % 4) as f64 * std::f64::consts::FRAC_PI_2;
                [
                    x + r * a.cos(),
                    y + r * a.sin(),
                    if i < 4 { 0.0 } else { 200.0 },
                ]
            })
            .collect()
    }

    /// [`walled_hulls`] with hulls given by their points.
    fn walled_solids(solids: &[Vec<[f64; 3]>]) -> Walker {
        walled_solids_at(solids, [500.0, 0.0])
    }

    /// [`walled_solids`] with the walker standing at `at`.
    fn walled_solids_at(solids: &[Vec<[f64; 3]>], at: [f64; 2]) -> Walker {
        walled_solids_with(solids, at, Options::default())
    }

    /// [`walled_solids_at`] with the walker's options given.
    fn walled_solids_with(solids: &[Vec<[f64; 3]>], at: [f64; 2], opts: Options) -> Walker {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        world
            .add_triangles(
                &[
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                    ],
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                        [0.0, 2000.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
        for points in solids {
            world.add_hull(points, 0.0, "wall", &b).unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let land: std::collections::BTreeSet<[i32; 2]> = [[0, 0], [0, -1]].into_iter().collect();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [at[0], at[1], 5.0],
            facing: None,
        };
        let mut w = Walker::new(
            world,
            vec![None, None],
            Script::parse("0 face 0\n2 end\n").unwrap(),
            opts,
        )
        .unwrap()
        .with_land(Some(land));
        let _ = w.step(0.0, Some(&start)).unwrap();
        w
    }

    /// `play_turn_passed_cut_v1`: a person told `turn back` to a turn it
    /// walked past (feet on the leg before it, facing away, within
    /// `PASSED_NEAR`) is told the turn after it instead when a copy walks
    /// straight there; a wall across that straight walk keeps the turn,
    /// and so does the switch off.
    #[test]
    fn a_turn_walked_past_gives_way_to_the_next_when_a_copy_walks_there() {
        let way = [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1500.0, 0.0]];
        let feet = [700.0, 0.0, 0.0];
        let on = Options {
            turn_passed: true,
            ..Options::default()
        };
        let w = walled_solids_with(&[], [700.0, 0.0], on);
        let cut = w.cut_passed_turn(&way, feet, 180.0).expect("cut");
        assert_eq!(cut, vec![feet, way[2]]);
        // Facing the turn: nothing to cut.
        assert!(w.cut_passed_turn(&way, feet, 0.0).is_none());
        // A wall across the straight walk to the turn after it.
        let walled = walled_solids_with(&[cuboid(720.0, 900.0, 230.0, 270.0)], [700.0, 0.0], on);
        assert!(walled.cut_passed_turn(&way, feet, 180.0).is_none());
        // The switch off.
        let off = walled_solids_with(&[], [700.0, 0.0], Options::default());
        assert!(off.cut_passed_turn(&way, feet, 180.0).is_none());
    }

    /// An upright box `[x0, x1] x [y0, y1]`, 200 high, as hull points.
    fn cuboid(x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<[f64; 3]> {
        (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { x0 } else { x1 },
                    if i & 2 == 0 { y0 } else { y1 },
                    if i & 4 == 0 { 0.0 } else { 200.0 },
                ]
            })
            .collect()
    }

    /// A made-up gate across x = 1000 standing open or shut (fence beside
    /// its posts, its leaf swung into x > 1000 by the post at y 61 to 73,
    /// its leaf as stored between the posts in the dormant piece), the
    /// walker standing at `at` held by the door's part `source` (3 and 4
    /// the posts' fence, 5 the open leaf) toward `toward`.
    fn open_gate(
        shut: bool,
        opts: Options,
        at: [f64; 2],
        source: u32,
        toward: [f64; 2],
    ) -> (Walker, [f64; 3]) {
        let b = Budget::new(1 << 24);
        let cube = |x0: f64, x1: f64, y0: f64, y1: f64| -> Vec<[f64; 3]> {
            (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { x0 } else { x1 },
                        if i & 2 == 0 { y0 } else { y1 },
                        if i & 4 == 0 { 0.0 } else { 200.0 },
                    ]
                })
                .collect()
        };
        let mut world = World::new();
        world
            .add_triangles(
                &[
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                    ],
                    [
                        [0.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                        [0.0, 2000.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
        for h in [
            cube(995.0, 1005.0, -2000.0, -73.0),
            cube(995.0, 1005.0, 73.0, 2000.0),
            cube(994.0, 1006.0, 61.0, 73.0),
            cube(994.0, 1006.0, -73.0, -61.0),
            cube(1000.0, 1121.0, 48.0, 62.0),
        ] {
            world.add_hull(&h, 0.0, "wall", &b).unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let mut dormant = World::new();
        dormant
            .add_hull(&cube(998.4, 1001.6, -61.0, 62.0), 0.0, "leaf", &b)
            .unwrap();
        let door = key(7);
        let mut info = BTreeMap::new();
        info.insert(
            door.clone(),
            crate::live::RefInfo {
                piece: 0,
                listed_disabled: false,
                enable: None,
                stored: Some([1000.0, 0.0, 0.0]),
                sources: vec![3, 4, 5],
            },
        );
        {
            let live = Live::new(
                world.clone(),
                vec![
                    None,
                    None,
                    None,
                    Some(door.clone()),
                    Some(door.clone()),
                    Some(door.clone()),
                ],
                crate::live::Piece {
                    world: dormant.clone(),
                    refs: vec![Some(door.clone())],
                },
                info.clone(),
                key(1),
                false,
            )
            .unwrap()
            .with_held_doors(BTreeMap::from([(door.clone(), vec![0])]))
            .with_open_leaves(BTreeMap::from([(door.clone(), vec![5])]));
            let mut w = Walker::new(
                World::new(),
                Vec::new(),
                Script::parse("0 face 0\n2 end\n").unwrap(),
                opts,
            )
            .unwrap()
            .with_live(live, false);
            if shut {
                let mut s = crate::live::RunState::reading_doors(true);
                s.close_by_player(door.clone());
                w.live.apply(&s, &b).unwrap();
            }
            let start = Point {
                t: 0.0,
                space: key(1),
                pos: [at[0], at[1], 5.0],
                facing: None,
            };
            let _ = w.step(0.0, Some(&start)).unwrap();
            let feet = w.character.as_ref().unwrap().feet;
            w.held = Some(Held {
                since: 0.0,
                at: feet,
                top: None,
                edge: false,
                toward: Some(toward),
                source: Some(source),
            });
            (w, feet)
        }
    }

    /// `play_door_gap_aside_v1`: a made-up gate across x = 1000 standing
    /// open (fence beside its posts, its leaf swung into x > 1000 by the
    /// post at y 61 to 73, its leaf as stored between the posts in the
    /// dormant piece). Held at the hinge post facing across, the walker
    /// is told the few units to the gap's middle, not a way round; a way
    /// across the gap goes through its middle; shut, neither.
    #[test]
    fn a_hold_at_an_open_leaf_beside_a_free_gap_steps_aside_into_it() {
        let build = |shut: bool| {
            open_gate(
                shut,
                Options {
                    door_gap: true,
                    ..Options::default()
                },
                [977.0, 55.0],
                3,
                [1.0, 0.0],
            )
        };
        let (w, feet) = build(false);
        let g = w.go_round(feet, [1.0, 0.0], None, None).unwrap();
        assert_eq!((g.left, g.back, g.aside), (Some(false), 0.0, 60.0), "{g:?}");
        assert_eq!(
            g.words(),
            "step 60 units aside on the right, through the gate"
        );
        let r = crate::words::reading(&format!("blocked - ahead (a door) - {}", g.words()));
        assert_eq!(r.aside, Some(false));
        let mut way = vec![[900.0, 55.0, 0.0], [1100.0, 55.0, 0.0]];
        assert_eq!(w.way_through_gaps(&mut way), 1);
        assert!(
            (way[1][0] - 1000.0).abs() < 1e-6 && way[1][1].abs() < 1.0,
            "{way:?}"
        );
        // Shut: no gap to step into, no corner put.
        let (w, feet) = build(true);
        assert!(w.gap_aside(feet, [1.0, 0.0], None).is_none());
        let mut way = vec![[900.0, 55.0, 0.0], [1100.0, 55.0, 0.0]];
        assert_eq!(w.way_through_gaps(&mut way), 0);
    }

    /// `play_door_gap_open_leaf_v1`: the made-up gate standing open, the
    /// walker inside its swing walking along the gap's line into the face
    /// of the open leaf (the 53rd G's yellow gate). Under the gap aside
    /// alone (facing along the line) no step is said; with the open leaf's
    /// reach the gap's side and units are, through the gate when the way
    /// crosses it, and with a way that does not cross it the line says so
    /// and goes on with the way's piece, which the person reads.
    #[test]
    fn a_hold_on_an_open_leaf_s_face_is_told_the_gap_and_whether_the_way_goes_through() {
        let gap = Options {
            door_gap: true,
            ..Options::default()
        };
        let leaf = Options {
            door_gap_leaf: true,
            ..gap
        };
        let (w, feet) = open_gate(false, gap, [1040.0, 25.0], 5, [0.0, 1.0]);
        assert!((feet[1] - 25.0).abs() < 1.0, "{feet:?}");
        assert!(w.gap_aside(feet, [0.0, 1.0], None).is_none());
        let (w, feet) = open_gate(false, leaf, [1040.0, 25.0], 5, [0.0, 1.0]);
        let g = w.gap_aside(feet, [0.0, 1.0], None).expect("told the gap");
        assert_eq!((g.left, g.aside, g.not_through), (Some(true), 50.0, false));
        assert_eq!(
            g.words(),
            "step 50 units aside on the left, through the gate"
        );
        // A way through the gap: the same.
        let through = [feet, [900.0, 0.0, 0.0], [500.0, 0.0, 0.0]];
        let g = w.go_round(feet, [0.0, 1.0], None, Some(&through)).unwrap();
        assert!(!g.not_through, "{g:?}");
        // A way along the yard, not through the gate.
        let along = [feet, [1040.0, -600.0, 0.0], [1500.0, -600.0, 0.0]];
        let g = w.go_round(feet, [0.0, 1.0], None, Some(&along)).unwrap();
        assert!(g.not_through, "{g:?}");
        assert_eq!(
            g.words(),
            "the gate's gap is 50 units on the left, but the way does not go through this gate"
        );
        let aim = "objective: 900 units - next turn 541 units to the right (way 900, checked)";
        let line = crate::words::blocked_with_way(
            "blocked - ahead (a door)".into(),
            Some(aim),
            Some(&g.words()),
        );
        assert_eq!(
            line,
            "blocked - ahead (a door) - the gate's gap is 50 units on the left, but the way does not go through this gate: next turn 541 units to the right"
        );
        let r = crate::words::reading(&line);
        assert_eq!((r.aside, r.side), (None, Some(false)), "{r:?}");
        assert!(r.walk > 500.0, "{r:?}");
        // Shut: nothing.
        let (w, feet) = open_gate(true, leaf, [1040.0, 25.0], 5, [0.0, 1.0]);
        assert!(w.gap_aside(feet, [0.0, 1.0], None).is_none());
    }

    /// The words a person reads for a gate's step, walked as read: the
    /// turns and units [`crate::words::reading`] gives, by the walker's own
    /// keys from the feet, then on through: the feet where the person
    /// turns to go through, and at the end.
    fn walked_as_read(
        w: &Walker,
        feet: [f64; 3],
        facing: f64,
        words: &str,
    ) -> ([f64; 3], [f64; 3]) {
        let r = crate::words::reading(&format!("blocked - ahead (a door) - {words}"));
        let first = facing + r.turn;
        let feet = if r.back > 0.0 {
            w.keys_walk_from(feet, &[(facing, -1.0, r.back)]).unwrap().1
        } else {
            feet
        };
        let at = if r.walk > 0.0 {
            w.keys_walk_from(feet, &[(first, 1.0, r.walk)]).unwrap().1
        } else {
            feet
        };
        let then = if r.walk > 0.0 { first + r.then } else { first };
        (at, w.keys_walk_from(at, &[(then, 1.0, 140.0)]).unwrap().1)
    }

    /// `play_door_gap_bearing_v1`: the made-up gate standing open, the
    /// walker inside its swing held by the open leaf's face facing along
    /// the gap's line (the 55th G's blue gate, where `step 110 units aside
    /// on the right` sent the person by the hinge). The step is said as a
    /// turn in eighths and the units to the point in front of the gap's
    /// middle, then the turn through; a person who reads it and walks it
    /// with the keys ends past the line within the gap. The old words,
    /// walked as read (a quarter turn to the side, the units, then square
    /// across), do not.
    #[test]
    fn a_gate_s_step_is_a_bearing_and_units_a_person_walks_through() {
        let leaf = Options {
            door_gap: true,
            door_gap_leaf: true,
            ..Options::default()
        };
        let bearing = Options {
            door_gap_bearing: true,
            ..leaf
        };
        let through = |end: [f64; 3]| end[0] < 1000.0 - 16.0 && end[1].abs() < 61.0;
        // In front of the gap: on this side, within its width less a radius.
        let in_front = |at: [f64; 3]| at[0] > 1000.0 + 16.0 && (at[1] - 0.5).abs() < 61.5 - 16.0;
        // The leaf's face ahead, the facing turned a little off the gap's
        // line (as the 55th G's, 25 degrees).
        let f: [f64; 2] = [0.42, 0.906];
        let facing = f[1].atan2(f[0]).to_degrees();
        let (w, feet) = open_gate(false, bearing, [1060.0, 30.0], 5, f);
        let g = w.gap_aside(feet, f, None).expect("told the gap");
        let words = g.words();
        assert!(words.starts_with(GATE_GAP), "{words}");
        assert!(words.ends_with("through the gate"), "{words}");
        let (at, end) = walked_as_read(&w, feet, facing, &words);
        assert!(in_front(at) && through(end), "{words}: {at:?} {end:?}");
        // The same hold under the old words: a quarter turn to the side
        // said and the units leave the person by the hinge, not in front
        // of the gap.
        let (w, feet) = open_gate(false, leaf, [1060.0, 30.0], 5, f);
        let old = w.gap_aside(feet, f, None).expect("told the gap");
        assert!(old.gate.is_none() && old.aside > 0.0, "{old:?}");
        let side = if old.left == Some(true) { 90.0 } else { -90.0 };
        let at = w
            .keys_walk_from(feet, &[(facing + side, 1.0, old.aside)])
            .unwrap()
            .1;
        assert!(!in_front(at), "{}: {at:?}", old.words());
        // Said again from another facing, the words follow it and still
        // walk through.
        let k = crate::words::GoRoundKept {
            feet,
            since: 0.0,
            side: Some([0.0, -1.0]),
            go: g,
            forward: f,
        };
        let again = crate::words::kept_words(&k, Some(0.0));
        assert_ne!(again, words);
        let (w, feet) = open_gate(false, bearing, [1060.0, 30.0], 5, [1.0, 0.0]);
        let (at, end) = walked_as_read(&w, feet, 0.0, &again);
        assert!(in_front(at) && through(end), "{again}: {at:?} {end:?}");
    }

    /// `play_door_gap_keyed_v1`: a person keys a gate's words as they read
    /// them (`turn sharp` a quarter turn, each walk the forward key held for
    /// the units' time, then through). Held on the made-up gate's yard side
    /// facing away from it, round 58's words (`turn sharp right, walk 50
    /// units, then bear left through the gate`) keyed so leave the person
    /// short of the gap (the 56th G's blue gate: a quarter turn for `sharp`
    /// and a walk that went past the point the words meant); under the
    /// switch the words said get the person keying them through, with no
    /// `turn sharp`. A gap the way does not go through, said `ahead` from
    /// the pocket by the hinge where the forward key moves the person a few
    /// units (the 56th G's yellow gate), is no longer said: the hold is
    /// answered as any other.
    #[test]
    fn a_gate_s_words_get_a_person_keying_them_through() {
        let bearing = Options {
            door_gap: true,
            door_gap_leaf: true,
            door_gap_bearing: true,
            ..Options::default()
        };
        let keyed = Options {
            door_gap_keyed: true,
            ..bearing
        };
        let f = [0.0, -1.0];
        let (w, feet) = open_gate(false, bearing, [1090.0, -40.0], 5, f);
        let old = w.gap_aside(feet, f, None).expect("told the gap").words();
        assert!(old.contains("turn sharp"), "{old}");
        let k = w.gate_keyed(w.held, feet, -90.0, &old).expect("keyed");
        assert!(!k.pass, "{old}: {k:?}");
        let (w, feet) = open_gate(false, keyed, [1090.0, -40.0], 5, f);
        let new = w.gap_aside(feet, f, None).expect("told the gap").words();
        assert!(new.starts_with(GATE_GAP) && !new.contains("sharp"), "{new}");
        let k = w.gate_keyed(w.held, feet, -90.0, &new).expect("keyed");
        assert!(k.pass && k.crossed && !k.early, "{new}: {k:?}");
        // The pocket by the hinge, a way that does not cross the gate.
        let f = [0.0, -1.0];
        let along = |feet: [f64; 3]| vec![feet, [1030.0, 600.0, 0.0], [1500.0, 600.0, 0.0]];
        let (w, feet) = open_gate(false, bearing, [1030.0, 90.0], 5, f);
        let g = w
            .gap_aside(feet, f, Some(&along(feet)))
            .expect("told the gap");
        let old = g.words();
        assert!(
            old.starts_with("the gate's gap is 100 units ahead"),
            "{old}"
        );
        assert!(!w.gate_keyed(w.held, feet, -90.0, &old).unwrap().pass);
        let (w, feet) = open_gate(false, keyed, [1030.0, 90.0], 5, f);
        assert!(w.gap_aside(feet, f, Some(&along(feet))).is_none());
    }

    /// `play_door_gap_bearing_v1`: held by the hinge post, the feet just
    /// past the gap's end and off its line (the 55th G's yellow gate near
    /// its post, where no step was found: the walk along the line ran
    /// into the post): a bearing step is said that puts the person in
    /// front of the gap and walks through.
    #[test]
    fn a_hold_by_the_post_past_the_gap_s_end_is_told_a_step_that_walks() {
        let leaf = Options {
            door_gap: true,
            door_gap_leaf: true,
            ..Options::default()
        };
        let bearing = Options {
            door_gap_bearing: true,
            ..leaf
        };
        let (w, feet) = open_gate(false, bearing, [979.0, -82.0], 4, [0.9, 0.4]);
        let g = w.gap_aside(feet, [0.9, 0.4], None).expect("told the gap");
        let facing = 0.4f64.atan2(0.9).to_degrees();
        let (at, end) = walked_as_read(&w, feet, facing, &g.words());
        assert!(
            at[0] < 1000.0 - 16.0 && (at[1] - 0.5).abs() < 61.5 - 16.0,
            "{}: {at:?}",
            g.words()
        );
        assert!(
            end[0] > 1000.0 + 16.0 && end[1].abs() < 61.0,
            "{}: {end:?}",
            g.words()
        );
        // Without the switch the step said is the old one, not a bearing.
        let (w, feet) = open_gate(false, leaf, [979.0, -82.0], 4, [0.9, 0.4]);
        assert!(w
            .gap_aside(feet, [0.9, 0.4], None)
            .is_none_or(|g| g.gate.is_none()));
    }

    /// `play_door_gap_bearing_v1`: the walker in the pocket between the
    /// open leaf and the fence beside its hinge (the 55th G's yellow gate,
    /// held by the post with the leaf across every way to the gap): a first
    /// leg away from the gap's line comes before the bearing, and the legs
    /// said, walked by the keys as said, end through the gap.
    #[test]
    fn a_hold_in_the_open_leaf_s_pocket_is_told_a_way_round_the_leaf() {
        let opts = Options {
            door_gap: true,
            door_gap_leaf: true,
            door_gap_bearing: true,
            ..Options::default()
        };
        let f = [0.0, -1.0];
        let (w, feet) = open_gate(false, opts, [1030.0, 90.0], 5, f);
        let g = w.gap_aside(feet, f, None).expect("told the gap");
        let s = g.gate.expect("a gate's step");
        let (ph, pw) = s.pre.expect("a first leg");
        let words = g.words();
        assert!(
            words.starts_with(GATE_GAP) && words.matches("walk ").count() == 2,
            "{words}"
        );
        // The legs as the words say them, each turn its class.
        let rel = |to: f64, from: f64| (to - from + 180.0).rem_euclid(360.0) - 180.0;
        let h0 = -90.0 + gate_turn_class(rel(ph, -90.0));
        let h1 = h0 + gate_turn_class(rel(s.bearing, h0));
        let h2 = h1 + gate_turn_class(rel(s.through, h1));
        let end = w
            .keys_walk_from(feet, &[(h0, 1.0, pw), (h1, 1.0, s.walk), (h2, 1.0, 160.0)])
            .unwrap()
            .1;
        assert!(
            end[0] < 1000.0 - 16.0 && end[1].abs() < 61.0,
            "{words}: {end:?}"
        );
    }

    /// `play_door_shut_open_said_v1`: the made-up gate shut by the person
    /// (its leaf as stored stands), the walker held by it from either side:
    /// told to open it with the prompt's key, no way round; with a way
    /// that does not cross the gate, that it does not go through, then the
    /// way's piece. A shut gate the activation does not open, or the
    /// switch off: answered as any other hold.
    /// A shut gate the person opens, the walker held at it (the sixty-second
    /// round, the 57th G's driveway hold). In this made-up gate the leaf
    /// as stored is no part the activation ray meets; its posts are. Looking
    /// at a post, `press E to open it` alone; looking at the gate's middle,
    /// where the ray meets no part of the door within the reach, the words
    /// say which way to look first, and the turn they give makes the ray
    /// meet it.
    #[test]
    fn a_shut_gate_out_of_the_rays_way_is_told_where_to_look() {
        let shut = Options {
            door_gap: true,
            door_gap_leaf: true,
            door_shut_open: true,
            reach: Some(150.0),
            ..Options::default()
        };
        let (mut w, feet) = open_gate(true, shut, [980.0, 10.0], 3, [1.0, 0.0]);
        w.opens.push(key(7));
        w.controls.pitch = -20.0;
        w.controls.heading = 0.0;
        let turn = w.gate_aim(&key(7)).expect("a turn");
        assert!(turn > 0.0 && turn < 90.0, "{turn}");
        let g = w.go_round(feet, [1.0, 0.0], None, None).expect("told");
        assert_eq!(g.gate.and_then(|s| s.aim), Some(turn));
        assert_eq!(g.words(), format!("{GATE_OPEN} (look left to it first)"));
        let line = crate::words::blocked_with_way(
            "blocked - ahead (a door)".into(),
            None,
            Some(&g.words()),
        );
        assert_eq!(
            line,
            "blocked - ahead (a door) - press E to open it (look left to it first)"
        );
        // Turned as told, the ray meets it: the words alone.
        w.controls.heading += turn;
        assert_eq!(w.gate_aim(&key(7)), None);
        let g = w.go_round(feet, [1.0, 0.0], None, None).expect("told");
        assert_eq!(g.words(), GATE_OPEN);
        // Without a reach nothing is said of the aim.
        w.controls.heading = 0.0;
        w.opts.reach = None;
        assert_eq!(w.gate_aim(&key(7)), None);
        assert_eq!(gate_aim_words(2.0), "look a little left to it first");
        assert_eq!(gate_aim_words(-40.0), "look right to it first");
    }

    #[test]
    fn a_shut_gate_the_person_opens_is_told_to_open_it() {
        let shut = Options {
            door_gap: true,
            door_gap_leaf: true,
            door_shut_open: true,
            ..Options::default()
        };
        for (at, toward) in [([980.0, 10.0], [1.0, 0.0]), ([1020.0, -20.0], [-1.0, 0.0])] {
            let (mut w, feet) = open_gate(true, shut, at, 3, toward);
            assert!(w.gap_aside(feet, toward, None).is_none(), "not opened by E");
            w.opens.push(key(7));
            let g = w.go_round(feet, toward, None, None).expect("told");
            assert_eq!(g.words(), GATE_OPEN);
            let aim = "objective: 900 units - next turn 541 units to the right (way 900, checked)";
            let line = crate::words::blocked_with_way(
                "blocked - ahead (a door)".into(),
                Some(aim),
                Some(&g.words()),
            );
            assert_eq!(line, "blocked - ahead (a door) - press E to open it");
            let along = [feet, [feet[0], -600.0, 0.0], [feet[0] + 10.0, -900.0, 0.0]];
            let g = w.go_round(feet, toward, None, Some(&along)).unwrap();
            let line = crate::words::blocked_with_way(
                "blocked - ahead (a door)".into(),
                Some(aim),
                Some(&g.words()),
            );
            assert_eq!(
                line,
                "blocked - ahead (a door) - press E to open it, but the way does not go through this gate: next turn 541 units to the right"
            );
        }
        let off = Options {
            door_shut_open: false,
            ..shut
        };
        let (mut w, feet) = open_gate(true, off, [980.0, 10.0], 3, [1.0, 0.0]);
        w.opens.push(key(7));
        assert!(w
            .go_round(feet, [1.0, 0.0], None, None)
            .is_none_or(|g| g.gate.is_none()));
    }

    /// The 37th session's `pass it on the left` at the yard's boulder gave
    /// no passage: a side is now said where a walk round the held place
    /// finds room, else none (turn back).
    #[test]
    fn a_held_place_has_room_only_on_the_side_a_walk_round_it_passes() {
        let way = [[500.0, 0.0, 0.0], [2000.0, 0.0, 0.0]];
        let at = [1000.0 - 17.0, 0.0, 0.0];
        // The wall ends at y 100: room on the left (+Y) only.
        let w = walled(-2000.0, 100.0);
        assert_eq!(w.room_beside(&way, at, None), Room::Left);
        assert_eq!(w.room_beside(&way, at, Some(Room::Right)), Room::Left);
        // Ends at y -100: room on the right only, whatever is tried first.
        let w = walled(-100.0, 2000.0);
        assert_eq!(w.room_beside(&way, at, Some(Room::Left)), Room::Right);
        // Across the whole ground: no room; back off.
        let w = walled(-2000.0, 2000.0);
        assert_eq!(
            w.room_beside(&way, at, None),
            Room::Back {
                units: 200,
                left: None
            }
        );
    }

    /// The 38th session's side led beside the hold but not back to the
    /// way: room on the right of a wall, then a fence between that lane
    /// and the way; the walk round must come back onto the way past the
    /// hold, so neither side counts there, and the right does once the
    /// fence ends before the rejoin.
    #[test]
    fn a_side_counts_only_where_the_walk_round_rejoins_the_way() {
        let way = [[500.0, 0.0, 0.0], [2000.0, 0.0, 0.0]];
        let at = [1000.0 - 17.0, 0.0, 0.0];
        let fenced =
            |x1: f64| walled_hulls(&[[980.0, 1020.0, -100.0, 2000.0], [1020.0, x1, -60.0, -40.0]]);
        // The right gets beside the hold, not back onto the way: no side
        // (round 44 said one to try); back off (since the forty-fifth
        // round).
        assert_eq!(
            fenced(3000.0).room_beside(&way, at, None),
            Room::Back {
                units: 200,
                left: None
            }
        );
        assert_eq!(fenced(1100.0).room_beside(&way, at, None), Room::Right);
        assert_eq!(
            point_along(&way, [600.0, 30.0, 5.0], 2000.0),
            [2000.0, 0.0, 5.0]
        );
        assert_eq!(
            point_along(&way, [600.0, 30.0, 5.0], 100.0),
            [700.0, 0.0, 5.0]
        );
    }

    /// The 43rd F's way by the wooden bridge turned back twice: the check
    /// passed a leg its straight walk slid off because a copy steered
    /// toward the leg's end got through (round 44), so the gap was not
    /// refused nor kept, and the way went on through it. A leg the straight
    /// walk slides off by more than [`CHECK_SLIDE_RADII`] radii is refused
    /// at the slide when no bend off what it brushes, with a radius of room
    /// (`Walker::bend_point`, since the fifty-second round), walks it.
    #[test]
    fn a_leg_the_straight_walk_slides_off_is_refused() {
        // A leg after the first.
        let way = [[500.0, 0.0, 0.0], [500.0, 300.0, 0.0], [2000.0, 300.0, 0.0]];
        // A post whose side meets the walker's line a little off its
        // centre, in a passage of thick walls a walker's width apart: the
        // straight walk is held there and no bend has room.
        let side = |y0: f64, y1: f64| -> Vec<[f64; 3]> {
            (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { 900.0 } else { 1100.0 },
                        if i & 2 == 0 { y0 } else { y1 },
                        if i & 4 == 0 { 0.0 } else { 200.0 },
                    ]
                })
                .collect()
        };
        let w = walled_solids(&[
            post(1000.0, 308.0, 30.0),
            side(316.0, 420.0),
            side(180.0, 284.0),
        ]);
        assert!(w.bend_point(way[1], way[2]).is_none());
        let c = w.check_way_with(&way, 4000.0, CHECK_SLIDE_RADII).unwrap();
        let (at, stop, _) = c.refused.clone().expect("refused at the slide");
        assert!(
            matches!(
                stop,
                Some(
                    fo4_walk::controller::ProbeStop::Slid
                        | fo4_walk::controller::ProbeStop::Blocked
                )
            ),
            "{stop:?}"
        );
        assert!(!c.whole);
        assert!((at[0] - 1000.0).abs() < 120.0, "{at:?}");
        // With room beside the post (no slide), the leg passes.
        let open = walled_solids(&[post(1000.0, 200.0, 30.0)]);
        let c = open
            .check_way_with(&way, 4000.0, CHECK_SLIDE_RADII)
            .unwrap();
        assert!(c.refused.is_none() && c.whole, "{c:?}");
    }

    /// The 50th L's straight walk to the lift yard's way out slid off a
    /// fixed piece of the opening while the way's own corners passed it,
    /// and the place was kept refused for the session: the first turn
    /// told of whose straight walk slides is checked along the way's
    /// corners folded into it (since the fifty-second round).
    #[test]
    fn a_first_turn_whose_straight_walk_slides_is_checked_along_the_folded_corners() {
        let w = walled_solids(&[post(1000.0, 8.0, 30.0)]);
        let feet = w.character.as_ref().unwrap().feet;
        // A corner 60 units off the straight line: folded into the turn.
        let way = [feet, [1000.0, -60.0, 0.0], [2000.0, 0.0, 0.0]];
        assert_eq!(crate::route::next_turn(&way, feet).unwrap().at, way[2]);
        let c = w.check_way(&way, 4000.0).unwrap();
        assert!(c.refused.is_none() && c.whole, "{c:?}");
        // Corners that do not pass are refused as before.
        let into = [feet, [1000.0, 8.0, 0.0], [2000.0, 0.0, 0.0]];
        let c = w.check_way(&into, 4000.0).unwrap();
        assert!(c.refused.is_some(), "{c:?}");
    }

    /// A leg along which a walker would touch a wall beside it is checked
    /// bent off the wall, a radius of room about the bend (since the
    /// fifty-second round); a wall across a leg is refused as before.
    #[test]
    fn a_first_leg_that_slides_is_checked_bent_off_what_it_brushes() {
        let w = walled_hulls(&[[900.0, 1100.0, 10.0, 40.0]]);
        let feet = w.character.as_ref().unwrap().feet;
        let r = w.character.as_ref().unwrap().params.radius;
        assert!(w.crowded([1000.0, 0.0, 0.0], 0.0).is_some());
        let q = w.bend_point(feet, [2000.0, 0.0, 0.0]).unwrap();
        assert!(q[0] > 900.0 && q[0] < 1100.0, "{q:?}");
        assert!(
            q[1] <= 10.0 - 2.0 * r && q[1] >= 10.0 - 2.0 * r - CORNER_STEP - 1.0,
            "{q:?}"
        );
        assert!(w.crowded(q, r).is_none());
        assert!(w.bend_point(feet, [2000.0, -500.0, 0.0]).is_none());
        // A post a little off the first leg's line: the straight walk
        // slides off it, the bent one passes.
        let p = walled_solids(&[post(1000.0, 8.0, 30.0)]);
        let feet = p.character.as_ref().unwrap().feet;
        let c = p.check_way(&[feet, [2000.0, 0.0, 0.0]], 4000.0).unwrap();
        assert!(c.refused.is_none() && c.whole, "{c:?}");
        // What was walked instead is kept (since the fifty-sixth round, for
        // the notes): the bend, then the turn.
        let rw = c.rewalk.clone().expect("walked again");
        assert_eq!((rw.from, rw.to), (1, 1));
        assert_eq!(rw.bends.len(), 1);
        assert_eq!(rw.walked, vec![rw.bends[0], [2000.0, 0.0, 0.0]]);
        assert!(rw.slid[0] < 1000.0, "{rw:?}");
        // The same post on a later leg: walked straight, refused at the
        // slide (since the fifty-third round; round 52 passed it bent while
        // the way shown kept the straight leg).
        let p = walled_solids(&[post(1000.0, 308.0, 30.0)]);
        let feet = p.character.as_ref().unwrap().feet;
        let way = [feet, [500.0, 300.0, 0.0], [2000.0, 300.0, 0.0]];
        assert!(p.bend_point(way[1], way[2]).is_some());
        let c = p.check_way(&way, 4000.0).unwrap();
        let (at, _, _) = c.refused.clone().expect("a later leg is not bent");
        assert!((at[0] - 1000.0).abs() < 120.0, "{at:?}");
        // Asked again from the leg's start, it is the first leg and passes.
        let from = walled_solids_at(&[post(1000.0, 308.0, 30.0)], [500.0, 300.0]);
        let feet = from.character.as_ref().unwrap().feet;
        let c = from.check_way(&[feet, way[2]], 4000.0).unwrap();
        assert!(c.refused.is_none() && c.whole, "{c:?}");
        // A wall the straight first leg meets head on, with room past its
        // end: refused, bend or not (since the fifty-third round; round 52
        // passed such a leg bent, and the person told the straight leg was
        // stopped where the check had walked round).
        let head_on = walled(-10.0, 200.0);
        let feet = head_on.character.as_ref().unwrap().feet;
        assert!(head_on.bend_point(feet, [2000.0, 0.0, 0.0]).is_some());
        let c = head_on
            .check_way(&[feet, [2000.0, 0.0, 0.0]], 4000.0)
            .unwrap();
        let (_, stop, _) = c.refused.clone().expect("refused head on");
        assert_eq!(
            stop,
            Some(fo4_walk::controller::ProbeStop::Blocked),
            "{c:?}"
        );
        // A wall across a leg: no bend, refused as before.
        let across = walled(-500.0, 500.0);
        let feet = across.character.as_ref().unwrap().feet;
        let c = across
            .check_way(&[feet, [2000.0, 0.0, 0.0]], 4000.0)
            .unwrap();
        assert!(c.refused.is_some(), "{c:?}");
    }

    /// Held ahead with a wall right behind too (the headless sloppy person
    /// backed off as `back off 200 units` said into a low piece and stood
    /// there): no side and no step back gives the turn out, not `back off`.
    #[test]
    fn a_walker_with_no_side_and_no_step_back_is_told_the_way_out() {
        let feet = [980.0 - 17.0, 0.0, 0.0];
        let w = walled_hulls(&[
            [980.0, 1020.0, -2000.0, 2000.0],
            [880.0, 935.0, -2000.0, 2000.0],
        ]);
        let g = w.go_round(feet, [1.0, 0.0], None, None).unwrap();
        assert_eq!((g.left, g.turn), (None, 90.0), "{g:?}");
        assert_eq!(g.words(), "way out: to the left");
        let g = w.go_round(feet, [1.0, 0.0], Some(false), None).unwrap();
        assert_eq!(g.words(), "way out: to the right");
        let r = crate::words::reading(&format!("blocked - ahead - {}", g.words()));
        assert_eq!(
            (r.turn, r.walk),
            (-crate::words::READ_SIDE, crate::words::READ_OUT)
        );
        // A short step back only: said as far as it walks.
        let w = walled_hulls(&[
            [980.0, 1020.0, -2000.0, 2000.0],
            [850.0, 870.0, -2000.0, 2000.0],
        ]);
        // (Since the forty-seventh round the back key's own sweep: the
        // walker's radius short of the wall, rounded down to tens.)
        let g = w.go_round(feet, [1.0, 0.0], None, None).unwrap();
        assert_eq!((g.left, g.turn, g.back), (None, 0.0, 70.0), "{g:?}");
        assert_eq!(g.words(), "back off 70 units");
    }

    /// A deck 200 high along +X from `x0` to 8000, `half` units either side
    /// of y 0, over flat ground, with a wall across it at x 980..1020
    /// when `wall`; the walker standing on it at (500, 0) or, with the
    /// deck beginning past 500, at (963, 0).
    fn decked(x0: f64, half: f64, wall: bool) -> Walker {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        world
            .add_triangles(
                &[
                    [
                        [-2000.0, -2000.0, 0.0],
                        [8000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                    ],
                    [
                        [-2000.0, -2000.0, 0.0],
                        [8000.0, 2000.0, 0.0],
                        [-2000.0, 2000.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
        let hull = |x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64| -> Vec<[f64; 3]> {
            (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { x0 } else { x1 },
                        if i & 2 == 0 { y0 } else { y1 },
                        if i & 4 == 0 { z0 } else { z1 },
                    ]
                })
                .collect()
        };
        world
            .add_hull(&hull(x0, 8000.0, -half, half, 0.0, 200.0), 0.0, "deck", &b)
            .unwrap();
        if wall {
            world
                .add_hull(
                    &hull(980.0, 1020.0, -half, half, 200.0, 400.0),
                    0.0,
                    "wall",
                    &b,
                )
                .unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let land: std::collections::BTreeSet<[i32; 2]> =
            [[0, 0], [0, -1], [-1, 0], [-1, -1]].into_iter().collect();
        let x = if x0 < 500.0 { 500.0 } else { 963.0 };
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [x, 0.0, 205.0],
            facing: None,
        };
        let mut w = Walker::new(
            world,
            vec![None, None],
            Script::parse("0 face 0\n2 end\n").unwrap(),
            Options::default(),
        )
        .unwrap()
        .with_land(Some(land));
        let _ = w.step(0.0, Some(&start)).unwrap();
        w
    }

    /// The sloppy person from the fork read `back off 200 units` on the
    /// deck's approach and fell over 400 units: the back key's sweep had
    /// counted the fall as walked (forty-eighth round). A walk of the keys
    /// that falls more than [`KEYS_FALL`] is cut where the feet left the
    /// ground, and no way round says a move that falls.
    #[test]
    fn a_walk_of_the_keys_off_a_deck_is_a_fall_and_no_way_round() {
        let w = decked(-1000.0, 100.0, false);
        let feet = w.character.as_ref().unwrap().feet;
        assert!(feet[2] > 190.0, "{feet:?}");
        assert_eq!(w.keys_fall(feet, 90.0, 300.0), Some(true));
        assert_eq!(w.keys_fall(feet, 0.0, 300.0), Some(false));
        let (got, _, fell) = w.keys_walk_from_falls(feet, &[(90.0, 1.0, 300.0)]).unwrap();
        assert_eq!(fell, Some(0));
        assert!(got[0] < 100.0, "{got:?}");
        // Held at a wall across the deck whose end lies 113 units behind:
        // a back-off said is one the back key walks without falling.
        let w = decked(850.0, 100.0, true);
        let feet = w.character.as_ref().unwrap().feet;
        assert!(feet[2] > 190.0 && (feet[0] - 963.0).abs() < 2.0, "{feet:?}");
        let g = w.go_round(feet, [1.0, 0.0], None, None);
        if let Some(g) = g {
            assert!(g.back < 113.0, "{g:?}");
            let legs: Vec<(f64, f64, f64)> = if g.turn != 0.0 {
                vec![(g.turn, 1.0, GO_ROUND_ON)]
            } else {
                vec![(0.0, -1.0, g.back)]
            };
            let (_, _, fell) = w.keys_walk_from_falls(feet, &legs).unwrap();
            assert_eq!(fell, None, "{g:?}");
        }
    }

    /// W2c: the distance on the ground from a point to a platform's box
    /// (0 over or under it), which decides a ride near enough to ask the
    /// world beyond its load doors ahead; a square's middle lies in it.
    #[test]
    fn a_box_is_near_by_its_ground_distance() {
        let b = ([0.0, 0.0, 0.0], [100.0, 50.0, 10.0]);
        assert_eq!(box_ground_distance(b, [50.0, 25.0, -500.0]), 0.0);
        assert_eq!(box_ground_distance(b, [130.0, 25.0, 5.0]), 30.0);
        assert_eq!(box_ground_distance(b, [-30.0, 90.0, 5.0]), 50.0);
        for sq in [[0, 0], [-22, 22], [-23, -1], [5, -7]] {
            assert_eq!(crate::world::square(crate::world::square_middle(sq)), sq);
        }
    }

    /// W2c: the cue's straight walk ([`Walker::walks_to`]) begun and
    /// walked a few ticks at a time answers as the walk made at once, on
    /// the deck and off it, behind the wall and in the open.
    #[test]
    fn a_walk_to_a_point_in_steps_answers_as_one_walk() {
        for (x0, half, wall) in [(-1000.0, 100.0, false), (-1000.0, 100.0, true)] {
            let w = decked(x0, half, wall);
            let feet = w.character.as_ref().unwrap().feet;
            let mut seen = std::collections::BTreeSet::new();
            for to in [
                [feet[0] + 300.0, feet[1], feet[2]],
                [feet[0] - 600.0, feet[1] + 200.0, 0.0],
                [feet[0], feet[1] + 900.0, 0.0],
                [feet[0] + 1500.0, feet[1] - 300.0, 0.0],
            ] {
                let whole = w.walks_to(to);
                seen.insert(whole);
                for most in [1, 3, 7, 50, u64::MAX] {
                    let mut k = w.walks_to_begin(to).unwrap();
                    let mut calls = 0;
                    let got = loop {
                        calls += 1;
                        if let Some(x) = w.walks_to_on(&mut k, most) {
                            break Some(x);
                        }
                        assert!(calls < 100_000);
                    };
                    assert_eq!(got, whole, "{x0} {wall} {to:?} {most}");
                    assert_eq!(w.walks_to_on(&mut k, 0), whole);
                    if most == 1 && k.walked() > 1 {
                        assert!(
                            calls > 1,
                            "a walk of one tick at a time takes several calls"
                        );
                    }
                }
            }
            assert!(seen.contains(&Some(true)), "{seen:?}");
            if wall {
                assert!(seen.contains(&Some(false)), "{seen:?}");
            }
        }
    }

    /// W3: the objective aid's walks of the forward key are walked a few
    /// ticks at a time (in the vault's pod room one walk took 1.5 s of a
    /// slice). Walked to its end in steps of any size, a begun walk gives
    /// `keys_fall`'s answer: off the deck's side, along it, into the wall
    /// across it, from the feet and from a copy set down elsewhere.
    #[test]
    fn a_walk_of_the_keys_in_steps_answers_as_one_walk() {
        for (x0, half, wall) in [(-1000.0, 100.0, false), (-1000.0, 100.0, true)] {
            let w = decked(x0, half, wall);
            let feet = w.character.as_ref().unwrap().feet;
            let elsewhere = [feet[0] + 300.0, feet[1] + 40.0, feet[2]];
            let mut seen = std::collections::BTreeSet::new();
            for from in [feet, elsewhere] {
                for (heading, units) in [(90.0, 300.0), (0.0, 300.0), (0.0, 1200.0), (-90.0, 600.0)]
                {
                    let whole = w.keys_fall(from, heading, units);
                    seen.insert(whole);
                    for most in [1, 3, 7, 50, usize::MAX] {
                        let mut k = w.keys_fall_begin(from, heading, units).unwrap();
                        let mut calls = 0;
                        let got = loop {
                            calls += 1;
                            if let Some(x) = w.keys_fall_on(&mut k, most) {
                                break Some(x);
                            }
                            assert!(calls < 100_000);
                        };
                        assert_eq!(got, whole, "{x0} {wall} {from:?} {heading} {units} {most}");
                        // Asked again once ended: the same answer, no tick.
                        assert_eq!(w.keys_fall_on(&mut k, 0), whole);
                        if most == 1 {
                            assert!(
                                calls > 1,
                                "a walk of one tick at a time takes several calls"
                            );
                        }
                    }
                }
            }
            assert!(seen.contains(&Some(true)) && seen.contains(&Some(false)));
        }
        // No ticks given: no answer yet, nothing walked.
        let w = decked(-1000.0, 100.0, false);
        let feet = w.character.as_ref().unwrap().feet;
        let mut k = w.keys_fall_begin(feet, 90.0, 300.0).unwrap();
        assert_eq!(w.keys_fall_on(&mut k, 0), None);
        assert_eq!(k.walked, 0);
    }

    /// The walks' token stays while nothing they read changes, and changes
    /// with a hidden source and with the run key.
    #[test]
    fn the_walks_token_follows_the_world_and_the_run_key() {
        let mut w = decked(-1000.0, 100.0, true);
        let t = w.walks_token();
        assert_eq!(w.walks_token(), t);
        assert!(w.live.space_mut().set_hidden(&crate::live::BASE, 0, true));
        let hidden = w.walks_token();
        assert_ne!(hidden, t);
        assert!(w.live.space_mut().set_hidden(&crate::live::BASE, 0, false));
        assert_eq!(w.walks_token(), t);
        w.controls.run = !w.controls.run;
        assert_ne!(w.walks_token(), t);
    }

    /// W2d: the way round walked a few ticks at a time across passes
    /// ([`Walker::go_round_begin`], [`Walker::go_round_on`]) answers as
    /// [`Walker::go_round_held`] at once: a side, a back-off, a way out, a
    /// fall refused and no way round at all, from one tick a pass to the
    /// whole search in one.
    #[test]
    fn the_way_round_in_steps_answers_as_the_way_round_at_once() {
        let way = vec![[500.0, 0.0, 0.0], [2000.0, 0.0, 0.0]];
        let pocket = || {
            walled_hulls(&[
                [980.0, 1020.0, -2000.0, 2000.0],
                [920.0, 935.0, -2000.0, 2000.0],
                [935.0, 980.0, 30.0, 60.0],
                [935.0, 980.0, -60.0, -30.0],
            ])
        };
        let near = [980.0 - 17.0, 0.0, 0.0];
        // The walker, feet, facing, side preferred, with the way, no back-off.
        type Case = (Walker, [f64; 3], [f64; 2], Option<bool>, bool, bool);
        let mut cases: Vec<Case> = vec![
            (pocket(), near, [1.0, 0.0], None, false, false),
            (
                walled_hulls(&[
                    [980.0, 1020.0, -2000.0, 2000.0],
                    [830.0, 845.0, -2000.0, 2000.0],
                ]),
                near,
                [1.0, 0.0],
                None,
                false,
                false,
            ),
            (walled(-120.0, 2000.0), near, [1.0, 0.0], None, true, false),
            (
                walled(-120.0, 2000.0),
                near,
                [1.0, 0.0],
                Some(true),
                true,
                false,
            ),
            (
                walled(-2000.0, 2000.0),
                near,
                [1.0, 0.0],
                Some(false),
                true,
                false,
            ),
            (walled(-2000.0, 2000.0), near, [1.0, 0.0], None, false, true),
        ];
        for (x0, wall, forward) in [
            (-1000.0, false, [0.0, 1.0]),
            (850.0, true, [1.0, 0.0]),
            (850.0, true, [0.6, 0.8]),
        ] {
            let w = decked(x0, 100.0, wall);
            let feet = w.character.as_ref().unwrap().feet;
            cases.push((w, feet, forward, None, false, false));
        }
        let mut answers = Vec::new();
        for (w, feet, forward, prefer, with_way, no_back) in &cases {
            let way = with_way.then(|| way.clone());
            let whole = w.go_round_held(w.held, *feet, *forward, *prefer, way.as_deref(), *no_back);
            answers.push(whole);
            for (most, every) in [(1u64, 1usize), (7, 2), (u64::MAX, usize::MAX)] {
                let ask = GoRoundAsk {
                    held: w.held,
                    feet: *feet,
                    forward: *forward,
                    prefer: *prefer,
                    way: way.clone(),
                    no_back: *no_back,
                };
                let mut s = w.go_round_begin(ask).unwrap();
                let mut asked = 0usize;
                let mut out_of_time = || {
                    asked += 1;
                    asked.is_multiple_of(every)
                };
                let got = loop {
                    if let Some(g) = w.go_round_on(&mut s, most, &mut out_of_time) {
                        break g;
                    }
                    assert!(s.passes < 1_000_000, "the search ends");
                };
                assert_eq!(got, whole, "{most} ticks at a time from {feet:?}");
                // An ended search answers again at once.
                assert_eq!(w.go_round_on(&mut s, 0, &mut || true), Some(whole));
                if most == 1 && s.walks() > 0 {
                    assert!(s.passes > s.walks(), "one tick a pass: several passes");
                }
                if most == u64::MAX {
                    assert_eq!(s.passes, 1, "the whole search in one pass");
                }
            }
        }
        // The cases cover each kind of answer.
        assert!(answers.iter().any(|g| g.is_none()), "{answers:?}");
        assert!(answers.iter().any(|g| g.is_some_and(|g| g.left.is_some())));
        assert!(answers
            .iter()
            .any(|g| g.is_some_and(|g| g.left.is_none() && g.back > 0.0)));
        assert!(answers
            .iter()
            .any(|g| g.is_some_and(|g| g.left.is_none() && g.turn != 0.0)));
    }

    /// The 45th B read `back off 200 units`, moved 21 units and read
    /// `blocked - behind you ... back off 200 units`: with nothing else
    /// walking, round 46 said the longest back-off tried whatever the back
    /// key walked. A back-off is now the distance the back key walks, and
    /// none under the least worth saying; in a pocket where nothing walks
    /// nothing is said (the way's own words stand).
    #[test]
    fn a_back_off_said_is_one_the_back_key_walks() {
        let feet = [980.0 - 17.0, 0.0, 0.0];
        let pocket = walled_hulls(&[
            [980.0, 1020.0, -2000.0, 2000.0],
            [920.0, 935.0, -2000.0, 2000.0],
            [935.0, 980.0, 30.0, 60.0],
            [935.0, 980.0, -60.0, -30.0],
        ]);
        let g = pocket.go_round(feet, [1.0, 0.0], None, None);
        assert!(g.is_none(), "{g:?}");
        // The back key walks 100 units: said as walked, not 200.
        let w = walled_hulls(&[
            [980.0, 1020.0, -2000.0, 2000.0],
            [830.0, 845.0, -2000.0, 2000.0],
        ]);
        let g = w.go_round(feet, [1.0, 0.0], None, None).unwrap();
        assert_eq!((g.left, g.turn), (None, 0.0), "{g:?}");
        assert!(g.back >= GO_ROUND_BACK_LEAST && g.back <= 110.0, "{g:?}");
        let (got, _) = w.keys_walk_from(feet, &[(0.0, -1.0, g.back)]).unwrap();
        assert!(got[0] >= g.back - 1e-6, "{got:?} {g:?}");
        // Left out: the way out instead.
        let g = w.go_round_with(feet, [1.0, 0.0], None, None, true).unwrap();
        assert_eq!((g.left, g.back), (None, 0.0), "{g:?}");
        assert!(g.words().starts_with("way out: "), "{g:?}");
    }

    /// The 43rd L read `held 34 units to the right, try passing it on the
    /// right` at a creek: no walk round passed and the side said was one
    /// to try (round 44); the person moved sideways and never forward. The
    /// side said is one the walker's own collision test passes from where
    /// it stands; where none does, how far to back off.
    #[test]
    fn a_side_said_at_a_hold_is_one_the_walker_passes() {
        let way = [[500.0, 0.0, 0.0], [2000.0, 0.0, 0.0]];
        let at = [1000.0 - 17.0, 0.0, 0.0];
        // A wall across the way, open far on the right (-Y), and a second
        // wall across the whole ground beyond it: the walks round on the
        // right get past the first wall but nothing gets back onto the way.
        let w = walled_hulls(&[
            [980.0, 1020.0, -200.0, 2000.0],
            [1100.0, 1120.0, -2000.0, 2000.0],
        ]);
        let room = w.room_beside(&way, at, None);
        assert_eq!(
            room,
            Room::Back {
                units: 200,
                left: None
            }
        );
        // The walker's own test from its feet against a wall ending 120
        // units to its right: right, and stable whichever side is
        // preferred; a wall across everything: back off, no side.
        let w = walled(-120.0, 2000.0);
        let feet = [980.0 - 17.0, 0.0, 0.0];
        for prefer in [None, Some(true), Some(false)] {
            let g = w.go_round(feet, [1.0, 0.0], prefer, Some(&way)).unwrap();
            assert_eq!(g.left, Some(false), "{prefer:?}");
            assert!(g.back < 1.0);
            assert_eq!(g.words(), "on the right");
        }
        let w = walled(-2000.0, 2000.0);
        let g = w
            .go_round(feet, [1.0, 0.0], Some(false), Some(&way))
            .unwrap();
        assert_eq!(g.left, None);
        assert_eq!(g.words(), "back off 200 units");
        // With no way to rejoin, the same wall across everything: no side;
        // a side found only after backing off says the distance first.
        let w = walled_hulls(&[[980.0, 1020.0, -2000.0, 2000.0]]);
        assert!(w
            .go_round(feet, [1.0, 0.0], None, None)
            .unwrap()
            .left
            .is_none());
        assert_eq!(
            GoRound {
                back: 64.0,
                left: Some(true),
                turn: 0.0,
                aside: 0.0,
                not_through: false,
                gate: None,
            }
            .words(),
            "back off 60 units, then on the left"
        );
    }

    /// The 37th A's return flipped back while the person stood on a leg
    /// still open: a newer way that turns back is not taken while the leg
    /// to the shown way's next turn walks; one that does not turn back,
    /// or a shown leg that is shut, is.
    #[test]
    fn a_way_that_turns_back_does_not_replace_a_leg_that_walks() {
        let shown = [[500.0, 0.0, 0.0], [1500.0, 0.0, 0.0], [2000.0, 0.0, 0.0]];
        let back = [[500.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 900.0, 0.0]];
        let aside = [[500.0, 0.0, 0.0], [900.0, 300.0, 0.0], [2000.0, 300.0, 0.0]];
        let open = walled(1500.0, 1600.0);
        assert!(open.keeps_leg(&shown, &back));
        assert!(!open.keeps_leg(&shown, &aside));
        let shut = walled(-2000.0, 2000.0);
        assert!(!shut.keeps_leg(&shown, &back));
    }

    /// When every search's way is refused, the one that gets nearest the
    /// goal past its held place is shown, not the last searched.
    #[test]
    fn of_refused_ways_the_one_held_nearest_the_goal_is_shown() {
        let way = |length: f64| crate::route::Way {
            points: vec![[0.0; 3], [length, 0.0, 0.0]],
            length,
            cells: 1,
            meshes: 1,
            triangles: 1,
            expanded: 1,
            snapped: [0.0; 2],
            crossings: Vec::new(),
            narrows: Vec::new(),
            narrow_half: Vec::new(),
        };
        let check = |checked: f64| WayCheck {
            checked,
            whole: false,
            refused: Some(([checked, 0.0, 0.0], None, None)),
            wall: None,
            room: None,
            rewalk: None,
        };
        // 10,600 held at 1,100 (9,500 left) against 18,430 held at 4,318.
        let mut tried = vec![
            (way(10_600.0), check(1_100.0)),
            (way(18_430.0), check(4_318.0)),
        ];
        let (w, c) = best_refused(&mut tried).unwrap();
        assert_eq!((w.length, c.checked), (10_600.0, 1_100.0));
        assert!(tried.is_empty());
        assert!(best_refused(&mut tried).is_none());
    }

    /// The 32nd sessions: `blocked - low obstacle` against a barricade's
    /// post and rail. The hold's height was the box top of the one
    /// primitive the tick met last: here a board 30 units high standing
    /// half a unit proud of a 300-unit wall. It is now how high the shapes
    /// touching the walker reach, the wall's part beside the board counted:
    /// the top of the capsule's core. Against the board alone it stays the
    /// board's top.
    #[test]
    fn the_hold_reads_how_high_the_touching_shapes_reach() {
        let b = Budget::new(1 << 24);
        let world = |wall: bool| {
            let mut w = World::new();
            w.add_triangles(
                &[
                    [
                        [-500.0, -500.0, 0.0],
                        [500.0, -500.0, 0.0],
                        [500.0, 500.0, 0.0],
                    ],
                    [
                        [-500.0, -500.0, 0.0],
                        [500.0, 500.0, 0.0],
                        [-500.0, 500.0, 0.0],
                    ],
                ],
                "ground",
                &b,
            )
            .unwrap();
            let face = |x: f64, z0: f64, z1: f64| {
                [
                    [[x, -500.0, z0], [x, 500.0, z0], [x, 500.0, z1]],
                    [[x, -500.0, z0], [x, 500.0, z1], [x, -500.0, z1]],
                ]
            };
            w.add_triangles(&face(100.0, 0.0, 30.0), "board", &b)
                .unwrap();
            if wall {
                w.add_triangles(&face(100.5, 30.0, 300.0), "wall", &b)
                    .unwrap();
            }
            w.rebuild(256.0, &b).unwrap();
            w
        };
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [0.0, 0.0, 5.0],
            facing: None,
        };
        let text = "0 face 0\n0.5 forward on\n3 forward off\n4 end\n";
        let top = |wall: bool| {
            let opts = Options {
                held_cue: true,
                ..Options::default()
            };
            let mut w =
                Walker::new(world(wall), vec![None], Script::parse(text).unwrap(), opts).unwrap();
            let mut tops = Vec::new();
            let mut now = 0.0;
            loop {
                match w.step(now, Some(&start)).unwrap() {
                    Next::Slice(s) => {
                        now = s.until;
                        tops.extend(w.held().and_then(|h| h.top));
                    }
                    Next::Finish => break,
                    Next::Stop => panic!("stopped"),
                }
            }
            tops.into_iter().fold(f64::MIN, f64::max)
        };
        let p = Params::PROVISIONAL;
        let walled = top(true);
        assert!((walled - (p.height - p.radius)).abs() < 1e-6, "{walled}");
        let board = top(false);
        assert!(board > 28.0 && board <= 30.0 + 1e-6, "{board}");
    }

    /// The hold the window's status line reads: it begins at a blocked
    /// tick, goes on while the feet stay put (blocked or not), ends with
    /// progress or with the keys let go.
    /// A small bridge over a creek: the way over its deck is narrow, the
    /// banks and a lane between two walls are not.
    #[test]
    fn narrow_ground_with_a_drop_on_both_sides_is_found_along_the_way() {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        let quad = |x0: f64, x1: f64, y0: f64, y1: f64, z: f64| {
            [
                [[x0, y0, z], [x1, y0, z], [x1, y1, z]],
                [[x0, y0, z], [x1, y1, z], [x0, y1, z]],
            ]
        };
        for (n, q) in [
            quad(-1000.0, 0.0, -1000.0, 1000.0, 200.0),
            quad(400.0, 1400.0, -1000.0, 1000.0, 200.0),
            quad(0.0, 400.0, -1000.0, 1000.0, 0.0),
            quad(0.0, 400.0, -50.0, 50.0, 200.0),
        ]
        .iter()
        .enumerate()
        {
            world.add_triangles(q, &format!("part{n}"), &b).unwrap();
        }
        // Two walls along a lane on the far bank.
        for y in [-90.0_f64, 90.0] {
            let corners: Vec<[f64; 3]> = (0..8)
                .map(|i| {
                    [
                        if i & 1 == 0 { 800.0 } else { 1200.0 },
                        y + if i & 2 == 0 { -10.0 } else { 10.0 },
                        if i & 4 == 0 { 200.0 } else { 400.0 },
                    ]
                })
                .collect();
            world.add_hull(&corners, 0.0, "wall", &b).unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let w = Walker::new(
            world,
            vec![None; 6],
            Script::parse("0 end\n").unwrap(),
            Options::default(),
        )
        .unwrap();
        let way = [[-500.0, 0.0, 200.0], [1300.0, 0.0, 200.0]];
        let n = w.narrows(&way, 6000.0);
        assert_eq!(n.len(), 1, "{n:?}");
        let [a, z] = n[0];
        assert!(a[0] >= -32.0 && a[0] <= 32.0, "{a:?}");
        assert!(z[0] >= 368.0 && z[0] <= 432.0, "{z:?}");
        // Only as far as asked.
        assert!(w.narrows(&way, 300.0).is_empty());
        // The deck is 100 wide: half width 48 in steps of 8 (since the
        // forty-seventh round, for lining up with it).
        let half = w.narrow_halves(&way, &n);
        assert_eq!(half, vec![48.0]);
        let off_centre = w.narrow_half_width([100.0, 30.0, 200.0], [0.0, 1.0]);
        assert_eq!(off_centre, 16.0);
    }

    /// The 49th L walked a way shown from far back (it stayed shown over
    /// every newer answer) and its first 6000 units ended before the
    /// footbridge, so the line never said `narrow crossing` (fifty-first
    /// round): the stretches are looked for from the feet's place along
    /// the way, and a stretch the feet stand on keeps its entry.
    #[test]
    fn narrow_ground_is_looked_for_from_the_feet_on_a_long_way() {
        let b = Budget::new(1 << 24);
        let mut world = World::new();
        let quad = |x0: f64, x1: f64, y0: f64, y1: f64, z: f64| {
            [
                [[x0, y0, z], [x1, y0, z], [x1, y1, z]],
                [[x0, y0, z], [x1, y1, z], [x0, y1, z]],
            ]
        };
        for (n, q) in [
            quad(-9000.0, 0.0, -1000.0, 1000.0, 200.0),
            quad(400.0, 1400.0, -1000.0, 1000.0, 200.0),
            quad(0.0, 400.0, -1000.0, 1000.0, 0.0),
            quad(0.0, 400.0, -50.0, 50.0, 200.0),
        ]
        .iter()
        .enumerate()
        {
            world.add_triangles(q, &format!("part{n}"), &b).unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let w = Walker::new(
            world,
            vec![None; 4],
            Script::parse("0 end\n").unwrap(),
            Options::default(),
        )
        .unwrap();
        // The way begins 8000 units before the deck.
        let way = [
            [-8000.0, 0.0, 200.0],
            [-3000.0, 10.0, 200.0],
            [1300.0, 0.0, 200.0],
        ];
        assert!(w.narrows(&way, 6000.0).is_empty());
        for feet in [[-600.0, 0.0, 200.0], [-40.0, 30.0, 200.0]] {
            let n = w.narrows_from(&way, feet, 6000.0);
            assert_eq!(n.len(), 1, "{feet:?} {n:?}");
            assert!(n[0][0][0] >= -32.0 && n[0][0][0] <= 32.0, "{n:?}");
            assert!(n[0][1][0] >= 368.0 && n[0][1][0] <= 432.0, "{n:?}");
        }
        // On the deck: its entry kept.
        let on = w.narrows_from(&way, [200.0, 0.0, 200.0], 6000.0);
        assert_eq!(on.len(), 1, "{on:?}");
        assert!(on[0][0][0] <= 32.0, "{on:?}");
        // Far before it, only as far as asked.
        assert!(w
            .narrows_from(&way, [-7000.0, 0.0, 200.0], 3000.0)
            .is_empty());
    }

    /// The 47th L's slope: a gully 30 units deep read as narrow ground (the
    /// sides' look began below the ground there and found nothing), and the
    /// footbridge missed because the way ran 30 units above its planks
    /// (forty-ninth round). A gully is no narrow ground; the bridge is,
    /// with the way above it.
    /// The sloppy person led over the deck walked a turn's distance and
    /// more and stepped off beside the corner (forty-ninth round): a corner
    /// with a drop beside it is moved off it; one whose legs go down the
    /// drop keeps its place.
    #[test]
    fn a_corner_beside_a_drop_is_moved_off_it() {
        let b = Budget::new(1 << 24);
        let quad = |x0: f64, x1: f64, y0: f64, y1: f64, z: f64| {
            [
                [[x0, y0, z], [x1, y0, z], [x1, y1, z]],
                [[x0, y0, z], [x1, y1, z], [x0, y1, z]],
            ]
        };
        let mut world = World::new();
        // A deck 400 wide along x ending at y = 200, 200 above the ground.
        for (n, q) in [
            quad(-1000.0, 1000.0, -200.0, 200.0, 200.0),
            quad(-1000.0, 1000.0, 200.0, 1000.0, 0.0),
        ]
        .iter()
        .enumerate()
        {
            world.add_triangles(q, &format!("part{n}"), &b).unwrap();
        }
        world.rebuild(256.0, &b).unwrap();
        let mut w = Walker::new(
            world,
            vec![None; 2],
            Script::parse("0 end\n").unwrap(),
            Options::default(),
        )
        .unwrap();
        let start = Point {
            t: 0.0,
            space: key(1),
            pos: [-900.0, 0.0, 205.0],
            facing: None,
        };
        let _ = w.step(0.0, Some(&start)).unwrap();
        // A corner 40 units from the edge, the way going on along the deck.
        let mut way = vec![
            [-800.0, 0.0, 200.0],
            [0.0, 160.0, 200.0],
            [800.0, 0.0, 200.0],
        ];
        w.settle_way(&mut way);
        assert!(way[1][1] <= 200.0 - CORNER_DROP_CLEAR + 1e-6, "{way:?}");
        assert!(way[1][1] > 0.0, "{way:?}");
        // A way that goes down off the edge there keeps the corner.
        let mut down = vec![[-800.0, 0.0, 200.0], [0.0, 160.0, 200.0], [0.0, 800.0, 0.0]];
        w.settle_way(&mut down);
        assert_eq!(down[1], [0.0, 160.0, 200.0]);
    }

    #[test]
    fn a_gully_is_not_narrow_and_a_bridge_under_a_high_way_is() {
        let b = Budget::new(1 << 24);
        let quad = |x0: f64, x1: f64, y0: f64, y1: f64, z: f64| {
            [
                [[x0, y0, z], [x1, y0, z], [x1, y1, z]],
                [[x0, y0, z], [x1, y1, z], [x0, y1, z]],
            ]
        };
        let walker = |parts: &[[[[f64; 3]; 3]; 2]]| {
            let mut world = World::new();
            for (n, q) in parts.iter().enumerate() {
                world.add_triangles(q, &format!("part{n}"), &b).unwrap();
            }
            world.rebuild(256.0, &b).unwrap();
            Walker::new(
                world,
                vec![None; parts.len()],
                Script::parse("0 end\n").unwrap(),
                Options::default(),
            )
            .unwrap()
        };
        // A gully 100 wide along x, its floor at 0, the ground beside it
        // at 30.
        let gully = walker(&[
            quad(-1000.0, 1000.0, -50.0, 50.0, 0.0),
            quad(-1000.0, 1000.0, 50.0, 1000.0, 30.0),
            quad(-1000.0, 1000.0, -1000.0, -50.0, 30.0),
        ]);
        let way = [[-500.0, 0.0, 0.0], [500.0, 0.0, 0.0]];
        assert!(gully.narrows(&way, 6000.0).is_empty());
        // A bridge 100 wide over a bed 140 below, the way 30 above it.
        let bridge = walker(&[
            quad(-1000.0, 0.0, -1000.0, 1000.0, 200.0),
            quad(400.0, 1400.0, -1000.0, 1000.0, 200.0),
            quad(0.0, 400.0, -1000.0, 1000.0, 60.0),
            quad(0.0, 400.0, -50.0, 50.0, 200.0),
        ]);
        let way = [[-500.0, 0.0, 230.0], [1300.0, 0.0, 230.0]];
        assert_eq!(bridge.narrows(&way, 6000.0).len(), 1);
    }

    /// The 47th L's 3.1 s of the forward key against a fence: the ticks
    /// stepped up and settled back, none blocked, the feet jittering a
    /// fraction of a unit. No hold began from the ticks; the stall is one
    /// after a second keyed, and a walk of the keys or letting them go ends
    /// it.
    #[test]
    fn a_key_held_a_second_without_moving_is_a_hold() {
        let dt = 1.0 / 60.0;
        let mut held = None;
        let mut stall = None;
        let mut t = 50.0;
        let mut feet = [0.0, 0.0, 0.0];
        let mut first = None;
        for k in 0..190 {
            let before = feet;
            // Up a step and back, never blocked.
            feet = [0.08 * f64::from(k % 3), 0.0, 0.0];
            t += dt;
            held = next_held(held, t, true, false, feet, None, false, None);
            stall = next_stall(stall, t, dt, true, before, feet);
            if first.is_none() && stall.is_some_and(|s: Stall| s.stalls(t)) {
                first = Some(t);
            }
        }
        assert!(held.is_none(), "no blocked tick, no hold of its own");
        let at = first.expect("the stall is a hold");
        assert!((at - 50.0 - STALL_SECONDS).abs() < 2.0 * dt, "{at}");
        assert_eq!(stall.unwrap().since, 50.0);
        // Creeping 20 units in a second is still one.
        let mut s = None;
        let mut f = [0.0; 3];
        for k in 0..61 {
            let b = f;
            f = [f64::from(k) / 3.0, 0.0, 0.0];
            s = next_stall(s, 10.0 + f64::from(k) * dt, dt, true, b, f);
        }
        assert!(s.is_some_and(|x| x.stalls(11.0)));
        // Walking: each STALL_REACH begins it again, never a second.
        let mut s = None;
        let mut f = [0.0; 3];
        for k in 0..120 {
            let b = f;
            f = [5.0 * f64::from(k), 0.0, 0.0];
            s = next_stall(s, 10.0 + f64::from(k) * dt, dt, true, b, f);
            assert!(s.is_some_and(|x| !x.stalls(10.0 + f64::from(k) * dt)));
        }
        // Keys let go: none.
        assert!(next_stall(s, 20.0, dt, false, f, f).is_none());
    }

    #[test]
    fn a_slide_along_a_wall_over_short_presses_is_a_hold() {
        // Three presses of 0.7 s into a wall at a slant, each sliding 11
        // units along it (the 44th B's), the keys let go between them:
        // each press's own hold ends past HELD_PROGRESS, the slide does not.
        let speed = 300.0;
        let dt = 1.0 / 60.0;
        let toward = Some([1.0, 0.0]);
        let mut slide = None;
        let mut held = None;
        let mut feet = [0.0, 0.0, 0.0];
        let mut t = 10.0;
        let mut first_hold_long = None;
        for press in 0..3 {
            for _ in 0..42 {
                let before = feet;
                // Sliding along y with a little gain along x.
                feet = [feet[0] + 0.02, feet[1] + 11.0 / 42.0, 0.0];
                t += dt;
                held = next_held(held, t, true, true, feet, None, false, None);
                slide = next_slide(slide, t, dt, true, true, before, feet, toward, speed);
                if slide.is_some_and(|x: Slide| x.slides(speed)) && first_hold_long.is_none() {
                    first_hold_long = Some((press, t));
                }
            }
            // The press's own hold never lasts the half second.
            assert!(held.is_none_or(|h| t - h.since < 0.5), "press {press}");
            // Keys let go: the hold ends, the slide stays.
            held = next_held(held, t + 0.3, false, false, feet, None, false, None);
            slide = next_slide(slide, t + 0.3, 0.3, false, false, feet, feet, None, speed);
            assert!(held.is_none());
            assert!(slide.is_some());
            t += 0.3;
        }
        let (press, at) = first_hold_long.expect("the slide is a hold");
        assert_eq!(press, 0);
        assert!(at - 10.0 < 0.6, "{at}");
        // Walking freely ends it.
        let before = feet;
        let after = [feet[0] + 5.0, feet[1], 0.0];
        assert!(next_slide(slide, t + dt, dt, true, false, before, after, toward, speed).is_none());
        // A slide that gains half of what the keys walk is no hold.
        let mut g = None;
        let mut f = [0.0; 3];
        for k in 0..60 {
            let b = f;
            f = [f[0] + 2.5, f[1] + 2.5, 0.0];
            g = next_slide(g, 20.0 + k as f64 * dt, dt, true, true, b, f, toward, speed);
        }
        assert!(g.is_some_and(|x| !x.slides(speed)));
    }

    #[test]
    fn the_keys_direction_follows_the_heading_and_the_strafe_keys() {
        let mut c = crate::input::Controls {
            forward: true,
            heading: 90.0,
            ..Default::default()
        };
        let d = key_direction(&c).unwrap();
        assert!(d[0].abs() < 1e-9 && (d[1] - 1.0).abs() < 1e-9);
        c.forward = false;
        c.right = true;
        let d = key_direction(&c).unwrap();
        assert!((d[0] - 1.0).abs() < 1e-9 && d[1].abs() < 1e-9);
        c.right = false;
        assert!(key_direction(&c).is_none());
    }

    #[test]
    fn a_hold_begins_blocked_and_ends_with_progress_or_no_key() {
        let f = |x: f64| [x, 0.0, 0.0];
        assert_eq!(
            next_held(None, 1.0, true, false, f(0.0), None, false, None),
            None
        );
        let h = next_held(None, 1.0, true, true, f(0.0), Some(30.0), false, None).unwrap();
        assert_eq!((h.since, h.top), (1.0, Some(30.0)));
        // Wedged: unblocked step-up tries and a few units of jitter keep it.
        let h2 = next_held(Some(h), 1.5, true, false, f(3.0), None, false, None).unwrap();
        assert_eq!((h2.since, h2.top), (1.0, Some(30.0)));
        let h3 = next_held(Some(h2), 2.0, true, true, f(-2.0), Some(70.0), false, None).unwrap();
        assert_eq!((h3.since, h3.top), (1.0, Some(70.0)));
        // Progress ends it; blocked again further on starts another.
        assert_eq!(
            next_held(
                Some(h3),
                2.1,
                true,
                false,
                f(HELD_PROGRESS + 1.0),
                None,
                false,
                None
            ),
            None
        );
        let h4 = next_held(Some(h3), 2.1, true, true, f(20.0), None, false, None).unwrap();
        assert_eq!(h4.since, 2.1);
        // The side of the contact: the blocked tick's, kept through
        // unblocked tries, the newest blocked tick's when it records one.
        let left = Some([0.0, 1.0]);
        let a = next_held(None, 3.0, true, true, f(0.0), None, false, left).unwrap();
        assert_eq!(a.toward, left);
        let b = next_held(Some(a), 3.1, true, false, f(1.0), None, false, None).unwrap();
        assert_eq!(b.toward, left);
        let right = Some([0.0, -1.0]);
        let c = next_held(Some(b), 3.2, true, true, f(1.0), None, false, right).unwrap();
        assert_eq!(c.toward, right);
        assert_eq!(toward_contact([0.0, -1.0, 0.0]), Some([0.0, 1.0]));
        assert_eq!(toward_contact([0.0, 0.0, 1.0]), None);
        // No key: no hold.
        assert_eq!(
            next_held(Some(h3), 2.2, false, true, f(0.0), None, false, None),
            None
        );
    }
}
