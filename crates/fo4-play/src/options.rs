//! The play mode's options, read once for every caller: `play_run`
//! (headless) and the window's scripted run (`fo4-view --play-run ...
//! --play-input`) parse them with [`Play::take`] (or [`Play::parse`]),
//! check them with [`Play::check`], build the walking world with
//! [`Play::build_world`] and the walker with [`Play::walker`], which also
//! writes the switch lines of `play.txt`. Every behaviour an option turns
//! on is a pending rule named where the option is read (`spec/play.md`);
//! the options themselves are plumbing.
use crate::input::Script;
use crate::{walker, world};
use fo4_core::{Budget, Manifest};
use fo4_plugin::{typed::Store, FormKey};
use fo4_vfs::Vfs;
use std::fmt::Write as _;

/// Every play option, as given (off or absent by default).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Play {
    /// `--play-around N`: cells about the start in the walking world
    /// (default 1).
    pub around: Option<u32>,
    /// `--play-reach UNITS`: the activation's reach (the caller's).
    pub reach: Option<f64>,
    /// `--walk-speed UNITS`, `--run-speed UNITS`: the caller's values of
    /// the walker's speed rules.
    pub walk_speed: Option<f64>,
    pub run_speed: Option<f64>,
    /// `--play-tick SECONDS`: the walker's fixed tick.
    pub tick: Option<f64>,
    /// `--play-slice SECONDS`: ticks joined into slices that long.
    pub slice: Option<f64>,
    /// `--play-stand SECONDS`: the longest standing slice, and how far the
    /// walker looks ahead for a moving platform before it stands (a policy
    /// of the play mode; needed by commands that arrive while the walker
    /// runs, `fo4-view --play-keys`).
    pub stand: Option<f64>,
    /// `--play-pick-bounds` (`play_activate_object_bounds_v1`),
    /// `--play-pick-bounds-activatable` (`play_activate_bounds_not_static_v1`).
    pub pick_bounds: bool,
    pub activatable: bool,
    /// `--play-live-world` (`play_live_collision_follows_run_v1`),
    /// `--play-nowait` (the NoWait forms read as the plain natives).
    pub live_world: bool,
    pub nowait: bool,
    /// `--play-load-doors` (`play_load_door_activation_v1`).
    pub load_doors: bool,
    /// `--play-region-walker` (`play_region_around_walker_v1`).
    pub region: bool,
    /// `--play-recheck-marks` (a policy of the play mode).
    pub recheck_marks: bool,
    /// `--play-follow-grid` (a policy of the play mode).
    pub follow_grid: bool,
    /// `--play-elevator-door` (`play_elevator_end_load_door_v1`),
    /// `--play-elevator-held-pose` (`play_elevator_held_pose_v1`),
    /// `--play-elevator-rigid` (`play_elevator_rigid_v1`),
    /// `--play-elevator-door-onward` (`play_elevator_end_door_onward_v1`),
    /// `--play-elevator-door-landing` (`play_elevator_end_landing_v1`),
    /// `--play-elevator-door-arrival` (`play_elevator_door_arrival_on_ride_v1`),
    /// `--play-elevator-through-terrain` (`walk_ride_rider_passes_terrain_v1`).
    pub elevator_door: bool,
    pub held_pose: bool,
    pub rigid: bool,
    pub door_onward: bool,
    pub door_landing: bool,
    pub door_arrival: bool,
    pub through_terrain: bool,
    /// `--play-player-moveto` (`play_player_moveto_v1`),
    /// `--play-player-sits` (`play_player_sit_furniture_v1`).
    pub player_moveto: bool,
    pub player_sits: bool,
    /// `--play-sit-passable` (`play_sit_furniture_passable_until_left_v1`),
    /// `--play-player-sit-marker` (`play_player_sit_marker_v1`).
    pub sit_passable: bool,
    pub sit_marker: bool,
    /// `--play-collision-off-chain` (`collision_model_blockers_off_chain_v1`),
    /// `--play-collision-reference-alpha` (`refr_xalp_collision_unchanged_v1`),
    /// `--play-collision-child-flag-agrees` (`xesp_child_flag_agrees_chain_v1`),
    /// `--play-collision-static-fields`
    /// (`refr_static_fields_collision_unchanged_v1`),
    /// `--play-collision-activator-fields`
    /// (`acti_fields_receiver_collision_unchanged_v1`),
    /// `--play-collision-furniture-fields`
    /// (`furn_fields_collision_unchanged_v1`),
    /// `--play-collision-furniture-at-rest` (`furn_collision_at_rest_v1`).
    pub off_chain: bool,
    pub reference_alpha: bool,
    pub child_flag_agrees: bool,
    pub static_fields: bool,
    pub activator_fields: bool,
    pub furniture_fields: bool,
    pub furniture_at_rest: bool,
    /// `--play-collision-persistent`
    /// (`play_world_persistent_refs_walk_in_square_v1`).
    pub persistent: bool,
    /// `--play-light-movables` (`play_light_movable_static_passed_v1`).
    pub light_movables: bool,
    /// `--play-static-leaf-collision`
    /// (`play_static_leaf_collision_follows_drawing_v1`): a static leaf's
    /// own collision is out while the collision marker boxes meeting it are
    /// all down ([`crate::live::Live::with_leaves`]).
    pub static_leaves: bool,
    /// `--play-step-lookahead` (`fo4_walk`'s
    /// `walk_step_lookahead_unless_climbed_v1`): the walker's step-up tries
    /// the retries ahead before it takes a retry that does not climb.
    pub step_lookahead: bool,
    /// `--play-marker-boxes` (`play_collision_marker_boxes_v1`),
    /// `--play-marker-box-layers` (`play_collision_marker_box_layer_passed_v1`),
    /// `--play-marker-box-layer-records`
    /// (`play_collision_marker_box_layer_records_v1`).
    pub marker_boxes: bool,
    pub marker_box_layers: bool,
    pub marker_box_layer_records: bool,
    /// `--play-held-doors` (`play_door_closed_blocked_holds_v1`),
    /// `--play-held-doors-at-load` (`play_door_closed_at_load_v1`).
    pub held_doors: bool,
    pub held_at_load: bool,
    /// `--play-door-open-collision` (`play_door_collision_open_pose_v1`).
    pub door_open: bool,
    /// `--play-door-skin-posed` (`play_door_skin_posed_v1`).
    pub door_skin_posed: bool,
    /// `--play-door-shut-leaf` (`play_door_shut_leaf_collision_v1`).
    pub door_shut_leaf: bool,
    /// `--play-door-gap-aside` (`play_door_gap_aside_v1`).
    pub door_gap: bool,
    /// `--play-door-gap-leaf` (`play_door_gap_open_leaf_v1`).
    pub door_gap_leaf: bool,
    /// `--play-door-gap-bearing` (`play_door_gap_bearing_v1`).
    pub door_gap_bearing: bool,
    /// `--play-door-gap-keyed` (`play_door_gap_keyed_v1`).
    pub door_gap_keyed: bool,
    /// `--play-door-shut-open` (`play_door_shut_open_said_v1`).
    pub door_shut_open: bool,
    /// `--play-way-changed` (`play_way_changed_said_v1`).
    pub way_changed: bool,
    /// `--play-long-leg-bearing` (`play_long_leg_bearing_v1`).
    pub long_leg_bearing: bool,
    /// `--play-narrow-next-leg` (`play_narrow_after_turn_leg_v1`).
    pub narrow_next_leg: bool,
    /// `--play-drop-literal` (`play_drop_literal_walk_v1`).
    pub drop_literal: bool,
    /// `--play-held-answer-early` (`play_hold_answered_before_cue_v1`).
    pub held_answer_early: bool,
    /// `--play-turn-passed` (`play_turn_passed_cut_v1`).
    pub turn_passed: bool,
    /// `--play-door-toggle` (`play_door_activation_toggles_v1`).
    pub door_toggle: bool,
    /// `--play-door-toggle-blocked` (`play_door_toggle_blocked_unchanged_v1`),
    /// `--play-door-stored-open` (`play_door_stored_open_v1`).
    pub door_toggle_blocked: bool,
    pub door_stored_open: bool,
    /// `--play-elevator REF` (repeated; `play_elevator_run_sequence_v1`),
    /// `--play-elevator-also REF`, `--play-elevator-also-with REF OWNER`.
    pub elevators: Vec<FormKey>,
    pub also: Vec<FormKey>,
    pub also_with: Vec<(FormKey, FormKey)>,
    /// `--play-activate-opens REF` (repeated; `play_activate_opens_v1`):
    /// the caller's timed opens of these references are the walker's
    /// activations of them ([`Play::run_args`], [`walker::Walker::with_opens`]).
    pub opens: Vec<FormKey>,
    /// `--play-activate-person REF` (repeated; `play_activate_person_v1`):
    /// the caller's timed activations of these references are the walker's
    /// activations of them ([`Play::run_args`]).
    pub persons: Vec<FormKey>,
    /// `--play-pick-first-met` (`play_activate_ray_first_met_v1`).
    pub first_met: bool,
    /// `--play-pick-actors` (`play_activate_actor_box_v1`).
    pub pick_actors: bool,
    /// `--play-report-walls` (a report of the play mode, no rule): each
    /// stretch of ticks the walker was blocked, with what blocked it, in
    /// `play.txt`.
    pub report_walls: bool,
    /// `--play-report-platforms` (a report of the play mode, no rule): each
    /// change of what the named platforms' parts do under the walker (the
    /// part carrying it, whether that part moves, when it starts and stops,
    /// in `play.txt`).
    pub report_platforms: bool,
    /// `--play-held-cue` (a viewer aid, no rule): the walker keeps its hold
    /// against a blocking shape for the window's status line
    /// ([`walker::Held`]).
    pub held_cue: bool,
    /// `--play-objective-aim` (`play_objective_target_nearest_v1`; a viewer
    /// aid that changes no outcome): the window's status line says where
    /// the displayed objective's target lies ([`crate::objective`]).
    pub objective_aim: bool,
    /// `--play-objective-route` (`play_objective_route_navmesh_v1`; a
    /// viewer aid that changes no outcome): under `--play-objective-aim`
    /// the line gives the next turn of the way over the stored navigation
    /// meshes ([`crate::route`]).
    pub objective_route: bool,
    /// `--play-objective-route-dry` (`play_objective_route_water_flag_v1`;
    /// a viewer aid that changes no outcome): under
    /// `--play-objective-route` the way's search weighs the triangles whose
    /// flags read as water ([`crate::route::WATER_WEIGHT`]).
    pub objective_route_dry: bool,
    /// `--play-objective-route-roads` (`play_objective_route_road_flag_v1`;
    /// a viewer aid that changes no outcome): under
    /// `--play-objective-route` the way's search weighs the triangles whose
    /// flags do not read as a road ([`crate::route::OFF_ROAD_WEIGHT`]).
    pub objective_route_roads: bool,
    /// `--play-objective-waits` (`play_objective_waits_setters_v1`; a
    /// viewer aid that changes no outcome): under `--play-objective-aim`,
    /// at the objective's target the line names what the quest's next
    /// stages wait for ([`crate::waits`]).
    pub objective_waits: bool,
    /// `--play-objective-waits-latest`
    /// (`play_objective_waits_latest_stage_v1`; a viewer aid that changes
    /// no outcome): under `--play-objective-waits`, with no objective
    /// displayed the line names what the next stages of the quest whose
    /// stage the run set last wait for ([`crate::waits::latest_stage_quest`]).
    pub objective_waits_latest: bool,
    /// `--play-objective-waits-scene-lines`
    /// (`play_objective_waits_scene_lines_v1`; a viewer aid that changes
    /// no outcome): under `--play-objective-waits`, a stage set by a
    /// dialogue line a scene plays is not said as a talk, and the stages
    /// read go on past those only scenes set
    /// ([`crate::waits::scene_lines`], [`crate::waits::NEXT_STAGES_SCENE`]).
    pub objective_waits_scene_lines: bool,
    /// `--play-objective-target-conditions`
    /// (`play_objective_target_conditions_v1`; a viewer aid that changes
    /// no outcome): under `--play-objective-aim`, a target whose stored
    /// conditions are false for the run's quest state is not pointed at
    /// ([`crate::objective::target_holds`]).
    pub objective_target_conditions: bool,
    /// `--play-objective-distance` (`play_objective_distance_registration_v1`;
    /// a viewer aid that changes no outcome): the line gives the step into
    /// the distance a registration of the run waits for ([`crate::step`]).
    pub objective_distance: bool,
    /// `--play-guide X,Y,Z` (repeatable; a viewer aid that changes no
    /// outcome, since the forty-ninth round): after a later start's
    /// hand-over the objective aid's line leads to these points in turn
    /// instead of the objective's target, said `guide: ...`, and says so at
    /// the last ([`crate::words::Guide`]). The points come from the
    /// person's local arguments; nothing about the game.
    pub guide: Vec<[f64; 3]>,
    /// `--play-land-edge` (`play_walk_held_at_land_edge_v1`): in a
    /// worldspace the walker does not step from a grid square with loaded
    /// terrain into one of the follow grid without it.
    pub land_edge: bool,
    /// `--play-build-ahead` (a play-mode policy that changes no outcome):
    /// the walking world of the grid square the walker nears is built on a
    /// thread of its own ([`crate::ahead`]).
    pub build_ahead: bool,
    /// `--play-action-after-offset` (`fo4_vm`'s
    /// `caller_action_after_keeps_offset_v1`, `play_activate_written_second_v1`):
    /// the run's `--action-after-offset`, and each timed open or
    /// activation left to the walker ([`Play::run_args`]) given to the run
    /// as the second it was written for (`--input-action-at`), so the
    /// actions held until the stage it sets keep their offset from the
    /// person's activation.
    pub action_offset: bool,
    /// `--play-situation FILE`: a jump to a situation, a test aid, not game
    /// behaviour ([`crate::situation`]): the run's switches expanded by it
    /// ([`crate::situation::Situation::expand`]) and every output stamped
    /// with its `JUMP` lines ([`crate::situation::Situation::stamp`]).
    pub situation: Option<crate::situation::Situation>,
}

