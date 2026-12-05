//! `--timeline FILE --at SECONDS --eye-height UNITS` (headless): one frame
//! of a quest run's timeline (`fo4_scene::timeline`, `spec/timeline.md`),
//! drawn as the CPU render's `--timeline` draws it: the player's cell
//! (CELL `-`), the references the run disabled left out and those it
//! enabled or moved put in or moved (pending rules, `--under-hypotheses`),
//! the actors as placeholder markers (`fo4_render::timeline`), or with
//! `--timeline-cast` as their characters (`fo4_scene::timeline::cast`), the
//! camera on the player's track (aimed with `--look-at` or
//! `--look-at-actor`) and an overlay text beside the frame. The camera,
//! the markers, the rest pose and the overlay are presentation.
use crate::load::AnyResult;
use fo4_scene::timeline::{self as tl, Frame, Timeline};

/// What the command line names.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub file: String,
    /// Second of the run's real-time clock.
    pub at: f64,
    /// The caller's eye height above the track's position.
    pub eye_height: f64,
    /// The caller's heading in degrees (counter-clockwise from +X), else
    /// the track's direction of movement.
    pub heading: Option<f64>,
    /// `--timeline-nowait` (`timeline_nowait_visibility_v1`).
    pub nowait: bool,
    /// `--overlay FILE`: the overlay text, under `./build`.
    pub overlay: Option<String>,
    /// `--timeline-child-flag-agrees` (`xesp_child_flag_agrees_chain_v1`).
    pub child_flag_agrees: bool,
    /// `--timeline-cast`: the actors as their characters.
    pub cast: bool,
    /// `--timeline-target-rotation` (`timeline_actor_target_rotation_v1`).
    pub target_rotation: bool,
    /// `--actor-missing-bone-bind` (`actor_missing_bone_bind_pose_v1`).
    pub missing_bones_at_bind: bool,
    /// `--actor-missing-bone-nearest` (`actor_missing_bone_follows_nearest_v1`).
    pub missing_bones_nearest: bool,
    /// The start clip flags (`fo4_scene::char_graph::Switches`).
    pub pose: fo4_scene::char_graph::Switches,
    /// `--look-at`, `--look-at-actor` (presentation).
    pub aim: tl::Aim,
    /// `--timeline-dead-lying`, `--timeline-dead-left-out`
    /// (`fo4_scene::timeline::Dead`).
    pub dead: tl::Dead,
    /// `--timeline-sit-marker` (`timeline_sit_marker_nearest_v1`).
    pub sit_marker: bool,
    /// `--actor-template-bits`, `--actor-leveled-seed`
    /// (`fo4_scene::actor::Readings`).
    pub look: fo4_scene::actor::Readings,
    /// `--actor-model-graph-idle` (`actor_model_graph_start_no_sequence_v1`).
    pub model_graph_idle: bool,
    /// `--actor-effect-stored` (`actor_effect_controller_stored_v1`).
    pub effect_stored: bool,
    /// `--timeline-quiet-markers`: the markers standing for actors the
    /// build cannot draw in `fo4_render::timeline::MarkerStyle::QUIET`
    /// (presentation, the thirty-ninth round).
    pub quiet_markers: bool,
    /// `--skinned-models-own-nodes` (`model_skinned_own_nodes_every_placement_v1`).
    pub skinned_models: bool,
    /// `--actor-head-conditions` (`npc_head_part_conditions_run_stages_v1`;
    /// the play window's cast only).
    pub head_conditions: bool,
    /// `--skinned-models-ragdoll-left-out` (`refr_ragdoll_pose_unread_left_out_v1`;
    /// with `--skinned-models-own-nodes`).
    pub ragdoll_left_out: bool,
    /// `--actor-clip-play-clock` (`char_graph_clip_play_clock_v1`; the
    /// play window's cast only, with `--actor-start-clip-loop`): the
    /// cast's start clips posed again every drawn frame at the play clock.
    pub clip_play_clock: bool,
    /// `--timeline-walk` with `--timeline-walk-speed`, and
    /// `--timeline-walk-faces-way` ([`Walking`]).
    pub walking: Option<Walking>,
    /// `--timeline-eye X,Y,Z` (headless frame only; presentation): the
    /// camera's eye stands there instead of above the track, looking at
    /// `--look-at`'s point (else along the track's direction).
    pub eye: Option<[f64; 3]>,
    /// `--memory-report FILE`: where the frame build's memory goes
    /// (`fo4_render::memory::report`; measurement only).
    pub memory_report: Option<String>,
    /// `--timeline-ride-model`, `--timeline-ride`
    /// (`fo4_scene::timeline::ride`).
    pub ride: Option<tl::ride::Options>,
}

/// The markers' style: quiet with `--timeline-quiet-markers`, else loud.
pub fn marker_style(a: &Args) -> fo4_render::timeline::MarkerStyle {
    if a.quiet_markers {
        fo4_render::timeline::MarkerStyle::QUIET
    } else {
        fo4_render::timeline::MarkerStyle::LOUD
    }
}

/// The timeline read and its frame at the second.
pub struct Prepared {
    pub timeline: Timeline,
    pub frame: Frame,
}

pub fn prepare(a: &Args) -> AnyResult<Prepared> {
    let timeline = Timeline::parse(&std::fs::read_to_string(&a.file)?)?;
    let frame = timeline.at_with(
        a.at,
        tl::Readings {
            nowait: a.nowait,
            child_flag_agrees: a.child_flag_agrees,
            dead: a.dead,
            sit_marker: a.sit_marker,
        },
    );
    Ok(Prepared { timeline, frame })
}

/// What the frame needs after the load: the camera and the overlay text.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub eye: [f64; 3],
    pub look: [f64; 3],
    pub overlay: String,
}

/// The frame's actors before the build: the markers, the actors left out
/// and the rules (`fo4_scene::timeline::markers`), and with `--timeline-cast`
/// the cast resolved as characters, to draw with
/// `fo4_render::draw::build_with_actors`.
pub struct Cast {
    pub markers: tl::Markers,
    pub cast: Option<tl::cast::Cast>,
    /// With [`Args::walking`]: the walks of the frame's moved actors
    /// ([`walks`]) and the count's line.
    #[cfg_attr(not(feature = "script-event"), allow(dead_code))]
    pub walks: Vec<CastWalk>,
    pub walk_line: Option<String>,
}

