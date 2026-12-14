# Where to pick up

This page is the hand-over point. Everything on `main` builds and passes its tests; anyone (a person or an
agent) can continue from here. Read `AGENTS.md` first: it holds the rules of evidence and the clean-room rules.

State on 2026-11-29 (vault, cast, light, home, character graph, fight, live window, museum, live world, run library, seen, past-the-museum, faces, third-fight, poses, town-chain, layers, wire, rotate, exit, window, looks, moving, drawn, hands, person, way-out, gate, deck, early, board, gate-box, gate-frame, door-shut, draw-gate, corridor-fall, ninth-session, fourteenth-session, fifteenth-session, sixteenth-session, seventeenth-session, thirty-fifth-session, thirty-sixth-session, thirty-seventh-session and thirty-eighth-session steps). Nothing below has been checked against the running game: every behaviour is a pending
rule in `spec/hypotheses.tsv`, off by default.

Since 2026-12-05 that sentence no longer covers everything. The registry marks 93 rules `supported` on 2026-12-12:
ten older ones (models, editor markers, asset paths, the rotation convention) and 83 measured in the running
game on Windows since 2026-12-05, whose results the measuring repository publishes (`patodois/osp-f4se-measure`)
and whose rows of `spec/hypotheses.tsv` cite the result file (from IT1 on with its hash). 9 more read in those
runs are `observed`: their model was written after the data, so they wait for a confirmation run with the model
fixed beforehand and the code treats them as pending. 12 were `observed` on the morning of 2026-12-12; CF1, the
first confirmation run (predictions hashed before it), brought back C1's parent locations, rank -2 and base
keywords, AV1's relative level 0 and DM1's energy reading, and confirmed the floor of relative levels. It also
refuted 359's own reading (`cond_fn_359_location_v1`, the cell's XLCN as the current location): in one of its two
places the current location was the cell location's parent. No replacement is registered: a model of the current
location (where the game takes it from) needs its own measurement before any rule is written; until then
function 359 stays undetermined under `--measured`. CF2, the second confirmation run, brought back AM1's one draw of
ammunition a unit given directly and its first-gave reading of a maximum count, and refuted IT1's sums of a container
never opened as written (`inventory_unopened_container_sums_it1_v1`): 5 of 19 such containers differed from the
record's sums, in weight alone or in weight and value. No replacement is registered: what the game counts in a
container never opened needs its own measurement before any rule is written. CF3, the third, confirmed M1's walk and
run speeds in four keys (92.55 and 372.98, the player's default movement-type words), the eye 120.48594 above the
root and the frustum's 15 and 12000; under `--measured` the play mode's walker takes the three values, the default
keeps its placeholders. Its
measured part is `observed` only: a fall from rest at 1248.6 units/s^2 (standard error 94.7; not told apart from
1122.6, far from the placeholder 686.6, which stays), a standing jump's top at about 82 with no gravity from it, the
diagonal at one key's speed, sneaking at 205 and 90, the start of a hold. CF4, the fourth, brought back DM1's
dead-at-start flag (7 of 7 new actors) and EF1's addiction odds (6 new items, magnitudes 15 to 50), which
`--measured` now turns on (79 rules, 72 switches). Its first measurements are `observed` only, no switch: the
current location after a console load is the cell's location, or its parent where the parent holds a world location
radius, none without a location (`world_current_location_radius_parent_cf4_v1`; the parent case is CF1's read
again, so the radius is not yet tested); a persistent container with leveled lists read where it stands lists
nothing and reads its fixed sums less its list units (`inventory_unopened_container_units_off_cf4_v1`); in a cell
the run loaded it reads drawn contents (`inventory_loaded_container_listing_sums_cf4_v1`, written after the data).
CF5, the fifth (2026-12-13), confirmed both container readings (16 containers read where they stand, 8 of them vendor
chests, 4 with a fixed part above 0; 20 in loaded cells), the diagonal at one key's speed in the three other key
pairs and sneaking at 205 and 90 in the four keys with the eye at 80.48597: all four `supported`, none with a switch
of the run. It refuted `world_current_location_radius_parent_cf4_v1`: the one new cell whose location's parent holds
a radius read its own location. The only reading of the record features that fits CF4 and CF5 (the parent when the
location holds no LCSR and its parent a radius) is `observed`
(`world_current_location_parent_radius_no_lcsr_cf5_v1`), no switch.
CF6, the sixth (2026-12-13), judged the perk rank rule PK1 had left open: a perk with one entry per rank applies
only the current rank's entry, the first rank's included (7 of 7 points, ranks 1 to 5 and two console gives), so
`perk_entry_rank_v1` is `supported` and `--measured` turns `--perk-entry-rank` on (80 rules, 73 switches); the
switch's code had applied a ranked perk's first-rank entries at every rank and now follows the reading fixed before
the run. One RemovePerk takes the whole perk (`perk_remove_one_takes_all_cf6_v1`) and a never-opened container's
totals stay the same within a run (`inventory_container_draw_kept_in_run_cf6_v1`): both `observed`, no switch. Its
other three container readings were inconclusive (the placed copies' form IDs were not parsed by the pinned
analysis); CF7 judged them at new bases.
CF7, the seventh (2026-12-13), judged them for the first time at five new bases: one draw per placed copy of a
templated base (8, 5 and 7 distinct totals among 8 copies) and a plain base's copies at the record's sums (8 of 8), both
`observed`, no switch; the listing fixed by the record is refuted (`inventory_container_listing_fixed_cf6_v1`): copies
of bases whose weapons have an ammunition list also list one draw of each list, as AM1's supported
`inventory_weapon_ammo_direct_one_draw_am1_v1` says, but the one base whose record already holds that ammunition added
none in 8 of 8 copies (reported, not judged; a run that judges it is next).
CF7's part A confirmed eight of the interpreter's pending rules at new points: the initial-disabled flag (24 of 24),
the enable-parent chain at the start with bit 0 (29 of 29 children, 22 telling the chain from their own flag), a
global's stored value (32 of 32) and a placed reference's stored position through GetPositionX, Y and Z (72 of 72):
all `supported`, no switch of the preset (`--placed-positions` and `--position-natives` stay the caller's: they also
answer the facing, GetDistance and GetAngleZ, not read). The scene's enable chains that need only those rules are now
ready at the measured level. `xesp_child_own_flag_ignored_v1` stayed pending after CF7 (no child carrying its own flag
read); CF9 read 9 such children on their chain and moved it to `supported`, with the toggle propagation and a global
set at run time (`--global-values`, on through `--cond-fn-74`'s need; the preset answers with it since the owner's word).
Both stand against the engine's start rule, which draws a container's lists the first time the run asks
(`inventory_start_records_v1`, `inventory_unopened_container_counts_v1`), and against `world_location_native_v1`
(undetermined without XLCN, the cell's own location where the game gave the parent); those stay pending, their code
unchanged. The step notes below predate that:
where they call C1's current place, DM1's dead flag, EF1's continuous conditions and addiction odds `supported` or
on under `--measured`, read `observed`, and off (or held) under `--measured`; where they call IT1's never-opened
sums measured, read refuted. `--measured` turns on the supported rules that
have a switch (spec/play.md, The measured preset). Some supported rules were written after a run showed the rule set
beforehand to be wrong (the registry's reason says `corrected`, or names a value that was only noted): they
describe what was read at the points read and still want a run that sets them beforehand. Every other behaviour
below is a pending rule.

## Script VM and quests (`crates/fo4-vm`)

The forced opening (`quest_run`, record in `spec/quest-run-opening.txt`) reaches 87 of 104 stages: the
prewar quest ends. The vault step carried the forced run through the postwar vault (`spec/quest-run-vault.txt`);
the home step walks it (`spec/quest-run-home.txt`); the fight step carries it through the first fight and on to
the town (`spec/quest-run-fight.txt`); the museum step walks the museum in the order its data forces and on
through the second fight and the leader's conversation (record in `spec/quest-run-museum.txt`, every stage of the
three quests mapped in `spec/quest-run-vault-stages.txt`). The order comes from `walk_order_census`
(`spec/walk-order-census.txt`, `fo4_vm::walk_order`): over the museum's navigation mesh, with the doors that
store a lock record closed, the leader's inner door alone shuts the stage 78, 86 and 88 triggers from the front
door; only the scene that stage 85 starts unlocks it, and 78's trigger is off from 85, so 78 can be set only by
arriving through the back door, whose outer side no navigation mesh reaches (a labelled variant). The fight
itself is still not modelled: the caller assumes the seven raiders' deaths, and five new readings behind their
own switches carry the run on (a property on an object without an instance of its script, globals the run
sets, locks the run holds and the caller's unlock with its event, a scene's response actions). The next main
quest reached 34 of its 54 stages there (before 29). The step past the museum (record in
`spec/quest-run-onward.txt`, census `spec/quest-run-onward-census.txt`) takes the museum's four stops in order,
each behind its own switch: the terminal's first item runs its fragment and its lock change raises the gate's
event (95, 100), the core the caller puts into the power armour reaches the alias whose init handler named it
(105), the two activations pass on the player's perk list and the caller's strength (110, 115), and the
leader's faction answer from his base record lets stage 90's fragment finish, so the walk out onto the roof and
along the street sets the museum quest's 75, 76 and 77 and the creature's death 79: the next main quest reaches
**40 of 54** (adds 95, 105, 110, 115, 120, 123), the robot's postwar dialogue quest 10 of 16, the vault dialogue
quest 10 of 18 and the opening 87, unchanged. The earlier recorded runs with `--auto-state-inherited` set the
same stages at the same seconds. The caller still gives the walk's waypoints, the ride up the elevator, the
conversations with the robot and their lines, the player's choices, the speech check's condition, the robot's
food event, the player's own events, the fights' events, the inner door's activation, the terminal's item (or
the gate's unlock), the core put into the power armour, the two activations, the player's strength and the walk
off the meshes from the balcony to the roof and down to the street. The third fight's step (record in
`spec/quest-run-third.txt`, census `spec/quest-run-third-census.txt`, `spec/vm.md`, The third fight): behind
their own switches a created alias holds a run-only reference (`--alias-created-refs`) and a borrowed alias what
the other quest's alias holds when read (`--alias-external`), the caller's deaths name an alias
(`EDITOR_ID#ALIAS`), and a line's begin and end reach the line's own scripts (`--line-script-events`); with the
five raiders' deaths, the caller's entry into the lobby trigger (whose stage 135 fragment starts the scene no
scan had named a starter for) and the caller's conversation with the town's leader, the next main quest reaches
**47 of 54** (adds 122, 125, 127, 128, 130, 135, 150). The town chain's step
(record in `spec/quest-run-chain.txt`, census `spec/quest-run-chain-census.txt`,
`spec/vm.md`, The town chain): the town chain's first quest's winning record
is an add-on override with record flag bit 0x4000 carrying only its script,
read from the occurrence before it (`--quest-partial-previous`); the caller's
musket pickup raises the container change (`--container-change-events`, 62);
the caller's leaving the museum's location raises the location change
(`--location-change-events`) and `IsChild` answers from the locations'
parents (`--location-parents`), so the town dialogue quest's 200 sets the next
main quest's 200: **49 of 54** (adds 62, 200). 140 is set only by other
quests' stage 0 and 1 fragments nothing reachable sets; 75 and 1000 have no
setter in the data; the timer budget per timer (`--timers-per-timer`) moves
no stage.
What is left:

1. After 200: 140 is set only by the town chain's first quest's stage 1 (nothing sets it) and the second town
   quest's stage 0 (set only by other quests' stage 0 fragments, back to the end game): nothing the run reaches
   sets it; 78 behind the locked inner door; 75 and 1000 no setter (1000 carries stage flag 0x04, read by prior
   knowledge as a stage set at shutdown, which no reading applies); the robot's 275 is the only line of a
   companion topic whose one scene nothing in the data starts. The town chain's first quest runs from 20 (with
   `--quest-partial-previous`); its next stages wait on its actors' location changes and the settlement's
   workshop events. The created reference's place (`ALCA`) and level (`ALCL`) are not read, and the borrowed
   alias is a live link against the knowledge that such fills are made at the quest's start. The run's default
   for a stage no record holds is unchanged (`quest_set_stage_absent_open_v1`: 2,312 constant setters still
   name one with the partial reading on).
2. The robot's 250: a fourth conversation after the next main quest's 55, back at its home (the run does not
   walk back); the follower lines' group also asks condition function 566, which the run does not answer: its
   5,986 conditions compare with 1 or 0 a first parameter that is zero, a small number or a record of 17 types,
   and nothing in the data says what is compared (`spec/quest-run-third-census.txt`, section 4; a labelled
   variant assuming both from the town sets 250: `spec/quest-run-museum.txt`, section 7).
3. The fights themselves: nothing aims, loses health or decides to attack; no active magic effect receives an
   event; `GetDeadCount` and health natives are not answered.