/// A record key as the play options take it: `PLUGIN:OBJECTID`, the id in
/// hex (`fo4_vm::player::parse_key`).
fn key(v: &str, usage: &str) -> Result<FormKey, String> {
    fo4_vm::player::parse_key(v).ok_or_else(|| usage.to_string())
}

/// A finite number.
fn number(flag: &str, v: &str) -> Result<f64, String> {
    v.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("{flag} takes a finite number: {v}"))
}

/// Sets a single-valued option once.
fn once<T>(slot: &mut Option<T>, flag: &str, v: T) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{flag} given twice"));
    }
    *slot = Some(v);
    Ok(())
}

impl Play {
    /// Reads the play option that starts `args`, if it is one: how many
    /// arguments it took (0: not a play option), so that a caller with
    /// options of its own reads them in between.
    pub fn take(&mut self, args: &[String]) -> Result<usize, String> {
        let Some(flag) = args.first() else {
            return Ok(0);
        };
        let value = |n: usize| {
            args.get(n)
                .map(String::as_str)
                .ok_or_else(|| format!("{flag} takes a value"))
        };
        let on = match flag.as_str() {
            "--play-pick-bounds" => &mut self.pick_bounds,
            "--play-pick-bounds-activatable" => &mut self.activatable,
            "--play-live-world" => &mut self.live_world,
            "--play-nowait" => &mut self.nowait,
            "--play-load-doors" => &mut self.load_doors,
            "--play-region-walker" => &mut self.region,
            "--play-recheck-marks" => &mut self.recheck_marks,
            "--play-follow-grid" => &mut self.follow_grid,
            "--play-elevator-door" => &mut self.elevator_door,
            "--play-elevator-held-pose" => &mut self.held_pose,
            "--play-elevator-rigid" => &mut self.rigid,
            "--play-elevator-door-onward" => &mut self.door_onward,
            "--play-elevator-door-landing" => &mut self.door_landing,
            "--play-elevator-door-arrival" => &mut self.door_arrival,
            "--play-elevator-through-terrain" => &mut self.through_terrain,
            "--play-player-moveto" => &mut self.player_moveto,
            "--play-player-sits" => &mut self.player_sits,
            "--play-sit-passable" => &mut self.sit_passable,
            "--play-player-sit-marker" => &mut self.sit_marker,
            "--play-collision-off-chain" => &mut self.off_chain,
            "--play-collision-reference-alpha" => &mut self.reference_alpha,
            "--play-collision-child-flag-agrees" => &mut self.child_flag_agrees,
            "--play-collision-static-fields" => &mut self.static_fields,
            "--play-collision-activator-fields" => &mut self.activator_fields,
            "--play-collision-furniture-fields" => &mut self.furniture_fields,
            "--play-collision-furniture-at-rest" => &mut self.furniture_at_rest,
            "--play-collision-persistent" => &mut self.persistent,
            "--play-light-movables" => &mut self.light_movables,
            "--play-step-lookahead" => &mut self.step_lookahead,
            "--play-marker-boxes" => &mut self.marker_boxes,
            "--play-marker-box-layers" => &mut self.marker_box_layers,
            "--play-marker-box-layer-records" => &mut self.marker_box_layer_records,
            "--play-held-doors" => &mut self.held_doors,
            "--play-held-doors-at-load" => &mut self.held_at_load,
            "--play-door-open-collision" => &mut self.door_open,
            "--play-door-skin-posed" => &mut self.door_skin_posed,
            "--play-door-shut-leaf" => &mut self.door_shut_leaf,
            "--play-door-gap-aside" => &mut self.door_gap,
            "--play-door-gap-leaf" => &mut self.door_gap_leaf,
            "--play-door-gap-bearing" => &mut self.door_gap_bearing,
            "--play-door-gap-keyed" => &mut self.door_gap_keyed,
            "--play-door-shut-open" => &mut self.door_shut_open,
            "--play-way-changed" => &mut self.way_changed,
            "--play-long-leg-bearing" => &mut self.long_leg_bearing,
            "--play-narrow-next-leg" => &mut self.narrow_next_leg,
            "--play-drop-literal" => &mut self.drop_literal,
            "--play-held-answer-early" => &mut self.held_answer_early,
            "--play-turn-passed" => &mut self.turn_passed,
            "--play-door-toggle" => &mut self.door_toggle,
            "--play-door-toggle-blocked" => &mut self.door_toggle_blocked,
            "--play-door-stored-open" => &mut self.door_stored_open,
            "--play-pick-first-met" => &mut self.first_met,
            "--play-pick-actors" => &mut self.pick_actors,
            "--play-report-walls" => &mut self.report_walls,
            "--play-report-platforms" => &mut self.report_platforms,
            "--play-held-cue" => &mut self.held_cue,
            "--play-objective-aim" => &mut self.objective_aim,
            "--play-objective-route" => &mut self.objective_route,
            "--play-objective-route-dry" => &mut self.objective_route_dry,
            "--play-objective-route-roads" => &mut self.objective_route_roads,
            "--play-static-leaf-collision" => &mut self.static_leaves,
            "--play-objective-waits" => &mut self.objective_waits,
            "--play-objective-waits-latest" => &mut self.objective_waits_latest,
            "--play-objective-waits-scene-lines" => &mut self.objective_waits_scene_lines,
            "--play-objective-target-conditions" => &mut self.objective_target_conditions,
            "--play-objective-distance" => &mut self.objective_distance,
            "--play-land-edge" => &mut self.land_edge,
            "--play-build-ahead" => &mut self.build_ahead,
            "--play-action-after-offset" => &mut self.action_offset,
            "--play-around" => {
                let v = value(1)?;
                let n = v
                    .parse()
                    .map_err(|_| format!("--play-around takes cells: {v}"))?;
                once(&mut self.around, flag, n)?;
                return Ok(2);
            }
            "--play-reach" => {
                let r = number(flag, value(1)?)?;
                if r <= 0.0 {
                    return Err("--play-reach takes a positive distance".into());
                }
                once(&mut self.reach, flag, r)?;
                return Ok(2);
            }
            "--walk-speed" => {
                once(&mut self.walk_speed, flag, number(flag, value(1)?)?)?;
                return Ok(2);
            }
            "--run-speed" => {
                once(&mut self.run_speed, flag, number(flag, value(1)?)?)?;
                return Ok(2);
            }
            "--play-tick" => {
                once(&mut self.tick, flag, number(flag, value(1)?)?)?;
                return Ok(2);
            }
            "--play-slice" => {
                let v = number(flag, value(1)?)
                    .ok()
                    .filter(|v| *v >= 0.0)
                    .ok_or("--play-slice takes seconds, 0 or more")?;
                once(&mut self.slice, flag, v)?;
                return Ok(2);
            }
            "--play-stand" => {
                let v = number(flag, value(1)?)
                    .ok()
                    .filter(|v| *v > 0.0)
                    .ok_or("--play-stand takes seconds, more than 0")?;
                once(&mut self.stand, flag, v)?;
                return Ok(2);
            }
            "--play-elevator" | "--play-elevator-also" => {
                let usage = "--play-elevator and --play-elevator-also take PLUGIN:OBJECTID";
                let k = key(value(1).map_err(|_| usage)?, usage)?;
                if flag == "--play-elevator" {
                    self.elevators.push(k);
                } else {
                    self.also.push(k);
                }
                return Ok(2);
            }
            "--play-activate-opens" => {
                let usage = "--play-activate-opens takes PLUGIN:OBJECTID";
                self.opens.push(key(value(1).map_err(|_| usage)?, usage)?);
                return Ok(2);
            }
            "--play-activate-person" => {
                let usage = "--play-activate-person takes PLUGIN:OBJECTID";
                self.persons.push(key(value(1).map_err(|_| usage)?, usage)?);
                return Ok(2);
            }
            "--play-guide" => {
                let usage = "--play-guide takes X,Y,Z";
                let v: Vec<f64> = value(1)
                    .map_err(|_| usage)?
                    .split(',')
                    .map(|x| x.trim().parse::<f64>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| usage)?;
                match v[..] {
                    [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => {
                        self.guide.push([x, y, z])
                    }
                    _ => return Err(usage.into()),
                }
                return Ok(2);
            }
            "--play-situation" => {
                let file = value(1)?;
                if self.situation.is_some() {
                    return Err("--play-situation given twice".into());
                }
                self.situation = Some(crate::situation::Situation::read(std::path::Path::new(
                    file,
                ))?);
                return Ok(2);
            }
            "--play-elevator-also-with" => {
                let usage = "--play-elevator-also-with takes PLUGIN:OBJECTID PLUGIN:OBJECTID";
                let k = key(value(1).map_err(|_| usage)?, usage)?;
                let owner = key(value(2).map_err(|_| usage)?, usage)?;
                self.also_with.push((k, owner));
                return Ok(3);
            }
            _ => return Ok(0),
        };
        *on = true;
        Ok(1)
    }

    /// Reads every play option of `args` wherever it stands; the other
    /// arguments are given back in their order. Not checked
    /// ([`Play::check`]).
    pub fn parse(args: &[String]) -> Result<(Play, Vec<String>), String> {
        let mut p = Play::default();
        let mut rest = Vec::new();
        let mut i = 0;
        while i < args.len() {
            match p.take(&args[i..])? {
                0 => {
                    rest.push(args[i].clone());
                    i += 1;
                }
                n => i += n,
            }
        }
        Ok((p, rest))
    }

    /// Whether any play option was given.
    pub fn any(&self) -> bool {
        *self != Play::default()
    }

    /// The options given that only the scripted walker reads (not a
    /// window's keyboard driver): the activation's reach and object bounds
    /// and the live world apply to both.
    pub fn walker_only(&self) -> bool {
        Play {
            reach: None,
            pick_bounds: false,
            live_world: false,
            nowait: false,
            ..self.clone()
        }
        .any()
    }

    /// How the options go together, in `play_run`'s order of checks.
    pub fn check(&self) -> Result<(), String> {
        if self
            .also_with
            .iter()
            .any(|(_, owner)| !self.elevators.contains(owner))
        {
            return Err(
                "--play-elevator-also-with names an owner that is no --play-elevator reference"
                    .into(),
            );
        }
        if self.elevators.is_empty() && (self.elevator_door || !self.also.is_empty()) {
            return Err(
                "--play-elevator-also and --play-elevator-door need --play-elevator".into(),
            );
        }
        if self.elevators.is_empty() && (self.held_pose || self.rigid) {
            return Err(
                "--play-elevator-held-pose and --play-elevator-rigid need --play-elevator".into(),
            );
        }
        if self.elevators.is_empty() && self.through_terrain {
            return Err("--play-elevator-through-terrain needs --play-elevator".into());
        }
        if self.door_onward && !self.elevator_door {
            return Err("--play-elevator-door-onward needs --play-elevator-door".into());
        }
        if self.persistent && self.around() == 0 {
            return Err("--play-collision-persistent joins the persistent references of the loaded grid squares: it needs --play-around above 0".into());
        }
        if self.sit_passable && !self.player_sits {
            return Err("--play-sit-passable needs --play-player-sits".into());
        }
        if self.sit_marker && !self.player_sits {
            return Err("--play-player-sit-marker needs --play-player-sits".into());
        }
        if self.marker_boxes && !self.live_world {
            return Err("--play-marker-boxes needs --play-live-world".into());
        }
        if self.marker_box_layers && !self.marker_boxes {
            return Err("--play-marker-box-layers needs --play-marker-boxes".into());
        }
        if self.marker_box_layer_records && !self.marker_box_layers {
            return Err("--play-marker-box-layer-records needs --play-marker-box-layers".into());
        }
        if self.held_doors && !self.live_world {
            return Err("--play-held-doors needs --play-live-world".into());
        }
        if self.held_at_load && !self.held_doors {
            return Err("--play-held-doors-at-load needs --play-held-doors".into());
        }
        if self.door_toggle && !(self.held_doors && self.door_open) {
            return Err(
                "--play-door-toggle needs --play-held-doors and --play-door-open-collision".into(),
            );
        }
        if self.door_gap_leaf && !self.door_gap {
            return Err("--play-door-gap-leaf needs --play-door-gap-aside".into());
        }
        if self.door_gap_bearing && !self.door_gap {
            return Err("--play-door-gap-bearing needs --play-door-gap-aside".into());
        }
        if self.held_answer_early && !self.held_cue {
            return Err("--play-held-answer-early needs --play-held-cue".into());
        }
        if self.door_gap_keyed && !self.door_gap_bearing {
            return Err("--play-door-gap-keyed needs --play-door-gap-bearing".into());
        }
        if self.door_shut_open && !self.door_gap {
            return Err("--play-door-shut-open needs --play-door-gap-aside".into());
        }
        if self.door_gap && !self.door_shut_leaf {
            return Err("--play-door-gap-aside needs --play-door-shut-leaf".into());
        }
        if self.door_shut_leaf && !self.door_skin_posed {
            return Err("--play-door-shut-leaf needs --play-door-skin-posed".into());
        }
        if self.door_skin_posed && !(self.held_doors && self.door_open) {
            return Err(
                "--play-door-skin-posed needs --play-held-doors and --play-door-open-collision"
                    .into(),
            );
        }
        if self.door_toggle_blocked && !self.door_toggle {
            return Err("--play-door-toggle-blocked needs --play-door-toggle".into());
        }
        if self.door_stored_open && !self.door_toggle {
            return Err("--play-door-stored-open needs --play-door-toggle".into());
        }
        if self.door_arrival && !(self.rigid && self.load_doors) {
            return Err(
                "--play-elevator-door-arrival needs --play-elevator-rigid and --play-load-doors"
                    .into(),
            );
        }
        if self.door_landing && !self.elevator_door {
            return Err("--play-elevator-door-landing needs --play-elevator-door".into());
        }
        if self.elevator_door && !(self.load_doors && self.reach.is_some()) {
            return Err("--play-elevator-door needs --play-load-doors and --play-reach".into());
        }
        if self.activatable && !self.pick_bounds {
            return Err("--play-pick-bounds-activatable needs --play-pick-bounds".into());
        }
        if self.nowait && !self.live_world {
            return Err("--play-nowait needs --play-live-world".into());
        }
        Ok(())
    }

    /// Cells about the start (and about a load door's destination).
    pub fn around(&self) -> u32 {
        self.around.unwrap_or(1)
    }

    /// The drawing side's collision readiness readings every walking
    /// world's cell build takes.
    pub fn collision(&self) -> fo4_scene::readiness::Switches {
        fo4_scene::readiness::Switches {
            off_chain: self.off_chain,
            reference_alpha: self.reference_alpha,
            static_fields: self.static_fields,
            activator_fields: self.activator_fields,
            furniture_fields: self.furniture_fields,
            furniture_at_rest: self.furniture_at_rest,
        }
    }

    /// The run's new-game switches as the play options take them: with
    /// `--play-activate-opens REF`, the caller's `--assume-open REF@SECONDS`
    /// and the `--action-after REF@SECONDS GATE` holding it are left out
    /// (the walker's activation of REF gives the run the open); with
    /// `--play-activate-person REF`, the caller's `--assume-activate
    /// REF@SECONDS` and its gate (the walker's activation of REF is the
    /// run's); every other switch kept in its order. Without them, the
    /// switches unchanged.
    ///
    /// With `--play-action-after-offset`, the run's `--action-after-offset`
    /// is added after the switches, and for each open or activation left
    /// out, `--input-action-at open|activate REF@SECONDS`: the walker's
    /// action on REF stands for the caller's action written at that second
    /// (`play_activate_written_second_v1`).
    pub fn run_args(&self, args: Vec<String>) -> Vec<String> {
        if self.opens.is_empty() && self.persons.is_empty() && !self.action_offset {
            return args;
        }
        // A caller action's target, `PLUGIN:OBJECTID@SECONDS`.
        let target = |t: &str| -> Option<(FormKey, f64)> {
            let (k, at) = t.rsplit_once('@')?;
            Some((fo4_vm::player::parse_key(k)?, at.parse::<f64>().ok()?))
        };
        let mut dropped: Vec<(FormKey, f64)> = Vec::new();
        let mut written: Vec<(&str, String)> = Vec::new();
        let mut out = Vec::with_capacity(args.len());
        let mut i = 0;
        while i < args.len() {
            let named = match args[i].as_str() {
                "--assume-open" => Some((&self.opens, "open")),
                "--assume-activate" => Some((&self.persons, "activate")),
                _ => None,
            };
            if let Some((named, action)) = named {
                if let Some(t) = args.get(i + 1).and_then(|t| target(t)) {
                    if named.contains(&t.0) {
                        dropped.push(t);
                        written.push((action, args[i + 1].clone()));
                        i += 2;
                        continue;
                    }
                }
            }
            out.push(args[i].clone());
            i += 1;
        }
        let mut kept = Vec::with_capacity(out.len());
        let mut i = 0;
        while i < out.len() {
            if out[i] == "--action-after"
                && i + 2 < out.len()
                && out
                    .get(i + 1)
                    .and_then(|t| target(t))
                    .is_some_and(|t| dropped.contains(&t))
            {
                i += 3;
                continue;
            }
            kept.push(out[i].clone());
            i += 1;
        }
        if self.action_offset {
            kept.push("--action-after-offset".to_string());
            for (action, t) in written {
                kept.extend(["--input-action-at".to_string(), action.to_string(), t]);
            }
        }
        kept
    }

    /// The play mode's own switches for the run.
    pub fn run_options(&self) -> crate::Options {
        crate::Options {
            region: self.region,
            recheck_marks: self.recheck_marks,
            leave_to_exit: false,
        }
    }

    /// How the walking world is built ([`world::build`]).
    pub fn world_options(&self) -> world::Options {
        world::Options {
            around: self.around(),
            live: self.live_world,
            doors: self.load_doors,
            collision: self.collision(),
            child_flag_agrees: self.child_flag_agrees,
            marker_boxes: self.marker_boxes,
            marker_box_layers: self.marker_box_layers,
            marker_box_layer_records: self.marker_box_layer_records,
            held_doors: self.held_doors,
            held_at_load: self.held_at_load,
            door_open: self.door_open,
            door_skin_posed: self.door_skin_posed,
            door_shut_leaf: self.door_shut_leaf,
            stored_open: self.door_stored_open,
            persistent: self.persistent,
            light_movables: self.light_movables,
            static_leaves: self.static_leaves,
        }
    }

    /// The named platforms.
    pub fn elevators(&self) -> walker::Elevators {
        walker::Elevators {
            references: self.elevators.clone(),
            also: self.also.clone(),
            also_with: self.also_with.clone(),
            door: self.elevator_door,
            held_pose: self.held_pose,
            rigid: self.rigid,
            door_onward: self.door_onward,
            door_landing: self.door_landing,
            door_arrival: self.door_arrival,
            through_terrain: self.through_terrain,
        }
    }

    /// The walker's options: the caller's speeds and tick, the slice, the
    /// reach and the collision readings of the walking worlds it builds
    /// again.
    pub fn walker_options(&self) -> walker::Options {
        let mut opts = walker::Options {
            reach: self.reach,
            collision: self.collision(),
            child_flag_agrees: self.child_flag_agrees,
            marker_boxes: self.marker_boxes,
            marker_box_layers: self.marker_box_layers,
            marker_box_layer_records: self.marker_box_layer_records,
            held_doors: self.held_doors,
            held_at_load: self.held_at_load,
            door_open: self.door_open,
            door_skin_posed: self.door_skin_posed,
            door_shut_leaf: self.door_shut_leaf,
            door_gap: self.door_gap,
            door_gap_leaf: self.door_gap_leaf,
            door_gap_bearing: self.door_gap_bearing,
            door_gap_keyed: self.door_gap_keyed,
            door_shut_open: self.door_shut_open,
            way_changed: self.way_changed,
            long_leg_bearing: self.long_leg_bearing,
            narrow_next_leg: self.narrow_next_leg,
            drop_literal: self.drop_literal,
            held_answer_early: self.held_answer_early,
            turn_passed: self.turn_passed,
            door_toggle: self.door_toggle,
            door_toggle_blocked: self.door_toggle_blocked,
            door_stored_open: self.door_stored_open,
            persistent: self.persistent,
            light_movables: self.light_movables,
            static_leaves: self.static_leaves,
            ..walker::Options::default()
        };
        if let Some(v) = self.walk_speed {
            opts.params.walk_speed = v;
        }
        if let Some(v) = self.run_speed {
            opts.params.run_speed = v;
        }
        if let Some(v) = self.tick {
            opts.settings.tick = v;
        }
        opts.settings.step_lookahead_unless_climbed = self.step_lookahead;
        if let Some(v) = self.slice {
            opts.slice = v;
        }
        opts.stand = self.stand;
        opts.first_met = self.first_met;
        opts.pick_actors = self.pick_actors;
        opts.report_walls = self.report_walls;
        opts.report_platforms = self.report_platforms;
        opts.held_cue = self.held_cue;
        opts.land_edge = self.land_edge;
        opts.build_ahead = self.build_ahead;
        opts
    }

    /// The walking world about the run's start: the cell of the track's
    /// first point (an interior cell, or the exterior cell under it, the
    /// track's space resolved as the run resolves it), built with
    /// [`Play::world_options`].
    pub fn build_world(
        &self,
        m: &Manifest,
        store: &Store,
        vfs: &Vfs,
        track: &fo4_vm::track::Track,
    ) -> Result<world::Built, Box<dyn std::error::Error>> {
        let first = track.points.first().ok_or("an empty track")?;
        let b = Budget::new(m.limits.max_memory);
        // The track's space as the run resolves it.
        let mut resolved = track.clone();
        resolved.resolve(store)?;
        let space = resolved.points[0].space.clone();
        let cell = match store.signature(&first.space) {
            Some(s) if s == *b"CELL" => first.space.clone(),
            _ => world::start_cell(store, &space, first.pos, &b)?,
        };
        world::build(m, store, vfs, &cell, self.world_options())
    }

    /// The walker over the walking world `built`, driven by `script`, with
    /// every option; the switch lines of `play.txt` (what was built and
    /// every switch the walker relies on, then the run's own:
    /// [`Play::run_lines`]) are written to `report`.
    pub fn walker(
        &self,
        built: world::Built,
        script: Script,
        report: &mut String,
    ) -> Result<walker::Walker, String> {
        let around = self.around();
        let world::Built {
            world,
            refs,
            boxes,
            report: text,
            live,
            doors,
            counts,
            space,
            cell,
            unpicked,
            held,
            closed_at_load,
            open_pose,
            drawn_still,
            open_leaves,
            stored_open,
            light_passed,
            land,
            leaves,
        } = built;
        let _ = writeln!(
            report,
            "start cell {} (around {around})",
            fo4_vm::bind::record_key(&cell)
        );
        let _ = writeln!(report, "{text}");
        if self.off_chain {
            let _ = writeln!(report, "switch: a refused collision whose model blockers lie off the blocks its bodies read enters the walking world (--play-collision-off-chain, {})", fo4_scene::hypotheses::COLLISION_OFF_CHAIN);
        }
        if self.reference_alpha {
            let _ = writeln!(report, "switch: a reference's unread alpha does not refuse its collision (--play-collision-reference-alpha, {})", fo4_scene::hypotheses::REFERENCE_ALPHA_COLLISION);
        }
        if self.static_fields {
            let _ = writeln!(report, "switch: a static's reference fields XACT, XLRT, XOWN and ONAM do not refuse its collision (--play-collision-static-fields, {})", fo4_scene::hypotheses::STATIC_REFERENCE_FIELDS_COLLISION);
        }
        if self.activator_fields {
            let _ = writeln!(report, "switch: an activator's unread PNAM, FNAM, ATTX and RADR and its reference's XLRT do not refuse its collision (--play-collision-activator-fields, {})", fo4_scene::hypotheses::ACTIVATOR_FIELDS_COLLISION);
        }
        if self.furniture_fields {
            let _ = writeln!(report, "switch: a furniture's unread PNAM, FNAM, MNAM, SNAM, WBDT, its OBTE, OBTS and ATTX, its reference's XLRT and XIS2 and its scripts do not refuse its collision (--play-collision-furniture-fields, {})", fo4_scene::hypotheses::FURNITURE_FIELDS_COLLISION);
        }
        if self.persistent {
            let _ = writeln!(report, "switch: the worldspace's persistent references standing in the loaded grid squares join each walking world's cell build, their collision as any loaded reference's (--play-collision-persistent, {})", crate::rules::WORLD_PERSISTENT_COLLISION);
        }
        if self.light_movables {
            let _ = writeln!(report, "switch: a placed movable static whose object bounds are at most {} units along every axis has no collision in the walking world; it stays drawn (--play-light-movables, {})", crate::world::LIGHT_MOVABLE_MAX, crate::rules::LIGHT_MOVABLE_PASSED);
        }
        if self.land_edge {
            let _ = writeln!(report, "switch: in a worldspace the walker does not step from a grid square whose terrain the walking world loaded into one of the follow grid without it; it stands, held (--play-land-edge, {})", crate::rules::LAND_EDGE);
        }
        if self.build_ahead {
            let _ = writeln!(report, "switch: the walking world of the grid square the walker nears (within {} units of its edge) is built on a thread of its own and taken at the crossing; the world is the one a build in place gives (--play-build-ahead, a play-mode policy, no rule)", crate::walker::AHEAD_LEAD);
        }
        if self.objective_aim {
            let _ = writeln!(report, "switch: the window's status line points at the displayed objective's nearest target in the walker's space, else the load door toward one, else says it is elsewhere (--play-objective-aim, {}); the run is unchanged", crate::rules::OBJECTIVE_AIM);
        }
        if self.objective_waits {
            let _ = writeln!(report, "switch: at the displayed objective's target the objective aid names the acts the stage-setter table gives for the quest's next stages not done (use, enter, leave, talk, read, take, defeat), read on a thread of its own (--play-objective-waits, {}); the run is unchanged", crate::rules::OBJECTIVE_WAITS);
        }
        if self.objective_waits_latest {
            let _ = writeln!(report, "switch: with no objective displayed the objective aid names the acts the stage-setter table gives for the next stages not done of the quest whose stage the run set last, with the subject's distance and side (--play-objective-waits-latest, {}); the run is unchanged", crate::rules::OBJECTIVE_WAITS_LATEST);
        }
        if self.objective_waits_scene_lines {
            let _ = writeln!(report, "switch: a stage the objective aid reads that only a dialogue line a scene plays sets (the line's topic named by a scene action) waits on no act of the person's, and the stages read go on, up to {}, to the first {} that wait on an act (--play-objective-waits-scene-lines, {}); the run is unchanged", crate::waits::NEXT_STAGES_SCENE, crate::waits::NEXT_STAGES, crate::rules::OBJECTIVE_WAITS_SCENE_LINES);
        }
        if self.objective_target_conditions {
            let _ = writeln!(report, "switch: of the displayed objective's targets the aid passes over those whose stored conditions are false for the run's quest state (whether a quest runs, its stage, whether a stage is done; anything else undetermined and counted), all of them when none holds (--play-objective-target-conditions, {}); the run is unchanged", crate::rules::OBJECTIVE_TARGET_CONDITIONS);
        }
        if self.objective_distance {
            let _ = writeln!(report, "switch: when the line has no objective to point at, a distance registration of the run between the player and a placed reference of the walker's space, not raised yet (the latest made), is said as the step into it: the units left to its threshold and the side (--play-objective-distance, {}); the run is unchanged", crate::rules::OBJECTIVE_DISTANCE);
        }
        if self.objective_route {
            let _ = writeln!(report, "switch: the objective aid gives the next turn of the way over the stored navigation meshes of the cells between the walker and the point it aims at, found on a thread of its own, else the straight line (--play-objective-route, {}); the run is unchanged", crate::rules::OBJECTIVE_ROUTE);
        }
        if self.static_leaves {
            let _ = writeln!(report, "switch: a static whose model is a leaf has its own collision out of the walking world while the collision marker boxes meeting its bounds are all down, as the window draws it letting the way (--play-static-leaf-collision, {})", crate::rules::STATIC_LEAF_COLLISION);
        }
        if self.objective_route_dry {
            let _ = writeln!(report, "switch: the way's search weighs {} times a stored triangle whose flag byte 16 sets bit 2, read as water (--play-objective-route-dry, {}); the run is unchanged", crate::route::WATER_WEIGHT, crate::rules::OBJECTIVE_ROUTE_DRY);
        }
        if self.objective_route_roads {
            let _ = writeln!(report, "switch: the way's search weighs {} times a stored triangle whose flag byte 16 does not set bit 1, read as off the roads (--play-objective-route-roads, {}); the run is unchanged", crate::route::OFF_ROAD_WEIGHT, crate::rules::OBJECTIVE_ROUTE_ROADS);
        }
        if self.step_lookahead {
            let _ = writeln!(report, "switch: the walker's step-up tries the retries one radius, half and a quarter of a radius ahead before it takes a retry with the tick's own move that does not climb (--play-step-lookahead, {})", fo4_walk::rules::STEP_LOOKAHEAD);
        }
        if self.furniture_at_rest {
            let _ = writeln!(report, "switch: a furniture's bodies stand at their stored transforms although its model's controllers or sequences can move them (--play-collision-furniture-at-rest, {})", fo4_scene::hypotheses::FURNITURE_COLLISION_AT_REST);
        }
        if self.child_flag_agrees {
            let _ = writeln!(report, "switch: an enable chain left open only by records' own flags that agree with it decides their collision, at load and after the run's changes (--play-collision-child-flag-agrees, {})", fo4_scene::hypotheses::ENABLE_CHILD_FLAG_AGREES);
        }
        if self.held_doors {
            let _ = writeln!(report, "switch: a loaded door's object bounds stand in the walking world while the run's scripts hold it closed with its activation blocked, until they open it, unblock it or disable it (--play-held-doors, {}): {} door(s)", crate::rules::HELD_DOORS, held.len());
        }
        let closed_at_load = walker::persons_doors(closed_at_load, &self.opens);
        if self.held_at_load {
            let _ = writeln!(report, "switch: a held door the person opens (--play-activate-opens) whose reference stores no ONAM is closed at load, until a script or the person's open of it opens it (--play-held-doors-at-load, {}): {} door(s)", crate::rules::HELD_DOORS_AT_LOAD, closed_at_load.len());
        }
        if self.door_toggle {
            let _ = writeln!(report, "switch: a door whose collision stands in its open pose is open for the held doors' reading, and the person's activation closes a door that reading shows open and opens again one the person closed (--play-door-toggle, {}): {} door(s) in their open pose", crate::rules::DOOR_TOGGLE, open_pose.len());
        }
        if self.door_skin_posed {
            let _ = writeln!(report, "switch: a door whose model's sequence named Open moves only skinned shapes is drawn with those shapes skinned by the bones that sequence moves (as stored while its box stands, at the sequence's last key once it left), so it is offered and walked like any other door (--play-door-skin-posed, {})", crate::rules::DOOR_SKIN_POSED);
        }
        if self.door_shut_leaf {
            let _ = writeln!(report, "switch: a door whose model's sequence named Open moves only skinned shapes is held while shut by its moving collision parts as stored, where its leaf is drawn shut, not by the box of its object bounds, and its parts in their open pose are out of the walking world meanwhile (--play-door-shut-leaf, {})", crate::rules::DOOR_SHUT_LEAF);
        }
        if self.door_gap {
            let _ = writeln!(report, "switch: a hold at the open leaf or a post of such a door standing open, near its gap's line and facing across it, is answered by the step along the line to the gap's middle (`step N units aside on the left, through the gate`), and a way crossing the gap crosses at its middle (--play-door-gap-aside, {}); the run is unchanged", crate::rules::DOOR_GAP_ASIDE);
        }
        if self.door_gap_leaf {
            let _ = writeln!(report, "switch: a hold by any part of such a door standing open (the face of its open leaf, its end, a post), from either side and whatever the facing, is told the gap's side and units when a copy walks there and across, and that the objective aid's way does not go through the gate when it does not cross the gap (--play-door-gap-leaf, {}); the run is unchanged", crate::rules::DOOR_GAP_OPEN_LEAF);
        }
        if self.door_gap_bearing {
            let _ = writeln!(report, "switch: the step into such a door's open gap is said as a turn in eighths of a full turn from the facing and the units to the point in front of the gap's middle, then the turn through it, when the walker's own keys walk exactly that through the gap (--play-door-gap-bearing, {}); the run is unchanged", crate::rules::DOOR_GAP_BEARING);
        }
        if self.door_gap_keyed {
            let _ = writeln!(report, "switch: the step into such a door's open gap is said only when a person keying its words as they read them ({:.0} degrees for bear, a quarter turn for turn and turn sharp, each walk the forward key held for its units' time at the walking speed, then {:.1} s through) gets through the gap, its turns in quarters and bears only and its units the forward key's; a gap the way does not go through is said only when the person keying its words gets to it, else the hold is answered as any other (--play-door-gap-keyed, {}); the run is unchanged", crate::words::KEYED_BEAR, crate::words::KEYED_THROUGH, crate::rules::DOOR_GAP_KEYED);
        }
        if self.door_shut_open {
            let _ = writeln!(report, "switch: a hold by a part of such a door held shut that the person's activation opens is told to open it with the prompt's key, and that the way does not go through when it does not cross the door's line (--play-door-shut-open, {}); the run is unchanged", crate::rules::DOOR_SHUT_OPEN);
        }
        if self.way_changed {
            let _ = writeln!(report, "switch: when the objective aid's way gives way to one whose next turn lies behind the person, the line says the way changed and why in a word (off the way, ahead is closed) before the turn, for {:.0} s while the feet stay within {:.0} units (--play-way-changed, {}); the run is unchanged", crate::words::WAY_CHANGED_SECONDS, crate::words::WAY_CHANGED_NEAR, crate::rules::WAY_CHANGED);
        }
        if self.long_leg_bearing {
            let _ = writeln!(report, "switch: a next turn {:.0} units or more away is said as ahead, bear left or bear right up to {:.1} degrees off the facing, not to the left or right (--play-long-leg-bearing, {}); the run is unchanged", crate::words::LONG_LEG, crate::words::LONG_LEG_BEAR, crate::rules::LONG_LEG_BEARING);
        }
        if self.narrow_next_leg {
            let _ = writeln!(report, "switch: a narrow stretch the way enters on the leg after its next turn, within {:.0} units of the turn, is said with that turn however far the feet stand from it (--play-narrow-next-leg, {}); the run is unchanged", crate::route::NARROW_SAID_WITHIN, crate::rules::NARROW_NEXT_LEG);
        }
        if self.drop_literal {
            let _ = writeln!(report, "switch: the drop words about a next turn said bear or to the side are read from the walk the words themselves say, the facing turned {:.0} or {:.0} degrees and walked up to {:.0} times the turn's distance: when that walk falls and the other side words' walk does not, the other words are said, else when it falls only past the turn's distance, drop past it; and past the way's end the same (--play-drop-literal, {}); the run is unchanged", crate::words::READ_BEAR, crate::words::READ_SIDE, crate::words::LITERAL_OVER, crate::rules::DROP_LITERAL);
        }
        if self.held_answer_early {
            let _ = writeln!(report, "switch: the window asks the way round a hold once it has stood the held cue's {:.1} s less one slice of the play clock, and for a hold let go that had stood that long, so that the side to go round is found before the cue comes up (--play-held-answer-early, {}); the run is unchanged", crate::words::HELD_CUE_SECONDS, crate::rules::HELD_ANSWER_EARLY);
        }
        if self.turn_passed {
            let _ = writeln!(report, "switch: the way's next turn lying behind the facing within {:.0} units of the feet gives way to the turn after it when a copy of the walker walks straight there from the feet (--play-turn-passed, {}); the run is unchanged", crate::route::PASSED_NEAR, crate::rules::TURN_PASSED_CUT);
        }
        if self.door_toggle_blocked {
            let _ = writeln!(report, "switch: the person's activation leaves a door the held doors' reading shows open as it stands while the run's scripts last blocked its activation: no close, no open given to the run (--play-door-toggle-blocked, {})", crate::rules::DOOR_TOGGLE_BLOCKED);
        }
        if self.door_stored_open {
            let _ = writeln!(report, "switch: a held door whose reference stores ONAM and whose collision is not in the walking world is open for the held doors' reading from load (--play-door-stored-open, {}): {} door(s)", crate::rules::DOOR_STORED_OPEN, stored_open.len());
        }
        if self.marker_boxes {
            let _ = writeln!(report, "switch: the collision markers' boxes among the loaded references and the worldspace's persistent references nearby stand in the walking world, taken out when the run disables them (--play-marker-boxes, {})", crate::rules::MARKER_BOXES);
        }
        if self.marker_box_layers {
            let _ = writeln!(report, "switch: a collision marker's box whose reference stores the collision layer word of a layer a walking character passes (39 to 44, 49) stays out of the walking world (--play-marker-box-layers, {})", crate::rules::MARKER_BOX_LAYER_PASSED);
        }
        if self.marker_box_layer_records {
            let _ = writeln!(report, "switch: the passed layers are the layer records' indexes that the character's layer ({}) does not list as ones it collides with, the constant when the records give none (--play-marker-box-layer-records, {})", world::CHARACTER_LAYER, crate::rules::MARKER_BOX_LAYER_RECORDS);
        }
        let opts = self.walker_options();
        if let Some(v) = self.slice {
            let _ = writeln!(
                report,
                "walker slices joined to {v} s at least (--play-slice)"
            );
        }
        if let Some(v) = self.stand {
            let _ = writeln!(
                report,
                "policy: a standing slice lasts {v} s at most, and the walker looks that far ahead for a moving platform before it stands (--play-stand)"
            );
        }
        for (name, rule, v, origin) in opts.params.provenance() {
            let _ = writeln!(report, "walker {name} {v} ({rule}, {origin:?})");
        }
        let _ = writeln!(report, "walker tick {} s", opts.settings.tick);
        if let Some(r) = self.reach {
            let _ = writeln!(report, "activation reach {r} units (caller assumption)");
        }
        let nowait = self.nowait;
        let mut w = match live {
            Some((dormant, info)) => {
                let _ = writeln!(
                    report,
                    "switch: the walking world follows the run's state (--play-live-world{})",
                    if nowait { ", --play-nowait" } else { "" }
                );
                let live = crate::live::Live::new(world, refs, dormant, info, space, nowait)
                    .map_err(|e| e.to_string())?
                    .with_child_flag_agrees(self.child_flag_agrees)
                    .with_unpicked(&unpicked)
                    .with_held_doors(held)
                    .with_closed_at_load(closed_at_load)
                    .with_open_pose(open_pose)
                    .with_drawn_still(drawn_still)
                    .with_open_leaves(open_leaves)
                    .with_stored_open(stored_open)
                    .with_leaves(leaves);
                walker::Walker::new(fo4_walk::World::new(), Vec::new(), script, opts)?
                    .with_live(live, nowait)
            }
            None => walker::Walker::new(world, refs, script, opts)?,
        };
        w = w.with_land(land);
        if self.load_doors {
            let _ = writeln!(report, "switch: the activation crosses load doors (--play-load-doors): {} among the loaded references", doors.len());
            w = w.with_doors(walker::Doors { doors, around });
        }
        if self.player_moveto {
            let _ = writeln!(report, "switch: the walker goes where the run's MoveTo with zero offsets puts the player (--play-player-moveto)");
            w = w.with_player_moves();
        }
        if self.player_sits {
            let _ = writeln!(report, "switch: the walker goes to the furniture the run seats the player in (--play-player-sits)");
            w = w.with_player_sits();
        }
        if self.sit_passable {
            let _ = writeln!(report, "switch: the furniture a followed sit puts the walker in has no collision until the walker's feet leave its object bounds (--play-sit-passable, {})", crate::rules::SIT_PASSABLE);
            w = w.with_sit_passable();
        }
        if self.sit_marker {
            let _ = writeln!(report, "switch: a followed sit puts the walker at the furniture's marker (--play-player-sit-marker, {})", crate::rules::PLAYER_SIT_MARKER);
            w = w.with_sit_marker();
        }
        if self.follow_grid {
            let _ = writeln!(report, "policy: the walking world is built again about the walker's grid square when it leaves it (--play-follow-grid, {around} cells about it)");
            w = w.with_grid(walker::Grid::new(around));
        }
        if self.region {
            let _ = writeln!(report, "switch: trigger volumes and placed actors are read about the walker's points (--play-region-walker)");
        }
        let elevators = self.elevators();
        if !elevators.references.is_empty() {
            let _ = writeln!(report, "switch: the collision of {} named reference(s) moves as the sequences the run's graph starts on them move its nodes, {} other reference(s) placed as stored (--play-elevator, --play-elevator-also){}", elevators.references.len(), elevators.also.len() + elevators.also_with.len(), if elevators.door { "; a ride that carried the walker ends at the nearest load door within the reach (--play-elevator-door)" } else { "" });
            if elevators.held_pose {
                let _ = writeln!(report, "switch: a node a sequence controls without translation keys moves to the translation the sequence holds it at (--play-elevator-held-pose)");
            }
            if elevators.door_onward {
                let _ = writeln!(report, "switch: a ride's end leaves out the load doors back into the space the walker came from (--play-elevator-door-onward)");
            }
            if elevators.door_landing {
                let _ = writeln!(report, "switch: a ride that ended with the walker in the air ends for it when it next stands on the ride (--play-elevator-door-landing)");
            }
            if elevators.door_arrival {
                let _ = writeln!(report, "switch: a load door that puts the walker where a named reference's moving part is still on its way to puts it on the part where the part stands now (--play-elevator-door-arrival, {})", crate::rules::ELEVATOR_DOOR_ARRIVAL);
            }
            if elevators.through_terrain {
                let _ = writeln!(report, "switch: while the walker stands on a moving part, the terrain does not touch it (--play-elevator-through-terrain, {})", fo4_walk::platform::rules::RIDE_PASSES_TERRAIN);
            }
            if elevators.rigid {
                let _ = writeln!(report, "switch: each part moves by the rigid motion the sequence gives the chain above it, every channel read, in place of the translations (--play-elevator-rigid)");
            }
            w = w.with_elevators(elevators);
        }
        for (k, v) in &counts {
            let _ = writeln!(report, "{k}\t{v}");
        }
        if !self.opens.is_empty() {
            let _ = writeln!(report, "switch: the caller's timed opens of {} named reference(s) are the walker's activations of them, the open given with the activation (--play-activate-opens, {})", self.opens.len(), crate::rules::ACTIVATE_OPENS);
            w = w.with_opens(self.opens.clone());
        }
        if !self.persons.is_empty() {
            let _ = writeln!(report, "switch: the caller's timed activations of {} named reference(s) are the walker's activations of them (--play-activate-person, {})", self.persons.len(), crate::rules::ACTIVATE_PERSON);
            w = w.with_persons(self.persons.clone());
        }
        if self.action_offset {
            let _ = writeln!(report, "switch: a caller action held until a stage keeps its offset from the stage, and the person's opens and activations stand for the caller's timed ones they replace (--play-action-after-offset, {})", crate::rules::ACTIVATE_WRITTEN_SECOND);
            w = w.with_written_seconds();
        }
        if self.first_met {
            let _ = writeln!(report, "switch: the activation's ray meets what it enters first, what the eye stands inside only when nothing else, the named platforms by their collision (--play-pick-first-met, {})", crate::rules::ACTIVATE_FIRST_MET);
        }
        if self.pick_actors {
            let _ = writeln!(report, "switch: the activation's ray meets the run's actors standing in the walker's space, each an upright box about where the run last put it (--play-pick-actors, {})", crate::rules::ACTIVATE_ACTOR_BOX);
        }
        if self.pick_bounds {
            let _ = writeln!(report, "switch: the activation's ray meets the object bounds of references with no collision (--play-pick-bounds)");
            let boxes = if self.activatable {
                let kept = boxes.without_kinds(&crate::rules::STATIC_KINDS);
                let _ = writeln!(report, "switch: object bounds of statics, static collections and movable statics left out (--play-pick-bounds-activatable): {} of {} boxes kept", kept.items.len(), boxes.items.len());
                w = w.with_static_boxes_left_out();
                kept
            } else {
                boxes
            };
            w = w.with_boxes(boxes);
        }
        self.run_lines(report);
        w.log.borrow_mut().light_passed.extend(light_passed);
        Ok(w)
    }

    /// The switch lines of the run's own options (`play.txt`), written by
    /// [`Play::walker`] after the walker's, and by a caller that drives the
    /// run otherwise (`play_run --replay`).
    pub fn run_lines(&self, report: &mut String) {
        if self.recheck_marks {
            let _ = writeln!(report, "policy: the distance marks of scenes waiting on a function 1 condition are computed again as the track grows, no completion offered (--play-recheck-marks)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Play, String> {
        let a: Vec<String> = line.split_whitespace().map(String::from).collect();
        let (p, rest) = Play::parse(&a)?;
        if let Some(x) = rest.first() {
            return Err(format!("not a play option: {x}"));
        }
        p.check()?;
        Ok(p)
    }

    fn k(id: u32) -> FormKey {
        FormKey {
            plugin: "a.esm".into(),
            object_id: id,
        }
    }

    #[test]
    fn the_door_and_wall_options_read_and_go_together() {
        let p = read(
            "--play-live-world --play-held-doors --play-held-doors-at-load --play-report-walls --play-report-platforms",
        )
        .unwrap();
        assert!(p.held_doors && p.held_at_load && p.report_walls);
        assert!(p.walker_options().report_platforms);
        let h = read("--play-held-cue").unwrap();
        assert!(h.held_cue && h.walker_options().held_cue);
        assert!(p.world_options().held_at_load && p.walker_options().held_at_load);
        assert!(p.walker_options().report_walls);
        assert!(!p.world_options().door_open && !p.walker_options().door_open);
        let d = read("--play-door-open-collision").unwrap();
        assert!(d.door_open && d.world_options().door_open && d.walker_options().door_open);
        assert!(!d.door_toggle && !d.walker_options().door_toggle);
        let t = read(
            "--play-live-world --play-held-doors --play-door-open-collision --play-door-toggle",
        )
        .unwrap();
        assert!(t.door_toggle && t.walker_options().door_toggle);
        let b = read("--play-live-world --play-held-doors --play-door-open-collision --play-door-toggle --play-door-toggle-blocked --play-door-stored-open").unwrap();
        assert!(b.door_toggle_blocked && b.walker_options().door_toggle_blocked);
        assert!(b.door_stored_open && b.walker_options().door_stored_open);
        assert!(b.world_options().stored_open && !t.world_options().stored_open);
        // `play_door_skin_posed_v1`: the doors drawn posed by their skin
        // are not kept as drawn still; it needs the held doors and the
        // doors' open collision.
        let k = read(
            "--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed",
        )
        .unwrap();
        assert!(k.door_skin_posed && k.world_options().door_skin_posed);
        assert!(k.walker_options().door_skin_posed && !t.world_options().door_skin_posed);
        assert!(read("--play-live-world --play-held-doors --play-door-skin-posed").is_err());
        // `play_door_shut_leaf_collision_v1`: needs the skinned doors posed.
        let l = read("--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed --play-door-shut-leaf").unwrap();
        assert!(l.world_options().door_shut_leaf && l.walker_options().door_shut_leaf);
        assert!(!k.world_options().door_shut_leaf);
        // `play_door_gap_aside_v1`: needs the shut leaf.
        let g = read("--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed --play-door-shut-leaf --play-door-gap-aside").unwrap();
        assert!(g.walker_options().door_gap && !l.walker_options().door_gap);
        assert!(read("--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed --play-door-gap-aside").is_err());
        // `play_door_gap_open_leaf_v1`: needs the gap aside.
        let gl = read("--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed --play-door-shut-leaf --play-door-gap-aside --play-door-gap-leaf").unwrap();
        assert!(gl.walker_options().door_gap_leaf && !g.walker_options().door_gap_leaf);
        assert!(read("--play-live-world --play-held-doors --play-door-open-collision --play-door-skin-posed --play-door-shut-leaf --play-door-gap-leaf").is_err());
        // `play_turn_passed_cut_v1`: a walker option of its own.
        assert!(
            read("--play-turn-passed")
                .unwrap()
                .walker_options()
                .turn_passed
        );
        assert!(!read("").unwrap().walker_options().turn_passed);
        assert!(read(
            "--play-live-world --play-held-doors --play-door-open-collision --play-door-shut-leaf"
        )
        .is_err());
        assert!(read("--play-live-world --play-held-doors --play-door-open-collision --play-door-toggle-blocked").is_err());
        assert!(read("--play-live-world --play-held-doors --play-door-open-collision --play-door-stored-open").is_err());
        assert!(read("--play-live-world --play-held-doors --play-door-toggle").is_err());
        assert!(read("--play-door-open-collision --play-door-toggle").is_err());
        assert!(read("--play-live-world --play-held-doors-at-load").is_err());
        assert!(
            !read("--play-live-world --play-held-doors")
                .unwrap()
                .world_options()
                .held_at_load
        );
    }

    #[test]
    fn reads_every_play_option() {
        let s = read("--play-stand 0.1 --walk-speed 300 --play-reach 150 --play-pick-bounds --play-pick-bounds-activatable --play-load-doors --play-follow-grid --play-slice 0.25 --play-live-world --play-elevator a.esm:0000000A --play-elevator a.esm:B --play-elevator-also-with a.esm:C A.ESM:0000000A --play-elevator-door --play-elevator-held-pose --play-elevator-rigid --play-elevator-door-onward --play-elevator-door-arrival --play-elevator-through-terrain --play-collision-off-chain --play-collision-reference-alpha --play-collision-child-flag-agrees --play-collision-static-fields --play-collision-activator-fields --play-collision-furniture-fields --play-collision-furniture-at-rest --play-collision-persistent --play-step-lookahead --play-player-moveto --play-player-sits --play-sit-passable --play-player-sit-marker --play-around 2 --play-tick 0.02 --run-speed 400 --play-region-walker --play-recheck-marks --play-nowait --play-elevator-also a.esm:D").unwrap();
        assert_eq!(s.walk_speed, Some(300.0));
        assert_eq!(s.run_speed, Some(400.0));
        assert_eq!(s.tick, Some(0.02));
        assert_eq!(s.reach, Some(150.0));
        assert_eq!(s.slice, Some(0.25));
        assert_eq!(s.stand, Some(0.1));
        assert_eq!(s.around(), 2);
        assert_eq!(s.elevators, [k(0xA), k(0xB)]);
        assert_eq!(s.also, [k(0xD)]);
        assert_eq!(s.also_with, [(k(0xC), k(0xA))]);
        assert!(s.pick_bounds && s.activatable && s.load_doors && s.follow_grid);
        assert!(s.live_world && s.nowait && s.elevator_door && s.held_pose && s.rigid);
        assert!(s.door_onward && s.off_chain && s.reference_alpha && s.child_flag_agrees);
        assert!(s.static_fields && s.collision().static_fields);
        assert!(s.activator_fields && s.collision().activator_fields);
        assert!(s.furniture_fields && s.collision().furniture_fields);
        assert!(s.furniture_at_rest && s.collision().furniture_at_rest);
        assert!(s.persistent && s.world_options().persistent && s.walker_options().persistent);
        assert!(read("--play-collision-persistent --play-around 0").is_err());
        assert!(!Play::default().world_options().persistent);
        assert!(s.step_lookahead && s.walker_options().settings.step_lookahead_unless_climbed);
        assert!(s.door_arrival && s.elevators().door_arrival);
        assert!(!Play::default().elevators().door_arrival);
        assert!(read("--play-load-doors --play-elevator-door-arrival").is_err());
        assert!(
            !Play::default()
                .walker_options()
                .settings
                .step_lookahead_unless_climbed
        );
        assert!(s.sit_passable);
        assert!(read("--play-sit-passable").is_err());
        assert!(s.sit_marker);
        assert!(read("--play-player-sit-marker").is_err());
        assert!(!Play::default().collision().any());
        assert!(s.player_moveto && s.player_sits && s.region && s.recheck_marks);
        assert!(s.walker_only());
        let w = s.world_options();
        assert!(w.live && w.doors && w.child_flag_agrees && w.collision.any());
        assert_eq!(w.around, 2);
        let o = s.walker_options();
        assert_eq!(o.params.walk_speed, 300.0);
        assert_eq!(o.params.run_speed, 400.0);
        assert_eq!(o.settings.tick, 0.02);
        assert_eq!(o.slice, 0.25);
        assert_eq!(o.stand, Some(0.1));
        assert_eq!(Play::default().walker_options().stand, None);
        assert!(o.child_flag_agrees);
        let e = s.elevators();
        assert!(e.door && e.held_pose && e.rigid && e.door_onward && e.through_terrain);
        assert!(!Play::default().elevators().through_terrain);
        assert!(read("--play-elevator-through-terrain").is_err());
        assert_eq!(e.references.len(), 2);
        // Only what a keyboard's driver reads too.
        let k =
            read("--play-reach 150 --play-pick-bounds --play-live-world --play-nowait").unwrap();
        assert!(k.any() && !k.walker_only());
        assert!(!Play::default().any());
        assert_eq!(Play::default().around(), 1);
    }

    #[test]
    fn the_callers_timed_opens_of_named_references_leave_the_run() {
        let p = read("--play-activate-opens a.esm:00000001").unwrap();
        assert_eq!(p.opens, [k(1)]);
        let args: Vec<String> = "m new-game o --assume-open A.ESM:1@90 --x --action-after a.esm:00000001@90 Q:95 --assume-open a.esm:2@5 --action-after a.esm:2@5 Q:1 --assume-activate a.esm:1@3"
            .split(' ')
            .map(String::from)
            .collect();
        assert_eq!(
            p.run_args(args.clone()).join(" "),
            "m new-game o --x --assume-open a.esm:2@5 --action-after a.esm:2@5 Q:1 --assume-activate a.esm:1@3"
        );
        // Without the option the switches are unchanged.
        assert_eq!(Play::default().run_args(args.clone()), args);
        assert!(read("--play-activate-opens nokey").is_err());
    }

    #[test]
    fn the_callers_timed_activations_of_named_references_leave_the_run() {
        let p = read("--play-activate-person a.esm:00000002 --play-pick-first-met").unwrap();
        assert_eq!(p.persons, [k(2)]);
        assert!(p.first_met && p.walker_options().first_met);
        assert!(!Play::default().walker_options().first_met);
        // `--play-pick-actors` (`play_activate_actor_box_v1`), off by default.
        assert!(
            read("--play-pick-actors")
                .unwrap()
                .walker_options()
                .pick_actors
        );
        assert!(!Play::default().walker_options().pick_actors);
        let args: Vec<String> = "m new-game o --assume-activate a.esm:2@870 --action-after a.esm:2@870 Q:6 --assume-open a.esm:2@5 --assume-activate a.esm:3@9 --action-after a.esm:3@9 Q:1 --action-after a.esm:2@99 Q:2"
            .split(' ')
            .map(String::from)
            .collect();
        // The timed activation and its gate leave; an open of the same
        // reference, another reference's activation and a gate naming no
        // dropped action stay.
        assert_eq!(
            p.run_args(args).join(" "),
            "m new-game o --assume-open a.esm:2@5 --assume-activate a.esm:3@9 --action-after a.esm:3@9 Q:1 --action-after a.esm:2@99 Q:2"
        );
        assert!(read("--play-activate-person").is_err());
    }

    #[test]
    fn the_left_out_actions_stand_for_their_written_seconds_under_the_offset_switch() {
        let args: Vec<String> = "m new-game o --assume-activate a.esm:2@870 --action-after a.esm:2@870 Q:6 --assume-open a.esm:1@90 --assume-activate a.esm:3@9"
            .split(' ')
            .map(String::from)
            .collect();
        let p = read("--play-activate-person a.esm:00000002 --play-activate-opens a.esm:00000001 --play-action-after-offset").unwrap();
        assert!(p.action_offset);
        assert_eq!(
            p.run_args(args.clone()).join(" "),
            "m new-game o --assume-activate a.esm:3@9 --action-after-offset --input-action-at activate a.esm:2@870 --input-action-at open a.esm:1@90"
        );
        // The switch alone gives the run its offset switch only.
        let p = read("--play-action-after-offset").unwrap();
        assert_eq!(
            p.run_args(args.clone()).last().map(String::as_str),
            Some("--action-after-offset")
        );
        assert_eq!(p.run_args(args.clone()).len(), args.len() + 1);
    }

    #[test]
    fn leaves_other_arguments_in_their_order() {
        let a: Vec<String> = "m --replay 0.5 --play-live-world o --play-reach 9 x"
            .split_whitespace()
            .map(String::from)
            .collect();
        let (p, rest) = Play::parse(&a).unwrap();
        assert!(p.live_world);
        assert_eq!(p.reach, Some(9.0));
        assert_eq!(rest, ["m", "--replay", "0.5", "o", "x"]);
    }

    #[test]
    fn refuses_what_play_run_refuses() {
        for bad in [
            "--play-elevator-door --play-load-doors --play-reach 1",
            "--play-elevator-also a.esm:1",
            "--play-elevator a.esm:1 --play-elevator-door",
            "--play-elevator a.esm:1 --play-elevator-door --play-load-doors --play-reach 1 --play-elevator-door-onward --play-elevator-also-with a.esm:2 a.esm:3",
            "--play-elevator-rigid",
            "--play-elevator-door-onward",
            "--play-pick-bounds-activatable",
            "--play-nowait",
            "--play-reach 0",
            "--play-reach 1 --play-reach 2",
            "--play-slice -1",
            "--play-stand 0",
            "--play-stand 0.1 --play-stand 0.2",
            "--walk-speed nan",
            "--play-elevator nokey",
            "--play-elevator-also-with a.esm:1",
            "--play-around x",
            "--play-tick",
            "--play-live-world --play-marker-box-layers",
            "--play-live-world --play-marker-boxes --play-marker-box-layer-records",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
        assert!(read("--play-elevator a.esm:1 --play-elevator-door --play-load-doors --play-reach 1 --play-elevator-door-onward").is_ok());
        let p = read("--play-live-world --play-marker-boxes --play-marker-box-layers").unwrap();
        assert!(p.world_options().marker_box_layers && p.walker_options().marker_box_layers);
        assert!(!p.world_options().marker_box_layer_records);
        let p = read("--play-live-world --play-marker-boxes --play-marker-box-layers --play-marker-box-layer-records").unwrap();
        assert!(
            p.world_options().marker_box_layer_records
                && p.walker_options().marker_box_layer_records
        );
    }

    #[test]
    fn the_run_lines_follow_the_run_options() {
        let mut r = String::new();
        Play::default().run_lines(&mut r);
        assert!(r.is_empty());
        let p = read("--play-recheck-marks").unwrap();
        p.run_lines(&mut r);
        assert!(r.contains("(--play-recheck-marks)"), "{r}");
        assert!(p.run_options().recheck_marks && !p.run_options().region);
    }
}