/// `--timeline-walk` (`timeline_move_walks_navmesh_v1`, with
/// `--timeline-walk-speed`: `actor_walk_speed_stated_v1`) and
/// `--timeline-walk-faces-way` (`timeline_actor_faces_way_v1`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walking {
    /// Units a second along the way.
    pub speed: f64,
    pub faces_way: bool,
}

/// How long before a frame's second an actor's move is looked at for a
/// walk (run seconds; a viewer's policy): an older move is not walked.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub const WALK_LOOKBACK: f64 = 120.0;

/// One walk of the cast ([`walks`]): the actor, the place the run gives it
/// (the move's new place) and the walk from its place before.
#[derive(Debug, Clone, PartialEq)]
pub struct CastWalk {
    pub reference: fo4_plugin::FormKey,
    pub place: [f64; 3],
    pub walk: tl::walk::Walk,
    pub faces_way: bool,
}

/// A headless frame's walks (`--timeline-walk`): each marker of an actor
/// whose walk is under way at `second` stands at its place on the way,
/// facing along it when the walk faces its way
/// (`timeline_actor_faces_way_v1`, [`tl::Marker::walking`]); the others as
/// they were. Returns how many were moved.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn walk_markers(markers: &mut [tl::Marker], walks: &[CastWalk], second: f64) -> usize {
    let mut moved = 0;
    for m in markers.iter_mut() {
        let k = tl::norm(&m.reference);
        let Some(cw) = walks.iter().find(|c| c.reference == k) else {
            continue;
        };
        let at = cw.walk.at(second);
        if at.arrived || (0..3).any(|i| (cw.place[i] - m.pos[i]).abs() > 1e-6) {
            continue;
        }
        m.pos = at.pos;
        m.walking = if cw.faces_way { at.heading } else { None };
        m.stride = Some(stride_of(cw));
        m.source = format!(
            "{}; walking {:.0} of {:.0} units of its way ({})",
            m.source,
            at.walked,
            cw.walk.length,
            fo4_scene::hypotheses::TIMELINE_MOVE_WALKS
        );
        moved += 1;
    }
    moved
}

/// The walk a marker is drawn walking ([`tl::Marker::stride`], for the
/// walking clip, `--actor-walk-clip`): the walk's start, arrival and speed.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn stride_of(cw: &CastWalk) -> tl::Stride {
    tl::Stride {
        start: cw.walk.start,
        end: cw.walk.end(),
        speed: cw.walk.speed,
    }
}

/// The play window's cast (the walks drawn by the window each frame): each
/// marker standing at the place a walk of `walks` leads to is marked
/// walking it ([`tl::Marker::stride`]), at its place, for the walking clip
/// (`--actor-walk-clip`). Returns how many were marked.
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn stride_markers(markers: &mut [tl::Marker], walks: &[CastWalk]) -> usize {
    let mut marked = 0;
    for m in markers.iter_mut() {
        let k = tl::norm(&m.reference);
        let Some(cw) = walks.iter().find(|c| c.reference == k) else {
            continue;
        };
        if (0..3).any(|i| (cw.place[i] - m.pos[i]).abs() > 1e-6) {
            continue;
        }
        m.stride = Some(stride_of(cw));
        marked += 1;
    }
    marked
}

/// The walks of the frame's `markers` at `second` (`timeline_move_walks_navmesh_v1`):
/// each marked actor whose last change of place in `timeline` at or before
/// `second`, less than [`WALK_LOOKBACK`] seconds before it, is a move to
/// where the marker stands (`fo4_scene::timeline::walk::last_change`)
/// walks the way `fo4_play::route::Cache::actor_way` finds from the place
/// before, from the move's second at `w.speed`; the others with such a
/// change stay jumps, counted by why. Returns the walks and a line: the
/// moves looked at, the walks with their units and seconds, the jumps by
/// why.
#[cfg(feature = "script-event")]
pub fn walks(
    store: &fo4_plugin::typed::Store,
    timeline: &Timeline,
    markers: &[tl::Marker],
    second: f64,
    w: &Walking,
    budget: &fo4_core::Budget,
) -> (Vec<CastWalk>, String) {
    use std::collections::BTreeMap;
    thread_local! {
        static WAYS: std::cell::RefCell<fo4_play::route::Cache> =
            std::cell::RefCell::new(fo4_play::route::Cache::default());
    }
    let changes = tl::walk::moves(timeline);
    let mut out = Vec::new();
    let mut jumps: BTreeMap<String, usize> = BTreeMap::new();
    let mut looked = 0;
    let mut said = Vec::new();
    for m in markers {
        let k = tl::norm(&m.reference);
        let Some(c) = changes
            .iter()
            .rev()
            .find(|c| c.t() <= second && *c.reference() == k)
        else {
            continue;
        };
        if second - c.t() >= WALK_LOOKBACK {
            continue;
        }
        looked += 1;
        let mv = match c {
            tl::walk::Change::Jump { why, .. } => {
                *jumps.entry(why.words().to_string()).or_default() += 1;
                continue;
            }
            tl::walk::Change::Move(mv) => mv,
        };
        if (0..3).any(|i| (mv.to[i] - m.pos[i]).abs() > 1e-6) {
            *jumps.entry("drawn elsewhere".into()).or_default() += 1;
            continue;
        }
        let way = WAYS.with(|c| {
            c.borrow_mut()
                .actor_way(store, &mv.space, mv.from, mv.to, &budget.child())
        });
        let walk = match way {
            Ok(way) => match tl::walk::Walk::new(mv.t, way.points, w.speed) {
                Some(walk) => walk,
                None => {
                    *jumps.entry("no way".into()).or_default() += 1;
                    continue;
                }
            },
            Err(e) => {
                let why = e.split(':').next().unwrap_or("no way").to_string();
                *jumps.entry(why).or_default() += 1;
                continue;
            }
        };
        said.push(format!(
            "{} from {:.3} s: {:.0} units in {:.1} s",
            tl::key_text(&k),
            walk.start,
            walk.length,
            walk.seconds()
        ));
        out.push(CastWalk {
            reference: k,
            place: m.pos,
            walk,
            faces_way: w.faces_way,
        });
    }
    let jumps: Vec<String> = jumps.iter().map(|(why, n)| format!("{n} {why}")).collect();
    let line = format!(
        "walks at {second:.3} s: {looked} moved actors looked at (moves of the last {WALK_LOOKBACK} s), {} walk ({}), jumps: {} ({}, {} units a second{})",
        out.len(),
        said.join("; "),
        if jumps.is_empty() { "none".to_string() } else { jumps.join(", ") },
        fo4_scene::hypotheses::TIMELINE_MOVE_WALKS,
        w.speed,
        if w.faces_way {
            format!(", {}", fo4_scene::hypotheses::TIMELINE_FACES_WAY)
        } else {
            String::new()
        }
    );
    (out, line)
}

