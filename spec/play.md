# The play mode: a quest run driven by input

`quest_run new-game --track FILE` runs the scripts along a track its caller wrote. The play mode
(`crates/fo4-play`) gives the run its track slice by slice instead: the walker (`fo4-walk`) moves over the
start cell's placed collision, driven by a scripted input (`play_run`, headless) or by a window's keyboard and
mouse (`fo4-view --play-run`), and the player's activations come from what the eye's ray meets. Nothing here was
checked against the running game: every behaviour reading is a pending rule of `hypotheses.tsv`.

## How the run is stepped

The run is `fo4-vm`'s library run (`fo4_vm::run`, the code of every `quest_run` mode): the command line read
into a `Command` (`Options`, `Then`, `Settings`; `fo4_vm::run::parse`), the new-game setup (the host and the
world model from the switches), and the clock loop as an object, `fo4_vm::run::NewGame`. Each turn of the
loop takes the earliest of the next timer, the next scene clock due, the next timed caller action and the
world model's next due second (the next crossing, a distance registration's first second on the track, an
assumed actor move, a hello crossing, a line half, an animation or load due), moves the run's clock there and
runs what is due. `quest_run new-game` runs the loop to its end at once (`NewGame::run_to_end`) over the
whole track the caller gave: `fo4_vm::track::Place::load_with` computes every trigger crossing of the track
at load, `fo4_vm::talk::load_hello` every hello crossing. The `quest_run` example is a thin caller
(`fo4_vm::run::main_with`); the voice files' seconds come from the caller (`HeaderSeconds`), which reads them
with `fo4-audio`, since W2e the first time a line needs them ([voice.md](voice.md)).

Two ways to feed the run input were possible:

- Re-run `quest_run` with the track walked so far. Measured on the opening's first minute (the furthest run's
  switches with the track cut at 60 s): 43 to 86 s per run on this machine before this step's caches. A
  window needs the run's state every frame: re-running is not usable.
- Step the run: the same loop with a horizon. This is what `fo4-play` does.

The stepped run (`fo4_vm::run::NewGame`, driven by `fo4-play`'s `Driver` through a `fo4_vm::run::Stepper`;
`quest_run`'s own new-game code, no copy):

- `begin_input` cuts the caller's track to the run's present second (second 0): its first point is the
  start; its points chose the cells the world model read (as without play); its later points are replaced
  by the driver's (`Place::cut`, `Talk::cut`). The loop then runs what is due at the present second.
- Each turn computes the same candidates as `quest_run`'s loop. When the earliest lies after the horizon
  (the second the last slice reached), or nothing is due, the loop returns and the driver is asked for the
  next slice: track points (none while the player stands still), the second `until` it reaches, and the
  player's actions. `advance_to(until, points, actions)` gives them to the run; the player stands at the
  last point until `until`.
- New points are folded into the crossing lists move by move, exactly as `fo4_vm::track::intervals` folds the
  whole track (`Place::extend`, `Talk::extend`; a unit test checks every prefix of a synthetic track, and a
  cut track grown in slices, against the whole track's crossings and hello crossings); the crossings already
  applied must not change (counted: 0 in every run below).
- An action of a slice joins the caller's timed actions before those of the same second (the input first on
  a tie).
- `finish_input` ends the input: the loop goes on as `quest_run`'s does after the track's end. `stop` (a
  window closing) ends the run where it is.

The one lookahead: with `--cond-1-distance` (`cond_fn_1_track_distance_v1`) a scene phase that starts waiting
on completion conditions with a function 1 condition gets a mark at the first second the whole track brings
the two parties within the distance. The stepped run knows only the track to the horizon then. So when the
track grows, each scene waiting on false completion conditions with a function 1 condition and no mark left
is, by default, offered its completion again (`fo4_vm::scene::step_call`), which reads its marks on the
longer track; an offer that finds the conditions still false logs one more wait than `quest_run` does. With
`--play-recheck-marks` (`fo4_play::Options::recheck_marks`, `fo4_vm::run::Stepping::recheck_marks`; a policy
of the play mode, no game claim) the marks of those scenes are computed again on the longer track
(`fo4_vm::scene::recheck_distance_marks`) and nothing is offered, so no wait is logged that `quest_run` does
not log (checked below).

### One step for everything that moves

Our own engineering rule (AGENTS.md; no claim about the game): every simulation that changes an outcome
(walking, moving platforms, doors, timers, and later object physics and scripts) advances only on the fixed
step, the walker's tick of 1/60 s. Frame time decides only how many steps run (the window's gate lets the
walker go as far as the frames drawn) and what is drawn between them; loading is never tied to frames. A
command cuts a step at its own recorded second, so the same recorded input gives the same steps whatever
the frames. The test `fo4_play::walker::tests::one_record_gives_one_run_at_every_frame_rate` (synthetic
floor and post, no game files) hands one recorded input to the walker through a frame loop at 30, 60 and
144 frames a second and at uneven frames up to the window's longest, and requires the slices, positions,
seconds, holds, activations and two trigger boxes' crossings (`fo4_vm::track::intervals`, the run's own
reading) to be the same byte for byte as the input read whole. The steps' clock is
`fo4_walk::StepClock` (whole steps, the rest kept for the next frame, at most 30 a frame).

What reads frame time in the viewer (fiftieth round):

- moved to the step: the window's free walk (`WalkView::step`) walked in the controller's steps and its
  fall recovery counted in the steps' seconds; the play mode without a walker of its own (`--play-run`
  without `--play-input` or `--play-keys`, `fo4_play::link::Frames`): the run's clock in whole steps,
  before the sum of the frames' seconds; the scripted path walk (`--script-path`) on the same clock;
- frames only decide how far: the gate (`Gate::advance`, `Gate::submit`) moves the walker's horizon by
  the frames drawn; a busy run is owed at most 0.25 s;
- input, recorded as commands with their seconds and replayed from them: the person's keys and looks
  stamped at the frame's play clock, the arrow keys' and the pad's look rates by the frame's seconds, the
  pad's held View or B to end;
- drawn only: the free camera, the actors eased clear of the eye (`ease_cast_clear`, by the run's
  seconds), exposure, the status line's timings (the run's seconds).

### What `fo4-vm` gives the play mode

The request the earlier steps wrote here is done: the play mode no longer compiles `quest_run`'s source
(the patching `build.rs` is gone) and calls only the library:

1. `fo4_vm::run::NewGame`, built from the parsed switches inside `fo4_vm::run::main_with` (a run object
   borrows the host, the library, the attachments and the runner that the run's setup owns, so a caller
   steps it from a `Stepper` instead of owning it), with `begin_input(Stepping)`, `advance_to(until, points,
   actions)` (actions as `(second, fo4_vm::player::Action, FormKey)`), `finish_input`, `stop`, read access
   to the run (`vm`, `store`, `sources`, `now`, `loaded_track`, `timeline_now`) and the input counts
   (`take_input_counts`, the play mode's `play.txt`). `quest_run new-game` is `run_to_end`, the loop over the
   whole track; it is not `advance_to(f64::INFINITY, ...)`, which would cut and fold the track (the same
   crossings, checked on the furthest run as one slice by the earlier step, but not the same census line of
   the track's points).
2. `track::Place::cut`, `Place::extend`, `Place::add_volumes`, `Place::rebuild` and `talk::Talk::cut`,
   `Talk::extend`, `Talk::add_actor`, `Talk::rebuild` (the hello crossings), with `track::Folded`,
   `track::step_of`, `track::Region` (the cells read about points, for `--play-region-walker`).
3. `scene::recheck_distance_marks(host, world)`: the function 1 marks of the scenes waiting on completion
   conditions, computed again when the track grew, without logging a new wait.
4. The cache of stored positions: placed actors' stored positions are read once per run, and the
   placements' cells are indexed once (`track::Cells`); before, each question searched every placement.

## Checks of the stepped loop (outputs outside git)

The run's own track given back in slices (`play_run --replay STEP`, `fo4_play::Replay`, the track as the run
loaded it, with the points `--load-doors` adds):

| Run | Slices | Census | Names | Next blockers (2 files) | Timeline |
| --- | --- | --- | --- | --- | --- |
| first minute (furthest run's switches, track cut at 60 s), 0.1 s | 5 | SAME | SAME | SAME | SAME |
| furthest run (`spec/quest-run-home.txt`), whole track in one slice | 1 | SAME | SAME | SAME | SAME |
| furthest run, 0.05 s | 171 | 2 lines | 8 lines | SAME | 2 lines |
| furthest run, 0.05 s, `--play-recheck-marks` | 171 | SAME | SAME | SAME | SAME |

In the third row the differences are the two re-offers above (a greeting scene in the postwar vault waiting on a
distance condition, offered again at 567.125 s and 573.792 s): two more waits in the scene log; its phase then
completes at the same second as in `quest_run` (584.069 s), and every stage of the run (288) is set at the same
second. With `--play-recheck-marks` (run library step) the scene's mark is computed again once on the grown
track instead, and the stepped run writes `quest_run`'s files byte for byte (against `quest_run` on main's
binaries; the census wording of the earlier step's files has changed since).

## The walker as input (`play_run`)

`play_run MANIFEST INPUT OUT_DIR [options] -- [new-game switches]` builds the walking world of the start
cell (`--play-around N` cells about it, default 1, with their terrain), puts the walker at the run's first
point and settles it on the ground (that point is given to the run at second 0), and runs the scripted input
(`fo4_play::input`): one command per line, `SECONDS forward|back|left|right|run|sneak on|off`, `face|turn|pitch
DEGREES`, `activate`, `end`. The walker steps in its fixed tick (1/60 s by default, `--play-tick`); a command
between ticks cuts the tick at its second, so the input's seconds are kept exactly; commands due at a slice's
end are applied there, an activation reaching the run in the slice that ends at its second. A tick that moves
the feet less than a micro-unit gives no point (`walker::STILL`, numerical). Speeds are `fo4-walk`'s
provisional rules unless the caller gives `--walk-speed`/`--run-speed`; under the measured preset the walk and
run speeds and the eye height are the measured ones (The measured preset, below). Outputs: `quest_run`'s files, the
timeline (`--timeline`), `play.txt` (the walker's log and the play counts) and `play-track.txt` (the run's
track, readable by `--track`).

### The opening's first minute walked

The caller's track of the first minute (6 points: standing at the start, a walk of four straight moves at
about 300 units per second between 17.614 s and 19 s) was turned into a scripted input (heading set at each
move's start, forward held, `--walk-speed 300`). Against `quest_run` with that track and the same switches:

- the same 160 stages in the same order over the whole run (138 in the first minute);
- 150 at the same second; 10 later by 0.014383 s: the trigger the walk crosses (stage 30 at 18.864 s in
  `quest_run`, 18.878 s walked) and the stages timed after it;
- why not exact: the walker's capsule (radius 16, provisional) slides along collision near the third move,
  ending that move 5.8 units short of the caller's point, and its feet stand 1 unit lower than the caller's
  navmesh point; the trigger is then crossed 14 ms later.

`quest_run` given the walked track (`play-track.txt`, 89 points) writes the same names, next-blocker files and
timeline as the play run, byte for byte; the census differs in one line (the count of the caller's track
points, 6 against 89).

### Activation

Over the first two minutes with the caller's activation of the front door at 90 s left out and `activate` in
the input at 90 s (heading 10.07, pitch -15, `--play-reach 150`, the caller's number):

- the door has no placed collision under this project's collision rules (`CollisionNotReady`), so the
  collision ray (`play_activate_collision_ray_v1`) met nothing within reach;
- with `--play-pick-bounds` (`play_activate_object_bounds_v1`) the ray met the door's object bounds at 99.1
  units and the run took the activation: the same 160 stages in the same order as with the caller's
  `--assume-activate`, the same seconds but for the 14 ms of the walk above.

The walker reached the door 21 units short of the caller's point (blocked twice near the door).

## The window (`fo4-view --play-run`)

With `--walk --under-hypotheses` (not the moving grid), `--play-run FILE` (the new-game switches, one per
line) and `--play-out DIR`, the viewer puts the walker at the run's first point, starts the run on its own
thread (`fo4_play::link`) and each frame sends it the frame's seconds and the walker's feet
(`fo4_play::link::Frames`, the same slices as `play_run`'s walker), and with E what the eye's ray meets within
`--play-reach` (with `--play-pick-bounds` the object bounds too); the title bar shows the run's second, the last
stage and the subtitles of the lines being spoken (from the run's timeline, so `--timeline` must be among the
switches for subtitles). The run's outputs are written when the window closes. The keyboard's driver has not
been driven by a person; its pieces are tested without a window (`Frames`, the title, the pick, the walker).

**The scripted window** (the window step). `--play-input FILE` drives the run with `play_run`'s walker and
that input: every play option is read, checked and applied by the play library's one structure
(`fo4_play::options::Play`, since the moving step; `Play::build_world` and `Play::walker` build the walking
world and the walker and write `play.txt`'s switch lines for `play_run` and the window alike, and
`fo4_play::report` the walker's lines and `play-track.txt`). The run is held to the window's clock
(`play::Gate`), the camera stands at the walker's eye, the window loads the cell the walker's walking world was
last built about at each change of space, and `--play-shots DIR --play-shot-every S` (with
`--play-shots-between FROM TO EVERY` for denser stretches) writes frames. With the exit step's switches and
input the window run gives the headless run's outputs byte for byte (274 of 274 stages to 960 s, 276 to
1,000 s, all at the same second).

The looks step, behind the timeline's and the light's switches (off by default): the window draws the run's
actors as their characters from the run's own timeline as it grows (`--timeline-cast` and a headless frame's
cast readings; rebuilt on a thread when an actor's place or presence changes) and lights the loaded cells and
draws the sky (the light switches with `--assume-hour 11 --assume-weather 0`); 60 fps median, but 10 to 16 fps
in the vaults (every placed light summed for every pixel) and their rooms washed out without an exposure.

The moving step:

- `--play-collision-child-flag-agrees` (`xesp_child_flag_agrees_chain_v1`, the drawing side's collision
  reading of an enable chain left open only by records' own flags that agree with it): every walking world's
  cell build takes it (`world::Options::child_flag_agrees`, the walker's rebuilds too), and the live world
  reads such a chain through its agreeing flags at the start and after the run's changes
  (`live::decide`, `Live::with_child_flag_agrees`). Headless with the exit step's switches: 276 of 276 stages
  to 1,010 s at the same second, and where the run seats the player at 730.11 s the walker stands on the
  floor (z -41.4) until 794.63 s instead of falling (airborne ticks 4,016 to 144).
- The named platforms drawn where their collision stands: `Walker::platforms()` gives, per named reference
  (`--play-elevator`), its model, the nodes its parts go by and each part's rigid motion at the second the
  rides were last advanced to (`elevator::Platform`); the window keeps each model shape draw's node chain for
  those references (`fo4_render::draw::BuildOptions::chains`, off by default) and each frame draws a shape
  whose chain goes with a moving part at its built transform moved by the part's motion
  (`Platform::part_of`, `elevator::transform`; shapes under no moving part stay as built). The drawing
  repeats the collision's motion under `play_elevator_rigid_v1` (or the translation reading) and reads
  nothing of its own: no rule. **In the opening it moves nothing**: none of the named references is drawn
  (their models are refused at render readiness: animation runtime of the behaviour graph, effect and
  visibility controllers, particle systems, skinned shapes, the reference's runtime record state), so the
  camera rides the collision past undrawn platforms; checked on synthetic draws and chains only.
- `--exposure-eye` in the scripted window: the light switches' exposure measured once per cell the window
  loads, from the walker's eye at the load (a viewer policy; the rule is the light step's
  `frame_exposure_seen_light_v1`), not per frame.

The opening in the window with the looks step's arguments and `--play-collision-child-flag-agrees` (`w1` in
the step's notes; audio off, release build): the outputs are the headless run's byte for byte (6 of 6 files,
and `play.txt` but for its timing lines, now that both write it through the library), 276 of 276 stages at
the same second; 1,344 s of wall clock for 1,015 s of input, 11 cell loads after the first; 59.8 fps median (60.0 in the
house and outside, 57.5 in the prewar vault, 12.1 in the postwar vault), first percentile 9.7, lowest 0.74
(a frame capture); peak resident memory 2.40 GB. What the frames show: from 730.1 s the camera stands at
floor height in the room the run seats the player in (the floor's markings at its feet, the run's people
standing about) but the room itself is not drawn: its collision is the agreeing chain's, its drawing is
refused at render readiness (1,097 of the cell's 1,923 placements omitted), so the frame stays black but for
the people and the markings. On both rides the camera rides down and up the shafts with the collision; the
platforms are not drawn. With `--exposure-eye` too (`w2`): the outputs again byte for byte and the frame rate unchanged (59.8 median; 57.4 and 12.1 fps in the two vaults), the exposure measured at the start and at each of the 11 loads; but where the walker arrives the prewar vault scales its lit colours by 1.01 (its entrance room stays washed out), the postwar vault by 1.24, and the room the run seats the player in, almost nothing lit in view, by 765, its people drawn white: measured once per load from the arrival's view, the exposure does not tame the vaults.

The drawn step, each behind its own switch (off by default; default outputs byte for byte):

- `--draw-child-flag-agrees` (`xesp_child_flag_agrees_chain_v1` for render readiness,
  `Loader::set_render_child_flag_agrees`): the room the run seats the player in at 730 s is drawn (its walls,
  raised floors, stairs, vents, crates and fixtures: 59 placements more; 34 more are hidden through their
  chains). The census of the eleven views the window loads is `spec/opening-views-census.txt`.
- `--draw-platforms` (`play_platform_drawn_v1`, `play_platform_shapes_left_out_v1`; with `--play-elevator`):
  each named platform standing in the loaded cell's space is drawn by its model as stored (loaded for the
  drawing when the cell load lacks it, as the exterior platform is), its record fields, behaviour graph and
  controllers left unread; its rigid shapes follow their parts' motions as before, its skinned shapes are
  drawn on the model's own nodes (`model_skinned_own_nodes_v1`) and follow the part every one of their bones
  goes with (a shape whose bones go with several parts stays where it was built); shapes the draw refuses
  and every effect surface of the model are left out, counted in the log, which also lists each platform
  draw. The skinned shapes are not posed by the sequence itself (`timeline_ride_sequence_nodes_v1` poses
  translation keys at one second, the collision's parts follow every channel): they follow the same rigid
  motions as the collision.
- The surface shader sums only the placed lights a grid lists at the sample (an exact bound, no rule;
  `spec/light.md`, The points' grid).
- `--exposure-eye` is measured per view (at each load, then when the view moved 64 units or turned 10
  degrees, at most four times a second; a viewer policy), and `--exposure-eye-floor`
  (`frame_exposure_seen_light_floor_v1`) gives a view whose seen light is under 0.25 the scale 4.

The opening in the window with every switch of this and the earlier steps (`w8` in the step's notes: the
moving step's `w1` arguments, `--play-collision-child-flag-agrees`, `--draw-child-flag-agrees`,
`--draw-platforms`, `--exposure-eye`, `--exposure-eye-floor`; audio off, release build): the outputs are the
headless run's byte for byte (6 of 6 files, `play.txt` but for its timing lines), 276 of 276 stages at the same
second; 1,264 s of wall clock; 60.0 fps median in every one of the twelve stretches between cell loads (before:
57.5 in the prewar vault, 12.1 in the postwar vault), first percentile 52.8 to 56.9 per stretch (before 5.5 and
10.0 in the vaults); lowest single frame 1.25 fps (a load), 7.3 without the 101 frames over 250 ms; peak
resident memory 2.44 GB (before 2.40). The frames: the room of 730 s is drawn (the tanks, their frames, pipes,
the lit floor, the run's people standing), the prewar vault's gear door, its bridge and the interior elevator's
cage are drawn, the postwar vault's gear door and machinery read clearly; the exterior elevator is drawn but
its deck (skinned shapes whose bones go with several parts) stays at the top while the walker rides down, and
the exit elevator's car stays dark; the exposure measured 741 times, the floor six times (the room's first
view, two views with nothing lit, the exit); the prewar vault's hall is still bright toward white in places.

## The live world (`--play-live-world`)

With `play_live_collision_follows_run_v1` (`play_run --play-live-world`, `fo4-view --play-live-world`; off by
default) the walking world follows the run's state at each slice the walker gives, as a timeline frame at
that second follows it (`fo4_scene::timeline::apply`, whose readings are reused here: a reference whose last
change is a disable is gone, an initially disabled one whose last change is an enable is there, an instance
whose enable parent chain names a changed reference takes the state the chain now gives, a moved reference
stands at its new place with its stored rotation and scale, and one moved to another space or to an open place
is gone; the NoWait forms count only with `--play-nowait`, as `--timeline-nowait` for frames).

`fo4_play::live`: the run's state is read from the run as the timeline's writer reads it (the `Enable` and
`Disable` natives and their NoWait forms on placed records, the world model's native moves; `RunState`), and
decided per loaded reference (`decide`). The walking world is a `WorldSet` of pieces: the world `play_run`
always built (unchanged), the collision of the references the run may enable (the cell's initially disabled
references, loaded as any placed reference, and the instances an enable parent disables at load, built as if
enabled), hidden at the start, and one piece per moved reference (its primitives copied moved by the move's
translation, `World::copy_sources`). A reference that leaves has its sources hidden (`WorldSet::set_hidden`);
nothing else is rebuilt. The activation ray meets what the walking world then holds, and passes through the
object bounds of absent references. The decisions are taken only when the run's state changed, at the
start of a slice: within a slice of `--play-slice` seconds the walking world lags the run by that much at most.

Cost, measured on the opening's walk (`o4`, below, 480 s of input): 26 applies of the run's state, 2
references entered, 7 left, none moved; 7.9 ms for all of them, the longest 0.57 ms. The walker's ticks cost
11.8 microseconds each on average with the live world (7,965 ticks, 0.094 s in all); the dormant piece is 10
sources (27 initially disabled references loaded, 14 not loaded because they are actors, 66 instances an
enable parent disables, most without placed collision). Building the walking world with the dormant piece:
about 9 to 12 s for the opening's start cell and the cells about it, once. The live world is not what makes the
run slow; the run itself is (Costs, below).

What the opening's run changes near the walker did not change the walk: the same input with the live world
off gives the same walker track (`o4off`, below); the mechanism is checked on synthetic worlds
(`live::tests`: a disabled wall passed, an enabled one met, a moved one met where it was moved, a chain child
following its parent, the NoWait reading, the window's mirror colliding as the live world).

The window (`fo4-view --play-run ... --play-live-world`): the references the run may enable are drawn too
(`play::draw_dormant`, taken out of the scene again before the walking world is built), and each frame in
which the live world changed, every drawn instance of a reference it knows is hidden where the reference is
absent and moved by the move's translation where it moved; the walking world mirrors the live world
(`Live::mirror_into`). Not exercised: no window was opened.

## Doors

What the data holds about the placed doors along the opening's walk (`door_census`,
[door-census.txt](door-census.txt)): the start cell and the cells about it hold 12 placed doors, the prewar
vault 21 (one more initially disabled), the postwar vault 38; none of their collision is placed under this
project's rules (every one `CollisionNotReady`: their models' collision sits under an animation runtime,
`UnsupportedAnimationRuntime`, and most carry runtime record state, `RuntimeRecordState`), so no door blocks
the walker, open or closed. About half carry an empty `ONAM` subrecord (6 of 12, 3 of 21, 9 of 38); reading it
as "open at load" would come from a field's published name, not from the data, and it would change nothing
here since the doors have no collision and are not drawn (their readiness is blocked). The door records' `FNAM`
holds one byte (00, 10, 40, 42 seen). **No plain door reading is implemented**: the data as this project reads
it gives a closed door no collision to remove and an open door no motion to apply; the door's sequences (how
it swings) are behind the same animation runtime. The opening's front door is a plain door (no `XTEL`).

Load doors: 1 in the prewar vault, 2 in the postwar vault, none among the grid cells' references outside; a
worldspace keeps its load doors among its persistent references, so `fo4_play::world` also reads those within
the cells about the walking world and one more (`persistent_load_doors`), with their object bounds for the
activation. With `play_load_door_activation_v1` (`--play-load-doors`) an activation that meets a load door
gives the run the activation, then puts the walker at the `XTEL`'s position in the space of the door it names
(read as `world_load_door_xtel_v1` reads it), builds that space's walking world (the interior cell, or the
exterior cell under the position and the cells about it) and gives the run a point there at the same second;
the facing the `XTEL` stores is not applied.

Checked on a load door of the postwar exterior (`d1`; a one-point track beside it, the opening's other
switches): at 1 s the activation met the door's object bounds at 79.5 units; the walker stood in the
interior cell the door names at the stored position, settled 2.5 units below it on the floor; the interior's
walking world (3,295 triangles, 71 hulls from 143 instances) was built in 1.8 s; the walker then walked 5 s
inside (100 ticks blocked by walls); the run's track and timeline carry the change of space at 1 s. The
opening's own walk meets no load door it could reach: the vault's are at the top and bottom of the elevator
shafts.

## Where the run reads triggers and actors (`--play-region-walker`)

The run reads trigger volumes and placed actors about the caller's `--track` at load. With
`play_region_around_walker_v1` (`--play-region-walker`) the stepped loop also reads them about each walker
point whose cells it has not read (`Place::load_with` about that one point: its interior cell, or the exterior
cells within one grid square), adds the volumes and actors it does not hold (after those it holds), folds the
whole track so far into their crossings and, with hello lines, the new actors' hello crossings, and rebuilds
the crossing lists. With a one-point track (only the start) this is what gives the run the triggers of the
walk; after a load door it reads the new space.

Checked: the opening walked (`o4r`, the input and switches of `o4` below) with a track of the start point
only: the run read 42 trigger volumes and 48 placed actors at load (114 and 116 about the caller's whole
track, which reaches the vaults and the postwar settlement), then 10 regions about the walker, adding 2
volumes and 6 actors; the 197 stages to 480 s are those of `o4`, at the same seconds, and the walker's track
is the same byte for byte. The caller's assumed actor moves (near the vault) also choose cells at load, so
the vault's own volumes were read at load in both runs. After the load door (`d2`, `d1` with the switch)
the interior cell's one trigger volume was read when the walker arrived.

## The walking world follows the walker (`--play-follow-grid`), joined slices (`--play-slice`), `toward`

Three policies of the play mode, no rule: with `--play-follow-grid` the walking world is built again about
the walker's grid square when it stands in another square of a worldspace (as the viewer's moving grid; 4 to
8 s a time on this machine); with `--play-slice S` the walker's ticks are joined into slices of S seconds
(commands and activations still cut them at their seconds; the points and actions are the same, checked by a
unit test), which divides the number of times the run looks for its next due; the input's `toward X Y`
steers the walker to a point (heading to it each tick, forward held until it is within half a tick's move).

## The opening walked (the scripted proof, headless)

Input (`toward` commands built from the caller's track of the furthest run up to its change of space at
500 s, activations at 90 s and 190 s aimed from the walker's place, end at 480 s), the furthest run's switches
with the caller's two activations removed, `--walk-speed 300 --play-reach 150 --play-pick-bounds
--play-pick-bounds-activatable --play-live-world --play-load-doors --play-follow-grid --play-slice 0.25`
(`o4`). Against the recorded run of the caller's track (`spec/quest-run-home.txt`'s run):

- the walker leaves the bathroom at 17.6 s, walks the house, activates the front door at 90 s (its object
  bounds at 71 units), activates the activator the caller activates at 190 s (114.7 units; only with
  `--play-pick-bounds-activatable`: without it the object bounds of a static with no collision, which hold the
  activator whole, take the ray at 65 units and the run stops at stage 220's place), walks out of the front
  door at about 310 s (the door has no collision), down the street, across the town and up the hill to the
  vault (4 blocked ticks, 1 step in 7,965 ticks);
- up to 480 s, 197 of the recorded run's 202 stages, in the same order; 152 at the same second, the others
  between 0.096 s earlier and 0.003 s later (the walker's points differ from the caller's straight moves);
- **where it stops**: at 416.5 s the walker walks off the edge into the vault's elevator shaft and falls (it is
  still falling at 480 s): the elevator platform has no placed collision (an activator whose collision is not
  ready; a ray straight down from above it meets only its object bounds); the recorded run's stage set on the
  platform at 417.6 s and the four set after the ride (466 to 478 s) are missing. The shaft's load door at its
  bottom is a persistent reference the falling walker passes; nothing activates it (in the run it is passed by
  the caller's track under `world_load_door_xtel_v1`).

### Costs

The live world step measured 407 s of wall time for the 480 s of input (`o4`, machine busy with other work).
Where the time went (sampled): every turn of the loop asked each distance registration for its first due
second, which read placed actors' stored positions, each read searching every placement for its cell. The run
library step reads them once per run, and, profiled again, the next two hot spots as well: the placements'
cells indexed once (the world model's load read every actor near the track the same way), and the condition
evaluator's globals' stored values and references' bases read once per run (with a changed global looked up
among the run's changed facts). On this machine, the two runs at once, before and after (main's binaries
and the step's final ones, the lower figure on a quieter machine; outputs byte for byte the same):

| Run | Before | After |
| --- | --- | --- |
| the opening walked (`o4`, 480 s of input, 512 slices) | 232 s wall (215 s user) | 51 to 72 s wall (42 to 59 s user) |
| the museum step's furthest run (`quest_run`, about 1800 s of the run's clock) | 288 s wall (276 s user) | 24 to 35 s wall (16 to 25 s user) |
| the home step's furthest run given back in 0.05 s slices (171 slices) | 316 s wall | 52 s wall |

What is left in the opening walk: most of the time is the walking world built again about the walker's grid
square (`--play-follow-grid`: reading and decompressing the cells' models, `fo4_play::world::build`), then
the run's line choices outside scenes (the conditions of every candidate line at each hello and greeting) and
the record reads behind them (each read checks its plugin file on disk: about two thirds of the replay's wall
time is system time). The headless walk now runs at about the speed of its input; a window adds drawing.

## The elevator ride (`--play-elevator`)

The seen step showed the walking world can carry the walker on the vault
elevator's platform (`spec/walk.md`, Platforms; `ride_check`). The play mode
now does it from the run's state, headless (the window does not take the
switches; `crate::elevator`):

1. `--play-elevator REF` (repeated) builds, beside the walking world of the
   reference's space, its collision placed as stored
   (`walk_animated_model_collision_as_stored_v1`), split by the nodes its
   model's controller sequences move by translation keys: a source goes with
   the moving nodes in its body's chain (their offsets added), the rest stay
   still; `--play-elevator-also REF` places another reference's collision as
   stored, still (the walkway's static). The pieces are put in again whenever
   the walking world is built again in that space (the moving grid, a load
   door back) and left out of another space's.
2. The run records the sequences its graphs start (`fo4_vm`'s
   `anims.started`, the same list `--timeline-sequences` writes): when it
   starts one on a named reference, each moving node follows that sequence's
   translation keys from that second (sampled 60 times a second; the stored
   translation taken off; turned by the placement) and holds its last key
   after; a node the sequence does not key keeps its place; before any, a
   node stands at its stored transform (`play_elevator_run_sequence_v1`). A
   grounded walker on a moving part is carried (`walk_platform_sequence_ride_v1`).
   While a platform is named, standing slices last at most 0.1 s (the run's
   graph may start a sequence inside one; the platforms read it between
   slices), and the walker ticks while a part moves under it.
3. `--play-elevator-door` (with `--play-load-doors` and `--play-reach`): when
   a part that carried the walker reaches its track's end with the walker on
   it, the load door nearest the walker's feet among the walking world's
   load doors placed inside the named reference's collision box (grown by
   the reach) takes the walker through as its activation would; the run gets
   no activation (`play_elevator_end_load_door_v1`).

**The opening walked again** (`efin` in the step's notes; the live world step's
`o4` command line plus `--play-elevator` on the outside shaft and the
interior elevator, `--play-elevator-also` on the walkway, `--play-elevator-door`;
its input carried on past 480 s, and from 510.7 s to 700 s by `toward`
commands along the caller's recorded track inside the vault): the walker
steps onto the platform at 417 s (it waited at the top: the run's graph
started the shaft's sequences at 190, 377.7 and 381.6 s, which raise it
from its stored place), stands, is carried down 4,140 units from 481.6 s
(the descent the run's graph starts) to 500.2 s, where the shaft's door
(1,626 units above: the caller's recorded track rode only to its height)
takes it into the vault's elevator; the interior elevator, whose descent the
run's graph starts as the walker arrives (500.2 s), carries it down to its
bottom by 510.1 s. Against the recorded run (the live window step's furthest
run): **204 of 204 stages to 500 s in the same order** (before: 197 of 202 to
480 s, the walker falling into the shaft at 416.5 s), 158 at the same second,
the others from 0.096 s earlier to 0.033 s later; to 520 s 209 of 210 (one
opening stage the recorded run sets before 520 s is missing). At about 520 s the
walker, walking off the interior platform toward the vault along the
recorded track, fell; past 520 s the walk was lost (220 of 232 stages to
700 s, the rest after the fall).

**Past the interior platform** (the chain step, `efin2` in its notes). The
fall's reason: the vault entrance room that holds the floor beyond the
platform (a static placed at the interior elevator's own position) has its
collision refused as the cell is built (`CollisionNotReady`: its readiness
is blocked by the model's controllers, particles and material fields, as
520 of the interior cell's references are), so the walking world has no
floor past the platform. `--play-elevator-also` places a reference's
collision as stored, but the still references went with the first named
reference only (the outside shaft), so one in the vault's cell never entered
its walking world: each now goes with the first named reference placed in
its own space (`elevator::still_owner`; the earlier runs, whose still
reference is in the first one's space, are unchanged byte for byte). With
the entrance room named as a still reference the walker steps off the
platform onto the floor, crosses the entrance and walks the recorded track
to 581.8 s: **all 222 stages the recorded run sets to 600 s, in the same
order** (167 at the same second, the others from 1.74 s earlier to 0.66 s
later; to 520 s 209 of 210, the opening's stage 632 coming 0.66 s after
520 s). At 581.8 s it drops about 190 units into the pit under the vault's
gear door: the gear door (an activator with an animated model) holds the
walkway there and its collision is refused the same way; placed as stored
it stands closed across the path (the run's graph starts no sequence on it
before 700 s). To 700 s 222 of 232 (the ten after the pit). The refusal is
the drawing side's readiness reading (`fo4-scene`, `fo4-walk`), not the play
mode's.

**Past the gear door, out of the pod and back to it** (the wire step, `w1` and
`w7` in its notes). Five switches, each off by default:

1. `--play-collision-off-chain` and `--play-collision-reference-alpha` give
   every walking world's cell build the drawing side's collision readiness
   readings (`collision_model_blockers_off_chain_v1`,
   `refr_xalp_collision_unchanged_v1`; `fo4_scene::readiness::Switches`
   through `Loader::set_collision_switches`); the walker carries them into
   the worlds it builds again (a load door, the moving grid). The vault's
   entrance room floor then comes from the cell build, not from a still
   reference the caller names.
2. `--play-elevator-held-pose`: a node a sequence controls through a transform
   interpolator without translation keys moves, from the second the run's
   graph starts that sequence, to the translation the interpolator holds it
   at (`nif_sequence_interpolator_held_pose_v1`), and stays there
   (`play_elevator_held_pose_v1`, `elevator::Source::Held`). Keyed nodes
   follow their keys as before; the two elevators then key 6 and 9 nodes
   instead of 2 and 3, with no change in the stages.
3. The gear door at the opening is named as a moving reference
   (`--play-elevator`) and the run takes `quest_run`'s existing
   `--load-on-arrival`: the door stands closed as stored at load; its load
   event, raised as the walker arrives in the vault (500.36 s), plays the
   graph event whose state plays the held-pose sequence, and its parts stand
   open from then (no new flag: the opening's arguments gain those two).
4. `--play-player-moveto`: a `MoveTo` the run calls on the player with zero
   offsets and a settled target puts the walker there (the walking world of
   the target's cell built), at the end of the slice the call ran in
   (`play_player_moveto_v1`; `fo4_vm::track::Place::player_moves`).
5. `--play-player-sits`: a sit the run gives the player in a furniture
   placed in another space than the walker's puts the walker at the
   furniture's stored place (`play_player_sit_furniture_v1`;
   `fo4_vm::sit::Sits::changes`); in the walker's own space the walk stands
   for the way there. When both fall in one slice the later wins; before
   the walker's start neither is followed.

The opening walked with 1 to 3 (the chain step's command line with the gear
door named, the entrance room no longer named, `--load-on-arrival`; input
to 700 s): against the recorded run (the live window step's furthest run),
**232 of 232 stages to 700 s in the same order** (before: 222 of 232, the
walker in the pit at 581.8 s), 172 at the same second, the rest from 1.74 s
earlier to 0.66 s later; the run, standing at the input's end, goes on to
245 of 245 to 800 s and to 814.3 s (250 stages, all the recorded run's to
that second). It equals the drawing side's local probe of these changes
byte for byte (track, census, names, timeline).

With 4 and 5 and the postwar gear door named too, the input carried past
700 s by `toward` commands along the recorded track in the postwar vault
(from 834 s; each held back until a walker at 250 units a second can have
reached the point before, so a short leg is not cut across a corner): at
730.1 s the run seats the player in the pod of the dream sequence's cell
(the walker drops there: no floor under that pod's place), at 794.6 s a
`MoveTo` puts it at a marker in that cell and 0.04 s later the vault
dialogue quest's fragment seats it in its own pod in the postwar vault,
where the walker stands; it walks out with the recorded track, the
overseer's console sits it in its own space (not followed), and the run's
graph opens the postwar gear door (its opening sequence from 885.7 s, the
held pose from 929.0 s). **262 of 262 stages to 930 s in the same order**
(199 at the same second, the rest from 1.74 s earlier to 2.50 s later).
At 929.1 s the walker stops at the open door's edge (x about -3,513): the
door's walkway stands about 50 units above the floor on the console's side
(the prewar walk came down it), more than the walker's 20-unit step; only
the parts' translations are applied, and the open pose's rotations (which
would tilt or roll the parts) are not. The recorded run's next stage is at
934.4 s (the vault dialogue quest's 97), then the exit elevator's ride up
(945 to 955 s) and the exterior at 968 s: 262 of 274 to 960 s.

**Up the ramp, up the exit elevator and out** (the exit step, `e5` in its
notes). Three play switches and one caller assumption of the run, each off
or absent by default:

1. `--play-elevator-rigid` (`play_elevator_rigid_v1`, `elevator::Part`,
   `elevator::Readings`): in place of the translations, a named reference's
   collision sources go by the deepest node of their body's chain that any
   of the model's sequences sets through a transform interpolator (the
   drawing side's `sequence::chain_pose` at each sequence's start); sources
   no sequence sets stay still. For each part and sequence the motion the
   sequence gives the chain up to that node (the chain as stored against the
   chain as posed, under the reference's placement; `fo4_walk::Motion::between`)
   is sampled 60 times a second over the span; the part rides those motions
   as a `fo4_walk::platform::RigidRide` from the second the run's graph
   starts the sequence, and holds its motion under a sequence that does not
   set it. Moving, the end of a ride that carried the walker, leaving and the
   box read the rigid rides as they read the translation rides. The held pose
   switch is not read under it (the chain pose holds the held translation).
   On the opening's four named references the rides change no stage to
   930 s; the postwar gear door's ramp turns down to the floor and the walk
   goes on as the drawing side's local probe did, byte for byte in track,
   censuses, names and timeline (only the report's summary lines differ).
2. The postwar vault's exit elevator named (`--play-elevator`). Named as
   stored, its collision blocks the way into it at x -5,161.6 (the walk
   loses the vault dialogue quest's 98 and 100): the stored pose, which is
   also the pose of its graph's start state, holds its platform near the top
   of the shaft and a gate leaf (three sources under one node) down across
   the doorway. Its graph's start state takes only the descent event; the
   descent's state and, through the text key at its end, the idle state hold
   the platform 1,574 units lower and the gate leaf raised 177 units, and
   both take the ascent event the exit trigger's button function plays. No
   script of the run sends the descent, so the run's `PlayAnimation` of the
   ascent took no transition. The caller's assumption `quest_run
   --assume-graph-event REF EVENT[@SECONDS]` (`anim_graph_caller_event_v1`,
   `spec/vm.md`, The caller's graph event) sends the descent at 800 s, after
   the run puts the player into the postwar vault: the platform descends by
   823.8 s and stands open; the button function's ascent at 945.35 s is then
   the graph's own transition, and the walker on the platform rides 9.87 s
   up the shaft. The ride ends at 955.22 s and `--play-elevator-door` takes
   the walker through the shaft top's automatic load door (176.5 units from
   its feet) to the exterior's teleport position.
3. The vault's exterior elevator named (`--play-elevator`), and the
   walkway's still reference given to the outside shaft by name
   (`--play-elevator-also-with REF OWNER`, a caller option: the walkway is
   placed in the worldspace the exterior elevator stands in, so naming that
   elevator would otherwise take the walkway away from the prewar shaft and
   lose the prewar walk). The teleport position stands over the open shaft:
   without the exterior elevator the walker falls through the terrain's pit
   and out of the world. With it the walker settles on its closed hatch
   (46 units below the teleport position); the exterior trigger's script
   plays the rise at 955.35 s (a wildcard transition), the hatch opens, the
   walker drops onto the rising platform and is carried to the surface
   (z 8,966.8 at 966.8 s, the recorded run's 8,968.4 at 968 s).
4. `--play-elevator-door-onward` (`play_elevator_end_door_onward_v1`): when
   the exterior rise ends with the walker on it, the nearest load door in its
   box (1,067 units from the walker's feet) leads back into the postwar vault
   (the walking world holds two load doors into it); with the switch, doors that lead into the space the walker left by its last
   change of space are left out, so the ride's end takes the walker nowhere
   and it stays outside. Without it the walker is taken back into the vault
   at 967.2 s.

The opening walked with all of them (the wire step's arguments, the walkway
given by name, the input carried on from 955 s by `toward` commands along the
recorded exterior track to 1,015 s): against the recorded run, **274 of 274
stages to 960 s in the same order** (199 at the same second, the rest from
1.74 s earlier to 2.91 s later: the tutorial stage set riding up the shaft
comes 2.9 s later than on the caller's straight ride), 276 of 277 to 1,000 s (the tutorial quest's 360 and
370 at 980.66 s; its second 360 at 999.3 s missing). The walker leaves the
platform at 968 s along the recorded track and stops at 998 s
(x -83,776, y 91,159) against a dirt cliff piece whose face rises at 45.6
degrees, just past the walker's provisional 45-degree slope limit; the
recorded run's next stage (the next main quest's 20, at 1,005 s, from the
settlement's trigger) is not reached. This is the whole of M3's headless
walk: from the start to the exterior.

## The person's input (`--play-keys`)

`fo4-view --play-run ... --play-keys` drives the same walker (`fo4_play::walker::Walker`), built by the same
play options (`fo4_play::options::Play::walker`), on the same run thread as `--play-input FILE`; only where the
walker's commands come from differs. A scripted input is a list the walker reads ahead in; a person's commands
arrive while the walker runs (`walker::Arrivals`, `Walker::with_arrivals`). The window turns the keyboard and
the mouse into the scripted input's own commands (`fo4_play::input::Command`) at the play clock's second of the
frame they happen in, and the walker waits for them only as far as its next step needs to know them:

- before a tick ending at `t + tick` it waits until every command up to then is known, so the tick is cut at a
  command's second exactly as with a file and never at a frame's end;
- before standing it waits until every command up to `t + S` is known, where `S` is the longest standing slice,
  `--play-stand SECONDS` (a play option, a policy of the play mode, no game claim, off by default): a standing
  slice then lasts `S` at most and the walker looks no further than `S` ahead for a moving platform before it
  stands. A person's next command is not known beyond the present, so `--play-keys` needs `--play-stand`; give
  `play_run` the same value to replay. Without `--play-stand` the walker is as before (a standing slice runs to
  the next command), so every earlier output is unchanged;
- the window stamps a frame's commands at the second the walker's clock reaches with that frame (`play::Gate`:
  the horizon, or the horizon and what a busy run is owed), under the lock that moves the clock, so every
  command lies after every second the walker was told it knows; in a frame that adds no time (paused, a cell
  loading) no command is sent and the person's state waits for the next frame that does.

The key map (viewer policy, no rule; `crate::person` in the viewer): W, S, A, D hold forward, back, left, right
(left and right strafe); Shift holds run, whether it comes as a key of its own or only as a modifier of the
movement key's press (a tool that sends Shift+W as a flag on W, with no Shift key event of its own: the window
system's modifier change says Shift, `person::shift_of_modifiers`; the run lasts while a movement key is held);
the mouse turns and looks up or down while the left button is held (`--radians-per-pixel`, a viewer setting),
from the raw device motion when there is any, else from the window's cursor between its positions while the
button is down, read in the order the window's events came (`person::Drag`: a drag a tool sends as a warped
cursor, a press and a release that carries the cursor's end position, or all three in one frame, turns the view
too; both are never added); the arrow keys turn left and right at 90 degrees a second and look up and down at
60 (`person::ARROW_TURN_DEGREES_PER_SECOND`); each frame's look is sent as `face` and `pitch` (absolute degrees,
pitch within 89); E sends `activate`, after the frame's look; Escape sends `end`; P pauses (no command: the
window's clock stops, so the run and the walker wait). The walker has no jump, so no key jumps; `turn` and
`toward` have no key (the person's look gives absolute headings; `toward` is a scripted steering aid). The camera
looks where the person looks at once and stands at the walker's eye, which the walker shows the window at each
wait (each tick while it walks).

**The pad (`--play-pad`).** Viewer policy, no rule; none of it is measured game behaviour (`docs/unmeasured.md`).
With `--play-pad` (a viewer built with `--features pad`, on macOS only: elsewhere the switch is refused and the
keyboard and mouse play, `cli::PAD_DEVICE`) the window also reads a GIP pad over USB (the `gip-pad`
crate's reader, on its own thread; `crate::pad`), and turns it into the same held keys, looks and presses the key
map gives (`crate::person`), so the recording keeps its format and a pad session replays as a keyboard session
does. The numbers are our choice: the left stick past a radial dead zone of 0.24 (its length rescaled from there to
0..1) holds forward, back, left and right by its direction in eight sectors of 45 degrees (a key on past 0.383 of
the unit direction, off below 0.333, so a stick near a sector's edge does not flicker into the record) and run from
0.90 of full tilt (off below 0.80): a partial tilt walks, a full one runs, at the walker's two speeds; the stick's
speed between them is not the game's measured behaviour. The right stick past a dead zone of 0.20 turns at up to
120 degrees a second and looks up or down at up to 75, times the square of its deflection, sent as `face` and
`pitch` as the arrow keys' are, none while paused. A activates (on its press), Menu pauses and resumes, View or B
held one second ends the input (B is the thumb's resting button). Keyboard and pad play together: held keys of
either, looks added, presses of either. A window without the focus, or no pad, reads as nothing held or pressed,
and a button held through it presses again only after it is let go. The reader opens the pad with a USB reset and
claims it (`--play-pad-no-reset` opens it without the reset); one program at a time holds it, so any other that
does is closed first. No pad at the start, or one unplugged: the keyboard plays, the reader keeps looking on its
own thread, and one line tells each change (`play: pad: connected`, `play: pad: none (why)`).

Commands made while the play clock stands (the run busy building a walking world past the 0.25 s it may be
owed, a cell loading; not while paused) are kept in order with the window's wall clock and given when the clock
runs again (`play::Gate::submit`): from that second, each gap between two of them kept up to 0.5 s
(`play::DEFERRED_GAP_MAX`), a look replaced by a later look, later commands after them. A key held across the
stand stays held; a press made during it moves the walker for as long as it was held (up to the gap) instead
of arriving at one second with its release. The recording holds them at the seconds given, so the replay is
the same.

On screen (viewer policy): the title bar as before (the run's second, the last stage, the lines being spoken,
`E:` and what the activation would meet, `paused`); and in the viewport (`--play-hud`, on with `--play-keys`,
asked for in the `--play-input` window, never in headless frames; `crate::hud`), a small crosshair at the
centre (the activation's ray), under it `E` and what the activation would meet when that is a thing E uses (not
a static's collision or box, not a collision of no reference) and nothing otherwise, near the bottom the line
being spoken, near the top `paused` and `loading` (a cell loading or uploading, the walker's walking world being
built). The text is drawn with the viewer's own 5 by 7 ASCII font (`hud_font`; the pinned Bevy compiles neither
a text renderer nor a font), characters outside it shown as their ASCII look-alike or a question mark, by
quads of a camera of their own drawn after the scene. No menus (M6).

Quitting: Escape is the input's end. The walker stands to that second, the run goes on to its end as `play_run`'s
does after an input's end, writes its outputs, and the window closes. Closing the window instead stops the run
where it is (outputs as they stand), and so does a lost graphics device (the window says why, closes, and the
viewer exits with an error). The recording then ends with `SECONDS closed`, the last second the walker was given
(a comment line before it says why): the scripted input reads it as the end of every command and the walker,
given no later second, stops the run there, so the replay stops where the window did and gives the same outputs
(`walker::tests::a_record_closed_where_the_window_stopped_replays_to_the_same_stop`). `closed` is only ever the
last line and carries nothing else. A recording made before the line existed has neither `end` nor `closed`: its
replay goes on past the last command, and `scripts/windows/replay.ps1` says `CUT` and compares only up to the
session's last second.

### The recording (`--play-record FILE`) and what "the same" means

`--play-record FILE` writes each command the walker takes, as it takes it, in the scripted input's format
(`Event`'s text: numbers written as Rust writes an `f64`, the shortest text that reads back to the same value,
so every second and degree reads back bit for bit), after three comment lines naming the window's command line.
`play_run` with that file and the same play options (`--play-stand` among them) and new-game switches gives the
same run: the walker's ticks are on its own grid from the start second, cut at the commands' seconds, and those
seconds are the recorded ones, so the replay takes the same ticks, joins the same slices and gives the run the
same points, seconds and activations; the run is a function of its slices (what the window reads from it,
`View`, changes nothing). What is the same: every output file byte for byte (track, census, names, the two
next-blocker files, the timeline) and `play.txt` but its timing lines. What is not: the frames' timing itself
(the play clock's second of a command is a frame's end, not a tick's: the walker cuts its tick there, in the
session and in the replay alike), the wall clock, and what the window drew. Checked by a test
(`walker::tests::commands_that_arrive_drive_the_walker_as_their_recording_does`: frames of uneven length and
busy stretches, looks while walking, keys, run, strafe, activations, the end; the walker fed as they arrive and
the walker fed the recording give the same slices bit for bit) and by the window runs below.

### The synthetic person (`--play-keys-from FILE`, test and measurement only)

A file of timed events at seconds of the window's play clock (`key W|A|S|D|E|P|Escape|Shift down|up|tap`,
`button down|up|tap`, `mouse DX DY`, and four that read the window as a person does: `turn-to DEGREES` and
`pitch-to DEGREES` move the mouse with the left button held until the view has that heading or pitch,
`steer X Y` holds W and moves the mouse each frame toward the point from the walker's feet as drawn, letting W go
near it, and `aim-at X Y Z` lets W go and keeps the view on a point from the walker's eye). Its lines `pad LX LY
RX RY [a] [b] [menu] [view]` (sticks in -1 to 1, x right, y up, the buttons named held) and `pad off` are a scripted
pad (`pad::FakePad`): each state holds from its second of the play clock, read where the device's state is read,
so the pad's key map is checked without a pad. Its events are timed
by the play clock the window stamps commands with, which stands while a busy run is owed its most (timed by the
window's frames instead, its events came early while the walker's world was built again, and it lost the walk
at 313 s). The window writes them as the key, button and motion messages a keyboard and a mouse send, before the
input systems read them (`gpu::person_inject`, before `bevy::input::InputSystems`), so they go through the key
map as a person's presses do; held keys are pressed again each frame. It is an aid for checks and measurements,
not a way to play. A scripted input becomes one by `toward` → `steer`, `face` → `turn-to`, `pitch` →
`pitch-to`, `activate` → a tap of E, `end` → a tap of Escape; a tap ends a frame's events, so what follows it at
the same second comes a frame later. For the opening an activation became what a person does: look at the point
the scripted activation's ray met (`aim-at`), E 0.1 s later, the look back 0.15 s later.

**The opening played by the synthetic person** (the hands step, `k7` in its notes; release build, audio off,
the drawn step's window switches with `--play-keys --play-stand 0.1`, the scripted input of the exit step made
synthetic as above): 7,070 commands reached the walker (looks each frame while steering, keys, two activations,
the end at 1,015 s); **276 of 276 stages**, the scripted window run's, 188 at the same second, the others from
0.39 s earlier to 0.19 s later, three in another order where their seconds shifted; the walker's track within 65
units of the scripted walker's at every tenth second, and it stops where the scripted walk stops (the cliff face
past the vault's exterior, x about -83,777). 1,228 s of wall clock; 59.97 fps median (60.0 in every stretch
between loads, first percentile 54.6 to 56.1), lowest 1.27 fps at a load; peak resident memory 2.50 GB. The
recording replayed by `play_run` with the same options: every output file byte for byte (track, census, names,
both next-blocker files, timeline) and `play.txt` but its timing lines. An earlier whole session (`k6`) whose
synthetic person turned and pitched to the scripted degrees at 190 s instead of looking at the activator, about
25 units behind the scripted walker, met nothing within reach: the platform outside the vault was never raised,
the walker stood at its edge, 151 of 276 stages; its replay was byte for byte the same too. Where the synthetic
person differs from the scripted input it is a person's: it acts at a frame's end, a frame or two late, and
aims by eye.


### What the first session met (the person step)

A tester drove the window (`--play-keys`, the preset) through a desktop-automation tool in two sessions: its key
presses arrived, its mouse drags never turned the view, Shift with W never ran, the first view was white, the
outdoor rebuilds froze the picture and swallowed presses, and the run stopped at the opening's stage 475 with the
person on the shaft's platform. What each was and what changed (viewer policy unless a rule is named):

- **Looking.** The window read the left button's state at the frame's end and the cursor's motion as a sum over
  the frame. The window system sends a drag's motion with the release itself (a release brings the cursor's
  position before the button's change), and a tool that warps the cursor sends no motion between the press and
  the release, or all of it in one frame: the button was up when the motion was read, and both records hold no
  `face` or `pitch`. Now the button's press and release and the cursor's positions are read in the order the
  window's events came (`person::Drag`): the cursor's movement while the button is down turns the view when raw
  motion gives none (never both). The arrow keys turn at 90 and look at 60 degrees a second. Checked by a test
  that sends a tool's drag (no raw motion, press and release in one frame) to the person's system, and by the
  synthetic person's new `drag DX DY` and arrow keys in the window run below.
- **Shift.** The tool refuses a standalone Shift and sends Shift+W as a flag on W's press with no Shift key of its
  own: the window library then attests no left or right Shift, so no Shift key is pressed and `run` was never
  sent. Shift now also counts when the window system's modifier change says Shift while a movement key is held
  (`person::shift_of_modifiers`, `run_held`).
- **The first view.** Not the near plane and not the wall's texture: the light at the start's walls (2.6 to 3.0,
  the room's placed light at one or two units) is above 1, and the exposure is measured on the centroids of the
  lit triangles in view, mostly the town behind the walls (19,648 points, nine in ten under 0.66, scale 1.51).
  `--exposure-eye-visible` (`frame_exposure_seen_visible_v1`, in the preset) measures what the eye sees
  (`spec/light.md`, What the eye sees): the first frame shows the room.
- **On screen**: the crosshair, the prompt, the subtitle and paused or loading in the viewport (above).
- **Rebuilds.** A grid square left cost the walker's walking world (2 to 3 s on a quiet machine, 2.4 to 6.5 s
  during the session) and then the window's load of the cells' drawing (5.6 to 7.5 s on a quiet machine, 6.4 to
  15.8 s during the session: 7.2 s of it reading the drawing, 0.1 s the window's own walking world), one after
  the other, with the play clock standing; presses made meanwhile were stamped at the one standing second, so a
  press and its release arrived together and moved nothing. Now commands made while the clock stands are kept
  and given when it runs (above); the walker keeps the walking worlds it built last and takes the kept one for a
  cell it just left (`Walker::load`; 0.02 s instead of 2 to 3 s, 4 of the session's 10 rebuilds, outputs byte for
  byte); and the window starts loading the cell's drawing as the walker starts building (`Walker::with_on_load`,
  `Seen::next_cell`), so the two overlap. On the synthetic person's route (`k7` before, `L1` after, the window's
  frame log's stretches where the drawn place stood still): the five first crossings stood 10.5, 10.6, 10.7, 8.7
  and 7.7 s before, 7.6, 7.6, 7.7, 6.5 and 5.7 s after, the square crossed back 8.7 s before and 6.6 s after (the
  walker's 0.03 s, the rest the window's load); what is left is the window's load of the drawing, 5.6 to 7.5 s.
- **Arriving late.** The run in session B did not wait on a timed assumption: the person's E in the nursery met
  nothing (73 to 84 s: the view could not pitch toward the activator, and the run's stage that the activation
  follows came at 183 s), so the activation the scripted pace gives at 190 s never came and the stages that
  follow it (from 230) never did; 425 came from a trigger crossed on the street and 475 at 420 s from the
  caller's timed move of an actor. The ride itself is not timed to the scripted pace: walked 200 s late from the
  vault's site (headless, the exit step's arguments), the run sets the platform's stages when the person arrives
  (617.6 s), its graph starts the descent 15.6 s later and the walker rides it into the vault (stage 600 at
  652.0 s; scripted: 500.4 s). Of the opening's timed caller assumptions, the front door's open stands for the
  person opening the door, which the data names: with `--play-activate-opens REF` (`play_activate_opens_v1`)
  it leaves the run's switches and the person's activation of the door gives the open. The talks, the actor
  moves, the animation events and the activations in the vaults stay the caller's: the talks and the actor
  moves stand for what no player action of the run's carries (no talk action, actor moves not gateable by
  `--action-after`), and every one that follows a stage is already held until it (`--action-after`: at its
  second when the stage is done by then, else as soon as it is).

**The opening played late by the synthetic person** (`L1` in the step's notes; release build, audio off, the
drawn step's window switches with `--play-keys --play-stand 0.1 --exposure-eye-visible --play-activate-opens`
for the front door; the hands step's synthetic person made 200 s late before the walk from the vault's site to
the platform, its walk back and forth on the platform left out, a cursor drag and the arrow keys at the start):
the first frame shows the bathroom; the door's open came with the person's activation (stages 97, 100 and 110
at 90.16 s); at the site 200 s late the platform's stages came at the person's arrival (490 at 616.9 s, 495 and
500 at 617.6 s), the descent started at 633.2 s and the walker rode it into the vault (the window loaded the
vault's cell at 652.0 s), 260 stages in all (the input's later commands, timed for the scripted pace plus 200 s,
lose the rest of the walk as the headless late walk does); 6,928 commands; 1,413 s of wall clock for 1,215 s of
input; 59.96 fps median, first percentile 55.6, lowest 1.27 (a load); peak resident memory 2.20 GB (footprint
4.41 GB). The recording replayed by `play_run` with the same options: every output file byte for byte and
`play.txt` but its timing lines. The viewport's text was checked in a shorter run (`s2`) after a fix (a quad's
image changed after its material was prepared kept the first image): the subtitle and `E` with the door's label
under the crosshair are drawn.

### What the third session met (the way-out step)

A tester drove the window again (session B of the third play session: the whole opening, its last stage at
878 s, then the follow-on quest held at its stage 9 and the person could not leave the vault). What each was and
what changed (viewer policy unless a rule is named):

- **The way out.** Three causes, read from the session's record replayed by `play_run` with the ray's hits
  logged. (1) The pick: the postwar gear door's object bounds (959 by 660 by 735 units) hold the whole walkway
  before the exit console, so from every place on it the eye stood inside that box and the ray met it at
  distance 0; every activation went to the door, never to the console, whose own small box the ray meets from
  outside at about 50 units only when looking down at it. The door is a named platform, its collision placed by
  the elevator reading, so its box stood in the activation's list too. With `--play-pick-first-met`
  (`play_activate_ray_first_met_v1`) what the eye stands inside (a box holding the eye, a body met at distance 0)
  comes after everything the ray meets from outside, the named platforms' boxes are left out (their collision
  stands for them) and so is the box of a base that names no model (a light with no fixture hung over the device
  on the skeleton took the ray aimed at it). (2) The run: the console's activation and the device's on the
  skeleton were the caller's timed `--assume-activate` held until their stages; with `--play-activate-person
  REF` (`play_activate_person_v1`) they leave the run's switches as the front door's open did, and the person's
  E is the activation (an E before the reference's stage does what its handler then does: in the opening, the
  console before the device sets the quest's 5 and nothing opens). (3) The walkway: it ends at the gear door,
  which stood closed because the follow-on quest's 8 never came. The caller's two player animation events that
  follow the console's use (`--assume-anim-event player ...@880` and `@885`, both held until the quest's 7) were
  held for 30 s and then given at one second; the first plays the console's graph event and the second, at the
  same second, finds the graph between states and takes no transition, so the text key that sets 8 and opens the
  door never comes. That is the interpreter's gate (`--action-after` releases every held action of a gate at
  once; `crates/fo4-vm`, not edited here): what is missing is either a gate that keeps an action's offset from
  its stage (the two events 10 and 15 s after the console's use, as the caller's own seconds space them), or
  caller actions of every kind (animation events) given by the stepper with `NewGame::advance_to`, so the play
  mode could time them from the person's activation. The proof below gives the two events the person's late
  seconds by hand (a caller assumption of that run).
- **The 76 s after the ride down.** Not the window: sampled during the stand, the run's thread was inside the
  interpreter's load settling (`fo4_vm::load::settle` at the change of the player's area: every loaded
  reference's position, each placed actor's and moved object's through `track::stored_actor` and
  `track::stored_position`, whose `space_of` searches every placement of the load order for each reference;
  `track::Cells`, the run's index of placement cells, is not used on that path). Headless, the session's record
  replayed spends 61.3 s of the run's turn there (612.9 to 621.4 s of the run), 8.6 s at the postwar vault's
  arrival and 3.2 s at the dream's; the window's frames went on at 60 fps meanwhile, the play clock stood (the
  busy run is owed at most 0.25 s) and the title showed the run's last event's second. Not cut here (it is
  `crates/fo4-vm`'s: the index passed to those reads would cut it). The viewport now says `loading` whenever
  the play clock stands for more than 0.5 s while nothing is paused, and the title shows the play clock's
  second (the clock the walker goes by), not the run's last event's.
- **The seats at the pods.** The first is the furniture the run seats the player in (a pod placed in a cell of
  its own, the dream's; the reference headless run seats it there too, at 730.1 s); the second, the player's
  pod in the postwar vault. The window loads and draws that cell where the player is taken (6.3 s). It is dark
  by its own data under the drawing's readings: its ambient is near zero (0.004) and of its 211 placed lights
  162 are off at load under `xesp_child_flag_agrees_chain_v1` (`--draw-child-flag-agrees`), 107 of them
  children of one initially disabled light marker of a later quest's memory set that the run never enables; 49
  light the room (156 without that reading). No change: which reading holds is the pending rules'.
- **The viewport** (`--play-hud`): the prompt is a short action and a plain name from the record's type and
  its display name (`E  open <name>` for a door or a container, `E  use <name>` otherwise, the type when a
  door has no name: `fo4_view::play::prompt_of`), the record keys and distance in the title bar; subtitles
  show only the lines whose text the data settles, wrapped to three lines (what the timeline says about the
  others goes to the title); the objective the run displayed last and has not completed (the quest's own
  objective text, read through its string table; when that text is empty, the quest's display name: the
  opening's four objectives with a text name string table entries that hold an empty string, 4 of the 15 empty
  entries among the main table's 43,730, so before the deck step the line stayed hidden from the evacuation to
  the platform; `fo4_play::state::Texts::objective_line`, viewer policy) in the top left corner; after E,
  `opened`, `used` or
  `nothing happened` in the prompt's place for 1.5 s (the run's effects and logs before and after the slice the
  activation came in).
- **Markers and heads.** The bright shapes at the checkpoint and in the pod room are the cast's placeholder
  markers for actors the drawing refuses (the cast lines count them: 6 at the checkpoint, 19 to 20 in the pod
  room), not placed editor markers; the window's log now lists each marker's reference and reason and each
  character drawn without its head (`play: cast: ...`).

**The way out played late by the synthetic person** (`L8w` in the step's notes; release build; the person
step's late route with the person's E at the device on the skeleton at 1,061.6 s and at the console at
1,071.6 s, aimed at their boxes; the window switches of the preset plus `--play-pick-first-met`,
`--play-activate-person` for the two references, the two animation events at 1,081 and 1,086 s): the follow-on
quest's 3, 4, 6, 7, 9, 8 and, riding the exit elevator up, 10 and 15 at 1,155.4 s; the walker leaves the vault
and stops at the cliff face past it, as the scripted walk does; 276 stages, the headless run's (`L8c`) in the
same order, 139 at the same second, the rest within 0.18 s; 59.97 fps median, first percentile 54.7, 81 frames
over 250 ms (loads); peak resident memory 2.22 GB. The run stood 61 to 65 s at the vault's arrival (above).

### A late person keeps the caller's spacing (the gate step)

The interpreter's gate (`quest_run --action-after`) released every action it held at the second its stage came,
so a person late against the scripted pace got the caller's spaced events at one second. With
`quest_run --action-after-offset` (`caller_action_after_keeps_offset_v1`, off by default; `fo4_vm::run::NewGame`)
a held action keeps its offset from its gate: when the stage is done, it happens at the stage's second plus its
own second minus the gate's reference second (never before the stage), and the gate's actions still waiting
for their second move as much (never before it).

- **The reference second** is the written second of the caller's action in whose turn the stage was done, else,
  for a stage the run sets by itself, the earliest held action's second on that gate. Why: the opening's gates
  are written as a chain, each naming the stage the caller's previous action sets (the device on the skeleton
  sets the follow-on quest's 4 and the wrist computer's event 5 s later waits for 4; the console sets 7 and the
  two player events 10 and 15 s later wait for 7), so the caller's own seconds space each action from the one
  that set its stage; the earliest held action alone would put the first event at the console's second, not 10 s
  after it. A stage the run sets itself (the opening's 780, by the scene clock, before the spouse's 14 events)
  has no written second; the earliest held action stands for it, which keeps the spacing among the gate's actions
  and gives up the 7.5 s the reference run had between the stage and the first event.
- **The person's activation as written.** With `--play-action-after-offset` (`play_activate_written_second_v1`,
  off by default; `play_run` and the window, in the opening preset) the play mode gives the run
  `--action-after-offset` and, for each timed open or activation it leaves to the person
  (`--play-activate-opens`, `--play-activate-person`), `--input-action-at open|activate REF@SECONDS` with the
  second the caller wrote for it (`fo4_play::options::Play::run_args`): a stage the person's activation sets takes
  that second as its reference. The exit needs no hand timing: the two events come 10 and 15 s after the person
  uses the console, as the caller's seconds space them after the scripted use.
- **Late runs, the original arguments** (the exit step's switches, the agreeing flags, `--play-pick-first-met`,
  the device's and the console's activations the person's; no hand-moved second; headless, notes `b1L200`,
  `b1L400`): 200 s late, the follow-on quest's 4 at 1,061.6 s (the person's E), 6 at 1,066.6, 7 at 1,071.6 (E at
  the console), 9 at 1,086.6, 8 at 1,087.27 (the gear door opens), 10 and 15 at 1,155.36 riding the exit
  elevator up; 276 stages, the reference run's set; the walker leaves the vault and stops at the cliff face past
  it. 400 s late: the same 276 stages, the exit's 4, 6, 7, 9, 8 at 1,261.6 to 1,287.27 s, the ride up at
  1,355.36 s. Without the switch, 200 s late, the run reaches 260 stages: 7 and 9 at the console's second, no 8,
  the walker stays in the vault.
- **In the window** (notes `WL200`; release build; the way-out step's late synthetic person with its untouched
  seconds, the preset's window switches with `--play-action-after-offset`): the same 276 stages in the same order as
  the headless run, 136 at the same second, the rest within 0.22 s; the exit's 8 at 1,087.30 s, the ride up at
  1,155.39 s, the walker at the cliff face; 1,314 s of wall clock for 1,215 s of input (1,424 s in the way-out step's
  window proof), 59.97 fps median, first percentile 54.9, 42 frames over 250 ms (31.6 s, loads; 81 and 59.5 s
  before); peak resident memory 2.62 GB (footprint 4.74 GB). 400 s late (`WL400`, the same person with every command from 600 s on 200 s later): the same 276 stages in the
  headless run's order, 136 at the same second, the rest within 0.18 s; the exit's 8 at 1,287.29 s, the ride up at
  1,355.37 s, the walker at the cliff face; 1,519 s of wall clock for 1,415 s of input, 59.97 fps median, first
  percentile 55.0, 48 frames over 250 ms (36.5 s); peak resident memory 2.52 GB (footprint 4.77 GB).

**The settle at a change of area.** The interpreter's load settle (`fo4_vm::load::settle`, at each change of the
player's area) found each loaded reference's cell by searching every placement of the load order
(`track::stored_position` without an index); it now looks the cell up in the run's index of placement cells,
read once (`track::Cells`, `track::stored_position_with`), with the same answers (`Cells::read` keeps a record's
first membership, as the search finds it). Seconds of the settle at each change of area, headless (the exit
step's on-time run and session B's replay, timing builds that only print them): the vault's arrival 61.7 and
61.8 s before, 0.10 s after; the dream's cell 3.1 and 3.2 s, 0.10 s; the postwar vault 8.7 s, 0.15 s. The whole
run's turn 122.0 s before, 48.4 s after (session B's replay: 137.4 s, 64.2 s; the opening's whole `quest_run`, no
play, 117.0 s and 25.8 s of wall clock). Every output byte for byte. In the window (the exit step's scripted input
to 805 s, the window switches, timing builds): 69.4, 4.0 and 10.5 s before, 0.10, 0.12 and 0.17 s after; the run's
outputs and the 15 frames written byte for byte the same.

**The window's load at a crossing** (viewer policy). Timed by phase in the same window runs: of each 5.6 to 8.1 s
load of a grid square's drawing, 1.6 to 2.1 s went to opening the plugins and archives again, 1.0 to 2.4 s to
finding the cells about the square (every exterior cell of the world read for its grid), 0.7 to 2.3 s to the cell's
references and models, 0.4 to 1.2 s to the cast's, the dormant references' and the platforms' reads, 0.3 to 1.6 s to
the draw list, 0.2 s to the terrain and 0.3 s to the upload's conversion. The scripted window's cell loads now run on
the play data thread, which opens the game data once as the run starts and keeps it for the cast's builds and the
cell loads alike (`fo4_view::play::data_worker`, `load_scene_with`); a load gives what a load that opens the data
gives; a cell load waits for a cast build in progress. The nine loads of the same run: 7.64, 7.44, 7.70, 6.35, 5.71,
6.17, 3.60, 5.91 and 4.63 s before, 5.80, 5.64, 5.68, 4.58, 3.83, 5.30, 1.87, 5.76 and 2.91 s after; the run's
outputs and the 15 frames byte for byte the same; resident memory 2.28 GB before, 2.71 GB after, footprint 4.30 and
4.00 GB. One set of open archives for both: a first try with a thread of its own for the cell loads kept three
sets open (186 archive handles, 248 files, 285 at the start) and the window started from its app bundle, under
launchd's limit of 256 open files, lost its run at the start (its error was not kept: stdout and stderr went to one
file; the limit is the likely cause, not confirmed); with the shared thread the window holds two (124 handles, 178 files, 215 at
the start), and no load opens a third as each did before. Not cut: the grid search (a world's grid index read once,
`fo4_scene::grid::WorldGrid`, answers for one centre's own grid only, so it does not stand for `grid::around` at
every centre as it is), and the models both sets of cells share (the loader is made anew per load).

**The cast's placeholder shapes, by reason** (the window log's `play: cast:` lines of the 200 s late window run, the
whole opening; distinct actors per reason): a leveled list leaving two or more candidates (races, skins, outfits or
sections) 27, a template leaving two outfits 8 (the faces step's readings `--actor-leveled-seed` and
`--actor-template-bits` choose them; they are off in the preset), a model citing a material path without its root
folder together with a texture no archive holds 9 (`fo4_nif_material_data_relative_v1` rejects such a path by design,
`spec/citation-roots.md`: no repair), a skinned shape with an effect falloff 2 (posed normals: skinning work, not
started), no skin, no race skin and no outfit 2 (no model to draw), a transform controller the build does not run 1.
None is a defect against an existing rule; nothing changed. Whether the preset takes the faces step's two readings
is the owner's choice.

### The platform waits for every arrival (the deck step)

Both play sessions after the gate step stopped on the raised descent platform: the person boarded it (the opening
quest's 495 at 860.3 and 633.3 s) and 500 never followed. The boarding handler counts the arrivals of the seven
references stage 470's fragment registers for distance events about the platform's centre (the player, the spouse
and five other actors) and sets 500 at the seventh. The spouse never arrived: the caller's two moves of her (`--assume-actor-at`, written at
420 and 466 s, where the reference run's spouse walks to the platform) came before the checkpoint's stage whose
fragment moves her to the escort marker (465, at 692.2 s in session A, 517.2 s in session B; 366 s in the reference
run), and a native move after an assumed one puts the actor where the native put her (`world_actor_placed_position_v1`),
so she stood at the escort marker for the rest of the run. Not a regression of the way-out or gate steps: the same
records replayed without `--play-action-after-offset`, and with the way-out step's `play_run`, skip 500 as well; the
person step's session B reached 500 only because its 465 came at 465.70 s, 0.3 s before the second move.

With `quest_run --action-after-actor-moves` (`caller_actor_move_after_v1`, off by default) an `--action-after` gate
also names the assumed moves of its actor at its second; the deck step's run arguments (`track/open3-graph.args` in its
notes) hold both moves of the spouse until 465. Under `--action-after-offset` each keeps its offset from the stage:
465 is done in the turn of the checkpoint talk written at 366 s, so the moves come 54 and 100 s after the person's 465.
Session B's record now gives 465 at 517.2 s, her moves at 571.2 and 617.2 s, 495 and 500 at 633.28 s, the descent
(510 at 642.3 s) and the vault, 680 and 690 at 743 s, to the end of the input; session A's 465 at 692.2 s, 495 and 500
at 860.29 s, 510 at 869.3 s and the vault to 970.7 s, to the end of its input. The on-time person is unchanged (the
same 276 stages at the same seconds), and so are the gate step's 200 s and 400 s late runs. Session B's record
replayed in the window gives the headless outputs byte for byte, down the platform at 633.28 s.

**The sweep.** From an on-time synthetic person (the front door, the device and the console the person's E), at each
of the 25 stops of the opening three persons: late (every command from the stop on 60 s later), early (every command
from the stop on earlier by the time the walker stood there, at most 60 s) and arriving early (only the walk to the
next stop earlier, the presses and the rest on the script's time); 66 headless runs. Late: 24 of 25 reach the reference
run's 276 stages and ride the exit elevator up; the one left (60 s late from the checkpoint's last stop) rides the
platform down but its ride ends without the load door taking the walker, a ride-end edge of the play mode (the same
person 8 s earlier at that stop goes through; their positions differ by a ten-thousandth of a unit). Arriving early:
12 of 20 go through, and two of the eight left are the sweep's own fault (it moved a walk away onto the second of the
device's or the console's E). Early: 3 of 20; most of the rest are the synthetic person's (below). Still stalling, not covered by the caller's moves: the escort scene at the checkpoint, whose
first phase waits on the player's distance, never completes for a person standing at the meeting point before the
checkpoint talk starts it (arriving 19 s early), and its later phases' package moves of two or five actors are
dropped when the person boards the platform before them (7.5 and 19.5 s early): fewer than seven arrivals, no
descent; a person ahead of the story after waking crosses the trigger of the follow-on quest's 3 before its stage
(60 s early) and never crosses it again; a person ahead of the story in the prewar vault falls through its floor (the
walk from the nursery or the evacuation's start 47 to 57 s early); a press of E before its stage (the crib, the device,
the console) is pressed once by the synthetic person. Early persons also leave the house before the broadcast and
never come back (the broadcast waits for the hallway, as session A's person found), and walk off the platform or into
the vault's closed inner gate with commands written for a later moment; neither is a stall of the run.

**The objective.** The run displays the opening quest's objective from the evacuation (296.97 s in session B) to the
platform; its text names a string table entry that holds an empty string, so the viewport drew nothing. It now shows
the quest's name in the top left corner (the frame at 315 s of session B's window replay). Before the evacuation the
run displays no objective: the nursery shows none.

**The first three crossings.** Their 3 by 3 squares hold 1,956, 1,911 and 1,879 placed instances (the house's square
alone 711) against 1,170, 779 and 1,170 for the next three. In session B's window replay the loads took 5.86, 5.64 and
5.72 s, then 4.55, 3.86 and 4.52 s; the step that grows with the instances is joining the cells around (the
`around 1` line: 1.89, 1.99 and 2.34 s against 1.06 to 1.08 s), then the draw list. The grid search itself takes 0.07
to 0.09 s (timed alone: the gate step's reading that it cost 1.0 to 2.4 s timed the search and the join together).
Session A's first crossing (11.0 s) also waited about 2.8 s for a cast build the window had asked for at the
crossing's second on the one play data thread (a race between the run's change and the walker's crossing; session B's
replay has none). Not cut: a window that asks for no cast build while a crossing is under way was tried and left out
(it moved cast builds by a frame and changed 3 of the 15 frames of the scripted window run, with no wait in the
replays to show for it); the join and the draw list of the overlapping cells, read again at each load (the loader is
per load); the store's types are not shared between threads, so the cast cannot get a thread of its own without a
second set of open files.

### A person ahead of the story (the early step)

The deck step's sweep left six early-arrival stalls and one missed ride end. Each was traced in the run's names file
and the walker's track; three are covered by new readings, each behind its own switch (off by default, on in the
play preset's run arguments or play options), and three are the game's own waits as far as the data tells.

- **At the checkpoint before the guard's talk ends** (arriving 19.4 s early). The escort scene's first phase completes
  on the stage the guard's hello line sets at its end; that line holds only from a stage the checkpoint's scene sets
  while the person waits (357.7 s). The early person entered the guard's hello distance at 351.3 s, before that stage
  (no line held), and stayed inside; a hello is offered only on an entry, so the line never played. `quest_run
  --hello-owed` (`dialogue_hello_owed_v1`): an entry that played no line stays owed while the player stays inside and
  is offered again at the first settle after the quest log grows. The line now plays at 357.7 s and its end sets the
  escort's stage at 364.7 s (the reference run: 377.7 s); the person goes through (the reference run's 276 stages).
- **Boarding the platform 19.5 s before the others.** The boarding trigger stops the escort scene; its second wave of
  package moves (two actors, due 1.3 s later under the caller's 10 s) was dropped with the scene, so six of the seven
  registered arrivals came. `quest_run --package-moves-outlive-scene` (`pack_destination_outlives_scene_v1`): moves
  already scheduled stand when a script stops the scene. The person now goes through (276 stages, the descent 19.5 s
  earlier).
- **The ride's end missed** (60 s late from the checkpoint's last stop). A temporary trace of the ride end showed the
  walker, pushing into the shaft wall, off the deck 0.25 s before the ride's last key and falling 2 units above it
  when the key passed: the end is noted only when the walker stands on the piece at that tick. `play_run
  --play-elevator-door-landing` (`play_elevator_end_landing_v1`): such a ride ends for the walker when it next stands
  on the piece. The person now goes through (276 stages).
- **The rider pushed into the shaft's rock** (the 25th session, both records, the last 2 s of the descent). A
  temporary trace of the second record's replay: the walker stood on the deck's rigid part the whole way, no key
  held, and from 1159.66 s the terrain over the shaft (the deck passes about 300 units below its surface) touched
  the capsule; its push-out moved the walker 177 units sideways in 1.7 s, the last 0.7 s in jumps of 3 to 30 units
  a tick between opposite terrain normals, and the eye went with it into the rock. `ride_check` had found the same
  in its own trace and named `walk_ride_rider_passes_terrain_v1`; the play mode had not read it. `play_run
  --play-elevator-through-terrain` (in the preset) sets `pass_terrain` on every ride the named platforms put into
  the walking world: while the walker stands on a piece the terrain is hidden, and shown again when it steps off.
- **The rock drawn inside the shaft** (the 25th session, both records, the descent's last 5 s; round 27). The
  drawn terrain itself: the cell's stored heights lower the terrain inside the entrance's opening into a cone about
  3,700 units deep whose bottom lies about 5,200 units high under the deck, and the deck rides down to about 4,990;
  the cone's walls stand inside the shaft model's walls. No read field holes it: the cell's quad bits are clear, the
  LAND holds no uninterpreted subrecord, its unknown bytes are the usual ones, and the quadrant's five landscape
  textures are plain ground. `fo4-view --draw-ride-cuts-terrain` (`play_ride_terrain_cut_v1`, in the preset): while
  the walker stands on a named platform's moving part (the ground its feet stand on is the part's ride piece:
  `fo4_play::elevator::PartMotion::carries`), every terrain triangle whose horizontal extent meets that part's
  collision box where it stands is left out of the window's drawing (`fo4-view`'s `scene::ride_cut` and
  `scene::terrain_kept`); the terrain is whole again once the walker stands on no moving part. The run, the walking
  world and the headless frames are unchanged.
- **The cryo aisle's empty bays** (the 25th session's second record; round 27). All thirteen pods of the aisle (twelve
  of one furniture base, the player's of another) were refused at render readiness, the preset's furniture switches
  on. Their record blockers besides the fields `--draw-furniture-fields` sets aside: OBTE (a 32-bit count of 1), OBTS
  (one 18-byte object template entry whose include and property counts are zero, closed by an empty STOP: it names no
  part to add) and, on the player's base, ATTX (a 4-byte localized string: text). `--draw-furniture-template`
  (`furn_template_text_render_unchanged_v1`) sets them aside for the drawing. Their model blockers (particle systems
  and their controllers, the door sequences, a behaviour graph's extra data, blocks the reader does not decode) are
  left to `--draw-furniture-parts` (`furn_unmoved_parts_drawn_v1`, now in the preset), whose reading leaves out every
  shape a controller or sequence can drive: on the twelve pods of one base the door sequences reach every shape, none
  was kept and they stayed refused. `--draw-furniture-at-rest` (`furn_parts_drawn_at_rest_v1`, with it) reads a
  furniture's parts at rest: the driven shapes drawn at their stored transforms, as the rest rules draw an idle
  manager's model; the particle systems and the shapes reading an open blocker still left out.
- **The objective that points at the player's pod is never shown** (the 25th session's second record; round 27,
  explained, nothing changed). The quest's stage fragments, in the game's order: stage 630 shows objective 130, 680
  completes it and shows 140, 700 completes 140 and shows 145, and 710 (the end of the comfort scene) completes 145
  and shows 150, whose target is the player's pod's alias, only when stage 720 (the player using the pod) is not done.
  In every recorded session 710 comes only from the pod's own activation handler, which sets 720 first, so 150 is
  completed and never shown. In the second record of the 25th session the chain stopped much earlier: the quest's
  stage 410 was never set (the person entered the broadcast trigger only before its prerequisite stage 400, set at
  685 s, and the default trigger script sets its stage only on an entry made after the prerequisite), so the hill
  quest's stage 10 and its stage 500 never came, the marker those stages disable stayed enabled, and the five
  neighbours that ride the elevator, children of that marker with the opposite-state flag, stayed disabled: in the
  vault their MoveTo does not load them (`world_load_reference_enters_v1` loads only an enabled reference, a temporary
  trace of the run's loads showed it), their OnLoad handlers never register the animation events the caller's
  timed actions wait on, stages 644 to 646 never come, and the caller's activation of the suit giver, gated on 646,
  never runs. That is the data and the person's path under the rules the run already reads, not a fault found in
  the run; no cue was written this round.
- **Walking through the checkpoint gate 7.5 s early.** The person crossed the two stage triggers past the gate before
  the guard's talk set their prerequisite, and the default trigger script sets its stage only on an entry made after
  the prerequisite: the escort's later phases wait for them forever. The data says the game would not let the person
  there: the gate stores a collision marker's box (a modelless static's box primitive), and the stage the guard's
  line sets disables it. The play mode's walking world places no such box. `--play-marker-boxes`
  (`play_collision_marker_boxes_v1`) places the boxes whose base carries the obstacle flag (the light volumes' base,
  which stores the same primitive, does not) and lets the live world take them out when the run disables them; the
  activation's ray passes through them. It is not in the preset: the house's front door has such a box too, removed
  when the door's opening stage comes, and every recorded input (the synthetic persons' and the three human
  sessions') walks up to the door through where the box stands, so the walker stops 70 units short and the E at the
  door meets nothing. With the switch off this stall stays. (The gate-box step: the front door's box stores another
  collision layer word than the gate's and is left out under `--play-marker-box-layers`, both now in the preset;
  below, The front door's box and its layer.)
- **Leaving the nursery or the evacuation's start 47 to 57 s early** (the "ahead of the story" pair). The person
  entered the hallway's trigger before its prerequisite stage and stood inside; the stage came with a later entry,
  and on the scripted time the person then crossed the street's stage triggers before the broadcast set theirs. Each
  is the default trigger script's rule (an entry before the prerequisite does nothing): the game also waits for a
  later entry. The fall out of the world that follows: with the story stalled the run never seats the player in the
  pod, the walker stays in the prewar vault and walks commands written for the postwar vault; at the end of the room
  east of the cryo hall it walks through a door into the part of the cell nobody built. The postwar cell places a
  hall end piece there; the prewar cell places only the door, whose collision is refused (the door record's `FNAM`
  layout is not read: every placed door, `spec/play.md`, Doors). Not a reading defect of this step; nothing changed.
- **After waking, 60 s early.** The sweep moved the walk 60 s back from the stop, to before the wake (812 s): the
  walker walked in the dream room while the run held the player in the pod, never reached the follow-on quest's
  trigger, and nothing was crossed before its stage. The same walk moved back only to the wake (21.65 s) goes through.
  The game holds the player in the pod; the play mode's walker is not held while the run seats the player (a gap,
  not covered here).

**The crossings.** The fifth session measured 4.7 to 9.6 s at the six outdoor crossings, the deck step's replay 4.6
to 7.1 s, with the same viewer code. The window logs show every phase slower in the session by about the same factor
(the cells-around join 3.6 to 4.1 s against 1.9 to 2.3 s, the rest of each load likewise) and the cast builds on the
same thread too (3.4 to 6.7 s against 2.0 to 2.8 s for the same work): the machine was busier during the session (the
tester's own tools, 41 % of memory free), not the build. Replayed on a quiet machine to 700 s and measured as the
session's report measures (from the first still frame before the scene's change to the first frame of the new one):
6.49, 6.10, 6.28, 4.84, 4.00 and 4.55 s. Each load read its 3 by 3 squares' models, materials and textures from the
archives again, six of the nine squares the same as the load before. The window's cell loads on the play data thread
now keep the scene assets one load read for the next (`load::KeptAssets`, viewer policy; a load whose path policy
and clock switches differ, or assets above 768 MiB, start empty): 6.11, 3.35, 3.17, 2.76, 2.22 and 2.30 s (the
cells-around join 0.08 to 0.41 s after the first); the run's outputs are the same byte for byte and the window's
resident peak 2.23 GB against 2.38 GB. Frames of a person's record replayed in the window are not a reference: their
exposure is measured at seconds that follow the window's frames (283.051 against 283.069 s in two runs), so five of
48 differ in brightness between any two runs.

### A person out of a closed door (the board step)

The third session of the day stopped on the raised descent platform with 495 and neither 490 nor 500; the same stall
as in the fourth attempt's report, which had a different cause (the spouse, the deck step). Replayed headless from its
record, byte for byte, the stall is upstream of the platform:

- **The platform needs the street's chain.** The platform's own trigger sets the second quest's 91, and with it the
  opening's 490, only when that quest's first stage is done; the boarding handler sets 495 on the player's arrival and
  500 when its count of arrivals reaches the seven that stage 470's fragment registers. The record gives two arrivals
  (the player at 446.3 s, the spouse at 466 s): the five others are the crowd, which the second quest's chain of
  scenes walks to the platform. That chain starts with its first stage, set only by the fragment of the opening's 410,
  which only the trigger in front of the house sets, on an entry after 400 (the default trigger script).
- **The person left the house 33 s before 400.** The house's front door is closed by the fragment of the stage that
  ends the salesman's visit (117.9 s in the session) and its activation blocked from the stages before; the
  fragment of 400 (248.07 s), the evacuation, opens it and unblocks it. The person walked through it at 214.9 s
  (the play mode places no collision for doors), stood in the trigger of 410 from 215.3 to 231.1 s, before its
  prerequisite, crossed the next two triggers of the street (the chain's 20 and 120) before the chain's first stage,
  and never came back: 410 and the whole chain were never set. A caller's assumed entry into that trigger at 249 s
  confirms it: 410, the chain from 10 and, at the platform, 490 at 445.7 s and 495 at 446.3 s; still no 500.
- **And walked through the checkpoint's gate 6.3 s before 470.** The two stage triggers past the gate (the chain's
  350 and 80, whose stages move the escort scene's actors to the platform) were crossed at 382.0 and 382.8 s,
  before 470 (388.3 s) set their prerequisite: the collision marker's box across the gate, which 470 disables, is
  not placed by the preset (`play_collision_marker_boxes_v1`, the early step).

`--play-held-doors` (`play_door_closed_blocked_holds_v1`, off by default, in the play preset): the play mode reads the
run's `SetOpen` and `BlockActivation` calls (`fo4_play::live::RunState::doors`), and a loaded door that the scripts last
closed with its activation blocked stands in the walking world as the box of its base's object bounds placed by the
reference (`world::Built::held`, kept in the live world's dormant piece and shown by `Live::apply`), until a script
opens it, unblocks it or disables it; the activation's ray passes through it. In the opening two doors are held: the
house's front door from the end of the salesman's visit to the evacuation (117.95 to 248.14 s in the session's
replay) and the nursery's door between the two stages that close and open it.

What the records give with the switch:

- The third session's record: the walker is held at the front door from 214.94 s (the first point where its track
  leaves the recorded one) until the door opens; the rest of the record, written for a person already down the
  street, then walks it back into the house: the run stops at 402, short of the stall it had. A record made through
  the door cannot replay past it.
- The same person waiting at the door (the record's commands from 214.93 s moved 34.1 s later, the keys released in
  between): 410 at 249.4 s, the street's chain, 490 at 479.8 s and 495 at 480.4 s; no 500, the gate crossed 6.4 s
  before 470. Waiting also at the gate (from 415.96 s, 8 s): 350 and 80 at 424.1 and 424.9 s, 490 at 487.8 s, 495 and
  500 at 488.4 s, the descent (510 at 497.4 s) and the vault below (600 at 522.9 s).
- The second session's record (normal pace) gives the same outputs byte for byte; only the play report gains the
  switch's lines. The first session's record leaves the recorded track at 329.98 s: its person stepped out of the
  closed door during the broadcast and came back (the session's report: a premature trip to the doorstep), and the
  record's later commands walk the held walker elsewhere. Without the switch every record replays as before.

Not covered here: the gate (the marker boxes stayed out of the preset: under them the on-time synthetic person is
stopped 144 units from the front door at the salesman's visit, beyond the activation's reach, so the door cannot be
opened; the gate-box step below reads why). Doors the scripts close without blocking their activation, and doors closed as
placed, still place nothing (the door's open state and a person's opening of it are not read).

### The front door's box and its layer (the gate-box step)

The board step left the checkpoint's box out of the preset because, under `--play-marker-boxes`, the house's front
door's own collision marker box held the on-time synthetic person 144 units from the door at the salesman's visit,
beyond the 150-unit reach the caller gives. Read from the records and this project's code only:

- **The box is built as the data places it.** Its position is its `DATA` position, 52 units from the door's centre
  and 49 units into the room along the door's normal: no rotation reading moves a box's centre, so the box stands in
  the room in front of the door whatever the order of its angles. Its three stored angles (about -13.5, -10.8 and
  322.1 degrees) turned under the measured placement convention (`refr_rotation_zyx_v2`) give one tilt of 17.2
  degrees about a horizontal axis along the door's width (the box's own x axis stays level), the plainest shape an
  author's turn makes; the other order gives a box tilted about two axes. `XPRM` holds the three bound words, a
  colour, one more float and the kind word: no offset of the primitive. Read as half extents (98 by 35 by 145, the
  reading the vault shaft's platform box and the trigger census support) it spans 4 to 111 units into the room at
  standing heights; the walker's capsule (radius 16) is held 107 units from the door's face. Read as full extents,
  or with the other rotation order, the box still covers the point every recorded person stood at to open the door
  (42 units from it).
- **It stands at the visit.** The reference is persistent, stores no enable parent and is not initially disabled;
  the run disables it at 243.5 s, after the visit (90 s).
- **The capsule and the reach are not the cause.** With radius 0 the walker would still stand 95 units from the
  door's face; from where it is held a person aiming at the door meets it within 150 units (110 to its near edge,
  136 to its centre: the activation's ray passes through marker boxes). The synthetic person's activation is
  written as a fixed look for its own standing point, inside the box, and from the held point that look leaves the
  door 220 units away.
- **It stores another collision layer than the gate's box.** The reference's `XTRI` word (xEdit's published name for
  the subrecord: the collision layer; `spec/record-layouts.tsv`) is 40 on the front door's box and 35 on the
  checkpoint gate's. Over the load order (`gate_probe` census, a temporary probe kept outside the repository), of
  the 2,234 boxes whose base carries the obstacle flag 942 store no `XTRI`; 35 is stored by 2, 40 by 2 (the door's
  and an initially disabled box beside it), 44 by 1, 49 by 860 (620 of them initially disabled or under an enable
  parent), 31 by 208 (131 of them tilted, against 270 of the 942 without a word), the rest 0, 1, 3, 15, 17, 22, 26,
  27, 28 and 53. In the engine's layer list as prior knowledge has it, 35 is the collision box, 40 the item pick (a
  layer only the activation's ray tests), 31 the stair helper, 49 the navigation cutter; the census's tilted stair
  helpers and enable-parented cutters (navigation cutters of buildable places) fit that numbering. With the door's
  box left out, the on-time person then stopped at the vault exit: a box 133 units tall across the way to the exit's
  elevator, word 49, whose editor id names a navigation cutter.

`--play-marker-box-layers` (`play_collision_marker_box_layer_passed_v1`, off by default, needs
`--play-marker-boxes`; `world::PASSED_LAYERS`, `world::marker_box_left_out`, `MarkerBox::layer`): a box whose
reference stores the word of a layer a walking character passes (the ray picks' 39 to 44 and the navigation cutter's
49) stays out of the walking world, counted in `play.txt`; a box storing no word or another word stands as before.
In the opening it leaves out the front door's box and the vault exit's; the gate's box (35) stands, and so do the
eleven boxes about the start that store no word. Both switches are now in the play preset.

What the records give (outputs outside git):

- The three person records with the new switch off: every output byte for byte as recorded (play.txt apart from
  its timings), as in the board step.
- The on-time synthetic person under the board step's preset and under this one: the same 276 stages in the same
  order to the vault exit. Six seconds at the checkpoint move by at most 4.4 ms: that person's own standing point
  there lies 4.5 units inside the gate's box, so the walker is held against the box from 370.97 s until the run
  disables it at 377.67 s (the stage that opens the way) and then takes the 4.5 units. Under `--play-marker-boxes`
  without the layer reading the same person stalls at the door (144 stages), and with the door's box alone left out
  (pick layers only) it stalled at the vault exit's box (263 stages).
- The board step's waiting person (the stalled session's record held 34.1 s at the door and 8 s at the gate) gives
  the board step's 220 stages byte for byte in their seconds, 500 at 488.42 s.
- The same person held at the door only (the gate case): the gate's box holds the walker from 416.07 s, but the
  walker slides along it, round its end, and enters the stage triggers past the gate from 417.51 s (the last at
  418.60 s), 3.8 s before the stage that disables the box (422.41 s): no 500. The box spans 148 of the gate frame's 262 units;
  the rest of the frame is a static whose model carries a transform controller (rest `transform-varies`), its
  collision refused, so nothing stands where the walker goes round (the refusal was read here as
  `UnsupportedAnimationRuntime`; the gate-frame step found it to be the reference's four unread fields, below).
  Placed as stored as a diagnostic (`--play-elevator` naming that static, a caller's option, not in the preset), it
  closes the gap: the walker is held until 422.41 s and crosses neither trigger early; the record's later commands,
  written for a person already through the gate, then walk elsewhere (192 stages, no 500), as the board step's
  record made through the door did. The deck step's synthetic person arriving early at the gate does the same under
  that diagnostic (held until 377.67 s, the two stages at 377.84 and 378.88 s, after the one that opens the way);
  its later timed steering, cutting toward a point it is now late for, sticks on the way to the platform.
- The deck step's sweep of 20 early and 20 arriving-early synthetic persons against the board step's runs:
  nobody who went through before is lost. Out of the vault: arriving
  early 14 of 20 and early 3 of 20, as before; the descent's stage reached by 17 and 15, as before. 37 of the 40
  set the same stages in the same order, their seconds at most 4.4 ms apart (the checkpoint hold above); the three
  that reach the gate before the stage that opens it (arriving early there, early from it and from the stop before)
  are held at the box, go round its end and, late for their timed steering, no longer reach the raised platform
  (196 stages instead of 197; none went through before).

### The checkpoint gate's frame and the layer records (the gate-frame step)

The gate-box step left the gate case open: a walker sliding along the checkpoint's box goes round its end, where
the gate's frame stands drawn but placed no collision. Read from the records, the model and this project's own
code only:

- **The frame's collision is not moved by its animation.** The frame is a static whose model holds one transform
  controller (free-running, active, clamped, from 0.2 to 4.33 s). Its keys turn one node, the gate's leaf, about
  its hinge: from the stored pose (the key at load equals the stored rotation) about 94 degrees and back to the
  stored pose at the last key. The model's one collision object hangs on the model's root, and its body reads the
  root alone: nothing moves a block of its chain. The controller's three blockers therefore lie off the collision
  chain (`readiness::Bearing::OffChain`), and `--play-collision-off-chain`, already in the preset, sets them aside.
  The collision holds the two side panels and one hull 110 units long standing across the fence line from the
  north panel's end, beyond the fence (the leaf's hinge is there). The 123-unit gap between the panels lies
  inside the box's span.
- **What kept the frame out is the reference.** Its reference stores four subrecords this project does not read
  as placement: `XACT` and `XOWN` (bytes unread; `UninterpretedVisualSubrecord`) and `XLRT` and `ONAM` (read as
  run-time state; `RuntimeRecordState`). No rule covers them, so the collision was refused. The gate-box step's
  attribution of the refusal to `UnsupportedAnimationRuntime` was wrong: that blocker was set aside already.
- **Census of animated models over the load order** (a temporary probe; placements are enabled placed references,
  counted through their bases). There are 161 models with a free transform controller whose keys leave the stored
  transform and a placement:
  - 49 place no collision.
  - 49 move only nodes with no collision under them: 2,489 placements, 1,450 of them statics. The gate's frame
    is one of these. The off-chain reading already admits them.
  - 4 have a controller off the chain while another block moves the chain.
  - 59 have a controller that moves a collision chain node: 1,541 placements, 108 of them statics in 7 models.
    Weighted by placements per moving controller: 1,679 start and settle at the stored transform (clamped),
    661 start there and settle elsewhere, 53 neither start nor settle there, 69 loop, and 9 have a track the
    clock does not read. Among the statics, 56 placements start and settle at the stored pose and 53 do
    neither.
  - A rule placing chain-moved collision at its stored transform would put solid shapes where such a model's
    animation stands elsewhere, so none was added. The frame does not need one.
- **Census of the four fields over the load order.** 4,772 placed references of statics store one of them: 4,663
  `XLRT` alone, 94 `XOWN` alone, 14 `XACT` with `ONAM`, and 1 all four (the frame). For 4,735 of them the model
  places no collision (markers). With the preset's other collision readings, 36 are refused by these fields
  alone: 25 `XLRT` alone, 6 `XOWN` alone, 4 `XACT` with `ONAM` (static door models) and the frame; 35 are enabled
  and 1 is under an enable parent. One more stays refused by an unread `XRGD`. Among the 36 are the vault
  entrance's exterior shell and the frame, both on the opening's path. For other base types the fields are far
  more common (doors: 1,200 references; containers, furniture and activators carry ownership and location
  types). The reading is limited to statics.

`--play-collision-static-fields` (`refr_static_fields_collision_unchanged_v1`, off by default;
`readiness::Switches::static_fields`, `readiness::static_reference_field`, `readiness::static_base`): on a
reference whose base is a static, the record blockers of those four fields are set aside in every walking
world's cell build. The collision is then placed as the model stores it, under the rule. A reference whose
collision is refused by anything else stays out. The switch is in the play preset since this step.

What the records give (outputs outside git):

- The three person records with the new switches off: every output byte for byte as recorded (play.txt apart
  from its timings).
- The on-time synthetic person under the preset with the new switch: 276 stages, the same quests and stages in the
  same order to the vault exit. Six seconds at the checkpoint move by at most 48.7 ms: after the stage that
  disables the box, the walker meets the end of the frame's south panel on its way through.
- The gate case (the stalled session's record held at the door only): the walker is held at the box from
  416.07 s, slides along it and stops against the frame's north panel; it stays east of the gate until the stage
  that disables the box (422.41 s) and enters no trigger past the gate early. The track and the timeline are byte
  for byte those of the gate-box step's diagnostic, which named the frame with `--play-elevator`. It does not
  reach the descent's stage (500): 192 stages. The record's later commands were made by a person who had walked
  through the gate before that stage, so the walker, late against them, walks elsewhere, as the board step's
  record made through the door did. The waiting variant (held at the door and the gate) keeps its 220 stages in the same order,
  500 at 488.36 s (488.42 s before; seconds at most 0.23 s apart).
- The deck step's sweep of 20 early and 20 arriving-early synthetic persons, against the gate-box step's runs:
  nobody who went through before is lost. Out of the vault: arriving early 14 of 20 and early 3 of 20, as
  before; the descent's stage reached by 17 and 15, as before. 37 of the 40 set the same stages in the same order,
  their seconds at most 48.7 ms apart. The three that reach the gate before the stage that opens it (arriving
  early there, early from it and from the stop before) are now held at the box and the frame until that stage.
  They set the two stages past the gate 0.17 and 1.2 s after it, where before they set them after walking round
  the box. They still set 196 stages and do not reach the raised platform: their later timed steering, written
  for an earlier pass, sticks on the way. None of them went through before.

**The passed layers from the layer records.** The load order holds 57 collision layer records (`COLL`, layout
in `spec/record-layouts.tsv`, read by `fo4_plugin::coll`). They have indexes 0 to 56 once each. Each record
lists the layer records it collides with, and the lists are symmetric. The record of index 30 is the layer of a
walking character's body by prior knowledge. Its list holds 37 layers, among them the collision box's 35 and
the stair helper's 31. Its list also holds 39, 40, 41 and 43, which the constant `world::PASSED_LAYERS` reads as
passed. It does not hold 42, 44 or 49 (passed by the constant) or 6, 8, 15, 18, 19, 21, 23, 25, 32, 34, 36,
37, 47, 48, 50, 51 and 53.

So the derived set is not the constant. For the marker boxes the data stores:
- Word 40 (the house front door's box) would stand.
- Words 15 and 53 would be passed.

`--play-marker-box-layer-records` (`play_collision_marker_box_layer_records_v1`, off by default, needs
`--play-marker-box-layers`; `world::passed_layers_from_records`, `world::Passed`, `world::CHARACTER_LAYER`)
derives the passed set from the records at each walking world's build, with the constant as the fallback when
the load order has no record of index 30 or the records do not read. `play.txt` says which was used and how the
set differs from the constant. Under it the on-time synthetic person stops at the house's front door: 144 stages,
the same list in the same seconds as with every box standing. The switch is not in the preset, and the
preset's behaviour is unchanged.

Whether a listed pair makes a box solid to a walking character, or only to rays and other bodies, is not
settled by the records. The front door measurement of `play_collision_marker_box_layer_passed_v1` decides
between the two readings.

### The front door shut from load, the checkpoint barrier and the catwalk holds (the door-shut step)

The seventh session (two people, the session's records replayed byte for byte) met three things. Read from the
records, the data and this project's code only (outputs outside git):

- **The front door was open until the visit ended.** Under `--play-held-doors` a door holds the walker only once
  the run's scripts have closed it (`SetOpen(false)`) and blocked its activation. The opening blocks the house
  front door's activation at its stage of 3.0 s, but no script closes the door before the stage that ends the
  salesman's visit (165.8 s in the first session), so the door had no open state and placed nothing until then:
  the early person walked out at 10.5 s, 43.6 s before the doorbell. The door's reference stores no `ONAM`
  (the field xEdit publishes as "Open by Default"; 6 of the 12 placed doors about the start store one). Nothing
  draws the door either: every placed door is refused at render readiness, so the doorway looks open all run.
- **Read as closed at load for every door, the reading goes too far.** With every held door storing no `ONAM`
  read as closed, the postwar vault's eight pod doors (from 730 s) and two vault doors (from 795 s) are held
  too: the run opens the pods by their animation, which the held doors' reading does not see, and the on-time
  synthetic person stops after waking (252 of 276 stages). The reading is therefore limited to the doors the
  person opens (`--play-activate-opens`): in the opening, the front door alone.

`--play-held-doors-at-load` (`play_door_closed_at_load_v1`, off by default, needs `--play-held-doors`;
`world::stores_onam`, `world::Built::closed_at_load`, `walker::persons_doors`, `Live::with_closed_at_load`,
`DoorState::holds_from_load`, `RunState::open_by_player`): a held door that the person opens and whose reference
stores no `ONAM` is closed until a script's `SetOpen` or the person's open of it (the activation that gives the run
the open) opens it. What the records give:

- The front door's box stands from 3.0 s, the stage that blocks its activation (from the run's first second the
  door is closed but its activation not yet blocked; the walker starts in another room).
- The on-time synthetic person: held 3.0 to 90 s (its activation at the bell opens it), again from 159.12 s (the
  visit's end) to 284.92 s (the evacuation); its track and timeline byte for byte those of the gate-frame step's run
  (276 stages to the surface).
- The first session's record (natural pace): track and timeline byte for byte the session's own, 272 stages, out
  of the vault (the follow-on quest's 10 at 1170.51 s); the door held 3.0 to 96.69 s, 165.83 to 378.04 s.
- The second session's record (early on purpose): the walker is held at the door at 10.43 s, the first point
  where its track leaves the recorded one; the record, made by a person already outside, then walks a held walker
  elsewhere and the run stops at stage 95 (143 stages), as the board step's record made through the door did.
- With the new switch off, the three records (both sessions and the on-time person) give every output byte for
  byte as before (`play.txt` apart from its timings).
- The deck step's sweep of 20 early and 20 arriving-early synthetic persons under the preset with the new switch,
  against the gate-frame step's runs: all 40 set the same stages in the same order at the same seconds; out of the
  vault arriving early 14 of 20 and early 3 of 20, the descent's stage reached by 17 and 15, as before. Nobody is
  lost, so `--play-held-doors-at-load` is in the play preset, with `--draw-held-doors`.

`--draw-held-doors` (`play_door_drawn_as_held_v1`, the window, off by default, needs the scripted play window with
`--play-held-doors`; `load::held_door_draws`, `scene::DoorInstance`, `gpu::follow_doors`,
`Walker::held_door_states`): each loaded door is drawn by its model as stored, through the named platforms'
drawing state (`fo4_scene::platform`), once the walker's held doors' reading has held it: as stored while its box
stands; after the box left, each shape posed at the last key of its model's sequence named Open, turned into the
world by the door's placement; a door the reading never held, or one the run disabled, stays undrawn. The front
door's model stores its leaf unturned; its sequence Open turns the leaf about its vertical axis to 1.560 rad (about
89 degrees) and Close back to 0.001 rad, so the stored pose is read as shut. In the window (the on-time synthetic person's input in the scripted window
with the preset and both new switches, frames every second about the door's changes): the front door is drawn shut
from 3.1 s, open from 90.1 s, shut from 159.2 s and open from 285.0 s, each the frame after its box changed; the
nursery door shut from 227.9 s and open from 243.6 s; all 12 loaded doors about the start are drawn for the reading
(34 draws, each with an open pose); 60 fps median. The open leaf stands in the room, across the point the person
stood at to press E (the frame at 91 s looks into it): the sequence's sign, not measured.

- **The checkpoint barrier is two things, neither drawn.** The centre is held by the collision marker's box (its
  reference stores layer word 35; the stage that opens the way disables it), the ends by the gate frame static's
  two side panels. The box is a collision marker: it has no drawn model at all. The frame is refused at render
  readiness by the same four reference fields as its collision was before the gate-frame step (`XACT`, `XLRT`,
  `XOWN`, `ONAM`: `--play-collision-static-fields` sets them aside for collision only) and by its transform
  controller, which turns the gate's leaf, a drawn node (`target_in_visual`). Not done here: drawing the frame needs
  a render reading of those fields and of the leaf's controller (which plays from load: its keys go from the
  stored pose about 94 degrees and back), and the box has nothing to draw.
- **The catwalk holds are the exit mechanism's walkway, moved by its sequence and drawn still.** With
  `--play-report-walls` (a report of the play mode, no behaviour: each stretch of blocked ticks with what blocked
  it, `Live::describe_source`, `Elevator::describe_piece`) the second session's record gives, against the named
  exit mechanism's rigid parts while the run's graph plays the sequence it starts on it at 1051.70 s: 1052.87 to
  1054.57 s its part 6, the third walkway segment's base node (a face toward the walker; the walker's feet at x
  -3383.08, its capsule's radius short of it); 1087.30 to 1088.37 s part 3,
  the first segment's base node; 1088.63 to 1093.93 s part 5, the ramp's node (the walker at x -3512.63), released
  1.1 s before the run starts its next sequence. The window draws that walkway's grating as skinned shapes whose bones go with
  more than one part, so they stay as built (spanning x -3900 to -3399 at the catwalk's height plus about 50): the
  person saw grating ahead and nothing moving. The collision follows this project's reading of the sequence
  (`play_elevator_rigid_v1`); whether the game's walkway also stops a player while it moves is not known. Not
  changed: `play_platform_part_holds_walker_v1` (pending) records the reading.

### The checkpoint gate drawn and the walkway's grating moved (the draw-gate step)

The door-shut step left two things a person cannot see: the checkpoint gate's frame, refused at render readiness,
and the exit mechanism's walkway grating, drawn as built while its collision moves. Read from the records, the
model and this project's own code only (outputs outside git):

- **The four reference fields, for the drawing.** `--draw-static-fields` (`refr_static_fields_render_unchanged_v1`,
  off by default; `Loader::set_render_static_fields`) sets `XACT`, `XLRT`, `XOWN` and `ONAM` aside for render
  readiness on a reference whose base is a static, as `--play-collision-static-fields` does for collision. The
  views census of the opening (the drawn step's eleven views, `coverage_census --views --render-child-flag-agrees`
  with and without `--render-static-fields`): the rule alone newly draws no placement in any view, and none is no
  longer drawn; the outcome counts are byte for byte the same. Of the 195 placed references of those views that
  store one of the fields, the ones the fields alone refuse are items (`XLRT`, the item base types) and idle
  markers with no model (`XOWN`), not statics; the frame is refused by its leaf's controller as well. So no other
  static is drawn by it in the opening, and there was nothing else to look at for floating, doubled or blocking
  shapes.
- **The leaf.** The frame's model holds one controller, a free-running, clamped transform controller (0.2 to
  4.33 s) on its leaf node, with XYZ keys that turn the node about its vertical axis only, the first key the stored
  rotation; no collision object hangs at or below the node. `fo4_scene::leaf` reads such a model as a leaf with two
  poses, the stored one and the pose of the rotation key farthest from it (here the key at 1.667 s, 94.3 degrees
  away), without running the clock. Placed, the turned shapes' vertices average 54 units west of the hinge
  stored (the leaf standing out from the fence line at the north end of the gap) and 54 units north of it keyed
  (folded back along the north panel). Neither pose lies across the gap: under this project's reading of the
  node's rotation words and keys (the first key reproduces the stored words), the model's leaf never closes the
  way. What holds the gap's middle is the collision marker box alone, which has nothing to draw.
- `--draw-static-leaves` (`play_static_leaf_two_pose_v1`, off by default; `Loader::set_render_static_leaves`,
  `leaf::read`, `leaf::aside`, `leaf::key_motion`; the window's `load::leaf_draws`, `scene::LeafInstance::pose`,
  `gpu::follow_leaves`, `Walker::marker_box_states`): the leaf's controller blockers are set aside for render
  readiness and the static is drawn as stored; in the scripted play window, the collision marker boxes of the
  walker's world that meet the static's object bounds pick the pose: while one stands, the pose whose turned
  vertices lie nearer the boxes' centre (here the stored one, 82 units from it against 113), and once the run has
  taken them all out, the other. Together with `--draw-static-fields` the frame is drawn in the four views that
  load it, the only placement the two rules newly draw in the opening. That the stored pose stands for the way
  held and the folded one for the way let through is a guess from the placement, not from any record; the game
  may well leave the leaf still, the guards and the invisible box holding the way.
- **The walkway's grating.** A named platform's skinned shape is drawn on the model's own nodes; a shape whose
  bones go with more than one of the platform's parts stayed as built. `--draw-platform-skins`
  (`play_platform_skin_follows_parts_v1`, off by default, needs `--draw-platforms`;
  `fo4_scene::platform::skin_at_rest`, the window's `load::skin_draws`, `scene::skin_matrices`,
  `scene::SkinInstance`, `gpu::follow_skins`) reads each skinned draw's skin (`BSSkin::Instance` and
  `BSSkin::BoneData` through `fo4_nif::skin`, the vertex weights as stored) and its bones' matrices at rest, keeps
  it only if skinning it again at rest gives the draw's mesh vertex for vertex within 0.001 units, and each time
  the parts move skins it again with each bone's matrix moved by the rigid motion of the part its node chain goes
  with (a bone under no part keeps its rest matrix), replacing the mesh. No public format page was needed: the
  skin binding is read by the readers the cast already uses.

What the records give (outputs outside git):

- The scripted window with the three switches, the on-time synthetic person: the frame is drawn from the first load
  of the gate's cells (322.31 s), as stored while the box stands, folded from 378.07 s (the box disabled at
  377.67 s; the walker's next slice); 276 stages to the surface, the track and the timeline byte for byte the
  headless run's, every other output too but `play.txt` (the wording below); 60.0 fps median, every minute of the
  run at 60.
- Session A's record (the seventh session's first, natural pace) in the same window with the three switches:
  272 stages, out of the vault (the follow-on quest's 10 at
  1170.51 s), the track and the timeline byte for byte the headless run's under the preset's play options (the
  door-shut step's run of the record), every other output too but `play.txt` (the wording below); the frame drawn
  from the first load of the gate's cells (448.75 s), folded from 555.60 s (the box disabled at 555.51 s); the
  walkway's rails and grating joined under the walker as it crosses during the mechanism's sequence (1113 s); 60.0
  fps median, every minute of the run at 60.
- The same window run of the on-time person with every new switch off: every output as with them, and its frames
  byte for byte those of the run with them wherever neither the frame nor a skinned platform shape is in view (60
  of 121 frames; one-pixel differences in three more).
- Headless frames of the gate's cells from three fixed points: with the switches off this step's viewer gives the
  door-shut step's frames byte for byte; with them the frame stands on the fence line between the fence's posts,
  its side panels and leaf where the collision census put them, nothing floating, doubled or across the path; a
  probe outside the repository drawing the keyed pose shows the leaf folded against the north panel. In both poses
  the gap stays open.
- The skins: at rest the 5 skinned draws of the exterior elevator's model, and the 17 of the vault's gear door
  mechanism and inner elevator (in the prewar and the postwar vault alike), are skinned again vertex for vertex
  within 0.001 units (none refused); 3 and 12 of them have bones under more than one part. Against the run with the switch off: during the exterior
  descent the deck no longer stays overhead as a flat roof over the walker; in the prewar vault the walkway's
  grating lies between its rails instead of beside them, and a clamp no longer hangs in the air; at the exit the
  walkway's rails and grating appear where the walker stands on them (924 to 952 s), where before the view showed
  the gear room's wall. The cast's actors on the descending deck still stand where the timeline last put them (a
  standing actor fills the view at 486 s with the switch on or off).
- With every new switch off: the on-time person and both seventh-session records give every output byte for byte
  headless (`play.txt` apart from its timings).
- The regression sweep (the deck step's 20 early and 20 arriving-early synthetic persons, headless, the preset's play
  options, this commit's `play_run`), against the door-shut step's runs: all 40 set the same stages in the same
  order at the same seconds; out of the vault arriving early 14 of 20 and early 3 of 20, the descent's stage reached
  by 17 and 15, as before. Nobody is lost.
- `play.txt`'s held door line for a box held with no script's `SetOpen` (the front door at 3.0 s under
  `--play-held-doors-at-load`) now says closed at load in place of closed by the run; with that switch off no line
  changes.

So `--draw-static-fields`, `--draw-static-leaves` and `--draw-platform-skins` are in the play preset
(`apps/fo4-view/presets/play-opening.args`). They are read by the window's drawing only; `play_run` takes none of them.

### The post-wake corridor's fall and the front door's prompt (the corridor-fall step)

The eighth session's second record ended in a fall: after waking, a sideways step along the post-wake corridor's
end took the walker out of the world (eye height down to -78,079). Replayed headless from the record (the
track and the timeline byte for byte the session's), with `--play-report-walls` and a probe of the walking world
(`column_probe`, outputs outside git):

- **Why.** The walker stood in a vault doorway between the room's floor (its collision ends at one side of the
  doorway) and the hall end's floor (it starts 26 units further). Nothing was placed between them: the doorway's
  door is refused for collision like every door (its controllers, record fields, materials). The capsule (radius
  16) rested on the two edges; moving along the doorway, the edges' contacts turned steeper than the slope limit,
  pushed only sideways and cancelled, and the capsule sank between them and fell.
- **What the door holds.** The door's model has five collision bodies. One compressed mesh hangs under no node a
  sequence sets: the doorway's floor with a slot 26 units wide and 19 deep along the leaves' line, the two jambs and
  a head at 190 units. Four convex bodies hang under nodes its sequences named Open and Close set; at Open's last
  key (1.30 s) the main leaf rises into the head, a lower leaf sinks under the floor, and two flaps beside the slot
  fold flat across it, their top at the floor's height. With the frame alone the capsule sank into the slot and
  stayed there; with the frame and the parts at Open's last key the doorway's floor is whole and the jamb stops a
  sideways walk.
- `--play-door-open-collision` (`play_door_collision_open_pose_v1`, off by default; `world::Options::door_open`,
  `elevator::open_door_collision`, `elevator::OpenDoor`, `elevator::OPEN_SEQUENCE`, `fo4_walk::World::append`): a
  loaded door whose collision is not placed and whose model's collision has a frame (a part no sequence sets) and a
  part its sequence named Open moves stands in every walking world in that open pose, under the door's reference
  (the live world hides it with the door, the activation's ray meets it as the door). The parts are those the
  named platforms' rigid reading groups (`play_elevator_rigid_v1`), read here only to tell what moves. A door of
  leaves alone stays out: read for every door with an Open part, the house's inner doors stood open, undrawn,
  across the second record's walk at 59.7 s. 21 of the post-wake vault's 37 loaded doors, 6 of the prewar vault's
  21 and 1 of the start's 12 are read; the held doors' boxes and the doors' object bounds are unchanged, and the
  window does not draw a door it does not hold.

What the records give with the switch (this commit's `play_run`, the preset's play options, outputs outside git):

- The second record: 254 stages, every one at the same second as the session's; at 1275.17 s the sideways step is
  stopped at the jamb and the walker stays on the floor (its feet no lower than -0.01 units from 1244 s to the
  record's end, against -101,828 before) and walks on; the track first differs at 1085.28 s, when the walker crosses the
  descent's doorway level instead of dipping 2.8 units.
- The first record: 273 stages to the surface (the follow-on quest's 10 at 1177.25 s), every stage at the same second,
  the same last point; 287 track points differ, each a doorway crossed level.
- The third record: its recorded keys do not reach the surface. At 915.05 s it crossed a doorway where, before, the
  capsule dropped 1.7 units into the gap and the step-up carried it 11 units further than its keys; level, it stays
  11 units behind, and from there the open-loop keys run it 26 units south of the doorway it took at 933 s, into
  that room's wall, and the exit console's activation at 963.43 s meets a wall. The same keys with the walk from
  915.9 s on steered back to the session's own track points (`toward` each point, the activations aimed along the
  session's own rays; a test aid outside git, not the person's input) give the session's 274 stages in the same
  order, each within 0.024 s, to the surface.
- With the switch off: the third record gives every output byte for byte (`play.txt` apart from its timings).

So `--play-door-open-collision` is in the play preset. The rule's measurement is in the game: stand in that
doorway with the door open, cross it and walk sideways along it.

**The front door's prompt.** The viewport's prompt now follows the door's drawn pose: a held door whose box left,
drawn open (`play_door_drawn_as_held_v1`), reads "close" and its name; any other door, held shut or not held,
"open" as before (`fo4-view` `play::prompt_posed`, a viewer policy; what E does is unchanged). Whether E opens the
front door before the doorbell, while the run blocks its activation, is not known: the session's person did so at
33.69 s, 15.9 s before the bell, and the play mode lets it; `play_door_activation_opens_held_before_visit_v1` names
that reading so a measurement can settle it.

### The vault doorways' drawing, collision and prompt (the ninth-session step)

The ninth sessions' person met vault sliding doorways that looked open, said "open" and, they reported, held them
until E. Replayed headless with `--play-report-walls` (outputs outside git): no stop is recorded at those doorways
before E; the person's W presses there were short (0.4 to 0.7 s) and ended before the doorway, and after E the next
press was on the doorway's middle line. What did disagree: the door's collision stood in its open pose
(`play_door_collision_open_pose_v1`) while the window drew no door at all (`--draw-held-doors` draws only the doors
the held reading has held), so the door's own frame and floor were missing from the drawing, and the prompt read
"open".

- `--play-door-toggle` (`play_door_activation_toggles_v1`, off by default, in the play preset; needs
  `--play-held-doors` and `--play-door-open-collision`): a door standing in its open pose is open for the held doors'
  reading from its walking world's load (`world::Built::open_pose`, `live::Live::with_open_pose`,
  `walker::Walker::held_door_states`), so the window draws it at Open's last key and the prompt reads close. E on a
  door that reading shows open and that stands in its open pose closes it (`live::RunState::close_by_player`,
  `live::DoorState::person_closed`): its held box stands whatever the run's blocked activation, the window draws it as
  stored and the prompt reads open; E again opens it (`walker::door_toggle`). The run is given the activation as
  before. `play.txt` says when the person's activation moved a box.

**The doorways' stops and the floating floor.** The walls report on the two records: at the intake arch the stops
are a desk's collision (a table static placed in front of the arch, its top at 55.7 units from 16 units ahead of the
walker's axis, which is below the window's lower edge at that distance: drawn where it stops, out of view), and the
return and right-side stops are the same desk and a second one. At the post-wake corridor's end and the cone doorway
the wide lines stop against a hall-end static whose only refused field is `XALP`: its collision stands under
`refr_xalp_collision_unchanged_v1` (in the play preset), but render readiness refused it, so its floor and jambs were
never drawn; the floor panel the person saw floating against the clear colour is the doorway's plate with the hall
end's floor and walls around it undrawn. The same piece stands at the prewar sliding doorway beyond the intake room.

- `fo4-view --draw-reference-alpha` (`refr_xalp_render_unchanged_v1`, off by default, in the play preset;
  `Loader::set_render_reference_alpha`): render readiness sets a reference's unread `XALP` aside as the collision
  switch does, and the reference is drawn as its model stores it. In the post-wake vault 6 more placements are
  drawn (the two hall ends among them); a headless frame at the cone doorway (outside git) shows the hall end's floor,
  walls and jambs around the plate where there was the clear colour.

**The front door's E.** After the visit the window drew the front door open and its prompt read close, but E gave
the run the activation and the open again and left the door open (first record, 137.68 s and 331.85 s). With
`--play-door-toggle` E on a held door whose box has left closes it as it closes a door standing open
(`walker::door_toggle`), and for a door the person opens (`--play-activate-opens`) the run is given the activation
without the open. Before the doorbell: the front door's reference stores no lock (`XLOC`), neither it nor its base a script (`VMAD`),
and the base's door flags word is 0; the run's stage
at 3 s blocks its activation, and whether the game refuses the player's key on a door whose activation a script
blocked is not in the data, so the reading stays `play_door_activation_opens_held_before_visit_v1` (pending) and the
early open is left as it is.

**What the records give (this branch's `play_run`, outputs outside git).** With the play options the sessions
recorded (no `--play-door-toggle`): both records 275 stages, every output byte for byte but `play.txt`'s timings. With
`--play-door-toggle` added the person's E now closes what the old prompt offered to open: the first record keeps its
275 stages (the first 223 at their seconds; the front door closed at 137.68 s and 331.85 s, the second reopened by the
evacuation stage's script at 383.94 s; the prewar slider closed at 1506.06 s holds the 1531 s crossing until the second
E at 1562.97 s, so the next stage comes 20.3 s later and the rest about 0.28 s later); the second record stops at 222
stages: its E at 664.61 s on the prewar slider, then shown open, closes it and the recorded keys never press E there
again. Records made under the new prompt are what tests the rule.

**The checkpoint strip and the catwalk's second stop (report only).** The walls report: the strip beside the guard
is held by the collision marker box the data places across the gap (`walk_collision_marker_box_v1`'s half extents,
148 units across, its stage disables it) and the gate frame's static; neither pose of the drawn leaf lies across that
gap (`play_static_leaf_two_pose_v1`), so the strip looks open while the box holds it: the data's box, not changed. The catwalk's second stop (both records) is the exit walkway's ramp part (`play_platform_part_holds_walker_v1`):
its near end stands 48 units above the walker's floor, more than the step, from its stored pose until about 42.2 s into
the sequence the console starts, and lies on the floor from 43 s; the skinned grating over it is drawn from the same
part motion each frame and spans 49 to 57 units at rest, so the drawing does not lag the collision. The edge is 16
units ahead of the walker's axis and 63 below the eye, under the window's lower edge, so the raised grating reads as
flat. Both persons released W before the ramp came down (first record 2070.07 s, ramp down at about 2072 s; second
2301.22 s, about 2302 s).

### The outdoor stalls (the tenth-session step)

Two person sessions reached the surface on the ninth-session build. The first step into each outdoor grid square
stood the walker while the window loaded the square's drawing (the run waits for it): A 6.5, 3.5, 3.4, 2.8, 2.3 and
2.5 s, B 15.2, 5.0, 3.2, 3.9, 2.9 and 4.5 s (the tester's frame ranges). The windows' logs give each as the load, from
the ask to the cell's arrival, plus its upload (0.07 to 0.22 s); B's first and last loads include 5.1 and 1.7 s of
waiting for a cast build the play data thread had started before the cell was asked; A waited for none. Measured
headless on the play data thread with the sessions' arguments and timelines (`play::tests::measure_the_windows_cell_loads`,
ignored, outputs outside git; a cast asked 0.5 s before each cell; the run's own walker build, which shares the
machine in the window, not run) and timed by step (`play: load steps` in the log): finding the cells about the
square takes 0.03 s; the street's square read every model and texture again (5.3 s against 1.8 to 2.7 s for the
squares after it), because the window loads its first cell itself, with data it opens for that load, so the play
data thread's kept assets start empty; and each load looked the named platforms up in the store's placements once
per name (0.6 s).

- A cast build gives way to a cell load (viewer policy): `PlayRun::load` sets a flag the play data thread reads
  between the cast build's steps (the cell, the actors, their poses, the draw list; `timeline::cast_scene` then gives
  nothing), the cell is loaded, and the new cell's cast is asked once it is drawn (none is asked while a cell loads;
  the old cell's cast left with it already).
- The first cell read again (viewer policy): once the window draws, the play data thread loads the window's first
  cell again when nothing else is asked (`DataAsk::Prepare`, 4.7 s headless, what it drew dropped), so the first
  change of cell starts from its assets. A cell asked during that read waits for it; the opening's first change of
  cell comes minutes later.
- The named platforms' cells are found in one pass over the placements and kept with the assets
  (`fo4_scene::platform::PlacedCells`, `add_with`; `add` as before).

Seconds from the cell's ask to its arrival, the cast's waiting first (the tester's stall includes the upload):

| Square | A stall | A window load (cast) | A headless before | A headless after | B stall | B window load (cast) | B headless before | B headless after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| street | 6.46 | 6.33 (0) | 2.25 + 5.27 | 0.98 + 2.09 | 15.24 | 14.79 (5.08) | 2.16 + 5.27 | 0.91 + 2.09 |
| trail | 3.46 | 3.33 (0) | 1.55 + 2.72 | 0.22 + 2.07 | 5.03 | 4.88 (0) | 1.52 + 2.71 | 0.22 + 2.11 |
| bridge | 3.36 | 3.21 (0) | 1.67 + 2.64 | 0.34 + 2.03 | 3.20 | 3.07 (0) | 1.66 + 2.62 | 0.34 + 2.01 |
| hill | 2.75 | 2.65 (0) | 1.60 + 2.23 | 0.10 + 1.61 | 3.93 | 3.68 (0) | 1.58 + 2.22 | 0.10 + 1.61 |
| rock bend | 2.28 | 2.18 (0) | 1.98 + 1.80 | 0.53 + 1.18 | 2.85 | 2.70 (0) | 1.97 + 1.79 | 0.53 + 1.18 |
| deck approach | 2.47 | 2.40 (0) | 1.66 + 2.11 | 0.20 + 1.52 | 4.51 | 4.42 (1.74) | 1.67 + 2.10 | 0.21 + 1.52 |

A cast now gives way within 0.1 to 1.0 s (the step it is in ends first). What is drawn is unchanged: the headless
loads print the same placements, omissions, meshes, textures, surfaces, instances, platforms, doors, terrain, lights
and walking world for every load, and the first cell read again prints what the window's first load prints. With
`play_run` built from this step both records replay as on the ninth-session build: 6 of 7 outputs byte for byte, the
timeline among them, and `play.txt` differing only in its timing lines (`seconds:`, `cost:`, the live world's and
the grid rebuilds' seconds), as a window session's always does from its replay. Not measured in a window: there the
run's walker build at each change of square (2 to 4 s in the logs) shares the machine with the load. The largest step
left is the square's draw list (0.9 to 1.5 s: each model is decoded again for each load).

### The lift's landing and its lower floor (the tenth-session step, nothing changed)

Both sessions, walking from the first lift's deck at the foot of its shaft toward the stairs, came off onto a lower
floor and went back to the lift before taking the stairs (A from 753 to 823 s of the run, B from 722 to 742 s). The
walls report on both records and column probes of the walking world (`column_probe`, outputs outside git): the room
the lift comes down into is one static, and its collision mesh, as read, holds a landing strip beside the shaft at
z -122.4, about 60 units wide, a vertical face 22.6 units high, and past it a lower floor at z -145.1 that runs to the
foot of the stairs, which rise from it (the stairs are the same model's collision). The face is higher than the
walker's 20-unit step (`walk_step_height_v1`, provisional): the walker comes down off the strip, and walking at the
face holds it. A came down onto the lower floor at 753.0 s and got back up at the floor's south edge at 753.2 s, came
down again at 778.9 s, was held 1.06 s against the face (779.47 to 780.53 s, the room's own collision, normal toward
the floor), stood 26 s, got back up at the face's north end at 806.6 s, went to the deck and from there across the
strip, down the face and up the stairs (820 to 822 s). B
was held 2.0 s on the strip by a rigid part of the lift's own collision (722.94 to 724.91 s), stood, went back to the
deck, crossed the strip, came down the face at 741.7 s and went up the stairs.

The collision agrees with the data: the strip, the face and the lower floor are the room model's collision mesh,
placed under `collision_model_blockers_off_chain_v1` (its animation and particle blocks are off its collision chain).
What disagrees with what the person saw is that the room is not drawn at all: render readiness refuses the static
whole (a behaviour graph, transform and particle controllers, a material swap with a filter, eight materials whose
alpha-blend factors the draw does not source, an unread texture slot), so the strip, the face, the lower floor and
the stairs are drawn nowhere and the window shows the clear colour under the walker there; the lift and the
machinery around are other references and are drawn. Nothing is changed: the ledge is the data's; drawing the room
needs its material swap's filter and its blend factors read, a render-readiness step of its own; whether the player in
the game steps up 22.6 units is for the step height rule's measurement.

### Actors and a door the person shut (the tenth-session step, the reading as it is)

With `--play-door-toggle` the person's E closes a door standing open. What the run's walking actors do there: the
person's close is held by the walker alone (`live::RunState::close_by_player`, its box stands, the window draws the
door shut), and the run is given the activation of the door and nothing else; the run moves its actors only by
scheduled moves (the caller's assumed moves and the scene packages' destinations), each putting the actor at its
destination at its second, and none reads a door. So an actor whose way crosses the shut door is drawn past it, as if
it passed through the leaf, and whatever waits on that actor comes as with the door open: the story stays
completable, and no actor opens the door, waits at it or is held by it. A synthetic test shows it at the run's level
(`fo4_vm` tests: an assumed move whose way crosses a door the player activated lands at the same second and place and
raises the same trigger event as without the activation; the play side's test that a close gives the run the
activation alone). The second tenth session closed route doors during the evacuation and after waking and reached the
surface; the evacuees were already past the first door when it was closed, so no session shows an actor meeting a
shut door. Nothing is changed; the reading is named `play_door_person_closed_actors_unchanged_v1` (pending): what the
game's actors do at a door the player closed is for a measurement of the running game.

### The first lift's room drawn by its unmoved parts (the eleventh-session step)

Both eleventh sessions met the room the first lift comes down into undrawn again (A walked off the landing's edge
at 990 s seeing nothing below the worker's boots; B spent four minutes on the way back finding the lift). Read
blocker by blocker at the hypotheses level the window draws at, the room static's 40 blockers split in two. Eighteen
are covered by pending rules every other placement uses: the material swap's `FNAM` (an editor folder label,
`mswp_fnam_folder_label_v1`), the eight materials whose blend factors are enabled
(`bgsm_blend_factors_alpha_function_v1`), a texture cited only in an unread slot (`texture_missing_unread_slot_v1`),
the controller manager, its object palette, text keys and multi-target transform controller at rest
(`nif_controller_rest_manager_idle_v1`), its one looping sequence (`nif_controller_rest_loop_unstarted_v1`), the
`MODT`, the rotation and the absent scale; so the swap, the blend state and the texture slot do not refuse it. The
other 22 have no rule: the behaviour graph's extra data (a generic stage graph), the particle system, its emitter and
update controllers with their five interpolator and data blocks (one interpolator also undecoded), ten particle modifier, emitter and data blocks the
reader does not decode, and two undecoded extra data blocks (`BSPositionData`) on two small shapes. What each needs:
the graph, which sequence it starts at load (a measurement); the particle system, a particle simulation; the two
extra data blocks, a layout. What the data says about their reach: the model's one sequence names two controlled
blocks, both the particle system's emitter (birth rate and active), and its multi-target transform controller names
no extra target (32 empty links), so nothing the graph can start moves a drawn node.

- `--draw-static-parts` (`static_unmoved_parts_drawn_v1`, pending; `fo4_scene::parts`, `Loader::set_render_static_parts`;
  off by default, in the play preset): a static with one model whose model blockers no usable rule covers is drawn
  by the shapes they do not reach. A shape reads the nodes from the root down to it, itself and every block its
  links reach other than nodes and collision; it is left out when an open blocker lies on one of those blocks (the
  blocker's code), when an animation-state block is among them or names one of them as its `Target` (other than a
  holder's own) or `Extra Target`, or a controller sequence names a node of its chain or the shape, or when a
  controller block is not decoded (`ControllerDriven`). Particle systems are left out (`ParticleSystem`), and so is a
  shape whose blend comes from a material file (`UnsourcedMaterialBlend`): its factor numbering has no source. Render
  readiness sets the open model blockers aside only when a shape stays; the draw counts what it leaves out
  (`Build::left_out`) and the window's log gives one `static parts:` line a load. `coverage_census` takes
  `--render-static-parts` (and `--render-reference-alpha`) with `--views`.
- The room: 21 of its 26 shapes drawn (the landing, the drop's face, the lower floor, the stairs, walls and
  fittings); left out the two shapes carrying the undecoded extra data, three material-blended shapes (two decals
  and an effect glass) and the particle system.
- On the opening's route (the ten views the eleventh sessions loaded, with the preset's other render switches)
  the switch draws 16 other placements: the same room's model placed again in the postwar vault (the way back to
  the lift), three houses of the street (a transform controller on an empty node; one blended shape each left
  out), the exterior vault entrance's frame twice (a behaviour graph), a capsule wall twice (two fans a controller
  turns left out) and eight scanners (the scanning part left out). Omitted placements per view: 347 to 344, 347 to
  344, 367 to 363, 375 to 370, 49 to 47, 37 to 35, 535 to 530, 733 (unchanged), 1,846 to 1,841, 229 to 227.
- Headless frames from A's pose at 990 s (on the landing, looking 35 degrees down): black below the worker's boots
  before, the landing's floor, its yellow-edged drop and the lift's base after; toward the stairs from the landing,
  the lower floor, the stairs and the platform above them. The window itself was not run with the switch.

### The cast through a change of place (the eleventh-session step)

Since the tenth-session step no cast is asked while a cell loads and the old cell's cast left with the old cell, so
at every change of place the people vanished until the new cell's cast was asked (once the cell was drawn), built
(the cast build reads the cell again with a loader of its own) and uploaded: the windows' logs give the cast 2.1 to
6.3 s after each new cell's geometry (A: street 3.1, trail 3.0, bridge 4.6, hill 4.6, rock bend 5.5, last approach
6.3, vault 3.5, dream 3.1, wake 3.2, surface 1.3; B 2.1 to 5.9). Viewer policy, the run's outputs unchanged:

- The new cell's cast is asked with the cell: the play data thread builds it right after the cell's load, at the
  second the cell was asked, before anything else asked of it but a newer cell (`CellAsk::cast`). A cast asked
  before it that comes back after it leaves it asked (`CastWork::signature`, one reading of the timeline for both).
- The cast build starts from the play data thread's kept assets (`load::take_kept`, `timeline::cast_scene`'s
  `kept`) and gives them back, so its read of the cell no longer reads every placement's models again.
- The cell drawn stays drawn until the new cell's drawing is spawned (`PlayDrawn::old`, despawned in
  `spawn_window_scene`), and so does its cast when the two cells lie in one worldspace (`Reloaded::keep_cast`: both
  exterior cells of it, so the actors stand where they stood); the new cast replaces it once uploaded, never before
  the cell it stands in (`spawn_cast` waits for the scene).
- A cell of another space (an interior, a change of worldspace) is held back until its cast comes, at most
  `CAST_REVEAL_WAIT` (1.5 s of the wall clock; the run waits meanwhile), so its drawing and its people appear
  together; past that the drawing comes alone and the cast after it.

Measured headless on the play data thread with the eleventh sessions' arguments and timelines
(`play::tests::measure_the_windows_cell_loads`, ignored, outputs outside git; `FO4_VIEW_PLAY_PROTOCOL=after` asks
each cast once its cell is back, as the window did): seconds from the ask to the geometry and from the geometry to
its cast, before (the step's parent) and after (with the next section's kept files):

| Change of place | A geometry before / after | A cast after geometry before / after | B cast after geometry before / after |
| --- | ---: | ---: | ---: |
| street | 2.18 / 0.97 | 2.13 / 1.27 | 2.12 / 1.29 |
| trail | 2.12 / 1.10 | 2.17 / 0.36 | 2.18 / 0.37 |
| bridge | 2.05 / 1.40 | 1.94 / 0.36 | 1.94 / 0.36 |
| hill | 1.63 / 0.56 | 2.52 / 0.74 | 2.53 / 0.74 |
| rock bend | 1.19 / 0.29 | 2.18 / 0.38 | 2.16 / 0.39 |
| back to the hill square | 1.51 / 0.44 | 2.50 / 0.37 | 2.51 / 0.38 (and 2.17 / 0.39, 2.50 / 0.38 for B's second crossing) |
| prewar vault | 1.12 / 1.03 | 1.77 / 0.40 | 1.92 / 0.45 |
| dream | 2.92 / 2.72 | 2.27 / 0.36 | 2.26 / 0.36 |
| postwar vault | 1.46 / 1.15 | 1.73 / 0.24 | 1.72 / 0.24 |
| surface | 3.44 / 2.85 | 0.98 / 0.08 | 0.99 / 0.08 |

Outdoors the cast before now stays drawn through those 0.4 to 1.3 s; at the three interiors the cast comes 0.24 to
0.45 s after the geometry, inside the reveal wait, so cell and people appear together. In the window the run's
walker build shares the machine, so the window's seconds are longer than these; the window itself was not run.

### Pauses, the bare sky and the startup hitch (the eleventh-session step)

- Every read of a model, material or texture went to its archive again (`Assets::with_decoded` extracts the file each
  call: the first cell's read again asks for a file 4,480 times, 3,879 of them one it had already read; each outdoor
  load after it about 5,000 times). The play data
  thread's kept assets now keep the files they read, up to `KEPT_FILES_MAX` (512 MiB of file bytes; the oldest
  leave first, a file above a quarter of the cap is not kept; `Assets::keep_files`, off unless a caller asks; a log
  line per load gives files, bytes and reads answered). With the cap at 256 MiB an outdoor square's draw list hardly
  shrank (1.1 to 1.2 s): its files fill 420 to 510 MiB. The draw list step, headless with the eleventh sessions'
  arguments, before / after (A): street 1.48 / 0.42 s, trail 1.41 / 0.56, bridge 1.35 / 0.85, hill 1.13 / 0.24, rock
  bend 0.86 / 0.12, back to the hill square 1.13 / 0.23, prewar vault 0.29 / 0.24, dream 0.73 / 0.58, postwar vault
  0.50 / 0.29, surface 1.46 / 1.09 (B alike). The process's peak resident memory, headless, 2.02 / 2.38 GB (A) and
  1.74 / 2.27 GB (B). What the draw holds is the same (a synthetic test builds twice from kept files and compares).
- The bridge got slower in the window only. Headless its load is what it was (2.05 s at the step's parent with the
  eleventh sessions' arguments). In the eleventh windows the run's own walking world build for that square, code
  unchanged since the tenth sessions and 3.2 s headless, took 7.99 and 8.59 s (3.62 and 3.69 s in the tenth
  sessions) while the window's draw list took 3.66 and 3.67 s (1.35 headless): the whole process ran 2.2 to 2.7
  times slower during that crossing, the same at A's rock bend (walker 5.36 s, 2.04 headless) and B's hill (5.26 s).
  The logs hold no wall clock or memory reading to say what took the machine then; the tester's readings show free
  memory at 33 to 36 % during the sessions against 55 % at the start. The kept files take most of the draw list's
  work out of every load, which is what the window can change.
- The bare sky (B at 528.6 s): the frame log shows the window held only the sky and the HUD for 4 frames (0.07 s)
  as the square crossed back was uploaded, the old cell's instances and cast removed when the load arrived and the
  new ones spawned after the texture upload's batches; every load of both sessions did so for 1 to 5 frames (0.02
  to 0.21 s). The record shows the person standing from 528.6 to 542.1 s, so the 11 s are the time to the tester's
  next look, not 11 s of sky in the window. Since the step above the old view stays until the new is spawned.
- The startup hitch (A frame 433 at 8.4 s, B frame 724 at 13.6 s of wall time, 834 ms): the frame whose update
  encoded and wrote the first `--play-shots` frame (2560 by 1440) as PNG on the frame loop; every shot after it did
  the same (0.7 to 1.5 s, one every 30 s of the run). The first cell's read again runs on the play data thread and no
  frame waits on it. Shots are now encoded and written on a thread of their own (joined before the window closes).
  The read again took 7.74 and 12.43 s in the windows (4.7 headless) and saved the street's square most of its
  stall (6.46 and 15.24 s in the tenth sessions, 4.16 and 5.42 s in the eleventh): kept.

### The deck's crowd, the helmets and the actor at the crane (the twelfth-session step)

Both persons of the twelfth session saw the people on the first lift's deck stand inside each other with their
feet below the deck, and the checkpoint's uniforms with no head under the helmet; in A one actor near the crane
was gone between 619.2 and 625.9 s.

**One marker for five, at the covers' height.** The run's timeline (both sessions) moves five actors of the
crowd at 603.8 and 605.7 s (A; 589.6 and 591.6 s in B) by `pack_location_destination_v1` to one point: their
scene action's package names one placed location reference, the same for all, so the run puts all five there.
Where the game spreads several actors sent to one marker is not in the data; they stay at one point (open).
That point's height, 8,925.06, is the top of the shaft's two covers as stored (closed); the deck's collision
stands 45.9 units higher once raised (the walker's feet 8,970.9 on it; the deck part's box as stored lies at
the shaft's bottom and its sequences raise it to a top of 8,971), and the run moves nobody during the descent,
so the drawn crowd stood in the deck and then stayed at the top as the deck went down. With
`--draw-cast-on-platforms` (`play_cast_stands_on_platform_v1`, pending, in the preset) the window draws each
actor of the cast at its place's x and y with its feet on the highest top of a named platform's part box under
it (the part's collision box as stored, now carried by `fo4_play::elevator::PartMotion::stored`, moved by its
motion), no higher than a character's height (128) above where its feet were drawn the frame before, else at
its place: raised, the five stand on the deck (45.9 up); going down, each follows the deck from where it stood;
a cover sliding from under an actor lets it back to its place. The run, its timeline and its outputs are not
touched. Boxes stand for surfaces: a part whose collision is not flat on top stands an actor on its highest
point.

**Helmets.** The head of a placed actor was left out whenever a worn outfit addon had vertices mostly on the
head parts' main bone (the covering clause of `npc_head_parts_unmorphed_v1`): the checkpoint's helmet does, so
its wearers lost face, eyes and hair. The helmet's armour stores BOD2 `0x00010001` (bits 0 and 16): not bit 2,
the slot xEdit's published names call 32, FaceGen Head. With `--actor-head-slots`
(`npc_head_hidden_by_head_slot_v1`, pending, in the preset; render and fo4-view) the worn outfit's BOD2 words
decide instead: the whole head hidden by bit 2, the hair parts (HDPT PNAM 3) by bit 0 or 1, else nothing. At
the gate (B, 569.1 s) the four helmeted actors keep 1 to 11 head parts each, one hair part hidden each, where
all four had none.

**A capped child without a face** (twentieth session). A child of the checkpoint crowd lists only two head parts
of its own: a mouth (HDPT PNAM 8) and a hair (3), hidden under its cap by the slots above. Its race's HEAD list
for its section holds a face (1), a head rear (9), eyes (2), a mouth and a hair. Drawn with its own list alone it
showed a cap and a mouth with scenery through the rest of the head. With `--actor-head-race-fill`
(`npc_head_parts_race_fill_kinds_v1`, pending, in the preset; render and fo4-view) an actor that lists its own
parts also takes its race's part of each type its list lacks, except type 7 (xEdit's published name: Meatcaps,
the cut surface of a severed head: taken, it drew a red ring at every adult's neck); its own parts stand in for the
race's of their types. The cast log's `faces:` line counts, at each cast build, the actors with a head, those that draw no face
part and those of them wearing headgear (named).

**The actor at the crane.** In A the run moved that actor: the caller's assumed move of the run's arguments
(`--assume-actor-at`, held to stage 475 by `--action-after-actor-moves`) comes at 621.06 s with the stage and
puts it about 3,100 units away by the deck; its presence does not change and the cast drew it at the new place.
The draw dropped nothing. In B the same move comes at 615.82 s; the crane group itself had gone to the deck
marker at 589.6 to 591.6 s.

### The dirt turn and the dream load (the twelfth-session step)

The twelfth session's longest outdoor stall was the dirt turn (2.27 and 2.33 wall s: load 2.12 s, its draw list
1.35 s, upload 0.13 s) and the dream took about 3 s (load 3.04 s, its cell step 2.04 s) before its cast's
0.42 s hold. Replayed headless on the play data thread as the window asks them (`measure_the_windows_cell_loads`
with session A's argument files and timeline), the dirt turn loads in 1.34 s (draw list 0.71 s: in the window
the frame loop and the cast build share the machine) and the dream in 2.77 s (cell step 1.97 s). Sampled
(`sample`, macOS), the dream's load spends most of its busy samples inflating archive entries it reads for the
first time (zlib) and about a quarter in the rule registry's lookup: `fo4_scene::hypotheses::status` scanned the
half-megabyte registry text for every question, thousands per load. The statuses are now read once
(`hypotheses::statuses`, the first row of a name with a status, as the scan found it; a test compares every row);
what is loaded is unchanged. After: dream 2.29 s (cell step 1.56 s), dirt turn 1.26 s, the vault's arrival 0.94
s against 1.08, the wake 1.03 against 1.20, the street 1.18 against 1.35 (one run each). What remains is reading
files no earlier load kept: a load that fetched a cell's files ahead of time, or several at once, would cut it
(not done).

### Watching the actors at a shut door (the twelfth-session step, measurement only)

The tester could not tell twice whether an actor walks through a door the person shut: the views are periodic
and a person cannot follow one actor and a door at once. With `FO4_VIEW_PLAY_WATCH=FILE` in the environment
(measurement only, off by default; nothing of the run or the drawing changes) the scripted play window writes a
tab-separated log, one line per change, each with the play clock's second:

| Line | Fields | Written |
| --- | --- | --- |
| `walker` | X Y Z of the feet | with every other line, and when the feet moved 8 units |
| `actor` | reference, `drawn` or `gone`, X Y Z where its draws stand (its place, raised by `--draw-cast-on-platforms`), distance to the walker | when it enters the drawn cast, moves 8 units, or leaves the cast |
| `door` | reference, `closed` (its box stands), `open` or `not-held`, X Y Z of its first drawn shape (`-` when not drawn), distance to the walker | when its state changes, for doors held by the reading within 2,048 units of the walker (any distance when not drawn) |
| `sample` | X Y Z of the feet | every second of the play clock, and with each `door` line, moved or not (the thirteenth-session step) |
| `near` | reference, X Y Z where its draws stand, distance to the walker | after each `sample`, for the eight actors of the drawn cast nearest the walker, moved or not |

A shut door and an actor on either side of it at two seconds, with no `open` between, answer the question from
the log: the actor's drawn place is the run's (`spec/play.md`, Actors and a door the person shut), so a crossing
there is the run's scheduled move, not a walk. A short check on the opening's first minute wrote the four actors
of the house at load and the front door closed at 3.1 s, 245 units from the walker, at 60 fps median.

### The crowd's ride, the security staff, the hair and the late start (the thirteenth-session step)

**The crowd left on the covers.** The thirteenth session's watch log shows the six riders going down with the deck
32.9 units (745.4 to 746.5 s) and then holding 8,926 while the walker went on down. Under
`play_cast_stands_on_platform_v1` each actor takes the highest part top under it within a character's height
above its feet: the shaft's two covers, closed as stored at a top of 8,925, came within that height as soon as the
deck passed them, so the crowd stepped onto them. With `--draw-cast-keeps-its-part`
(`play_cast_keeps_its_part_v1`, pending, in the preset) an actor rides the part it stood on the frame before,
wherever it goes, while that part's box still spans its place; only when it does not is a part looked for again.

**Five at one point.** The five actors' scene actions name one package; its one Location input names one placed
marker with a radius word of 150. No alias, linked reference, furniture or idle marker gives any of them a place of
its own, so the run keeps them at the marker; the sixth stands 100 units off by the caller's assumed move. Where
the game stands five actors sent to one marker within its radius is a measurement to make
(`pack_location_radius_one_point_open_v1`, recorded open; nothing changed).

**The security staff drawn as markers.** Their helmet's visor is an effect shader whose material file's
environment-mask slot cites a texture no archive holds, and whose own environment-mask field cites the same file
without its `textures` root (refused, and the root completion finds no file). Both are slots the frame never
samples; a placed reference's closure already reads such a missing texture under
`texture_missing_unread_slot_v1`, the actor path did not. With `--actor-unread-texture-slots`
(`actor_texture_missing_unread_slot_v1`, pending, in the preset; render and fo4-view) it does, and counts the
rootless citation whose rooted file is missing as that missing texture (`fo4_scene::missing::unread_rejections`).
The four security actors of the session's cast resolve with only their enable chain's blocker, which the cast
decides by the run.

**Hair and skirts to the floor.** The stored vertex positions of head parts and outfits are not in the actor's
space (a long hair's from -9 to 12, an outfit's from -121 to -4); the skin's bones the skeleton holds map them up
by about 120 at rest. `actor_missing_bone_bind_pose_v1` gave a bone the skeleton lacks (hair and cloth bones) the
identity, so every vertex on one stayed near the feet and the blend drew strips down to them. With
`--actor-missing-bone-nearest` (`actor_missing_bone_follows_nearest_v1`, pending, in the preset) such a bone takes
the composite matrix of the skin's held bone whose bind origin lies nearest it: kept at its bind place relative to
that bone. Measured at rest on the deck crowd: the long hair from 111.7 to 132.9 (before -9.1 to 132.9), a dress's
cloth vertices from 24 to 79 (before -97 to 75).

**Showing second N of a record.** `--play-from SECONDS` (with `--play-input`, test and measurement only) opens the
run's gate to that second at once, so the run goes as fast as it computes; the window loads the walker's cell when
it looks and writes no frame before it; there (the clock at the second, or the run waiting at it) it loads the
walker's cell and cast, holds the clock 4 wall seconds and goes on at its own pace. The run and its outputs are
those of the same input (the gate only orders the run against the window).

**Frames as JPEG, the watch's samples.** `--play-shots` frames are JPEG at quality 80 (the project's baseline
encoder, `apps/fo4-view/src/jpeg.rs`, ITU-T T.81 with its example tables; `tSECONDS.jpg`); the CPU frame and
`--headless` stay PNG. The watch log adds a `sample` line every second of the play clock and at each door line,
with the eight nearest actors of the drawn cast as `near` lines, moved or not.

**Session A's stalls.** A's six outdoor holds took about twice B's while about 11 GB were deleted on the same disk.
The load lines split a load into steps (cell, neighbours, references, draw list, terrain, walking world) and give
the upload apart, but no step separates reading archive bytes from decoding and building: A's draw list ran 1.4 to
2.8 times B's, the walking world 3.5 times (0.28 against 0.08 s on the street) and the upload to the GPU, which
reads no file, 1.7 times (0.24 against 0.14 s). Every step was slower then, not one; the logs cannot say how much
of it was the disk. Nothing in the code was changed for it.

### The exit's device, the hidden targets and the lab coat (the fourteenth-session step)

**Neither session left the vault.** The seven commits after the thirteenth build changed no answer of the run:
the window's three new switches are the drawing's alone (the play options `play_run` reads are the same), and the
thirteenth build's `play_run` replays session B's record to the same timeline byte for byte. What differed was
where the persons aimed. The exit's device lies on a placed activator (a skeleton) whose script, on the player's
activation, activates its linked furniture for the player with events; the furniture's own script and a quest
alias holding it act in `OnActivate`, and the alias sets the stage the console's script needs. Both thirteenth
persons' rays met the furniture's box; session A never aimed there and used the console first, so the console's
script set the stage of its refusal (the data's answer, the gear door shut as it should be); session B's ray met
the activator's box. The run read the activator's scripted activation as a sit only
(`vm_furniture_activate_events_sits_v1`): no `OnActivate` reached the furniture, so its stage was never set, and
the player stayed seated in the run, so the console's script, which acts only while `GetSitState` answers 0,
ignored every later use. Two readings, each pending, off by default and in the run's arguments:
`quest_run --activate-furniture-events-deliver` (`vm_furniture_activate_events_delivered_v1`) delivers the
furniture's `OnActivate` before the sit, and `--sit-end-walk-events 64`
(`vm_sit_events_activation_ended_by_track_v1`) ends only such a sit once the track is 64 units from the
furniture's stored place, also looked at before each caller or input action. With both, session B's record
takes the device at its first press on the activator (1744.2 s), the console's first use opens the gear (1815.2
s, stages 7, 9, 8), and the record's walk later passes where it stood against the gear; every stage before
1744 s keeps its second. The other sits an activation with events brings in the opening (the crib, the waking
pod) now end on the walk too, with no stage changed.

**The hidden targets.** The nursery's target (a skinned model with a behaviour graph), the exit's activator
(skinned, with stored ragdoll data no reading takes) and the device's furniture (an animated model) are refused
at render readiness, in the thirteenth build as now: they were never drawn. The window keeps the references its
loads leave out and the E prompt ends with "(not drawn)" when it names one (viewer policy); the watch log writes
the prompt, the aim and the confirmation at each change, for a recorded input as for a person's keys. The
confirmation after E said "nothing happened" where the run acted (the nursery, the activator): the walker logs an
activation while it builds the slice the run then takes, and the "before" counts were taken after that; they are
now the previous look's (`confirm_line`). Around the nursery target, a lamp, toys, linens, a book and a changing
table were refused only because their records carry scripts: `--draw-scripted-as-stored`
(`refr_script_render_as_stored_v1`, pending, in the preset) draws such a reference as its model stores it, the
run deciding its presence. `FO4_VIEW_OMITTED=FILE` (measurement only) lists each load's and each cast build's
omissions with their causes. Those activators were also refused for their base's unread marker colour, flags and
activate text: `--draw-activator-fields` (`acti_fields_render_unchanged_v1`, pending, in the preset) sets those
aside for the drawing. With both, the window replay of session B's record draws the nursery's lamp, linens and
toys at 176 s; the crib's place stays bare and the prompt there names the target and ends with "(not drawn)".

**The lab coat.** The coat beside the intake guard is a scientist with a plain base (no template bits, ten head
parts listed, an outfit of one armour whose slot word holds no head or hair bit). The window replay of session A
draws it without a head at 1693 s with the preset and with `--actor-missing-bone-nearest` left out alike, and the
cast build reports no head left out for it. Its cause is not found; nothing changed.

**Markers.** The four of each session are three readings no rule covers: the kitchen's robot (its race stores no
skin; its look is assembled from an object template), the escort down the freezing room's approach (it wears the
device, whose model carries a transform controller), and two leveled actors behind the postwar console (two and
three candidates; `--actor-leveled-seed` would pick one, not in the preset). Nothing changed.

**The descent's last second.** Session B's record replayed with the walls report: no input in the last 16 s of
the ride and no blocked tick, yet from 942.67 s the walker's feet slide 3.1 units a tick along x while the deck
drops 4.6 (y held to the hundredth), then from 943.25 s along y, about 100 and 130 units before the interior's
load door takes it at 943.99 s. That is the capsule pushed out of a surface it descends into near the shaft's
bottom (inferred: constant ratio to the descent, no wall reported); which surface, and whether the game's player
is pushed so, is not established. Nothing changed.

**The checkpoint hill's stall.** Each load step's time is now split into reading stored archive bytes,
inflating them and the rest (`fo4_archive::clock`, per thread, measurement only), on a second line after the
load steps. Why session A's load worker took 1.97 s against B's 0.77 s is not established; no replay of a
person session reaches that load with the split lines yet.

### The outdoor holds, the console's refusal, the gear's hub and the nursery's props (the fifteenth-session step)

Both fifteenth sessions (built at the fourteenth-session step) reached the surface. Their records replay on this
step's `play_run` with the sessions' own run arguments to the same outputs (6 of 7 byte for byte each, the timeline
among them; `play.txt` differs only in its timing lines, as a window session's always does from its replay).

**The outdoor holds.** The six first crossings held the walker 11.9 s (A) and 8.5 s (B) in the sessions against
9.0 and 7.0 s in the fourteenth. The kept files (the early step's `Assets::keep_files`, 512 MiB) explain it: the
play data thread's casts between the loads read through the same kept assets, and with the two drawing switches of
the fourteenth-session step the first outdoor square keeps 751 files (434.7 MiB) where the fourteenth kept 601
(423.8 MiB); the street's square (126 more placements drawn, 78 more meshes, 48 more textures) then read 960 files
from the archives again against the fourteenth's 258, the draw list inflating for 2.04 s. Three causes, measured
headless with the load measurement replaying each session's casts between its loads
(`play::tests::measure_the_windows_cell_loads` with `cast SECOND CELL` lines; it gives the session's kept-file
counts exactly):

- a new asset's visit read and inflated each file for its parse and the draw list read and inflated it again;
  the visit now keeps what it read (`Assets::visit`, with kept files on);
- a hit did not refresh a kept file, so the oldest went first even when in use; the least recently used now goes;
- the cap: at 512 MiB the first square and the casts fill it. At 1 GiB (`load::KEPT_FILES_MAX`) the headless
  replay reads about 140 files a load from the archives; 1.5 and 2 GiB read none and are no faster. The process's
  peak resident memory went from 2.40 to 2.52 GB for A (1.5 GiB: 2.93) and from 2.63 to 3.07 GB for B (against
  the 512 MiB cap with the first two changes). Session B's eight loads headless: 1.73, 1.66, 1.51, 1.44, 1.63, 0.91,
  0.31 and 0.41 s at 512 MiB with the first two changes, 0.86, 0.80, 0.58, 0.56, 0.74, 0.51, 0.30 and 0.40 s at 1 GiB.

Session A's record in the window (no person; run from 530 s at the window's pace, the session's preset and run
arguments before, this step's after), the hold as the fifteenth report measured it (from the first frame at the
held place to the first frame with the new square; seconds), and the load and upload from the window's log:

| Crossing | person session | replay before | replay after | load + upload before | load + upload after |
| --- | ---: | ---: | ---: | ---: | ---: |
| street | 4.083 | 2.319 | 1.097 | 2.17 + 0.13 | 0.91 + 0.16 |
| trail | 1.856 | 1.609 | 1.286 | 1.45 + 0.14 | 1.10 + 0.15 |
| bridge | 3.124 | 1.846 | 1.291 | 1.53 + 0.16 | 1.00 + 0.14 |
| hill | 1.742 | 0.885 | 0.668 | 0.76 + 0.09 | 0.55 + 0.08 |
| rock bend | 0.491 | 0.571 | 0.561 | 0.46 + 0.09 | 0.44 + 0.09 |
| last approach | 0.611 | 0.604 | 0.582 | 0.50 + 0.08 | 0.47 + 0.08 |
| all six | 11.907 | 7.834 | 5.485 | | |

The longest frame interval inside each hold stays 26 to 52 ms before and after. The draw list's inflate at the
street went from 1.05 s to none (its archive reads under 0.01 s). Why the person's session held longer than its
record replayed in the same window build (11.9 against 7.8 s) is not established (the machine's other load at the
time, inferred).

What is left of a crossing is the draw list's parse and build of every model (the rest), the references' visit of
the new assets and the walking world; a prefetch of the next square on the play data thread was not done (the
kept files now hold what it would read; parsing ahead would need the whole square's scene built ahead).

**The console's refusal.** In session A the console's E at 119.5 units showed the prompt and "E used" but nothing
opened; at 49.7 units it did. Not the reach: the run's effect log shows the console's script asking `GetSitState`
and getting 3. The person had taken the device 68 s before through its activator, whose script activates its
linked furniture with events, a sit the play mode does not follow (the walker never sits); the sit ends under
`vm_sit_events_activation_ended_by_track_v1` once the track is 64 units from the furniture's stored place, and the
walker stood 63.8 units from it (horizontally); before the later press it had gone 72 units away. Two changes:

- `quest_run --sit-end-other-activation` (`vm_sit_events_activation_ended_by_other_activation_v1`, pending, off by
  default, in the run's arguments): such a sit ends, as a get-up delivered first, before the caller's or the
  input's activation of any other reference. Session A's record with it: the console's press at 1830.18 s sets the
  follow-on quest's 7, then 9 and 8 at 1845.18 and 1845.85 s and the vault dialogue's 95 (before: 1924.18, 1939.18,
  1939.85 s); every other stage keeps its second, 276 stages to the surface. Session B's record: the timeline byte
  for byte as before (its presses came after the walk had ended the sit).
- The confirmation after E (viewer policy): "used" only when a stage or a scene changed; "used, no stage or scene
  changed" when only the scripts' calls grew (the press reached the target's scripts, which refused it); "opened"
  or "closed" for a held door the press turned (the fifteenth's pocket door said "nothing happened"); and the name
  of the first other reference the scripts activated, in parentheses, from the run's effect log.

**The pickup cue.** The device lies on an activator named in the data for what the ray meets (a skeleton); its
script hands the press on to the one keywordless linked reference (XLKR), a furniture whose base has its own name.
The prompt on a reference with scripts whose one keywordless link is a named placed furniture now adds that name
(`use NAME: LINKED`, viewer policy; the link read as `vm_host_linked_ref_xlkr_v1` reads it). The activator's
activate text override (`ATTX`) is not read: its layout is not established in this project's sources.

**The gear's hub in the opened doorway.** The gear door's model sets, under the node whose collision is the gear's
moving part, nine nodes of its own through the same sequences (twelve drawn shapes: the hub's ring pieces and an
upright post); none holds a collision body, so the rigid reading gave them no part and they stayed where built, in
the doorway (the platform report now lists each rigid shape that stays with its chain's set nodes).
`--draw-platform-nearest-part` (`play_platform_shape_nearest_part_v1`, pending, off by default, in the preset):
such a shape goes with the part of the nearest set node above it that holds one; its own node's motion is not
drawn. Session A's record in the window at 2039 s (the frame the person saw the ring in): the doorway clear, the hub's pieces on the gear rolled aside; of the gear door's rigid shapes 5 stay as built (none of them under a node a sequence sets) against 21, and the exit cell's named platforms draw 38 shapes on their parts and 18 still against 20 and 36. Nothing of the collision changed.

**The nursery's props.** The small piece at the sill (a baby's rattle) and the folded linen beside it are scripted
activators the fourteenth-session step's two switches draw; their stored places stand 3 units into the top of the
changing table they lie on (the activators' bounds from 7922, the table's to 7925), and the changing table is not
drawn: a container whose record's visual fields (`MODT`, `DATA`, `SNAM`, `QNAM`) are not interpreted and whose model
is skinned and animated (a controller manager). So they show resting on nothing in front of the window sill. The
red ball in the closet is a static whose bounds start at the floor's height (7853 against the floor's collision at
7852.7 to 7853.5): it stands on the floor; it reads as floating for want of a contact shadow (none is drawn).
Nothing changed: drawing the containers would need their fields set aside (a rule like
`acti_fields_render_unchanged_v1` for containers, not registered) and, for the changing table, a skinned and
animated model drawn as stored.

**Markers and undrawn actors.** The actor with no skin and no outfit is the kitchen's robot (its base stores an
object template, `OBTE`/`OBTS`): left out unseen (the analysis's `npc_no_skin_no_outfit_unseen_v1`) would hide what
the game shows, so no such rule was added; it waits for the object template's reading. The transform-controller
blocker of a cast marker now prints its rest tag (presentation), which names the rule family that could cover it;
`actor_part_transform_rigid_only_v1` and the skinned falloff's posed normals
(`actor_skinned_normals_linear_blend_v1`) were not done. The lab coat's missing head (no cause found) and the
undrawn crib occupant, remains and device (skinned or graph-animated models) are unchanged.

### The orientation stall, the lost announcement, E's words and the data thread's clock (the sixteenth-session step)

Both sixteenth sessions (built at the fifteenth-session step) reached the surface; their records replay on this
step's `play_run` with the sessions' own run arguments to the same outputs (6 of 7 byte for byte each, the timeline
among them; `play.txt` differs only in its timing lines).

**The second session's stall in the vault.** After the vault's intake stage the run set nothing for 364 s, until the
person used the pod themselves; the party was missing from the lift. Read from the run's own lines: the greeting
scene's phase waits on a stage that three crowd actors' animation-event handlers set; their handlers registered for
the event only when the actors load into the vault, and they never loaded there: they were disabled, children of the
street crowd's enable marker, which only the hill quest's stage enables; that stage's trigger needs the hill quest's
first stage, set by the main quest's evacuation stage, set by a trigger on the front steps that asks for the stage
the broadcast's end sets. The person stepped into that trigger 0.019 s before that stage was set and stood in it for
15 s; the trigger's script acts on entry only, so nothing of the evacuation chain was set for the rest of the run.
The first session crossed the same trigger again later and went through. The stage came 3 s late because the
broadcast scene's last action is a dialogue action whose topic holds lines none of whose conditions hold, and the
run gave it the caller's assumed line seconds. A delay of the trigger's event (tried, not kept) moves the scene too,
since the scene was started by an earlier trigger: the race stays.
`scene_dialogue_no_line_holds_ends_v1` (pending, `quest_run --no-line-holds-ends`, in the bundle's run arguments,
off by default): such an action ends as it starts. With it the first record reaches the same 273 stages (six 3 s
earlier) and the surface at the same second; the second record's person pressed E on the front door after the
script had now opened it, which closes it under the door toggle, so a copy of that record without that one press
(kept beside the bundle, the original untouched) replays through the evacuation chain, loads the crowd below, and
reaches the pod's stages 14 s after the intake stage instead of 364 s (the replay then leaves the person's later
input behind).

**The first session's lost announcement.** The broadcast starts when the player enters a trigger at the nursery's
door after the stage the spouse's scene sets on its end; the person had left the nursery before that scene ended
and crossed the trigger then (its handler asked and found the stage not done), and came back to it 325 s later. That
is what the data does. The window now says where to go (viewer policy): the run keeps, for each trigger the player
entered, the stages its handlers asked about and found not done; after 30 run seconds with no change of the quest
log, the objective corner names the nearest such place whose stage the run has set since, as `Go back: N units`
and its side from the walker's heading (`fo4_vm::track::Place::asking_again`, `play::cue_line`); the watch writes
a `cue` line at each change. The first record in the window with the session's own run arguments: from 590 s (30 s
after the quest log last grew) the corner reads `Go back: 473 units behind you` and onward as the walker leaves the
house; the frames written with `--play-shots` do not carry the HUD.

**E's words.** A press on a held door waits up to half a run second for the held doors' reading to take the toggle
(it does at the next walking-world update), so a pocket door says opened or closed. A press that set a stage or
scene waits as long for the line it starts and carries its text in the run's words (`used: "..."`): the console's
refusal reads as its subtitle does.

**After the eighteenth session (viewer policy unless a rule is named).** A press the walker leaves as it stands
(`play_door_toggle_blocked_unchanged_v1`) confirms `held: left as it stands` (`play::confirm_used`), not `opened`,
even when the caller's opens name the door: the eighteenth session's front door kept its earlier `opened`. The `Go
back` cue follows the walker's own track in the walker's space back to the latest point inside the place
(`play::cue_trail`): it gives the trail's length and aims at the trail's point 96 units back (`CUE_AIM_TRAIL`), so
it names a doorway the walker came through instead of the place's nearest point behind a wall (the house cue said
`150 units ahead` at a bookcase beside the open hall); with no such point in the track it keeps the straight line.
After the nineteenth session the way back cuts loops: from each point it goes on to the earliest-walked point of the
track within 32 units on the ground and 24 in height (`CUE_CUT`, `CUE_CUT_RISE`: nearer than a wall's two sides can be
for the walk's capsule), so a detour the walker came back from is left out and the length falls as the walker follows
the cue. The nineteenth session's house cue had grown from 245 to 908 units while the person walked to the hall after
a detour; replayed, the same record's cue says 240 to 371 units and falls to 153 and 72 on the way into the hall.
After the twentieth session the cue also looks ahead (`play::cue_sighted`): when the straight line at eye height
from the walker to the place's nearest point meets no collision of the walking world (`Walker::clear_line`), the cue
points at that point and its length is the straight line; else it points at the latest point of the way back in
sight (at most 24 tried, `CUE_SIGHT_TRIES`), its length the straight line to it and the way on from it; else the
way back as before. So the way back does not grow while the walker walks an open line toward the place (the
twentieth session's house cue said 285 ahead, then 323 and 412 behind, walking into the hall).
The same stall (no change of the quest log for 30 run seconds) also names where to use (`play::use_target`,
`play::cue_use_line`, viewer policy): of the references the person's E stands for (`--play-activate-person`), the
nearest one in the walker's space within 2,048 units on the ground that no E has met yet, its display name, `(not
drawn)` when the window's loads left it out, its distance and side, and how far below or above the eye its object
bounds' centre lies (`Use NAME (not drawn): 40 units ahead, 110 below the eye`). It comes before the `Go back` cue.
The twentieth session's person searched nine minutes for the device beside the vault console, which is not drawn
and lies on the floor about 110 units below the eye.
After the twenty-first session the open line is the one the walker's body walks, not a sight line: a copy of the
walker's character walks from the feet straight toward the point at the run speed in ticks of 0.1 s
(`fo4_walk::Character::walks_to`, `Walker::walks_to`, reads only) and the line counts as open when it gets as far
along it as the point (less half a radius) without a blocked tick, without sliding more than a radius off the line
and without dropping more than its height (the session's cue said 59 ahead into a bookcase the sight line passed
over). The way back passes over a stretch of the trail in another space when the walker left and came back within
128 units (`CUE_DOOR_JOIN`: one door; the session stepped out of the house and back, and the cue, with no way back,
pointed through a wall). A use target is retired once E met it, a script activated it (taking the device's holder
activates the device: the session's cue named the taken device for 300 seconds) or the run made it absent
(`play::used_targets`, `Walker::made_absent`). The watch's cue line carries after a second tab how the cue was found
(`walked to the place`, `walked to the way's point`, `along the way`, `straight, no way back`).
`--draw-cast-keeps-clear` (`play_cast_kept_clear_of_walker_v1`, pending, in the preset) keeps an actor's drawn
body clear of the eye: the cast build keeps, for each actor, the horizontal box of its draws' vertices by 8-unit
slices of height above its place (`scene::cast_body`); each frame the slices within 24 units of the eye's height
give a circle (the box's centre, its half diagonal plus a capsule radius) the eye must stay out of, and the actor is
drawn moved so that it does, eased from the frame before: carried round the eye at most 180 degrees a second and
nearer or farther at most 120 units a second, never inside the circle (`scene::ease_cast_clear`), back to its place
once nothing of it is at the eye's height. An actor that draws nothing keeps the earlier reading (two capsule radii
from the feet). The run is unchanged and the walker still passes through it (actors' capsules stand in no walking
world). The eighteenth session's eye entered a standing evacuee's head at 5.6 units; the nineteenth's, after a
180-degree turn, with the place 32 units away (the body at the eye's height reaches about 36 units from the place,
toward the walker) and the actor jumping 57 units to the walker's other side in 17 ms.
`--draw-cast-settles` (`play_cast_settles_on_ground_v1`, pending, in the preset) stands an actor drawn standing at
a place the run took from its stored placement or a package's location on the walking world's highest surface under
that place, from 32 units above it, when that surface lies within 32 units above or 64 below and is no steeper than 60
degrees (`scene::settle_z`; both reaches and the slope are assumptions). The window asks the play thread the ground
under each such actor's place (`Play::ask_ground`, `Seen::ground_asked`), the play thread answers at each publish
from the walker's world as it stands (`Walker::ground_below`, hidden sources passed through), and the frame's height
step (`ride_cast`) draws the actor there unless a named platform's part holds it. Seated or lying actors, MoveTo
places and the caller's places are not moved. The window log's `settled:` line counts at each change the actors drawn
on the ground, the most dropped and raised, and those kept at their place by reason. The twentieth session's woman
at the checkpoint stood 19 units above the terrain on a slope; with the switch she is drawn on it.
`--draw-furniture-parts` (`furn_unmoved_parts_drawn_v1`, pending, off by default and not in the preset, with
`--draw-static-parts`) reads a furniture refused for its model's animation as `--draw-static-parts` reads a static:
drawn by the shapes no controller reaches (`Loader::set_render_furniture_parts`). On the vault exit's device it draws
nothing: the placement stays refused with the switch (the twenty-first round's window replay), so the switch was
left out of the preset until round 27 (below).

**The data thread's clock.** Each cell load on the play data thread prints `play: load clocks: wall W s, the data
thread's CPU C s (P% of the wall)`: a load whose wall time is far above its CPU time waited for a core; both up
together ran slower. In the window replays of both records (this step's viewer) the loads ran at 80 to 100% of
the wall on the thread's CPU, and the holds were those of the person's build replayed (the second record's five
crossings 1.05 to 0.53 s before and 1.12 to 0.43 s after; the first record's 1.2 to 0.4 s both): a replay has no
contention to show, so the live session's 2 to 2.6 s holds wait on these lines. The thread's scheduling class is not raised: the platform call needs unsafe code, which this
repository forbids, and the system thread object's safe setter does not reach a thread it did not start. Keeping
built meshes across loads was not done.

**Skinned placements in the play cast.** `--skinned-models-own-nodes` (existing pending rule) is now read by the play
window's cast build and is in the preset: after the run's hides and shows at the cast's second, every placement of
the cell refused for its skinned shapes is one more actor drawn by them on its model's own nodes; a placement's
editor-marker refusals go with it, so those subtrees are set aside under the rules that cover them instead of
refusing the model. `FO4_VIEW_HEAD_NOTES=FILE` (measurement only) writes each cast actor's head as read, or that it
has none, with its notes. In the first record's window at the nursery the cast adds ten such placements in the
house, among them the crib's occupant and the changing table; the occupant stands at its stored place 49 units over
the floor, and no placement around it reads as a crib (its model holds only the occupant's skeleton and skin), so it
shows in the air. By the device on the grating a dark shape is added where the remains are. At the vault's intake,
three cast actors have no head, each because a listed head part has conditions (`head()` drops the whole head when one
part's conditions are unread); the lab coat is one of them. Drawing the other parts, or reading the conditions, is
behaviour not done.

**The suspended timber on the road home.** From the placements near the person's eye (`near_probe`), it is a fallen
branch static placed with a roll of 0.765 and a pitch of -0.502 rad: under the measured rotation reading its long
axis rises about 29 degrees, its lower end about 60 units under the ground in a hedge row beside a maple, its upper
end about 215 units above the paved bend, with nothing placed under it. It is drawn as stored; whether the game shows
it so is a photograph at that eye. The distant geometry at outdoor boundaries was not looked into.

**The dream room's light.** The light report adds what an interior's lighting stores and the frame does not read
(the directional ambient cube and its scale, the directional fade, the far fog colour, power and clip, the image
space). Nothing lights differently.

### The lift's crowd, the open-looking doorways, the crib, the furniture and the remains (the seventeenth-session step)

Two more person sessions reached the surface; session B went on to the house's yard. What they met, from data:

**The crowd left at the top of the first lift (session B).** At the cut into the vault's interior the run moves the
spouse and the evacuees to a marker above the interior deck (z 1,507.9) and the play cast stands each on the highest
named platform part under it within a character's height. The window's platforms are every named one, of every
space: the vault exit's lift is placed in another interior cell whose coordinates overlap, and before its sequence
starts (800 s) its deck stands at its top, 1,453.8. Session B reached the cut at 644.9 s, before that, so the crowd
stood on the other cell's deck and kept it; session A reached it at 1,281 s, after it, and rode. A play cast now
stands only on platforms placed in the space of the cell it was built for (a viewer fix, no rule): replayed in the
window, B's crowd rides the deck down, 121.8 units from the walker at the bottom. Each change of the part an actor
stands on is logged with the parts under it.

**Doorways that look open while the prompt says open.** The house's pocket doors and the ruined front doorway on the
surface store ONAM (published as open by default) and their models have no frame, so
`play_door_collision_open_pose_v1` left them out of the walking world, the held doors' reading never held them, and
the window, which shows a door only by that reading, drew no leaf: the doorway looked open, the prompt read open and E
changed nothing. `--play-door-stored-open` (`play_door_stored_open_v1`) makes such a door open from load (drawn at its
Open sequence's last key, prompt close, E closes it and opens it again), and a door the reading never held carries
"(not drawn)". The seventeenth sessions' persons pressed E at such doors when it did nothing; with the switch those
presses close them, so their records replay their own tracks only without it.

**E on the front door during the evacuation.** `--play-door-toggle-blocked` (`play_door_toggle_blocked_unchanged_v1`)
leaves a door the reading shows open as it stands when the run's scripts last blocked its activation, and its prompt
is the name alone. The case that asked for it is not such a door: at the evacuation's stages the scripts open the
front door and unblock it (`BlockActivation(false, false)` after `SetOpen(true)`), so a person's E closes it under the
toggle and a second E opens it again; the sixteenth session's record replays as before.

**The floating infant.** The occupant stands 48 units above the nursery's floor at its own stored place. The crib is a
persistent activator 5.7 units away at floor height, in the worldspace's persistent cell, which no load read (the play
crib furniture the run seats the player in is a persistent furniture whose model is an invisible marker). With
`--draw-world-persistent` (`world_persistent_refs_drawn_in_square_v1`, 107 persistent references joined at the house)
it joins the scene, refused for its animation (a controller manager, its sequences, a behaviour graph) and its
reference's XLRT; `--draw-activator-parts` (`acti_unmoved_parts_drawn_v1`) draws it by the shapes no controller
reaches. The infant lies in it. The prompt's "(not drawn)" now also follows what a play cast's build draws.

**The house's furniture.** Its 14 furniture placements were refused for FURN's PNAM, FNAM, MNAM, SNAM and WBDT alone
besides blockers already under rules: `--draw-furniture-fields` (`furn_fields_render_unchanged_v1`) draws them.

**Heads.** A head part with conditions is evaluated by the run's evaluator against the stages the run's timeline has
set by the frame's second (`--actor-head-conditions`, `npc_head_part_conditions_run_stages_v1`): a list that holds
draws the part, one that does not leaves that part out, an undetermined one keeps the head refused.

**Remains and the standing skeleton.** The checkpoint's skeletons and the remains beside the exit's device are
skinned ragdoll models (a node per bone with a collision object and a physics system) whose stored pose is upright
(object bounds 131 units tall); the window drew them so under their references' rotations, which for the exit's
remains turns the figure about 177 degrees about x, so it hangs under the grating. Every such reference stores XRGD
(ragdoll data, not read): `--skinned-models-ragdoll-left-out` (`refr_ragdoll_pose_unread_left_out_v1`) leaves them out
instead of drawing a pose the game does not show. The tuft over the house frontage was not identified: no placement
within 2,500 units of the eye, among the cells' and the worldspace's persistent references, has a hanging plant's
editor id above the yard.

**The go-back cue.** It names only places within 2,048 units of the feet (measured to the volume's nearest point),
not a volume the feet stand in nor one whose hold changed without an event, and nothing while the window loads; the
watch log's cue line carries the volume's key. Session A's 186-unit cue in the house stays; the 4,601-unit cue on the
hill is gone.

**The console's confirmation.** A press that changed a stage or scene waited up to ten seconds for a subtitle while
the previous confirmation stayed up; it is now shown at once when the target's scripts name what they activated.

### The pods' collision, the seat, and the status line at the end (the twenty-sixth-session step)

**The pods.** Both cryo pod bases' models store collision objects on one physics system; the bodies were refused at
collision readiness by the furniture's unread record fields (`PNAM`, `FNAM`, `MNAM`, `SNAM`, `WBDT`, the object
template `OBTE`/`OBTS`, `ATTX`), the reference's `XLRT`, one base's scripts (`VMAD`) and, in the model, animation
blockers where the doors' sequences can move the bodies' chains (`readiness::Bearing::Moved`). With
`--play-collision-furniture-fields` (`furn_fields_collision_unchanged_v1`) and `--play-collision-furniture-at-rest`
(`furn_collision_at_rest_v1`) the bodies stand at their stored transforms, as the drawing at rest shows the doors
closed. Every other furniture of the loaded cells gains its collision the same way.

**The seat.** The run seats the player in the dream's pod and, on waking, in the vault's pod (a fragment's
activation read as a sit; `play_player_sit_furniture_v1` follows it into the other space). Their base stores one SNAM
marker: offset (0, -63.1, 0) with heading -pi in the pod's axes, toward its front window. With
`--play-player-sit-marker` (`play_player_sit_marker_v1`) the walker stands there, not at the pod's stored position;
with `--play-sit-passable` (`play_sit_furniture_passable_until_left_v1`) the pod it sits in has no collision until the
walker's feet leave the pod's object bounds (OBND through the placement, widened by the capsule's radius), then has
it again. The run's behaviour graph of the vault's pod enters its exit state 11.3 s after the sit and its unoccupied
state 16.6 s after it; the window does not run the pods' sequences, so the pod stays drawn closed.

**The status line at the end.** After Escape the run goes on to its end and writes its outputs while the play clock
stands; the line said "loading" (the standing clock) on the last frame. It now says "ending" once the input is over,
and the window's log prints `play: viewport status at S s of the run: CAUSES` each time the causes change (a cell
loading, an upload, a cell held for its cast, a scene to spawn, the walker building its walking world, the play clock
standing, the input ended, paused).

### Persistent references, furniture census and the platform cue (the twenty-seventh-session step)

**The sofa and the crib.** The person walked across the living room's sofa and the nursery's crib. Neither is in the
house cell's own groups: the sofa is a persistent furniture and the crib a persistent activator of the worldspace's
persistent cell, which the drawing joins (`world_persistent_refs_drawn_in_square_v1`) and no walking world read. With
`--play-collision-persistent` (`play_world_persistent_refs_walk_in_square_v1`) each walking world's build joins the
persistent references standing in its loaded grid squares before its collision is read
(`fo4_scene::grid::absorb_persistent`, the same join as the drawing's), and their collision stands as any loaded
reference's; `play.txt` counts them (`persistent references of the loaded squares`). A capsule walked along the
person's two lines (`column_probe` with `COLUMN_PROBE_WALK`) now stops at both.

**The census.** `column_probe` with `COLUMN_PROBE_CENSUS=FURN,MSTT,ACTI,CONT` lists every placement of those bases
whose bounds meet a rectangle: whether its model stores collision (the bodies `collision::instance_as_stored`
places), whether that collision is in the walking world, and the blockers when it is not. In the house every large
furniture stands; the containers (dressers, changing table, washer, dryer, wet bars) store collision but are refused
for their unread container fields and drawer sequences, and are not drawn either; scripted activators (sink, tool
box, tricycle, broom, hamper) are refused for their scripts. In the vault the benches and tables were refused for one
unread four-byte furniture subrecord, `FNPR`, alone: it joins the furniture fields both readings set aside
(`furn_fields_render_unchanged_v1`, `furn_fields_collision_unchanged_v1`), so they are drawn and solid.

**The exit deck's wait.** After E at the exit's console the run's graph starts the gear door's opening sequence about
15.7 s later; the deck's two parts stay at their stored transforms, their near edge 53 to 55 units above the floor
(over the 20-unit step), for about 36 s of that sequence, then slide toward the door until its last key at 43.3 s;
the deck is walkable from then (session B crossed 0.4 s after it). The wait is the data's sequence. The status line
now says `platform moving - ready in N s` while a named platform near the walker (within 300 units of a moving
part's box, in its space; since round 30 only one that carries the walker or that the run set moving after the
walker's activation) moves under a sequence the run started, N the whole seconds to the last
key of the started sequences (`fo4_play::elevator::Platform::moves_until`), then `platform ready` for 4 s (viewer
policy, `hud::platform_status`); the window's log names it among the status line's causes.

### The road's dip, the stairs' table, the platform cue's platform (the twenty-eighth-session step)

**The stop before the larger bridge.** The person stood held on open asphalt on the way back (B, about 2152 to
2182 s). Replayed with `--play-report-walls` the walker is blocked by the road's own collision mesh, a placed
reference of the cell (a compressed mesh, drawn, enabled, not persistent); a capsule set at the session's feet
and heading (`column_probe` with `COLUMN_PROBE_WALK`, `COLUMN_PROBE_TRIS`) is held the same with
`--play-collision-persistent` off: round 29's join is not the cause. The mesh has a dip there about 8 to 10 units
deep with a curb beside it. Each tick the step-up's retry with the tick's own move landed back in the dip a few
hundredths of a unit further along its rim and was taken, so the retry one radius ahead was never tried (it lands
20.6 units up, on the curb's edge, past the step); half a radius ahead it lands on the rim. With
`--play-step-lookahead` (`walk_step_lookahead_unless_climbed_v1`, in the preset; spec/walk.md) a retry that does
not climb waits while the retries one radius, half and a quarter of a radius ahead are tried, and the capsule walks
out of the dip on the person's heading. Off, every walk is as before.

**The persistent references the walking worlds join.** Over the exterior cells the 28th sessions' walking worlds
were built about (`column_probe` with `COLUMN_PROBE_PERSISTENT=1`), the join adds 656 persistent references; 70
stand in the walking world: 60 statics (59 drawn by the loader's reading, one a collision marker's box, which is
solid without a drawn shape by `play_collision_marker_boxes_v1`), four furniture and two activators whose drawing
blockers the window's furniture and activator switches set aside (the sofa and the cribs are drawn in the sessions'
frames; a ruined chair, a couch and an ambush furniture were not checked in a frame), two doors the held doors'
reading draws, and two water planes near the ruined town (activators whose model the drawing refuses for its water
shader): solid and not drawn, met by neither session, left as they stand.

**The stop on the line to the control-room stairs.** Not the same cause: the walker meets the collision of a
vault table placed in the vault cell itself (a static, enabled, not persistent), a 72-unit panel and a low plate
standing between the walker and the stairs. The window's build keeps the table (it is not among the placements the
build leaves out) but its frames show the floor where it stands. Why the table is not seen is not settled; nothing
changed.

**Interior fit.** The cafeteria jamb: the wall piece's collision has a slanted face rising from the floor about 20
units into the doorway (from floor level to 56 units up), which holds the capsule (a 69-degree contact); the data's
shape, nothing changed. The recreation desk is a container: neither drawn nor solid (its container fields and
drawer sequences are not read); what stands under the eye there is the floor mat. The sofa's collision is a coarse
wedge whose front slopes 16 units in from the floor to the seat and whose top stays below the drawn back, so the
capsule stops at the collision while the eye, 16 units from it, sees the drawn cushions overhang: the data's
shapes and the provisional radius, nothing changed.

**The platform cue.** The status line's countdown spoke of any named platform near the walker; it now speaks of a
platform that carries the walker or whose sequence the run started at or after an activation by the walker in the
same space (`Platform::after_activation`): the exit deck after the console, not the lower grille after the descent
nor the surface lift after the ride.

**Round 31.** *Stops on clear ground.* The 29th session's B stops by the barricades, on the line to the surface lift
and beside the first bridge's rock are not the step-up's look-ahead (`walk_step_lookahead_unless_climbed_v1`): the
same record replayed with the switch off stops at the same three places within a unit. Each is a drawn shape below
the eye's frame: the walker wedged between a 45-unit movable static (its hulls taller than the step) and a barrier's
rail 24 units above the feet; between the same kind of movable static and a crate on the lift's apron; slid along a
rock's mesh into terrain sloping 52 degrees, past the slope limit. Nothing changed for them.

*The surface lift.* The vault's ride up ends at the load door to the surface at the second the run's graph starts
the surface lift's rise; the door's place is the top the lift's deck reaches at that sequence's last key, while at
the crossing the deck stands far down its shaft under the closed hatch. Put at the door's place, the walker stood on
the hatch, was carried sideways as its halves slid apart and fell onto the rising deck. `play_run
--play-elevator-door-arrival` (`play_elevator_door_arrival_on_ride_v1`, in the preset; with
`--play-elevator-rigid` and `--play-load-doors`; `Elevator::arrival`): a load door whose place lies where a rigid
part of a named reference of the new space stands at its track's last key, while that part's motion still changes,
puts the walker on the part where it stands at the crossing (the place carried back with the part); the part
carries it up to the door's place.

*The cue on a settled deck.* `Platform::moves_until` is now the last key at which a part's motion changes (a held
tail of keys stands), and `Platform::carried_until` the same for the part carrying the walker; the status line
counts down to the carrying part's own end while one carries the walker, so a settled deck says nothing while the
rest of its sequence (the lower grille's column) still moves.

**Round 32.** *The platform cue.* A sequence that holds a deck's pose repeats its keys with about a thousandth of a
unit of noise; read key by key that is motion, and the cue counted down on the surface lift's upper deck while it
stood (the 30th sessions). The cue now reads a part's visible motion (`fo4_play::elevator::CUE_STILL`, 0.05 units of
any corner of the part's box from where it stood; stretches of motion less than `CUE_JOIN`, 1 s, apart are one;
viewer policy, the rides and every rule keep reading every change) and speaks only of the part carrying the walker:
`platform moving - ready in N s` while that part moves (`Platform::carried_moving`, to `Platform::carried_until`),
`platform starts in N s` while it stands with a later start in a sequence the run has started
(`Platform::carried_starts`), `platform ready` for 4 s after, nothing when no part carries the walker (a platform the
person's activation set moving beside the walker, such as the exit ramp seen from the fixed floor, says nothing).
After the load door onto the rising surface deck the count is the deck's own rise, which moves from its sequence's
first key. `play_run --play-report-platforms` (a report, no behaviour) logs each change of a named platform's state
under the walker.

*The title at a cut.* The readout is built before the play mode sets the camera from the walker's feet of the frame;
at the cut onto the rising deck the title named the eye of the frame before (the walker standing at the door's
place on the hatch during the load) over a picture of the shaft. The play mode now writes the eye it sets the camera
to into the readout of the same frame.

*Small movable statics.* What the data stores for the movable static that held the walker on the line to the lift's
apron: its base record is a movable static (MSTT), its object bounds about 43 by 43 by 45 units, its model's
collision one physics system whose body links a dynamic compound shape of eight convex hulls, each with a mass
properties object, and whose system stores one element in the arrays at +32 and +48 that the static crate's system beside it
leaves empty (spec/havok-bodies.md); the layout of those objects, and so a mass, a motion type or a layer, is not
read. `play_run --play-light-movables` (`play_light_movable_static_passed_v1`, pending, in the preset;
`fo4_play::world::light_movable`, `leave_out_references`): a movable static whose bounds times its scale are at most
64 units along each axis (`LIGHT_MOVABLE_MAX`, the assumption in place of a mass) has no collision in the walking
world or its dormant piece; the drawing keeps it; nothing is pushed. Statics and larger movable statics keep
blocking: the crate beside it still stops the walker.

*Held below the frame.* `--play-held-cue` (a viewer aid, no rule): the walker keeps its hold
(`fo4_play::walker::Held`, `next_held`: a blocked tick with a direction key held, the feet within 8 units across
since) and the window's status line says `blocked` after half a second, `blocked - low obstacle` when the top of
the primitive met last stands at most 48 units above the feet (`fo4_walk::WorldSet::entry_bounds`; since round 34
the highest contact and 36 units, below), `blocked - no
ground beyond` when the tick was held at the land's edge (below); the line stays up to 8 s after the key is let go
while the feet stay within 8 units (`hud::held_cue`), on a row of its own below the objective (`hud::STATUS_ROW`).
It names nothing. Round 33 read the 31st session's window log: the line was on at every push the person reported
(the log names the status line's causes at each change), but the person looked 3.5 to 6 s after letting go, past
the 2 s it stayed then, and one push held the walker for less than the second it then took. Keys that arrive from
a window take the same path as a record (`walker::tests::keys_that_arrive_hand_the_window_the_hold_against_a_wall`).

*The land's edge.* `--play-land-edge` (`play_walk_held_at_land_edge_v1`, pending): in a worldspace whose walking
world searched its neighbours, a tick that would take the feet from a grid square whose terrain the build loaded
(`fo4_play::world::Built::land`) into one whose terrain it did not (no cell, no LAND, a refused terrain) is undone:
the walker stands, the tick counts as blocked while a key is held, and the hold carries `Held::edge`. The 31st
session's B met such an edge in the prewar worldspace: the next square's cell stores no LAND (and trees of the
squares beside it stand over nothing). The follow grid itself loads every square about the walker before the
walker can reach it (the walking world is built again, and the window loads the walker's cell, at each change of
square, the run waiting), so a square of the follow radius is never left unloaded; only squares the data leaves
without land can end the ground.

*Water.* `fo4-view --draw-water` (`cell_water_height_plane_v1`, pending; with `--terrain`): each loaded exterior
square whose cell stores a water height (XCLW, f32; the largest finite f32 stored by cells without water) gets one
flat blended square at that height (`fo4_scene::water::cell_water`, `fo4_render::terrain::append_water`) in a plain
colour and opacity of the viewer's (`WATER_RGBA`). Not read: the water type's record (XCWT names it; its colours,
opacity, textures and shader), the worldspace's default water height for cells without XCLW, placed water (an
activator whose model's shape carries a water shader property: its drawing refused as before, its collision
unchanged). The
walker does not wade or swim: walking is unchanged, no rule is needed for it.

*Where a hold's time goes.* Built headless in a fresh process, the dream's walking world takes 7.4 s: 4.6 s loading
the cell's scene, 0.5 s reading its collision, 1.7 s for the markers and doors, 0.5 s for the dormant piece; a grid
square by the first bridge 9.2 s, 8.0 s of it loading the nine cells' scene. A memo of parsed collision models
would cut little; each walking world builds its scene with a new loader.

### The river's seams, the low obstacle, the load's join and the moving hold (the thirty-second-session step)

**The river's straight seams.** Downstream of the larger bridge the water's tint changed along straight lines.
Every loaded square there stores the same height (7250 in the window log; no step), and no square is drawn twice:
a load's draws replace the ones before as they are drawn. The lines were the terrain's quadrants: each texture
pass of a terrain quadrant is a blended draw (`DrawList::overlays`), and the window sorted those passes together
with the water by the middle of each mesh, so a pass whose quadrant's middle stood nearer the eye than the water
square's middle added its texture over the water. The edges of the quadrants, 2048 units apart, showed as straight
lines (a headless frame at the person's eye reproduces it, and a frame from above shows one line across the
square). The passes now come before every other blended surface: on the GPU they sort with a bias far beyond any
view (`gpu::OVERLAY_SORT_BIAS`, `Material::depth_bias`), and the CPU frame emits them before the other blended
triangles (`fo4_render::raster`). That is no rule: a pass only adds to the terrain's colour where the terrain is
the nearest opaque surface, so drawing the passes first changes nothing but what was blended out of order.
Neighbouring squares whose stored heights differ still meet in a step (none was found at the session's places);
a square whose cell stores no water next to one that does ends the surface at the square's edge (at the person's
place the land rises above the water there). With the eye below the surface the water's underside, drawn
two-sided, tints everything above it and nothing below it; nothing else changes (no rule about swimming; the
walker's eye stood at least 38 units above the surface in the session).

**`low obstacle` for what is not low.** The cue took the top of the box of the one primitive the tick met last.
The barricade's rail is a row of convex pieces, each post its own piece about 105 units tall and each board its own
piece about 18 units tall whose box tops stand about 30 units above the feet; a rock's or a machine's mesh is one
primitive a triangle, and the triangle met last is often a low one. Replayed with `--play-report-walls`, the 32nd's
B was held at the rail end against shapes that reach the top of the capsule's core (100 units) and 85 units, at the bank's lip
against 31 units. The cue now reads the highest contact (`fo4_play::walker::held_top`,
`fo4_walk::WorldSet::highest_steep_touch`): the capsule's core sampled every 2 units from bottom to top, each sample
a sphere of the capsule's radius, and of every primitive too steep to stand on that comes within a unit of one, the
point of its surface nearest that sample; the highest such point above the feet. `blocked - low obstacle` when it
is at most 36 units (`hud::HELD_LOW`: a knee for a figure whose eye stands at the walker's 120 units, by the body's
usual proportions, knee 0.285 and eye 0.936 of stature; a viewer aid, nothing about the game), `blocked` otherwise.
`--play-report-walls` adds the same height to each stretch it reports.

**The barricade's rails and the road after a load.** In the 32nd's B the rails "were not drawn" after the load at
839.6 s while something stopped the walker. The window log shows the load centred on the square east of the
rails' square, and the rails' references (plain statics, no enable parent, not touched by the run, drawing and
collision ready) are drawn in it and in the load before (headless frames of either load show them). From the
person's eye at 860.8 s and 927.4 s, looking the way the record looks, the frame of that load shows what the
person's shots show, and the rails stand beside the eye, just out of the frame (turned, the same eye sees them at
arm's length): the walker was held by the rail's end it had walked past. Nothing was missing. The drawn and the
walked sets come from one choice of squares, `fo4_scene::grid::around` about the walker's cell, for the window's
load and the walker's build alike; at a change of square both take the new centre's 3 x 3. A reference stored in a
square outside that 3 x 3 is in neither, though its shape may reach into it (a road mesh of the next square east
is drawn and walked only while that square is loaded); that is the follow grid's radius, a play-mode policy. The
missing road over pale ground (B, 1124.6 s) is the prewar worldspace's data: its square there holds 7 references
(the postwar worldspace's square at the same grid holds 478) and no road, and about a tenth of its terrain's
weight falls on a base layer that names no texture, drawn plain grey (`spec/land.md`).

**The moving hold: the next square built ahead.** `--play-build-ahead` (in the preset; a play-mode policy that
changes no outcome, no rule): while the walker stands in a square of the follow grid, within 1536 units of the
square's nearest edge (`walker::AHEAD_LEAD`, `walker::ahead_square`) the walking world of the square beyond is
asked of a thread of its own (`fo4_play::ahead::Ahead`), which opens records and files of its own from the run's
manifest and builds it as a build in place would (`world::build` about that square's cell, the same options). The
request and the finished world cross by channel; nothing is shared. At the crossing the walker takes it (waiting
for it when it is still being built); a world kept from a square crossed back into is taken as before; a square
never asked, or replaced by a newer request before its build began, is built in place. Which way a world came
depends on the thread's pace, but the world does not, so the run is the same: B and A of the 32nd sessions
replayed with it give the sessions' outputs byte for byte (play.txt only adds its switch line and the count of
squares asked). The window's own drawing load of the new square still runs at the crossing. Replayed in the window
from shortly before it (the eye still at the crossing's feet, from the frame log), the first bridge's crossing stood
4.0 s in B and 5.5 s in A without it, 1.2 s with it (the drawing load and upload). A headless replay runs the clock
faster than the wall, so there the thread is often still building at the crossing and the gain is small.

**A ride's load door built ahead (W2).** On the Windows machine the crossing at the end of the ride up out of the
vault held the play clock 32 s: the walker built the exterior walking world about the door's destination cold, at
the crossing, while the window loaded the same cell for drawing (4.0 s headless on the Mac). The game shows a
loading screen at a load door, so a wait there is the game's; its length is the engine's. With
`--play-build-ahead` and the end door reading (`--play-elevator-door`), while a ride carries the walker the walking
world beyond each load door its end can take it through (the doors inside the platform's box grown by the reach,
`elevator::doors_inside`, the onward reading applied as at the end) is asked of the same thread
(`Walker::ask_ride_doors_ahead`, keyed by the destination's space, square and the world options); the crossing
takes it from there when it was asked (waiting for it when it is still being built), else builds in place as
before. A play-mode policy, no rule: the world is the one a build in place gives, nothing the run writes counts
the asks, and the asks and the hand-over are said on the error stream only (`play: build ahead: a ride carries the
walker ...`, `play: build ahead: the world beyond load door ...`). The ride up is asked about 9.5 s of play before
its crossing; headless (faster than the wall) the crossing still waited 2.6 s of the 4.0 s. The Windows session's record of the ride up and
the 537 s record replay byte for byte (`play.txt` apart from its timing lines). The window's own drawing load of the
cell still starts at the crossing.

**The ride's world asked earlier, the window told during the wait (W2c).** On the two-core machine the ride up's
crossing still held 41 s (W2b's session X, run 1382.99 s): the ask at the ride's start came 9.7 s before the
crossing and the surface's build took about 25 s there, so the walker waited 15.7 s; only then was the window told
the cell, and it spent 24 s loading the cell's drawing (16 s of it finding the cells about it among the
worldspace's 36,864), while the run's thread read the timeline 5 s (its first scan of the new worldspace's cells),
then 1 s for the cast and a 2 s first frame. Now: in an interior, while the build-ahead thread has nothing asked
(`ahead::Ahead::idle`), a named platform whose box stands within `walker::RIDE_AHEAD_NEAR` (2048) units on the
ground of the feet has the world beyond its load doors asked as a ride carrying the walker does (`play: build
ahead: a ride near the walker ...`); a crossing that waits for a build still under way tells the window the cell
first (`Walker::with_on_load`, as a build in place does), so the window's load runs during the wait; each
hand-over says the wall seconds since its ask and its build's on the thread (error stream only). An exterior cell's
grid square, once read, is kept by the store for every thread (`Store::keep_cell_grid`, `fo4_scene::grid::grid_of`):
the build ahead's own scan of the worldspace leaves the window's and the timeline's scans at the crossing nothing to
read. Headless on X: asked at 1128.7 s instead of 1373.0 s, `finished before the crossing` (19.4 s before) where it
waited 2.5 s, and the crossing's slice no longer over `walker::SLOW_SLICE`. Cost: the surface's walking world is
held from the ask (peak resident size of the headless run 1688 MiB before, 1695 MiB after; runs of one record vary by
some 300 MiB). Drawing the cell ahead
is not done: the surface's drawing would add about 310 MiB resident (scene 500.6 MiB of budget, meshes 15.0 MiB,
textures 293.1 MiB, against the vault's 237.9, 10.1 and 95.2) while the machine had 648 to 972 MB free. Replays
unchanged. A play-mode policy, no rule.

**The cell beyond a ride drawn ahead (W2d).** W2c's session X on the two-core machine still held the crossing at the
top of the ride up 18.7 s: the window's own load of the surface's cell (16.9 s there, 3.2 s headless on the Mac)
started at the crossing. Now, when the walker asks the world beyond a ride's load doors (`Walker::with_on_ahead`,
the same ask as `play: build ahead: a ride ...`), the window sends the cell that holds the doors' far side to its
play data thread once (`PlayRun::draw_ahead`, `DataAsk::Ahead`), outside a seek's skipped loads. The thread takes it
only when nothing else is asked, reads the machine's available memory (`free_memory::available_mib`: the system's
report, `vm_stat` on macOS, `/proc/meminfo` on Linux, the operating system's CIM class on Windows) and, with at
least `play::DRAW_AHEAD_FREE_MIB` (1024) MiB available, loads the cell's drawing as a cell ask would and keeps it
(`play: draw ahead: cell ... loaded in ...; kept for its crossing`); below it, or unread, it says so and the cell
loads at its crossing as before. The report command starts with no console window (Windows' `CREATE_NO_WINDOW`) and
is stopped and read as unread after `free_memory::REPORT_SECONDS` (5 s). The crossing's ask for that cell is
answered with the kept drawing at once (`taken as drawn ahead`); an ask for another cell drops it. The drawing costs
about 310 MiB while kept (W2c's measure); the machine had 1895 MB available on the lift and 1779 MB after the
crossing. Headless (`measure_the_windows_cell_loads`, X's loads with the ask at 1137.8 s and 60 s of play): the
crossing's cell back 3.15 s after its ask before, 0.00 s after (drawn ahead in 2.98 s); peak resident size 2470 MiB
both. The way down's ask falls inside the session's seek, where the window loads nothing ahead. The run and its
outputs unchanged. A play-mode policy, no rule.

### The objective's way, the side of the hold, the eye under the water and the recentre (the thirty-third-session step)

**Where the objective is.** The 33rd session's A walked the postwar town's lower forks for 24 minutes with only the
objective's text on screen. What the records store for a displayed objective (`objective_probe`, measurement notes
only): each objective holds target entries (QSTA: an alias index of the quest, flag bits, a keyword, and the
target's own conditions after it); an alias is filled by a forced reference, a unique actor's one placed actor, a
location's special reference, another quest's alias, or at run time. The objective displayed after the vault stores
one target, a unique-actor alias whose one placed actor stands at the house, 24,000 to 33,000 units back up the
road from where the person walked; an objective displayed earlier, in the prewar worldspace, stores four targets filled from a
location's references, each with two conditions. `--play-objective-aim` (`play_objective_target_nearest_v1`,
pending; in the preset; a viewer aid that changes no outcome) puts on the status line, when nothing else holds it,
where the objective the run displays last and has not ended points: of its targets whose alias holds a placed
reference now (`fo4_vm::quest::Quests::alias_holds`, read without changing the run: the fill a run set, else the
forced, location or unique-actor reference), whatever their conditions say, the nearest on the ground in the
walker's space (`objective: 2400 units ahead, bear left`, the cue's words); with none there, the nearest load
door of the walker's space that leads straight into a target's space (`objective: door ...`: the teleport place of
the target space's door that leads out to this one, or this interior's own door, `fo4_play::objective::doors_toward`);
else `objective: elsewhere`. The place is the reference's stored one: an actor the run moves is pointed at where
its record stands. The window log names, at each change, the objective, its targets and what each alias holds. The
asked-again cue (`Go back: ...`) now ends with what is left to do there, `- walk in there again`: at the
checkpoint the person had left the house before a stage there ran, and the prewar run displays no objective at all
before the vault (its first is displayed at 1082 s in A).

**Which side the contact is on.** The held cue names where the wall contact the walker reports lies from the view
(`fo4_play::walker::Held::toward`, the reversed horizontal normal of the last blocked tick's contact,
`hud::held_side`): `ahead` within 50 degrees of the camera's heading, `at your left`, `at your right` to 135,
`behind you` past that, after `blocked - ` or after `low obstacle`; never at the land's edge. While the cue lingers
after the key is let go the side is said again each frame from the heading, so a person turning toward the rail
sees it come `ahead`. A viewer aid.

**The eye below the water.** From under the river's surface at 1234.3 s (B) the scene was untinted: the eye stood
77 units under the square's stored 7280, and the surface over it covers only a sliver near the horizon of the
loaded squares, the sky beyond them is behind no water. With `--draw-water` the window keeps each load's water
squares (`GpuScene::water`) and, while the camera stands below the stored height of the square it is in
(`fo4_render::terrain::water_above_eye`), draws one quad over the whole frame in the surface's own colour and
opacity (`gpu::spawn_tint`); the CPU frame takes the same blend (`fo4_render::terrain::tint_below_water`), and a
GPU test checks both. The surface itself stays two-sided. No rule about swimming; walking is unchanged.

**Recentre equals a fresh load.** The window's drawing load and the walking world's build now choose the placed
references about the loaded cell by one function, `fo4_scene::grid::absorb_about` (the cells within the radius,
and with the persistent switch the worldspace's persistent references standing in the loaded squares). A test over
a synthetic row of four exterior cells, with temporary references and references carrying the persistent flag
(one initially disabled), walks a follow grid across the four squares and finds at its end what a fresh load at
the end square holds, drawn and disabled.

**What held the walker at two stops (probed, nothing changed).** At the lower town's road stop (A, from 3827 s to
the end) the walker stood on a car sunk nose-down at the roadside, drawn and solid alike: its collision
mesh reaches 42 units above the terrain there, the step-up had taken the walker onto its rear, and the contacts
holding it (normals up and back, reaching 12 units above the feet) are the car's own sloping body, so the cue's
`low obstacle` was right (`--play-report-walls`; a headless frame from above shows the car where the walker
stands). No join or collision-read defect. At the checkpoint's gate line (A, 601 to 717 s) the walker was held on
one line by the checkpoint's collision marker box (`play_collision_marker_boxes_v1`, until the guard lets the
player through) and by the gate's statics at their stored pose, while `--draw-static-leaves` draws the
gate's leaf turned open (`play_static_leaf_two_pose_v1`): the drawn leaf and its collision disagree there. Making
the leaf's collision follow its drawn pose would be a pending rule of its own; not done. The channel under the
footbridge was not probed.

### The objective's walkable way, what the target waits for, and the holding piece (the thirty-fourth-session step)

**The way over the stored meshes.** The 34th session's A followed round 35's straight bearing from the lower town
forks back to the house street (the distance fell from about 30,000 to 445) and found that, taken literally, it
led toward a drop, across a channel and into town frontage; indoors it sometimes pointed back. What the records
store for walking along both sessions' tracks (`route_census`, an example of `fo4-play`; printed, not versioned):
every sample of the postwar worldspace stood on a stored navigation mesh (the live `NAVM` children of the exterior
cells around it), and the project's search over the meshes of the cells between the walker and the house found a
way from each, 1.07 to 1.6 times the straight line, in about 0.01 s once the cells are read; in the prewar
worldspace and the vault all but three samples (the lift's shaft, two doors off the meshes). `--play-objective-route`
(`play_objective_route_navmesh_v1`, pending; in the preset; a viewer aid that changes no outcome) gives, under the
objective aid, the way to the point the aid aims at (`fo4_play::route`): an interior cell's meshes, or the exterior
cells of every grid square the walker and the point span widened by two squares (five when that finds none), joined
across neighbour words and kind-0 edge links (`fo4_nav::NavGraph`, `nav_path_search_v1`), the walker and the point
put on the nearest triangle (400 and 200 units, 800 and 400 for the point); each corner is moved 64 units off the edge it turns round (at most half that edge): the funnel's corners lie on the meshes' border, where a solid can reach past it. The line keeps the straight distance and
names the way's first corner not yet reached and the way left: `objective: 26070 units - next turn 840 units to the
right (way 31200)`; at the last leg `objective: 390 units ahead (way 390)`; with no way found `(no stored way:
straight line)`. The search runs on a thread of its own over the run's records (`fo4_play::route::Router`, the
build-ahead pattern; one store for every thread since the thirty-sixth-session step), asked again after 256 units of walking or when the aimed point moves; the frame and the run
never wait for it. The window log says each change of answer (`play: objective route at ...`).

**At the target.** At the house street the person stood within 29 units of the search objective's target and the
objective stayed open with no named act. In the data the quest's next stages not done after the highest one done
are set by a counter that six quest aliases' deaths advance (`waits_probe`; the run's `--next-blockers` names the
same wait for the stopped search scene). `--play-objective-waits` (`play_objective_waits_setters_v1`, pending; in the
preset) names, within 512 units of the target, the acts the stage-setter table (`fo4_vm::setters::table_with`)
gives for those stages, followed back through stages set by stages: `objective: here - use ...`, `enter the marked
place 300 units to the left`, `talk to ...`, `defeat ...`, the subject's display name read from the records at run
time; `(not run in this build)` when none of the acts named is one the play mode gives the run (reading, taking,
fights). The table is built once on a thread of its own (about 19 s and 1 GiB at the first need). The 33rd session's
A at the checkpoint had no objective displayed (the prewar run's first is at 1082 s); there the asked-again cue
already pointed at the house the person had left, whose entering the table gives as what sets the waited stage.

**Which piece holds the walker.** The tick's recorded wall contact (`fo4_walk::State::wall`) is now the contact whose
horizontal normal most opposes the tick's wished direction, not the last one the capsule was pushed out of: where
two solids stand close (a rail end and a cone) the side said is that of the piece that holds the walk. The walk is
unchanged (only the held cue and `--play-report-walls` read it). The held cue adds a generic kind word from the
record type of the holding reference's base (`blocked - at your right (a fixed piece)`; `hud::held_kind`; no name
from the data). The asked-again ending `- walk in there again` is said only by the `Go back` cue, which names trigger
volumes whose entering asked about a stage the run has set since; an activation (the crib, the vault's controls)
never asks again in that sense, so the cue cannot appear there.

### The picture through loads, the window's memory, a walkable way and the gate's leaf (the thirty-fifth-session step)

**Loads in the space drawn.** The play clock stood while the window loaded, uploaded and spawned the drawing of each
new grid square (`the window loads it (the run waits)`), and the walker's own walking world was rebuilt in place for
5 to 10 s in town. Now (viewer policy; the run's outcome does not depend on it) a load, upload or spawn of a cell in
the space the window draws leaves the play clock running: the cells drawn before stay in the picture while the
walker walks on, and the new ones replace them when spawned (`gpu::drawing_holds`: the clock stands for the drawing
only while the walker's space is not the space the window last drew the walker's cell in, at the start and after a
door into another space, or while a cell of another space waits for its cast). A scene's meshes upload a batch a
frame within the textures' 64 MiB budget (`gpu::upload_mesh_batch`). The frame log (`--frame-log`) gains the play
clock and why the window stood it. The walker's walking worlds are built from an asset graph kept from one build to
the next (`fo4_play::world::KeptGraph`, `build_kept`; at most 512 MiB): a square's build in town falls from 4.5-6.5 s to
1.2-1.7 s, the same world (a digest of every part compared, `world_build_time`). With `--play-build-ahead` every
square's world is built on the ahead thread (`Ahead::build_waiting` for one not asked), and the thread is asked for
the squares beyond both near edges and the corner (`walker::ahead_squares`); the load doors' cells are found by
comparison (`Store::placement_cell_of`) instead of building a key per placement. Replays are unchanged.

**The window's memory.** The waits' rows (`fo4_play::waits::Rows`: a constant quest and stage with a stage or a
person's act, all the waits' line reads of the stage-setter table) are built by the viewer run again as a process of
its own (`fo4-view --play-waits-rows MANIFEST`, `play::waits_rows_main`): the table and the records and scripts that
build it (about 1.1 GB at its peak) go with that process, the window keeps some 17,500 rows. The VMAD scan the table
reads checks each plugin stable around the whole scan (`Store::raw_each`), not around each record.

**The run's start reads (W2c).** The run's thread took 175 s from its walking world to its first slice on the
two-core machine (11 s on the Mac). On the Mac most of that start was the alias matcher's index of every placed
reference (`fo4_vm::matchfill::MatchIndex::read`), and most of that the plugin file's metadata read twice a record
(`Store::raw`'s stability checks). The index now reads them in a row with each plugin checked once before its
first read and once after (`Store::reads`, `typed::Reads`); a plugin found changed after reads the index again
record by record, as before. Headless: the start's records and new start 7.1 to 7.2 s down to 4.2 to 4.4 s on the
Mac, the outputs the same. Left as they are: the condition state's grid of every exterior cell
(`condstate::Grid`, read once at the start), the voice archive's index, the walking world's own reads.

**Where saving goes (W2d).** Saving took 46 to 73 s on the two-core machine. The window and `play_run` now say its
parts on the error stream (`play: saving: ...`): the run's end from the last key (0.01 s headless on the Mac), the
run's own outputs and its game dropped (3.6 to 4.8 s), the records and archives dropped (0.1 s), the window's report
(0.01 s). Of the outputs, the next blockers' table (`--next-blockers`) is 3.5 s: the VMAD scan of every winning record
(`setters::attachments`, 2.8 to 3.1 s, about half of it inflating compressed records) and the table over it (0.6 s);
the timeline and the rest about 0.1 s. Nothing was cut: the scan reads only the store, not the run, so it could run
before the end or be kept between runs, a change of `fo4-vm`'s outputs path left for its own step. On the two-core
machine the rest of saving was the objective aid's way round (below, The way round's walks bounded).

**The start's voice reads, the rows' process at the end and a ride's ask left behind (W2e).** The run's start read
the bytes of every conventional voice file of the mounted archives (some 157,000 files, 3.4 GB) to keep its seconds,
for the few hundred lines a run plays. It now lists them and reads a file the first time a line needs its seconds
([voice.md](voice.md)); the outputs are the same. Headless on the Mac the voice part fell from 0.95 s to 0.09 s and
the window's records and new start from 4.2 to 4.3 s to 3.4 s. The run's start and saving say their parts on the
error stream (`play: start: part: ...`, `play: saving: part: ...`; measurement only, `Stepper::part`), the window also
the drop of its own driver. Saving on the Mac stays the next blockers' VMAD scan (2.8 to 5.2 s) and table (0.6 s); the
drops are 0.1 s. Scanning in runs on threads was tried and was slower (2.8 s to 3.0 to 7.9 s): every record of a
plugin is read through one locked reader (`FileSource`), and the winners already come in file order. The objective
aid's rows' process (`--play-waits-rows`) is ended when the input ends (`Driver::ended`, `Waiter`'s stop flag; the
viewer polls its own child and ends it by its handle, `play: objective waits: the rows' process stopped after ...`):
in W2d's session Y it was still building its rows (50 s in all) after the input had ended. A ride's draw-ahead ask the walker has since left the
space of (W2d's session X: the way down's ask, made during the seek, sent at the hand-over) is not drawn (`play: draw
ahead: ... is not drawn: the walker has left the space it was asked in`). Replays unchanged. Play-mode policies, no
rule.

**Saving's table from the rows' process, the window's memory and its long frames (W2f).** On the two-core machine
saving spent about 24 of its 29 to 32 s on the next blockers' table, the window's private bytes were 4.5 to 5.2 GB
and the rows' process held 1.2 GB more at the keys (289 MB available). The rows' process (`--play-waits-rows`) now
also writes the setters of constant quest and stage of the table it builds (`fo4_vm::setters::const_setters_text`,
after a `--- setters` line); the window keeps that text (some 4 MiB) and the run's saving reads its table back
(`parse_const_setters`, `Driver::setters_table`, `Stepper::setters_table`) instead of scanning every record's
attached scripts again; the files written are the same (`play: saving: part: the stage-setter table read from the
rows' process`, 0.01 to 0.02 s against 4.0 to 5.2 s headless on the Mac). A table with other switches (story off,
no outer calls) is built at saving as before. The rows' process starts once, 30 s of the run after the keys
(`WAITS_SETTLE_SECONDS`), whether or not the walker is at a target, below normal priority on Windows; the input's
end waits up to 90 s for it to end (`WAITS_END_WAIT_SECONDS`), else stops it and saving builds the table. The play
data thread drops the assets it keeps for the next load (files, models, asset graph: about 0.5 GiB headless) after a
load or a cast, and does not read the window's first cell again for them, while the machine has under 1024 MiB
available (`KEPT_FREE_MIB`, read at most once a minute). From a view's first frame the window asks for both of
Bevy's copies of its drawing to the output, replacing and blended (`gpu::blit_keys`): W2e-Y's fourth frame waited
13.1 s for the blended copy of the HUD's view, asked when the scene's camera came before it and built behind 35
surface pipelines. A kept way is not looked along again for narrow ground while the feet stand at the same place.
Measurement lines: the frame parts' `copies to the output given to N views`, the build-ahead thread's `square ...
built in S s from the kept|an empty graph, N MiB kept after`. Replays unchanged. Viewer policies, no rule.

**The build-ahead thread's order, a world's persistent set read once, the dialogue conditions' kept bases and the
scene camera's wait for its copies (W2g).** In W2f-X the walker waited 22.7 s for a square of the post-war town: the
build-ahead thread was building squares asked before the hand-over that ended their round, one of them twice. A
request of an ended round still queued is now skipped and never built (`Ahead`'s round shared with its thread; `play:
build ahead: ... N builds of ended rounds skipped so far`), and the squares still queued are built in the order the
feet near them now (`Ahead::prefer`); a hand-over of a square asked but not begun says `asked, still queued`. Every
walking world build read the worldspace's whole persistent set three times (the persistent references in the loaded
squares, those within the radius, its load doors), each record with its two stability checks, a large part of the
post-war squares' 8 to 12 s on the two-core machine; the store now reads a world's persistent references once and keeps
them with their stored positions (`Store::world_persistent`, as `kept_cell_grid`), the same references in the same
order. Kept post-war square builds on the Mac: 1.1 to 2.9 s before, 0.5 to 2.2 s after. A dialogue condition's
faction rank and keyword of an actor base read the base's record each time; the run's data host now keeps them per
base (`DataHost::faction_rank_stored`, `base_has_keyword_stored`, as `base_stored`): W2f-Y's slices of the run's
scripts at 547 to 576 s were those reads. The window holds the scene's cameras inactive until the render world has
built both copies to the output it has asked for (`CopiesReady`, at most `COPY_GATE_SECONDS`, `window: a scene
camera held N s for the output copies' pipelines`): W2f-Y's fourth frame still waited 10.7 s for a copy built, on
the one thread Bevy gives pipelines on Windows, after 17 others; frames now go on while it builds. Measurement line:
`play: closing: the window's loop ended N s after the run asked it to close, its world dropped in N s`. The
build-ahead thread is no longer waited for when its owner is dropped. Replays unchanged. Play-mode and viewer
policies, no rule.

**The window's graphics blocks, the waits' rows kept and started when memory allows, and the window's close (W2h).**
On the two-core machine with 8 GB, whose graphics memory is the system's own, the window's private bytes are its
CPU side (2.5 to 3.0 GB in porte3's 54-minute window) plus its graphics memory (1.4 to 2.5 GB, all of it shared, none
dedicated), and of that graphics memory wgpu's Direct3D 12 allocator held 960 to 1600 MiB of blocks for 360 to 860
MiB of resources: it gives a 128 to 256 MiB block back only once it holds nothing. On Windows the window now asks
wgpu for its small blocks (the `MemoryUsage` hint, 8 to 64 MiB; `FO4_VIEW_GPU_BLOCKS=large` restores the default);
nothing is drawn differently. The waits' rows' process (1.0 GiB, about 50 s on that machine; W2g-X had 235 MB
available a minute after the keys with it running) keeps its output beside the viewer under a key of the viewer and
the game files the manifest names (`fo4-view.waits-rows.txt`, `play::rows_inputs`); a later window of the same viewer
and files reads it and starts no process (`play: objective waits: the rows' process's output kept by an earlier
window ... read`), and running `fo4-view --play-waits-rows MANIFEST` once after a build prepares the first window.
Without a kept output the process starts once the machine has 1536 MiB available (`ROWS_FREE_MIB`, read every 15 s on
the waits' thread), after 120 s at most, or at the input's end (`play: objective waits: the rows' process starts
after N s waiting for memory`). `FO4_VIEW_WAITS_ROWS_KEPT=0` keeps and reads nothing. At its close the window leaves
what it would only drop to the process's exit: the run leaves the interpreter, the host and the scripts and its
switches (`fo4_vm::run::Stepper::leave_to_exit`, `fo4_play::Options::leave_to_exit`; the parts say `left to the
process's exit`), the window leaves its walker and aid, and once the run is done the process exits after the frame's
last line, the frame log and the watch flushed and the run's counts said, without clearing the app's world (`play:
closing: the window's process exits N s after the run asked it to close`); W2g-X spent 3.65 s dropping the
interpreter, 2.10 s the walker and 10.63 s clearing the app's world. Every output is written and closed before;
`FO4_VIEW_DROP_AT_CLOSE` drops everything as before. Replays unchanged. Viewer policies, no rule.

**Saving from the kept table, the window paced after the input, and memory read more often (W2i).** Three window
sessions of W2h on the two-core machine spent 33 to 36 s saving: a leg that ended before the waits' rows' process
had started had no stage-setter table and built one. Saving now reads the table from the kept rows' output
(`fo4-view.waits-rows.txt`, the same key of the viewer and the game files; `play::read_kept_rows`) when the rows'
process gave none (`play: saving: part: the stage-setter table read from the kept rows file`); without a kept
output it builds the table as before. On Windows, once the input has ended, the window updates every 100 ms instead
of every frame (`gpu::pace_saving_window`), which leaves the run and the rows' worker the processor. The play data
thread reads the machine's memory for the kept assets every 15 s on Windows (60 s elsewhere; a read there takes
about a second of the thread) and once more after it prepares the first cell, and before a draw ahead it drops the
kept assets the next cell cannot use and only then reads whether both drawings fit. The log says the first key's
arrival at a later start (`--play-from ...: first key after N wall s ready`). On that machine saving took 1.0 to
1.6 s in the three sessions (33.4 to 36.4 s before) and seven replays were the same byte for byte; the window still
went under 1024 MiB available at three points (855 MiB the lowest), which stays open. The kept-table path at saving
has no test of its own yet. Viewer policies, no rule.

**A way a person can walk.** Before the line shows a way, a copy of the walker walks its legs in the walking world
loaded (`Walker::check_way`, over `fo4_walk::controller::Character::walk_toward`), as far as the walking world is
loaded and at most 6000 units, brushing along a wall up to four radii off a leg (`walker::CHECK_SLIDE_RADII`); a
place it is held at (a post, a frontage, a bank too steep) is left out of the next search with the triangles within 96
units of it (`route::Ask::avoid`; the triangles within 64 units of the walker always kept, and the meshes' own way
given when none goes round), a request searched again at most four times and a goal's 16 latest places kept; the
brackets say `checked`, `checked N units ahead` or `held N units ahead`. The `route_walk` example (measurement only)
walks the walker by that alone from a second of a record to a point. Of what the triangles store and the search ignored, the
flag bytes were counted against the cells' water heights (`nav_flag_probe`): byte 16's bit 2 goes with water (8,860
of 8,884 such triangles of the postwar town in cells with a water height, 5,783 more than 64 units below it; 178 of
200,168 triangles with byte 16 at 0), read as water under `play_objective_route_water_flag_v1`
(`--play-objective-route-dry`, in the preset) and weighed 8 times. Kinds 1 and 2 of the edge links, which mostly join
triangles of one mesh 64 units or more apart in height, are not followed (drops and jumps are never offered); the
other flag values (byte 16's 0x01, 0x02, 0x10, byte 17's bit 6, byte 18) are counted and not read. A turn behind the
walker is said `turn back, next turn ...`, a corner past 100 degrees `then sharp left` or `right`, past 150 `then
turn back`; while the walker builds its walking world the way's last words stay with `(updating)`.

**The holding piece and the target.** The held cue's side is said from where the person looks (the view's
heading), `ahead` within 30 degrees of it; a movable static whose collision stands fixed in the walking world is `a
fixed piece` (`Walker::held_fixed`), a piece on a moving part `a moving piece`. At the target the waits' line names
only what stands within 512 units, nearest first, two at most, then what has no place in this space; a subject with
no name is said by its kind (`defeat - nothing to fight here in this build`, `use something`, `talk to someone`).

**The checkpoint gate.** The window draws a leaf static letting the way once the collision marker boxes meeting it
are down (`play_static_leaf_two_pose_v1`), while its own collision stood as stored. Under
`play_static_leaf_collision_follows_drawing_v1` (`--play-static-leaf-collision`, in the preset) the walking world
lists such statics with their placed bounds (`world::Built::leaves`) and the live world takes a leaf's collision out
while the boxes meeting it are all down, back when one stands (`Live::with_leaves`): one state for both.

### The window's memory, the run's stands, room at the corners and the line's words (the thirty-sixth-session step)

**One store for every thread.** The run, the walker's build-ahead thread, the way's search and the window's play data
thread each opened their own records and archive index (about 0.86 GB each with the index, 0.41 GB the search's
store alone). They now take one per manifest from `fo4_plugin::shared` (an `Arc`, read-only; the registry keeps only a
weak handle, so the store and the index are dropped with their last holder and opened again at the next ask). The
counts of `fo4_core::Budget` are atomic and `ReadAt` sources `Send + Sync`, so that a store and an index cross threads
without `unsafe`. The first walking world's build and the run share the opened data in `play_run` and the window.
Viewer and play policy: the run and its outputs are unchanged.

**What is no longer near.** `fo4_scene::Assets::age_kept` starts a round of use of the files and the parsed models
the assets keep and lets go of those the latest rounds did not read, whatever room their caps still have. Each cell
load of the play window is one round, and what the two latest loads read stays (`load::KEPT_LOADS`;
`FO4_VIEW_KEPT_LOADS` for measurement); the walker's kept graph on the build-ahead thread keeps the models of its six
latest builds (`world::KEPT_GRAPH_BUILDS`). A file or model let go is read again from its archive; what a read gives
is unchanged. The window log says what left at each load and what the kept asset graph holds. With the age the caps are lower:
640 MiB of kept files (`load::KEPT_FILES_MAX`, 1 GiB before) and 192 MiB of kept models (`load::KEPT_MODELS_MAX`, 256
MiB before).

**The run's own stands.** A slice of the run's thread that takes more than 0.25 s of wall time is said on the error
stream with where its time went (`play: slow slice at ...`: the walker's phases, waits for arriving commands left
out; the run's scripts and scenes; the window's own status work; measurement only). In the window the status work
read the run's timeline every few seconds while it grew (`fo4_vm::timeline::Recorder::finish`), each time reading
every topic's lines, the string tables, each line's text, each worldspace's cells and each record's editor id again:
the recorder now keeps those reads (they depend only on the records), the same timeline. The objective aid's check
of a new way walked its whole 6000 units in one slice (0.42 s at the prewar street): it walks 1500 units a slice now
(`Walker::check_way_start`, `check_way_more`, `play::ROUTE_CHECK_STEP`), the line saying `checked N units ahead` as it
goes; walked to the same length it is the same check.

**Room at the corners.** Before a way is checked and shown, `Walker::settle_way` moves each corner a walker standing
there would have a steep solid within two radii of (a walker's width) off along the solids' push, in steps of 8 up
to 96 units, to the first clear place, and cuts the stretch after which a way comes back within 96 units of a place
it passed (`walker::cut_loops`). The search weighs a triangle with an open edge 1.25 times (`route::BORDER_WEIGHT`), so
of two ways of about one length the one away from the meshes' border is taken. The check lets the walker's copy
slide one radius off a leg (`walker::CHECK_SLIDE_RADII`, four before): a turn passed only by sliding along a wall is
not shown. `route_walk` says how many units of the shown ways run with a solid within one radius of the walker
(`Walker::crowded_units`), and with `FO4_ROUTE_WALK_UNSETTLED=1` walks the ways as before for a comparison. Viewer
aid, no rule; the run is unchanged.

**The line's words.** A held way says the side to pass the solid that held its check (`held 300 units ahead, pass it
on the right`: the solid stands against the normal of the contact that held the copy, `WayCheck::wall`, passed on the
other side of the way's direction there). The status line wraps to a second line (`hud::STATUS_LINES`) instead of
being cut at the window's width, its top edge where one line's is. The waits' line gives one act, the first the next
stages wait for among those near or with no place in this space; a subject with no name is said by its kind read
from the records at run time (`play::subject_kind`: a reference that stores a primitive is a `marked area`, else its
base's record type: `door`, `activator`, `container`, `furniture`, `terminal`), a door with whether its box stands
(`shut`, `open`); when none of it is near, what the stages wait for in general words and that it is not here
(`objective: here - next: entering a place, not here (none within 512 units)`).

**The hold's side.** The held cue's side is judged against the view's heading when the hold began
(`hud::hold_view`), kept while that hold lasts, not against the view of each frame: a person who turned to look at
the rail that holds them, or strafed on along it, no longer sees it move to `ahead` or `behind`.

### A way out of the yard, the held place said near, a quiet stand-in and the place named (the thirty-seventh-session step)

**The way after a ride.** The way was asked again only when the feet had walked 256 units on the ground from where
it was asked: the 37th A's walker rode the lift up from the foot of its shaft, where no stored mesh lies, and the
line kept `no stored way: straight line` at the top until the person had walked off. The distance is now measured in
three dimensions, after an answer of no way 64 units ask again (`play::route_renew`,
`play::ROUTE_RENEW_AFTER_NONE`), and a walker held 1.5 s 16 units or more from where the way was asked asks it again
from there (`play::ROUTE_RENEW_HELD`), so that the check starts where the person stands.

**The probe's ticks.** The way's check walks a copy of the walker along each leg (`Character::walk_toward_within`)
and refused a leg as too far when the copy was not there after the flat walk's ticks and eight more. A copy that
begins a leg in the air falls before it walks (the walker has no air control), one that steps or slides loses ticks:
on the hillside north of the lift yard the check refused legs the walker walks, the searches round the refused
places led back past the booth, and the fifth search's way, refused 4,318 units on, was shown. A leg now has twice
the flat walk's ticks and 32 more (`controller::WALK_PROBE_LEG_TIMES`, `WALK_PROBE_SLACK_TICKS`); a wall across a
leg still refuses it.

**Which way is shown.** When every search's way is refused, the one whose way left past its held place is shortest
is shown (`walker::best_refused`), not the last searched. A newer answer whose next turn lies more than 90 degrees
from the shown way's next turn, seen from the feet, is not taken while a copy of the walker walks the leg to the
shown next turn (`Walker::keeps_leg`): a person half way along a leg is not sent back while it is open.

**The gap in the fence.** The person left the yard by a gap in its fence and down the slope east of it. The stored
meshes hold the walk through the gap but not the slope below it: the walker dropped about 290 units over 230 on the
ground between an open edge of the upper mesh and an open edge of the lower one, where no stored triangle lies
(`mesh_join_probe` along the track), and the meshes' own way between the two ends is 9,221 units. The search keeps
to the stored meshes (`play_objective_route_navmesh_v1`); nothing joins them there.

**The held place said near.** `held N units ahead` is said only within 600 units along the way
(`play::HOLD_SAID_WITHIN`), counted from the feet as they move (`route::along`), and with a side only where a copy
of the walker, set down a radius back from the held place, walks round it: a step of 48, 96 or 160 units to one side,
then on along the leg past it (`Walker::room_beside`, `walker::Room`; the side the contact's normal suggests tried
first); where neither side passes, `turn back`.

**The person's walk.** `route_walk` with `FO4_ROUTE_WALK_PERSON=1` follows the line as a person does: half a second
after reading it, it faces the next turn the line names within 20 degrees, walks the distance it gives to within 60
units (or until held a second, or until the line names another turn), stops and reads again; held twice in a row it
steps aside 80 units to the side a walk round the place finds room on, else back; the way is asked again as the
window asks it. It writes each hold met. `FO4_ROUTE_WALK_ROUND38=1` makes round 38's choices of the way shown.

**The stand-in.** An actor the build cannot draw stood as a magenta box 40 units wide with a yellow roof
(`fo4_render::timeline::MarkerStyle::LOUD`): the home marker's actor, whose base and race name no skin, filled the
view as a plain magenta face to a person 52 units away. With `--timeline-quiet-markers` (in the preset) it is a
slim slate-grey post 12 units wide with a pale cap (`MarkerStyle::QUIET`). Presentation; the actor is still not drawn.

**A load's peak.** Replayed in the window, the 37th A's record rose to a footprint peak of 5.51 GB (the session's own
5,494 MB) at town loads, each about 1 GB above the footprint before it. A play load's scene is mostly its textures
(287 to 426 MiB of stored blocks against 11 to 28 MiB of meshes, `play: load bytes`), uploaded while the drawn cell's
stay drawn, and two neighbouring cells share most of them. The play data thread now keys each texture of a load by
its content (`stream::texture_key`, as the streaming grid does) and the window's upload takes the GPU image of a
texture uploaded with the same key that is still alive (`gpu::DrawnImages`) instead of uploading it again (over the
same replay 7,708 of 9,667 textures, 9.4 GiB of uploads, were taken); a mesh nothing reads again after the spawn
(a skinned platform's and the kept terrain's are, and every mesh where a clip plays) moves into its upload instead
of being copied. The peak fell to 5.11 GB; what remains at a load is the data thread's own work (the heap rises 0.3
to 0.6 GB while it reads and builds a cell, beside the kept files, models and asset graph), highest where two loads
follow within two seconds. Viewer policy; what is drawn is unchanged.

**The place named.** When none of what the next stages wait for stands near, the waits' line names the nearest
subject with a place in this space by its name or kind with its distance and side (`objective: here - next: enter
the marked area, 1450 units to the left`), and only without one says what it waits for in general words.

### The target whose stage window holds, the way's holds at the feet, the step on the lift, the stand-in named and a later start (the thirty-eighth-session step)

**Which target.** The evacuation's displayed objective has four targets placed along the road, each stored with two
stage-done conditions (CTDA function 59 after its QSTA) that open it after one stage and close it after a later one.
`play_objective_target_nearest_v1` alone pointed at the nearest whatever its conditions: on the approach to the first
bridge and again on the checkpoint hill the 38th sessions' line said `here` at a target whose window had passed, then,
500 units on, `turn back` toward it. Under `play_objective_target_conditions_v1` (`--play-objective-target-conditions`,
pending, in the preset) a target counts only while its list is not false for the run's quest state
(`fo4_play::objective::target_lists`, `target_holds`: whether a quest runs, its current stage, whether a stage is
done; anything else undetermined and counted), all of them when none holds (`objective::shown_targets`).

**Holds at the feet and detours.** The way's check refused the trail before the bridge where its copy slid off a post
33 units from the feet; the searches round it kept the walker's own triangles, so each met the place again, and the
refused places, kept across requests, led to a way of 19,582 units back round the hills, shown as `turn back` while a
way of about 4,500 reached the checkpoint. Now a slide within 64 units of the feet is said as a hold and not
searched round (a block there, a barricade, still is) (`play::search_round`, `ROUTE_REFUSED_AT_FEET`), each request searches round its own refused places
only, and a way found round them more than twice as long as the shortest refused one is not shown: that one is, its
hold said (`play::detour_instead`, `ROUTE_DETOUR_MOST`). Viewer policy.

**The side that rejoins.** A side of a held place counts only where the walk round it comes back onto the way past
the hold (`Walker::room_beside`, `walker::point_along`): the 38th session's `pass it on the right` led beside the hold
but not back to the deck.

**The step on the lift.** On the first lift's disk the objective had completed and the quest's next stage is set by
its own script's distance event (a setter on `ondistancelessthan`; the stage-setter table names no act for it), so the
line was blank for 28 minutes while the person stood about 460 units short of where the run registered them. Under
`play_objective_distance_registration_v1` (`--play-objective-distance`, pending, in the preset), with no objective to
point at, the latest distance registration of the run between the player and a placed reference of the walker's space,
not raised yet, is said as `objective: step N units <side>` toward the reference, N the distance in three dimensions
less the threshold, rounded up, said down to one unit (`fo4_play::step`, `play::step_line`).

**What the go-back cue sends into.** The asked-again cue says the place it sends the walker into as the waits' line
does: `Go back into the marked area: 134 units behind you` (`play::cue_into`); in the 38th B's house the person read
`Go back: 134 units behind you` without knowing for what. The cue still goes straight where no trail leads back.

**The stand-in named.** With `--timeline-quiet-markers` the stand-in post faced within 400 units and 30 degrees is
named in the prompt's place when nothing usable is in reach: its display name read from the records at run time
through its base, `(stand-in: no model drawn)` after it (`timeline::CastScene::standins`, `hud::standin_near`).
Presentation.

**A later start.** `--play-keys-after FILE` with `--play-keys` and `--play-from SECONDS`: the walker takes the
recorded input's commands up to that second first, the run going there unpaced as `--play-from` does for a scripted
input, then the person's keys; the window looks where the record last faced (`play::after_events`,
`play::after_look`) and `--play-record` keeps both, so the session replays whole.

### Refused legs kept, the shown way kept, holds said until passed, a later start behind a curtain, a person shape (the thirty-ninth-session step)

**Refused legs kept for the session.** Read along the 39th B's own path from the house door (`route_walk` with
`FO4_ROUTE_WALK_RECORD=1`), every request near the fenced back yard was refused at the same five places (fixed
pieces and a shrub, one a slide) and searched round them again, because each request searched
round its own refused places only (the fortieth round's choice): the line came back to the same refused legs, the
person went in and back. Now a place the way's check refuses is kept for the session in its space
(`fo4_play::route::Refused`, at most 48 a space, the oldest first out) and every later request leaves it out
(`play::with_session`), unless the reference that held the check is an actor or a door, which move or open
(`route::refused_kept`); a slide at the feet is still said, not searched round, and not kept. When no way is left
round every place, the search goes round the newer half of them, then the newer quarter and so on, and only then
takes the meshes' own way (`route::way_weighed`; the first headless walk with kept places, round them all or none,
was shown the same refused way five times a request past the yard). The holds within 128 units of where they began add
up over the person's steps back (`route::HeldTally`), so a person who pushes a second at a time against a hold has the way asked
again from there as after one long hold. Viewer policy.

**No `turn back` at a hold.** A hold with no side found by the walk round it is said alone, `held N units ahead`,
never `turn back` while the way is checked up to it (the 39th B's open checkpoint gate, `held 282 units ahead, turn
back` with the objective 316 units ahead).

**The shown way kept; short legs folded.** A newer answer asked only because the walker walked on (256 units) does not
replace the shown way while the feet stay within 96 units of it and the newer way is not shorter by more than 128
units (`route::keeps_shown`): the 39th F's person turned as `343 units to the left` said, walked on, and the way
asked again from there named another corner, `341 units to the right`. It stays too over a request whose ways the
check all refused, while the feet are on it and a step of its own check (1500 units) passes again from the feet
(`route::keeps_shown_over`; kept without that check it led two door walks into a pocket past the back yard; in the headless walk back from the fork the
best refused way replaced a shown way that walked and named another side). Not when the shown way's check was refused
or the walker is held. The next turn folds a corner whose leg on is shorter than 128 units into the next one while each
folded corner lies within 64 units of the straight line from the feet (`route::next_turn`, `FOLD_LEG`, `FOLD_OFF`);
the way's check starts from the turn so named. Viewer policy.

**A held place said until passed.** A hold said is kept (`route::HoldSaid`) and said again on a newer way whose check
passes it, its units counted along that way, while the way runs within 96 units of it and its place lies ahead of the
feet (`route::ahead_along`, `play::hold_kept`); it goes once the feet pass it.

**A later start.** Until the window stands ready at `--play-from`'s second it draws an opaque curtain and only
`preparing: S of T s` on the status line and in the title (`hud::Slot::Curtain`, `play::FromStage`); there the clock
is held until the person's first key (a look alone is not one), with `ready - press any key` (`play::from_released`,
`play::has_key`); a recorded input (`--play-input`) waits for nothing. While the run goes to the second, the cast's
timeline, the crosshair's aim and the objective aid, which only the window reads, are not computed; the run's outputs
are the same. The seek's costs on the run's thread are said once at the second (`play::SeekCost`).

**The lower end of the first lift ride (not settled).** In window replays of the 39th B the frame about half a second
after the change of space shows the disk's underside over the eye (feet about 1284, eye 1404). Raising the eye over
the platform parts' boxes as the run publishes them changed it by 4 units at most there (tried and taken back): what
places the drawn disk above the eye in that frame is not found yet.

**A person shape for the stand-in.** With `--timeline-quiet-markers` the stand-in is a slate-grey person shape of our
own boxes (legs apart, trunk, arms, shoulders, neck, a pale head; 124 units tall), scaled by the placement's stored
scale and turned by its stored rotation (`fo4_render::timeline::figure_boxes`, `append_markers_placed`).
Presentation: no model or texture of the game's.

### The aid back after a later start, a shut door said as a door, a stand-in that reads from the side (the fortieth-session step)

**The aid after a later start.** The window's own reading of the run (the cast's timeline, the crosshair's aim and
E prompt, the objective aid) waits while a later start goes to its second. Until the forty-second round the wait was
judged by the run's own second, which moves only at the run's events: where the person stood or walked with nothing
due, it stayed at its last event just short of the start (3205.904 of 3206 s at the fork), so after the hand-over the
objective line, the E prompt and the cast never came back (the 40th F and L sessions). The wait is now judged by the
input's clock, the end of the last slice handed to the run (`play::seek_waits`, `play::cue_clock`), and ends up to
half a second short of the second (`play::SEEK_SHORT`: the walker's last slice before the second may end short of it
and then waits for the person's first key); the second the aid starts is said once in the window's log. Viewer
policy; the run's outputs are the same.

**A hold at a shut door.** A hold of the shown way's check whose holder is a door record that the held doors'
reading holds shut is said `a door N units ahead, open it`, without a side (`play::hold_is_door`,
`play::route_line_door`): read along the 40th B's path, the line said `held 420 units ahead` at the shut front door,
the way out, and the person went to the back of the kitchen, where a static model with no door record stands. Viewer
policy; a door that cannot be opened now is not told apart (no lock is read).

**The stand-in from the side.** The quiet stand-in's shins stand apart front to back, its arms swing one forward
and one back clear of the trunk, and arms and legs are drawn darker than the trunk (a third texel;
`fo4_render::timeline::FigurePart`, `FIGURE_LIMB_SHADE`), so a side view reads as a person, not a slab.
Presentation: our own boxes, nothing measured.

### The roads, fewer turns, one instruction at a hold, the way round a wall and the door with no objective (the forty-first-session step)

**The roads.** The 41st F followed the next-turn line from the lower-town fork for about twelve minutes of run time
and ended on a wooded slope, the line naming corners through brush that filled the view and bearing left and right by
turns; round 42's headless walks took the same diagonal. The stored triangles under the lower town's streets carry
byte 16 0x02 and those of the slope 0x00, and a map of byte 16 there (`nav_point_probe ... map`) shows 0x02 in narrow
continuous bands that join the streets, the road up the hill and the residential streets. Under
`play_objective_route_road_flag_v1` (`--play-objective-route-roads`, in the preset) the search counts entering a
triangle without that bit twice a road triangle (`route::ROAD_BIT`, `route::OFF_ROAD_WEIGHT`,
`route::way_weighed_roads`), so a way along the roads up to twice as long as one across open ground is taken. The
weights stay at least 1, so the search stays exact. Interiors, all 0x00 here, keep their ways (a uniform weight).

**Fewer turns.** The line names the turns of the way simplified within `route::FOLD_OFF` (`route::turns`: a stretch
whose corners all lie within 64 units of the straight line between two kept corners is that line), not every corner;
the kept corners are the way's own, so they do not move as the walker walks along one way. A turn within
`route::TURN_REACHED` (128 units) of the feet counts as reached and the line names the next. The way left (`way N`) is
still counted along the way itself. Viewer policy.

**One instruction at a hold.** A hold said (`held N units ahead`, its side, or a door to open) that comes no later along
the way than the next turn takes the turn's place in the line (`route::hold_comes_first`, `play::route_line_door`):
`objective: D units - held N units ahead, pass it on the left (way W)`; a turn before the hold is said alone and the
hold once the turn is passed, counting down. The 41st F read the hold's side and a turn to the other side together,
followed the turn and never saw the hold count down. Viewer policy.

**The place held at the feet.** Of the triangles about the walker's place on the meshes (`route::START_KEPT`), those
whose centre lies toward a place refused within that distance of the feet are left out with it; the walker's own
triangle is always kept. Round 41's pocket past the lift yard: every way asked there left through those triangles and
the held place. Viewer policy.

**The way round a wall.** The held cue (`blocked - ahead (a fixed piece)`) is followed, when the objective aid has a
way, by the way's next instruction: `- go round: next turn N units to the left` (`hud::blocked_with_way`). The 41st B
stood at the house's wall told why it stood, not where to go. Viewer policy.

**No objective displayed.** The run displays no objective in the opening's house before its 789th second; at 517.3 s
the 41st B stood before the shut front door the house's quest waited on with no line at all (round 42's door words come
with a way, and no way was asked). Under `play_objective_waits_latest_stage_v1` (`--play-objective-waits-latest`, in
the preset), with no objective displayed the line names what the next stages of the quest whose stage the run set last
wait for, as at a target: `no objective shown - next: use NAME 209 units ahead` (`waits::latest_stage_quest`,
`play::latest_line`); a distance registration the run waits for is said before it, and nothing when the records name
no act.

**The seek.** A profile of the 41st F's headless replay (`sample`, round 43) found nine tenths of the run's own thread
in the callers' gates (`--action-after`): each slice asked for the quests of the same editor IDs, and each ask read
every quest record. The quest an editor ID names is now found once a run and kept in the run's quest table
(`Quests::editor_ids`); the run's outputs are unchanged.

### A side at every hold, the opening walked through, the door before a scene's line, the seek's loads and the hands and feet (the forty-second-session step)

**The opening walked through.** The 42nd L read `held 78 units ahead` with no side at the lift yard's torn fence opening.
Two things together: the way's check had refused the leg through the opening because its straight walk
(`walk_toward_within`, fixed heading) slid off the post at the opening's edge by more than a radius
(`CHECK_SLIDE_RADII`), and the line then counted that place along the way from feet that had already passed it,
counting back (`route::along`). A leg refused for a slide is now walked again by a copy steered toward the leg's end at
each tick, as a person steers: it passed when the copy got there within 3
radii of the line and no more than its height below the lower end (taken back in the forty-third-session step: the
steered pass let ways through narrow gaps the straight walk slides off). A hold the feet have passed along the way is
not said (`route::hold_ahead`, `HOLD_PASSED_SLACK` 16 units). Viewer policy.

**A side at every hold.** The walk round a hold (`Walker::room_beside`) also begins `ROOM_BACK` (96) units before the
place, no farther back than the feet (`room_plans_back`: the post beside the fence left no room for a step aside taken
against it), steps aside up to 320 units (`ROOM_ASIDE`), and a copy steered past the place gives the side it slid by
(`room_by_slide`). Where no walk passes, the side whose walks got farther past the place was said as one to try
(`try passing it on the right`), else the side the contact's normal suggests (`play::room_first`); the forty-third-session
step replaced the side to try by the walker's own test from its feet (`Walker::go_round`). The 42nd L stood at a creek bank reading `held 264 units ahead` with no side and
passed it by a wider step to the side whose walks get farther. Viewer policy.

**Where the hold lies.** A hold says where it lies from the person's facing, `ahead` within the straight-on and
bear-left or bear-right cones, else `to the left`, `to the right` or `behind you` (`play::hold_where`): the 42nd F stood
held in a corner of a house's siding and a tree reading `held 121 units ahead` while the place lay behind its left
shoulder (its record: the walker held from 3769.7 s, facing about 119 degrees, the held place bearing about 236
degrees), and pressed W into the corner, which moved nothing. The distance counts the feet's distance off the way, as
`route::along` does. Viewer policy.

**The door before a scene's line.** The 42nd B stood back from the shut front door at 153.0 s reading `no objective
shown - next: talk to someone`. The latest quest then waited on three stages: the first set by a line beginning whose
topic a scene action names, the other two by that scene's phases; the next stage after them is set by using the door.
Under `play_objective_waits_scene_lines_v1` (`--play-objective-waits-scene-lines`, in the preset) such a line is no act
of the person's (`waits::scene_lines`, kept in the rows as a talk on `Subject::Scene`), the stages read go on up to six
(`waits::NEXT_STAGES_SCENE`) and the line names the acts of the first three that wait on an act
(`waits::first_stages_with_acts`): `no objective shown - next: use NAME 214 units ahead, bear right` at the same second
of the same record.

**The jogs, not cut.** Cutting a corner within 96 units of the straight line between its neighbours where the
walker's copy walks that line was tried and taken back: from the fork the headless walks' left and right flips within
300 units walked fell (8, 10, 11 against round 43's 13, 11, 11), from the lift yard the walks were held more along the
cut lines and took 72 to 136 s against 71 to 104 s.

**The seek loads no cell.** While a later start's seek is short of its second the window loads no cell
(`PlayRun::seek_skips_loads`, `play::seek_short`); once there it loads the walker's own cell before the clock is handed
over, as before. The window had loaded the drawing of every space the seek passed through. Viewer policy.

**Hands and feet.** The quiet stand-in (`fo4_render::timeline::figure_boxes`) has hands and feet as boxes of their own
in the darkest shade (`FigurePart::End`, `FIGURE_END_SHADE`), the feet pointing forward past the shins and the hands
below the arms' ends, the stride and the arms' swing wider: the 42nd session's oblique view merged the near arm with
the trunk and read the legs and feet as one. Presentation only.

### Travel back to round 43's, a side the walker passes, water to cross (the forty-third-session step)

**What made travel worse.** The 43rd F's record read headless along the person's own path (`route_walk` with
`FO4_ROUTE_WALK_RECORD=1`) gives the person's lines at the same seconds (`turn back, next turn 1100 units behind` at the
hand-over, `next turn 500 units ahead, bear right` at the low piece, `turn back, next turn 500 units behind` in the
branches) with both round 43's and round 44's builds, except by the wooden bridge: round 44's says `turn back, next
turn 600 units behind` at 3732 s and `turn back, next turn 300 units behind` at 3779 s, as the person read them, where
round 43's says `next turn 600 units left` and `next turn 900 units left`. Round 44's way check passed a leg its
straight walk slid off when a copy steered toward the leg's end got through (commit `a710bda`), so the gap was
neither refused nor kept as refused for the session, and the later searches there went through it, with the next turn
behind. The steered pass is taken back: a leg the straight walk slides off by more than `CHECK_SLIDE_RADII` stays
refused at the slide (`Walker::check_way_more`), and the record's lines there are round 43's again. Along the 43rd L's
path the lines of both builds are the same up to the creek. Viewer policy.

**A side the walker passes.** A hold no walk round passes is no longer said with a side to try: the walker's own
collision test (`Walker::go_round`) from its feet facing the place (from a radius before the place along the way's leg
when the feet stand farther than `GO_ROUND_ON` from it) steps a copy `GO_ROUND_ASIDE` (48, 96, 160, 240) units to one
side, walks it `GO_ROUND_ON` (160) units on past the feet's line across the facing and back onto the way, from the feet
and then from `GO_ROUND_BACK` (64, 128, 192) units back along the facing; the nearest step that passes gives the side
(`pass it on the left`), one found only after backing off says the distance first (`back off 60 units, then pass it
on the left`), and where none passes, or no straight step back is open, `back off 200 units` (`Room::Back`,
`Room::words`). The 43rd L read `held 34 units to the right, try passing it on the right` at a creek and moved
sideways only; the same record in the window now reads `held 34 units to the right, back off 200 units` there
(the person backed out and found another bank). Viewer policy.

**The way round a hold of the walker.** The held cue (`blocked ...`) took its `go round:` from the way's next
instruction: the 43rd F, held at a low piece, read `go round: next turn 451 units ahead, bear right`, bore right with W
down 1.88 s without moving, then read the same hold with `477 units to the left`; left cleared it. Once the walker has
been held `HELD_SECONDS`, the play thread runs the same test from the feet facing the person's heading
(`play::go_round_kept`) and the cue says it first: `blocked - low obstacle ahead (a fixed piece) - go round on the left,
then next turn ...` (`hud::blocked_with_way`; the way's words alone when they are already that hold). The 43rd F's
record in the window now reads `go round on the left` from 3392 to 3412 s at the low piece. The words stay while the feet stay within `GO_ROUND_KEEP` (96) units of
where they were found; they are found again, the other side first, only after a new hold that comes once the person
went `GO_ROUND_TRIED` (16) units or more toward the side said. Viewer policy.

**Water to cross.** The way keeps where its corridor crosses triangles that read as water (`Way::crossings`: each run
of such triangles from the crossed edge's middle where the way enters it to where it leaves it), and the line says the
first one before the next turn and within `CROSSING_SAID_WITHIN` (1000) units along the way first: `cross the water 400
units ahead, then next turn ...`, `cross the water here, then ...` (`route::crossing_ahead`, `play::crossing_words`).
The 43rd L at the creek read `next turn 627 units ahead` and could not tell where to cross. No object is named. Viewer
policy.

**The side flips sampled in F.** The record read names the turn's place at each change (`turn:` rows). Of the nine
flips the person sampled, one is the same turn read to its other side (3305.5 to 3326.2 s: the person bore left past it
and stood 186 units from it, beyond `TURN_REACHED`); two are a turn reached and the next named (3248.8, 3326.2 s); the
other six are turns renamed by a newer way before they were reached (the way asked again every 256 units or at a hold
along a bending road). Not changed.

### A sloppy person, the way kept, which way a turn goes, a slide as a hold, narrow ground and a way out (the forty-fourth-session step)

**The sloppy person.** The objective aid's words live in `fo4_play::words` (moved from the viewer, which re-exports
them), so that `route_walk`'s person reads the line the window shows. `FO4_ROUTE_WALK_SLOPPY=1` is a person that sees
only that text (the held cue with the way round when held, else the aid's line): it reads the line again every 2 to 4
s (seeded), turns with the arrow keys in look steps of 15 degrees at their 90 a second, now and then a step off, walks
with the forward key in presses of 0.5 to 6 s with short pauses, walks a turn's distance over by 0 to 100 % (drawn for
each instruction it starts), and obeys the words literally (`words::reading`: `bear` 30 degrees, `to the left` 90,
`sharp` 120, `turn back` 180, the `then` turn after the walk, `go round on the left` a step aside and back, `back off
N units` the back key, `way out: ...` that turn and a few steps); it never sees the way. Seeds 1 to 10 from the fork
(3206 s) and the lift (1766 s), 720 s each, on round 45's line: 9 of 10 arrive (median 265.2 s; `turn back` read 54
times, 38 side flips) from the fork, 8 of 10 (126.5 s; 27, 18) from the lift; with this step's: 10 of 10 (225.6 s; 31,
18) and 7 of 10 (135.4 s; 242, 217 of them one walk standing wedged; 23). The person does not reproduce the 44th F's
13 minutes in the lower town: the 44th F's record holds 16 presses of the forward key in 798 s (48.6 s in all, median
3.05 s) and an action every 10 s or more (median gap 10.4 s, upper quartile 39.4 s), where the walk to the street
needs about 150 s of the key; the sloppy person reads and acts every 2 to 4 s. Measurement only.

**Why the way swung behind a person who obeyed it.** Along the 44th F's path (its record read headless, the
window's own words beside the way's searches) the shown way gave way to a newer answer 21 times in 800 s, with the feet
96 to 1725 units off it (19 within 400) and the newer way as long or longer in 14: the shown way was kept only while
the feet stood within `KEEP_OFF_WAY` (96) of it. At 3341.9 s the person, 110 units off it after 900 units of W,
read `next turn 467 units ahead` turn into `970 units to the left`, and two turns later `turn back`. The shown way now
also stays while the feet stand up to `KEEP_OFF_WAY_FAR` (400) units off it, when the newer way is not shorter by more
than `KEEP_SHORTER` (128) than its rest from the feet and a copy of the walker walks that rest from the feet
(`route::keeps_shown_far`, `route::rest_from`; the window and `route_walk`). The overshoot of a turn does not by
itself bring `turn back`: the way's nearest leg past a corner is the one after it. Viewer policy.

**Which way a turn goes.** A corner the way turns at by more than `TURN_SAID` (45) degrees is said after its
distance (`next turn 600 units ahead, then turn left`; sharp turns and `turn back` as before): a person reading every
few seconds reaches a turn between two reads (the 44th F walked 6.7 s past a 515-unit turn). A `NOW` at the turn was
not made: turning before the corner walks into what the way goes round. Viewer policy.

**A slide is a hold.** The walker keeps a slide (`walker::Slide`, `next_slide`): the seconds a direction key was held
on blocked ticks and the units gained along the keys' direction on them, over presses (letting go does not end it),
while the feet stay within `SLIDE_REACH` (64) of where it began; a tick that gains half of what the keys walk ends it,
and so do `SLIDE_FORGET` (10) seconds with no blocked tick. Once `SLIDE_SECONDS` (0.5) were keyed with a gain of at most
`SLIDE_GAIN` (a quarter) of what the keys walk, it is a hold, through the slide's unblocked ticks too, and the held cue
and the way round follow. The 44th B pressed W three times for 0.7 s into the outside wall at a slant and slid about 33
units; each press's own hold ended once the feet slid `HELD_PROGRESS` across. Read headless along B's record, the
line at the second and third contacts now says `blocked - ahead - back off 130 units, then on the right, then turn back,
...` for the 8 s the cue lingers (round 45: `turn back, next turn 651 units behind you, then sharp right` throughout).
Viewer aid.

**Narrow ground.** Once a way is shown, and again each time it stays, the walker looks along its first 6000 units for
stretches where the walkable ground is narrow with a drop on both sides (`Walker::narrows`: every `NARROW_STEP` (32)
units the ground under the way and, `NARROW_SIDE` (128) units to either side across it, the highest surface below
`NARROW_SIDE_FROM` (16) units above that ground; both sides none or more than `NARROW_DROP` (96) units lower; a run of at
least `NARROW_MIN` (64) units). The line says the first before the next turn and within `CROSSING_SAID_WITHIN` as it
says water: `narrow crossing 300 units ahead, bear right, then next turn ...` (`route::narrow_ahead`,
`words::crossing_words`). Along the 44th L's path the footbridge past the creek is such a stretch (the deck about 190
units long with 124 to 141 units of drop at 128 units either side), on the leg after the turn the person read as
`next turn 167 units to the left`; the person left the way there, so the words were not reached on that path. No
object is named. Viewer policy.

**A way out.** `Walker::go_round` said `back off 200 units` where not even a step back of 64 units walked, and kept
saying it: the sloppy person backed into a low piece and stood there. With no side from any distance and no step back,
the smallest turn from the facing (`GO_ROUND_OUT`: 45, 90, 135 degrees, the preferred side first) after which a straight
walk of `GO_ROUND_ON` gets out is said, `way out: to the left` (`GoRound::turn`); a back-off says the farthest step back
that walked (`back off 60 units`). A new hold whose contact lies within about 45 degrees of the side said (or of the
way out, or of straight back for a back-off) counts that side as tried (`words::GO_ROUND_MET`), and the other is
looked for: the sloppy person read `blocked - at your left - go round on the left` and stood against the left. In a
way's hold words a way out is said as a back-off, as before. Viewer aid.

### The way round said from the facing, a back-off the keys walk, a way ahead, lining up and a cue that stays (the forty-fifth-session step)

**What the keys walk.** The sloppy person's three stalls from the lift (round 46: 7 of 10 arrive) were one cause in two
shapes. The way round a hold was found once, from the facing the hold began with, and its words kept: the walker held
facing 315 degrees was told `go round on the left` (toward 45 degrees); it then turned to 210 as the line before had
said and read `blocked - at your left - go round on the left`, turned left into the wall and stood there for the rest of
its walk (the walker's own probe passing on the left of 315 and the person walking left of 210). The kept move is now a
direction on the ground and is said from the facing it is read with (`words::kept_words`): its own words while the
facing stays within `GO_ROUND_FACING` (45) degrees of the one it was found from, else a side that now lies 60 to 120
degrees off as that side, a back-off that still lies behind as the back-off, anything else as the way out in its
direction (`words::way_out_words`: `way out: ahead`, `bear left`, `to the left`, `sharp left`, `turn back`). And every
answer of `Walker::go_round_with` is one the walker's own keys walk (`Walker::keys_walk`, `keys_walk_from`: a copy of
the walker as it stands, its state, its tick and speed, the keys held as the person holds them): the back key as far
as the back-off says, the step to the side, then on, at least `GO_ROUND_KEYS` (three quarters) of each leg; the copy
set down at rest on the ground at the feet, which round 46 alone asked, walked where the walker could not. A way out
by turning is also said in a way's hold words (`Room::Out`, `held 0 units ahead, way out: to the left`), not as a
back-off of 200 units the keys may not walk. Viewer aid.

**A back-off the person can finish.** The 45th B read `back off 200 units` at 578.3 s, moved 21 units and read
`blocked - behind you ... back off 200 units` at 594.9 s: with nothing else walking, round 46 said the longest back-off
tried whatever the back key walked. The back key is now swept first from the feet, up to `GO_ROUND_BACK_MOST` (200)
units; only distances it walks are tried for a side, and a back-off said alone is that distance rounded down to tens,
at least `GO_ROUND_BACK_LEAST` (60); below that, the way out at once. A walker held from behind (its hold's contact
more than `GO_ROUND_BEHIND` (120) degrees off its facing) is never told to back off, and a hold met within
`BACKED_NEAR` (96) units of where a back-off was said and walked (the feet went `GO_ROUND_TRIED` units back along it),
within `BACKED_SECONDS` (60), asks for none (`words::GoRoundState`): the sloppy person from the lift backed off as said, walked the way's words into the same hold
and was told to back off again for the rest of its walk. The way round is also found again whenever the walker is held
`GO_ROUND_TRIED` (16) units or more from where it was found (a slide along a wall is one hold whose second does not
change), and a back-off said alone is found again when the feet moved that far on, not backward, while the held cue
lingers: read headless along the 45th B's record, the back-off was found as the slide began and the feet slid 43 units
on in a hold of less than half a second before the person backed off; the line there now says `way out: sharp left`
(the back key walks 20 units from there) where it said `back off 200 units`. With nothing the keys walk 60 units in any direction tried, nothing is said (the way's
words stand). Viewer aid.

**A way ahead (in the library, not used by the window).** A request may carry a point straight ahead of the facing
that a copy of the walker walks to (`route::Ask::ahead`, `Walker::ahead_point`: 256 units, else 128); where the way
found from the feet begins with `turn back` (its next turn more than `TURN_BACK_CONE` (135) degrees off the facing,
`route::turns_back`), the way through that point is taken instead when it does not turn back itself past it and costs
no more than `route::ahead_margin` over the other (a quarter of it, at least 400 and at most 1500 units;
`route::way_ahead`), twice the other within `RETURN_QUIET` (20) seconds of an obeyed return (`Ask::after_return`; a
`turn back` the facing then turns more than `RETURN_TURNED` (120) degrees from, `route::Returns`, whose `replan` asks
again as soon as the shown way would say `turn back`). The window and `route_walk` used both for a while this round:
from the fork the sloppy person's ten walks arrived with a median of 254.8 s against round 46's 225.6 s (the round
allows a tenth more), and without them 213.3 s; they ask neither now. What stays is that a shown way that begins behind
the facing gives way to a newer answer that does not (`play::facing_point`). The 45th F's later start opened with
`turn back, next turn 1016 units behind you` because the aimed point lay straight behind the record's look; read
headless along the F record, the line still opens so, and at 3876 to 3879 s still says `turn back` as the person walks
on toward the bridge. Turning the view toward the way at a later start's hand-over was tried too and taken out: with it
one of the ten walks from the fork took another path into a spot where the walker's keys walk nothing in any of eight
directions, and stood there. Viewer policy.

**Lining up with a narrow crossing.** Each narrow stretch's half width at its entry is measured across the way
(`Walker::narrow_half_width`, `narrow_halves`: out to `NARROW_SIDE` in steps of `NARROW_WIDTH_STEP` (8), where the
ground stays within `NARROW_DROP` of the ground under the way; `route::Way::narrow_half`). While a narrow stretch is
the next piece of the way within `route::LINE_UP_WITHIN` (400) units and the feet stand off the line through its entry
along the way by more than that half width, the crossing's words say how far to which side (`route::line_up`,
`words::line_up_words`: `narrow crossing 300 units ahead, line up 100 units to the left, then ...`; the side from the
facing). The 45th L read `next turn 1648 units ahead` at 2071.9 s with the deck left of the crosshair and was told to
line up only at the lip. Viewer policy.

**A cue that stays.** The held cue, with its block clause and way round, lingers after the hold ends for
`HELD_LINGER` (8) seconds while the feet stay within `HELD_LINGER_ACROSS`, now 60 units (8 before): the 45th
session's person read two block clauses in the small view and found them gone or changed by the full picture, after a
short step. Viewer aid.

### The way over the deck, a fall said before it is walked, the opening faced about, one piece at a hold and the crossing past the turn (the forty-sixth-session step)

**Why the way left the deck's approach.** Read headless along the 46th F's record (`FO4_ROUTE_WALK_RECORD=1`, the
probe `FO4_ROUTE_WALK_PROBE`), the way shown at 3852.8 s ran on the deck's approach: its corners lie at the deck's
height and the walker's copy walks straight from the feet to the named turn, 955 units on at 121 degrees. The feet
stood 140 units off the way on the drop's side, facing 146; the forward key held at 141 degrees or more from there
comes down about 390 units within 300 units walked. The line said `ahead, bear right` (a turn measured in plan only),
the person bore right by 7 degrees and stepped off. A second cause showed in the sloppy person's walks over the
same approach (the deck walk below): at one place of the approach the feet were put on the meshes 149 units below
them, under the deck (`route::snap` took the nearest triangle by ground distance plus height, within 200 units of
height), and the way began there, so the first leg was a step off the approach. And a back-off said by the back
key's sweep (`Walker::go_round_with`) counted a fall as walked: from the fork the person read `back off 200 units` on
the approach and fell 467 units.

**What changed.** The feet are put on a triangle no more than `route::SNAP_BELOW` (64) units below them when any lies
within reach (`route::snap_feet`), else as before. A check of the way refuses a leg whose copy comes down more than
`walker::KEYS_FALL` (150) units below where it left the ground, whatever the leg's ends
(`fo4_walk::controller::Character::walk_toward_falls`, `ProbeStop::Dropped`; also for `Walker::walks_path_from`):
the way is searched again round the place, as for any refused leg. The keys' walks of a way round cut a leg where
its feet left the ground for such a fall and refuse a move that falls (`Walker::keys_walk_from_falls`,
`Walker::keys_fall`): a back-off is what the back key walks short of the edge, less a radius. And the line says
where a fall lies about the next turn (`words::Edges`, `words::edges`, `words::with_edges`, kept between frames by
`words::EdgeCache` until the feet move `EDGE_AGAIN` (32) units or the facing turns `EDGE_AGAIN_TURN` (10) degrees):
the forward key held along the facing (when it lies more than `CUE_STRAIGHT` off the turn's bearing), `EDGE_AIM`
(20) degrees left and right of the bearing, and on past the turn along it, each for at most `EDGE_LOOK` (300) units;
`drop ahead, ` after the distance when the facing falls, and after the turn's side `, drop on the left` (`on the
right`, `on both sides`), `, drop past it`. Where the straight walk to the next turn itself falls within
`EDGE_LOOK_ON` (1200) units (`Edges::on`: the turn folded over corners that go round a drop; the sloppy person from the
lift read `next turn 729 units ahead`, walked straight at it and fell off a ledge 645 units on), the line names the
way's next corner as it is instead (`words::route_line_opening`, nothing folded), with its own drop words. Along the 46th F's record the line at 3844.7 to 3858 s now reads
`drop ahead, next turn 955 units ahead, bear right, drop on the left`. The sloppy person obeys the drop words: the
words' exact look steps, one more away from a drop on one side, no more than a tenth over the distance with a drop
past it (`words::Reading::drops`). Viewer policy.

**The drop words' walks bounded (W3).** In the window each walk of the drop words is a copy of the walker held on
the forward key for up to `EDGE_LOOK_ON` units; in the vault's pod room one such walk took 1.5 s on the Mac (300
ticks of about 5 ms against that room's collision) and a line asks up to ten for each of its two turns, all on the
run's thread, so the play clock stood 2 to 9 s again and again on the two-core machine (W2's session; replayed
headless on the Mac, 76 slices with the aid over `walker::SLOW_SLICE`, 56 s in all, at most 1.9 s). The window now
walks them a few ticks at a time: a walk begun (`Walker::keys_fall_begin`) is walked on by `play::AID_WALK_TICKS` (4)
ticks until `play::AID_WALK_SECONDS` (0.02 s) of the slice have passed and goes on at the next slice
(`Walker::keys_fall_on`, the same answer as `Walker::keys_fall`; at most `play::AID_WALKS_OPEN` (4) kept begun; one
begun within `EDGE_AGAIN` units of the feet, `EDGE_AGAIN_TURN` degrees of the bearing and `EDGE_AGAIN` units of the
length stands for one asked a step on, as the kept drop words already do);
`words::EdgeCache::get_within` asks one unanswered walk at a time, keeps each answer (`words::EDGE_WALKS_KEPT`, 64)
by its start, bearing and length while the walker's token of the walking world and the run key stays
(`Walker::walks_token`, `EdgeCache::set_world`), and until every walk of a line is answered gives the drop words
last kept for the same turn, else the line without them. The run, its outputs and `play_run` are unchanged; the
drop words come some slices later than before. Viewer policy.

**The go-back cue's sight walks bounded (W2c).** On the prewar street by the platform ramp the play clock stood
111 s, and 108 s again while saving, on the two-core machine (W2b's session Y, run 664.24 s): the go-back cue asks
whether the walker's body walks straight to up to 25 points of the place it names (`play::cue_sighted`, each a
`Walker::walks_to`), all on the run's thread, and there every point lay 3,000 to 4,800 units away, each walk took
0.7 to 1.9 s on the Mac (27 s for the cue; replayed headless through the window's run thread from Y's record) and
none got there. The window now walks them a few ticks at a time (`play::CueLook`): a walk begun
(`Walker::walks_to_begin`) is walked on by `play::CUE_WALK_TICKS` (4) ticks until `play::CUE_WALK_SECONDS` (0.02 s)
of the slice have passed and goes on at the next slice (`Walker::walks_to_on`, the same answer as `walks_to`); the
answers are kept for the place while the feet stay within `play::CUE_LOOK_AGAIN` (32) units of where the look began
and the walking world is the same (`Walker::walks_token`), a point within `play::CUE_ASK_NEAR` (8) of one answered
taking its answer; a point farther than `play::CUE_SIGHT_REACH` (the cue's own reach, 2048) is not walked and not
in sight. Until the look is answered the cue says its way as before with `(its sight walks go on)`, or, with no way,
`straight, no way back, not walked yet`. Headless on Y: the cue's slices over `walker::SLOW_SLICE` 2 (27.3 and 25.9
s) to none, the replay 82 to 93 s to 27 to 29 s; the run, its outputs and `play_run` unchanged. Viewer policy.

**The way round's walks bounded (W2d).** At the edge of the platform at the foot of the ride the walker stood held
(W2c's session Y, run 681 to 689 s) and the objective aid asked the way round every slice (`Walker::go_round_held`):
an answer of none was not kept (`play::go_round_kept` keeps found answers), so each slice walked the whole search
again, twice (with `KEYS_FALL`, then with no fall limit), 1.6 to 2.5 s a slice on the Mac and 7 to 14 s on the
two-core machine, saving included. The search can now be walked in steps (`Walker::go_round_begin`,
`Walker::go_round_on`, `walker::round`): each probe walk (`WalkSteps`, `Character::walk_toward_steps`) and each
key walk is stepped by ticks, and the logic is re-run each pass with the walks already answered returned in order,
so its answer is the one `go_round_held` gives (a test over pockets, walls, decks, back-offs and turns, at 1, 7 and
any number of ticks a pass). The window walks it `play::ROUND_WALK_TICKS` (4) ticks at a time until
`play::ROUND_WALK_SECONDS` (0.02 s) of the slice have passed and goes on next slice (`play::RoundLook`); answers,
none included, are kept by the walker's token of the walking world and target (`GoRoundSearch::token`) for the same
hold, prefer and way with the feet within `play::ROUND_ASK_NEAR` (8) units and the facing within
`play::ROUND_ASK_TURN` (5) degrees, up to `play::ROUND_KEPT` (8). Until answered the aid's line is as with none,
and its measure says `its walks go on`. Headless on Y's record through the window's run thread: slices over
`walker::SLOW_SLICE` 39 to 11, the aid's 30 to none, the replay 81 s to 29 s; X and W2-B unchanged; the run, its
outputs and `play_run` unchanged. In Y's record the search is still walking when the hold ends (a new hold is a new
ask). The hold itself (source 1080 of the walking world, the feet still for 8 s with the keys pressed) is the
walker's, as the replay holds there too; its piece is not yet named. Viewer policy.

**The opening faced about.** From the hand-over of a later start (the window: `--play-from` reached) until the
facing has turned `words::OPENING_TURNED` (120) degrees from its first or the feet moved `words::OPENING_MOVED` (96)
units, a way whose next turn lies behind is said as a facing instruction from the facing turned about
(`words::route_line_opening`, `words::Opening`): `face about, then next turn 1016 units ahead`, not `turn back, ...
behind you`; it is not a return and is read as a turn of 180 degrees. The view is not turned. Viewer policy.

**One piece at a hold.** A held cue's line says the way round and one piece of the way's words after it
(`words::blocked_with_way`, `words::first_piece`: the first instruction, without `turn back, `, `drop ahead, ` and the
drop and line-up words): `blocked - low obstacle at your left (a fixed piece) - back off 130 units, then on the
right, then next turn 530 units behind you`; the rest returns when the block clears. The status line takes the first
of its shorter forms that fits its two lines whole (`hud::status_wrap`, `words::shorter`: without the brackets'
check, the brackets, the turn after the next, the drop words; a held cue's at last without the way's piece); the
longest words either line builds fit a window 1280 wide (a test). The 46th F read two block lines cut at the window's
edge. Viewer policy.

**The crossing past the turn.** A narrow crossing that comes after the next turn within `route::NARROW_SAID_WITHIN`
(600) units along the way is said with the turn, in place of how the way turns there (`words::narrow_after_turn`:
`next turn 264 units to the left, then narrow crossing 220 units on`), and lining up is said within 600 units
(`route::LINE_UP_WITHIN`, 400 before). The 46th L read `next turn 264 units to the left` 485 units from the
footbridge's entrance and first read `narrow crossing` at 361. Viewer policy.

**The cell behind the curtain.** While a later start's seek is behind its curtain the cell drawn is despawned as the
walker's cell is asked (`gpu::curtain_drops`), not kept until the walker stands in the new cell: the window never shows
it again. Viewer policy.

### The short way out of the yard, a key that does not move, a guided way over the deck and the crossing tied to its planks (the forty-seventh-session step)

**Why the yard's way grew.** Read headless along the 47th L's record and in the sloppy person's walks from the lift
(round 48's line), the short way out of the yard passes a fixed piece whose leg the way's check slides along: the
check refuses it there (`Slid`), a person walks past. Round 47's check passed a way round the yard's edge; round
48's fall limit (`walker::KEYS_FALL`) refuses that way at a fall, so every way of the request was refused. The
shown way, itself refused, then gave way to the newer answer's refused way round, half as long again, each time the
way was asked again (`the shown way gives way: ... shown refused`), and after a person turned to the way out it was
told the short way lay behind it and the facing rule took the longer one. A refused shown way now stays over a newer
answer whose ways were all refused while the walker is not held, the feet are within `route::KEEP_OFF_WAY_FAR` (400)
of it and the newer one is not shorter (`route::keeps_refused_shown`; held at the refused place itself, the newer
answer is taken as before), and turning back to it is said while the newer is more than
`route::JUMP_MOST` (1.2) times its rest (`route::much_longer`); over a newer way the check passes it stays while its
own hold lies more than `route::HOLD_KEPT_AHEAD` (600) on (`route::keeps_refused_far`); nearer the hold the check
asked again decides. A back-off found at a held place is said only within its own distance of the place
(`words::room_words_from`, `words::BACK_SAID_SLACK` 32): `held 265 units ahead, back off 200 units` had the sloppy
person back off three times from 265 and 505 units away; farther it is the side alone (`pass it on the left`) or
nothing. The sloppy reading takes the side after a back-off (`back off 190 units, then on the right`), which it read
as a back-off alone before. Viewer policy.

**A key that does not move.** The 47th L held the forward key 3.1 s against a fence and moved under 3 units: its
ticks stepped up and settled back, none blocked, so no hold began and the line went on saying `next turn 942 units
ahead, bear right`. A direction key held `walker::STALL_SECONDS` (1) with the feet within `walker::STALL_REACH` (30)
units of where it went down is a hold too (`walker::Stall`, `walker::next_stall`; the walker's own hold stands when
there is one): the held cue says it with the way round the walker's own keys find (`go round on the right`), a
back-off or a way out. Along the 47th L's record the line at 2100.5 s now reads `blocked - ahead - go round on the
right, then next turn 364 units to the right`. Viewer aid (`--play-held-cue`).

**A guided way over the deck.** `--play-guide X,Y,Z` (repeatable; `fo4_play::options::Play::guide`,
`words::Guide`) makes a later start's line lead to the points in turn instead of the objective's target, each passed
within `words::GUIDE_REACHED` (150) units, said `guide: ...` and at the last `guide: here - the guided way ends here`
(`words::GUIDE_END`). The points come from the person's local arguments (the bundle's `deck` start: the large wooden
deck's middle and its far end); nothing about the game. `route_walk` reads the same option, and like the window takes
the newer way when the point aimed at changes. Two more changes keep a person on the deck: a corner of the way with
a drop beside it (`Walker::side_drops` within `walker::CORNER_DROP_CLEAR`, 96, in a direction not within 60 degrees
of its legs) is moved off it, up to `walker::CORNER_MOVE_MOST` on the same ground (`Walker::settle_way`); and the
walk past the next turn the drop words look along goes as far on as the turn lies (up to `words::EDGE_LOOK_ON`, 1200;
300 before), so `drop past it` is said where a walk over the distance steps off. Viewer guidance and policy.

**The crossing tied to its planks.** The 47th L read `narrow crossing 721 units ahead` for a gully on the slope some
2,900 units before the footbridge, lined up with it, and was never told of the footbridge. Two causes in
`Walker::narrows`: a side was looked at from 16 units above the ground under the way, and where the ground beside
rises above that the look found nothing and counted a drop (a gully read as narrow ground); and the way's corners on
the banks lie some 30 units above the planks between them, more than the 16 the way's height might differ from the
ground. Nothing under a side's first look is now looked at again from `walker::NARROW_RISE` (400) higher, ground
there being no drop (`Walker::side_drops`); the way may lie `walker::NARROW_WAY_OFF` (48) off the ground. Lined up
across the stretch and within `words::LINE_UP_NEAR` (150) units of its entry, the line says to turn along it while
the facing is more than `words::LINE_UP_FACING` (10) degrees off its direction (`, line up: bear left`, `, line up:
turn right`; `route::line_up_at`); farther, the crossing's own side aims at the entry. Viewer policy.

### One step, the window's memory at a later start, the far drop words and the crossing said here (the forty-eighth-session step)

**One step.** The rule and its test are in How the run is stepped, One step for everything that moves. The free play
mode's clock (`fo4_play::link::Frames`) now moves by whole steps of the walker's tick (`fo4_walk::StepClock`), the
free walk's fall recovery counts the steps' seconds; the play preset's path (the walker on the run's thread) was
already on the step, and the 48th sessions' records replay as before. Engineering rule, no game claim.

**The window's memory at the hand-over.** On the 48th F's record (`--play-from 3206`) the window's footprint stood
at 3.5 GB behind the curtain and peaked at 4.95 to 5.01 GB as the fork's cell was loaded and uploaded. The three
largest holders then were the play data thread's kept assets for the next load: the parsed asset graph (750 MiB of
credits), the kept archive files (640 MiB, at their cap) and the kept models (191 MiB, at their cap), beside the
new cell's textures on their way to the GPU (426 MiB as stored blocks, 773 MB of graphics once uploaded). The kept
assets are now dropped before a cell load whose squares meet none of the drawn cell's (`play::drops_kept`: two
worldspaces, or one with no grid square of the one within the loaded squares of the other; interiors keep them),
which lets go of the first cell's and the seek's casts' assets at a later start; alone it left the peak where it was
(the new cell's reads fill the caps again). The kept files' cap is 320 MiB (`load::KEPT_FILES_MAX`, 640 before) and
the kept models' 96 MiB (`load::KEPT_MODELS_MAX`, 192 before): the hand-over's peak fell to 4.39 GB, the loads after
it within a second of their times. Viewer policy.

**The far drop words.** The sloppy person's fork walk went from 1 fall over 150 units to 5 between round 49's first
two items and its whole (seeds 1 to 10): read side by side, five of the ten walks part at the first line saying
`drop past it` for a turn 1000 to 1500 units on (the walk past the turn looked as far on as the turn lay, round 49's
last change), one at the narrow ground's reading and one at a corner moved off a drop; three of the four new falls
come after such a parting, the fourth after the narrow ground's. A turn farther than `words::EDGE_PAST_NEAR` (800) units is read again before it is
reached: past it the walk looks `words::EDGE_LOOK` (300) on, as before round 49 (`words::past_look`); a nearer turn
keeps the far look (the deck's 724-unit turn). Seeds 1 to 10 against round 49: the fork's falls 5 to 1, median 226.1 to 214.0 s; the lift unchanged (119.5 s, 3 falls); the deck 7 of 10 without a fall both, its three falls now after the first read's turn 2589 units on, no longer said with `drop past it` (the sloppy person walks a turn's distance up to twice over). Viewer policy.

**The crossing said here.** Along the 48th L's record the line said `narrow crossing 2 units to the right`, then `3
units to the left`, `2 units behind you`, `2 units to the left` while the person stood at the footbridge's entry: the
side came from the bearing to the entry's point. Within `words::NARROW_HERE_WITHIN` (120) units of the entry the
words now come from the stretch's own direction and the feet's offset from its axis (`words::near_entry_words`): on
the axis facing along it within `words::LINE_UP_FACING` (10) degrees the line says `narrow crossing here` and holds it
over the planks to the far bank; off the axis, `line up N units to the left` by the axis's side; on it facing more
than 10 degrees off, `line up: bear left` by the facing, which a step that does not cross the axis never flips. Along
the same record the line now says `narrow crossing here` from 79 units before the entry (2197.1 s) to the far bank.
Viewer policy.

### The footbridge from a far way, the terrain a ride hides, drops within one hold and the way's own turn (the forty-ninth-session step)

**The footbridge from a far way.** Along the 49th L's record the line never said `narrow crossing` from the lip to
the far bank: the shown way had been asked about 2,800 units back and stayed shown over every newer answer, and its
narrow stretches were looked for over its first 6,000 units from its first point (`Walker::narrows`), which ended
before the footbridge (the ground across the way there drops 120 to 140 units on both sides 128 units out, as on the
48th's way). They are now looked for from `walker::NARROW_BEHIND` (256) units before the feet's place along the way
(`route::place_along`) to 6,000 units past it (`Walker::narrows_from`), in the window and in `route_walk`. Along the
same record the line says `narrow crossing 339 units ahead` from 2086.5 s and `narrow crossing here` from 2118.2 s to
the far bank; the 48th L's words are unchanged row for row. Ten scripted approaches from 400 units before the entry, from 300 units either side of its axis to on it, aimed 30
units off either way: on the eight that reached the deck the line said `narrow crossing` every second from 120 units
before the entry to the far bank (two fell into the creek beside it); round 50's line did the same there, since each
approach's turns renew the way near the creek: the case that failed needs a way kept from far back, as on the 49th L.
Viewer policy.

**The terrain a ride hides.** Under `walk_ride_rider_passes_terrain_v1` the terrain does not touch the walker while
it stands on a ride's piece; the lift's piece reaches out over its yard, so at the 49th L's hand-over (and wherever
the person stood on it) every read of where the person will walk read the world without terrain: the check of the
way walked its copy off the piece's ramp into nothing (no surface at all under the yard's middle in that world) and
refused every way through the yard as a drop, the refused places stayed refused for the session, and the line led
round the yard's edge; the drop words said `drop past it` and `drop on the right` there for the same reason. Those
reads (the check of the way, the walks behind the drop words and the way round a hold, narrow ground, corners kept
off drops and solids) now read the walking world with the hidden terrain met as shown (`fo4_walk::TerrainShown`,
`Walker::way_space`, `Walker::ground_below_way`); the walker's own steps are unchanged. Walked by the walker itself
from the hand-over along four of the refused ways (scripted `toward` corners, `play_run`), the yard's middle passes
with no fall; three of them then meet a real drop of 337 units at the yard's north end, where the check now refuses
them, and the fourth reaches the way out with no fall. From the 49th L's hand-over the line now shows a way
through the yard's middle and down its west side, 737 units from the hold beside the booth the 49th met; the
autopilot following the line reaches the yard's way out 14.8 s after the hand-over with no fall, where round 50's
line led it there in 13.3 s with a fall of 370 units at the yard's north end; the sloppy person (seeds 1 to 10)
reaches it in 29.4 s at the median against 30.7 s, but its whole lift walk takes longer (see
`docs/next-steps.md`, the fifty-first-round paragraph). Viewer policy.

**Drops within one hold.** Round 50 said `drop past it` for a turn farther than `words::EDGE_PAST_NEAR` (800) only
for a fall within `words::EDGE_LOOK` (300) past it. Past such a turn the walk now also looks as far as one hold of the
forward key reaches from the feet (`words::EDGE_REACH`, 1,200 units: four seconds at the preset's walk speed of
`walk_speed_walk_v1`; `words::past_look`). Over the 48th and 49th D, L and F records read along their own paths the
`drop past it` rows round 50 left out were all for turns 833 units or more away with their falls beyond that reach
(D48 28, D49 14, F48 10, F49 11); none comes back. Viewer policy.

**The way's own turn.** After the step aside at the wall the 49th B stood 12 units off the 48th's place; from there
the walk to the next turn turned 44 degrees at it where the way's own legs turn 59, and `then turn right` went
(`words::TURN_SAID`, 45), with nothing in its place. `words::turn_after` now says `bear left` or `bear right` when
the feet stand more than `words::TURN_OWN_OFF` (96) units off the way, the walk from them turns 45 degrees or less
and the way's own legs turn past 45 to the same side: the way still turns there, and from the feet the person turns
less (the sloppy person reads `turn right` as a whole side). Along the 49th B's record the line says `then bear
right` at 627.2 s. Viewer policy.

**The fork's time.** The 49th F took 14:06 of wall time from the first key to the record's end against 11:15 for the
48th, with 101.3 against 95.9 s of the forward key: the window ran at its pace throughout (no frame over 101 ms in
the 49th, the play clock never standing after the hand-over), and the difference is time with no key held, 717
against 557 s (46 pauses of 5 s or more against 42, one of 56 s with the line unchanged). Nothing of it is the
program's.

**The window at two frame rates.** `FO4_VIEW_FRAME_SLEEP_MS=N` (measurement only) makes every frame of the viewer wait N
milliseconds more. The 49th L's record cut at 1830 s, played in the window unpaced to 1766 s and at the window's pace
from there, once at 16.7 ms a frame and once at 39.8 ms, gives the same outputs byte for byte (`play.txt` without its
timings) as each other and as `play_run` (276 stages): One step for everything that moves, seen in the window.

### A refused leg bent off what it brushes, the first along its folded corners and a block met again (the fiftieth-session step)

**The lift yard's way out.** On the 50th L the line led through the yard's middle as round 51 meant, and at the
yard's north-end billboard it turned to `turn back, next turn 670 units behind you` and a way about 10,000 units
longer round the yard's west side. Read again headless from where the person stood (`route_walk` along the record to
1896 s, then the line followed): the check of the newest answer walked its copy straight from the feet to the first
turn told of, the corner at the yard's way out 1,017 units on, and the copy slid 20 units along a fixed piece of the
opening (more than the one radius `walker::CHECK_SLIDE_RADII` allows), where the way's legs from other places had
passed it. The place was refused, kept refused for the session (`route::Refused`), and every later search went round
it: the west way down the bank, through the creek's shallow water beside the footbridge and on to a garden fence.
Neither the real drop at the yard's north end nor the fall limit refused the short way. A leg whose straight walk
slides off or is stopped by a solid is now walked again bent off the solid it brushes (`Walker::bend_point`: where a
walker standing on the leg touches a steep solid deepest, moved across the leg along the solids' push, in steps of
`walker::CORNER_STEP` up to `walker::CORNER_MOVE_MOST`, to the first place with a radius of room, else the first that
touches nothing, on the leg's ground), and the first leg from the feet along the way's own corners folded into the
first turn told of (`route::first_corner`), each bent so; the leg passes when that walk reaches its end. A wall
across a leg (no push across it, or no room within reach) is refused as before. The way shown and its words are
unchanged: only what the check refuses changes. From where the 50th L stood the line now keeps the way through the
yard's way out and over the footbridge, and the autopilot following it from there reaches the street 41.9 s later
with no fall (the yard's way out after 3.0 s, the footbridge after 19.4 s); in the window, replaying the 50th L's
record, the way of 13,130 units stays shown at 1895.7 s where round 51's gave way to `turn back` and 23,743 units.
The sloppy person's lift walks are shorter with it and its fork walks longer (`docs/next-steps.md`, the
fifty-second-round paragraph). Viewer policy.

**The garden fence.** From 2405 s of the 50th L every way of each request was refused at the fence pieces either side
of a garden gate (blocked; the gate itself stood open in the walking world, its leaf swung aside) and the way shown
was the refused one that got nearest the goal (`walker::best_refused`, the thirty-seventh-session step), its hold
said as `back off 200 units`: the check had refused what the walker could not pass, and the line still led there.
With the refused legs walked bent, the fourth answer from the same place passes the check (6,054 units ahead, round
the fence's north end) and is shown, and the autopilot following the line reaches the street 20.5 s later (round
51's line first showed the refused way, held 2,698 units on, and its autopilot arrived 22.0 s later after asking
again). When every way is refused the refused one nearest the goal is still shown, its hold said. The gate the person pressed E at is drawn as stored and never
moved: its model's one drawn shape is skinned to the bones its sequence named Open moves (its collision's moving
part is read and stands in its open pose), and the held doors' drawing (`play_door_drawn_as_held_v1`) poses rigid
shapes only, so its prompt changed between `close` and `open` with no visible change. Not changed this round.

**A block met again.** On the 50th L the person read five `blocked` lines in two minutes at one fence, each with a way
round. From the second hold within `words::BLOCKED_AGAIN_NEAR` (300) units and `words::BLOCKED_AGAIN_SECONDS` (60) of
an earlier one (each counted once it has lasted as long as the held cue waits), the window refuses the held place for
the session, asks for a new way from the feet and says it, `blocked - ... - new way: <its first instruction>`; when
no way from there passes the check, `no way from here - go back N units`, N the distance on the ground back to where
the way shown before was asked from and at least 300 (a hold farther off is a block of its own, and the way is asked
again from there; `words::BlockedAgain`, `words::blocked_again_words`). Only the person's holds count: at a later
start not those of the recorded seek before the hand-over. The sloppy person in `route_walk` reads both. Along the
50th L's record read again the line says `no way from here - go back 300 units` at the garden fence at 2482.9,
2529.7 and 2562.0 s, where the 50th read `blocked - ahead (a fixed piece) - back off 200 units`, `way out: sharp
right` and the sides. Viewer policy.

### The first leg walked again only after a slide, a door drawn as stored left out of the way, a turn near a drop (the round-53 step)

**The fork and the lift.** Round 52's sloppy fork walks (`route_walk`, seeds 1 to 10, from the 46th F's record at 3206
s) were reproduced walk for walk on its head: 9 of 10 arrived (median 234.9 s against round 51's 214.0 s), `turn back`
read 32 times against 16, 4 falls over 150 units against 1, and the ten walks met 222 holds against 42 (71 against 36
in seeds 1 to 9; seed 10 met 151 in a fence's nook it never left). They part at the first request. Round 51's check
refused the first leg where a solid stopped its straight walk 1,468 units on; round 52 walked that leg again along the
way's own corners, bent round the solid, and refused the next leg 225 units further on, so the session kept that later
place refused and showed another way, whose straight first leg the person then walked into. Walking only the first leg
again (every later leg straight, as before round 52) gave round 52's first answer and, of three walks measured, seed 8
byte for byte: the first leg decides it, not the later legs' bends. The way shown keeps its straight legs: a person
told one slides along what it brushes and goes on, but one stopped head on stays held where the check walked round. So
the first leg is now walked again (along the way's corners folded into the first turn, each bent off what it brushes,
`Walker::bend_point`) only when its straight walk slid off; a first leg a solid stopped, and every later leg, is
refused as before round 52 (`Walker::check_way_more`). The lift yard's way out of the 50th L slid, and stays: in the
window the way of 13,130 units stays shown at the billboard at 1895.7 s, `turn back` only at 1912.7 s when the
person's own keys face west, and the line followed from there reaches the street 41.9 s later. Ten sloppy walks each
(`docs/next-steps.md`, the fifty-third-round paragraph): fork 10 of 10, median 224.7 s, `turn back` 26 times, 2 falls;
lift 10 of 10, median 127.8 s, 2 falls. Neither start's target is met. The same first leg decides both: walked again
also when a solid stopped it, the lift's median is 118.4 s and the fork walks begin as round 52's; never walked again
(round 51's check) the lift's median is round 51's 133.4 s and the 50th L's way out of the yard is refused again (with
this round's words and gate that check's fork median was 223.8 s, 3 falls); walked again when stopped too but standing
only when the way then passes 600 units past it, the lift arrived 9 of 10 times. Of these the one kept has the fewest
falls of the two starts together (4) and keeps the way out of the yard. Viewer policy.

**The gate that answers E without moving.** A door whose model's sequence named Open moves no drawn shape without a
skin (`fo4_scene::sequence::moves_rigid_shape`: the shapes under the nodes it sets are all skinned, or none hangs
there) is drawn by the window as stored whatever its state: the held doors' drawing (`play_door_drawn_as_held_v1`)
poses rigid shapes only. Of the doors standing in their open pose (`play_door_collision_open_pose_v1`) each such door
is kept with where its moving parts stand as stored (`elevator::OpenDoor::drawn_still`, `live::Live::drawn_still`);
the window offers no prompt for it (`play::prompt_offered`; what E does is unchanged) and leaves that place out of
every search for the objective aid's way as it leaves a refused place out (`play::with_session`; `route_walk` the
same, a `still:` line for each such door). Along the 50th L the garden gate the person pressed E at is one of 13 such
doors in the town's squares; replayed in the window its prompt is gone where the 50th read `close Gate`, and the gate
stands drawn shut with the line naming a way that leaves its place out. Posing the skinned shape by its bones at the
sequence's last key is not done. Viewer policy.

**A turn near a drop.** The sloppy person led over the large wooden deck read `drop ahead, next turn 525 units to the
right` for a turn 49 degrees to the right of its facing, turned a quarter turn as the words say and walked off the
deck; on the fork's way over the same deck it read `next turn 780 units to the right`, no drop said, and did the same.
Where drop words come with a turn (`words::Edges`), or the quarter turn the side words say would fall within the
turn's distance (`words::Edges::quarter`), a turn within `words::DROP_BEAR_WITHIN` (60) degrees of the facing is said
`ahead, bear left` or `right` instead of `to the left` or `to the right` (`words::with_edges_at`); otherwise the side
words are `words::cue_side`'s as before. The sloppy deck walks (seeds 1 to 10) went from 7 to 9 without a fall, median
28.0 to 24.4 s: the two the words reached no longer fall; seed 2 still falls, still walking on at its earlier press's
length past a turn said `drop past it`. Viewer policy.

### Doors posed by their skin, the first leg, the step after the hand-over and the blue wall's turn (the round-54 step)

**Doors that move with their bones.** A door whose model's sequence named Open moves only skinned shapes (the garden
gate and twelve others in the town's squares) is now drawn posed under `--play-door-skin-posed`
(`play_door_skin_posed_v1`, in the play preset; needs `--play-held-doors` and `--play-door-open-collision`). The held
doors' drawing takes such a door as a named platform (`fo4_scene::platform::add_with`): its skinned shapes are drawn
with the load on the model's own nodes instead of by the play cast (which leaves the doors that drawing takes,
`fo4_scene::platform::door_drawn_as_held`), and each skinned draw is read with its skin
(`fo4_scene::platform::skin_posed`): each bone's matrix at rest, kept only when skinning it again at rest gives the
draw's mesh within 0.001 units, and each bone's matrix with every node the sequence sets through a transform
interpolator at its local transform at the sequence's last key (`fo4_scene::sequence::node_locals`,
`fo4_scene::actor::pose::node_worlds_posed`). The window draws the mesh at rest while the held doors' reading holds
the door and posed open once it lets it go (`fo4-view` `load::door_skin_draws`, `scene::door_open_mesh`: vertices
skinned, normals turned by the blend of their bones' turns); no swing between. The posed leaf stands where the walking
world's open collision places it: both come from the same sequence's last key on the same node (test
`sequence::tests::a_skinned_leaf_is_posed_by_the_bone_its_sequence_sets`). With the switch the walking world keeps no
door as drawn still (`world::Options::door_skin_posed`), so the window offers such a door's prompt again and the
objective aid's way may pass it like any other door; without it, the fifty-third round's fallback stands.

**One first leg for both starts.** With the gates above usable, the sloppy person's ten walks of each start on round
53's first-leg check (walked again bent only after a slide): lift 10 of 10, median 119.4 s, 2 falls (round 53: 127.8
s, 2; the target 119.5 s is met); fork 10 of 10, median 224.7 s, `turn back` 27 times, 2 falls (as round 53; round 51:
214.0 s, 16, 1). A first leg a solid stops within 1,000 units of the feet was also walked again bent (measured with a
build that is not kept): the lift's median fell to 118.4 s, but one fork walk then reached a fence's nook where every
way's first leg is stopped a few units on, was told `no way from here - go back 300 units` and returned 111 times
without arriving (9 of 10): an arrival traded for seconds, not taken. Of the fork's walks that part from round 51's,
seeds 3 and 5 part where a first leg slid off 35 and 796 units on and was walked again bent (seed 3 later reads `turn
back` eight times round one turn of the town, seven of them double returns), seeds 2 and 10 where the shown way was
kept over a newer answer; neither is told apart from the lift yard's slide (20 units on) by how far on the solid
stopped it. No rule for the first leg changed. Viewer policy.

**The first step after the lift's hand-over.** The 51st L's record read headless along its own path: the line's first
leg from the disk ran 528 units at a bearing of 102 degrees and was checked passable; the person, facing 58 degrees,
read `next turn 529 units ahead, bear left`, held W at 61 degrees and walked 847 units straight while every later read
said `to the left`, and was held against a fixed piece 577 units from that leg (196 units from the way shown after
1780.8 s). The way did not start through what the walker cannot pass; the person was off the line. Nothing changed for
it.

**The blue wall's second line.** From the 51st B's end (621.5 s) the shown way's 461-unit leg was walked headless with
no hold, and the way turns 76 degrees to the right at its end: `then turn right` is the word for a turn over 45
(`words::turn_after`). Nothing changed for it.

### The shut gate's leaf where it is drawn, the walking world drawn over the picture and an open gate's gap (the round-55 step)

**Which explanation held at the first gate.** The 52nd G's person twice reached the house behind the first garden
gate with its leaf drawn shut. The record replays its track byte for byte; read in the door's own frame (its posts at
61 to 73 units either side of its middle), the walker at both W holds slid along the held box's face 22 units off the
gate's line (the box's 6 units of half thickness and the walker's radius of 16), from 18 units before one post to 31
units past the other post's outer face, and never crossed the line inside the gap; the person stood past the end of
the gate, where the fence beside it is drawn with a panel lying on the ground and where the walker had crossed the
line twice before with the box standing. Of the three explanations the third held: the person slid past an end. The
door probe (`crates/fo4-play/examples/door_probe.rs`, for notes) read every skinned door of the town (13, all of one
model): the drawn leaf at rest spans 60.5 units either side of the middle (posts to posts), its collision part as
stored 61.2 and 62.1 (thinner: 1.6 units of half thickness against 5.8 drawn), the box of the object bounds 73 (posts
included); open, the drawn leaf and the collision part share hinge, swing and length within 3 units. What was not
the drawn leaf: while the gate was shut, its collision in the open pose stood in the yard as well, where nothing is
drawn (a walk across that place, the gate shut, stopped at 4 of 13 doors from one side and 13 of 13 from the other).

**The shut leaf is the leaf as stored.** Under `--play-door-shut-leaf` (`play_door_shut_leaf_collision_v1`, in the play
preset; needs `--play-door-skin-posed`) a door whose sequence named Open moves only skinned shapes is held, while the
held doors' reading holds it, by its model's moving collision parts as stored (`world::Built::open_leaves`, the parts
appended to the live world's dormant piece in place of the box) and its parts in the open pose leave the walking world
meanwhile (`live::Live::with_open_leaves`). Walked square at each of the 13 doors (door probe): shut, at the leaf's middle and 12 units in from each end, from both sides, every walk stops (78 of
78, before and after); open, through the gap's middle from both sides, every walk passes (26 of 26); shut, across
where the leaf stands when open, 25 of 26 pass after against 9 of 26 before (the one left is another reference's
collision). Test `live::tests::a_shut_skinned_leaf_spans_its_gap_and_its_open_pose_is_out`.

**The walking world drawn over the picture.** A debug tool, off by default and never in the play preset:
`fo4-view --debug-walk-lines` draws the walking world's solid shapes within 400 units of the walker's feet as lines
over the picture (green the world as loaded, orange the pieces the run shows or hides), read on the run's thread when
the feet move 16 units or the walking world changes (`fo4_play::lines::near`: triangles by their edges, hulls by their
footprint between their lowest and highest point, spheres and capsules by eight-sided rings; terrain left out; at most
60,000 segments) and drawn by a camera of its own after the scene. Without the switch nothing is read or drawn. Test
`lines::tests::the_shapes_near_a_point_are_their_edges`.

**An open gate's gap.** The 52nd G's person, the second gate open, held W against its hinge post and read `blocked -
ahead (a door) - go round: next turn 310 units behind you` (the objective lay behind; no way round led back to the
way). Under `--play-door-gap-aside` (`play_door_gap_aside_v1`, viewer words, in the play preset; needs
`--play-door-shut-leaf`), with such a door standing open, a hold at its open leaf or a post, the feet within 40 units
and a radius of the gap's line (the farthest two points of the leaf as stored seen from above) and facing within 60
degrees of across it, is answered first by the step along the line to the gap's middle, when a copy of the walker
walks it and on across (`step 60 units aside on the right, through the gate`, the units rounded up to tens;
`walker::Walker::gap_aside`); and a way of the objective aid that crosses an open gap's line between its ends gets a
corner at the gap's middle (`Walker::way_through_gaps`, in `Walker::settle_way`). Test
`walker::tests::a_hold_at_an_open_leaf_beside_a_free_gap_steps_aside_into_it`. The 52nd G's record with the round's
preset: the person's earlier W against the shut leaf now ends 11 units nearer the gap's middle (the leaf as stored is
thinner than the box), and the W at 2745 s slides along the open leaf and through the gap; no hold there.

**The fork's first leg, measured again.** No rule for the first leg changed this round. The sloppy person's ten walks
of each start on this round's build and preset give round 54's walks seed for seed: fork 10 of 10, median 224.7 s,
`turn back` 27 times, 2 falls (target 214.0 s, 16, 1: not met); lift 10 of 10, median 119.4 s, 2 falls (target met).
At seed 3 round 51 refused the first leg at 3213.3 s, slid off 35 units on, and showed a newer way with `held 31
units ahead, pass it on the right`; since round 53 that leg is walked again bent, passes and is shown straight (`next
turn 583 units ahead, bear right`), and the walk later reads `turn back` eight times round one turn of the town. Seed
5 parts the same way at a slide 796 units on; seeds 2 and 10 where the shown way is kept over a newer answer. The
52nd L's words along its record are the same row for row with the round's switches on (202 rows: the north opening
and the footbridge).

### A turn walked past, an open leaf's gap and the fork's pace (the round-56 step)

**The fork's first leg.** Round 54 named two places where the sloppy fork walks part from round 51's: seeds 3
and 5 at a first leg whose straight walk slid off (35 and 796 units on) and was walked again, seeds 2 and 10 where
the shown way stays over a newer answer. The check now keeps what it walked instead (`walker::WayCheck::rewalk`:
where the straight walk slid, the corners and bends walked; route_walk writes it). On round 55's build the first
legs walked again at seed 3 (3213.3 s) and seed 5 (3210.2 s) pass and the person walks them without a hold for 24
and 142 s after; those walks lose their time later, at one turn of the town (seed 3: from 4,500 to 3,000 units off
the objective in 85 s against 13 to 30 s for the others, `turn back` read eight times). The time lost is the
person walking a turn's distance and up to as much again, reading `turn back` to the turn it passed, walking back
past it by as much and reading `turn back` again (11 such double returns in ten walks). The first-leg rule is left
as round 53 made it.

**A turn walked past.** Under `--play-turn-passed` (`play_turn_passed_cut_v1`, viewer words, in the play preset), when
the objective aid's next turn lies more than 135 degrees off the facing (the line would say `turn back`) within 400
units of the feet (`route::PASSED_NEAR`) and is not the way's end, and a copy of the walker walks straight from the
feet along the way's points after that turn to the way's next turn (`walker::Walker::cut_passed_turn`, walls, steps,
slopes and drops as the walker meets them), the shown way is cut there: it runs from the feet to the points after
that turn (`route::passed_turn_cut`), and the line names the turn after it. The shown way's check stays as it was
(the window stops the step of it under way). Tests `route::tests::a_turn_behind_near_the_feet_is_cut_to_the_points_after_it`,
`walker::tests::a_turn_walked_past_gives_way_to_the_next_when_a_copy_walks_there`. Ten sloppy walks each on this
build: fork 10 of 10, median 213.3 s, `turn back` 8 times, double returns 2, falls over 150 units 2 (round 55: 224.7
s, 27, 11, 2; target 214.0 s, 16, 1); lift 10 of 10, median 113.4 s, 2 falls (119.4 s, 2; target 119.5 s, 3); deck
10 of 10, 9 without a fall, median 24.4 s (as round 55). The two fork falls are round 55's, at the same seconds: off
the large wooden deck's side past a turn said `drop ahead, next turn 212 units ahead, bear left` (seed 5) and `next
turn 161 units to the right` (seed 10), the person passing the turn 10 to 20 degrees off its bearing. Looking for a
drop past the turn 20 degrees either side of its bearing as well (measured, not taken) took seed 10's fall away and
gave seed 7 one, and the fork's median went to 215.2 s.

**An open leaf's gap.** The 53rd G's person, walking from the yard into the face of an open garden gate's leaf, read
`blocked - ahead (a door) - go round: next turn 541 units to the right` (2629.9 s) and `... next turn 145 units behind
you` (2950.0 s). Read along the record, both holds were by the open leaf with the feet 40 and 74 units off the gap's
line and facing along it, so `play_door_gap_aside_v1` (40 units and a radius, facing within 60 degrees of across)
left both out and the window said the way's piece after the held cue. Under
`--play-door-gap-leaf` (`play_door_gap_open_leaf_v1`, viewer words, in the play preset; needs
`--play-door-gap-aside`) a hold by any part of such a door standing open (the face of its open leaf, its end, a post),
from either side and whatever the facing, with the feet within the gap's width, a radius and 40 units of its line and
within 40 units past its ends, is told the gap's side and the units to its middle when a copy walks the step along
the line to the middle and across, or straight across through the middle: `step 60 units aside on the right, through
the gate` while the objective aid's way from the feet crosses the gap (or there is none), else `the gate's gap is 70
units on the right, but the way does not go through this gate: ` and the way's piece (`walker::GoRound::not_through`,
`walker::GAP_NOT_THROUGH`; `words::blocked_with_way`; `words::reading` reads the way's piece). Along the 53rd G's
record the holds are now told `step 60 units aside on the right, through the gate` (yellow gate, the way crossing
it) and `step 90 units aside on the right, through the gate` (blue gate). Test
`walker::tests::a_hold_on_an_open_leaf_s_face_is_told_the_gap_and_whether_the_way_goes_through` (a made-up gate,
the walker held on its open leaf's face).

**The fork's pace for a person.** The 51st, 52nd and 53rd F records from the fork to the house street (610.6, 714.8
and 817.1 s of the run) hold the forward key 93.5, 93.1 and 92.9 s over 28,256, 28,213 and 28,034 units of ground,
302.1, 303.1 and 301.7 units a second of forward key; the median frame took 16.7 ms in all three, and after the first
landmark the window's clock ran one second of the run to one second of the wall. The time grew between the presses:
12.9, 15.5 and 17.7 s of the run standing per press (40, 40 and 41 presses). The build lost no time; the person held
W as long and stood longer between holds.

**The 53rd's records.** Replayed headless with their sessions' presets, the G, L and F records give the sessions'
outputs (6 of 7 files byte for byte, `play.txt` the same without timings; last stages 2055.0, 2369.7 and 2740.4 s);
with the round's preset their tracks and timelines are byte for byte the same and `play.txt` differs by the two new
switch lines (the switches change words, not the run). Read along its record, the 53rd L's words are row for row the
same with and without the round's switches (240 rows: the north opening and the footbridge), and the 49th L still
reads `narrow crossing 591 units ahead` at 2042.2 s and `here` from 2118.2 to 2135.7 s.

**The open leaf's line in the window (the fifty-seventh round).** The 54th G's person, held on the yellow gate's
open leaf from the yard with `E close Gate` showing, read at 2716.6 s `blocked - ahead (a door) - go round: next turn
780 units to the right`: no gap told, although the headless reading and the test of round 56 gave it. The window
asks the way round (`Seen::go_round`) on the run's thread at the start of each slice (about every quarter second),
from the hold the walker last showed (`Seen::held`), once that hold is half a second old (`hud::HELD_SECONDS`); its
status line shows the held cue each frame and keeps it eight seconds after the key is let go
(`hud::HELD_LINGER`). The person held W 0.7 s (2710.26 to 2710.96 s): the slice at 2710.758 s saw the hold under
half a second old, the next (2711.074 s) saw none standing, so no way round was found while the cue the frames had
shown lingered, and the line said the way's piece after the cue (`words::blocked_with_way` without a way round; the
aim at 2711.074 s was `next turn 780 units to the right`). The 53rd G's two holds (0.65 s each) were missed the same
way. A `--play-input` replay in the window shows the hold only at the slices, so round 56's window pictures showed no
held cue at all; the person's path (`--play-keys`, the walker showing its hold at each tick) does. Since this round
the way round answers the hold the held cue says (`words::answered_hold`, `words::go_round_answered`; viewer policy,
no rule of its own): the hold standing, else the last one shown (`Seen::held_last`: the hold, the second it was last
seen standing, the feet then) while it had stood half a second by then, less than eight seconds have passed and the
feet stand within 60 units of where it was; the walker's answer is found for that hold (`Walker::go_round_held`,
`Walker::gap_aside_of`: what held it and from where are the hold's, not the walker's state now). A way round kept
for an open gate's gap keeps its words when the person turns, its side said again from the new facing
(`words::kept_words`). The status line the window draws is one function (`hud::held_line`), and each held or
platform line it draws is written to the window's log (`play: status held line at ... s of the run: ...`,
measurement only). A later start's hand-over: a command the person makes in the first frame at the second was
stamped at the second itself, which the walker already knew, and stopped it (`PlayArrival`); the gate now keeps it
for the first frame the clock runs (`Gate::open_to`). Replayed through the person's path (the record's commands up to
2705 s, then the same record's commands as a synthetic person), the window now draws at 2711.1 s and still at
2716.5 s `blocked - ahead (a door) - step 60 units aside on the right, through the gate, then next turn 548 units to
the right` (the way of this replay crossed the gate; the session's way did not, a way asked at another moment), and
the 53rd G's yellow hold at 2624.3 s `... step 60 units aside on the right, through the gate, then next turn 541
units to the right`; without the fix the same replays draw `... go round: next turn 541 units to the right`, the
session's line. Tests `hud::tests::the_drawn_line_answers_a_hold_let_go_before_a_slice_asked` (the frames and the
slices of the 54th G's hold, the drawn text through `hud::held_line` and `words::go_round_answered`),
`words::tests::a_hold_let_go_whose_cue_lingers_is_the_one_answered`,
`words::tests::a_gap_kept_keeps_its_words_when_the_person_turns`,
`play::enabled::tests::a_command_at_the_hand_over_second_is_given_after_it`.

**The 54th F's three `turn back` lines (read, not changed).** The 54th F's person read `turn back` at 3305.97 s
(`next turn 294 units behind you, then sharp right`), 3823.37 s (`692 units behind you`) and 3895.28 s (`532 units
behind you`) of the record; each came after about four seconds of W. In none had the person walked past a turn of the
way shown: each time the way changed under them. At 3304.2 s the line said `next turn 148 units to the left, then turn
right`; the corner, within 128 units of the feet, counted as reached and the line moved on to `next turn 1196 units
ahead, bear left`; the person kept straight at the same facing, stood 268 units off the way at 3305.5 s, the newer way
from the feet replaced it (`the shown way gives way: off it 268`, read along the record headless, which gives the
session's line at 3305.97 s word for word) and its next turn lay behind; a solid piece held the person
there from 3305.88 s. At 3823.4 s the person walked four seconds at a facing that took them away from a turn said `to
the left` (its distance grew from 517 to 588 units) until the way gave way to one 361 units longer whose next turn lay
692 units behind. At 3895.3 s a rock (the person saw it) held the person at 3894.26 s and the way was refused 33 units on by it; its
replacement was 1,200 units longer and began 530 units back. `play_turn_passed_cut_v1` did not apply: its turn is the
shown way's next turn walked past within 400 units, and these were the first turns of a newer way (294, 692 and 530
units behind), two of them over its reach and the first with that piece across the straight walk. Its reach was not
changed (no measurement for a wider one).

**The 54th G's footbridge (read, not changed).** Replayed through the person's path to 2063 s, the line said `next
turn 1878 units ahead, bear left` and, from 2058.2 s, `next turn 276 units to the left`, `237 ...`, `217 units to the
left, then turn right`, with no narrow crossing: the way shown then was not found narrow anywhere near (its narrow
stretches are looked for along its own points, `Walker::narrows_from`). The person held W 3.7 s straight on from 2056.8
s, did not turn left, and the way asked again from 223 units off it at 2059.1 s found the footbridge (`narrow crossing
522 units to the left, line up 223 units to the left`), 0.2 s later dropped again as the person walked on off it, then
`turn back`; the feet went down by the creek from 2060.0 s. The session's line came at 2058.6 s, the same way. So G's
cue came late: it came only with a way that passed over the boards, after the person had walked past the turn before
it; L lined up because its way passed over them from far back. A wider reach or angle for the cue would not have made
it speak earlier.

**The 54th's records.** Replayed headless on this round's build with their sessions' presets, the G, L and F records
give the sessions' outputs (6 of 7 files byte for byte, `play.txt` the same without timings; last stages 2257.3,
2423.3 and 2740.4 s); with the round's preset the same (it adds no switch). Read along its record the 49th L's words
are row for row round 56's (`narrow crossing 591 units ahead` at 2042.2 s, `here` from 2118.2 s). The window at the
fork's later start (the 54th F's record): footprint 3584 MB at ready (3299 to 4542 MB during the hand-over), peak
4653 MB.

**Every hold at a gate (the fifty-eighth round).** The 55th G's person met five holds at the town's two garden
gates (run seconds; the session's report reads about 6 s later on its own clock). Replayed in the window through the
person's path (`look57.sh`, the record's commands up to a second, then the same record's commands as a synthetic
person), round 57's build draws what the session read: at the yellow gate open, held by its hinge post (2193.3 s),
`blocked - ahead (a door) - go round on the left, then next turn 533 units to the left`; at the blue gate open, on its
leaf's face (2571.2 s), `step 110 units aside on the right, through the gate, then ...`; at the blue gate's free end
(2648.6 s) `go round: next turn 689 units to the right`; at the blue gate shut (2793.7 s) `go round: next turn 622
units behind you`; at the yellow gate shut (2875.2 s) `go round on the left, then ...`. Three things stood behind
them.

- *A step said as a quarter turn that was not one.* Read headless along the record, the blue face hold stood 36 units
  along the gap's line from its middle and 97 across it, facing nearly along the line and turned 25 degrees off it:
  `step 110 units aside on the right` was the straight distance to the gap's middle said as a step to one side. A
  person turns a quarter turn for `on the right` (the session's person turned right for 990 ms at the arrow keys' 90
  degrees a second and walked about 110 units); walked so by the walker's own keys from the hold, the step crosses
  the line 48 units along it from the middle, beside the hinge post and outside the gap's clear width (62 units each
  side less a radius and 6 units, 40), not in front of the gap (`gap old words walked` in the record walk's notes,
  `FO4_ROUTE_WALK_GAP_TRACE=1`). Under `--play-door-gap-bearing` (`play_door_gap_bearing_v1`, viewer
  words, in the play preset; needs `--play-door-gap-aside`) the step is said as a turn in eighths of a full turn from
  the facing (`bear` 45 degrees, `turn` 90, `turn sharp` 135, `turn back` 180; `walker::gate_turn_class`) and the
  units walked along that bearing, measured on the ground from the feet, to a point in front of the gap's middle (on
  the feet's side of its line, 40, 70 or 20 units and the walker's radius off it, within the gap's width less a radius
  and 6 units: `walker::GAP_FRONTS`, `GAP_INSIDE`), then the turn in eighths nearest square across the line, through
  the gate: `the gap: turn sharp right, walk 40 units, then on through the gate`. It is said only when the walker's own
  keys, from the feet, walk exactly what is said (the said turn, the said units, the said second turn, then on 40
  units and a radius past the line) and end past the gap's line within its width without a fall
  (`Walker::gap_bearing`). Where no bearing walks from the feet, a back-off with the back key of 30 or 60 units
  (`GAP_BACKS`) comes first, else a first leg away from the gap's line of 80, 140 or 200 units (`GAP_PRE_WALKS`): the
  yellow gate's hold stood in the pocket between the open leaf and the fence beside the hinge, the leaf across every
  straight way to the gap, and was answered `go round on the left`. The words are said again from a new facing
  (`words::kept_words`); a back-off or a first leg said from a facing turned more than 45 degrees gives the gap's units
  and side alone. `words::reading` reads the turns and the walk.
- *The way round never asked for a slide's hold.* At the blue gate's free end and shut, the person slid along the
  leaf: the walker's own hold began again every few ticks while the slide's hold (`walker::Slide`, half a second keyed)
  was what the held cue said. At the run's slices the hold standing was a quarter second old, the window kept as its
  last hold that same young one (`Seen::note_held`), and no way round was asked (the window's log, `play: way round at
  ... not asked`, measurement only since this round). Since this round the window keeps as its last hold only one
  that stood half a second, and a hold standing younger than that gives way to it (`words::answered_hold`; a viewer
  defect fix: the window failing to say what `play_door_gap_open_leaf_v1` and the rules below already say, no switch of
  its own).
- *A shut gate the person can open.* Both shut gates were shut by the person's own E and stopped W with `E open Gate`
  on the screen. Under `--play-door-shut-open` (`play_door_shut_open_said_v1`, viewer words, in the play preset; needs
  `--play-door-gap-aside`) a hold by any part of a door held shut by its leaf as stored whose activation by the person
  opens it (`Walker::door_opens`: closed by the person under the toggle and not left as it stands under
  `play_door_toggle_blocked_unchanged_v1`, or named by `--play-activate-opens` and not blocked by the run), from either
  side, with the feet within the gate's frame (`play_door_gap_open_leaf_v1`'s reach about the leaf's line,
  `Live::shut_gap`), is told `press E to open it` and nothing after; when the objective aid's way from the feet does not
  cross the leaf's line, `press E to open it, but the way does not go through this gate:` and the way's piece
  (`words::blocked_with_way`).

Tests `walker::tests::a_gate_s_step_is_a_bearing_and_units_a_person_walks_through` (a made-up gate, the walker on its
open leaf's face facing 25 degrees off the line: the words walked as read put the walker in front of the gap and
through; the old step walked as read does not), `walker::tests::a_hold_by_the_post_past_the_gap_s_end_is_told_a_step_that_walks`,
`walker::tests::a_hold_in_the_open_leaf_s_pocket_is_told_a_way_round_the_leaf`,
`walker::tests::a_shut_gate_the_person_opens_is_told_to_open_it`,
`words::tests::a_young_hold_gives_way_to_the_slide_s_hold_the_cue_says`, and through the line the window draws
(`hud::held_line` with `words::go_round_answered`)
`hud::tests::the_drawn_line_answers_a_slide_at_a_gate_with_the_gate_s_words`.

**The way that changes under the person (the fifty-eighth round).** Round 57 read the 54th F's three `turn back` lines
as ways changed under the person. Two pieces of the line now say more.

- Under `--play-way-changed` (`play_way_changed_said_v1`, viewer words, in the play preset), when the shown way gives
  way to a newer answer for the same aimed point and the line then says its next turn lies behind, for 8 s and within
  400 units of where it changed (`words::WAY_CHANGED_SECONDS`, `WAY_CHANGED_NEAR`) the line says so before the turn
  with why in a word: `way changed (ahead is closed): turn back, ...` when the shown way's check was refused or the
  walker held, `way changed (off the way): turn back, ...` when the feet stood more than 96 units off it
  (`route::KEEP_OFF_WAY`), nothing more otherwise (`words::way_changed_said`, `words::aid_words`; the window and
  `route_walk` keep the reason where the shown way gives way). `words::reading` and `words::first_piece` read past the
  lead, so the sloppy person's walks are not changed by it.
- `bear left` and `bear right` are said for a place 15 to 45 degrees off the facing (`words::cue_side`); from 45 on the
  line says `to the left` or `to the right`, which a person takes as a quarter turn. The 55th F's person read `next
  turn 1334 units to the right` (3759.5 s of the run) for a turn 51 degrees to the right, turned a quarter turn (the
  facing from 251 to 160 degrees), then read `ahead, bear left` and `to the left` for 4 s while walking, and walked the
  1,318-unit leg about 40 degrees off it up the ridge's shoulder; over that leg 39 degrees off is about 830 units off
  the turn. Under `--play-long-leg-bearing` (`play_long_leg_bearing_v1`, viewer words; off by default and not in the
  play preset) a next turn 1000 units or more away (not the way's end) lying 45 to 67.5 degrees off the facing is said
  `ahead, bear left` or `ahead, bear right` (`words::long_leg_side`, `LONG_LEG`, `LONG_LEG_BEAR`); read along the 55th
  F's record the line at 3759.5 s becomes `next turn 1334 units ahead, bear right`. Measured and not taken: with it in
  the preset the fork's ten sloppy walks gave a median of 224.4 s, 7 `turn back` reads and 4 falls over 150 units
  (round 57: 213.3 s, 8, 2); the sloppy person reads `bear` as a turn of 30 degrees and walked such legs off them
  (seeds 1, 8, 9 and 10 part from round 57 at the first long leg said `bear`).

Replayed in the window through the person's path, the 55th F's line at 3778.5 s is now `way changed (off the way):
turn back, next turn 349 units behind you, then turn right` (round 57's build: `turn back, next turn 351 units behind
you, ...`; the session read 354 at 3778.4 s) and the 54th F's at 3823.5 s `way changed (off the way): turn back, next
turn 692 units behind you, then turn right` (the session's 3823.37 s line, word for word after the lead); read along
the 54th F's record headless, its 3305.97 s line is `way changed (off the way): turn back, next turn 294 units behind
you, then sharp right`. The 3895.28 s line was not met again (the replay's way was held at the rock and said `held 104
units behind you, pass it on the right`).

Ten sloppy walks each with the round's preset: fork 10 of 10, median 213.3 s, `turn back` 8 times, 2 falls over 150
units; lift 10 of 10, median 113.4 s, 2 falls (round 57's numbers; the changed way's lead is read past, and the fork's
arrival seconds are round 57's seed for seed).

Tests `words::tests::a_way_changed_under_the_person_says_so_before_turn_back`,
`words::tests::a_long_leg_s_turn_near_the_facing_is_said_as_bear`.

**A narrow crossing after the next turn (the fifty-eighth round).** The 54th G's way shown from 2042 s did hold the
footbridge as a narrow stretch, 352 units past the turn the line named (`narrow kept` in the record walk's notes,
`FO4_ROUTE_WALK_DUMP=1`); `words::narrow_after_turn` counts its 600 units (`route::NARROW_SAID_WITHIN`) from the feet
with their distance off the way added (`route::hold_ahead`), and the person, walking straight on 146 units off the
way as it bent, had it 628 to 683 units on: the line said `next turn 237 units to the left, then turn right`. Under
`--play-narrow-next-leg` (`play_narrow_after_turn_leg_v1`, viewer words, in the play preset) a narrow stretch whose
entry lies past the next turn and within 600 units of that turn along the way is said with the turn, however far the
feet are (`words::narrow_next_leg`): `next turn 729 units ahead, bear right, then narrow crossing 352 units on` from
the second that turn is first named. How the way turns after the turn, when the line says it, is kept before the
crossing (`..., then turn right, then narrow crossing ...`): said in its place in a first try, the lift's ten sloppy
walks went from 113.4 to 114.2 s (seeds 2 and 10 lost the `then turn right` they read; the fork's were unchanged). Test `words::tests::a_narrow_crossing_on_the_leg_after_the_turn_is_said_with_it`.

Replayed in the window through the person's path with this round's build and preset, the 55th G's five gate holds
now read: at the yellow gate's hinge post (2193.5 s) `blocked - ahead (a door) - the gate's gap is 80 units ahead, but
the way does not go through this gate: next turn 533 units to the left`; on the blue leaf's face (2571.2 s) `... - the
gap: turn sharp right, walk 40 units, then on through the gate, then next turn 729 units to the right`; at the blue
free end (2648.8 s) `... - the gap: turn right through the gate, then next turn 670 units to the right`; at the blue
gate shut (2793.8 s) `... - press E to open it, but the way does not go through this gate: next turn 629 units behind
you`; at the yellow gate shut (2875.2 s) `... - press E to open it`. Along the 54th G's approach to the footbridge the
window says from 2041.4 s `next turn 729 units ahead, bear right, then narrow crossing 352 units on`, and still with
the turn at 2058.6 s (`next turn 217 units to the left, then turn right, then narrow crossing 352 units on`).

**The 55th's records (the fifty-eighth round).** Replayed headless with their sessions' presets the 55th G and F and
the 54th L records give the sessions' outputs (6 of 7 files byte for byte, `play.txt` the same without timings; last
stages 2006.1, 2740.4 and 2423.3 s); with this round's preset the tracks and timelines are the same and `play.txt`
differs by the four new switch lines (the switches change words, not the run). Read along its record the 49th L still
reads `narrow crossing 591 units ahead` at 2042.2 s and `here` from 2118.2 s. The window at the fork's later start
(the 54th F's record): footprint about 3940 MB at ready (3320 to 3980 MB during the hand-over), peak 4423 MB. The
opening's room: the shots at 0, 30 and 60 s byte for byte round 57's.

### The deck's side, a gate's words keyed as a person reads them (the round-59 step)

**The large wooden deck's falls (the fifty-ninth round).** The fork's sloppy walks fell twice in ten seeds since
round 55, at seeds 5 and 10, off the deck's north edge near the corner where the way turns off it toward the ramp
down (432 and 467 units), and the deck walk's seed 2 fell twice (134 s). Walked again with the way's points written
(`FO4_ROUTE_WALK_DUMP=1`), each fall follows the line the person read just before it. Seed 10 read `next turn 161
units to the right` for a turn 48 degrees right of the facing, turned a quarter turn (the side words' turn,
`words::READ_SIDE`) and walked 229 units (a turn's distance over by 42 %): that walk leaves the deck about 200 units
on, past the 161 units that the round-53 look along the quarter turn (`Edges::quarter`) covers, and no other look
falls. Seed 5 read `drop ahead, next turn 212 units ahead, bear left` for a turn 55 degrees left (said `bear` near a
drop since round 53), bore 30 degrees and fell 80 units on, while the walks along the turn's own bearing and 20
degrees either side of it stay on the deck. Deck seed 2's second fall followed `312 units behind you` (the guided
way's end): turned about, the person walked 87 % past it and off the deck's far end; the way's end had no drop words.
Its first fall follows `next turn 724 units ahead, drop past it`, read while already walking: the sloppy person keeps
the press length it planned before the drop words (`route_walk`'s `walks on`), so no word of the line reaches it
there; that fall stays. Neither the way's corners nor the walker's steering nor the edge's collision is at fault: the
corner stands on the deck, and the walker goes where the keys send it.

Under `--play-drop-literal` (`play_drop_literal_walk_v1`, viewer words, in the play preset) the drop words are read from
the walk the line's own side words say (`words::edges_with`, `Literal`): for a turn 15 to 135 degrees off the facing,
the facing turned 30 degrees toward it and turned a quarter turn, each walked by the walker's keys as far as twice
the turn's distance (`LITERAL_OVER`); when the walk of the words said falls and the other's does not, the other side
words are said (`to the left` from 30 degrees off, `ahead, bear left` up to 90), else, when it falls only past the
turn's distance, `drop past it`; past the way's end, `N units <side>, drop past it` (`words::reading` reads it, and
the sloppy person walks no more than a tenth over). Seed 5 now reads `drop ahead, next turn 212 units to the left`
where it fell, turns a quarter turn and stays on the deck; seed 10 parts from round 58 earlier (3358.4 s: `next turn
325 units to the left, drop past it` where round 58 said `ahead, bear left, drop past it`: the bear's walk falls) and
near the corner reads `next turn 279 units ahead, bear right, drop past it`. Ten sloppy walks each with the switch
(round 58's preset plus it; the round's whole preset gives the same reads at the seeds tried, fork 2 and 5, lift 6,
deck 2): fork 10 of 10, median 213.3 s, no fall over 150 units (round 58: 213.3 s, 2 falls), `turn back` 10 times (8);
lift 10 of 10, median 113.4 s, 1 fall (113.4 s, 2); deck 10 of 10, median 25.8 s, 2 falls in 2 walks (the deck preset
of this round without the switch: 24.4 s, 2 falls in 1 walk). Deck seed 2 takes 58.1 s with 1 fall (134.3 s, 2);
seed 9, which did not fall before, now falls: told `next turn 308 units ahead, bear left, drop past it` where round
58 said `to the left` (the quarter turn's walk falls), it bore left and came to the edge, then turned a quarter turn
and one look step more for the guided end said `282 units to the left` and stepped off at once. Saying the end's own
side words from the literal walks did not change that read (both walks fall there) and was not kept. Test `words::tests::the_drop_words_read_the_walk_the_side_words_say`
(fails without the fix: run so).

**A gate's words a person can follow (the fifty-ninth round).** `Walker::gate_keyed` keys a gate's words as a person
reads them (`words::gate_keys`: `bear` 40 degrees, `turn` and `turn sharp` a quarter turn, `turn back` 180, each
`walk N units` the forward key held for the time N units take at the walking speed, then the forward key held for
120 units' time through the gate), the walker's own ticks from the feet; it passes when the keys cross the gap's
line between its ends during the hold through the gate (not before) and end a radius past it, or, for a gap the way
does not go through, when they come to the gap; never with a fall. `route_walk` prints it at each hold of an open
gate (`FO4_ROUTE_WALK_GATE_KEYED=1`). Along the 56th G's record with its session's preset all five holds of the report
fail: at the blue gate's leaf (2244.7 s of the run) `the gap: turn sharp right, walk 70 units, then bear left through
the gate` keyed moves the person 135 units on the first walk (the person moved 145): seven of the fourteen ticks
climb an edge of the ground by the walker's step a radius ahead (16 units a tick where the key gives 5; the
controller's step-up, `fo4_walk::controller`), which carries the person across the gap's line before the turn said,
and `bear left` then leads away on the far side; at the yellow gate (2521.5, 2601.3 s) `the gate's gap is 80 (90)
units ahead` keyed moves 0 to 3 units against the leaf (the person: 0 to 3); at its free end (2661.8 s) the words
keyed end short of the gap. At the blue latch side (2441.5 s) round 58's words keyed pass in this replay; the person's
own keys there were two presses, not the words'.

Under `--play-door-gap-keyed` (`play_door_gap_keyed_v1`, viewer words, with `--play-door-gap-bearing`, in the play
preset) the step is said only when its own words keyed so get through (`Walker::gap_bearing`): turns in quarters and
bears only (`keyed_turn_class`, no `turn sharp`), and the units of a walk are the forward key's (the ground's own
first, then fewer in tens, then up to 20 more), since a climb by the walker's step carries the person farther than
the key's time at the walking speed; a gap the way does not go through is said only when its words keyed come to it,
else the hold is answered as any other. Along the same record: the blue leaf (2244.7 s) `the gap: turn right, walk 20
units, then on through the gate` (keyed: 64 units on the first walk, through on the second), from 2244.2 s `back off
30 units, turn right, walk 40 units, then on through the gate`; the blue latch side (2441.2, 2441.5 s) `turn right,
walk 50 (40) units, then on through the gate`; each passes. The yellow gate's holds (2521.2 to 2661.8 s) now read
`go round on the left` with the way's piece (the bypass the 56th's person took to the street). The shut gates keep
`press E to open it`. The step-up's longer move is the walker's, unchanged here. Tests
`walker::tests::a_gate_s_words_get_a_person_keying_them_through` (fails without the switch: run so),
`words::tests::a_gate_s_words_as_a_person_keys_them`.

**The F replay's last stage (the fifty-ninth round).** The 55th and 56th F replays both report their last compared
stage at 2740.384 s although the sessions ran to 4110 s: the later start hands over at 3206 s, every stage the run sets
comes before (the last at 2740.384 s), and from 3206 s on the run's timeline holds only the player's rows (the walk
to the deck sets no stage, starts no scene, changes no objective). The replay compares whole files, the track to its
last row (4093.9 s): expected, not a defect.

### The side round an open leaf, a shut gate keyed, people that play their clip (the round-60 step)

**The way round answered a slice before the cue (the sixtieth round).** The 57th G's person, held at the open yellow
gate's free end and face, read `go round` with the way's next turn and no side to walk round the leaf, where the hinge
said `go round on the left`. The window's own log of that session says why: the window asks the way round only at the
run's slices (`--play-slice 0.25`) and only for a hold half a second old (`hud::HELD_SECONDS`), while the held cue comes
up on the window's clock. At the free end the slices saw the hold 0.23 and 0.48 s old, the key was let go before the
next, and the window kept no last hold (`Seen::note_held` keeps only a hold half a second old), so nothing answered it
while the cue lingered with the way's piece alone; at the face the first answer came a slice after the cue. `route_walk`,
which asks every tick, answers every one of these holds `go round on the left`. Under `--play-held-answer-early`
(`play_hold_answered_before_cue_v1`, viewer words, in the play preset) the window answers a hold, and keeps it as the
last one, once it has stood the cue's half second less one slice (`words::answer_held_seconds`); the run is unchanged.

**The way round keyed.** `Walker::gate_keyed` now also keys `go round on the left` (or `right`, after `back off N units`
when said; `words::round_keys`): a quarter turn to that side, the forward key for `KEYED_ROUND_ASIDE` (200) units' time,
a quarter turn back, `GO_ROUND_ON` (160) units on; it passes when each walk gains three quarters of its units without a
fall. Along the 57th G's record (`route_walk`, `FO4_ROUTE_WALK_GATE_KEYED=1`) it passes at every hold of the open yellow
gate: hinge, free end and face (24 of 24 rows).

**A shut gate keyed (measurement).** With `FO4_ROUTE_WALK_RECORD=1` and `FO4_ROUTE_WALK_SHUT_KEYED=SECONDS`,
`route_walk` ends the record's input at that second, holds W into what is ahead and, once held by a shut gate whose
line says `press E to open it`, keys E, then W half a second later for `through the gate`'s time, and says where the
feet end against the gate's line (`shut keyed:` rows). Along the 56th and 57th G records: the yellow gate passes (the
feet end 131 units past its line, within its ends); the blue gate fails in both (57th: the gate opens, the keys move the
feet 0 units; 56th: the door stays shut by the held doors' reading and the walk crosses the line 17 units past the
gap's end). Not changed this round.

**The lift disk's underside (not settled, left).** One frame about half a second after the change of space in window
replays of the 39th B (`The lower end of the first lift ride`); no window replay of that record was made this round.
Found and fixed in round 62 (`The lift disk's underside, found`).

### The blue gate shut, keyed again (the round-61 step)

**The check read where the feet end, not where they cross.** Round 60's shut-gate keyed check (`route_walk`,
`FO4_ROUTE_WALK_SHUT_KEYED`) passed a walk only when the feet ended a radius past the gate's line and between its
ends. A person who keys E and then W from where the line leaves them walks through at a slant, so after 120 units the
feet end beside a post even when they went through the gap. Along the 58th G record, at the porch-side hold (the
record's 2831.5 s, the report's 2838.0) the key meets the gate at 14 units, E opens it (the held doors' reading says
so) and the walk crosses the line 46 units from its middle (the gap's half is 62) and ends 144 units past it, 95 along:
round 60's reading failed it. At the driveway-side hold (record 2993.1 s, report 2999.6) the key meets the gate at 22
units, the walk crosses 53 units from the middle and ends 115 past it, 85 along. Since round 61 the check passes a walk
that crosses the line between the gap's ends (`words::gap_crossing`) and ends a radius past it, and says what the key
met; both 58th holds pass. The person of the 58th G pressed E at 2992.7 s with nothing in reach, then walked into the
shut gate; from the hold the open prompt (22 units) was in reach. The check's line that said `door held open`
printed the held doors' reading of whether the door's box stands: it now says so. Measurement only; the run is
unchanged.

**The 57th G's hold still fails, for another reason.** At its driveway-side hold (record 2860.8 s, facing 206, 17 units
off the line, pitch -18) the key meets nothing: the activation ray from the eye misses the shut gate, so E opens
nothing and the walk stays held (crossed: never). The line says `press E to open it` there although no prompt shows.
Not changed this round (time-boxed): whether the ray passes over the gate's top or between its pickets at that
facing, and whether the line should name where to look or the reach should take the holding door, are next.

### The blue gate shut, where to look (the round-62 step)

**Why the key met nothing.** The shut-gate keyed check now also says, when the key meets nothing, the eye, the look,
what the ray meets farther and which facings meet the door (`route_walk`, `FO4_ROUTE_WALK_SHUT_KEYED`). At the 57th
G's driveway hold (record 2860.8 s) the eye stands 17 units off the gate's line looking 205.8 degrees, pitch -18.4,
reach 150; that ray passes through the gate between its parts and meets another reference at 387 units. Of the 181
facings 90 degrees each side at that pitch, 162 meet the door within the reach; the 19 that do not run from 17
degrees right to 1 degree left of the person's facing, around it. At pitch 0 none does (the ray passes over the
gate). At the 58th's two holds the person's own facing meets it (14 and 22 units).

**The line says where to look** (`Walker::gate_aim`, `GateStep::aim`, a viewer policy of the line's words; the run is
unchanged). When the walker is held at a shut gate the person opens and the ray from the eye as it looks now meets
no part of the gate within `--play-reach`, the line adds the least turn (whole degrees, left first of equal turns, up
to 90 each side) whose ray at the same pitch meets it: `press E to open it (look a little left to it first)` (a turn
of up to 22.5 degrees; `look left to it first` beyond). The keyed check turns as the line says before E. At the
57th G's hold the line says `look a little left` (2 degrees), the key then meets the gate at 26 units, E opens it and
the walk crosses the gap's line 35 units from its middle: it passes. The 58th's two holds say nothing more and pass
as before (14 and 22 units; crossings 46 and 53 along).

### The lift disk's underside, found (the round-62 step)

**What was drawn wrong.** In a window replay of the 58th G record the change of space of the first descent comes at
906.934 s (feet 1449.5 in the lower space). At 907.200 s (feet 1336.6, eye 1456.6) the eye looks along the top of a
disk with the lift's floor markings at about its own height, and no rider is seen; at 907.467 s (feet 1284.4, eye
1404.4) that disk's underside is over the eye; from 907.734 s the riders stand round the eye and a ribbed underside
hangs above, rising away. The disk part that carries the walker is drawn where the run puts it: a measurement trace
(`FO4_VIEW_PLATFORM_TRACE=FROM,TO`, the window's log; also each platform skinned draw skinned again) gives its motion
-112.8 at 907.200 s and -165.1 at 907.467 s, the feet's own drop from 1449.5 (112.9 and 165.1). The other disk was a
second drawing of the same platform: the play window's cast (`--skinned-models-own-nodes`,
`model_skinned_own_nodes_every_placement_v1`) adds every placement refused for its skinned shapes, and the named
platforms of the new space are such placements, so their skinned shapes were drawn once more at their stored place
(the disk's height at the change of space), not following any part. A drawing fault of ours, not the data: with the
cast's addition off the frame at 907.467 s shows the riders and no underside.

**The fix.** With `--draw-platforms`, the play cast leaves the named platforms to the platforms' drawing
(`timeline::left_to_platforms`; the log says `named platforms left to the platforms' drawing`). On the same replay the
frames at 907.200 and 907.467 s show the disk's markings under the eye and its riders, and the end of the descent
(917.7 s) the riders on the disk at the shaft's foot. No rule: what is drawn is the same platform once instead of
twice; the run is unchanged.

## The local files from the person's own data (`play_setup`)

The play reads a local argument file, a manifest and the run's new-game switches file, all of which name game records,
which the repository never keeps. `play_setup DATA OUT` (`crates/fo4-play/examples/play_setup.rs`, `setup`;
`scripts/windows/setup.ps1` on Windows) writes them from the person's own `Data` folder into OUT, which must lie
outside the game's folder and outside any Git repository. It reads the folder and the records only; the same data
gives the same bytes. Every line of the earlier hand-made files was classified by where it came from: (a) a rule over
the data that names no record, (b) a pending rule or an assumption of ours that names no record, (c) chosen by hand
with no rule found. (a) and (b) are written, (b) each under a label naming its rule or saying it is ours; (c) is not
written and no id of it is kept anywhere (no table, no hash): `MISSING.txt` says what each item is, why the data does
not give it and what the play loses, and the local file carries a `# missing:` line for it, which
`scripts/windows/play.ps1` refuses to start with.

- **The manifest**: the game's fixed masters (`fo4_core::Game::fixed_masters`) the folder holds, in that order, each
  with the archives named after it (`<master without .esm> - <part>.ba2`), a master's parts in byte order of their
  lower-case names; voices of another language than English, every other archive and plugin (Creation Club content,
  mods) and loose files are left out and listed in `setup.txt`. The set and the order are our rule, not the game's
  (its own archive lists are in its configuration files, not read). A DLC master that is absent is listed and its
  archives are not mounted; a record made with it will not replay the same. Refused with a reason: no base master, a
  master whose header is not form version 131 with `HEDR` 1.0 or 0.95, an archive of another version than 1 (unless
  `--accept-unmeasured`: the reader reads 7 and 8, no run was measured on them), a language other than English.
- **The run's switches**: the 78 entries of the earlier file that name no record (66 readings that are pending rules
  of `spec/hypotheses.tsv`, each labelled with its rule and, where it carries a number of ours, saying so; 11
  assumptions labelled as ours, not the game's; one report), in the earlier file's order (a test checks that every
  rule named is pending), and the lines one rule over the
  records gives: every quest one of whose stage log entries carries a condition of function 70 (the player's sex,
  read with `--assume-player-sex`, `cond_fn_70_player_sex_v1`).
- **Not written** (11 items in `MISSING.txt`): the opening's start (`--then QUEST:0`: no record starts that quest, the
  executable does), the start cell and pose and the run's track (named only by that quest's own script), the end of
  character creation, the time-scale global, the player's base and the greeting-distance setting (picked by the
  executable by editor id), the furniture graph's sit events, the person's timed acts and their gates, the animation
  and graph events written at seconds, the dialogue choices and the robot quest's line read by the player's sex (no
  rule found that keeps the quests whose reading retimes the opening apart from the others), the actors' moves, the
  named platforms and the activate-opens and activate-person references. Without the start and the track the window
  cannot open and `play_run` cannot run; the run also refuses some written switches without the engine-picked records
  (`MISSING.txt` says which).

Measured on the Mac's and the Windows machine's data: see `docs/next-steps.md`, the Windows step 4.

## Jumping to a situation (`--play-situation`, a test aid)

A situation file puts a run at a place and a state without playing up to it. **It is a test aid, never game
behaviour**: nothing a jumped run shows may be read as what the game does there, and every output says it was
jumped. The format (`fo4_play::situation`, version 1; `examples/synthetic.situation` is a synthetic example):

```text
osp-situation 1
# one directive a line; # starts a comment
label TEXT                  a name, shown in the JUMP lines
start SPACE X Y Z HEADING   the start (the track's one point); HEADING in degrees, 0 along +X, 90 along +Y
cell CELL                   the window's start cell (else SPACE)
stage QUEST N               a stage forced from outside any script, in the file's order
item HOLDER ITEM N          an item count (HOLDER: player or a reference)
av HOLDER AV N              an actor value
level N                     the player's level
actor REF SPACE X Y Z       a placed actor moved there at second 0
global GLOBAL VALUE         a global's value
perk PERK                   a perk the player has
faction REF FACTION RANK    a faction rank
lock REF LEVEL / unlock REF a lock
weather WEATHER             the weather
hour H                      the game hour
seek RECORD SECONDS         a later start in a recorded input
read WHAT ...               a read-out for the real game's console (the measuring harness)
```

A record is `plugin:XXXXXXXX`, optionally `/EDITOR_ID` (the console takes editor ids for cells and actor values);
a quest is its editor id, as `--then` takes it. A file names game records, so it lives outside the repository,
like the local argument files. At most 64 KiB and 4096 directives; an unknown directive, a bad number or a second
`start` is refused with its line.

What each directive does in the engine today, in the file's order:

| Directive | In the run |
| --- | --- |
| `start` | every `--track` of the switches is replaced by a one-point track (`jump-track.txt` in the output folder): the start; the window starts in that space at that point, facing the heading |
| `stage` | `--then QUEST:N` (after the start jobs, in order) |
| `actor` | `--assume-actor-at REF SPACE X Y Z@0` |
| `item` | **applied** when the run's switches give `--player-base`: `--set-item-count HOLDER ITEM N` sets the inventory model's count (spec/items.md), and the jump adds `--inventories` when the switches lack it; else **not applied** (the line says why) |
| `av`, `level` | **applied** when the run's switches give `--player-base` and the six `--actor-value-role` lines: `--set-actor-value HOLDER AV N` and `--player-level N` set the actor-value store's base and the player's level (spec/actor-values.md), and the jump adds `--actor-values` when the switches lack it; else **not applied** (the line says why) |
| `cell` | the window's start cell; headless, nothing |
| `perk` | with `--perks` among the run's switches, `--set-perk player PERK` (the perk model's `AddPerk` at the start, [perks.md](perks.md)); without it **not applied**, with the reason |
| `global`, `faction`, `lock`, `unlock`, `weather`, `hour` | **not applied: no such state yet**; each is reported, none dropped in silence |
| `seek` | not applied: the window's own `--play-keys-after RECORD --play-from SECONDS` give a later start |
| `read` | nothing (counted in one line): the real game's console reads it; the engine's outputs hold its own answer |

The JUMP lines (each one line, no tab): `JUMP test aid, not game behaviour: situation NAME sha256 HEX (LABEL)`,
then `JUMP forced: LINE -> SWITCHES`, `JUMP caller answer: LINE -> SWITCHES (why)`, `JUMP applied: LINE -> SWITCHES (why)`,
`JUMP window: LINE (why)`,
`JUMP not applied: LINE (why)`, `JUMP model: SWITCH (why; added when the run's switches lack it)` for each model
the jump turns on, and `JUMP read-outs: N ...`. They head `play.txt`, the quest reports
(`quest-run-*.txt`), `play-track.txt` (as `#` lines) and the timeline (as `#` lines after its first line, which
timeline readers skip). The window's title starts `JUMP NAME (test aid, not game behaviour) |`, after the
`MEASURED preset: ...` part with `--measured` and, once the person's input is over, after the saving state
(viewer policy since W2: a title bar shows its start).

- Headless: `play_run MANIFEST INPUT [play options] --play-situation FILE OUT -- SWITCHES`; the situation counts as
  a play option, so `replay.ps1` passes it again. A run without `--play-situation` writes the
  same bytes as before (checked on a record of 537 s).
- Window: `fo4-view ... --play-situation FILE` with `--play-keys` or `--play-input`. On Windows,
  `scripts/windows/play.ps1 -LocalArgs FILE -Situation FILE` copies the file into the session's `situation\`
  folder under its own name, so the title and the outputs name the file given (sessions from before W2 hold
  `situation.txt` and replay as they are: `replay.ps1` reads the path from the session's `local.args`).
- With `play_setup`'s files: a situation's `start` gives what `MISSING.txt` item 2 stands for (the start cell, eye,
  look and the run's track), so `play.ps1 -Situation` does not refuse that `# missing:` line and gives the window
  the situation's cell; it still refuses for items 10 and 11 (the named platforms, the person's doors), which no
  directive gives. `stage` lines can stand for item 1 (the opening's `--then QUEST:0`) and item 3 (character
  creation's end) by naming those stages. All of these then come from the file as test aids, not from a rule over
  the data. Item 4 (three records the executable picks) is not a directive: the run still refuses the lines that
  need it (take them out, as `MISSING.txt` says); with them out, `play_run` ran a jump on the Mac's generated
  manifest and switches (129 stages in 40 s standing still).
- The models a situation's lines need: `item` needs the inventory model (`--inventories`, which needs
  `--player-base`), `av` and `level` the actor-value store (`--actor-values`, which needs `--player-base` and the
  six `--actor-value-role` lines). `play_setup` writes none of them: `--player-base` and the roles name records no
  rule over the data picks (`MISSING.txt` items 4 and 12), and turning a model on for every play would change the
  opening's runs. So the jump decides from the run's switches: with what a model needs, it adds the model's switch
  (one `JUMP model:` line) and applies the lines; without it, it applies none of them and their `JUMP not applied:`
  lines name what is missing. A situation with `item`, `av` or `level` lines therefore runs with `play_setup`'s
  files as they are, and applies those lines once the person has added items 4 and 12.

The real game: the measuring harness (`osp-f4se-measure`, `tools/situation.py`, experiment `JUMP`) turns the same
file into console commands (`coc`, `player.setpos`, `player.setangle`, `setstage`, ...; the read-outs as `getstage`,
`getquestrunning`, `player.getpos` ...). The console's angle is assumed to be `(90 - HEADING) mod 360`, not measured.

## The measured preset (`--measured`)

One switch of `quest_run new-game` (and so of `play_run` and the window, whose run switches it joins) turns on
every rule the registry (`hypotheses.tsv`) marks `supported` that has a switch, and the switches those rules need;
never a `pending` rule, nor an `observed` one (seen in the running game, its model written after the data, awaiting
a confirmation run with the model fixed beforehand) (`fo4_vm::preset`). A `supported` rule the owner has not yet let the
preset answer with stays held as if pending (`preset::WAITING`, empty today; CF9's global set at run time left it,
one rule more on and one fewer held). It is a switch rather than an argument file because the set is read from
the registry when the run starts: a rule that becomes `supported` turns its switch on in the next build without an
edit, and a file of switches would be a hand list that drifts.

- **What it turns on.** `fo4_vm::preset::ENTRIES` says, for each switch of the models (the actor-value store, the
  inventory model and its readings, the damage model and its readings, the conditions state step's
  `--cond-fn-N`, C1's readings, the base readings of the run state, AL1's readings of the alias search, AL1's
  quest starts and globals), the rules it turns on and the switches it needs. A switch with a `supported` rule is
  on, and so is every switch it needs, closed. With today's registry (107 `supported`, 10 `observed`) and every
  value only the caller gives: 79 rules on, by model actor values 10, inventories 11, damage 7, conditions state
  step 10, C1 readings 3, base readings 5, alias search 3, effects 15, perks 13, quest starts and globals 2; 32
  pending, observed or refuted rules held; 72 switches on (80 rules and 74 switches before 12 rules moved to
  `observed` on 2026-12-12, 70 and 64 after; CF1's confirmation run of the same day brought 5 of them back to
  `supported` and confirmed the floor of relative levels, 75 and 69; CF2's brought AM1's one draw a unit given
  directly and first-gave back, 77 and 70, and refuted IT1's sums of a container never opened; CF4's brought
  DM1's dead-at-start flag and EF1's addiction odds back, 79 and 72, the odds only with the caller's odds role; CF5's confirmed four rules that have no switch, CF3's diagonal and sneaking speeds and CF4's two container readings, and refuted CF4's reading of the current location, with no change to these counts). DM1's
  `--damage-formula-dm1` needs the caller's `--damage-settings` (the four game settings' editor IDs, which name
  the person's records): without them it stays off, one rule and one switch fewer. The 20 `supported` rules
  without a switch are the drawing side's 10 (always on in the window), DM1's energy reading (the engine does not
  know which damage type is energy, and its loss at 0 rests on the pending factor two) and DM1's death events
  (`--damage-events` needs the fight step's pending switches) (`preset::NO_SWITCH`). IT1's sums of a container
  never opened had no switch either; CF2 refuted them. M1's walk and run speeds, eye height and camera frustum,
  confirmed by CF3, are four more without a switch of the run; CF3's diagonal and sneaking speeds and CF4's two
  container readings, confirmed by CF5, four more (20 in all).
- **The walker.** Under the preset the play mode's walker (`play_run`, the window's scripted run and its keys)
  takes the measured value of each walk row the registry marks `supported`
  (`fo4_play::options::Play::walker_params`, `fo4_walk::Params::measured`): walking 92.55, running 372.98, the
  eye 120.48594 above the feet (also the window's eye over the walker), and sneaking (`walk_sneak_speed_cf3_v1`:
  205 running and 90 walking, the eye 80.48597, while the input's `sneak on` holds; without the preset the sneak
  input changes nothing). Gravity, the capsule, the step and the
  slope stay the placeholders (gravity's fall is only `observed`). A caller's `--walk-speed` or `--run-speed`
  stays the caller's (the play preset's `--walk-speed 300` is the person's pace), and `play.txt` says whose each
  value is (`walker walk_speed ... (rule, Measured|Caller|Provisional)`). The window's own walker, without a
  scripted input, keeps the placeholders and says so.
- **Held parts.** The models those rules sit in have pending parts: an inventory starts from the records
  (`inventory_start_records_v1`), the store's values start from the records (`av_base_records_v1`) and its
  natives are `av_natives_store_v1`, a hit's loss is taken off the health by `damage_hit_health_damage_v1`,
  function 359 under C1's parent reading rests on the state step's own reading (`cond_fn_359_location_v1`, the
  cell's XLCN as the current location, refuted by CF1: every answer of 359 stays undetermined), and the alias search
  under AL1's readings is `quest_alias_match_conditions_v1` with functions 561 and 562 (a searched alias's fill
  stays undetermined; the one answer given is AL1's measured case, a searched reference alias with the In Loaded
  Area bit that no candidate stood near when its quest started: empty, which needs only the candidates the
  narrowest required condition leaves, not the conditions evaluated). The preset turns those
  switches on with their pending and observed rules **held**: a value, a condition, a native's answer or change, a read-out
  that would rest on a held rule is left undetermined, as with the switch off (the store's `value`, `base_value`
  and `level`, an inventory, a condition, `IsDead`, a hit's health; a change the store's natives would make opens
  the value). A base reading the preset adds whose every rule is pending (`--player-base-object`,
  `--keywords-records`, `--global-values`, `--dead-state`) reads as off; given by the caller it stays the
  caller's. A new game's XP is 0 and its level the curve's (`av_xp_level_curve_v1`, measured), not the record's.
  A `RewardPlayerXP` follows `av_reward_xp_av1_v1` (measured). The census's own check says whether a held rule was
  relied on (its `preset` lines, `check: ...`).
- **Refused beside it**: the switches of pending rules of those models (`--item-equip-settle`, the damage model's
  pending readings, `--cond-fn-45`, `--cond-fn-67`, `--av-npc-attributes-plus-four`, the
  switches whose rule is `observed`: C1's current place (`--cond-place-current`),
  `--effect-conditions-continuous` (CF4 brought `--damage-dead-at-start-flag` and `--effect-addiction-odds` back to
  `supported`); the caller's `--set-item-count`,
  `--set-actor-value`, `--player-level`), and the effect and perk models whole (`--effect*`, `--perks`,
  `--perk-*`, `--set-perk`), every rule of which is pending. The run's other switches (the opening's) are the
  caller's, as without the preset.
- **What only the caller gives.** The models need values naming the person's records: `--player-base`, the
  store's six `--actor-value-role` lines, the damage model's `--damage-resist-av` and `--damage-settings`. The
  preset never makes them up:
  a switch whose values are missing stays off with the switches that need it, and the outputs say so
  (`MEASURED switch off: ...`).
- **Seen in every output.** The run's outputs start with `MEASURED` lines (the preset, its rules on by model, each
  rule on, each switch left off; in a track file and the timeline as `# ` comments), as a jump's start with `JUMP`
  lines; the census lists each switch on, each rule on and each rule held. The window prints a `play: measured
  preset: ...` line first and its title starts `MEASURED preset: N measured rules on, M pending held`.
- **With a situation.** A jump never turns a pending rule on through the preset: with `--measured` among the
  run's switches a situation's `item`, `av`, `level` and `perk` lines are `not applied` (what the caller sets
  rests on pending rules), and the jump adds no model switch. `play.ps1 -Measured [-MeasuredLocal FILE]` adds
  `--measured` (and the caller's lines) to the session's run switches, so `replay.ps1` replays it the same way.
  `apps/fo4-view/presets/measured-w1.situation` names no game record: the run starts at the local file's opening.
- **Without it** nothing changes: the 537 s record's replay is byte for byte the same apart from the timing lines.

## What the play mode does not do yet

- The elevators ride only those the caller names (`--play-elevator`), headless and in the scripted window;
  the window draws a named reference's parts where its collision stands (`--draw-platforms` draws them as
  stored whatever their render readiness; with `--draw-platform-skins` their skinned shapes whose bones go with
  several parts are skinned again as the parts move, the draw-gate step). The exit elevator's descent before the player reaches it is the caller's assumption
  (`--assume-graph-event`): nothing in the run's data sends it.
- The exterior's collision platform that an enable marker holds while the elevator rises (the exterior
  trigger's script disables the marker after waiting 12 s; the interpreter does not time the wait) is not
  read: the walker stands on the exterior elevator's own hatch and platform instead.
- The checkpoint's gate frame stands only with `--play-collision-static-fields` (the gate-frame step) and is drawn
  only with `--draw-static-fields` and `--draw-static-leaves` (the draw-gate step), its leaf in one of two poses,
  never swinging; the checkpoint's box has nothing to draw. A static whose collision chain a controller moves is
  still refused, and the collision of any model whose animation moves a node a body reads is not posed by the
  clock.
- Plain doors: no collision is placed for any door except, with `--play-door-open-collision`, the open pose of a
  door with its own frame (the corridor-fall step), so no leaf blocks the walker; the open state is not read, but with
  `--play-held-doors` a door the run's scripts close with its activation blocked holds the walker (the board step),
  and with `--play-held-doors-at-load` a door the person opens that stores no `ONAM` counts as closed from load
  (the door-shut step). A door's opening by a person's activation is read only for the doors the caller names.
- Doors are drawn only with `--draw-held-doors`, and only those the held doors' reading has held; the swing is not
  played (shut, then at the sequence's last key). A door whose drawn shapes are skinned to the bones its sequence
  moves is drawn as stored whatever its state (the fiftieth-session step's garden gate); since the round-53 step it
  offers no prompt and the objective aid's way leaves it out.
- Moving collision with a node (an animated door, a platform) is modelled only for the references the caller
  names (above); the live world moves only what the run moves.
- A person's keys drive `play_run`'s walker in the window (`--play-keys`), checked by the synthetic person, the
  unit tests and a tester through a desktop-automation tool (the person and way-out steps), not yet by a person
  at a physical keyboard and mouse. Of the run's caller assumptions the front door's open and the exit's two
  activations are the person's (`--play-activate-opens`, `--play-activate-person`); the earlier vault
  activations, the talks, the actor moves and the player's animation events stay timed (held until their
  stages; with `--play-action-after-offset` each keeps its offset from its stage, so a late person gets them
  spaced as the caller wrote them; with `quest_run --action-after-actor-moves` in the run's arguments the
  spouse's two moves are held until the stage that sends her, the deck step; the exit elevator's descent event
  stays at its second).
- A grid square's drawing is loaded whole by the window (the early step keeps the scene assets of one load for the next,
  the tenth-session step reads the first cell again for them and lets a cast build give way, the eleventh-session step
  keeps the files read: 0.3 to 1.4 s headless for the opening's outdoor squares; the fifteenth-session step keeps
  what a new asset's visit read, refreshes a kept file on use and keeps up to 1 GiB), overlapped with the walker's
  build since the person step; its models are still parsed and its meshes built again for each load, and nothing
  of the next square is read ahead.
- The reach of an activation, the walker's speed and its tick are the caller's; the activation key and the
  crosshair are the eye's ray (the prompt names what the ray meets; no activation distance from the data).
- Sound, menus, combat, the player's animation events: still the caller's.
- Terminal menus, putting items into a container and actor values: the run's readings past the museum
  (`spec/vm.md`, Past the museum) take them from the command line (`--assume-terminal-item`,
  `--assume-item-added`, `--assume-actor-value`); a driver's input carries player actions only, so the stepped
  run gets them from its command line as `quest_run` does.

## Rules

| Rule | Switch | Basis | Strength |
| --- | --- | --- | --- |
| `play_player_point_walker_feet_v1` | the play mode | the walker is this project's controller; which point of the player triggers test is not in the data | weak |
| `play_run_clock_input_seconds_v1` | the play mode | none measured: frame time and script time are taken as equal | weak |
| `play_activate_collision_ray_v1` | the play mode's activation | a crosshair as an eye ray (prior knowledge); reach is the caller's | weak |
| `play_activate_object_bounds_v1` | `--play-pick-bounds` | OBND is a format fact; its use as the activation volume is a guess, needed because the door has no placed collision here | weak |
| `play_live_collision_follows_run_v1` | `--play-live-world` | the frame readings say what is drawn; that collision goes with drawing is prior knowledge | weak |
| `play_load_door_activation_v1` | `--play-load-doors` | `XTEL` read as `world_load_door_xtel_v1` reads it; that activation teleports at once is prior knowledge; facing not applied | weak |
| `play_region_around_walker_v1` | `--play-region-walker` | the run's own bound about the caller's track, kept about the walker; the game's loaded area is not modelled | weak |
| `play_activate_bounds_not_static_v1` | `--play-pick-bounds-activatable` | that statics are not activated is prior knowledge; needed because a static's box holds the activator whole | weak |
| `play_elevator_run_sequence_v1` | `--play-elevator REF` (with `--play-elevator-also REF`) | the run's graph starts the named reference's sequences (`anims.started`); the parts follow their translation keys; that a platform moves with the sequence its graph plays and carries its rider is prior knowledge | weak |
| `play_elevator_end_load_door_v1` | `--play-elevator-door` | the descent ends at the second the caller's recorded track changes space at the shaft's door; which door and when are this reading's | weak |
| `play_elevator_held_pose_v1` | `--play-elevator-held-pose` | the held pose is the drawing side's reading (`nif_sequence_interpolator_held_pose_v1`, weak); that the collision goes there at once and stays is this reading's | weak |
| `play_player_moveto_v1` | `--play-player-moveto` | the run's own `MoveTo` calls on the player; that `MoveTo` places at once is the API's meaning (prior knowledge); the slice-end delay and settling are this reading's | weak |
| `play_player_sit_furniture_v1` | `--play-player-sits` | the run's own sits (a fragment's activation of the player's pod); that an activated sitter goes to the furniture at once is prior knowledge; the reference's place standing for the marker is this reading's | weak |
| `collision_model_blockers_off_chain_v1`, `refr_xalp_collision_unchanged_v1` | `--play-collision-off-chain`, `--play-collision-reference-alpha` | the drawing side's rules (`spec/collision-placement.md`), given to the play mode's cell builds | weak |
| `xesp_child_flag_agrees_chain_v1` | `--play-collision-child-flag-agrees` | the drawing side's rule (`spec/enable-parent.md`), given to the play mode's cell builds and to the live world's decisions after the run's changes | weak to medium |
| `play_elevator_rigid_v1` | `--play-elevator-rigid` | the drawing side's `nif_sequence_chain_pose_v1` (weak to medium) and `walk_platform_rigid_motion_v1` (weak) given to the named references; the grouping by the deepest set node and the part holding its motion are this reading's | weak |
| `play_elevator_end_door_onward_v1` | `--play-elevator-door-onward` | the recorded track stays outside after the exterior rise; that a ride's end never takes the walker back is this reading's | weak |
| `anim_graph_caller_event_v1` | `quest_run --assume-graph-event REF EVENT[@SECONDS]` | a caller assumption: no script of the run sends the exit elevator its descent; that it waits at the bottom open is prior knowledge | weak |
| `play_activate_opens_v1` | `--play-activate-opens REF` | the run's own open event and the person's activation; that activating a door opens it is prior knowledge | weak |
| `frame_exposure_seen_visible_v1` | `fo4-view --exposure-eye-visible` | chosen: the data stores no exposure; that an eye adapts to what it sees is prior knowledge | weak |
| `play_activate_person_v1` | `--play-activate-person REF` | the run's own activation and the person's E; that activating a console uses it is prior knowledge | weak |
| `play_activate_ray_first_met_v1` | `--play-pick-first-met` | measured on the session's record: the gear door's bounds hold the walkway; that a crosshair names the surface in front of the eye is prior knowledge | weak |
| `play_activate_actor_box_v1` | `--play-pick-actors` | chosen: the run's actors are in neither the walking world nor the object bounds, and no data of this step gives an actor's activation shape; the box (40 by 120 units, standing where the run last put the actor) is an assumption; off by default and not in the preset, so recorded inputs replay | weak |
| `caller_action_after_keeps_offset_v1` | `quest_run --action-after-offset` (`--play-action-after-offset`) | how the opening's gates are written (each names the stage the caller's previous action sets); a reading of the caller's own timed assumptions | weak |
| `play_activate_written_second_v1` | `--play-action-after-offset` | the person's activation and the caller's timed one are the same event of the story; that the caller's later events follow it by the written gaps is prior knowledge of how they were timed | weak |
| `caller_actor_move_after_v1` | `quest_run --action-after-actor-moves` (in the run's arguments) | how the opening's two moves of the spouse are written: 54 and 100 s after the stage whose fragment moves her to the escort marker in the reference run; that her walk follows that stage by the same time whatever the player's pace is prior knowledge of the caller's timing | weak |
| `dialogue_hello_owed_v1` | `quest_run --hello-owed` (in the run's arguments) | the hello line's own condition on the checkpoint talk's stage; that an actor greets a player already near it once its line holds is prior knowledge | weak |
| `pack_destination_outlives_scene_v1` | `quest_run --package-moves-outlive-scene` (in the run's arguments) | the escort's package actions and the boarding trigger's Stop; that an actor on its way goes on when its scene stops is prior knowledge, the arrival second the caller's | weak |
| `play_elevator_end_landing_v1` | `--play-elevator-door-landing` (in the preset) | the play mode's own trace of the missed ride end; a policy of the ride's end | weak |
| `play_elevator_door_arrival_on_ride_v1` | `--play-elevator-door-arrival` (in the preset since round 31) | the surface lift's rise starts at the crossing and its deck's last key reaches the door's place; that a rider arrives with its lift is prior knowledge | weak |
| `walk_ride_rider_passes_terrain_v1` | `--play-elevator-through-terrain` (in the preset since round 26) | `ride_check --trace` on the vault elevator and the 25th session's second record: the terrain over the shaft pushes the riding walker sideways off the deck; no read data holes the terrain there | weak |
| `play_ride_terrain_cut_v1` | `fo4-view --draw-ride-cuts-terrain` (in the preset since round 27) | every LAND field of the shaft's cell read and the cell's quad bits clear: no data holes the terrain cone inside the shaft; the cut's box and condition are this reading's | weak |
| `play_collision_marker_boxes_v1` | `--play-marker-boxes` (in the preset since the gate-box step) | the gate's and the front door's boxes and the stages that disable them; that the obstacle flag makes a box solid for the player is prior knowledge | weak |
| `play_collision_marker_box_layer_passed_v1` | `--play-marker-box-layers` (with `--play-marker-boxes`; in the preset) | the boxes' `XTRI` words over the load order: the gate's 35, the front door's 40, the vault exit's 49 with an editor id naming a navigation cutter; 620 of 860 boxes of 49 under enable parents, 131 of 208 boxes of 31 tilted; what each word means and that a character passes the pick and cutter layers is prior knowledge of the engine's layer list | weak |
| `play_door_closed_blocked_holds_v1` | `--play-held-doors` (in the preset) | the house door's closing, its blocked activation and the evacuation stage that opens it, as the run's scripts call them; the two natives' meaning from the Creation Kit's documentation; that a closed door is solid and its object bounds stand for its solid part is prior knowledge | weak |
| `refr_static_fields_collision_unchanged_v1` | `--play-collision-static-fields` (in the preset since the gate-frame step) | the published field names of `XACT`, `XLRT`, `XOWN` and `ONAM`; a load-order census of the statics storing them (36 admitted, among them the checkpoint gate's frame); that a static has no door, activation, ownership or location behaviour that moves its collision is prior knowledge | weak |
| `acti_fields_receiver_collision_unchanged_v1` | `--play-collision-activator-fields` (in the preset since round 26) | the published field names; the cabinet's model stores a collision object refused only by these record blockers | weak |
| `play_collision_marker_box_layer_records_v1` | `--play-marker-box-layer-records` (with `--play-marker-box-layers`; not in the preset) | the load order's collision layer records read under their published layout, their lists symmetric; that index 30 is a walking character's layer and what a listed pair does to a box are prior knowledge; the records list 39, 40, 41 and 43 with it, against the constant | weak |
| `play_door_closed_at_load_v1` | `--play-held-doors-at-load` (with `--play-held-doors`; in the preset since the door-shut step) | the front door stores no `ONAM`; the field's published name; prior knowledge that a closed door is solid | weak |
| `play_door_drawn_as_held_v1` | `fo4-view --draw-held-doors` (in the preset since the door-shut step) | the door model's stored leaf and its sequences named Open and Close | weak |
| `play_platform_part_holds_walker_v1` | `--play-elevator` (the behaviour as it is) | the walls report on the second session's record | weak |
| `refr_static_fields_render_unchanged_v1` | `fo4-view --draw-static-fields` (in the preset since the draw-gate step) | the render side of `refr_static_fields_collision_unchanged_v1`; the views census of the opening (no other placement newly drawn) | weak |
| `play_static_leaf_two_pose_v1` | `fo4-view --draw-static-leaves` (in the preset since the draw-gate step) | the frame model's one clamped transform controller and its keys; the collision marker box inside the frame's bounds; which pose holds the way is a guess | weak |
| `play_platform_skin_follows_parts_v1` | `fo4-view --draw-platform-skins` (with `--draw-platforms`) (in the preset since the draw-gate step) | the skins as stored, read by the cast's readers and checked against the built mesh at rest; each bone moved by its part as the collision is | weak |
| `play_door_collision_open_pose_v1` | `--play-door-open-collision` (in the preset since the corridor-fall step) | the vault door model's frame under no sequence and its parts at the last key of its sequence named Open; that this is the doorway's collision while the door stands open is prior knowledge | weak |
| `play_door_activation_opens_held_before_visit_v1` | the play mode's open of a held door (the behaviour as it is) | the eighth session's early E at the front door; whether the game refuses an activation a script blocked is not known | weak |
| `play_door_person_closed_actors_unchanged_v1` | `--play-door-toggle` (the behaviour as it is) | the play mode holds the person's close for the walker only; the run's actor moves read no door (synthetic tests); no session shows an actor meeting a shut door | weak |
| `static_unmoved_parts_drawn_v1` | `fo4-view --draw-static-parts` (in the preset since the eleventh-session step) | nifxml's structure (children, a shape's links, controller targets, sequences' controlled blocks by node name); the room's one sequence names only its particle emitter and its transform controller no extra target; that a graph acts only through the model's sequences is prior knowledge | weak |
| `vm_furniture_activate_events_delivered_v1` | `quest_run --activate-furniture-events-deliver` (in the run's arguments) | that the second argument false raises the activation's events is prior knowledge; the exit's furniture's script and alias act only in `OnActivate` | weak |
| `vm_sit_events_activation_ended_by_track_v1` | `quest_run --sit-end-walk-events 64` (in the run's arguments) | the walker never sits in a furniture in its own space; the distance is the caller's; the game's own end of the take is not read | weak |
| `refr_script_render_as_stored_v1` | `fo4-view --draw-scripted-as-stored` (in the preset since the fourteenth-session step) | VMAD attaches scripts (a format fact); the run applies their enable changes; a script's change of look is not drawn | weak |
| `acti_fields_render_unchanged_v1` | `fo4-view --draw-activator-fields` (in the preset since the fourteenth-session step) | that a marker colour, activator flags and an activate text leave the model drawn is prior knowledge | weak |
| `vm_sit_events_activation_ended_by_other_activation_v1` | `quest_run --sit-end-other-activation` (in the run's arguments since the fifteenth-session step) | a player seated in a furniture activates nothing else (prior knowledge); the walker never sits; the game's own end of the take is not read | weak |
| `play_platform_shape_nearest_part_v1` | `fo4-view --draw-platform-nearest-part` (in the preset since the fifteenth-session step) | the gear door's hub pieces on nodes the sequences set with no collision under them; that a child node moves with its parent is prior knowledge; the node's own motion is not drawn | weak |
| `furn_fields_collision_unchanged_v1` | `--play-collision-furniture-fields` (in the preset since round 28) | the published field names; the cryo pods' models store collision objects refused only by these record blockers (one base also by its scripts) and by animation blockers | weak |
| `furn_collision_at_rest_v1` | `--play-collision-furniture-at-rest` (in the preset since round 28) | the collision side of `furn_parts_drawn_at_rest_v1`: the pods' bodies at the stored transforms, as their doors are drawn | weak |
| `play_sit_furniture_passable_until_left_v1` | `--play-sit-passable` (with `--play-player-sits`; in the preset since round 28) | the run's sits of the player in the dream's pod and the vault's pod; that the player leaves the pod through its opened front is prior knowledge, the passage through the stored shell this reading's | weak |
| `play_player_sit_marker_v1` | `--play-player-sit-marker` (with `--play-player-sits`; in the preset since round 28) | the pods' base stores one SNAM marker 63 units toward the front window (read under `furniture_marker_snam_v1`); that a sitter stands at its marker is prior knowledge | weak |
| `play_world_persistent_refs_walk_in_square_v1` | `--play-collision-persistent` (in the preset since round 29) | the drawing's join of the same references (`world_persistent_refs_drawn_in_square_v1`); the sofa's and the crib's models store collision and stood in no walking world | weak |