4. The walk is checked against the census by hand (a script in the step's notes): the run itself does not stop
   a track at a locked door, and `track_plan` does not avoid doors or triggers; a planner that avoids the
   volumes the census closes would let the walk come from the data.
5. The elevator ride (`spec/play.md`, The elevator ride): the play mode moves the collision of the
   references the caller names as the sequences the run's graph starts move their nodes (translations only);
   the outside descent leaves the walker 1,626 units below the shaft's door, which the end-door reading takes
   (the caller's recorded track rode only to the door's height); past the interior elevator the floor comes
   from the entrance room the caller names as a still reference (its collision is refused as the cell is
   built), and at 581.8 s the walker drops into the pit under the gear door, whose collision is refused the
   same way. Layers step (`spec/collision-placement.md`, Blockers off the collision chain;
   `spec/collision-ready-census.txt`): behind `readiness::Switches` (off by default) the cell build admits a
   refused collision whose model blockers lie off the blocks its bodies read
   (`collision_model_blockers_off_chain_v1`: the entrance room's floor among 12) and a reference's unread
   alpha (`refr_xalp_collision_unchanged_v1`: two pieces of the vault corridor's floor among 3); the gear
   door's data says closed at load and open after its load event (its script plays the graph event whose
   state plays a sequence that holds the open pose, `nif_sequence_interpolator_held_pose_v1`). With both
   switches and the door in that pose, `ride_check`'s walker follows the recorded walk's targets from 520.67 s
   to 700 s. A local probe of the requested `fo4-play` change (never versioned: its walking world with both
   switches on, its elevator reading following held translations, the gear door named with
   `--play-elevator`, the run with `--load-on-arrival`) matches the recorded run's **232 of 232 stages to
   700 s** in the same order (before: 222 of 232); without the door's load event 221 of 232, the switches
   alone 222 of 232. Wire step (`spec/play.md`, Past the gear door, out of the pod and back to it): those changes
   are `fo4-play` switches (`--play-collision-off-chain`, `--play-collision-reference-alpha`,
   `--play-elevator-held-pose`; the gear door named and `--load-on-arrival` in the opening's arguments): the
   headless walk matches **232 of 232 stages to 700 s** byte for byte with the probe. Past 700 s, with
   `--play-player-moveto` and `--play-player-sits` (the walker goes where the run's `MoveTo` and its sit in
   the pod of the postwar vault put the player) and the postwar gear door named, the walk out of the pod along
   the recorded track matches **262 of 262 stages to 930 s**. It stops at 929.1 s at the open postwar gear
   door: its walkway stands about 50 units above the floor on the console's side, more than the walker's
   step, because the parts' open-pose rotations are not applied (translations only). Rotate step
   (`spec/walk.md`, Platforms that turn): the turns are constant XYZ rotation keys of the held-pose sequences
   (the ramp 7.25 degrees about its hinge), which no translation reading takes; `nif_sequence_chain_pose_v1`
   (`fo4_scene::sequence::chain_pose`) poses a body's chain with every channel and
   `walk_platform_rigid_motion_v1` (`fo4_walk::Motion`, `World::copy_sources_moved`, `platform::RigidRide`)
   moves and rides a piece by a turn about a pivot and a translation, both behind `ride_check --pose-rigid`.
   A local probe of `fo4-play` (never versioned: its elevator parts grouped by the deepest node a sequence
   sets and moved by `RigidRide` along each sequence's chain motion) matches **265 of 265 stages to 946 s**:
   the walker goes up the ramp, across the walkway and down to the exit elevator's room (the vault dialogue
   quest's 97, 98 and 100 added). It stands there from 945.8 s: the next recorded stage (946.05 s) comes from
   a trigger box 109 to 214 units up the shaft that the recorded player enters riding the exit elevator up.
   Exit step (`spec/play.md`, Up the ramp, up the exit elevator and out): the rigid reading is a `fo4-play`
   switch (`--play-elevator-rigid`, `play_elevator_rigid_v1`); named as stored, the exit elevator blocks its
   doorway because its stored pose (its graph's start state) holds the gate leaf down and the platform at the
   top, and no script of the run sends it the descent whose end pose (platform down, gate raised) the ascent
   starts from: the caller's `--assume-graph-event` (`anim_graph_caller_event_v1`) sends it at 800 s, the run's
   own ascent then plays at 945.35 s and carries the walker up; the ride's end door takes it outside, where
   the exterior elevator (named, its rise played by the exterior trigger's script) holds it and lifts it to
   the surface, and `--play-elevator-door-onward` (`play_elevator_end_door_onward_v1`) keeps the rise's end
   from taking it back into the vault. **274 of 274 stages to 960 s**, 276 of 277 to 1,000 s; the walker
   walks the recorded exterior track from 968 s and stops at 998 s against a dirt cliff face of 45.6 degrees
   (the walker's provisional slope limit is 45), before the settlement's trigger (the next main quest's 20 at
   1,005 s). Next: that slope (a walker parameter, drawing side) or a route around it, then the window.
   Also open (run-side enable state, not done): under the pod the run seats the player in at 730.1 s, the
   dream sequence's cell has two floor pieces whose collision is refused only for `XESP.own_flag` (a record
   below the root of their enable chain carries its own initially-disabled flag). The readiness that refuses
   them is the drawing side's (`fo4_scene` readiness, `RuntimeEnableParent`). Looks step: the drawing side's
   switch exists (`Loader::set_collision_child_flag_agrees`, `xesp_child_flag_agrees_chain_v1`, off by
   default); with it a probe copy of the play mode (`--play-collision-child-flag-agrees`, three plumbing
   lines and the live world's reading of such a chain) seats the walker on the floor at z -41.4 from 730.1 s
   to the next sit (airborne ticks 4,016 to 144), every stage at the same second as without it. Next (run
   side): those lines in `fo4-play`; the viewer's play options then take the switch.
6. The player's own animation events and the robot's food event still come from the caller: reading character
   graphs (below) would let them come from the data.
7. `--cond-70-player-sex` over the whole run settles 31 line choices of the opening and times them by their audio,
   which moves the opening's scenes past the caller's track and gates (the opening then stops at 31 stages): the
   opening's track and gates would need retiming before the reading can apply everywhere.
8. The timeline's deaths and sits (`--timeline-deaths`, `--timeline-sits`, `spec/timeline.md`) are written as
   `event` lines and frames read them (the seen step, below); the run seats nobody but the player. With
   `--sit-end-walk UNITS` the player's sits end when the track walks away (18 s and 248.3 s with 150 units),
   and with `--timeline-sequences` the timeline writes `sequence REF NAME` event lines for the sequences the
   graphs start (the proposal of `spec/timeline.md`, The elevator second; the reader there does not read them
   yet).

Character behaviour graphs (`char_graph_census`, `spec/character-graph-census.txt`; `char_start_clip_census`,
`spec/character-graph.md`): a race names its behaviour project; the readers now follow a graph from its root
through nested machines, blenders, selectors, behaviour references and the race's subgraph entries to the clip
it starts in (79 of the opening's 84 resolved actors). Transition conditions and what raises an event are
still not read; following transitions on events is what would let actor animation events come from the data
instead of the caller.

Not modelled yet: unload, cell-load, cell-attach and cell-detach events; the sit state's transitional values (only sitting or not, `--sit-state`); combat; actors sitting
through packages (and sitting poses: `spec/character-graph.md`, Sitting); magic-effect receivers of furniture events; keyword data, `ResetKeyword`, keywords in
Not modelled yet: unload, cell-load, cell-attach and cell-detach events; the sit state's transitional values (only sitting or not, `--sit-state`); combat itself (only its events, from the caller); actors sitting
through packages; magic-effect receivers of furniture events; keyword data, `ResetKeyword`, keywords in
conditions, template flags and object modifications for keywords; collection aliases filled other than from
a location's rows; actors' animation after their start state (character graphs: transitions on events); a furniture's `OnActivate` on a script's activation;
use events sent to a furniture's graph by the caller's own sits and get-ups.

## Drawing (`crates/fo4-scene`, `apps/fo4-view`)

The coverage census (`spec/coverage.md`) leaves 2.63 % of the placed area undrawn under hypotheses at second 0
of the game clock with every clock switch off, but 28.77 % at any later second (the distant clouds and other
effects whose falloff or emissive tracks move, `UnsettledClockField`). With the effect switches on it leaves
2.46 % at every second; with every switch on (effect fields and moving geometry) 2.44 % at every second (283,164
placements omitted, 1,299 fewer).

The clock drives, each behind its own switch, off by default: the effect emissive multiple, emissive colour and
falloff fields (`--clock-emissive-multiple`, `--clock-emissive-colour`, `--clock-falloff`), and since this step
the nodes that free-running transform controllers move (`--clock-translation`, `--clock-rotation`,
`--clock-rotation-xyz`, `--clock-scale`; `spec/controller-clock.md`, Moving geometry; census
`spec/motion-census.txt`). Only the drawn geometry moves: the collision of a moving node (88 models, 1,175
placements) stays where it is stored, and the viewer's moving grid does not take `--time`. The families that
lead what is still refused:

1. Effect controllers run by a manager (`effect-idle`). This step's census of their sequences
   (`spec/motion-census.txt`, section 3; `spec/controller-clock.md`, Sequences of the manager-run effect models)
   found no data-only signal (list order, a flag, text keys, the placed reference, the base record) that picks
   one sequence to play from load: the signals disagree on most models. The one marker remains the behaviour
   graph's start state; a rule needs a sequence player (a sequence's own timing and its transform interpolators,
   which the transform track of this step can now evaluate) and settles `behavior-graph` at the same time.
2. Models whose sequence is chosen by a behaviour graph (same machinery as 1).
3. Moving geometry left out: TBC keys (93 varying tracks), moving root nodes (`UnsettledClockRootTransform`),
   path interpolators; moving collision with its node (the walking world kept in step) is not started.
4. Record runtime state on placements (several refused subrecord families, listed in the census).

Characters (`spec/character-graph.md`): behind four switches (`--actor-start-clip`, `--actor-subgraph-keywords`,
`--actor-clip-folder`, `--actor-start-clip-loop`) a timeline frame's characters stand in the clip their race's
graph reaches from its root (a standing idle) instead of the rest pose; the CPU render and the headless viewer
agree (vault frame at 560 s: coverage 1.000000, same tag on every pixel). What is left:

1. Leveled and templated actors (faces step, `spec/actor.md`, Picked looks): behind four switches
   (`--actor-template-bits`, `--actor-leveled-seed SEED`, `--actor-leveled-chance-none`,
   `--actor-leveled-use-all`) the template slot of bits 0, 8 and 12 gives the traits, outfit and keywords, and
   the caller's seed picks one entry of each leveled list (a caller assumption: only play knows the game's
   pick); of the furthest run's 226 actors those without a plan fall from 122 to 8. Of the six sheet seconds,
   1345 s and 1470 s keep 43 markers each (40 before `actor-draws`): outfit pieces, hair and insects' wings whose controllers no rest
   reading settles (effect shaders run by a manager, behaviour graphs, lag bones, moving transforms). Next:
   those controller families (the `effect-idle` family of `spec/coverage.md`), a level filter for the pick (the
   LVLO levels are read, not used), and which seed or entry the run's world model chose, if it ever chooses.
   Poses step (`spec/poses-census.txt`): the 17 characters of the town frames in the rest pose are creatures of six
   races without subgraph entries of flag word 0; `--actor-subgraph-flag-one` takes their flag word 1 entries and
   poses 11 (the 6 dogs stop at an unread `hkbLayerGenerator`). Of the markers, the part models naming an effects
   graph whose start state plays no sequence are drawn as stored behind `--actor-model-graph-idle` (town frames 43
   to 41 markers, 40 to 35 before `actor-draws`; 4 more are refused by the build for effect falloff on a skinned
   shape). Next: the layer generator's layout (the dogs), posed normals for skinned effect surfaces, a sequence
   player for effect fields (the 15 flying insects' start sequence), the lag-bone controller's field (12 actors).
2. Sitting and death (seen step, `spec/timeline.md`, Deaths and furniture): behind switches a dead actor is
   left out or drawn lying (a placeholder: the race's death clips are chosen on events the run does not raise,
   the ragdoll is physics), and an actor the run seats stands at its furniture's nearest marker (FURN SNAM)
   posed by its race's furniture entry. The run seats only the player, so the sit pose is exercised by
   synthetic tests only; next: a package-driven sit in the run, and a death clip if an event reading ever
   picks one. Faces step: with the picked looks the museum's dead raiders lie as characters (6 of 7 at 1650 s;
   the placeholder pose, half under the floor); the dead insects stay lying boxes (their wings' effect-shader
   controllers).
3. Everything after the start state: transitions on events (dialogue, alarm, walking), blends of several
   children, bone-weighted and additive layers, the offset clip; the clip's start second is the run's second 0.
4. A viewer window path: done for the scripted play window (looks step: `--play-run ... --play-input --timeline-cast`
   with the start clip flags; the cast of the drawn cell built again at the run's second when the timeline's actor,
   visibility, death or sit events change, the run's timeline read at most every 5 run seconds). The pose is the one
   of the build's second (`--actor-start-clip-loop` does not animate in the window); a moving actor jumps from build
   to build (since round 61 under `--timeline-walk` it walks its way: `spec/timeline.md`, Walking between places); the
   keyboard play mode and the free window take no cast.

Open checks: the viewer window has still not been exercised by hand with `--time` (nor with any clock switch;
the per-frame path is tested headless through `GpuScene::at_time`); the CPU-against-viewer tag differences are
explained (coplanar overlapping placements and edges, `spec/render.md`, Instance tags of the CPU and the viewer)
but not removed. The viewer's GPU tests now pass in parallel (`spec/render.md`, Viewer GPU tests in parallel). Seen while checking timeline frames: in the opening's exterior house cell with `--terrain --around 1`, the CPU draws what lies beyond a window where the viewer draws the clear colour (coverage agreement 0.983 with or without a timeline; an interior vault frame agrees at 1.000000); not investigated.

## Toward a playable game

### Milestones

The ladder the steps are picked from. A step is chosen to move the lowest milestone that is not done; a step
that does not move one needs a reason written in its notes. "Done" here means built and tested on `main`
under pending rules, never "matches the game": that needs the measurements listed at the end of this page.

| # | Milestone | State |
|---|---|---|
| M0 | Read the game's data: archives, plugins, models, textures, collision, scripts | done |
| M1 | Draw a cell and walk it with collision (CPU render and viewer) | done |
| M2 | Run the quests of the opening, the vault, the town and the museum headless | mostly: assumed fights, a few stages open |
| M3 | Play the opening in the window from input, start to the vault exit | in the window from a scripted input, no person needed (window step: `fo4-view --play-run ... --play-input FILE` with every `play_run` play option drives the run with `play_run`'s walker, held to the window's clock; the window loads the walker's cell at each change of space and writes frames with `--play-shots`): with the exit step's switches and input the window run gives the headless run's outputs byte for byte (274 of 274 stages to 960 s, 276 to 1,000 s, out of the vault at 955.35 s, stopped at 998 s at the foot of a cliff face of about 80 units, off the navigation mesh since a 58-unit drop at a rock's edge about 2 s before); looks step: behind switches, off by default, the window draws the run's actors as their characters posed by their start clip from the run's own timeline as it grows (`--timeline-cast` and the headless frame's cast readings; rebuilt on a thread when an actor's place or presence changes, 51 builds of 3.4 s on average in the opening), lights the loaded cells and draws the sky (the light switches with `--assume-hour 11 --assume-weather 0`); the window run's outputs stay the headless run's byte for byte (6 of 6); 60 fps median but about 16 fps in the prewar vault and 10 in the postwar vault (379 and 817 placed lights as points, every light for every pixel); moving step: the play options read by one structure in the play library for `play_run` and the window (`fo4_play::options::Play`; outputs byte for byte the same); `--play-collision-child-flag-agrees` in the play mode's cell builds and live world: the walker stands on the floor where the run seats it at 730.11 s (276 of 276 stages to 1,010 s, headless and in the window, byte for byte); the named platforms' parts drawn where their collision stands (`Walker::platforms`, the draws' node chains behind `BuildOptions::chains`), `--exposure-eye` measured once per cell the window loads (frame rate unchanged, but measured where the walker arrives it leaves the prewar vault washed out and whitens the people in the room the run seats the player in); drawn step: the views census (`spec/opening-views-census.txt`), the room the run seats the player in drawn (`--draw-child-flag-agrees`), the named platforms drawn as stored (`--draw-platforms`; rigid shapes and skinned shapes on their own nodes follow their parts, effect surfaces and refused shapes left out), the lights bounded by an exact grid (60 fps median in every stretch of the opening, the vaults included, frames byte for byte), the exposure measured per view with a floor (`--exposure-eye-floor`); hands step: a person's keyboard and mouse drive `play_run`'s walker in the window (`--play-keys`: the same walker, play options and run thread as `--play-input`, the commands taken as the walker needs them, `--play-stand` the longest standing slice; E's target and the pause in the title bar, Escape the input's end), recorded as they arrive (`--play-record`) and replayed by `play_run` byte for byte; a synthetic person injected at Bevy's input (`--play-keys-from`, test only) played the opening start to exit, 276 of 276 stages, replayed byte for byte, 60 fps median, 2.50 GB peak; `apps/fo4-view/presets/play-opening.args` with `--args` (the game's record ids in a local file); person step (what a tester's first two sessions through a desktop-automation tool met): looks from the window's cursor in event order when raw motion gives none (a tool's drag carries its motion on the release), the arrow keys, Shift as the movement key's modifier, commands made while the play clock stands kept and given when it runs; the first view's white found to be the exposure measured on the centroids in view, mostly the town behind the walls (`--exposure-eye-visible`, `frame_exposure_seen_visible_v1`: the first frame shows the room); a crosshair, the E prompt, the subtitle and paused or loading in the viewport (`--play-hud`, the viewer's own ASCII font); rebuilds: the walking world just left kept (0.02 s instead of 2 to 3 s for a square crossed back) and the cell's drawing loaded while the walker builds; arriving late: the session's run waited on the nursery's activation the person's level view could not make, not on a timed assumption, and the shaft's ride waits for the person (200 s late: the descent 15.6 s after arrival, into the vault); the front door's timed open left to the person's activation (`--play-activate-opens`, `play_activate_opens_v1`); way-out step (what the third session met): E took the gear door from everywhere on the walkway because its object bounds hold the eye there (`--play-pick-first-met`, `play_activate_ray_first_met_v1`: what the eye stands inside comes last, the named platforms' boxes and boxes of bases with no model left out), the exit console and the device before it are the person's activations (`--play-activate-person`, `play_activate_person_v1`), and the walkway ended at a door left shut because the caller's two player animation events after the console, held until a stage, come at one second (the interpreter's gate keeps no offset: a `crates/fo4-vm` change); with those two given the late seconds by hand the synthetic person 200 s late goes from the pods up the exit elevator and out (276 stages, the headless run's order, follow-on quest 3 to 15); the 76 s stand after the ride down is the interpreter's load settling at the change of area (61 s headless: placement cells searched per reference, `fo4_vm::load::settle`, not cut); the viewport says loading while the play clock stands, the title shows the play clock, the prompt is an action and a name, subtitles wrap to three lines with no explanation text, the objective in a corner, a confirmation after E; the dark dream room is its own data under the drawing's readings (162 of 211 lights off at load); gate step: a caller action held until a stage keeps its offset from it (`quest_run --action-after-offset`, `caller_action_after_keeps_offset_v1`: the reference second is the written second of the caller's action that set the stage, else the earliest held action's), and the person's opens and activations stand for the timed ones they replace as written (`--play-action-after-offset`, `play_activate_written_second_v1`, in the preset): with the original arguments, no hand-moved second, the person 200 s and 400 s late gets the scripted run's 276 stages and rides the exit elevator up (the exit's two events 10 and 15 s after the person's use of the console; 260 stages and the gear door shut without the switch); the load settle looks a reference's cell up in the run's placement index (`track::Cells`; the vault's arrival 61.7 s to 0.10 s headless, 69.4 s to 0.10 s in the window; outputs byte for byte); the window's cell loads keep the game data open on one thread (about 1.7 s of each 5.6 to 8.1 s load); deck step: both person sessions of the gate build stopped on the raised platform because the caller's two moves of the spouse (written at 420 and 466 s) came before the stage whose fragment moves her to the escort marker, and the platform's descent needs all seven registered arrivals; with `quest_run --action-after-actor-moves` (`caller_actor_move_after_v1`, off by default) and the two moves gated on that stage in the run's arguments, both records reach the descent and the vault to the end of their input, the late runs keep the reference's 276 stages at the same seconds; a sweep of synthetic persons early, late and arriving early at every stop of the opening (`spec/play.md`, The platform waits for every arrival) finds the late ones through but one ride end, and lists the early stalls the rule does not cover (the checkpoint's escort scene when the person is at the meeting point before it starts or boards the platform before it ends, a trigger crossed before its stage after waking, the vault floor fallen through when the person is ahead of the story); the viewport shows a displayed objective whose text is empty by its quest's name; early step: of the deck sweep's early stalls, the checkpoint's hello entered before its line held is offered again after the quest state changes (`quest_run --hello-owed`, `dialogue_hello_owed_v1`), a stopped escort scene's scheduled package moves stand (`--package-moves-outlive-scene`, `pack_destination_outlives_scene_v1`), and a ride that ends with the walker in the air ends when it lands (`--play-elevator-door-landing`, `play_elevator_end_landing_v1`, in the preset): the sweep's late persons 25 of 25 through, arriving early 14 of 20 (before 24 and 12), the three human records replay as before; the walk through the checkpoint gate before the guard's line is the walking world's missing collision markers' boxes (`--play-marker-boxes`, `play_collision_marker_boxes_v1`, built, not in the preset: the front door's box stops every recorded input short of the door); the trigger entered before its prerequisite (the default trigger script) and the walk during the dream are the game's own waits or the sweep's; the fall in the prewar vault is a placed door whose collision is refused with nothing built behind it; the window keeps the scene assets of one cell load for the next (`load::KeptAssets`); board step: the third person session of the early build stopped on the platform with 495 and no 490 or 500 because its person walked out of the house's closed front door 33 s before the evacuation stage opens it, crossed the trigger of the street's stage before its prerequisite and never started the second quest's chain (the platform trigger's 490 needs its first stage, and five of the seven arrivals are the crowd that chain walks there), then also walked through the checkpoint gate's box 6.3 s early; a door the run's scripts close with its activation blocked now holds the walker (`--play-held-doors`, `play_door_closed_blocked_holds_v1`, in the preset): the same person waiting at the door and the gate reaches 500 and the vault, the record itself (made through the door) cannot replay past the door, the normal-pace records replay as before without the switch and the second one byte for byte with it (`spec/play.md`, A person out of a closed door); gate-box step: the front door's marker box that held the walker 107 units from the door is built as the data places it (in the room, one 17-degree tilt about the door's width axis, half extents; standing at the visit) but stores collision layer word 40 where the gate's box stores 35, and the vault exit's box 49: a box whose `XTRI` word is a layer a walking character passes (39 to 44, 49) stays out (`--play-marker-box-layers`, `play_collision_marker_box_layer_passed_v1`), and the marker boxes are in the preset (the on-time synthetic person: 276 stages in the same order, the checkpoint's seconds within 4.4 ms, held 6.7 s against the gate's box; the three person records replay as before with the switch off; the sweep loses nobody; a person sliding along the gate's box still goes round its end, where the gate frame's collision is refused: `spec/play.md`, The front door's box and its layer); gate-frame step: the gate frame's collision was refused not by its animation (its one transform controller turns a leaf node with no collision under it; the collision hangs on the model's root, so the off-chain reading already set the controller aside) but by four unread fields of its reference, `XACT`, `XLRT`, `XOWN` and `ONAM`; on a static's reference they no longer refuse its collision (`--play-collision-static-fields`, `refr_static_fields_collision_unchanged_v1`, in the preset; 36 references of statics in the load order admitted, 4,735 more store the fields with no collision): the three person records replay as before with the switch off, the on-time synthetic person keeps its 276 stages in the same order (checkpoint seconds within 48.7 ms), the gate case is held at the box and the frame until the stage that disables the box (422.41 s, the gate-box step's diagnostic byte for byte; no 500, the record's later commands were made by a person already through), the sweep loses nobody (37 of 40 the same stages in the same order; the three persons early at the gate are now held there until the stage that opens it, 196 stages as before); no rule places a collision chain that an animation moves (59 models with placements, 108 placements of statics); the passed marker box layers taken from the load order's collision layer records (`fo4_plugin::coll`, `--play-marker-box-layer-records`, `play_collision_marker_box_layer_records_v1`, not in the preset) differ from the constant: the character's layer (30 by prior knowledge) lists 39, 40, 41 and 43, so the front door's box would stand and the on-time person stops at the door (144 stages, as with every box standing) (`spec/play.md`, The checkpoint gate's frame and the layer records); door-shut step (what the seventh session met): the house front door placed no box before the visit ended because no script closes it before then; a door the person opens whose reference stores no `ONAM` counts as closed from load (`--play-held-doors-at-load`, `play_door_closed_at_load_v1`, in the preset with `--draw-held-doors`), so the front door stands from 3.0 s, the stage that blocks its activation (read for every door with no `ONAM`, the pods' and two vault doors are held too and the on-time person stops after waking, 252 of 276 stages); the on-time person and the first session's record keep their tracks and timelines byte for byte, the early session's record is held at the door at 10.43 s; the window draws a door the reading has held, shut while its box stands and posed at its model's sequence Open after (`--draw-held-doors`, `play_door_drawn_as_held_v1`); the checkpoint barrier is a collision marker's box (nothing to draw) and the gate frame static, refused at render readiness by its four reference fields and its leaf's controller (not drawn yet); the catwalk holds are the exit mechanism's walkway parts moved by the sequence the run starts at the console while their skinned grating is drawn still (`--play-report-walls`; `play_platform_part_holds_walker_v1`, behaviour unchanged) (`spec/play.md`, The front door shut from load, the checkpoint barrier and the catwalk holds); draw-gate step: the checkpoint gate's frame drawn: its reference's four fields set aside for render readiness (`--draw-static-fields`, `refr_static_fields_render_unchanged_v1`; alone it newly draws no other placement of the opening's eleven views) and its model's one clamped controller read as a leaf with two poses, stored and at its farthest key (`--draw-static-leaves`, `play_static_leaf_two_pose_v1`); in the model neither pose lies across the gap the invisible box holds, so the window draws the leaf standing out from the fence while the box stands and folded along it after (378.07 s for the on-time person), and the box itself stays invisible; the named platforms' skinned shapes whose bones go with several parts skinned again with each bone moved by its part (`--draw-platform-skins`, `play_platform_skin_follows_parts_v1`): the exterior elevator's deck, the prewar vault's walkway and the exit's walkway now drawn where their collision moves; with the three switches the window holds 60 fps median and the on-time person's and the first session's tracks and timelines stay byte for byte; the deck step's sweep of 40 synthetic persons sets the same stages at the same seconds, so the three switches are in the play preset (`spec/play.md`, The checkpoint gate drawn and the walkway's grating moved); corridor-fall step: the eighth session's fall after waking was a vault doorway with no collision between the room's floor and the hall's, 26 units apart, where the capsule sank between the edges; a door whose model carries its own frame now stands in its open pose, the frame as stored and the parts its sequence named Open moves at its last key (`--play-door-open-collision`, `play_door_collision_open_pose_v1`, in the preset): the doorway's floor is whole, the jamb stops a sideways walk, the record keeps every stage at its second and stays on the floor; the first record reaches the surface unchanged in its stages, the third's open-loop keys drift into a wall after a doorway crossed level (steered back to its own track it reaches the surface, every stage within 0.024 s); the front door's prompt reads close when the door is drawn open, and E before the doorbell is a named question (`play_door_activation_opens_held_before_visit_v1`) (`spec/play.md`, The post-wake corridor's fall and the front door's prompt); ninth-session step (two person sessions to the surface, nobody fell): the vault doorways' stops before E were the person's short presses (the walls report shows none), but the doors whose collision stood open were drawn nowhere and prompted open: with `--play-door-toggle` (`play_door_activation_toggles_v1`, in the preset) they are drawn open, prompt close, and E closes and opens them, the front door after the visit too; the invisible jambs and the floor floating against the clear colour are a hall-end static refused for its `XALP` alone, now drawn (`--draw-reference-alpha`, `refr_xalp_render_unchanged_v1`, in the preset); the intake arch's stops are a desk below the view; the checkpoint strip's stop is the data's marker box; the catwalk's second stop is the ramp part raised 48 units until the last second of its sequence, drawn where it stands; the street's 12.7 s stall is 3.95 s of waiting for a cast build on the play data thread, 8.58 s of cell load and 0.13 s of upload (`spec/play.md`, The vault doorways' drawing, collision and prompt); tenth-session step (two person sessions to the surface; the first step into each outdoor square stood 2.3 to 6.5 s, one 15.2 s): a cast build on the play data thread gives way to a cell load between its steps (the street's 15.2 s held 5.1 s of it), the play data thread reads the window's first cell again once the window draws so the first change of square starts from its assets (the street's square 5.3 s headless before, 2.1 s after), and the named platforms' cells are found once (0.6 s a load): headless with the sessions' arguments the six outdoor loads take 1.2 to 2.1 s after a cast's 0.1 to 1.0 s against 1.8 to 5.3 s after a cast's 1.5 to 2.3 s, the drawing and both records' replays unchanged (`spec/play.md`, The outdoor stalls); the lower floor both persons met beside the first lift's landing is the data's (the room model's collision: a 22.6-unit face between the landing strip and the floor the stairs rise from, above the walker's 20-unit step), its collision as read, but the room is not drawn at all (refused at render readiness: controllers, particles, a filtered material swap, blend factors), so the floors and the stairs there are dark (`spec/play.md`, The lift's landing and its lower floor); a door the person shut holds the walker only: the run gets the activation alone and moves its actors by scheduled moves that read no door, so they are drawn past it and the story completes (a synthetic test; `play_door_person_closed_actors_unchanged_v1`, pending, `spec/play.md`, Actors and a door the person shut); eleventh-session step (two more person sessions to the surface): the first lift's room is drawn by its unmoved parts behind `--draw-static-parts` (in the preset; `static_unmoved_parts_drawn_v1`, pending: 21 of its 26 shapes, the particle system, two shapes with undecoded extra data and three material-blended shapes left out and counted; its swap, blend factors and texture slot were already under pending rules, the graph and the particles refused it), 16 other placements of the route drawn by the same switch (`spec/play.md`, The first lift's room drawn by its unmoved parts); the people no longer vanish at a change of place: the new cell's cast is built on the play data thread right after the cell (from its kept assets), the old cell and, within one worldspace, its cast stay drawn until the new ones are, and an interior is revealed with its cast when it comes within 1.5 s (headless the cast now follows the geometry by 0.08 to 1.3 s against 1.0 to 2.5 s; `spec/play.md`, The cast through a change of place); the play data thread keeps the files it reads (512 MiB at most), so a square's draw list takes 0.1 to 0.9 s headless against 0.9 to 1.5 s, the old view stays until the new one is spawned (the bare sky of B's last approach was 4 frames of that swap) and play shots are encoded off the frame loop (the startup hitch was the first shot); the bridge's slower stall was the whole process running 2.2 to 2.7 times slower then, the run's own walker build too (`spec/play.md`, Pauses, the bare sky and the startup hitch); twelfth-session step (two more person sessions to the surface): the lower lift room's white floor was the window's exposure measured on the load's faces, where a named platform's skinned walkway stood at its built pose in front of the eye (0.47 measured, 1.29 on what is drawn): the window now measures on what it draws, hidden draws left out, moved ones moved, skinned ones as last skinned (`scene::DrawnNow`; no rule, headless frames unchanged); the dark recesses are drawn surfaces little light reaches under the light readings (no refused draw); the deck's crowd is five actors one package sends to one marker at the closed covers' height, 46 units under the raised deck, and the run moves nobody during the descent: `--draw-cast-on-platforms` (`play_cast_stands_on_platform_v1`, in the preset) stands the cast on the platform part under it and rides it down (where five sent to one marker stand apart is not in the data); the helmets' wearers lost their heads to the bone-weight covering clause: `--actor-head-slots` (`npc_head_hidden_by_head_slot_v1`, in the preset) lets the armour's BOD2 slots decide (the helmet holds hair slots, so faces stay); the actor gone at the crane was the run's assumed move at stage 475, not the drawing; the registry's statuses read once (a quarter of the dream's load: dream 2.77 to 2.29 s, dirt turn 1.34 to 1.26 s headless; the rest is inflating files no load kept); `FO4_VIEW_PLAY_WATCH=FILE` logs the cast's places and the held doors near the walker for the shut-door question (`spec/play.md`, the twelfth-session sections); thirteenth-session step (two more person sessions to the surface): the deck's crowd went down 33 units and stayed on the shaft's closed covers, the highest part top within a character's height: `--draw-cast-keeps-its-part` (`play_cast_keeps_its_part_v1`, in the preset) lets an actor ride the part it stands on, and in the window replay of session B the six ride the deck down the shaft 4 units above the walker; the five at one point are the data's (one package, one marker with a radius word of 150: recorded open, `pack_location_radius_one_point_open_v1`, nothing changed); the security staff drawn as markers were a helmet visor whose mask texture is in no archive, in slots the frame never samples: `--actor-unread-texture-slots` (`actor_texture_missing_unread_slot_v1`, in the preset) reads the actor's models as a placed reference's, and they draw with helmet and face; hair and skirts reaching to the floor were bones the skeleton lacks skinned by the identity while stored vertices are not in the actor's space: `--actor-missing-bone-nearest` (`actor_missing_bone_follows_nearest_v1`, in the preset) skins them as the nearest held bone of their skin; `--play-from SECONDS` runs a recorded input unpaced to a second before the window's pace (second 712 of session B's record in about 70 s with the files cached, 4 minutes on the first run); play shots are JPEG at quality 80 and the watch log samples the nearest actors every second (`spec/play.md`, The crowd's ride, the security staff, the hair and the late start); session A's stalls were every step slower while the disk was busy, not one step (report only); fourteenth-session step (neither person left the vault; the run's answers were the thirteenth build's, byte for byte on session B's record): session A used the exit console before taking the device and got the data's refusal; session B took the device through the activator it lies on, whose scripted activation with events the run read as a sit only, so the furniture's OnActivate (and the stage the console needs) never came and the player stayed seated, which the console's script refuses: `quest_run --activate-furniture-events-deliver` (`vm_furniture_activate_events_delivered_v1`) and `--sit-end-walk-events 64` (`vm_sit_events_activation_ended_by_track_v1`), both in the run's arguments, take session B's record through the gear with every earlier stage at its second; the nursery's and the exit's targets were never drawn (skinned, animated, stored ragdoll): the prompt now says "(not drawn)", the watch log writes it, and the confirmation after E no longer says "nothing happened" when the run acted, and the nursery's clutter refused for its scripts and its activator fields is drawn (`--draw-scripted-as-stored`, `refr_script_render_as_stored_v1`, `--draw-activator-fields`, `acti_fields_render_unchanged_v1`, both in the preset); each load step's archive read and inflate time is split out (`spec/play.md`, The exit's device, the hidden targets and the lab coat); fifteenth-session step: both persons reached the surface; the outdoor holds grew (11.9 and 8.5 s over six crossings) because the kept files (512 MiB) no longer held the first square and the casts between loads once two drawing switches drew more: a new asset's file is now kept from its visit, a kept file is refreshed on use and up to 1 GiB is kept (session A's record replayed in the window: 7.8 s to 5.5 s, the street 2.3 to 1.1 s); a console press refused because the run still had the player seated in the device's furniture (63.8 units from its place, under the 64 of the walk-away reading) now ends that sit first (`quest_run --sit-end-other-activation`, `vm_sit_events_activation_ended_by_other_activation_v1`, in the run's arguments), the confirmation after E says whether a stage or scene changed and names what the scripts activated, the device's prompt names the activator's linked furniture, and the gear door's hub pieces leave the doorway with the gear (`--draw-platform-nearest-part`, `play_platform_shape_nearest_part_v1`, in the preset) (`spec/play.md`, The outdoor holds, the console's refusal, the gear's hub and the nursery's props); what M3 still lacks: the nursery's and the exit's targets drawn (a skinned model in a static placement, an animated furniture, stored ragdoll data), the robot in the kitchen (a look from an object template), the device worn by the escort (a transform controller on a worn model), the leveled actors behind the postwar console (a pick), the lab coat's head (no head left out is reported; not the nearest-bone reading), the walker's slide against the shaft's bottom in the ride's last second (no wall stops it: pushed out of a surface it descends into); which layer reading holds at the front door (the two pending rules' measurement), the checkpoint's box drawn (it has no model; the frame's leaf never lies across the gap in the model), a door's swing, a person at the keyboard (a physical-device pass), the earlier vaults' timed caller activations, the window's own load of a grid square's drawing (models parsed and meshes built again for each draw list; their files are kept), the talks timed by the caller, the early-person stalls above (a walker held while the run seats the player), the one assumption on the exit elevator's descent; what the game's actors do at a door the player shut; the exit elevator's car dark; whether the first lift's room shows as its unmoved parts draw it (the rule's measurement); the prewar hall bright toward white in places; actors one package sends to one marker drawn at one point (open until measured); the other cast markers of the window (an effect falloff on skinned shapes, actors with no model, a transform controller); a grid square's models parsed and built again at each crossing and nothing of the next square read ahead; the nursery's changing table and other containers not drawn (fields not interpreted; the changing table also skinned and animated), so the linen and rattle on it show on nothing; the gear's hub pieces' own motion under the sequence; doors (every placed door refused at render readiness for its door record's FNAM layout; drawn only behind `--draw-held-doors`, and only those the held doors' reading has held) Sixteenth-session step (`spec/play.md`): the second session's six-minute stall in the vault came from a stage trigger entered 0.019 s before the stage it asks for, 3 s late because a dialogue action with no line that holds lasted the caller's line seconds; `scene_dialogue_no_line_holds_ends_v1` (`--no-line-holds-ends`, pending) ends such an action at once, and the record replays past the stall (14 s from the intake stage to the pod's stages instead of 364 s; the first record unchanged to the surface); the window names a place the walker passed whose trigger would now act (`Go back: N units`), says opened or closed for held doors and quotes the line a press started, prints each load's wall and CPU time on the data thread, and draws skinned placements on their own nodes in the play cast. Seventeenth-session step (`spec/play.md`, the seventeenth-session section): the deck crowd lost at the first lift's handoff in session B was the play cast standing on a named platform of another cell (the vault exit lift, whose deck stood at its top under the same interior coordinates before 800 s): the cast now stands only on platforms of its own cell's space, and B's crowd rides the deck to the bottom with the player; the house's pocket doors and the ruined front doorway store ONAM and have no frame, so nothing drew or held them while the prompt said open: `--play-door-stored-open` (`play_door_stored_open_v1`, in the preset) makes them open from load (drawn open, prompt close, E closes), and a door the reading never held carries "(not drawn)"; a door whose activation the run last blocked is left as it stands by E (`--play-door-toggle-blocked`, `play_door_toggle_blocked_unchanged_v1`, in the preset), but at the evacuation the scripts unblock the front door (BlockActivation(false, false) with the open), so E still closes it there, as the toggle rule reads; the nursery's crib is a persistent activator no load read: `--draw-world-persistent` (`world_persistent_refs_drawn_in_square_v1`) joins a worldspace's persistent references in the loaded squares and `--draw-activator-parts` (`acti_unmoved_parts_drawn_v1`) draws the animated crib by its unmoved parts, so the infant lies in it; the house's furniture refused for five FURN fields is drawn (`--draw-furniture-fields`, `furn_fields_render_unchanged_v1`); a head part with conditions is evaluated against the run's stages done (`--actor-head-conditions`, `npc_head_part_conditions_run_stages_v1`); the checkpoint's standing skeleton and the remains hanging under the exit's grating are ragdoll models drawn in their stored pose, their references storing XRGD (not read): left out (`--skinned-models-ragdoll-left-out`, `refr_ragdoll_pose_unread_left_out_v1`); the go-back cue names only places within 2,048 units, not one the feet stand in nor one whose hold changed without an event, measured to the volume's nearest point, and not while the window loads; a press whose target's scripts name what they activated is confirmed at once. All in the preset; the seventeenth sessions' records press E at pocket doors that did nothing then and now close them, so they replay their own tracks only without `--play-door-stored-open`. Next: the memo of per-model draw recipes (a second build of a square decodes nothing); the data thread's scheduling (measured, not changed); the tuft over the house frontage (not identified); the exit's device and remains (ragdoll data not read). |
| M4 | People: animated poses, movement between places, faces | start poses and faces drawn, in the headless frames and (looks step) in the scripted play window at the run's places; since round 60 each start clip plays over time in the play window (`--actor-clip-play-clock`, every drawn frame at the play clock, looped) and in the headless frames (`--actor-start-clip-loop`, at the frame's second), both in the play preset; since round 61 a moved actor walks from its place before to its new one along the stored navigation meshes' way at a stated speed, facing along it (`--timeline-walk`, `--timeline-walk-speed`, `--timeline-walk-faces-way`, in the window with `--draw-cast-walk-ground`; all in the play preset; 17 of the 37 changes of place of the 58th G run walk, 20 stay jumps); since round 62 a walker plays a walking clip of its behaviour graph chosen by its feet's motion, at the rate that keeps a standing foot still (`--actor-walk-clip`, in the play preset); no transition's event or conditions run |
| M5 | Fights: weapons, damage, death, enemy behaviour | not started (deaths are the caller's assumptions) |
| M6 | Screens: dialogue choices, inventory, the wrist device, containers, map | first reading (menus step, `crates/fo4-ui`, `spec/ui.md`): every interface movie read and counted, the dialogue and heads-up screens' host interface read statically, what a host must give the dialogue screen written down under pending rules, a static first frame drawn; no movie runs, no screen is shown in the window (subtitles in the title bar and the play HUD only) |
| M7 | Sound: voice, effects, music | not started (lines are timed by their files, nothing plays) |
| M8 | Saving and loading | not started |
| M9 | Packages and schedules: people living in the world away from quests | not started |
| M10 | The open world streamed at speed with distant terrain | streaming walks; frame rate and far terrain open |

Order of work from here: M3 (a person at a physical keyboard and mouse plays the window, `--play-keys`, after the person step's fixes; fix what they meet), then M4 movement, M6 dialogue choices
and M5, because those four are what stands between the headless run and a person playing the first hour.

Pad step: a GIP pad plays with the keys (`fo4-view --play-keys --play-pad`, a viewer built with `--features pad`;
spec/play.md, The pad): the same commands the keys give, so records and replays are unchanged. Its key map is viewer
policy, listed with the preset's pending rules in `docs/unmeasured.md`. Checked with a scripted pad (the synthetic
person's `pad` lines): a short window session's record replays by `play_run` with every output the same but
`play.txt`'s timing lines. Not yet run with the device: the owner's session, then `--frame-log` holds with the pad
on and off; the analog speed (a `move` command) is a later, optional step with its own pending rule.

Windows step: the window and `play_run` build and run on Windows 10 (`scripts/windows/`, README "Run on Windows",
a Windows CI job). There the viewer asks for Direct3D 12 unless `WGPU_BACKEND` names a backend (an integrated GPU's
Vulkan driver crashed while the window loaded), and the soft depth copy lands at 512 bytes, Direct3D 12's copy
alignment, so no per-frame intermediate buffer is made. The pad reader stays macOS-only (`cli::PAD_DEVICE`). Open: a
Windows pad source behind the same commands (records unchanged), and the frame rate on an integrated GPU, where the
play window is bound by the GPU (`FO4_VIEW_WINDOW` and `--texture-cap` are the settings that help today).

Linux step: the viewer builds on Linux with winit's X11 and Wayland backends (Bevy's `x11`, `bevy_winit`'s `wayland`;
the packages new in its lock and their licenses in THIRD_PARTY.md, The viewer on Linux), a Linux CI job builds and
tests it (added, not yet run), and README "Run on Linux" says what was measured: on one machine (Ubuntu 24.04, X11,
GeForce GT 755M, driver 470, Vulkan) the window opened on the tests' synthetic room, behind the lock screen, and a
capture of it held the headless frame's colours in the same counts. Open: a person at the window, Wayland, a game
cell and a play session on Linux.

Windows step 2: the first live session on the Windows machine (an integrated GPU sharing 8 GB, Direct3D 12) lost the
graphics device after about four minutes. Measured at 960x540 with `FO4_VIEW_MEMORY` (wgpu's allocator by label and
wgpu's live objects by kind) and the process's counters: with indirect draws the process's GPU shared memory grew
7.9 MB/s (about 220 KB a frame) while the allocator's total and every object count held flat, and the device was lost
at 3.6 GB; with the scene's camera drawing directly it still grew about 1.2 MB/s and a 16-minute replay lost the device
at the same 3.6 GB after 13 minutes; with wgpu's indirect-call validation left out as well (Bevy keeps it for
Direct3D 12 only, where an indirect draw needs it: with indirect draws and no validation the picture lost surfaces) the
still window held within 0.1 MB/s. So on Windows every camera of the window draws directly and the validation is
left out (`gpu::no_indirect`, `FO4_VIEW_NO_INDIRECT=0` restores both), at about 57 frames a second instead of 36 there.
The same 16-minute replay then ran to its end at 44 frames a second, GPU shared memory at most 2.3 GB, rising only
while the walk loaded new ground (2.10 GB at 8 minutes, 2.20 GB at 16).
Also: a lost device or a closed window writes the record's `closed` line and fails `play.ps1` with a `FAILED:` line;
`replay.ps1` runs in Windows PowerShell 5.1 and 7 and gives `CUT` for an older record without that line;
`FO4_VIEW_RENDER=WxH` draws the scene smaller and scales it to the window; the title says the scene is loading. Open:
the CPU-built instance path (`FO4_VIEW_CPU_INSTANCES=1`) drew no opaque surfaces in a synthetic test on the Mac too.

Windows step 3: a live person on the Windows machine stopped in the vault's pod room after waking. Not Windows: the
same record replayed headless on the Mac gives the same run (250 stages, byte for byte). The run displayed no
objective after waking, so the aid (`--play-objective-waits-latest`, ours) named the next acts of the vault dialogue
quest: a panel the window does not draw (offered once, with a door's verb and `(not drawn)`, for 0.27 s in 300 s near
it; an undrawn pod's pick volume around the walker took E first). The data displays an objective there: the escape
quest's stage 1 has two log entries chosen by condition function 70 (the player's sex), and both fragments
display its objective 1, whose 14 targets (conditions on its stages and a script variable) lie west, the way the Mac
person walked out. The run left that choice open because its switches file reads function 70 only in the robot's quest
(`--cond-70-player-sex-for`, above); naming the escape quest too settles it: replayed headless with that one switch
added, the s5-A record and the Mac record that reaches the surface keep the same track and stages and gain one
timeline line each, the objective displayed on waking (1422.6 s and 1215.8 s; before, only at the escape quest's
stage 9, 1477.8 s in the second), and the census counts one open selection fewer. The switches file is the user's own
(it names records), so the line goes there; the panel's drawing is a fidelity defect left open. A Mac person's record that goes on to the surface (2830 s of play,
279 stages) replays in the window on that machine (960x540) to its end, no device lost, 52 frames a second over the
run (43 outdoors before the lift, 56 in the vault, 58 on the surface), GPU shared memory at most 2.5 GB, and its
outputs and `replay.ps1`'s are the Mac's byte for byte (names once the data root is set aside, `play.txt` untimed).
`FO4_VIEW_FRAME_PARTS=MS` (measurement only) prints where a frame of MS or more went, between Bevy's render sets and
around the scripted play's systems. On that machine: every long frame after the start is the render world's asset
preparation (new textures and meshes, or freed ones; the main world waits for it): 2.9, 1.5 and 2.7 s when the
street's cast arrives (80 to 92 textures and up to 932 meshes a frame), 0.9 to 2.1 s at later loads; the start has
a 3.7 s and a 1.8 s asset frame and one of 7.7 s of which 5.8 s is Bevy's prepare-resources set (which system is not
measured; on the Mac that whole frame took 45 ms). Capping the bytes prepared a frame (Bevy's `RenderAssetBytesPerFrame`, 16 MB,
and 16 MB texture batches) was measured and dropped: a frame with 10 textures and 206 meshes still took 3.5 s and
the worst street gap grew from 2.8 to 4.4 s, so the cost is per asset or in the materials, not in bytes. Open: name
the cost inside the asset preparation (Bevy's tracing spans), then spread or pre-create it. W2: the line now also
says when the textures', the meshes' and the surface materials' preparation ended within the frame (`assets ended:
...`) and the prepared materials' count, for the next Windows session on the street; the window session that
reached the surface had two such gaps (2.6 and 3.3 s) when the street cell's upload (300 textures, 932 meshes, 3191
instances) and the cast's (452 instances) arrived, the main world's update under 20 ms in both. The title now keeps
the loading text until the play clock first runs and says the outputs are being saved after Escape.

Windows step 4: `play_setup DATA OUT` (`fo4-play`, `setup`; `scripts/windows/setup.ps1`) writes a newcomer's local
files from their own data, outside the repository (spec/play.md, The local files from the person's own data). In
`fo4-play` beside `play_run`, whose files it writes, and because it reads the quests with `fo4-plugin`. The earlier
hand-made switches file's 165 entries: 1 by a rule over the data (the quests whose stage log entries read condition
function 70; the rule gives 8 quests on the Mac's data, the hand file named 1 of them), 78 that name no record (66
readings that are pending rules, 11 assumptions, 1 report; written, labelled), 86 chosen by hand with no rule found
(not written: the opening's start, character creation's end, three records the executable picks by name, the
furniture graph's sit events, the track, 9 timed acts of the person, 22 animation events, 9 dialogue choices and
checks, 2 actor moves, 1 graph event, 35 gates of timed acts, the robot quest's line read by the player's sex). The
local file's 17 entries: 4 written (manifest, data folder, the run's file and output folder), 13 not (the start cell,
pose, the six platforms, the also-with pair, the door and the two activations). The manifest's rule (the fixed
masters' archives by name, ours) gives the hand profile's 62 mounts less the 26 Creation Club archives, in the same
order. Measured on the Mac, headless (`play_run`): with the generated manifest, the s5-A record (250 stages) and the
record to the surface (279 stages) keep every output byte for byte but `play.txt`'s timings (so the Creation Club
archives play no part in them); with the rule's 8 quests in place of the hand file's 1, the same; with the generated
switches file and the 86 hand entries appended, the same. The generated files alone do not run (`play_run`: no
track); given back only the start, the track, the three engine-picked records and character creation's end (and the
hand local file), s5-A keeps its first 187 stages in order and the surface record its first 188, both stop after
the opening's stage 460 (698 and 659 s; the descent that the hand file's timed acts and events carry), each sets one
stage late in the run that the hand-made run never sets, and the tracks part at 763 and 690 s. On the Windows
machine (its own data, `setup.ps1`, Windows PowerShell 5.1): the generated switches file and `MISSING.txt` are the
Mac's byte for byte, the manifest's mounts are that machine's hand profile's 62 less the 26 Creation Club archives in
the same order, two runs give the same bytes, `play.ps1` refuses the generated local file (3 `# missing:` lines),
and the record to the surface replayed headless (`replay.ps1`) gives every output the same but `play.txt`'s timings
with the generated manifest, with the rule's 8 quests, and with the generated switches plus the hand entries. Open: a rule for the
start (the executable starts the opening's quest; nothing in the records names it), for the platforms the walk rides,
and for the acts the hand file times; until then the play cannot start from generated files alone, and `play.ps1`
says so.

The measured preset (`--measured`, `fo4_vm::preset`; spec/play.md, The measured preset): one switch turns on every
rule the registry marks `supported` that has a switch (75 today with every value the caller gives: actor values 10,
inventories 9, damage 6, the state step's functions 10, C1's readings 3, base readings 5, AL1's alias search 3,
EF1's effects 14, PK1's perks 13, AL1's quest starts and globals 2) and the models they need with their pending and observed parts held (an
answer that would rest on one stays undetermined); switches of pending rules beside it are refused, a situation's
`item`, `av`, `level` and `perk` lines are not applied under it (since CF13, 2026-12-13, its `av` and `level` lines
are: spec/play.md, The measured preset), and every output starts with `MEASURED` lines. With
it the 537 s record keeps its 172 stages; a branch of a later quest's start changes because `IsInFaction` on the
player is answered from the base's list. Next: the first window session with it on Windows (W1).

Windows W2 (what the window sessions on that machine left, done headless on the Mac): the title starts with the
saving state after Escape, then the `MEASURED` and `JUMP` parts, so a 960-pixel title bar shows them; the status line
says the outputs are being saved instead of "ending"; the actor values' debug line wraps under the objective (all
four values at 960 by 540) and the status line moves below it; the window's `play.txt` and `play-track.txt` carry
the `MEASURED` lines as `play_run`'s do (one writer, `fo4_play::report::write`), so `replay.ps1` compares them;
`play.ps1 -Situation` keeps the file's own name; `-Rest` is the way to give the window more arguments under
`powershell -File`. The 32 s hold at the end of the ride up was the walker's cold build of the surface's walking
world at the crossing; with `--play-build-ahead` it is now asked while the ride carries the walker (spec/play.md, A
ride's load door built ahead). Open, to measure on Windows: how much of the hold remains there, and which asset
kind the street's 2 to 3 s render frames prepare (`FO4_VIEW_FRAME_PARTS`).

Windows W3 (W2's window session on that machine, worked headless on the Mac). The objective aid held the play clock
(193 slow slices there, 2 to 9 s again and again in the vault's exit chamber): replayed headless on the Mac through
the window's run thread (`play::tests::measure_the_objective_aid`, ignored, measurement only; the aid's own parts
said with each slow slice), 76 slices over 0.25 s with the aid, 56 s in all, all of it the drop words' walks of the
forward key (`Walker::keys_fall`, up to 1.5 s a walk against the pod room's collision). They are now walked a few
ticks a slice and their answers kept (spec/play.md, The drop words' walks bounded): none of the aid's slices over
0.25 s, the replay 122 s to 74 s, the run's outputs the same. The street's long frames with no mesh added follow
each rebuild of the cast (the old cast's meshes dropped a frame or two after the new one spawns, about 300 skinned
meshes posed again every frame); which part of Bevy's mesh preparation costs the second is not measurable headless:
`FO4_VIEW_FRAME_PARTS` now also says the meshes added, changed and removed, the bytes written and the mesh buffers
(`mesh work: ...`). The descent's 5.5 s hold at the crossing is the window's own drawing of the new cell (loaded in
3.9 s, then held 1.7 s for its cast), the walking world having been built ahead; open (a drawing built ahead would
hold a second cell in memory on an 8 GB machine). The start: the run's thread says once how long it took to its first
slice (`play::start_line`), and the loading title says up to five minutes on a small machine (the keys came 4 min 23
to 29 s after launch). Next: a window session on Windows with these (the vault exit, the ride up, the street).

Windows W2c (W2b's window sessions on that machine, worked headless on the Mac). The go-back cue held the play clock
111 s on the prewar street (and 108 s while saving): its sight walks toward points 3,000 to 4,800 units away, up to
25 a look, 0.7 to 1.9 s each on the Mac; they are now walked a few ticks a slice, kept per look, and none beyond the
cue's reach (spec/play.md, The go-back cue's sight walks bounded): headless from Y's record, 2 cue slices of 27 s
to none. The ride up's 41 s crossing: the walker waited 15.7 s for the surface's build asked at the ride's start, then
the window loaded the cell 24 s (16 s finding its neighbours) while the run read the timeline 5 s; the build is now
asked when a platform is near in an interior, the window told the cell during any wait, and the worldspace's
cells' grid squares kept by the store (spec/play.md, The ride's world asked earlier): headless, finished 19 s before
the crossing. The start: the alias matcher's index read with each plugin checked once (spec/play.md, The run's
start reads), 7.2 s to 4.2 s on the Mac. The street's long frames change 307 meshes: the cast's skinned meshes,
posed and written every frame the play clock moves (needed while their clips play; every street frame does it, the
long ones too). Open: drawing the next cell ahead (about 310 MiB more on an 8 GB machine). Next: a window session on
Windows with these.

Windows W2d (W2c's window sessions on that machine, worked headless on the Mac). The objective aid's way round at the
platform's edge searched in full every slice while the walker stood held (none was not kept), 7 to 14 s a slice
there: the search is now walked in steps of a few ticks a slice and every answer kept (spec/play.md, The way round's
walks bounded); headless from Y's record the aid's slow slices 30 to none, the replay 81 s to 29 s. The ride up's
crossing (18.7 s, the window's own load of the surface's cell): the cell beyond a ride's load doors is drawn on the
play data thread when the ride's world is asked, with at least 1024 MiB available, and taken at the crossing
(spec/play.md, The cell beyond a ride drawn ahead); headless 3.15 s to 0.00 s. Saving: its parts said on the error
stream; on the Mac 3.5 s is the next blockers' table, 2.8 s of it the VMAD scan of every winning record (spec/play.md,
Where saving goes). Open: that scan before the end or kept between runs; the hold at the platform's edge (source 1080,
ours); the cold walking world at a scripted sit (2.6 s on the Mac, 10.4 s on the two-core machine); the start's
records (about 12 times the Mac's there). Next: a window session on Windows with these.

Windows W2e (W2d's window sessions on that machine, worked headless on the Mac). The run's start read every voice
file of the archives (3.4 GB) for their seconds: now each is read the first time a line needs it (spec/voice.md);
headless the voice part 0.95 s to 0.09 s, the records and new start 4.3 s to 3.4 s. The start's and saving's parts are
said on the error stream. The objective aid's rows' process ends with the input instead of building on after it;
a ride's draw-ahead ask the walker has left behind is not drawn (spec/play.md, The start's voice reads ...). Open:
saving's VMAD scan (2.8 to 5.2 s on the Mac; threads were slower behind the plugin's one locked reader), the seek to
`--play-from` (mostly the run's own scripts), the platforms built at the first slice. Next: a window session on
Windows with these.

Windows W2f to W2i (window sessions on that machine; spec/play.md, the four paragraphs from "Saving's table from the
rows' process" to "Saving from the kept table"). Saving reads the stage-setter table the rows' process or its kept
output gives (33 to 36 s down to 1.0 to 1.6 s on the two-core machine), the rows' process waits for memory and keeps
its output between windows, the window asks the graphics allocator for small blocks and leaves its teardown to the
process's exit, and after the input ends the Windows window updates every 100 ms. Open: available memory under
1024 MiB at three points of a session on the 8 GB machine (855 MiB the lowest); a test for saving's kept-table
path; the 6 to 7 s hold at a change of space on that machine.

Jump to a situation (a test aid, never game behaviour): a situation file (`fo4-play`, `situation`;
`--play-situation` in `play_run` and the window; `play.ps1 -Situation`; spec/play.md, Jumping to a situation) names a
start, forced stages, items, actor values, a level, placed actors and more, and expands into the run's switches
(`--track` with one point, `--then`, `--assume-actor-at`, for the level and actor values the actor-value store's
`--player-level` and `--set-actor-value`, and for items the inventory model's `--set-item-count`, turning the model on
when the run's switches give what it needs and else reporting those lines as not applied); a perk is the perk
model's `--set-perk` when the run has `--perks`; globals, factions,
locks, weather and the hour are reported as not applied (no such state yet). Every output
of a jumped run carries `JUMP` lines; a run without the switch keeps every output byte for byte (a 537 s record,
`play.txt` but its timings). It runs with `play_setup`'s files once the lines `MISSING.txt` item 4 names are taken
out: the start stands in for item 2, stage lines can stand for items 1 and 3. The measuring harness turns the same
file into console commands (experiment `JUMP`). First comparison (the escape quest's first stage forced in the vault
just after waking): the engine starts the escape quest, sets stage 1 then 0 and, with the quest read by the player's
sex, shows its first objective at once (a played run shows it at stage 9), and the opening's quest is not started
(the opening's start is a `--then` of the switches, not a start job); the real game on the Windows machine wrote no
console output file in any form tried, so its stages and objectives could not be read; the player's node dumps
show the position commands moved the player from where the cell load put it, but to the same point in every run
(with or without the stage, from a save or from the menu), about 190 units from the position given. Open: a plugin
read of quest stages (the console route is closed on that build), and why the game puts the player elsewhere than
the position given.

Quest start after waking against the real game (spec/vm.md, The quest-start step): the harness's probe read 934
read-outs in the vault room; 13 differed from the jumped run with the escape quest's stage forced, 12 without. Five
readings off by default (`--stage-current-highest`, `--scene-subject-player`, `--cast-none-not-of-type`,
`--activation-state`, `--collection-unfilled-empty`) bring both to 10 (`crates/fo4-play/tests/quest_start_real.rs`).
Open: the settlement parents' find-matching collection (5 read-outs), the vault dialogue quest and a location quest
read at other times on the two sides, and the game's fixed point by the pod after the harness's second command.

Actor values, derived values and the level (spec/actor-values.md; mechanics step 1): the actor-value store, off by
default (`--actor-values` with `--player-base` and the six `--actor-value-role` records the caller names), answers
functions 14 and 80, `GetValue`, `GetBaseValue`, `SetValue`, `DamageValue`, `RestoreValue`, `ModValue`, `GetLevel`
and `RewardPlayerXP`; the player's maximum health, action points and carry weight follow E1's measured formulas, and
the XP curve, rewards, value layers and the relative level's missing clamp follow AV1's (the `supported` rules,
`rules::MEASURED`); bases from PRPS else NAM0, levels from ACBS (relative ones too) and the natives are pending
rules, as are AV1's after-the-run observations (relative levels rounded down, NPC attributes the sum plus 4), each
behind its own switch. Open: derived values of other actors, the source of the NPC attributes' 4, permanent against
temporary modifier, templated bases. `GetValue` still stops 53 stage fragments of the sweep, almost all on a
receiver the run does not know.

Items, inventories, containers and equipment (spec/items.md; mechanics step 2): the inventory model, off by default
(`--inventories` with `--player-base`; levels from `--actor-values`), starts each holder from its records (CNTO,
the outfit worn), gives leveled lists by their level and flags, draws their choices only from a declared random
source (`--item-leveled-seed`, never the game's draw), and answers function 47, `GetItemCount`, `IsEquipped` and
`GetContainer`, follows `AddItem`, `RemoveItem`, `RemoveAllItems`, `EquipItem` and `UnequipItem`, and raises the item
and container events under their switches; `--assume-item-count` stays a labelled override read first, and a
situation's `item` line sets the model. In the stage sweep `GetItemCount` stops 7 stage fragments instead of 26 and
no cascade instead of 7; `GetContainer` (3) and `IsEquipped` (1) still stop. IT1 (the game measured, spec/items.md)
gives readings behind their own switches, off by default: an entry's chance byte, a list's global, LVLM on a use-all
list whose entries each give for certain (the first M), LLKC and ONAM without effect, a listed weapon's ammo count
left open, templated bases without the inventory bit from their own record, and over-encumbrance (walk speed in the
walker); the nested LVLM case keeps two pending variants and the equip settle is a pending timing rule. With them on,
seed 1, containers determined go from 1,311 to 3,715 (5,759 under either LVLM variant) and actors from 393 to 756
(counts from the mixed source and the corrected census of `seeded-draws`, below);
the stage sweep, `cond_blockers` and the replay stop on nothing new or less. Open: LVSG (11,730 containers), bases
with the inventory bit (7,901 actors), a listed weapon's ammo, weapons' weight, respawn and resets, and the
measurement batch the spec's last section names.

Damage, health loss and death (spec/damage.md; mechanics step 4): the damage model (`fo4_vm::damage`, `--damage-model`
with the actor-value store and the inventory model) computes a hit's loss by E2 (the game measured: an actor's physical
hit on the player, D 6.6, resistance 0 or 10 to 100; the one-hit reading since confirmed by DM1) and takes it off the
target's health; every other case is a pending rule behind its own switch (physical damage outside E2, the bounds,
typed damage with the caller's settings, worn armour, death at 0 health, `Kill`, the living state at the start, the
model's fight events) or is left open (weapon records' damage, unnamed damage types, criticals, limbs, templated bases,
an actor's health). The records it reads (WEAP, ARMO, DMGT, AMMO) are `fo4_plugin::damage`, censused in
`spec/damage-census.txt`. With every model on, the stage sweep's `IsDead` stops 8 stage fragments instead of 85 (6,253
complete instead of 6,200) and `cond_blockers` settles 9 more scene phase start lists; the replay and the quest-start
test (10 and 10 differences) are unchanged. The forced fight's six caller deaths still need what the model leaves open:
the insects' templated bases, an actor's health, the player's hits outside E2, the alias that holds each insect at 0
health, and the number of hits. Next: the measurement request at the end of spec/damage.md.

Effects: chems, food, radiation and addiction (spec/effects.md; mechanics step 5): the effect model
(`fo4_vm::effects`, `--effects` with the actor-value store) applies the effect lists of consumed ingestibles and
cast spells to the store, each entry with the record's magnitude and duration (`fo4_plugin::effects`, censused in
`spec/magic-effect-census.txt`). Nothing is measured: durations on the real clock, the layer of each kind of change
(modifier for flag 0x2, a rate or one change on the layer the caller names), the sign of flag 0x4, stacking, the
order within a list, conditions evaluated as an entry applies, the rads cut of the player's health, the addiction
chance with a declared source, `AddSpell` and the spell natives, the spells at the start, and functions 214 and 264
are pending rules behind their own switches; every other archetype than 0 leaves its actor value open. With every
model on, the stage sweep's outcomes, `cond_blockers`, the replay's timeline and the quest-start test (10 and 10)
are unchanged; the replay's hello lines lose function 214 from their undetermined functions. Next: the
measurement request at the end of spec/effects.md, and function 391, which leaves 42 entries' conditions
undetermined in the sweep.

Perks, first family (spec/perks.md; mechanics step 6): the perk model (`fo4_vm::perks`, `--perks` with the store and
`--perks-base`) holds the perks a base lists and the run's `AddPerk` and `RemovePerk` (`fo4_plugin::perks`, censused
in `spec/perk-census.txt`), applies their abilities through the effect model and their entry points to a hit's
damage dealt and taken, a reward's XP and a consumed entry's magnitude and duration. Nothing is measured: which index
is which number is the caller's, and the function codes, the order of non-commuting entries, an entry's rank, a tab
run on 0, abilities while held, archetype 34, other actors' changes, requirements and function 277 are pending rules
behind their own switches; tabs run on 1 to 3 stay open. With every model on, the stage sweep's outcomes, the
replay's timeline and the quest-start test (10 and 10) are unchanged; `cond_blockers` decides no further list:
function 277, now evaluated, stays open in 80 alias fill lists (its subject is the fill candidate). Next: the measurement request
at the end of spec/perks.md; then the other families (barter, locks, hacking, VATS, crafting, dialogue), counted and
named by role in the census only.

Condition functions and state natives (spec/conditions.md, The state step; mechanics step 3): ten function indexes
read from the run's state or the records, each behind `--cond-fn-N` and off by default (45 a named placeholder that
never answers; 46 on the run's dead; 67 and 359 where the subject stands; 70 ACBS bit 0; 71 and 73 faction membership
and rank; 74 a global the run set; 448 perks; 560 keywords), and `GetFactionRank`, `ActorBase.GetSex` and `HasPerk` on
an actor (`--faction-ranks`, `--base-sex`, `--perks-actors`); the stage sweep takes the run-state readings. At a new
game they decide 11 more lists; most of their conditions run on an alias fill's candidate or a story event's subject.
The quest-start test against the real game stays at 10 and 10 differences with them on.
Next: a model of the alias fill search (the candidate as run-on 0 over placed references, which the settlement
parents' find-matching collection also needs), then 1 (distance, 457 lists alone), 561 (ref type, 276) and 426 (voice
type, 223) on that candidate; and the measurement batch of the thirteen new rows of `spec/hypotheses.tsv`.

C1 into the engine (spec/conditions.md and spec/items.md, C1): the measured condition functions and natives (46,
70, 71, 73, 74, 448, 560, `GetFactionRank`, `GetSex`, `HasPerk`, `IsInFaction`) are `supported` within C1's cases;
behind their own switches, off by default: -2 for a faction not listed (`--faction-rank-not-member`), 67 and 359 only
where the run placed an actor (`--cond-place-current`), 359 true for the parent and the grandparent
(`--cond-fn-359-parents`), `HasKeyword` on a base form without its race's keywords (`--keywords-base-form`), a
weapon's own ammo opened for direct and listed gifts (`--item-weapon-own-ammo`), bases with the inventory bit from
their own record (`--item-template-inventory-own`); pending, found after the data: the first-gave LVLM variant
(`--item-list-max-count-open first-gave`) and the two-draws ammo amount (no switch); function 391 a named
placeholder (`--cond-fn-391`). With every model on, seed 1: containers determined 3,706 (5,750 with first-gave),
actors 756 to 727, and 1,824 of the 7,901 inventory-bit actors with their own items determined (`seeded-draws`
counts); the stage sweep,
`cond_blockers`, the replay's timeline and the quest-start test (10 and 10) are unchanged. Next: the ammo amount
(more weapons, templated ones), the per-flag template records, the fresh run that would judge the post-hoc models,
and where the AI puts record actors.

Alias fills by search (spec/vm.md, Alias fills by search; mechanics step 4): `--alias-match-conditions` fills an
alias that stores only conditions by trying every placed reference the data narrows to as run-on 0, with 561 and 562
read on the candidate and 560 settled on templated bases and object modifications; several matches of a reference
alias stay open unless `--alias-match-order` (placement order, pending; a searched collection's order stays open
since AL1). The stage
sweep now takes the alias readings of the earlier steps (unique actors, created, external, location refs): with them
`GetReference` stops 823 stage fragments and 157 cascades instead of 1,607 and 531; the search itself moves one
fragment. At a new game it fills 48 reference aliases with one match and the settlement parent's collection; the
quest-start test against the real game stays at 10 and 10. Next: what stops the settlement parents after their
collection (a script property naming an object no plugin holds, `Game.IsPluginInstalled`), functions 1, 426, 277 and
449 on the candidate, the alias index `ALFI` and the linked alias `ALNA`, and the fill flags (`FNAM`).

AL1 into the engine (spec/vm.md, Alias fills by search; spec/items.md, AL1): `supported` within AL1's cases, each
behind its own switch, off by default: a searched reference alias with the In Loaded Area bit fills only from
candidates in the loaded area when its quest started, empty when none (`--alias-match-loaded`), with the Closest bit
the closest; a searched collection's order is never answered (four new games, four orders); a script's `Start` on a
quest storing a story event returns false (`--quest-start-event-refused`); `SetValue` on a constant global changes
nothing (`--global-constant-refused`). Pending, written after the data: `--alias-match-allow-disabled`, which is what
resolves the add-on collection the search left open to the 2 references the game held. LVSG: no model change. The
preset now turns on 38 rules. With every reading on, the stage sweep keeps `GetReference` at 823 stage fragments and
157 cascades (3,232 stopped on a native, 6,200 complete); the new switches add one refused `Start` and move no
fragment. `cond_blockers` and `stops_census` are unchanged. The quest-start test stays at 10 and 10 (every reading
on) and 13 and 12 (`--measured`); the settlement parents do not move: with the order switch the main parent's loop
over its collection now stops at `GetAt` (one fragment fewer completes in that run). Next: a searched reference alias
without the Closest bit and several loaded matches (random, per the wiki), a required alias with the loaded bit, the
allow-disabled reading in the game.

DM1 into the engine (spec/damage.md, DM1; spec/actor-values.md): `supported` within DM1's cases, each behind its
own switch, off by default and on under `--measured`: an actor's melee hit on the player has D 0.825 x the weapon
record's base damage, 1.5 x for a power attack (`--damage-melee-weapon`); the formula with the multiplier bounded at
DM1's D and R, its four settings read from the data by the editor IDs the caller gives (`--damage-formula-dm1`,
`--damage-settings`); the player's resistance raised by the worn ratings (`--damage-armour-rating`); death at 0 and
`Kill` for actors no alias holds (an aliased one stays open: DM1's essential actor bled out); the dead flag at the
start (`--damage-dead-at-start-flag`, 7 of 7); one OnDying then one OnDeath (the game's 3.2 s between them is not
modelled: 9.5 s in DM1's pilot fight); a death by a hit stays pending (`--damage-death-by-hit`, refused by
`--measured`); NPC action points and carry weight (`--av-npc-derived-dm1`). Refuted: the formula from the loss at 0 for the
player's shots, for typed damage and `Kill` without the alias exception. Pending, fitted after the data: the player's
factor 2 (`--damage-player-shot-factor-two`, labelled, never on by default); radiation's one point recorded. The
preset turns on 46 rules (25 held). The 537 s replay is unchanged with the switches off (timing lines only) and with
`--measured` changes only its preset and switch lines (no hit, `Kill` or `IsDead` in it). Next: DM1's part C (the
factor 2, radiation at range, other types, limbs, criticals, restores at rads 0).

AM1 into the engine (spec/items.md, AM1): `supported` within AM1's cases, each behind its own switch, off by default
and on under `--measured`: a weapon brings draws of its ammunition list (WEAP `LNAM`) in the list's kind, one draw a
unit given directly (to a container, the player, an actor, or in a container's record) and two a weapon a list gives
(gifts and starts); no LNAM, no ammo (`--item-weapon-ammo-list`); LVLM first-gave on lists whose entries each give at
most one form (`--item-list-max-count-first-gave`). Pending, opened under the switch with their reasons: an actor's
own directly held weapon (339 actors), a weapon without an object template or whose list has the use-all flag (147
of 242 weapons with a list), an outfit's weapon, a list entry of several weapons. Pending, fitted after the data and
labelled: LVLM first-forms (`--item-list-max-count-open first-forms`), which would settle the 2,008 containers the
scoped first-gave leaves open. Refuted, kept off for old runs: IT1's listed-weapon ammo, C1's own ammo, LVLM
pick-first, cap-after and first-gave as written. IT1's LVLG rule stands, now with run-time values (103 of 200 at 50).
The preset turns on 48 rules (27 held). Seed 1: containers determined 3,751 (3,706), actors 750 (727); actors holding
ammo with every ammo count determined 644 (42) (`seeded-draws` counts). The 537 s replay is unchanged with the switches off (timing lines
only) and with `--measured` changes only its preset and switch lines. Next: the measurement of the pending ammo
cases and of first-forms with the rules fixed first.

EF1 into the effect model (spec/effects.md, EF1): `supported` within EF1's cases (the player, consumed
ingestibles and cast spells, health, action points, rads and the odds), each on under `--measured`:
the model and its natives, durations on the real clock, flag 0x2 on the modifier layer, rates per second, one change,
health and action points on the damage layer with rads (flag 0x4, rising) on the modifier layer and health with flag
0x4 lowered (`--effect-layer-ef1`), the same effect from the same source adding (`--effect-stack-add`), conditions
read again at each native call and application (`--effect-conditions-continuous`), the rads cut as max less rads
(the pending rule's min was wrong), the odds actor value (+ a dose, back to the base with the cure;
`--effect-addiction-odds`), `AddSpell` of a plain or an addiction spell applying nothing (`--effect-addspell-types`),
the start lists for placed actors and the player, functions 214 and 264. Refuted, kept off for old runs: refresh,
conditions at the start, the record's addiction chance, `AddSpell` constant. Pending, fitted or found after the data
and labelled: p = odds/65 (`--effect-addiction-odds-fit`), stacking from another source, abilities through
`AddSpell`, the effects active at the start (held), other actors (held); held: the sign of flag 0x4 on attributes and
the order within a list. The preset turns on 63 rules (29 held), 65 with the rads and odds roles. The stage sweep,
`cond_blockers` and both replays are unchanged apart from switch and preset lines and 9 rads entries without flag 0x4
now open; the model applies nothing in either replay. Next: the measurement at the end of spec/effects.md (part C,
the attributes' sign; part D, the odds law stated beforehand).

EF1's part C (`results/ef1-windows-2026-12-06.json` at b96c237, the attributes at 5 first): the sign of flag 0x4 on
an attribute is measured (5 to 4 for +1, from 0.34 s to 12.05 s), `--effect-sign-detrimental` on in the preset, within
one attribute, from 5, magnitude 1; other actor values with the flag open; no floor at 1 (part A's attribute at 1 that
did not fall is reported, not judged: a fall below 1 is open, nothing clamps). `AddSpell` of an addiction-type spell
measured again at 5 (nothing applies); abilities through `AddSpell` still pending and refused beside the preset. The
preset turns on 64 rules (29 held), 66 with the rads and odds roles. Next: part D, and a run that names the floor and
the ability beforehand.

PK1 into the perk model (`results/pk1-windows-2026-12-06.json` at fbf06f0; spec/perks.md, "PK1"): measured within
PK1's cases and on in the preset with the caller's entry point roles (`--perk-entry-point`): the records and roles,
requirements not enforced, abilities of archetypes 0 and 34 as modifiers, placed actors' perks, functions 1, 3 and 13,
damage dealt before the resistance, function 277 on the base. Corrected with new switches, the old ones refuted and
kept for old runs: XP on a reward that is not direct only (23, 25.3, 26.565; direct 20), descending priority (6 and
12), damage taken before the resistance (0.6122 and 3.5664 at R 50). Held: order mixes and hits PK1 did not read.
Pending and refused: rank, functions 2, 5, 12 and 14, magnitude, duration, tabs. EF1's rads cut narrowed to a maximum
of 1000. The preset turns on 65 rules (29 held) without the roles, 67 with the rads and odds roles, and 80 (31 held)
with the perk roles too; W2-B's record one fewer each. Both replays and the stage sweep change only switch and preset
lines (with the perk roles, the model gives three placed actors a perk at the start); no hit or reward met a perk.
Next: PK1's part D (the item points, rank with its rule named beforehand, rads as a share at two bases).

The published results replayed (docs/published-replay.md): `crates/fo4-play/tests/published_results.rs` feeds each
result's measured inputs to the engine function behind the supported rule it backs and compares with the measured
output, within the tolerance the result or its decision rules state. E1 and E2 replay fully; AV1, DM1, EF1, IT1 and
PK1 partly (the rest rests on record data the files do not hold, or on rows not supported); C1, AL1, AM1 and M1 not.
Byte copies of E1, E2 and AV1 (SHA-256 checked) and the numbers of the others (`extracts.tsv`, checked against a
checkout of the measuring repository by an ignored test) sit in `crates/fo4-play/tests/published/`. Two pure
functions came out of the store and the damage model for it, unchanged in behaviour (`avstore::npc_derived_dm1`,
`damage::melee_d`). No supported row disagrees. M1's numbers are in the walk rows since CF3 (`supported`, the walker's default still
the placeholders: walk 100 against 92.55, run 350 against 372.98, eye 120 against 120.48594). Next: a row on that page
for each new results file.

The declared random source made fair (`seeded-draws`; spec/items.md, Draws): `invstore::draw`, behind
`--item-leveled-seed` and `--effect-addiction-seed`, now mixes its FNV-1a hash with SplitMix64's 64-bit finaliser
(`invstore::mix`, now `fo4_core::mix64`). FNV-1a's lowest bit is the parity of the input bytes, so a pick between two entries alternated with
the draw number (and with the seed), and its low bits followed only the inputs' low bits. `tests::draws` checks picks
`% 2, 3, 4, 7, 10` over consecutive draw numbers and seeds (chi-square of the counts and of consecutive pairs, a runs
test, each at 0.001); FNV-1a alone fails them. The item census (`items_real`) no longer counts a holder whose every ammo
count is open as determined. Every seeded count of holders in spec/items.md and above moved by at most 37 (the items
held by at most 125 of 8,104, the draws by at most 280 of 33,344); the unseeded runs and the replays are unchanged.

The actor's seeded pick made fair (`actor-draws`; spec/actor.md, Picked looks): `fo4_scene::actor::pick_index` and
`chance_roll` (`--actor-leveled-seed`, seed 1 in the play preset) had the same fault, a two-entry pick alternating
with the seed and with the placed reference's object id. They now mix their FNV-1a hash with the items' finaliser,
one function for both (`fo4_core::mix64`; fo4-vm depends on fo4-scene, so the function sits below both).
`tests::draws` runs its battery over consecutive object ids and seeds: the old pick fails 11 of 22, the new one
passes. Regenerated: `spec/faces-census.txt` (section 1 only; with the preset's readings, template bits and the
seed, the museum run's ready actors 122 to 120, no plan 25 either way) and `spec/poses-census.txt` (town frames 44
to 41 characters, 40 to 43 markers, 54 to 57 distinct marker actors; the 17 in the rest pose unchanged), and the
counts in spec/actor.md and spec/character-graph.md. On the two replays' own timelines the preset's readings give
27 of 131 and 27 of 135 actors another look, none another class. The headless replays (537 s record, W2-B) do not
read the actor seed: their outputs are unchanged apart from timing lines. Other entries are picked, so other pieces
are worn (moving transforms and lag bones mostly); no rule changed.

Eighteenth-session fixes: the play preset draws the cast with `--actor-template-bits` and `--actor-leveled-seed 1`
(owner's order; pending, on `docs/unmeasured.md`), and keeps an actor drawn at the walker clear of it
(`play_cast_kept_clear_of_walker_v1`); a held door's E confirms `held`; the `Go back` cue follows the walker's
own trail; each play load prints its parses by kind and its grid squares. Open: the robot at the ruined house
(its look is an object template, `OBTE`/`OBTS` with object modifications, which nothing reads yet: a layout from a
public source first), the device pickup over the grate (no cue drawn for a reference left out), the draw-recipe
memo (plan 26c item 1, after the parse counts), the refusals census and the container rules, the push-out report
and the dream room's words. The bridge wash is the data's: the walker steps off a rock's edge beside the bridge
(70 to 80 units) into a wash whose banks are near-vertical steps; nothing is missing from the walking world there.

Nineteenth-session fixes: the keep-clear switch reads each actor's drawn body at the eye's height and eases the
move round the eye (`play_cast_kept_clear_of_walker_v1`, text updated); the `Go back` cue cuts the walker's loops
out of the way back; `--actor-effect-stored` (`actor_effect_controller_stored_v1`, pending, in the preset) draws the
eight glowing creatures at the neighbourhood objective that a manager-run effect-shader float controller refused.
Measured: the nineteenth's longer holds were not this round's cast switches nor the parse counters (the same
record replayed with and without the switches gives the same load walls, 3.17 s at the vault exit, as the
eighteenth's 3.16 s); the sessions' loads ran uniformly slower. Open: the fog edge on the new road (a full-height
boundary at one standing place, reproduced in a replay; no fog or volume placement near it), the steps of the west
house, actors give no E prompt (they stand in no pick world), the draw-recipe memo (plan 26c item 1), the robot's
object template, the device pickup cue, the refusals census, the push-out report, the dream room's words.

Twentieth-session fixes: `--actor-head-race-fill` (`npc_head_parts_race_fill_kinds_v1`, pending, in the preset)
gives an actor that lists its own head parts its race's parts of the types its list lacks, never the severed-head
type 7 (a capped child of the checkpoint listed only a mouth and a hair and drew a mouth under its cap); the cast log's
`faces:` line counts actors with a head, those with no face part and those of them wearing headgear (0 of 41 at the
checkpoint after the fix). The house cue points straight at the place, or at the way back's latest point in sight
at eye height in the walking world (`Walker::clear_line`), so it no longer says `behind` while the hall is open. A
`Use NAME (not drawn): N units SIDE, H below the eye` cue names the nearest unmet target of the person's E after 30
run seconds without a quest change. Found, not fixed: the white edge on the new road is a distant-cloud card (an
effect surface with Soft_Effect and Soft Falloff Depth 2048, falloff and vertex alpha) whose plane passes 15 units
from the eye; the soft depth fade is left out (`effect_soft_lighting_left_out_v1`) because the window's blended pass
has no scene depth (a depth prepass would need our own alpha-tested prepass fragment, since alpha-tested surfaces
must not write their whole quads). The floating woman at the checkpoint stands at her stored placement, 19 units
above the terrain on a 27-degree slope (the game's settling of a character onto the ground is not modelled). The
overlapping passengers on the descent deck are five actors the run gives one and the same place. The west house's
rear threshold is a 35-unit rise from the terrain to the foundation with no step collision, above the walk's
20-unit placeholder (`walk_step_height_v1`). Open: the soft depth fade, the draw-recipe memo (plan 26c item 1),
actors as pick targets, the robot's object template, the refusals census, the push-out report, the dream room.

Twenty-first-session fixes: the use cue retires a target E met, one a script activated (taking the device's holder
activates the device) and one the run made absent, so it no longer points back at the taken device. The house cue's
open line is the one the walker's body walks (`fo4_walk::Character::walks_to`, a copy of the character walked
straight at the point), not a sight line at eye height; the way back passes over a stretch in another space left and
entered at one door (`CUE_DOOR_JOIN`); with no way back a straight line the body does not walk says `(not straight: go
round)`. The session's two cues through shelving stay: our walking world has no collision for that shelving (the
record's walker stands inside it), so the body walks the line too. `--draw-cast-settles`
(`play_cast_settles_on_ground_v1`, pending, in the preset) stands an actor at a stored or package place on the walking
world's ground within 32 units above or 64 below (the checkpoint's woman 19 units above the slope now stands on it;
the window log's `settled:` census). `--draw-furniture-parts` (`furn_unmoved_parts_drawn_v1`, pending, off and not in the
preset) reads a furniture refused for its animation as a static by its unmoved parts; the exit's device stays refused
with it (to find: which of its shapes the controllers reach). No game setting of the data names a step
or climb height (`walk_step_height_v1` stays 20, pending). The pale band at the throat of the checkpoint's woman in the
green dress is drawn alike without `--actor-head-race-fill` (not from the fill; cause open). The platform passengers'
one place is the package location's one point (`pack_location_radius_one_point_open_v1`, left as is). Open: the soft
depth fade of effect surfaces, actors as pick targets, the draw-recipe memo, the shelving's collision, the robot's
object template, the refusals census, the dream room.

Twenty-second-session fixes (viewer policy, the run unchanged): the cues wait for quest progress, and progress now
counts only a stage set the first time, a quest started or stopped and an objective whose value changed (the 22nd
session's run logged stages set again and refusals from early on, so no use cue came in the vault); the window log
says each stall and why a use cue names a target or none. The house cue's fallback aim (nothing on the way walked
straight) stops at the end of the way's first straight stretch (`cue_straight_stretch`, the trail within 16 units of
the line), not 96 units along past the trail's turn at a door. With `--draw-cast-settles` an actor whose ground is not
answered is not drawn for up to 1.5 s, and the census names the actor dropped most. The person's window gets the named
platforms at each tick (`fo4_play::walker::Arrivals::platforms`), so riders and parts move with the feet instead of
the last slice's end (up to 60 units apart on the ride down). Left: the ground is still asked at the actor's origin
only (heels on slopes; per-foot rays from the posed feet would need a rule); a resting creature sunk in a slab was not
moved by the settle (its pose draws below its place); the soft fade, the parse memo, the device's refusal, the
shelving's collision, actors as pick targets and the throat band were not started (janela17 RESULTADO).

Twenty-third-session fixes: the cues' wait for quest progress is measured on the input's clock (the end of the last
slice handed to the run, `cue_clock`), not only on the run's second, which is that of its last event and stood still
after the console from 2225.8 to 2290.6 s (no stall was ever seen, so no use cue came). The walk probe the cues ask
(`fo4_walk::Character::walks_to`) moves its copy at most half a radius a tick, so it climbs a flight of steps the
walker climbs (at 0.1 s and the run speed a raised tick crossed two risers). The 22nd A house cue at 475 s is not that
case: its first trail point lies on top of a 25-unit sidewalk ledge the walker had dropped down, above the
provisional step height of 20, so the probe rightly refuses it and the cue still says `ahead` for one second there. `--draw-soft-effects`
(`effect_soft_depth_fade_linear_v1`, pending, in the play preset) fades a blended soft effect surface by its gap to
the opaque depth behind it over its stored soft falloff depth, on the CPU from its opaque depth and in the window from
a copy of the depth buffer taken after Bevy's opaque pass (`gpu::SoftDepthBuffer`; a view above 4096 x 2880 draws
without the fade). The window's loads keep up to 256 MiB of parsed models (`fo4_scene::Assets::keep_models`,
`FO4_VIEW_MODEL_MEMO_MIB`; a parse is shared through `fo4_nif::NifBody`): on the 21st A record's three loads from 437 to
553 s the walls were 0.65, 0.87 and 0.77 s with it and 0.98, 1.11 and 1.14 s without (17 models parsed at the bridge
load in place of 2,091). The soft fade showed no frame-time cost under the window's 60 Hz cap. Found, not fixed: the exit device is still
refused with `--draw-furniture-parts` because its model's manager-run transform controller names the hand node above
every shape and a manager-run visibility controller (with an undecoded blend bool interpolator) names the device's
node, so the parts reading keeps no shape, and the whole model also waits on a behaviour graph and two furniture
fields the furniture reading does not set aside (activate text, MODT); drawing it needs a rest rule for manager-run
visibility at least. The living-room shelving has its collision (shelf boards of the house's interior model in the
walking world); the 21st B walker stood about 84 units in front of it with no key held, not inside it. Left: actors as
pick targets, the throat band, the floating television, the creature in the slab, the robot's object template.

Twenty-fourth-session fixes: the fine vertical streaks a person met on the opening room's lit walls were in every
window since at least janela9 (the first frame of every session from then on is the same image), not new in round 23.
The window's face normal came from screen derivatives of the f32 world position, which some 90,000 units from the
origin steps by 1/128 unit while a close wall's pixel spans a few hundredths; on a wall along no world axis the
rounding is the same down a screen column. The normal now comes from the pixel's unprojected camera-relative position
(`surface.wesl`, `view_position`); a GPU test draws a turned wall that far out from 25 units and holds it to the CPU's
frame, and a plain test keeps world-position derivatives out of the shader. The soft card's tall edge against the sky
was the window's near plane at 15 units cutting a sheet whose plane passes 14.9 units from the eye (its own border
fades by vertex alpha): `--view-near UNITS` (`window_near_clip_assumed_v1`, pending, 5 in the play preset) sets the
window camera's near plane; the CPU reference keeps 15. `--play-pick-actors` (`play_activate_actor_box_v1`, pending,
off by default and not in the preset) lets the activation's ray meet the run's actors as upright 40 by 120 unit boxes
where the run last put them. Left: the exit device's four pieces (visibility rest state, the 7-byte blend bool
interpolator, the graph's start state, the activate-text field), the floating television, heels on slopes, the throat
band, the pale ground sheet, the robot's object template. Measured, not fixed: the east living room's creature is
stored 11.5 units above the terrain, the only walking surface under it (the house's collision there lies lower); why it
looks sunk into the drawn slab is not settled.

Twenty-fifth-session fixes: the black viewport at the ride's cut into the lower shaft was the window's: once the
loaded cell's scene spawned it replaced the drawn one at once, but the walker's new feet reach the window only when the
run goes on, so for about ten frames the camera stood at the upper shaft's eye with the upper shaft already gone. The
cell before a load of another space now stays drawn (its entities passed by the per-frame work) until the walker stands
in the new cell, or two wall seconds (viewer policy, `gpu::leaving_done`). The exit door's green and orange oval was a
heat-shimmer shape of the door's own model: a lighting shader setting Shader Flags 1 bit 15 (nifxml: Refraction), its
texture set's first slot a tangent-space normal map drawn as a colour; `--draw-refraction-left-out`
(`lighting_refraction_surface_left_out_v1`, pending, in the preset) leaves such shapes out. The two lace shapes below
the front window were the doilies lying on the stereo cabinet, refused for its unread receiver field (RADR), its
reference's location type (XLRT) and its glass, an untextured effect with an environment map:
`--draw-activator-receiver` (`acti_receiver_location_render_unchanged_v1`, pending) and
`--draw-effect-environment-left-out` (the existing `effect_environment_left_out_v1` and
`effect_environment_adds_to_colour_v1`, now for untextured effects too), both in the preset, draw it. The cue says
`ahead` only within 15 degrees of the heading, `ahead, bear left` or `bear right` to 45, and names a near aim apart from
the way's length (`Go back: 503 units; first 47 ahead, bear right`). Measured, not changed: the two movement stops on the
way to the second bridge are collision the data stores (a 58-unit coping on a stone retaining wall beside a walkable
top, met by the 16-unit capsule 15 units off the line walked; a concrete park table's 31 to 47-unit top and bench).
Measurement aids: `FO4_VIEW_HOLD_SHOTS=SECONDS` writes frames while the scripted window's scene is not ready and for a
second after each load, the frame log has the camera's height, `FO4_VIEW_BLENDED_ALL` and `FO4_VIEW_BLENDED_MIN` widen
the draw dump. Left: the exit device's four pieces, the television, heels on slopes, actors as pick targets in a
window replay, the throat band, the pale ground sheet, the robot's template (janela20 RESULTADO).

Twenty-sixth-session fixes: the rock at the end of the ride down had two sources. In the ride's last 1.7 s the terrain
over the shaft touched the riding walker's capsule and pushed it 177 units sideways (a temporary trace of the 25th
session's second record; no key held); `ride_check` had named the reading long ago and the play mode had not read it:
`--play-elevator-through-terrain` (`walk_ride_rider_passes_terrain_v1`, in the preset) now hides the terrain from a
rider, the record's stages unchanged. But the rock filling the view from about 6 s before the cut is the drawn terrain
itself: the data's terrain stands inside the shaft (under the deck's centre at about 5250, the ride ending about 425
lower, and 50 units east of the centre already rising steeply), and the eye goes down through it; nothing read holes
it (XCLC quad bits clear). Not fixed: the drawing needs a reading
of its own (the terrain within the ride's horizontal box left out while the walker rides, a pending rule). The
living room's stereo cabinet could be walked through: its model stores collision, refused at collision readiness by
the activator's unread PNAM, FNAM and RADR and the reference's XLRT; `--play-collision-activator-fields`
(`acti_fields_receiver_collision_unchanged_v1`, in the preset) sets them aside for collision as the drawing already
did. The 300-unit fall beyond the second bridge is the data's: the walker left the top of the large bridge structure
at its edge, the terrain 300 below (column probe). Left: the undrawn pods and a cue to the one the run waits on, the
road walk beyond the second bridge, the holds, the nursery prompt, the ten creatures, the exit device, the
television, heels, the throat band, the robot, the actor prompt's name (janela21 RESULTADO).

Twenty-seventh-session fixes: the rock drawn inside the shaft is the terrain's own cone (the cell's stored heights
lower it inside the entrance's opening to about 5,200 under the deck, which rides to about 4,990); every LAND field
of the cell and its quad bits were read again and nothing holes it, so `--draw-ride-cuts-terrain`
(`play_ride_terrain_cut_v1`, in the preset) leaves out of the window's drawing the terrain triangles over the moving
part the walker stands on while it stands there (`PartMotion::carries`, `box_now`); both 25th records' descents now
show the shaft to the cut and the ground at the top is unchanged (pixel for pixel before the walker steps on). The
vault's thirteen cryo pods are drawn: `--draw-furniture-template` (`furn_template_text_render_unchanged_v1`) sets
aside their object template (one entry naming no part) and activate text, `--draw-furniture-parts` (now in the
preset) with `--draw-furniture-at-rest` (`furn_parts_drawn_at_rest_v1`) draws their parts at rest, the door
sequences not run. The objective pointing at the player's pod is shown by stage 710's fragment only while the pod is
unused, and in the 25th second record the quest's chain stopped at stage 410 (the broadcast trigger entered only
before its prerequisite), which leaves the elevator's neighbours disabled in the vault: no fault found in the run, no
cue written. Left: a cue for that wait, the nursery prompt (reachable only from about 23 degrees down at the
reach of 150: the drawn infant lies 42 to 61 units above the floor), the ten creatures, the road walk beyond the
second bridge, round 25's items 1, 2 and 4 (janela22 RESULTADO).

Twenty-eighth-session fixes: the stale picture at the second bridge was not reproduced. Replayed in the window with
the session's own viewer and preset, every frame from the bridge's load (1.65 s, nothing loading after it) to the
record's end follows the walker; the person's last frame shows the walker standing on the bridge's broken far end,
not on the earlier deck, and a walk-on past the record's end loads the next square and follows the road. The
"loading" on that last frame is, read from the code, the status line's standing clock while the run finishes after
Escape (not observed); once the person's input is over the line now reads "ending", and the window's log names the
status line's causes each time they change. The cryo pods are
solid: `--play-collision-furniture-fields` (`furn_fields_collision_unchanged_v1`) sets aside a furniture's unread
fields, template, text, scripts and its reference's location fields for its collision, and
`--play-collision-furniture-at-rest` (`furn_collision_at_rest_v1`) places its bodies at their stored transforms
although the doors' sequences can move them (the pods' models store collision on one physics system). The pod the
run seats the player in no longer traps the walker: `--play-sit-passable`
(`play_sit_furniture_passable_until_left_v1`) hides its collision until the walker's feet leave its box, and
`--play-player-sit-marker` (`play_player_sit_marker_v1`) puts the walker at the pod's one SNAM marker, 63 units
toward the front window, in the dream's pod and on waking (the data gives no open pose for the drawing: the run's
graph moves the player's pod to its exit and unoccupied states, whose sequences the window does not run). The
dream's longer load was not reproduced headless: with and without round 27's three furniture drawing switches the
dream cell loads in the same 1.9 s after the session's earlier loads. Left: a drawn open pod, the nursery prompt from
the foot end (the infant's box is 138 to 160 units from that eye, past the reach of 150, a caller's number no data
gives), the exit span, the lower shaft's handoff (the load door's stored teleport, then the lower deck's sequence:
data both), round 25's items 2 and 4 (janela23 RESULTADO).

Twenty-ninth-round fixes (the twenty-seventh sessions): the sofa and the crib a person walked across are persistent
references of the worldspace's persistent cell, which the drawing joined and no walking world read:
`--play-collision-persistent` (`play_world_persistent_refs_walk_in_square_v1`, in the preset) joins them to each
walking world's build, and the 27th A record replayed headless gives the same 274 stages while the walker is stopped
by the sofa and by the crib's side. A census of the house's and the vault's furniture, movable statics, activators
and containers (`column_probe` with `COLUMN_PROBE_CENSUS`): the vault's benches and tables were refused for one unread
furniture subrecord, `FNPR`, now among the furniture fields both readings set aside; the containers (dressers,
changing table, washer, dryer, wet bars, the vault's lockers and desks) store collision but stand in no walking
world (container fields and drawer sequences not read; the house's are not drawn either); scripted activators and the pod opposite the player's (its reference's
`ONAM` and `XACT`) stay out. The exit deck's wait is the gear door's own sequence (its deck parts at their stored
transforms for 36 s of the 43.3 s opening, which starts about 15.7 s after E); the status line now says
`platform moving - ready in N s`, then `platform ready`. Driven headless at two pods of each row, the pods' fronts and
sides stop the capsule within 9 units of their bounds (three sides face a stand in the gap, the rears no floor). The dream's hold is the walker's walking world built in the
window while the window loads the same cell (8.2 s in the sessions, 2.9 s headless on the same build): not cut. Next:
a memo of parsed collision models across the walker's builds (the dream room shares the vault's models), the
containers' fields, the player's pod drawn open, the town creatures' close looks, the road past the second bridge.

Thirtieth-round fixes (the twenty-eighth sessions): the stop on open road before the larger bridge is not round
29's persistent join (the same with it off) but the road's own collision mesh, a dip of 8 to 10 units with a curb
beside it, where the step-up took a retry that did not climb every tick: `--play-step-lookahead`
(`walk_step_lookahead_unless_climbed_v1`, in the preset) tries shorter retries ahead first, and the capsule walks out
on the person's heading (spec/walk.md, spec/play.md). The stop on the line to the control-room stairs is another
cause, a vault table's collision in the vault cell whose drawing the window keeps but its frames do not show: not
settled, not changed. The cafeteria jamb, the sofa's and the crib's fit are the stored collision shapes (nothing
changed); the recreation desk is a container, neither drawn nor solid. The platform cue speaks only of the platform
carrying the walker or set moving after its activation. `fo4_core::Budget::refused` is the one test for the budget's
own refusals (collision build, persistent join: a reference's data limit is that reference's failure). Next: why the
vault table is not seen; the containers' fields (drawing and collision together); a memo of parsed collision models
for the dream's hold; the player's pod drawn open.

Forty-third-round fixes (the forty-first sessions; `spec/play.md`, the forty-first-session step): the 41st F followed
the line from the fork for about twelve minutes and ended on a wooded slope, the way cutting across it where a road
climbs the same hill. Byte 16's bit 1 of the stored triangles marks narrow continuous bands along the streets and roads
there (`nav_point_probe`), and under `play_objective_route_road_flag_v1` (`--play-objective-route-roads`, in the
preset) the search weighs other triangles twice; the line names the turns of the way simplified within 64 units
(`route::turns`), a turn within 128 units counted reached (`route::TURN_REACHED`). A hold said comes alone in the
next turn's place when it comes first (`route::hold_comes_first`). Of the triangles about the walker, those toward a
place held at its feet are left out with it (round 41's pocket past the lift yard). The held cue gives the way round
(`hud::blocked_with_way`), and with no objective displayed the line names the latest quest's next act
(`play_objective_waits_latest_stage_v1`, `--play-objective-waits-latest`: the 41st B's shut front door). The run's
gated callers no longer read every quest record at each slice to find a quest by its editor ID
(`Quests::editor_ids`): the 41st F's headless replay 196 s before, 114 s after, and the window's later start at the fork
ready after about 165 wall s against 399 s with round 42's viewer, measured alone. Headless walks from the fork read
65 to 72 cues against 90 to 96 (more of them 500 units or longer) and arrive in 159 to 164 s against 159 to 173 s;
the way along the roads is about a seventh longer. Next: the lift yard's first fence opening (the line said `149
units to the left` there, away from the torn gap; the person walked into the gap's post; nothing changed), the
window's memory (peak 5154 MB at the fork's later start, 5306 MB with round 42's viewer, reached during the seek
while the small allocations grow with the run's seconds: not bounded), the lower end of the first lift ride, a
person to play the fork's return along the roads, and round 41's leftovers.

Sixty-second-round fixes (M4's third step and round 61's leftovers; `spec/character-graph.md`, The walking clip;
`spec/timeline.md`, Walking between places; `spec/play.md`, The blue gate shut, where to look, and The lift disk's
underside, found): a walking actor plays a
walking clip (`--actor-walk-clip`, `char_graph_walk_state_by_motion_v1`, in the play preset): of the clips its graph's
start path reaches through a state left without a condition, the looped one whose standing feet move back along the
model's ground at the speed nearest the walk's, at the rate that keeps a standing foot still (0.43 units a step at
100 a second for the opening's people, 4.72 at rate 1); chosen by motion, never by name. An actor's way now takes the
meshes' height at its two ends too (`route::actor_heights`): eleven walks of the 58th G run ended with a height step
of 7 to 46 units at an end, eight of them the hill's walkers sinking 46 units into the raised floor in their last
half second; none does now. The blue gate's line says where to look when the activation ray misses the gate
(`Walker::gate_aim`): the 57th G's driveway hold passes the keyed check (2 degrees left), the 58th's two still pass.
The lift disk's underside at the first descent was a second drawing of the platform: the play cast added the new
space's named platforms as skinned placements at their stored place while the platforms' drawing moved them with
their parts; the cast now leaves them to that drawing (`spec/play.md`, The lift disk's underside, found). Left: the
event and conditions of the movement transition (a measurement), a walk's start, stop and turn clips.

Sixty-first-round fixes (the fifty-eighth sessions; `spec/play.md`, The blue gate shut, keyed again; `spec/timeline.md`,
Walking between places; `spec/character-graph.md`, The walking clip): the shut-gate keyed check read where the feet end
after E and W, not where they cross: a walk through the blue gate's gap at a slant ends beside a post. It now passes a
walk that crosses the gap's line between its ends (`words::gap_crossing`) and says what the key met: both holds of the
58th G (porch side, driveway side) pass, the key meeting the gate at 14 and 22 units; the 57th G's driveway hold still
fails because the key meets nothing there (the line says `press E to open it` with no prompt in reach): next. M4's
second step: under `--timeline-walk` (`timeline_move_walks_navmesh_v1`, with `actor_walk_speed_stated_v1`,
`timeline_actor_faces_way_v1` and in the window `play_cast_walk_on_ground_v1`; all in the play preset) a moved actor
walks its way over the stored meshes in the headless frames and the play window; moves into another space, from a
place off the meshes, with no way or a way over 6,000 units stay jumps (`walk_census`). The run is unchanged. Next for
M4: the walking clip (the event that starts a move and the speed variable are known only by name: a measurement first),
a move made before the walk before arrived starting from where the walk had got, the people of the hill's procession
seen walking by a person. Known flaw of the walks: at the end of one walk on sloped ground the walker is drawn
about 35 to 40 units under the ground for about 0.4 s (its stored place lies below the ground there); not fixed.

Sixtieth-round fixes (the fifty-seventh sessions; `spec/play.md`, The side round an open leaf, a shut gate keyed,
people that play their clip; `spec/character-graph.md`, Playing on with the play clock): at the open yellow gate's
face and free end the 57th G's person read `go round` with no side. The window asks the way round only at the run's
slices, for a hold half a second old, while the held cue comes up on its own clock: the free end's hold was 0.48 s old
at its last slice and let go before the next, so it was never answered. Under `--play-held-answer-early`
(`play_hold_answered_before_cue_v1`, in the preset) a hold is answered once it stood the cue's half second less one
slice. The keyed check now keys `go round on the left` (`words::round_keys`): it passes at all 24 yellow-gate holds of
the 57th G's record. A shut-gate keyed check (`route_walk`, `FO4_ROUTE_WALK_SHUT_KEYED`) passes at the yellow gate and
fails at the blue one in both records (57th: opened, the keys move 0 units; 56th: stays shut, the walk crosses 17 units
past the gap's end): next. M4's first step: behind `--actor-clip-play-clock` (`char_graph_clip_play_clock_v1`, in the
preset with `--actor-start-clip-loop`) the window poses every actor posed by its start clip again at each drawn frame
at the play clock; the run's outputs are unchanged. Next for M4: movement between the timeline's places (a plan in
the round's notes, no code), transitions, the lift disk's underside (one frame, not reproduced this round), the blue
gate's shut case, a person to see people move.

Fifty-ninth-round fixes (the fifty-sixth sessions; `spec/play.md`, The deck's side, a gate's words keyed as a person
reads them): the fork's sloppy seeds 5 and 10 fell off the large wooden deck's north edge after the line said a
48-degree turn `to the right` (a quarter turn walked 229 units falls at about 200, past the 161 the quarter look
covered) and a 55-degree turn `ahead, bear left` (the 30-degree walk falls 80 units on while the turn's own bearing
and 20 degrees either side of it do not). Under `--play-drop-literal` (`play_drop_literal_walk_v1`) the drop words
are read from the walk the line's own side words say, as far as twice the turn's distance: the other side words
when only theirs stays on the ground, else `drop past it`, also past the way's end. Ten sloppy walks each with that
switch: fork 10 of 10, median 213.3 s, 0 falls (round 58: 213.3 s, 2), `turn back` 10 times (8); lift 10 of 10,
113.4 s, 1 fall (113.4 s, 2); deck seed 2 58.1 s and 1 fall (134.3 s and 2; the fall left is the sloppy person
walking on at its earlier press past `drop past it`, no word of the line reaches it); the deck walk as a whole 25.8 s and 2 falls (24.4 s and 2 without the switch: seed 9 now falls at the guided end). The 56th G's gate words
failed a person who keys them literally: `Walker::gate_keyed` (`words::gate_keys`: `sharp` a quarter turn, `bear`
40 degrees, each walk the forward key held for its units' time, then through) fails all five holds of the report
along the session's record but the blue latch side (the blue leaf's `walk 70 units` moves 135 by the walker's step
up the ground's edges and crosses the gap before the turn said; the yellow gate's `the gate's gap is 80 units ahead`
moves 0 to 3). Under `--play-door-gap-keyed` (`play_door_gap_keyed_v1`) the step is said only when its words keyed so
get through, turned in quarters and bears with the forward key's units (`the gap: turn right, walk 20 units, then on
through the gate`), and a gap the way does not go through only when its words keyed come to it (the yellow holds now
read the way round on the left). `shot.sh` (the bundle's) now says in one line why the system's capture gave nothing
and keeps a picture taken another way (`--file`); the F replays' last stage at 2740.4 s is the run's last stage set
before the later start, expected. Next: the step-up that carries a walker a radius a tick up a ground's edges (the
gate's 70 units became 145), the deck's falls left at seeds 2 and 9, a person to key the new gate words, the lift disk's
underside and the M3 list.

Fifty-eighth-round fixes (the fifty-fifth sessions; `spec/play.md`, Every hold at a gate, The way that changes under
the person, A narrow crossing after the next turn): at the 55th G's gates the window said a generic way round at the
yellow gate's hinge post, at the blue gate's free end and at both shut gates, and the blue face's `step 110 units aside
on the right` sent the person by the hinge (the step was 36 units along the gap's line and 97 across it, said as a
quarter turn). Under `--play-door-gap-bearing` (`play_door_gap_bearing_v1`) the step is said as a turn in eighths and
the units to the point in front of the gap's middle, then the turn through, only when the walker's own keys walk
exactly that through the gap (a back-off or a first leg round an open leaf before it where needed); under
`--play-door-shut-open` (`play_door_shut_open_said_v1`) a shut gate the person's E opens is told `press E to open it`;
a slide's hold along a leaf is now the one the way round answers (viewer defect fix). Under `--play-way-changed`
(`play_way_changed_said_v1`) a newer way whose turn lies behind says `way changed (off the way)` or `(ahead is
closed)` first (the window now says so at the 54th F's 3823.5 s and the 55th F's 3778.5 s returns);
`--play-long-leg-bearing` (`play_long_leg_bearing_v1`: a turn 1,000 units or more away 45 to 67.5 degrees off the
facing said `ahead, bear left/right`; the 55th F walked a 1,318-unit leg 40 degrees off it after a quarter turn) was
measured and not taken (the fork's sloppy walks went to 224.4 s and 4 falls); under `--play-narrow-next-leg` (`play_narrow_after_turn_leg_v1`) a narrow
crossing on the leg after the next turn is said with that turn (the 54th G's footbridge, 352 units past the turn).
Ten sloppy walks each on this build: fork 10 of 10, median 213.3 s, `turn back` 8 times, 2 falls; lift 10 of 10, 113.4 s, 2 falls (round 57's, met). The window's footprint at the fork's ready was about 3940 MB, its peak 4423 MB (round 57: 3584 and 4653 MB). Next: the large wooden deck's falls and deck seed 2 (not worked again), a person to walk
the gate words and the changed-way words, and round 54's leftovers.

Fifty-seventh-round fixes (the fifty-fourth sessions; `spec/play.md`, the round-57 step): the 54th G's person, held
0.7 s on an open gate's leaf, read the old `go round: next turn 780 units to the right` although round 56's rule gave
the gap. The window asked the way round only at the run's slices and only for the hold standing then; none of them saw
that short hold half a second old, while the frames had shown the held cue and kept it. The way round now answers the
hold the held cue says, let go or not (`words::answered_hold`, `Walker::go_round_held`; viewer policy). Replayed in
the window through the person's path, the 54th G's hold now reads `step 60 units aside on the right, through the gate,
then next turn 548 units to the right` from 2711.1 s (drawn at 2716.5 s), the 53rd G's two holds `step 60 ...` and
`step 110 units aside on the right, through the gate`; without the fix the same replays draw the sessions' lines. A
later start's hand-over no longer stops the walker when a key comes in its first frame. The 54th F's three `turn
back` lines were each a way changed under the person (a corner counted reached while the person walked straight on, a
walk away from a turn said `to the left`, a rock refusing the way), not a turn walked past; the 54th G's footbridge
cue came late because the way shown before the person walked past its turn was not found narrow. Neither was
changed. The window's footprint at the fork's ready was 3584 MB (3299 to 4542 MB during the hand-over), its peak 4653 MB (the 54th: 3320 and 4621 MB). Next: the large wooden deck's falls and
deck seed 2 (not worked this round), a way the person can reach again without turning back when it changes under
them, a narrow stretch found on the way shown before its turn, and round 54's leftovers.

Fifty-sixth-round fixes (the fifty-third sessions; `spec/play.md`, the round-56 step): the fork's sloppy walks lost
their time at turns of the town, not at the first leg: on round 55's build the first legs walked again at seeds 3 and
5 are walked without a hold, and the walks are later told `turn back` to a turn they walked past, back past it by as
much and `turn back` again (11 double returns in ten walks). Under `--play-turn-passed` (`play_turn_passed_cut_v1`, in
the play preset) a next turn behind the facing within 400 units of the feet gives way to the turn after it when a copy
walks straight there. Ten sloppy walks each on this build: fork 10 of 10, median 213.3 s, `turn back` 8 times, 2 falls
(target 214.0 s, 16, 1: time and returns met, falls not: both are round 55's, off the large wooden deck's side at
seeds 5 and 10); lift 10 of 10, median 113.4 s, 2 falls (target met); deck 10 of 10, 9 without a fall. The 53rd G's
holds at an open gate's leaf (the feet 40 and 74 units off the gap's line, facing along it) fell outside
`play_door_gap_aside_v1`; under `--play-door-gap-leaf` (`play_door_gap_open_leaf_v1`, in the play preset) any part of
such a door holding the walker gets the gap's side and units, and `the way does not go through this gate` when the
objective aid's way does not cross it. The fork's pace for a person: the 51st to 53rd F held the forward key 93 s
each at 302 units a second over the same ground; the time grew between the presses (12.9, 15.5, 17.7 s standing per
press). The window's footprint at the fork's ready was 3933 MB, its peak 4602 MB (the 53rd: 3960 and 4543 MB). Next: the two deck falls past a turn (a wider look for drops past the turn was measured and not taken), a
person to try an open gate's leaf and a turn walked past, and round 54's leftovers.

Fifty-fifth-round fixes (the fifty-second sessions; `spec/play.md`, the round-55 step): at the first garden gate the
52nd G's person slid along the shut leaf's face 22 units off its line and past the end of the gate, where the fence
beside it lies on the ground; the walking world's shut leaf did cover the drawn leaf post to post at all 13 skinned
doors of the town (door probe), but the leaf's open pose stood in the yard while the gate was shut. Under
`--play-door-shut-leaf` (`play_door_shut_leaf_collision_v1`, in the play preset) such a door held shut stops the
walker by its moving collision parts as stored and its open pose leaves the walking world meanwhile: walked square at
every door, 78 of 78 walks at the shut leaf stop, 26 of 26 through the open gap pass, and 25 of 26 across the open
leaf's place pass with the gate shut (9 of 26 before). `fo4-view --debug-walk-lines` (a debug tool, off by default,
never in the play preset) draws the walking world's shapes within 400 units of the walker over the picture. Under
`--play-door-gap-aside` (`play_door_gap_aside_v1`, viewer words, in the play preset) a hold at an open gate's leaf or
post facing across its gap is told the few units to the gap's middle, and a way across an open gap crosses at its
middle; replayed with the new preset, the 52nd G's person goes through the second gate where the session was held at
its hinge post. The fork's first leg was not changed: on this build the sloppy walks give round 54's numbers seed for seed (fork 10 of 10, median 224.7 s, `turn back` 27 times, 2 falls; lift 10 of 10, 119.4 s, 2 falls), the fork's target (214.0 s, 16, 1) still not met; seeds 3 and 5 stand against it at a first leg that slid off (35 and 796 units on) and was walked again bent, seeds 2 and 10 where the shown way was kept over a newer answer. The 52nd's four records replay as played (6 of 7 files byte for byte, `play.txt` without timings); with the round's preset L, B and F keep their timeline and track byte for byte and G its 279 stages, its track parting at 2379.9 s at the first gate's thinner shut leaf. The window's footprint at the fork's ready was 4363 MB, its peak 4513 MB. Next: a first leg that slides off near the feet told as the bend it was walked with (seeds 3 and 5), the shown way kept at seeds 2 and 10, a person to try both gates, and round 54's leftovers.

Fifty-fourth-round fixes (the fifty-first sessions; `spec/play.md`, the round-54 step): a door whose model's sequence
named Open moves only skinned shapes (the garden gate, 13 such doors in the town's squares) is drawn posed under
`--play-door-skin-posed` (`play_door_skin_posed_v1`, in the play preset): its skinned shapes drawn with the load on
the model's own nodes, at rest while the held doors' reading holds it and with every node that sequence sets at its
last key once it lets it go, the leaf where the walking world's open collision stands; its prompt is offered again and
the way may pass it. In the window the garden gate stands open with `close Gate`, shuts on E and opens again. With the
gates usable and the first-leg check of round 53 unchanged, ten sloppy walks each: lift 10 of 10, median 119.4 s, 2
falls (target 119.5 s, 3: met); fork 10 of 10, median 224.7 s, `turn back` 27 times, 2 falls (target 214.0 s, 16, 1:
not met); deck 9 of 10 without a fall, median 24.4 s (as round 53). A first leg a solid stops within 1,000 units
walked again bent took the lift to 118.4 s but left one fork walk held 111 times in a fence's nook (9 of 10): not
taken. The fork's seeds 3 and 5 part from round 51 where a first leg slid 35 and 796 units on and was walked again
bent (seed 3 then reads `turn back` eight times round one turn in the town), seeds 2 and 10 where the shown way is
kept over a newer answer. The 51st L's block at 1788 s was the person 41 degrees off a passable first leg; the blue
wall's second line turns 76 degrees right and says so. The 51st's four records replay as before (6 of 7 files byte for
byte, `play.txt` without timings), and the 51st L keeps its way out of the yard and over the footbridge with the
switch on. Open: the fork's 10.7 s and its double returns (`turn back` told to a person who passed a turn by more than
128 units, and back again), the first leg that slides on the fork's way, the lift disk's underside and the M3 list.

Fifty-third-round fixes (the fiftieth sessions again; `spec/play.md`, the round-53 step): round 52's sloppy fork walks
were reproduced walk for walk on its head (9 of 10, median 234.9 s, `turn back` 32 times, 4 falls, 222 holds met
against round 51's 42). They part at the first request, where round 52 walked again a first leg a solid had stopped
1,468 units on, passed it bent and kept a later place refused; the person, told the straight leg, was held where the
check had walked round. Later legs are again walked straight, and the first leg is walked again only when its straight
walk slid off (the lift yard's way out slid and stays: in the window the 50th L keeps the 13,130-unit way at the
billboard). Seeds 1 to 10 on the head: fork 10 of 10, median 224.7 s, `turn back` 26 times, 2 falls (round 51: 214.0
s, 16, 1); lift 10 of 10, median 127.8 s, 2 falls (round 52: 118.7 s, 2). Neither target is met: the same first leg
decides both starts (walked again also when stopped, the lift's median is 118.4 s and the fork's walks begin as round
52's; never walked again, the lift's is round 51's 133.4 s, the fork's 223.8 s, and the 50th L loses the way out of
the yard). Deck 9 of 10 without a fall (7), median 24.4 s (28.0). A door whose sequence named Open moves only skinned
shapes (the garden gate, 13 such doors in the town's squares) is drawn as stored whatever its state: the window offers
no prompt for it and the objective aid's way leaves it out (`elevator::OpenDoor::drawn_still`). Near a drop, or where
the quarter turn the side words say falls, a turn within 60 degrees of the facing is said `bear`
(`words::with_edges_at`). The 50th's four records replay as before. Open: posing the gate's skinned shape by its
bones; the fork's 10.7 s over round 51's median and its falls on the large wooden deck (a walk passing a turn by more
than 128 units is told `turn back` to it, and back again: `double returns` 11 against round 51's 2); the lift's 8.3 s
over its target (119.5 s); the deck's seed 2 (the sloppy person walks on at its earlier press's length past a turn
said `drop past it`); the lift disk's underside and the M3 list.

Fifty-second-round fixes (the fiftieth sessions; `spec/play.md`, the fiftieth-session step): at the lift yard's
north-end billboard the 50th L's line turned to `turn back` and a way about 10,000 units longer round the yard's west
side because the check of a newer answer walked its copy straight from the feet to the first turn told of, slid 20
units along a fixed piece of the yard's way out and that place stayed refused for the session (not the real 337-unit
drop, not the fall limit); the same check later refused every way through a garden gate standing open at the fence
pieces beside its opening, and the refused way shown led to the fence. A leg whose straight walk slides off or is
stopped by a solid is now walked again bent off the solid it brushes, the first leg along the way's own corners
folded into the first turn (`Walker::bend_point`, `route::first_corner`); a wall across a leg is refused as before.
From where the 50th L stood the line keeps the way out of the yard and over the footbridge (the autopilot reaches the
street 41.9 s later, the yard's way out after 3.0 s and the footbridge after 19.4 s), and from the garden a way
round the fence's north end passes the check at the first request (20.5 s to the street). A block met again (the second
hold within 300 units and 60 s) asks for a new way from the feet with the held place refused and says `blocked -
... - new way: ...`, or `no way from here - go back N units`, N at least 300 (`words::BlockedAgain`).
Seeds 1 to 10 against round 51's line: lift 10 of 10 both, median 118.7 and 133.4 s,
falls over 150 units 2 and 4 (the yard's way out reached in 28.7 and 29.4 s at the median); deck 10 of 10, median
28.0 s, 7 without a fall, both; fork 9 and 10 of 10, median 234.9 and 214.0 s, falls 4 and 1: the walks part at the
fork's first request, where a leg round 51 refused now passes bent, and the sloppy person, walking the straight legs
it is told, is held more (32 `turn back` reads against 16; one walk stood at a garden fence reading `no way from
here` and then the way's own hold for the rest of its 720 s). Along the 49th L's record `narrow crossing` is
said from 2042.2 s (591 units ahead) and `here` from 2118.2 s to the far bank. The 50th's four records replay SAME (L to 2012.8 s, 278 stages; F and D to 2740.4 s, 289; B to 613.2 s, 173). Open: the
garden gate is drawn as stored and never moved (its one drawn shape is skinned to the bones its Open sequence moves;
the held doors' drawing poses rigid shapes only), so its prompt changes with no visible change; the fork's sloppy
walks (a bent leg's corner is not put into the way shown, so the person is told the straight leg the check had to
bend); the deck's 8 of 10 without a fall (7); the lift disk's underside and the M3 list.

Fifty-first-round fixes (the forty-ninth sessions; `spec/play.md`, the forty-ninth-session step): the 49th L never read
`narrow crossing` because the way shown from far back kept its narrow stretches looked for only over its first 6,000
units; they are now looked for from the feet's place along the way (along the 49th L's record `narrow crossing 339
units ahead` from 2086.5 s, `here` from 2118.2 s to the far bank; the 48th's words unchanged). The lift yard's
refused middle was the terrain the lift's piece hides from its rider (`walk_ride_rider_passes_terrain_v1`): every
read of where the person will walk read the world without it and found no ground past the piece's ramp; those reads
now meet the hidden terrain as shown, the yard's middle is walked by the walker with no fall, and the check refuses
only a real drop of 337 units at the yard's north end; the false `drop past it` and `drop on the right` at the lift
went with it. Past a far turn a drop within one hold of the forward key (1,200 units) is said: none of the rows round
50 left out was within it. Where the walk from the feet turns 44 degrees and the way's own legs 59 (the 49th B after its step aside) the line
says `then bear right`. The 49th F's longer time was time with no key held, not the program's. In the window the 49th L's record gives the same outputs at 16.7 and 39.8 ms a frame
(`FO4_VIEW_FRAME_SLEEP_MS`). Seeds 1 to 10, round 50's line against this round's (the turn words leave the sloppy
person's walks as they are, byte for byte on two seeds): fork 10 of 10, median 214.0 s both, 1 fall over 150 units
both (the same walks); lift 10 of 10, median 119.5 and 133.4 s, falls 3 and 4 (the yard's way out reached in 30.7 and
29.4 s at the median, two of the falls on the new way's descent at the yard's north-west end); deck 10 of 10, median
28.0 s, 7 without a fall, both the same walks. The 49th's
four records replay SAME (D and F to 2740.4 s, 289 stages; L to 2154.1 s, 279; B to 466.2 s, 172). Open: the new yard way passes close to the yard's north-end drop on its way down (two
sloppy seeds fall there, 221 and 300 units) and the sloppy lift walk is longer as a whole; the deck's 8 of 10 without a
fall (7); the lift disk's underside and the M3 list.

Fiftieth-round fixes (the forty-eighth sessions; `spec/play.md`, the forty-eighth-session step, and How the run is
stepped, One step for everything that moves): the rule that everything that changes an outcome advances only on the
fixed step is written (AGENTS.md) and tested (one recorded input through a frame loop at 30, 60, 144 and uneven
frames gives the same slices, positions, seconds, holds and trigger crossings byte for byte; synthetic, in CI); the
free play mode's clock and the free walk's fall recovery moved to the step (`fo4_walk::StepClock`). The window's
peak at the fork's later start fell from 4.95-5.01 GB to 4.39-4.61 GB at the hand-over (4.77 GB over the walk to
3420 s) with the kept files' and models' caps halved and the kept assets dropped across a jump. The far `drop past
it` is said only for a turn within 800 units. Near a narrow crossing's entry the line says `narrow crossing here`
from the stretch's direction. Seeds 1 to 10, round 49's line against this round's: fork median 226.1 and 214.0 s,
falls over 150 units 5 and 1 (target 213.2 s and 2); lift median 119.5 and 119.5 s, falls 3 and 3; deck 10 of 10 to its far end both, median 26.5 and 28.0 s, 7 of 10 without a fall both (target 8: this round's three falls follow the first read's turn 2589 units on, no longer said with `drop past it`). The
48th's four records replay SAME (D and F to 2740.4 s, L to 2318.7 s, B to 467.3 s). Open: the lift yard's way
still goes round its edge (every way through its middle is refused at a drop of about 200 units; the first read's
way is 15,871 units); the fork's median 0.8 s above round 48's; a rule for the far drop words that keeps the deck's long first turn without the fork's swings.

Forty-ninth-round fixes (the forty-seventh sessions; `spec/play.md`, the forty-seventh-session step): the lift's yard
way grew by half between two reads because round 48's fall limit refused the way round the yard's edge, every way of a
request was then refused, and a refused shown way gave way to the newer refused one, longer; a refused shown way now
stays over a longer refused (or much longer passing) one, and a back-off is said only near its place. A direction key
held a second without moving 30 units is a hold (the 47th L's fence). A third later start, `deck`, leads over the large
wooden deck to its far end (`--play-guide`), with the way's corners moved off drops beside them and the drop past a far
turn said. Narrow ground is no longer read in a gully, the footbridge is found under a way some 30 units above its
planks, a narrow crossing is said within 600 units and the facing along it near its entry. Seeds 1 to 10 (720 s),
round 48's line against this round's: from the lift 10 of 10 arrive both, median 121.7 and 119.5 s (117.5 in round 47; the same line without the deck's and the crossing's changes read 116.4 s, without the far drop past a turn 132.6 s: a seed's path swings the median by more than the changes), falls over 150 units 6 and 3, the way's length jumping by more than a fifth between reads in 4 walks and 2 (none in the yard; both by the creek, 107 and 338 units off the way); from the fork 10 of 10 both, median 213.2 and 226.1 s, falls 2 and 5 (on the deck's approach, as before). The deck walk (the 47th F's record
to 3830 s on the house street, then 300 s; `sloppy49.sh deck`): 10 of 10 reach the far end, median 26.5 s, 7 of 10 without a fall over 150 units (two at the deck's broken end beside the corner where the way comes onto it, one off the approach's edge); the target was 8. The 47th's three records replay SAME (B to 538.6 s, L to 2682.8 s, F to 2740.4 s). The window on the 47th F's record (from 3206 s at the window's pace to 4030 s) peaks at 5060 MB, not below 4.8 GB: 5015 MB already at the later start's hand-over (the run's small allocations 1889 MB, large ones 1812, graphics 773), 5060 on the walk to lower town (small 1920, large 1813, graphics 734); round 48 measured 4505 MB at the same hand-over on the 45th F's record, the person's window 5025 on the 47th. Next: the deck's broken end beside the way's corner (a corner kept off it farther, or `keep left of the edge`), the fork's falls on the approach, a person to play the `deck` start and the new crossing words, the lift's underside.

Forty-eighth-round fixes (the forty-sixth sessions; `spec/play.md`, the forty-sixth-session step): the 46th F fell
off the large wooden deck's approach where the line said `next turn 955 units ahead, bear right` for a turn 25
degrees right of its facing; the way itself stayed on the approach (the cue was measured in plan only). The sloppy
person's walks over the approach showed two more causes: the feet put on the meshes under the deck (`route::snap_feet`
now keeps them at their height first) and a back-off counted as walked through a fall (the keys' walks and the way's
checks now refuse falls of more than `walker::KEYS_FALL`, 150 units). The line says where a fall lies about the next
turn (`drop ahead`, `drop on the left`, `drop past it`); a later start's opening says a way behind as `face about,
then next turn N units ahead`; a held cue says the way round and one piece of the way; a narrow crossing past the next
turn within 600 units is said with it; behind a later start's curtain the cell drawn goes as the next is asked.
Seeds 1 to 10 (720 s), round 47's line against this round's: from the fork 10 of 10 arrive both, median 213.3 and 213.2
s, opening `turn back` 10 and 0 (`face about` 10), falls over 150 units 3 and 2; from the lift 10 of 10 both, median
117.5 and 121.7 s, falls 4 and 6 (the yard's ledge and the creek's banks: still the person's own aim and overshoot, the
way's check refusing a fall only from where it was asked). The deck walk (the 46th F's record to 3784 s, then 400 s;
`route_walk` with `sloppy48.sh deck`): round 47's line 9 of 10 arrive (median 129.1 s), 10 falls in 9 walks; this round's 8 of 10 (151.8 s), 9 falls in 8 walks (the person's turns of whole look steps and walks over the distance still step off the approach's edge; one walk stands where only falls lead on). The 46th's three records replay SAME (B to 549.3 s, L to 2191.3 s, F to
2740.4 s). The window's peak at the fork's hand-over on the 45th F's record: 4505 MB (round 47: 5048). Next: the
sloppy person's falls at the yard's ledge and on the deck's approach (a walk of the person's own aim beside a drop the
line does not yet keep it from), a person to play the new words, the lift's underside.

Forty-seventh-round fixes (the forty-fifth sessions; `spec/play.md`, the forty-fifth-session step): the sloppy
person's stalls from the lift had one cause in two shapes: the way round a hold kept the words found from the facing
the hold began with (`go round on the left` read after the person turned 105 degrees, into the wall), and the walker's
probe was a copy set down at rest on the ground, which walked where the walker could not. The way round is now said from
the facing it is read with (`words::kept_words`) and every answer is walked by the walker's own keys from its state
(`Walker::keys_walk`); a back-off is swept with the back key and said as walked (at least 60 units), never to a walker
held from behind nor again where one was walked, and found again when a slide carries the feet on (the 45th B's
`back off 200 units` that walked 21 now reads `way out: sharp left` there). A narrow crossing within 400 units says how
far to line up with its entry; the held cue lingers until 60 units away. Seeds 1 to 10, 720 s: from the lift 10 of 10
arrive (median 117.5 s; round 46's line 7 of 10, 135.4 s), from the fork 10 of 10 (213.3 s; 225.6 s); `turn back` read
18 and 28 times (242 and 31), double returns 6 and 4 (226, one wedged walk, and 6). A way ahead of the facing and a line
planned again for a return (`route::Ask::ahead`, `route::Returns`) made the lift faster (106.9 s) and the fork slower
(254.8 s): kept in the library, asked by no caller. The fork's opening still says `turn back` (the aimed point lies
straight behind the hand-over's look); turning the view there led one walk into a walker trap and was taken out. The
45th's three records replay SAME. The window's peak at the fork's hand-over: 5048 MB (MALLOC_LARGE 1676, MALLOC_SMALL
1535, graphics 790, while the hand-over cell loads; not lowered). Next: the opening `turn back` at a later start, the
walker trap the hand-over turn found (the keys walk nothing in eight directions: a walking-world question), the
hand-over memory, a person to play the new words.

Forty-sixth-round fixes (the forty-fourth sessions; `spec/play.md`, the forty-fourth-session step): the line's words
moved to `fo4_play::words` and `route_walk` has a sloppy person who sees only them (`FO4_ROUTE_WALK_SLOPPY=1`: reads
every 2 to 4 s, turns in 15-degree look steps, presses of 0.5 to 6 s, a turn's distance walked over by up to its
whole, the words obeyed literally by `words::reading`). Seeds 1 to 10, 720 s: round 45's line 9 of 10 arrive (median
265.2 s; `turn back` read 54 times, 38 side flips) from the fork and 8 of 10 (126.5 s; 27, 18) from the lift; this
round's 10 of 10 (225.6 s; 31, 18) and 7 of 10 (135.4 s; 242, 217 of them one walk standing wedged; 23). It does not
reproduce the 44th F's 13 minutes: that record holds 48.6 s of the forward key in 798 s, an action every 10 s or more.
Along the 44th F's path the shown way gave way 21 times (the feet 96 to 1725 units off it, the newer way as long or
longer in 14); it now also stays up to 400 units off while not clearly beaten and its rest walks
(`route::keeps_shown_far`): 7 times on the same path. A turn of more than 45 degrees is said after its distance (`then
turn left`). A slide along a wall over presses is a hold (`walker::Slide`): the 44th B's record read headless says
`blocked - ahead - back off 130 units, then on the right, ...` at two of its three wall contacts. Narrow ground with a
drop on both sides is said like water (`narrow crossing N units ahead`; `Walker::narrows`); the footbridge past the
44th L's creek is found, the person had left the way there. Where no side passes and no step back walks, the way out
by turning is said; a side met at once counts as tried. The 44th sessions' three records replay SAME (6 of 7 files,
`play.txt` without timings). Next: the lift's pockets (the sloppy person's stalls from the lift: the way's hold 50 to
200 units ahead with no side, walked into again after each back-off, and `go round on the left` where the walker's own
probe passes and the walker, wedged, does not move; 7 of 10 arrive from the lift), the first cue after a later start
(`turn back` with the way behind the facing), the hand-over memory peak (not measured this round), a person to play
the new words.

Forty-fifth-round fixes (the forty-third sessions; `spec/play.md`, the forty-third-session step): travel got worse
on round 44, and the cause is its steered pass in the way's check (`a710bda`): a leg the straight walk slid
off passed when a steered copy got through, the gap was not kept as refused, and by the wooden bridge the 43rd F's
record reads `turn back` twice with round 44's build where round 43's and this one say `next turn 600 units left`
(`route_walk` record reads, `FO4_ROUTE_WALK_RECORD=1`). Taken back; the headless walks from the fork and the lift are
round 43's again to the tenth of a second. A side said at a hold is one the walker's own collision test passes from
its feet (`Walker::go_round`; `Room::Back`: `back off 200 units` where none does), the held cue says it first and keeps
it at the same obstacle until it was tried (`play::go_round_kept`), and water the way crosses before its next turn is
said (`route::crossing_ahead`). Next: the side flips (one of the nine sampled was the same turn read to its other side,
six were turns renamed by a newer way along a bend), the first cue after a later start (`turn back` while the target
and every way lie behind the record's facing), the peak at the later start's hand-over load, the lower end of the
first lift ride, a person to play the new words.

Forty-fourth-round fixes (the forty-second sessions; `spec/play.md`, the forty-second-session step): every hold the
line says carries a side. The 42nd L's `held 78 units ahead` with no side at the lift yard's torn fence opening was a
place the check's straight walk slid off at the opening's post, said again after the feet had passed it; a leg refused
for a slide is now walked again by a copy steered toward its end (taken back in round 45), a hold
behind the feet is not said (`route::hold_ahead`), the walk round a hold also begins further back, steps wider and
slides past (`room_plans_back`, `ROOM_ASIDE`, `room_by_slide`), and where nothing passes the side whose walks got
farther is said to try (replaced in round 45 by `Walker::go_round`). A hold says where it lies from the facing
(`play::hold_where`; the 42nd F pressed W into a corner reading `held 121 units ahead` with the place behind it). At the
house's shut front door the line said `talk to someone`: under `play_objective_waits_scene_lines_v1`
(`--play-objective-waits-scene-lines`) a stage only a scene's line sets waits on no act of the person's and the stages
read go on to the door (`use NAME 214 units ahead, bear right` at the same second). The stand-in has hands and feet.
A later start's seek loads no cell for the window (`PlayRun::seek_skips_loads`): at the fork's later start the footprint
stayed at or under 4129 MB through the seek (round 43: up to 5110 MB) and stood at 4173 MB after it (4815 MB), but the
peak, 5296 MB, now comes at the hand-over's one load (round 43: 5154 MB). Cutting the way's jogs was tried and taken back
(the lift's walks were held more); the headless walks' left and right flips within 300 units walked are 10, 11, 14 from
the fork and 8, 4, 4 from the lift (round 43: 13, 11, 11 and 11, 4, 4). Next: the jogs and `turn back` past the yard
(the line still names short turns a person stopping beside them reads to the other side), the peak at the later start's
hand-over load, the lower end of the first lift ride, a person to play the new holds and the door.

Forty-second-round fixes (the fortieth sessions; `spec/play.md`, the fortieth-session step): after both later
starts of the 40th sessions the objective line, the E prompt and the cast never came back. The window's own reading of
the run waited while the run's second stood short of the start's, and that second moves only at the run's events: with
nothing due where the person stood or walked it stayed at its last event (3205.904 of 3206 s). The wait is now judged
by the input handed to the run (`play::seek_waits`). A hold that is a shut door the person opens is said `a door N
units ahead, open it` (`play::hold_is_door`; the 40th B took `held` at the shut front door for blocked and went to the
kitchen's back, a static model with no door record). The quiet stand-in's limbs are apart and darker in profile
(`fo4_render::timeline::FigurePart`). Next: the pocket past the back yard (still open: every way asked there runs
through a place blocked at the feet that the search keeps, the start's triangles within `route::START_KEPT`), the
later start's seek time (measured alone: about 280 to 350 wall s to 3206 s, the walker about 65 to 70 s of it and
the run's scripts, scenes and link the rest, near the headless replay's 197 s for the whole session; the link's
timeline reads were not the cost: a quiet link was tried and taken back),
the lower end of the first lift ride, a person to play the fork's return and the yard with the line back, and round
41's leftovers.

Forty-first-round fixes (the thirty-ninth sessions; `spec/play.md`, the thirty-ninth-session step): read along the
39th B's own path, every request by the fenced back yard was refused at the same places and searched round only its
own, so the line led back into the yard; the session now keeps the refused places of a space and leaves them out of
every later request (`route::Refused`, not an actor's or a door's), a hold with no side is never said with `turn back`, the shown way
stays over a newer answer that is not shorter or whose ways were all refused (`route::keeps_shown_over`), short legs fold into the next turn
(`route::next_turn`), and a held place is said until passed (`route::HoldSaid`, `play::hold_kept`). A later start
draws only `preparing: S of T s` until the hand-over and holds the clock there until a key, the window-only work waits
for the second (`play::FromStage`, `play::SeekCost`). The quiet stand-in is a person shape of our own boxes, scaled by
the placement (`fo4_render::timeline::figure_boxes`). `route_walk` counts side cues that flip after being obeyed and reads the line along a
record (`FO4_ROUTE_WALK_RECORD`). Next: a pocket past the back yard where the headless person (door walk, seed 1; round 40's choices held seed 3 at
the same place) stands from about 670 s to the end, every way asked there running through a place blocked 80 units
from the feet that the search keeps (the walker's own triangles); the lower end of the first lift ride (the disk
drawn over the eye half a second after the change of space, not explained by the published parts' boxes), a person to play the yard and the fork's return with these, the first house's
repeated activation cue, the vault landing cue into an upright, the house cue round furniture, the lower-town load
peaks (about 4.8 to 4.9 GB in the 39th sessions), and round 34's leftovers.

Fortieth-round fixes (the thirty-eighth sessions; `spec/play.md`, the thirty-eighth-session step): the line turned
back on the approach to the first bridge and on the checkpoint hill because the aid pointed at the nearest of the
objective's targets whatever their stored conditions; a target whose stage-done conditions are false for the run is
now passed over (`play_objective_target_conditions_v1`, `--play-objective-target-conditions`). A refusal at the
walker's feet is said, not searched round, each request searches round its own refused places, and a detour past
twice the shortest refused way is not shown (`play::search_round`, `play::detour_instead`); a held place's side counts
only where the walk round rejoins the way (`Walker::room_beside`). With no objective to point at, a distance the run's
scripts registered with the player is said as the step into it (`play_objective_distance_registration_v1`,
`--play-objective-distance`; the first lift's disk). With `--timeline-quiet-markers` the stand-in faced near is named
from the records. `--play-keys-after FILE --play-from SECONDS` starts a person's session later in the story.
`route_walk` follows the status line's objective (`FO4_ROUTE_WALK_OBJECTIVE`) and counts reversals. Next: the
barricades before the checkpoint (the stored meshes run through gaps their collision closes: a headless person
following the line is held there), the first house's repeated activation cue, the house interior's cues round
furniture, the window's load peaks (5.11 GB on the 37th A's record), and round 34's leftovers.

Thirty-ninth-round fixes (the thirty-seventh sessions; `spec/play.md`, the thirty-seventh-session step): the way's
check refused legs the walker walks for its own tick budget (`controller::WALK_PROBE_LEG_TIMES`,
`WALK_PROBE_SLACK_TICKS`), and of every refused way the last searched was shown: north of the lift yard that led
back past the booth. The way is asked again after a ride and where the walker is held (`play::route_renew`), the
best of the refused ways is shown (`walker::best_refused`), a newer way that turns back does not replace a leg that
walks (`Walker::keeps_leg`); a held place is said within 600 units, counted down, with a side only where a walk
round it finds room (`Walker::room_beside`); `route_walk` has a person who follows the line with a person's errors
(`FO4_ROUTE_WALK_PERSON`), `mesh_join_probe` checks the stored meshes along a track (the fence gap's slope is not
joined). The stand-in for an actor the build cannot draw is a slim grey post (`--timeline-quiet-markers`); the waits'
line names the nearest place it waits for; a play load's textures take the GPU images of those drawn with the same content, and its mesh data moves into its upload. Next: the closet door of the
house hall (an animated door the drawing refuses, `nif_controller_rest_manager_idle_v1`, not held, so not drawn),
the actor at the home marker (its base and race name no skin and it declares no outfit: drawn as the stand-in), the window's load peaks that remain (5.11 GB on the 37th A's record, the data thread's own work at two loads
within two seconds), the run's
crossings at changes of space, and round 34's leftovers (the channel's way out on foot, the parked car, the cone and
the camera, the control-stairs snag, the cafeteria jamb, sofa and crib slide, the containers, the pod drawn open, the
nursery's reach, the opposite pod).

Thirty-eighth-round fixes (the thirty-sixth sessions; `spec/play.md`, the thirty-sixth-session step): the run, the
walker's build-ahead thread, the way's search and the window's play data thread share one store and archive index
(`fo4_plugin::shared`; `Budget` counts atomic, sources `Send + Sync`); the kept files and models of squares left
behind leave by age (`Assets::age_kept`, `load::KEPT_LOADS`, `world::KEPT_GRAPH_BUILDS`); the timeline the window
reads on the run's thread keeps its record reads (`Recorder::finish`); a slow slice of the run's thread says where its
time went (error stream); the shown way keeps its corners a walker's width clear of solids, weighs the meshes' border,
cuts loops and is checked with a slide of one radius (`Walker::settle_way`); a held way says the side to pass; the
status line wraps to two lines; the waits' line names one act, the subject's kind and a door's state, or what it
waits for in general words; a hold's side is said from the view it began with. Next: the run's crossings at changes
of space (the walker's world swap, 1.5 to 5 s, while the window holds for the other space anyway), the timeline's
read on the run's thread if it still stands the clock, the load's transient peak (two scenes drawn while one loads),
and round 34's leftovers (the channel's way out on foot, the parked car, the cone and the camera, the control-stairs
snag, the cafeteria jamb, sofa and crib slide, the containers, the pod drawn open, the nursery's reach, the opposite
pod).

Thirty-seventh-round fixes (the thirty-fifth sessions; `spec/play.md`, the thirty-fifth-session step): a load,
upload or spawn of a cell in the space the window draws no longer stands the play clock (`gpu::drawing_holds`; viewer
policy, the run unchanged), the cells drawn before stay in the picture meanwhile, a scene's meshes upload a batch a
frame; the walker's walking worlds start from the asset graph the build before read (`fo4_play::world::KeptGraph`; a
town square from 4.5-6.5 s to 1.2-1.7 s, the same world) and are all built on the ahead thread, the squares beyond
both near edges and the corner asked ahead; the load doors' cells are found without a key per placement. The waits'
rows are built by the viewer run again as a process of its own (`--play-waits-rows`), the window keeping the rows
(`fo4_play::waits::Rows`). The objective aid's way is checked against the walking world before it is shown
(`Walker::check_way`), searched round the places it refuses (`route::Ask::avoid`) and, under
`play_objective_route_water_flag_v1` (`--play-objective-route-dry`, in the preset), over dry ground (byte 16's bit 2
of a stored triangle read as water, `nav_flag_probe`); turns behind or sharp are said plainly, the last words stay
with `(updating)` while the walker builds. The held cue's side is said from the view, `ahead` within 30 degrees; the
kind word comes from whether the piece moves; at the target only what stands within 512 units is named, never a bare
`it`. The checkpoint gate's leaf static has its own collision out while the marker boxes meeting it are down
(`play_static_leaf_collision_follows_drawing_v1`, `--play-static-leaf-collision`, in the preset). Next: share one
set of records between the ahead thread and the route's thread (each keeps its own, about 0.8 and 0.4 GB); the
dream's cell ahead of the sit; the drawing's caches against the session's length; the leftovers of round 34 (the
channel's way out on foot, the parked car, the cone and the camera, the control-stairs snag, the containers, the
cafeteria jamb, sofa and crib slide, the pod drawn open, the nursery's reach, the opposite pod).

Thirty-sixth-round fixes (the thirty-fourth sessions; `spec/play.md`, the thirty-fourth-session step): under the
objective aid the line names the next turn of the way over the navigation meshes the records store, with the
straight distance beside it and the way left (`--play-objective-route`, `play_objective_route_navmesh_v1`, pending,
in the preset; `fo4_play::route`, its search on a thread of its own; `route_census` prints what the meshes give along
a play track). Within 512 units of the target the line names what the quest's next stages wait for, from the
stage-setter table (`--play-objective-waits`, `play_objective_waits_setters_v1`; `fo4_play::waits`, the table built
once on a thread of its own; `waits_probe`). The held cue's side is that of the contact most against the walk, with
a generic kind word from the holding reference's record type. Found, not changed: the checkpoint gate's leaf
static stores an empty `ONAM` and an `XACT` word on its reference, and its own collision at the stored pose holds
the walker while the leaf is drawn open; the asked-again ending is said only for trigger volumes, never at an
activation. Next: make the leaf static's collision follow its drawn pose under one pending rule (the walking world
of `fo4_play` must take the static leaves' poses as the window does); load the drawing of the square ahead on the
data thread and upload it in slices; read the dream's cell ahead of the sit; the channel under the footbridge; the
rest of round 34's leftovers.

Thirty-fifth-round fixes (the thirty-third sessions; `spec/play.md`, the thirty-third-session step): the
status line points at the displayed objective's target when nothing else holds it (`--play-objective-aim`,
`play_objective_target_nearest_v1`, pending, in the preset): the objective's QSTA targets, the reference each alias
holds in the run (`fo4_vm::quest::Quests::alias_holds`, read only), the nearest in the walker's space, else the
load door one XTEL links toward it, else `elsewhere` (`fo4_play::objective`; `objective_probe` prints what the
records store). The prewar run displays no objective before the vault; there the asked-again cue now ends with
`- walk in there again`. The held cue names the side of the wall contact from the view (`blocked - at your left`),
said again as the view turns. Below the water's stored height the whole frame is tinted in the surface's colour
(GPU quad and CPU blend agree). The window's load and the walking world choose references about a cell by one
function (`fo4_scene::grid::absorb_about`), and a synthetic follow-grid walk finds at its end what a fresh load
there holds. Measured, not changed: at the first bridge the window's drawing load is 0.89 s (neighbours 0.11,
references 0.31, draw list 0.24) and its upload 0.22 s while the run waits; entering the dream the load is 4.70 s,
4.16 s of it the interior cell's own models (3.17 s inflating archive files the 1 GiB file cache no longer held).
Next: load the drawing of the square ahead on the data thread and upload it in slices, so the run need not wait
at a crossing; read the dream's cell ahead of the sit; the checkpoint gate's leaf (drawn open, its collision at the stored
pose), the channel's way out; the leftovers of round 34. The lower town's stop was a sunk car drawn and solid
alike (the walker stood on it).

Thirty-fourth-round fixes (the thirty-second sessions; `spec/play.md`, the thirty-second-session step): the
river's straight seams were the terrain's texture passes sorted with the water by each mesh's middle (a quadrant's
pass nearer than the water square's middle added its texture over the water); the passes now come before every
other blended surface, on the GPU and in the CPU frame (no rule; every loaded square there stores the same height).
`blocked - low obstacle` now follows the highest contact (`fo4_walk::WorldSet::highest_steep_touch`,
`fo4_play::walker::held_top`) and a knee's 36 units (`hud::HELD_LOW`): the barricade's rail and the crane yard's
machine reach 85 to 100 units and read `blocked`, the bank's lip 31. The rails "missing after a load" were drawn
beside the eye, out of the frame; the missing road over pale ground is the prewar worldspace's data. `--play-build-ahead`
(in the preset, no rule) builds the walking world of the square the walker nears on a thread of its own and hands
it over at the crossing: the same world, the same run; replayed in the window the play clock stood at the first
bridge's crossing 4.0 s (B) and 5.5 s (A) before, 1.2 s after, the rest the window's drawing load and upload
(`fo4_play::ahead`). Headless replays run faster than the clock, so there the thread is often still building. Next: load the drawing of the square ahead on
the window's data thread too (the window's 1.7 s load and 0.4 s upload still stand at a crossing), the dream's
hold (a sit, not a grid crossing), the way out of the channel and the lower town's footings (not probed), the
parked car's height, the cone at the camera, the containers, the pod drawn open.

Thirty-third-round fixes (the thirty-first sessions): the held cue was on in the live window at every push the
person reported (the window log names the status line's causes at each change), but the person looked 3.5 to 6 s
after letting go, past the 2 s it stayed, and one push held the walker under the second it took: it now says
`blocked` after half a second, stays up to 8 s while the walker stands there, and has a row of its own below the
objective (a live window with injected keys at the control stairs shows it during and after the hold). The ground
that ended before the ruined town was the prewar worldspace's data: the next square's cell stores no LAND; the
follow grid had loaded it. `--play-land-edge` (`play_walk_held_at_land_edge_v1`, in the preset) holds the walker at
such an edge with `blocked - no ground beyond`. `fo4-view --draw-water` (`cell_water_height_plane_v1`, in the preset)
draws a flat translucent square at each loaded cell's stored water height (XCLW); the water type's colours, the
world's default water height and placed water planes are not read, walking is unchanged. Probed, not changed: the
bridge approach's and the house street's walker columns all stand on terrain (no gap in the walking world); the
street's road is not a placed reference there and the parked car's bounds stand some tens of units above the
terrain. Measured, not changed: at the first bridge the walker's walking world took 3.5 s (warm process) and the
window's drawing load 1.7 s plus 0.4 s of upload while the play clock stood. Next: build the next square's walking
world ahead on its own thread when the walker nears a square's edge (the clock then need not stand), upload a
square's draws in slices; the water type's colours (WATR, no public layout read yet); placed water planes; the
cone that clips the camera when looked down at; the parked cars' height; the containers' fields.

Thirty-second-round fixes (the thirtieth sessions): the platform cue reads a part's visible motion (a held pose's
keys repeat with noise) and speaks only of the part carrying the walker: moving, starting in N s, ready, else
nothing (`Platform::carried_moving`, `carried_starts`, `carried_until`; `play_run --play-report-platforms` logs it).
The title names the eye the frame draws from (it lagged a frame at the cut onto the rising surface deck). A movable
static at most 64 units along each axis has no collision under `--play-light-movables`
(`play_light_movable_static_passed_v1`, in the preset; the limit stands in for a mass this project does not read):
the walker passes the cone on the line to the lift's apron and the one by the barricade's rail; the crate beside the
first still stops it. `--play-held-cue` (in the preset, a viewer aid) says `blocked` (`- low obstacle` under 48
units) after a second held against a shape. Measured, not changed: the dream's and the first bridge's holds are
mostly the walking world's scene load (4.6 of 7.4 s, 8.0 of 9.2 s headless), not its collision models. Next: a
loader kept across walking world builds (the grid squares a build shares with the one before), the containers'
fields, the water planes, the player's pod drawn open, the town's creatures and the far road, the route from the
lift's apron over the bridges to the waterline and back to the house street (replayed past the 30th session's
end).

Thirty-first-round fixes (the twenty-ninth sessions): the new stops on clear ground are not round 30's step
look-ahead: the same record replayed with `--play-step-lookahead` off stops at the same three places within a unit,
each a drawn shape below the eye's frame (a 45-unit movable static wedging the walker against a barrier's rail or a
crate, a rock's mesh sliding it into a 52-degree terrain slope); nothing changed for them. The stop on the line to
the control-room stairs is the same kind: the vault table round 30 called invisible is drawn where its collision
stands (a narrow panel 72 units high, seen when the eye looks down; its texture's alpha passes the test on 99.7% of
its texels, so round 30's alpha reading is refuted); nothing changed. The eye's drop back into the shaft after the
first daylight was the handoff: the door to the surface puts the walker where the lift's deck arrives at its rise's
last key while the deck is still at the shaft's bottom; `--play-elevator-door-arrival`
(`play_elevator_door_arrival_on_ride_v1`, in the preset) puts the walker on the deck where it stands and it rides up
(the 29th A replayed: the same 274 stages, the eye rising without a drop). The platform cue on a settled deck read
the end of the deck's whole sequence (the grille's column still moving); it now counts the carrying part's own
motion (`Platform::carried_until`). Next: a status cue when the walker is held by a shape below the eye's frame (the
three stops above and the table), the containers' fields (drawing and collision together), the water planes, the
player's pod drawn open, a memo of parsed collision models for the dream's hold.

The opening run is now visible (`spec/timeline.md`), and since the cast step its people appear as people. `quest_run new-game --timeline FILE` writes what the run
did, second by second, in a neutral versioned text file (track points with their cells, actor places with the
rule or assumption behind each, references enabled, disabled and moved, scene lines with speaker, seconds and
text, stages, objectives); the writer only reads the run, so every other output stays byte for byte. The CPU
render and the headless viewer draw "the run at second S" from it (`--timeline FILE --at S --eye-height H`,
CELL `-`): the player's cell, the run's visibility changes and moves under pending rules, actors as
placeholder markers, the camera on the track (caller's eye height, looking along the track's movement) and an
overlay text beside the frame. A contact sheet of 13 frames along the 86-stage run (local only) shows the
house, the walk outside, the vault entrance with its crowd and the cryopods.

Cast step: with `--timeline-cast` (render and fo4-view) the actors a frame places are drawn as their skinned
characters in the skeleton's rest pose at the run's place, a marker only where an actor cannot be drawn, with
the reason in the overlay; facing from the data only (the stored rotation, `timeline_actor_stored_rotation_v1`,
or with `--timeline-target-rotation` the rotation of the one reference at a moved actor's place); a bone the
skeleton lacks skinned at its bind transform with `--actor-missing-bone-bind`. The 44 actors outside whose
presence was undecided are one class (own flag 0x800 agreeing with an opposite link under an enabled static
root; `spec/timeline-cast-census.txt`), decided by `--timeline-child-flag-agrees`
(`xesp_child_flag_agrees_chain_v1`) together with `--timeline-nowait`. The camera can look at a point, the
nearest drawn actor or the line's speaker (`--look-at`, `--look-at-actor`; presentation). On the contact
sheet with every switch on: 63 distinct actors as characters, 13 as markers; in the vault 23 characters and 6
markers where there were 24 markers; outside after the alarm 35 to 37 characters where there were 4 markers.
CPU and viewer agree (coverage 1.000000, same tag on every pixel at 560 s; a synthetic GPU test).

What the frames show is missing, in order of what blocks a playable opening:

1. Input instead of a file (live window step, `spec/play.md`, `crates/fo4-play`): the run is now stepped by
   input. The run is `fo4-vm`'s library run (`fo4_vm::run`, `quest_run`'s code; the example is a thin
   caller), its clock loop stepped with a horizon (`NewGame::advance_to`), the track folded point by point; a
   scripted input drives the walker over the start cell's collision (`play_run`) and its feet feed the run,
   E's ray activates what it meets (`--play-pick-bounds` for references with no collision, the front door
   among them). Checks: the run's own track replayed in slices gives `quest_run`'s outputs byte for byte on
   the first minute and with the whole furthest run in one slice; in 0.05 s slices the furthest run differs
   only by two waits logged when a scene waiting on a distance condition is offered again (every stage at the
   same second), and with `--play-recheck-marks` (the waiting scenes' marks computed again instead) by
   nothing: census, names, both next-blocker files and timeline byte for byte. The first minute walked: the same 160 stages in the same order, 10 of them 0.014 s later
   (the walker's capsule slides near one corner). The window (`fo4-view --play-run`, `--features
   script-event`) feeds the same loop from the keyboard and mouse, subtitles in the title bar; it has not
   been opened by anyone. Live world step: behind switches the walking world follows the run's Enable,
   Disable and moves each slice as a timeline frame does (`--play-live-world`; the window hides, shows and
   moves the drawn references too, not opened), a load door the activation meets takes the walker into its
   destination's walking world (`--play-load-doors`, checked on a postwar exterior door into its interior),
   the run reads triggers and actors about the walker (`--play-region-walker`), and the walking world follows
   the walker over the grid (`--play-follow-grid`). Doors: the data as read gives no door collision
   (`spec/door-census.txt`), so no plain door reading was implemented. The opening walked headless reaches
   the vault: 197 of the recorded run's 202 stages to 480 s in the same order, then the walker falls into the
   elevator shaft at 416.5 s (the platform has no placed collision). Next: the elevator platforms (their
   collision and their ride), moving collision with a node; the lines' audio. Run library step: the run's
   cost fell from 232 s to 51 to 72 s of wall time for the 480 s of input on this machine (stored positions,
   placements' cells, globals and bases read once; `spec/play.md`, Costs), now mostly the walking world's
   rebuilds about the walker (`--play-follow-grid`, decompressing the cells' models) and the condition
   evaluator's line choices: about real time over this walk headless, not yet in a window.
   elevator shaft at 416.5 s (the platform has no placed collision). Seen step: the shaft is an animated
   activator whose collision is refused with the walkway's static; placed as stored and split by the nodes its
   descent sequence moves (`spec/walk.md`, Platforms) they hold the walker on the platform at the top and carry
   it down 4,140 units from the second the run enters the descent's state (`ride_check`, headless; the second
   taken from the run's names file). Next: `fo4-play` building those pieces and starting the ride from the
   run's state (request in `spec/play.md`, The elevator ride), the timeline recording sequence starts, the
   load door at the shaft's bottom (faces step: the boxes' presence from the run's frame and the rider passing
   the terrain below the shaft are read behind `ride_check` switches, `spec/walk.md`, The ride's loose ends); the run's cost (`fo4-vm`'s distance dues search
   taken from the run's names file). Third fight step: `fo4-play` builds those pieces and rides them from the
   run's state (`--play-elevator`, `--play-elevator-also`, `--play-elevator-door`; `spec/play.md`, The elevator
   ride): the opening walked headless now matches the recorded run's **204 of 204 stages to 500 s** in the same
   order, rides down both elevators into the vault, then falls at about 520 s walking off the interior platform.
   Next: what is missing between the interior platform and the vault's floor, the enable state of
   collision-marker boxes, the elevator in the window; the run's cost (`fo4-vm`'s distance dues search
   every placement each turn: 407 s for 480 s of input); the lines' audio; then the library run in `fo4-vm`
   (`spec/play.md`, Request) so `fo4-play` stops compiling the example.
   Window step: the window runs the opening without a person. `fo4-view --play-run FILE --play-input INPUT`
   takes every `play_run` play option through one structure (`apps/fo4-view/src/play_switches.rs`, until
   `fo4-play` offers the parser in its library: requested), drives the run with `play_run`'s walker on the run's
   thread held to the window's clock, stands the camera at the walker's eye, loads the cell the walker's walking
   world was last built about at each change of space (11 loads on the opening, 4 to 7 s each, the run waiting)
   and writes the window's frames (`--play-shots DIR --play-shot-every S`). With the exit step's switches and
   input its outputs equal the headless run's byte for byte (track, censuses, names, next blockers, timeline: 276
   stages to 1,000 s); about 20 minutes of wall clock for the 1,015 s of input, 60 frames a second (median) on
   this machine. What the frames show (black sky, the elevators and doors not moving or not drawn, people in the
   rest pose, a fall into the void while the run seats the player in the cryo pod's cell) is in the window
   step's notes. The stop at 998 s, measured against the navigation meshes: the walker stands where no navmesh
   triangle lies, under a face of about 80 units whose top agrees with the navmesh within 3 units; it left the
   navmesh's heights about 2 s before, where a placed rock's collision ends in a 58-unit drop and the navmesh
   comes down at 38.8 degrees. The 45-degree limit was not changed: a higher one would not climb that face.
   Next: waypoints that keep to the navmesh's heights (or the rock's edge read against the navmesh), the drawn
   platforms moving with their collision (request to `fo4-play` for the platforms' motions), the walker's state
   read from `fo4-play` instead of its log, a sky.
2. Characters stand in the rest pose (arms out) and do not move between the run's places. Next: the run's
   animation events and packages to clips (the character graph classes the readers do not read yet,
   `spec/character-graph-census.txt`), a walk between places. 13 actors are still markers: 9 whose outfit
   cites a texture path the archives refuse with a missing texture (the whole actor is blocked; a rule that
   leaves only that surface out would draw them), 2 with effect-shader controllers run by a manager, 1 with
   a transform controller in its model, 1 with no skin and no outfit (not a character model).
3. The camera is the caller's: by default it looks along the last move and often faces a wall; with
   `--look-at-actor speaker` it looks at the speaker or the nearest drawn actor, which can still be behind a
   wall (no visibility test). The player has no facing in the run. The elevator second (505 s) still rides a
   straight line outside the geometry: the data holds the platform (an activator with NIF controller
   sequences and a behaviour graph), but the run records no event that starts it, and a sequence player,
   skinned non-actor models and riding a moving node are missing (`spec/timeline.md`, The elevator second).
   Faces step: the outside elevator's shaft model is drawn by its skinned shapes on its own nodes
   (`--timeline-ride-model`) and its platform at the descent's place from the caller's start second
   (`--timeline-ride SEQUENCE,START`; `spec/timeline.md`, Drawing the shaft and the ride); its lights and
   effects are left out; 322 models of the placed kinds are skinned the same way and still refused elsewhere.
   Poses step: `--skinned-models-own-nodes` draws every placement a frame refuses for its skin that way (on the six
   sheet seconds 182 of 197 such placements drawn; census of the 322 models by what moves their bones in
   `spec/poses-census.txt`, section 3); the shaft's two rigid effect shapes, visibility controller and material swap
   stay out (no pure format reading draws them). The viewer's block bound is 640 MiB and a path kept under both
   texture caps at one level is kept once (`spec/render.md`, Viewer block memory of a crowded frame): the town
   frames draw at the default caps.
4. Sound: the run times lines by their voice files but nothing plays them.
5. Lighting and sky (light step, `spec/light.md`): behind nine switches, off by default, frames are lit from the
   data under pending rules (interior cell light and its template's inherited fields, placed lights as points,
   fog; outside, the climate's one weather at the caller's `--assume-hour`: sky gradient, ambient cube, fog).
   Seen step: behind switches an exposure from the light on what the camera sees (`--exposure-eye`), the image
   space's white, cinematic values and tint (`--exposure-white`, `--exposure-cinematic`; labels are prior
   knowledge) and vertex normals (`--light-vertex-normals`): the vault at 560 s reads (scale 0.654), CPU and
   viewer agree. What is still wrong: no normal maps, specular or shadows, no sun or moon light (the data stores
   no direction for it), no clouds, spots drawn as points, no bloom or adaptation over time; the exposure's
   measure is chosen. Next: the light bench of `spec/light-measurement.md` would settle the falloff, a
   measurement of the game's response the exposure.
6. The run itself stops at stage 1000 (Script VM and quests, above).
7. Screens (menus step, `spec/ui.md`, `crates/fo4-ui`): every interface movie (344, all zlib, every tag parsed)
   is read by a bounded reader over the `swf` crate, counted (`spec/ui-census.txt`), and drawn as a static
   first frame (shapes and sprites, `ui_frame`, pictures in the notes only). A static reading of the dialogue
   and heads-up screens' AVM2 code (`ui_host`, `spec/ui-host.txt`) finds the one member the host fills, the
   three functions the dialogue movie calls on it, its eleven entry points and the subtitle component's two
   text fields the host writes by placement path; `spec/ui.md` says what a host must give the dialogue screen
   for the four choices `fo4-vm` already holds, under eight pending rules. Next, in order: a way for a
   stepping caller to give `fo4-vm`'s scene clock the player's choice at run time (today only
   `--assume-player-choice`); the player line's prompt text read by `fo4-plugin`; then either an AVM2 player
   of the project's own for these two movies (display list over time, text fields, the host member) or a
   drawn dialogue overlay in the window that follows the same protocol; the inventory, container and wrist
   device screens after that.

## Measurements wanted

Each pending rule's row in `spec/hypotheses.tsv` says what observation of the running game would settle it.
A contribution that records such a measurement (method, game version, what was seen) is as useful as code.

### Next alias batch (2026-12-13)

`quest_collection_alias_location_placed_v1` (pending, observed by CF15 in 12 of 14 aliases after the fact) goes into
the next batch that reads aliases, as a pre-registered confirmation: collection aliases of the same kind not among
CF15's 14, members predicted by the reading and hashed before the run, the two exception kinds CF15 showed counted
apart. CF16 is not an alias batch and its pre-registration is pinned, so it does not carry it. No engine behaviour
reads the rule until then. CF17 is that batch, with the one-row reading at new points (each predicted reference
read apart), the created references with `quest_alias_created_reference_base_v1` (pending, CF15's observation) and
the start-state block SAS. `quest_alias_location_ref_distinct_v1` stays out: every start-game case was read by CF15
or earlier, and the only aliases left are in quests with a story event and scripts, which no batch starts.

CF17 ran on 2026-12-13: the created reference, its base and actors alive at the start confirmed; the one-row fill
as first stated and the placed collection reading refuted; persistent references in the square left open. Read after
the run, not judged: every location of CF15's and CF17's collection and placed aliases holds its rows in the added
list ACSR, which no reader of ours reads (`quest_location_special_refs_added_v1`,
`quest_collection_alias_location_rows_v2`, pending); and the one-row fill's three empty aliases are references that
start disabled through their chain under aliases without flag 0x80 (`quest_alias_location_ref_v2`, pending). The
next alias batch pre-registers both lists and the start states the 60 judged aliases did not separate.

### Damage batch (2026-12-13)

CF14's version 3 ran on 2026-12-13: on the player, the formula at another D, the reduction's bounds and the losses
taken as damage confirmed; IsDead after deaths raised by Kill and an effect list on another actor's health
confirmed; a dead actor drawn lying where it stood refuted (two of three bodies 98 and 103 units away 30 s later).
The formula outside DM1 is held under the measured preset for the targets no hit read. Left pending: the hit event
of a computed hit, death by a hit, armour on an actor and the perk sites. No hit reached an actor: a victim armed
itself and killed the attacker before it was made cowardly, and the player's two weapons of that input never hit
through `Weapon.Fire` (0 of 163 shots over every run), while three other weapons hit 63 to 98 percent of theirs.
Hits by an actor on another actor (the formula outside DM1 on a target other than the player, the hit event on an
actor, the perk on an actor's hit) wait for a test plugin's cell of our own: in the test cells of the game, a
victim found a weapon to pick up and the melee route failed in all three versions. CF14's version 4 is designed to
read the other four rules by the player's shots alone.

### Inventory batch (2026-12-13)

CF18 ran on 2026-12-13: the item and equip natives, the player's carried weight (MISC, ARMO, ALCH), a caller's set
count by additem and leveled item lists into a container at levels 1 and 20 confirmed. Under the measured preset
`--inventories` answers by them now and still holds the start records, the unopened container counts and
GetItemCount's condition (pending); `--set-item-count` waits for the removeitem half. Start-game quests stay pending: 61 of 64 quests with the
bit ran, and the 3 others each stop themselves at their start-up stage, which a run that reads whether the start-up
stage is done (or leaves such quests out) can separate.

### Start quests, unopened containers and actor positions (2026-12-13)

CF22 ran on 2026-12-13 (367 of 367 probe calls, reads only at the level-1 save): a placed container's fixed entries at
their record's counts (31 entries of 19 containers, the control item 0 in 19 of 19) and a never-opened container's
counts with an empty listing (19 of 19) confirmed. The start rule was split by holder: its container half
(`inventory_start_container_records_v1`) is supported and its actor and player half (`inventory_start_records_v1`, not
read by CF22) stays pending; under the measured preset `--inventories` answers a placed container's counts and leaves an
actor's and the player's open. Two rules stayed
inconclusive and pending, each with a reading written after the data as its own pending row: a quest with DNAM bit 0
runs unless a function its start runs calls Stop, Reset or CompleteQuest (`quest_start_game_enabled_v2`; the one quest
of 186 that did not run stops itself in its own script's OnQuestInit), and an actor stands at its record's position
when no package of the master package template is in its packages or default package list
(`world_actor_placed_position_v2`; the 18 of 72 that stood elsewhere all have one, 5 more with it stood still). Both
wait for a pre-registered run on new quests and new actors (CF25).

### Hit events, death by a hit and the ACBS bit (2026-12-13)

CF14's version 5 ran on 2026-12-13 (209 of 209 probe calls) on victim bases without ACBS bit 0x20000000: one OnHit
naming the player per shot that lowered an actor's health (31 of 33; the 2 others were killing shots with two events
each) and death by a hit to 0 health (3 of 3, at the pre-registered minimum) confirmed, so `--damage-events` and
`--damage-death-by-hit` answer unheld under the measured preset. The bit (`damage_acbs_bit29_no_shot_hit_v1`, no engine
behaviour) read 0 of 18 shots lowering health over 3 bases with it and 18 of 18 over 3 without it, but the pair's base
without it landed 3 of 10, below its gate: not judged. The armour sum and the perk sites stayed pending: 4 shots per
point landed too few hits in one loss class (full or half). Every control point with a value follows the player's shot
model (`damage_player_shot_factor_two_v1`) within 0.001. A version 6 (confirm-33) reads only what version 5 could not:
12 shots per point, the two loss classes judged by class, the victim's resistances read after equipping as the expected
value, a position read before each volley, and the bit on new bases at 10 shots each.

### Ammo draws, first-forms and the caller's set count (2026-12-14)

CF20's part W ran on Windows on 2026-12-14 (105 of 105 probe calls, the probe's revision 3 passing 23 of 23 known-case
checks). Supported: a listed weapon's ammo as two draws of its list and a direct one as one (no switch of its own: the
AM1 rows of `--item-weapon-ammo-list`); LVLM's first-forms on 8 of 8 lists against the 5 variants they separate; the
larger of two draws for a weapon an actor's own record holds, 4 of 4 bases; and the removeitem half of the caller's set
count, 9 of 9 at each of three removals, so `--set-item-count` left `preset::WAITING` and is taken beside `--measured`
(a situation file's `item` lines now apply under it). Under the measured preset:
- `--item-list-max-count-first-forms` (new; the measured choice of `--item-list-max-count-open first-forms`) is on. A
  nested entry of count N is N rounds only when its list has the each-count flag, else one round of count N, as the
  tested model reads it (the engine gave N rounds before). First-gave, forms-all and forms-round-stop were not
  separated: a round where one of them gives another result from the same gifts is open.
- `--item-weapon-ammo-list` answers the larger of two draws for a templated weapon held once by a placed actor's own
  record, whose list is not use-all. Held open: the player's own record, two or more of the weapon (not read), and an
  untemplated weapon or a use-all list (`inventory_weapon_ammo_use_all_untemplated_v1`, pending; one of CF20's four
  bases had an untemplated weapon and also read the larger of two).

Next for these rules: lists that separate the three variants from first-forms, the player's own weapon, and an actor's
own record holding two or more.

### Reading switches whose rule is not named yet (2026-12-13)

The `--measured` level of the viewer and of the CPU render refuses a switch whose reading rests on a rule that is not
supported (`fo4_scene::hypotheses::READING_SWITCHES`). Eleven viewer switches (six of them also the render's) rest on
rules their texts do not name beside them, so both still take them at `--measured` (`NOT_MAPPED` in
`apps/fo4-view/src/cli.rs` and `crates/fo4-unpack/examples/render.rs`). To do, each from the code's own list, not
by guess; then the switch moves into the table:

- `--actor-clip`: name the pending rules `clip::state` lists (its `ActorClipRuleLevel` refusal prints them).
- `--actor-clip-time`: the same rules as `--actor-clip`, whose clip it times.
- `--assume-hour`: a caller's assumption, not a rule: decide whether the measured level refuses it as the preset's
  assumptions are refused.
- `--assume-weather`: the same decision as `--assume-hour`.
- `--backface-cull`: name `nif_backface_cull_v1` (`hypotheses::CULL`) in its usage beside the switch.
- `--play-run`: the window already needs `--under-hypotheses`; the run's own switches answer to the run's preset.
  Name none, or list it among the viewer's own switches.
- `--terrain`: name the terrain rules `fo4_scene::terrain` reads at each level (the `LAND_*` constants).
- `--time`: name the clock rules the clock path relies on (the `CLOCK_*` constants of `fo4_scene::hypotheses`).
- `--timeline`: name the rules the frame applies to the run's changes (the level checks of `fo4_scene::timeline`).
- `--timeline-cast`: name the cast's own rules (the rest pose and the stored rotation in `fo4_scene::timeline::cast`).
- `--walk`: name the walker's movement rules (the provisional rules `fo4-walk` reads).

### Quest lab readings against the engine (test profile, never a registry status)

The harness's test profile runs our own quest lab plugin (tp-2 to tp-10, 2026-12-13; at best `observed`, labelled
test profile, never a registry status). Of the rules they read, these readings contradict the engine as written;
each waits for a confirmation batch on the game's own records before any change here (the harness's
docs/tp3-preregistration.md names each point needed). TP3 read all 24 rules again under one pre-registration on
Linux under Proton (2026-12-14, results/tp3-linux-proton-test-profile-2026-12-14.json): 18 agree with the engine and
the 6 below depart as predicted. Its reading is in each rule's reason, at best observed; no status moved. CF27 reads
the departures on the game as installed on Windows:

- `quest_stage_log_entry_v1` and `cond_log_entry_state_v1`: every log entry whose conditions hold ran, with the
  conditions read before the stage is current (`every_before`), where the engine runs the first holding entry with
  the conditions read after (tp-3, tp-4b, tp-10; tp-2's G1 fitted none of the engine's candidates).
- `quest_fragment_instance_v1`: a value a stage's fragment stored was not there in a later stage's fragment
  (`not_kept`, tp-2), where the engine keeps one fragment script instance.
- `quest_on_stage_set_v1`: the quest's stage event came before the stage's fragment (`before_fragment`, tp-2),
  where the engine delivers it after.
- `vmad_reference_scripts_v1`: a reference's own script entry replaced its base's entry of the same script
  (`reference_replaces`, tp-3, tp-4b, tp-10), where the engine applies the base's values and then the reference's.
- `quest_objectives_v1`: an objective hidden after it was completed read not completed (`hide_clears_completed`,
  G14 of tp-4b and tp-10), where the engine keeps the completion; display and completion as set are supported by
  CF16.

The other readings agreed with the engine: operator codes, OR groups, a global as the comparison value, functions
58, 59, 74, 56, 72 and 47 with their run-on subjects, the repeat flag, the startup stage before the start event,
nested fragment order, remote stage events, forced alias references, alias property values, alias scripts' events
while filled, and objectives kept after a stop.

### Trigger boxes, absent stages and location rows (2026-12-13)

CF19's version 2 ran on 2026-12-13 (193 of 193 probe calls): boxes of scale 1 turned about z, the one-row location
fill by the reference's start state and flag 0x80, and the added special reference rows (ACSR) confirmed; the location
change event and children's own flags agreeing with their chain confirmed again. The engine reads a location's ACSR
rows after its LCSR rows since: over the winning quests 1,000 reference aliases resolve to one row (773 before), 28
keep no row of their type (279), and the placed reference reading's domain shrinks from 419 aliases to 46 (it agrees
with the row wherever both answer: 744 same, never another). CF15's refuted collection reading keeps the LCSR rows
alone, as when it was refuted. Under the measured preset `--trigger-box` is on with the caller's `--track` and
`--alias-location-refs` answers (no longer held); a trigger event still waits for the hold reading (point or body,
not separated: every judged point had both inside or both outside) and its timing (the probe read after a 120 s
wait), so none is raised under the preset; spheres, scale and other turns were not read. CF16's absent stage was
refuted: the 3 stopped quests whose record stores a story event stayed stopped under the console and a script alike,
the others started under both; `--stage-absent-state` reads that (observed, off under the preset) until a run with
more event quests, their start-up stages and a stage their record holds confirms it.

### Test plugins (2026-12-13)

`crates/fo4-testplugin` builds the first test cell's plugin (the quest lab: globals, a keyword, an activator, one
interior room with its references, quests with stage fragments, objectives, aliases and conditions) from a private
case file and checks it without the game ([docs/test-plugin.md](test-plugin.md)). Next: the measuring harness's
test profile (the plugin journaled into the data folder, the plugin list rewritten and restored, a third save
folder, the cell check before any reading), then the fragment and alias scripts the plugin's `.scripts.json`
names, then the second cell (walk gym). The reference view now reads and writes the primitive (`XPRM`) and `XTRI`
(9,985 vanilla references with a primitive rebuilt byte for byte), so a cell of collision markers and triggers
can be written: markers on the vanilla collision marker base by FormID, triggers on activators of ours whose
scripts handle the enter and leave events ([docs/test-plugin.md](test-plugin.md), Collision markers and triggers). Results read with a test
plugin are labelled `profile: test` and are at best `observed`.