/// [`Cast`] for a loaded scene (after the run's changes are applied).
pub fn cast(
    p: &Prepared,
    a: &Args,
    scene: &fo4_scene::Scene,
    loader: &mut fo4_scene::Loader<'_>,
    level: fo4_scene::RuleLevel,
    budget: &fo4_core::Budget,
) -> AnyResult<Cast> {
    cast_walking(p, &p.timeline, a, scene, loader, level, false, budget)
}

/// [`cast`] with the run's `timeline` for the walks of [`Args::walking`]:
/// in a headless frame (`window` false) each walk under way at the frame's
/// second stands its actor at its place on the way, facing along it under
/// `--timeline-walk-faces-way`; in the play window (`window` true) the
/// walks are given back ([`Cast::walks`]) for the window to draw each frame
/// and the cast stands at the run's places.
#[allow(clippy::too_many_arguments)]
pub fn cast_walking(
    p: &Prepared,
    timeline: &Timeline,
    a: &Args,
    scene: &fo4_scene::Scene,
    loader: &mut fo4_scene::Loader<'_>,
    level: fo4_scene::RuleLevel,
    window: bool,
    budget: &fo4_core::Budget,
) -> AnyResult<Cast> {
    let space = tl::scene_space(loader.plugins, scene);
    #[cfg_attr(not(feature = "script-event"), allow(unused_mut))]
    let mut markers = tl::markers(loader.plugins, &p.frame, &space, budget)?;
    let (walks, walk_line) = match &a.walking {
        #[cfg(feature = "script-event")]
        Some(w) => {
            let (walks, line) = self::walks(
                loader.plugins,
                timeline,
                &markers.0,
                p.frame.second,
                w,
                budget,
            );
            if !walks.is_empty() {
                markers.2.insert(fo4_scene::hypotheses::TIMELINE_MOVE_WALKS);
                markers.2.insert(fo4_scene::hypotheses::ACTOR_WALK_SPEED);
            }
            if !window {
                walk_markers(&mut markers.0, &walks, p.frame.second);
            } else {
                stride_markers(&mut markers.0, &walks);
            }
            (walks, Some(line))
        }
        #[cfg(not(feature = "script-event"))]
        Some(_) => {
            let _ = (timeline, window);
            return Err("--timeline-walk finds the way with the play library: build with --features script-event".into());
        }
        None => {
            let _ = (timeline, window);
            (Vec::new(), None)
        }
    };
    let cast = if a.cast {
        let options = tl::cast::Options {
            target_rotation: a.target_rotation,
            missing_bones_at_bind: a.missing_bones_at_bind,
            missing_bones_nearest: a.missing_bones_nearest,
            pose: a.pose,
            look: a.look,
            model_graph_idle: a.model_graph_idle,
            effect_stored: a.effect_stored,
        };
        #[cfg(feature = "script-event")]
        if a.head_conditions {
            let store = loader.plugins;
            let done = &p.frame.done;
            let mut answer =
                |list: &[fo4_plugin::condition::Condition],
                 ctx: fo4_plugin::actor::Context<'_>,
                 file: &str| { head_conditions_hold(store, done, list, ctx, file) };
            let cast = tl::cast::resolve_heads(
                loader,
                scene,
                &markers.0,
                options,
                level,
                Some(&mut answer),
                budget,
            )?;
            return Ok(Cast {
                markers,
                cast: Some(cast),
                walks,
                walk_line,
            });
        }
        Some(tl::cast::resolve(
            loader, scene, &markers.0, options, level, budget,
        )?)
    } else {
        None
    };
    Ok(Cast {
        markers,
        cast,
        walks,
        walk_line,
    })
}

/// `--actor-head-conditions` (`npc_head_part_conditions_run_stages_v1`): a
/// head part's condition list evaluated by the run's evaluator
/// (`fo4_vm::cond::eval_list`, OR groups) against the stages the run's
/// timeline has set by the frame's second (a stage set is done); every
/// other fact is undetermined. `Some(true)` holds, `Some(false)` does not,
/// `None` undetermined.
#[cfg(feature = "script-event")]
fn head_conditions_hold(
    store: &fo4_plugin::typed::Store,
    done: &std::collections::BTreeSet<(fo4_plugin::FormKey, i32)>,
    list: &[fo4_plugin::condition::Condition],
    ctx: fo4_plugin::actor::Context<'_>,
    file: &str,
) -> Option<bool> {
    let mut facts = RunStages { store, done };
    match fo4_vm::cond::eval_list(list, ctx, file, &mut facts, fo4_vm::cond::Combine::OrGroups) {
        fo4_vm::cond::Truth::True => Some(true),
        fo4_vm::cond::Truth::False => Some(false),
        fo4_vm::cond::Truth::Undetermined(_) => None,
    }
}

/// The run's stages done at a frame, as the evaluator's facts: nothing
/// else is known.
#[cfg(feature = "script-event")]
struct RunStages<'a> {
    store: &'a fo4_plugin::typed::Store,
    done: &'a std::collections::BTreeSet<(fo4_plugin::FormKey, i32)>,
}

#[cfg(feature = "script-event")]
impl fo4_vm::cond::Facts for RunStages<'_> {
    fn store(&self) -> &fo4_plugin::typed::Store {
        self.store
    }
    fn quest_running(&mut self, _: &fo4_plugin::FormKey) -> Result<bool, &'static str> {
        Err("the play window's head conditions read stages done only")
    }
    fn quest_stage(&mut self, _: &fo4_plugin::FormKey) -> Result<i32, &'static str> {
        Err("the play window's head conditions read stages done only")
    }
    fn stage_done(
        &mut self,
        quest: &fo4_plugin::FormKey,
        stage: i32,
    ) -> Result<bool, &'static str> {
        Ok(self.done.contains(&(tl::norm(quest), stage)))
    }
    fn global(&mut self, _: &fo4_plugin::FormKey) -> Result<f32, &'static str> {
        Err("the play window's head conditions read stages done only")
    }
}

/// Appends the frame's actor markers (with `--timeline-cast` only those of
/// the actors the build could not draw) to the draw list and returns the
/// camera and the overlay.
#[allow(clippy::too_many_arguments)]
pub fn finish(
    p: &Prepared,
    a: &Args,
    c: Cast,
    level: fo4_scene::RuleLevel,
    applied: &tl::Applied,
    build: &mut fo4_render::draw::Build,
    budget: &fo4_core::Budget,
) -> AnyResult<Drawn> {
    let (markers, left, mut rules) = c.markers;
    let (shown, first, tags, cast_text, drawn) = match &c.cast {
        Some(cast) => {
            let d = fo4_render::timeline::cast_markers_styled(
                build,
                cast,
                level,
                &marker_style(a),
                budget,
            )?;
            let tags: Vec<u32> = d.fallback.iter().map(|f| f.1).collect();
            let text = tl::cast::report(cast, &d.characters, &d.fallback, &d.heads, &d.bind_bones);
            let text = text
                + &tl::ride::report(cast, &d.extras)
                + &tl::ride::report_skinned(cast, &d.extras);
            rules.extend(cast.rules.iter().copied());
            if !d.bind_bones.is_empty() {
                rules.insert(fo4_scene::hypotheses::ACTOR_MISSING_BONE_BIND);
            }
            (d.markers, d.first, tags, Some(text), d.drawn)
        }
        None => {
            let at: Vec<([f64; 3], bool)> = markers
                .iter()
                .map(|m| (m.pos, matches!(m.pose, tl::Pose::Lying { .. })))
                .collect();
            let first = fo4_render::timeline::next_tag(&build.list);
            let tags = fo4_render::timeline::append_markers_styled(
                &mut build.list,
                &at,
                first,
                &marker_style(a),
                budget,
            )?;
            let drawn = markers
                .iter()
                .map(|m| (m.reference.clone(), m.pos))
                .collect();
            (markers, first, tags, None, drawn)
        }
    };
    rules.extend(applied.rules.iter().copied());
    rules.extend(p.frame.rules.iter().copied());
    let (mut eye, mut look, mut camera) =
        tl::camera(&p.frame, a.eye_height, a.heading, &a.aim, &drawn)?;
    // `--timeline-eye` (presentation): a fixed eye, looking at `--look-at`'s
    // point, else along the camera's direction.
    if let Some(e) = a.eye {
        look = match &a.aim {
            tl::Aim::Point(q) => *q,
            _ => std::array::from_fn(|i| e[i] + look[i] - eye[i]),
        };
        eye = e;
        camera = format!(
            "eye {:.1},{:.1},{:.1} look {:.1},{:.1},{:.1}: the caller's fixed eye (--timeline-eye, presentation)",
            eye[0], eye[1], eye[2], look[0], look[1], look[2]
        );
    }
    let mut overlay = tl::overlay(&p.timeline, &p.frame, &camera);
    overlay.push_str(&tl::report(
        &p.frame, applied, &shown, &left, &rules, first, &tags,
    ));
    if let Some(text) = cast_text {
        overlay.push_str(&text);
    }
    if let Some(line) = &c.walk_line {
        overlay.push_str(line);
        overlay.push('\n');
    }
    Ok(Drawn { eye, look, overlay })
}

/// What [`cast_scene`] built for the window's scripted play mode: the
/// cast's draws alone, converted, and one line on it.
#[cfg(feature = "script-event")]
pub struct CastScene {
    pub gpu: crate::scene::GpuScene,
    pub line: String,
    /// One line per actor drawn as a marker and per character drawn
    /// without its head: the reference and why (for the log).
    pub details: Vec<String>,
    /// With `--timeline-quiet-markers`: each actor drawn as a marker, its
    /// place and its display name read from the records at run time
    /// (through its base), for the status line's stand-in words
    /// (`crate::hud::standin_near`; presentation, the fortieth round).
    pub standins: Vec<([f64; 3], String)>,
    /// `--actor-clip-play-clock`: the cast's start clips and skinned
    /// meshes, posed again at every drawn frame (`crate::clip::CastPlay`).
    pub clips: Option<crate::clip::CastClips>,
    /// `--timeline-walk`: the walks of the actors drawn as characters, for
    /// the window to draw each frame (`crate::gpu`'s `walk_cast`).
    pub walks: Vec<DrawnWalk>,
}

/// A walk of the play window's cast ([`CastScene::walks`]): the walk and
/// the facing (placement rotation about the vertical axis) the cast gave
/// the actor at its place.
#[cfg(feature = "script-event")]
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnWalk {
    pub walk: CastWalk,
    pub heading: f32,
}

/// The run's actors of `cell` at `second` of the run's own `timeline`, for
/// the window's scripted play mode (`--play-run ... --timeline-cast`): the
/// frame's markers in the cell's space (`fo4_scene::timeline::markers`,
/// the readings of `a`), resolved as characters
/// (`fo4_scene::timeline::cast::resolve`), posed by the start clip
/// switches at the frame's second (`cast::start_poses`), skinned and drawn
/// without the cell's placed references, a marker for each actor the
/// build left out (`fo4_render::timeline::cast_markers`), lit by the
/// cell's light under the light switches as the cell's own draws are.
/// The same code path as a headless `--timeline --timeline-cast` frame,
/// with the run's timeline as it stands instead of a file and without the
/// changes `fo4_scene::timeline::apply` makes to the cell (the live world
/// makes them in the window). `stop` is asked between the build's steps
/// (the cell, the actors, their poses, the draw list): `true` gives
/// `None`, nothing built (the play data thread's cast giving way to a cell
/// load, a viewer policy). `kept`: the play data thread's assets
/// (`crate::load::KeptAssets`), started from when they were read the same
/// way and given back after (viewer policy); what is built is the same.
#[cfg(feature = "script-event")]
#[allow(clippy::too_many_arguments)]
pub fn cast_scene<'s>(
    sources: &'s crate::load::Sources,
    s: &crate::cli::Scene,
    a: &Args,
    cell: &fo4_plugin::FormKey,
    timeline: &Timeline,
    second: f64,
    stop: &dyn Fn() -> bool,
    kept: Option<&mut crate::load::KeptAssets<'s>>,
) -> AnyResult<Option<CastScene>> {
    let limits = &sources.manifest.limits;
    let budget = crate::load::scene_budget(s.scene_memory, limits);
    let mut loader = fo4_scene::Loader::new(
        &sources.store,
        &sources.vfs,
        &sources.manifest.language,
        s.level,
        &budget,
    );
    if s.clock.any() {
        loader.set_clock_switches(s.clock, &budget);
    }
    let mut kept = kept;
    if let Some(slot) = kept.as_deref_mut() {
        crate::load::take_kept(slot, &mut loader, &budget);
    }
    let built = cast_with(
        sources,
        s,
        a,
        cell,
        timeline,
        second,
        stop,
        &mut loader,
        &budget,
    );
    if let Some(slot) = kept {
        slot.assets = Some(std::mem::replace(
            &mut loader.assets,
            fo4_scene::Assets::with_policy(&sources.vfs, &budget, s.level),
        ));
    }
    built
}

/// `FO4_VIEW_HEAD_NOTES=FILE` (measurement only): per cast actor, its
/// head as the build reads it (how many parts, from the race or the actor,
/// their kinds, the head's state) or that it has none, and every note the
/// actor's reading left (a head refused by name: a part with no winning
/// record, conditions, no model, an unresolved path, the worn slots),
/// appended to FILE: cell, second, actor, base, head, notes.
#[cfg(feature = "script-event")]
fn head_notes(cell: &fo4_plugin::FormKey, second: f64, cast: &tl::cast::Cast) {
    let Some(path) = std::env::var_os("FO4_VIEW_HEAD_NOTES") else {
        return;
    };
    let text = head_notes_text(cell, second, cast);
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path);
    if let Err(e) = file.and_then(|mut f| f.write_all(text.as_bytes())) {
        eprintln!("play: FO4_VIEW_HEAD_NOTES: {e}");
    }
}

/// The lines [`head_notes`] writes.
#[cfg(feature = "script-event")]
fn head_notes_text(cell: &fo4_plugin::FormKey, second: f64, cast: &tl::cast::Cast) -> String {
    let mut text = String::new();
    for a in &cast.actors.actors {
        let head = match a.plan.as_ref().map(|p| p.head.as_ref()) {
            None => "no plan".to_string(),
            Some(None) => "no head".to_string(),
            Some(Some(h)) => {
                let kinds: Vec<String> = h
                    .parts
                    .iter()
                    .map(|p| p.kind.map_or("-".into(), |k| k.to_string()))
                    .collect();
                format!(
                    "{} parts from the {} (kinds {}), {}",
                    h.parts.len(),
                    if h.from_race { "race" } else { "actor" },
                    kinds.join(","),
                    if h.state.ready_at(fo4_scene::RuleLevel::Hypotheses) {
                        "ready"
                    } else {
                        "not ready"
                    }
                )
            }
        };
        text.push_str(&format!(
            "{}\t{second:.3}\t{}\t{}\t{head}\t{}\n",
            tl::key_text(cell),
            tl::key_text(&a.reference),
            a.base.as_ref().map_or("-".into(), tl::key_text),
            a.notes.join(" | ")
        ));
    }
    text
}

/// The cast log's census of faces: of the actors with a plan, those whose
/// head draws no face part (HDPT type 1: no head at all, or a head without
/// that part) and, of those, the ones wearing headgear (a worn armour's
/// slots hid their hair or head, `--actor-head-slots`), named.
#[cfg(feature = "script-event")]
fn face_census(actors: &[fo4_scene::actor::Actor]) -> String {
    const FACE: u32 = 1;
    let rows: Vec<FaceRow> = actors
        .iter()
        .filter_map(|a| {
            let plan = a.plan.as_ref()?;
            Some(FaceRow {
                key: tl::key_text(&a.reference),
                // Actors whose race lists no head (creatures) have no head
                // notes.
                headed: plan.head.is_some() || a.notes.iter().any(|n| n.starts_with("head:")),
                face: plan
                    .head
                    .as_ref()
                    .is_some_and(|h| h.parts.iter().any(|p| p.kind == Some(FACE))),
                headgear: a.notes.iter().any(|n| n.contains("worn armour slots")),
            })
        })
        .collect();
    face_census_line(&rows)
}

/// One actor of [`face_census`].
#[cfg(feature = "script-event")]
struct FaceRow {
    key: String,
    headed: bool,
    face: bool,
    headgear: bool,
}

/// The line [`face_census`] writes.
#[cfg(feature = "script-event")]
fn face_census_line(rows: &[FaceRow]) -> String {
    let headed: Vec<&FaceRow> = rows.iter().filter(|r| r.headed).collect();
    let faceless: Vec<&&FaceRow> = headed.iter().filter(|r| !r.face).collect();
    let capped: Vec<&str> = faceless
        .iter()
        .filter(|r| r.headgear)
        .map(|r| r.key.as_str())
        .collect();
    format!(
        "faces: {} actors with a head; {} draw no face part; {} of them wear headgear{}",
        headed.len(),
        faceless.len(),
        capped.len(),
        if capped.is_empty() {
            String::new()
        } else {
            format!(" ({})", capped.join(", "))
        }
    )
}

/// The `items` whose key (`key`) is not one of the `named` platforms
/// (keys compared normalised), and how many were left out: the play
/// cast's placements the platforms' drawing draws (`--draw-platforms`).
#[cfg_attr(not(feature = "script-event"), allow(dead_code))]
pub fn left_to_platforms<T>(
    items: Vec<T>,
    key: impl Fn(&T) -> &fo4_plugin::FormKey,
    named: &[fo4_plugin::FormKey],
) -> (Vec<T>, usize) {
    let named: Vec<fo4_plugin::FormKey> = named.iter().map(tl::norm).collect();
    let before = items.len();
    let kept: Vec<T> = items
        .into_iter()
        .filter(|i| !named.contains(&tl::norm(key(i))))
        .collect();
    let left = before - kept.len();
    (kept, left)
}

/// [`cast_scene`] with its loader.
#[cfg(feature = "script-event")]
#[allow(clippy::too_many_arguments)]
fn cast_with(
    sources: &crate::load::Sources,
    s: &crate::cli::Scene,
    a: &Args,
    cell: &fo4_plugin::FormKey,
    timeline: &Timeline,
    second: f64,
    stop: &dyn Fn() -> bool,
    loader: &mut fo4_scene::Loader<'_>,
    budget: &fo4_core::Budget,
) -> AnyResult<Option<CastScene>> {
    let started = std::time::Instant::now();
    let mut steps = crate::load::Steps::new();
    let limits = &sources.manifest.limits;
    let scope = budget.child();
    let mut scene = loader.cell(cell, &scope)?;
    scope.commit(budget)?;
    steps.mark("cell");
    if stop() {
        return Ok(None);
    }
    let frame = timeline.at_with(
        second,
        tl::Readings {
            nowait: a.nowait,
            child_flag_agrees: a.child_flag_agrees,
            dead: a.dead,
            sit_marker: a.sit_marker,
        },
    );
    let prepared = Prepared {
        timeline: Timeline::default(),
        frame,
    };
    let Cast {
        markers,
        cast,
        walks,
        walk_line,
    } = cast_walking(
        &prepared, timeline, a, &scene, loader, s.level, true, budget,
    )?;
    let mut cast = cast.ok_or("PlayCast: no cast")?;
    head_notes(cell, second, &cast);
    steps.mark("actors");
    if stop() {
        return Ok(None);
    }
    // `--actor-clip-play-clock` (`char_graph_clip_play_clock_v1`): each
    // pose's clip kept to be sampled again at every drawn frame.
    let mut kept_clips = Vec::new();
    let poses = if a.pose.any() {
        let (p, k) = tl::cast::start_poses_kept(
            &mut cast,
            loader,
            &sources.vfs,
            &a.pose,
            prepared.frame.second,
            s.level,
            limits,
            budget,
        )?;
        if a.clip_play_clock {
            kept_clips = k;
        }
        Some(p)
    } else {
        None
    };
    steps.mark("poses");
    if stop() {
        return Ok(None);
    }
    // The cell's light, before its references leave the build.
    let light =
        fo4_scene::light::frame(&sources.store, &scene, s.light, s.light_assumptions, budget)?;
    // --skinned-models-own-nodes: every placement of the cell refused for
    // its skinned shapes, one more actor on its model's own nodes, after
    // the run's hides and shows at the second (as the load's timeline
    // path applies them first).
    if a.skinned_models {
        tl::apply(&mut scene, loader, &prepared.frame, s.level, budget)?;
        // `--play-door-skin-posed` (`play_door_skin_posed_v1`): the doors
        // the held doors' drawing takes as named platforms draw their
        // skinned shapes with the load, posed by their sequence named
        // Open; the cast leaves them out.
        if s.drawing.held_door_skins {
            let before = scene.instances.len();
            let mut kept = Vec::new();
            for i in std::mem::take(&mut scene.instances) {
                if !fo4_scene::platform::door_drawn_as_held(&i, budget)? {
                    kept.push(i);
                }
            }
            scene.instances = kept;
            println!(
                "play: cast: {} doors left to the held doors' drawing (play_door_skin_posed_v1)",
                before - scene.instances.len()
            );
        }
        // `--draw-platforms`: the named platforms the cell's load draws,
        // their skinned shapes following their parts
        // (`play_platform_skin_follows_parts_v1`), are left to that
        // drawing; added here they were drawn a second time at their
        // stored place (the lift disk's underside over the eye on the ride
        // down, the sixty-second round).
        if s.drawing.platforms && !s.play_platforms.is_empty() {
            let (kept, left) = left_to_platforms(
                std::mem::take(&mut scene.instances),
                |i| &i.reference.key,
                &s.play_platforms,
            );
            scene.instances = kept;
            println!("play: cast: {left} named platforms left to the platforms' drawing");
        }
        tl::ride::add_skinned_with(
            &mut cast,
            loader,
            &scene,
            s.level,
            a.ragdoll_left_out,
            budget,
        )?;
    }
    let options = fo4_render::draw::BuildOptions {
        time: s.time,
        clock: s.clock,
        vertex_normals: s.light.vertex_normals,
        chains: false,
        soft_effects: s.drawing.soft_effects,
        effect_environment_left_out: s.drawing.effect_environment_left_out,
        refraction_left_out: s.drawing.refraction_left_out,
        ..crate::load::build_options(s.textures, s.level)
    };
    let placed = std::mem::take(&mut scene.instances);
    let mut posed_meshes = Vec::new();
    let built = match poses {
        Some(p) => fo4_render::draw::build_with_posed_actors(
            &scene,
            &cast.actors,
            p,
            loader,
            limits,
            options,
            budget,
        )
        .map(|x| {
            posed_meshes = x.1;
            x.0
        }),
        None => fo4_render::draw::build_with_actors(
            &scene,
            &cast.actors,
            loader,
            limits,
            options,
            budget,
        ),
    };
    scene.instances = placed;
    let mut build = built?;
    // FO4_VIEW_OMITTED=FILE (measurement only): the cast's omissions too.
    crate::load::omitted_lines(&scene, &build);
    crate::load::blended_lines(&scene, &build);
    // What the cast draws is drawn: the prompt's "(not drawn)" follows it.
    crate::load::note_drawn(&build);
    steps.mark("draw list");
    if stop() {
        return Ok(None);
    }
    let lit_until = build.list.draws.len();
    let d = fo4_render::timeline::cast_markers_styled(
        &mut build,
        &cast,
        s.level,
        &marker_style(a),
        budget,
    )?;
    let lit = light.as_ref().map(|_| {
        let effects: std::collections::BTreeSet<usize> =
            build.effect_draws.iter().copied().collect();
        (0..build.list.draws.len())
            .map(|i| i < lit_until && !effects.contains(&i))
            .collect::<Vec<bool>>()
    });
    let render = fo4_render::RenderOptions {
        backface_cull: s.backface_cull,
        ..fo4_render::RenderOptions::REFERENCE
    };
    let mut gpu =
        crate::scene::convert_lit(&mut build.list, &render, light.as_ref().zip(lit.as_deref()))?;
    // Each drawn actor's tag and place (`--draw-cast-on-platforms` stands
    // them on the platforms, `FO4_VIEW_PLAY_WATCH` writes them).
    gpu.cast_ride = s.drawing.cast_on_platforms;
    gpu.cast_keep = s.drawing.cast_keeps_part;
    gpu.cast_clear = s.drawing.cast_keeps_clear;
    gpu.cast_walk_ground = s.drawing.cast_walk_ground;
    gpu.cast_space = Some(tl::scene_space(loader.plugins, &scene));
    {
        let tagged = d
            .characters
            .iter()
            .map(|(k, t)| (*k, *t))
            .chain(d.fallback.iter().map(|(k, t, _)| (*k, *t)));
        let places: Vec<crate::scene::CastPlace> = tagged
            .filter_map(|(k, tag)| {
                let m = cast.markers.get(k)?;
                Some(crate::scene::CastPlace {
                    tag,
                    reference: m.reference.clone(),
                    place: m.pos,
                    // Only read with `--draw-cast-keeps-clear`.
                    body: if gpu.cast_clear {
                        crate::scene::cast_body(&gpu, tag, m.pos)
                    } else {
                        crate::scene::CastBody::default()
                    },
                    settle: s.drawing.cast_settles
                        && crate::scene::settles_from(
                            &m.source,
                            m.pose == fo4_scene::timeline::Pose::Standing,
                        ),
                })
            })
            .collect();
        gpu.cast_places = places;
    }
    steps.mark("markers and convert");
    let line = format!(
        "{} actors of the run in the cell's space at {second:.3} s ({} left out), {} drawn as characters ({} posed by their start clip), {} as markers; {} GPU instances; built in {:.2} s ({})",
        cast.actors.actors.len(),
        markers.1.len(),
        d.characters.len(),
        cast.posed,
        d.fallback.len(),
        gpu.instances.len(),
        started.elapsed().as_secs_f64(),
        steps.line()
    );
    let key = |k: usize| {
        cast.markers
            .get(k)
            .map(|m| tl::key_text(&m.reference))
            .unwrap_or_default()
    };
    let mut details: Vec<String> = d
        .fallback
        .iter()
        .map(|(k, _, why)| format!("marker {}: {why}", key(*k)))
        .collect();
    details.extend(
        d.heads
            .iter()
            .map(|(k, why)| format!("head left out {}: {why}", key(*k))),
    );
    details.push(face_census(&cast.actors.actors));
    // The stand-ins' names, read now (string tables loaded once here).
    let standins = if a.quiet_markers && !d.fallback.is_empty() {
        let b = &budget;
        let mut texts = fo4_play::state::Texts::new(&sources.vfs, &sources.manifest.language, b);
        d.fallback
            .iter()
            .filter_map(|(k, _, _)| {
                let m = cast.markers.get(*k)?;
                let base = fo4_vm::bind::base_of(&sources.store, &m.reference, b)
                    .ok()
                    .flatten();
                let name = base
                    .as_ref()
                    .and_then(|x| texts.display_name(&sources.store, x))
                    .or_else(|| texts.display_name(&sources.store, &m.reference))?;
                Some((m.pos, name))
            })
            .collect()
    } else {
        Vec::new()
    };
    // `--timeline-walk`: the walks of the actors drawn, each with the facing
    // the cast gave it at its place (a marker standing in for an actor is
    // drawn unturned: 0).
    let mut drawn_walks = Vec::new();
    if let Some(line) = walk_line {
        let of = |k: &usize, w: &CastWalk| {
            cast.markers
                .get(*k)
                .is_some_and(|m| tl::norm(&m.reference) == w.reference)
        };
        let mut characters = 0;
        for w in walks {
            let character = d.characters.iter().map(|(k, _)| *k).find(|k| of(k, &w));
            let heading = match character {
                Some(i) => cast
                    .actors
                    .actors
                    .get(i)
                    .and_then(|x| x.transform)
                    .map(|t| t[5]),
                None => d.fallback.iter().any(|(k, _, _)| of(k, &w)).then_some(0.0),
            };
            if let Some(heading) = heading {
                characters += usize::from(character.is_some());
                drawn_walks.push(DrawnWalk { walk: w, heading });
            }
        }
        details.push(format!(
            "{line}; drawn walking: {} ({characters} characters, {} markers)",
            drawn_walks.len(),
            drawn_walks.len() - characters
        ));
    }
    let skinned = tl::ride::report_skinned(&cast, &d.extras);
    if !skinned.is_empty() {
        details.push(skinned.trim_end().replace('\n', "; "));
    }
    // `--actor-effect-stored`: what it settled (drawn or not).
    if cast.effect_stored.0 > 0 {
        details.push(format!(
            "{} actors with {} effect-shader float controllers not run, drawn as stored ({})",
            cast.effect_stored.0,
            cast.effect_stored.1,
            fo4_scene::hypotheses::ACTOR_EFFECT_STORED
        ));
    }
    let clips = (!kept_clips.is_empty()).then(|| {
        use fo4_scene::actor::pose::MissingBones;
        crate::clip::CastClips {
            second,
            poses: kept_clips,
            meshes: posed_meshes,
            missing: match (a.missing_bones_at_bind, a.missing_bones_nearest) {
                (false, _) => MissingBones::Fail,
                (true, false) => MissingBones::Identity,
                (true, true) => MissingBones::Nearest,
            },
        }
    });
    if let Some(c) = &clips {
        details.push(c.line());
    }
    Ok(Some(CastScene {
        gpu,
        line,
        details,
        standins,
        clips,
        walks: drawn_walks,
    }))
}

#[cfg(all(test, feature = "script-event"))]
mod tests {
    /// A headless frame's walk (round 61): an actor whose move to (300, 0)
    /// at 10 s walks a made-up way of 300 units at 100 a second stands at
    /// (200, 0) at 12 s, facing along +X; at 14 s it has arrived and stands
    /// at its place as the run puts it; another actor is untouched.
    #[test]
    fn a_frame_stands_a_walking_actor_on_its_way() {
        use fo4_scene::timeline as tl;
        let key = |id| fo4_plugin::FormKey {
            plugin: "made.esm".into(),
            object_id: id,
        };
        let marker = |id, pos| tl::Marker {
            reference: key(id),
            pos,
            source: "made up".into(),
            pose: tl::Pose::Standing,
            walking: None,
            stride: None,
        };
        let walk = super::CastWalk {
            reference: key(1),
            place: [300.0, 0.0, 0.0],
            walk: tl::walk::Walk::new(10.0, vec![[0.0, 0.0, 0.0], [300.0, 0.0, 0.0]], 100.0)
                .unwrap(),
            faces_way: true,
        };
        let mut ms = vec![marker(1, [300.0, 0.0, 0.0]), marker(2, [5.0, 5.0, 0.0])];
        assert_eq!(
            super::walk_markers(&mut ms, std::slice::from_ref(&walk), 12.0),
            1
        );
        assert_eq!(ms[0].pos, [200.0, 0.0, 0.0]);
        let h = ms[0].walking.unwrap();
        assert!((h - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        // The walk's seconds go with it for the walking clip
        // (`char_graph_walk_state_by_motion_v1`): from 10 s, 3 s long.
        let st = ms[0].stride.unwrap();
        assert_eq!((st.start, st.end, st.speed), (10.0, 13.0, 100.0));
        assert_eq!(ms[1].pos, [5.0, 5.0, 0.0]);
        assert!(ms[1].stride.is_none());
        // The play window marks the walker at its place (the window moves
        // it each frame), the others not.
        let mut window = vec![marker(1, [300.0, 0.0, 0.0]), marker(2, [5.0, 5.0, 0.0])];
        assert_eq!(
            super::stride_markers(&mut window, std::slice::from_ref(&walk)),
            1
        );
        assert_eq!(window[0].pos, [300.0, 0.0, 0.0]);
        assert_eq!(window[0].stride.map(|s| s.start), Some(10.0));
        assert!(window[1].stride.is_none());
        let mut later = vec![marker(1, [300.0, 0.0, 0.0])];
        assert_eq!(super::walk_markers(&mut later, &[walk], 14.0), 0);
        assert_eq!(later[0].pos, [300.0, 0.0, 0.0]);
        assert_eq!(later[0].walking, None);
        assert!(later[0].stride.is_none());
    }

    /// The play cast leaves the named platforms to the platforms' drawing
    /// (round 62: the cast drew a platform's skinned shapes a second time
    /// at its stored place while the drawing moved them with its parts):
    /// keys compared whatever the plugin name's case; others kept in order.
    #[test]
    fn the_play_cast_leaves_the_named_platforms_to_their_drawing() {
        let key = |plugin: &str, id| fo4_plugin::FormKey {
            plugin: plugin.into(),
            object_id: id,
        };
        let items = vec![
            (key("made.esm", 1), "a"),
            (key("Made.ESM", 2), "platform"),
            (key("made.esm", 3), "b"),
            (key("other.esm", 2), "same id, other plugin"),
        ];
        let (kept, left) =
            super::left_to_platforms(items, |i| &i.0, &[key("made.esm", 2), key("made.esm", 9)]);
        assert_eq!(left, 1);
        assert_eq!(
            kept.iter().map(|i| i.1).collect::<Vec<_>>(),
            ["a", "b", "same id, other plugin"]
        );
        let (all, none) = super::left_to_platforms(vec![(key("made.esm", 1), "a")], |i| &i.0, &[]);
        assert_eq!((all.len(), none), (1, 0));
    }

    /// The face census counts headed actors without a face part and names
    /// those of them wearing headgear; creatures (no head) are not counted.
    #[test]
    fn the_face_census_names_the_capped_actors_without_a_face() {
        let row = |key: &str, headed, face, headgear| super::FaceRow {
            key: key.into(),
            headed,
            face,
            headgear,
        };
        let line = super::face_census_line(&[
            row("a", true, true, true),
            row("b", true, false, true),
            row("c", true, false, false),
            row("d", false, false, false),
        ]);
        assert_eq!(
            line,
            "faces: 3 actors with a head; 2 draw no face part; 1 of them wear headgear (b)"
        );
        assert!(super::face_census_line(&[]).ends_with("0 of them wear headgear"));
    }

    use fo4_render::fixture::{actor_room, Placed, ACTOR_BASE};
    use fo4_scene::timeline::{Event, Spot, Timeline, What};

    /// The window's scripted play cast (`--play-run ... --timeline-cast`):
    /// the run's actors of a cell at a second of its timeline, drawn alone
    /// (the cell's placed references left out), a marker for the actor
    /// whose base is missing; no actor the timeline does not place.
    #[test]
    fn the_play_cast_draws_the_runs_actors_of_the_cell_alone() {
        let temp = fo4_core::TestDir::new("view-play-cast");
        let root = temp.join("Data");
        let m = actor_room(
            &root,
            &[
                Placed {
                    id: 0x900,
                    base: ACTOR_BASE,
                    data: [0., 0., 0., 0., 0., std::f32::consts::FRAC_PI_2],
                    scale: Some(30.),
                },
                Placed {
                    id: 0x901,
                    base: 0x8ff,
                    data: [150., 100., 0., 0., 0., 0.],
                    scale: None,
                },
            ],
            &[],
        );
        let b = fo4_core::Budget::new(256 << 20);
        let store = fo4_plugin::typed::Store::open(&m, &b).unwrap();
        let vfs = fo4_vfs::Vfs::mount(&m, &b).unwrap();
        let sources = crate::load::Sources {
            manifest: m,
            store: std::sync::Arc::new(store),
            vfs: std::sync::Arc::new(vfs),
        };
        let line = "m d C --under-hypotheses --walk --eye 0,0,0 --look 1,0,0 --play-run s --play-out o --play-input i --timeline-cast";
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        let crate::cli::Command::Window { scene, .. } = crate::cli::parse(&args).unwrap() else {
            panic!()
        };
        let a = scene.play_cast.clone().unwrap();
        let key = |id: u32| fo4_plugin::FormKey {
            plugin: "base.esm".into(),
            object_id: id,
        };
        let room = key(0x800);
        let actor = |t: f64, id: u32, pos: [f64; 3]| Event {
            t,
            what: What::Actor {
                reference: key(id),
                at: Spot::At {
                    space: room.clone(),
                    pos,
                },
                source: "test".into(),
            },
        };
        let timeline = Timeline {
            events: vec![
                actor(0., 0x900, [0., 0., 0.]),
                actor(0., 0x901, [150., 100., 0.]),
                actor(1., 0x900, [0., 100., 0.]),
            ],
            ..Timeline::default()
        };
        let c = super::cast_scene(&sources, &scene, &a, &room, &timeline, 5., &|| false, None)
            .unwrap()
            .unwrap();
        assert!(
            c.line.starts_with("2 actors of the run in the cell's space at 5.000 s (0 left out), 1 drawn as characters (0 posed by their start clip), 1 as markers"),
            "{}",
            c.line
        );
        assert!(!c.gpu.instances.is_empty());
        // No actor placed by the timeline: nothing drawn.
        let none = super::cast_scene(
            &sources,
            &scene,
            &a,
            &room,
            &Timeline::default(),
            5.,
            &|| false,
            None,
        )
        .unwrap()
        .unwrap();
        assert!(none.gpu.instances.is_empty(), "{}", none.line);
        // A cell load asked while the cast is built: it gives way after
        // its first step, nothing built.
        let asks = std::cell::Cell::new(0);
        let stop = || {
            asks.set(asks.get() + 1);
            true
        };
        let gave_way = super::cast_scene(&sources, &scene, &a, &room, &timeline, 5., &stop, None);
        assert!(gave_way.unwrap().is_none());
        assert_eq!(asks.get(), 1);
    }
}
