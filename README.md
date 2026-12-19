<h1 align="center"><img src="docs/title.png" alt="osp-fo4" width="243"></h1>

<p align="center"><img src="docs/showcase/trail.jpg" alt="A path through autumn trees to a footbridge, drawn by the osp-fo4 viewer" width="640"><br><sub>Drawn by this project's own viewer from the user's own game data. Not a capture of the game.</sub></p>

An open-source, clean-room reimplementation of Fallout 4's engine (Bethesda's
Creation Engine) in Rust, for people who own the game: readers for its data
files, a CPU reference renderer and a GPU viewer, a walking controller, and a
script interpreter that runs the opening quests without the original
executable. Nothing here contains game files or decompiled code: every
behaviour is either a documented format fact or a named pending rule waiting
for a measurement of the running game.

It is not a playable game yet. The data can be read, cells drawn and walked,
and the quests of the first hour run headless under stated assumptions; fights,
menus, sound, saving and character movement are not started. The milestones
and their state are in [docs/next-steps.md](docs/next-steps.md#milestones).

Looking for something else? The same formats serve Skyrim Special Edition only
in part (BSA 105 archives); the cross-game work lives in
[rewrite-bridge](https://github.com/patodois/rewrite-bridge), and the plugin
that measures the running game in
[osp-f4se-measure](https://github.com/patodois/osp-f4se-measure).

To continue the work, start at [docs/next-steps.md](docs/next-steps.md): it lists where each part stops and what is needed next.

## What works

- **Archives**: BA2 (general and texture) indexes and bounded extraction; BSA
  version 105.
- **Plugins**: records, groups, compression, load order, FormID resolution,
  overrides, localized strings, and typed fields for the record types a static
  scene needs. A small writer produces test plugins.
- **Models, materials, textures**: a NIF subset, BGSM/BGEM, and DDS including
  the block-compressed formats.
- **Scenes**: a cell's placed references with their base records, models,
  materials and textures, each with the reasons it can or cannot be drawn.
- **Terrain**: the LAND heights of an exterior cell placed in world space
  under pending rules, drawn with `render --terrain` with its ground
  textures (base and alpha layers weighted per vertex, vertex colours) under
  further pending rules, and reported by `fo4-unpack land`
  ([terrain](spec/land.md)). The default ground texture, which no record
  names, is drawn with the one texture set whose editor ID names it as its
  worldspace's default (a pending rule; grey elsewhere), texture sets that
  hold only a material are drawn with the material's diffuse texture, and
  the texture repeat is a placeholder.
- **Scripts**: every compiled script (`.pex`) in the archives read to the
  last byte into typed structures, with opcode arities established by the
  census and a text disassembly (`pex_dump`); call, jump, property and
  struct-member slots identified by name resolution, other opcode meanings
  pending ([scripts](spec/pex.md)). A small interpreter (`fo4-vm`) runs
  them under those pending rules: native functions are only recorded in an
  effect log, a native result that would steer control flow stops the run
  as blocked, and `script_run` binds a placed reference's scripts from VMAD
  and delivers one event; opcode meanings are supported by data-flow, idiom
  and execution checks, not measured ([interpreter](spec/vm.md)). Quest
  records are read to the last byte ([quests](spec/quest.md)), and
  `quest_run` sets every quest stage that has a fragment, or starts the
  quests flagged to start with a new game, and runs the stage fragments
  under pending rules. Conditions (CTDA) of every record are read field
  by field ([conditions](spec/conditions.md)), and a three-valued
  evaluator settles the few whose result the quest state and the data
  decide, to choose which log entry's fragment a stage runs. The story
  manager's nodes are read to the last byte ([story
  manager](spec/story-manager.md)); a run delivers the remote and custom
  events scripts send each other where it raises the event itself, and the
  script event a keyword sends starts the quest its node selects.
- **Saves**: save files (`.fos`) read, never written, to the last byte:
  header, plugin lists, the location table, the three global data tables
  and the change-form table, with every form reference resolved against the
  plugin data; payloads beyond a moved reference's place stay raw
  ([saves](spec/save.md)).
- **Sound**: every sound file in the archives read to the last byte: wave
  files, the WMA-family files and the voice container (its lip half kept
  raw), with their header fields and chunks; integer PCM (1.4% of the files,
  30% of the bytes) decoded, the WMA-family payload framed into packets but
  not decoded; the records that tie sounds to cells, regions, doors,
  activators and weapons, and how their stored paths resolve
  ([sound](spec/audio.md)). Nothing plays a sound yet.
- **Actors**: placed actors (ACHR) followed to their skeleton and the
  armour addon models they wear, with record layouts measured on the game's
  plugins, and drawn by the GPU viewer standing in the skeleton's rest pose,
  skinned once on the CPU under pending rules, with the head parts the
  data names drawn unmorphed (no face morphs or tints); an actor whose
  look the data does not settle (leveled lists, unresolved outfits) is
  left out with its reasons, and a head that is not settled leaves only
  the head out ([actors](spec/actor.md)). With
  `--actor-clip` a named Havok animation clip (spline-compressed, decoded
  from measured layouts: [Havok animation](spec/havok-animation.md)) poses
  the actors whose skeleton it fits, looping in the window.
- **Rendering**: a deterministic unlit CPU rasterizer and tools that compare
  its frames with photographs of the game.
- **Walking**: a deterministic capsule controller (gravity, ground, walls,
  steps, slope limit) over the placed collision of a cell and, in an
  exterior cell, the terrain of the cell and its neighbours; every movement
  number is a placeholder awaiting measurement ([walk](spec/walk.md)).

Readers are bounded and never panic on malformed input by design: sizes,
counts and depths are checked, unknown bytes are preserved, and every error
names the file and offset.

## How much of the game it covers

Counts from the base game plus its six expansions (39,188 placeable base
records, November 2026):

| Level | Bases | Placements of those bases |
| --- | ---: | ---: |
| Documented facts only | 17 | — |
| Facts plus rules measured in the game | 17,797 | 1,012,007 |
| Also needs a rule that is still unmeasured | 7,544 | 278,643 |
| Blocked (animation, unknown fields, missing data) | 13,830 | — |

In the example interior used below (`Financial13`, 352 placements), 158 draw
on facts plus measured rules, 136 more need an unmeasured rule (mostly the
blend factors of translucent materials), and 56 are blocked.

## Try it

You need Rust 1.88 or newer and your own copy of the game.

```sh
export FO4_DATA="/path/to/Fallout 4/Data"
cargo run --release -p fo4-unpack --example render -- \
  examples/fallout4.json "$FO4_DATA" Financial13 build/lobby \
  --under-hypotheses --eye 0,153.6,104.49 --look 70.7,224.3,104.49
```

This writes `build/lobby/frame.png` and `summary.json` in a couple of seconds on a recent laptop.
The summary lists every placement that was drawn or omitted and why. Drop
`--eye/--look` for an overview from outside the scene. Use a new output
directory for each run; the tool refuses to write into the game directory.

The manifest [examples/fallout4.json](examples/fallout4.json) lists the base
game's plugin and archives explicitly. Load order and archive priority are
never inferred from directory listings; edit the manifest for your
installation ([manifest format](spec/manifest-vfs.md)).

### Rule levels

| Flag | Accepts |
| --- | --- |
| `--strict` | Documented format facts only. |
| `--measured` (default) | Also rules supported by measurement of the running game. |
| `--under-hypotheses` | Also registered rules that are still pending measurement, and observed ones awaiting a confirmation run. |

The rules, their status and the measurement behind each are in the
[spec index](spec/README.md#registered-rules).

### GPU viewer

`apps/fo4-view` draws the same draw list with Bevy on the GPU, unlit, and is
checked against the CPU frame. It has its own Cargo workspace so the crates
above build without a GPU stack.

```sh
cd apps/fo4-view && cargo build && cd ../..
# One offscreen frame, no window, at the pose of the example above:
target/fo4-view/debug/fo4-view examples/fallout4.json "$FO4_DATA" Financial13 \
  --under-hypotheses --headless --eye 0,153.6,104.49 --look 70.7,224.3,104.49 \
  --out build/view/gpu.png --tags build/view/gpu-tags.bin
# Compare with the CPU frame (render example with --instance-ids):
target/fo4-view/debug/fo4-view compare --cpu build/lobby/frame.png \
  --gpu build/view/gpu.png --cpu-tags build/lobby/instances.bin \
  --gpu-tags build/view/gpu-tags.bin --diff build/view/diff.png
# Free-fly window: W/A/S/D, Shift faster, hold the left button to look,
# R back to the start pose; the title bar shows mode, speed and position.
target/fo4-view/debug/fo4-view examples/fallout4.json "$FO4_DATA" Financial13 \
  --under-hypotheses --eye 0,153.6,104.49 --look 70.7,224.3,104.49
```

Add `--walk` to walk instead of fly: the camera rides the walking controller
at its eye height, Shift runs and Tab switches between walking and flying.
Add `--terrain` to draw an exterior cell's terrain with its ground
textures, as `render --terrain` does; in walk mode the controller stands on the terrain
with or without the flag. A walker that stays in the air below the lowest
collision for a second is put back where it last stood (a viewer
convenience). Add `--around N` (1 to 3), to the viewer or to the `render`
example, to load the exterior cells within N grid steps as well: their
objects are drawn and walked on and, with `--terrain`, their terrain is
drawn. `--headless --walk` settles the walker from `--eye` and draws one
frame from its eye.

The viewer uploads block-compressed textures (BC1 to BC5, BC7) as the
blocks the DDS stores, without decoding them, from the first stored level
whose sides are at most 1024 texels (2048 for a texture drawn with an alpha
test, such as foliage); `--texture-cap N` and `--alpha-tested-cap N` change
the limits. Other textures are decoded as the CPU render decodes them. With
`--around 1` at the test cell this keeps about 250 MiB of textures, draws
every object the CPU texture budget would drop, and stays near 1.3 GB peak
resident memory. `--reference-textures` decodes every texture as the CPU
render does (first level at most 256 texels), for comparing frames with it;
the CPU render never draws stored blocks.

The manifest's `max_memory` bounds each cell read and each asset decode;
what the viewer's scene keeps in all (records, draw list, stored blocks,
terrain, collision and walking world) is bounded by `--scene-memory MIB`,
2048 by default. With `--walk --terrain` at the test cell the scene keeps
about 0.5, 0.9 and 1.4 GiB of allocation credits at `--around` 1, 2 and 3,
loads in 9 to 12 s (debug build) and peaks near 1.3, 1.6 and 1.8 GB
resident memory headless; the credits are a conservative count, not
resident memory ([scene](spec/scene.md#memory-of-a-joined-scene)).

In the window, `--walk --terrain --around N` on an exterior cell moves the
loaded grid with the player: a second thread loads the cells within N grid
steps of the cell under the walker's feet (the eye when flying), nearest
first, and the cells more than N + 1 steps away are dropped, with their
GPU data, collision and credits; meshes and textures that several cells
draw are uploaded once and freed when no loaded cell uses them. Which cells
are loaded is a viewer policy, not a claim about the game
([scene](spec/scene.md#the-moving-grid)). A walker over a cell that has not
arrived waits in place. `--no-stream` loads the grid once, as before.
`--headless ... --path X,Y;X,Y` walks the settled walker through the
waypoints at the run speed with the same grid moves done synchronously,
prints each grid change (cells dropped and loaded, time per cell, credits
kept) and draws the frame where the walk ends (`--start-pose`: from the
start pose). In the window, `--script-path` walks the same way without
the keys, `--script-shots` captures the start pose before and after, and
`--frame-log` writes each frame's time ([walk](spec/walk.md)). At the test cell, walking
four cells east and back twice kept 357 to 401 MiB of credits at radius 1
and 584 to 674 MiB at radius 2, the same at every repeated grid change,
with 1.54 and 1.79 GB peak resident memory; a crossing took 2 to 3.3 s
(radius 1) and 3 to 4.5 s (radius 2) of loading. Headless frames without
`--path` are unchanged.

Placed actors are drawn by default when the level accepts their pending
rules (`--under-hypotheses`): each one stands at its placement in its
skeleton's rest pose with the skin and outfit models the data settles,
skinned once at load, and the viewer prints one line per actor saying what
was drawn or why not (for example `head: covered by worn armour`). `--no-actors` leaves
them out; the frames and tags are then byte-identical to those before
actors (checked on the headless cases above and at `--around` 1 and 2). At
the test cell with `--walk --terrain --around 1`, 1 of its 11 placed actors
is drawn, loading takes 5.99 s instead of 5.93 s, with 7.1 MiB more
credits and 14 MB more peak resident memory
([actors](spec/actor.md#results)). The CPU render does not draw actors, so
compare frames with `--no-actors`.

`--actor-clip ARCHIVE_PATH.hkx` poses every drawn actor whose skeleton's
`.hkx` (beside its skeleton NIF) the clip's binding fits, under two more
pending rules: at `--actor-clip-time SECONDS` (default 0) in a headless
frame, and looping from there in the window, CPU-skinned again every frame
on the main thread (0.05 ms a frame for the test cell's dog). The clip is
the one named, not the one the game would play; it is refused with the
moving grid (`--no-stream` loads the grid once) and with `--path`. Without
it the frames are byte-identical to those before
([Clip pose](spec/actor.md#clip-pose)).

`--time SECONDS` (and the CPU render's `--time SECONDS`) starts the game
clock at that second after load: free-running controllers of shader UV
fields and alpha (scrolling water debris, mist, glows) are drawn at its
time under pending clock rules, and the window's frame clock advances it.
Without it the models that need the clock are left out and every frame is
as before ([the game clock](spec/controller-clock.md)); it is refused with
the moving grid and with `--path`.

#### Play the opening

With `--features script-event` the window plays the opening's quests from
the keyboard and mouse (`--play-keys`, [play](spec/play.md#the-persons-input---play-keys)):
W/A/S/D move, Shift runs (also when it comes only as the movement key's
modifier), hold the left button and move the mouse to turn and look (a drag
the window sees only as cursor positions turns too), the arrow keys turn and
look up or down, E activates what the crosshair at the window's centre meets
(the line under the crosshair says what that is: a short action and the
thing's name, then for a moment what the press did), P pauses, Escape ends
the input (the run finishes and writes its outputs). The viewport shows the
crosshair, what E would activate, the line being spoken (up to three lines),
the objective the run shows (top left) and paused or loading (also while
the run is busy and the play clock stands). The switches the opening needs are kept in
`apps/fo4-view/presets/play-opening.args`; what names the game's records
(the start cell and pose, the opening's new-game switches file, the named
platforms) the repository does not keep, so it goes in a local argument
file of your own, given first, one argument a line:

```sh
cd apps/fo4-view && cargo build --release --features script-event && cd ../..
target/fo4-view/release/fo4-view --args opening.local.args \
  --args apps/fo4-view/presets/play-opening.args --play-record build/play/me.input
```

`opening.local.args` holds the manifest, the data folder and the start cell,
`--eye` and `--look`, `--play-run FILE` and `--play-out DIR`, the
`--play-elevator` and `--play-elevator-also-with` references, and
`--play-activate-opens` for the front door (the person opens it by
activating it; the run's timed open of it is left out) and
`--play-activate-person` for the exit console and the device on the
skeleton before it (the person's E uses them; the run's timed activations
of them are left out). The preset's `--play-pick-first-met` lets E reach the
console from inside the gear door's bounds, and its `--play-action-after-offset`
lets a person late against the run's timed actions keep their spacing: an
action held until a stage happens as long after the stage as the run's
switches wrote it after the action that sets the stage (the exit's two
events 10 and 15 s after your use of the console), not all at once.
`--play-record` writes your commands in `play_run`'s input format:
`play_run` with that file, the preset's play options and the same new-game
switches replays the same run.

`play_setup` writes what it can of these files from your own game data,
outside the repository ([play](spec/play.md#the-local-files-from-the-persons-own-data-play_setup)):

```sh
cargo run --release -p fo4-play --example play_setup -- "/path/to/Fallout 4/Data" ~/fo4-opening
```

It writes `manifest.json` (the game's fixed masters your folder holds and
the archives named after each; Creation Club content, mods and loose files
left out), `opening.run.args` (the run's switches that name no record,
each labelled as a pending rule or an assumption of ours, and the quests a
rule over your records gives), `opening.local.args`, `MISSING.txt` and
`setup.txt`, and refuses data it does not know (another game build's
headers or archives, a language other than English). **It cannot yet write
everything the play needs**: the opening's start, the start cell and pose
and the run's track, the end of character creation, three records the game
itself picks by name, the person's acts and dialogue choices the earlier
runs wrote by hand, and the named platforms have no rule over the data yet,
so they are not written (no record id is kept in the repository to fill
them). `MISSING.txt` lists each with what the play loses without it; the
window cannot start from these files alone.

The preset turns on pending rules: assumptions that let the opening be
played, **not measured game behaviour**. [docs/unmeasured.md](docs/unmeasured.md)
lists each of its switches with its rule; nothing they produce may be
called faithful before a recorded measurement of the running game. A GIP
pad plays with the keys when the viewer is built with `--features pad` and
started with `--play-pad` (close any other program that holds the pad
first): the left stick walks and runs, the right stick looks, A activates,
Menu pauses, View or B held a second ends. Its key map is our choice, also
listed there.

The comparison prints coverage agreement and colour differences; it defines
no pass threshold.

#### Run on Windows

The window and the headless replay build and run on Windows 10 and 11
(64-bit) with the same commands' arguments; PowerShell scripts in
[scripts/windows](scripts/windows) do what a session needs. You need your
own copy of the game (the scripts read its `Data` folder and nothing
else; they never start the game), [Rust](https://rustup.rs) with its
default MSVC toolchain, and the Visual Studio Build Tools with the
"Desktop development with C++" workload. In PowerShell, from the
repository:

```powershell
Set-ExecutionPolicy -Scope Process Bypass   # lets this window run the scripts
.\scripts\windows\build.ps1                  # the window, play_run and play_setup, release
.\scripts\windows\setup.ps1                  # your local files, from your Data folder
.\scripts\windows\play.ps1 -LocalArgs "$env:LOCALAPPDATA\osp-fo4\opening\opening.local.args"
.\scripts\windows\replay.ps1                 # the newest session, headless
```

`setup.ps1 [-Data DIR] [-Out DIR]` runs `play_setup` (above) on the `Data`
folder it finds as `play.ps1` does and writes into `-Out`, by default
`%LOCALAPPDATA%\osp-fo4\opening`. **Today `play.ps1` refuses those files**:
the local file still carries a `# missing:` line for each thing your data
does not give by a rule (`MISSING.txt` beside it), and the play cannot
start without them. From a clean clone a newcomer can build and write the
manifest and the labelled switches; the play itself needs the missing
lines, from your own notes.

`build.ps1` writes `target\fo4-view\release\fo4-view.exe` (built with
`--features script-event`), `target\release\examples\play_run.exe` and
`play_setup.exe`;
the first build fetches the crates and is long (about 28 minutes on a
two-core laptop-class processor with 8 GB, peak 1.6 GB for the compilers).
`play.ps1` finds the `Data` folder from `-Data DIR`, else `FO4_DATA`, else
the Steam libraries the registry and `libraryfolders.vdf` name, and
starts the window with `apps/fo4-view/presets/play-opening.args`.
`opening.local.args` is the same file as above (manifest, data folder,
start cell and pose, the run's switches file, the named platforms and the
person's doors and activations); in it, and in the manifest it names,
`@DATA@` stands for the `Data` folder found. Each session keeps its own
folder, `build\play\NAME`: what the window read (`local.args`,
`preset.args`, `run.args`), your commands (`record.input`), the run's
outputs (`out\`, `run.timeline`), `frames.tsv` and the window's log;
`-ShotEvery SECONDS` adds frames to `shots\`. `-Rest ARGUMENT` gives the
window one more argument (for example `-Rest --debug-walk-lines`; several
from a PowerShell prompt, `-Rest '--a','--b'`); a bare `--` does not work
when the script is started with `powershell -File` (Windows PowerShell
5.1 stops with AmbiguousParameter). The keys are the Mac's:
W/A/S/D move, Shift runs, hold the left mouse button and move the mouse
(or use the arrow keys) to look, E uses what the crosshair meets, P
pauses, Escape ends the input; the run then writes its outputs and the
window closes. `replay.ps1 [-Name NAME]` runs `play_run` headless with
the session's record and the play options the window read, and compares
every output with the session's byte for byte (`play.txt` also without
its timing lines): `REPLAY NAME: SAME` is what to expect (exit 0; `DIFF`
exits 1). A session the window stopped without Escape (closed, or the
graphics device lost) ends its record with a `closed` line and replays to
the same stop; an older record without it gives `CUT` (exit 2): compared
up to the session's last second only, as the headless run went on.
`replay.ps1` runs in Windows PowerShell 5.1 and in PowerShell 7. If the
graphics device is lost, the window says why, closes, the run writes its
outputs and your record up to there, and `play.ps1` exits non-zero with a
last line starting `FAILED:`. A record made
on a Mac replays on Windows to the same run: the track, the timeline and
the quest reports come out byte for byte the same, once the data folder's
own path is set aside; `play.txt` differs in its timing lines and in the
last digit of an activation's printed direction (the system's sine and
cosine).

The first live session on such a machine lost the graphics device after about
three minutes (graphics memory grew every frame on Direct3D 12); the cause is
fixed: a live session of 30 minutes at 960x540 now ends cleanly with Escape
(about 52 frames a second in the opening's house, about 29 outdoors) and its
record replays to `REPLAY ...: SAME` in Windows PowerShell 5.1 and PowerShell 7.
That person reached the vault's pod room after waking and stayed there, on
every system the same: the run showed no objective after waking, so the
aid's line (ours, not the game's) named a panel the window does not draw.
The data shows an objective there: the escape quest's first stage has two
log entries, chosen by the player's sex, and both display its first
objective, whose targets lie on the way out. The run reads that condition
only in the quests its switches file names with `--cond-70-player-sex-for`
(with `--assume-player-sex`); name the escape quest there too and the
objective shows on waking, nothing else in the run changing (measured on
two records: the same track and stages, one `objective` line more in the
timeline). A record a person made on a Mac that goes on from
there, out of the vault and up to the surface (47 minutes of play), replays
in the window on that machine (960x540) to its end: no device lost, about
52 frames a second over the whole run (43 outdoors before the lift, 58 on
the surface), GPU shared memory at most 2.5 GB; its outputs and those of
`replay.ps1` are the Mac's byte for byte (the timeline, the track and the
quest reports, the names once the data folder's path is set aside,
`play.txt` without its timing lines). With that line in the switches file a
person then played it live on that machine from the house to the surface in
one 23-minute session (the objective shown on waking led out of the pod
room; ended with Escape, `REPLAY ...: SAME` in both shells; about 52 frames
a second in the house, 30 outdoors before the lift, 49 in the vault and on
the surface; the street still has frame gaps of over two seconds, and the
walker's world is rebuilt for up to 32 seconds on the ride up with the play
clock standing).

What the repository cannot give you: the record ids your local argument
file names (the start cell, the named platforms, the doors and the
activations), the start pose, the run's track and the lines of its
new-game switches file that name records with no rule over the data
behind them; `setup.ps1` writes the rest and lists these. A record also
replays to the same run only with the plugins and archives it was made
with (the manifest's mounts).

What to expect: the window uses Direct3D 12 (set `WGPU_BACKEND=vulkan`
to try Vulkan; one integrated GPU's Vulkan driver crashed while the window
loaded), and its cameras draw without indirect draws and without wgpu's
indirect-call validation, which on Direct3D 12 grew the graphics memory
every frame until the device was lost (`FO4_VIEW_NO_INDIRECT=0` brings both
back). On a two-core laptop-class processor with an integrated GPU the
play preset loads in about 20 seconds and runs at about 58 frames a second
in the opening's house and 44 outdoors at 960x540, bound by the GPU; a
smaller window helps most there, and `--texture-cap 512` a little. The pad (`--play-pad`) is read only
on macOS; on Windows the switch is refused and the keyboard and mouse
play. `FO4_VIEW_WINDOW=960x540` (any `WIDTHxHEIGHT`, logical pixels) opens
a smaller window, and `FO4_VIEW_WINDOW=novsync` presents frames without
waiting for the display (measurement only). `FO4_VIEW_RENDER=640x360`
(any `WIDTHxHEIGHT`, the window's aspect) draws the scene at that size and
scales it to the window, the text over it staying at the window's size;
off by default (at 960x540 on that machine it gave no more frames, the
window already keeping up with a 60 Hz display, and it softens the picture). The window's title says the scene is loading (up to five minutes on a
small machine) until the
play clock first runs (the keys work from then on; on that machine the
first frame came about 40 seconds before it, and single frames of up to 11
seconds while the render world prepared the scene left the window not
answering the system), and after Escape it says the run's outputs are being
saved until the window closes (up to 48 seconds there).
`FO4_VIEW_FRAME_PARTS=MS` (measurement only) prints, for each frame of MS
milliseconds or more, where its time went between Bevy's render sets, when
the textures', meshes' and materials' preparation ended within it, how
many of each the render world holds, and what the meshes' preparation had
to do (meshes added, changed and removed, bytes written, mesh buffers and
the meshes a buffer's growth moved). The run's thread says once, at its
first slice, how long its start took.

#### Run on Linux

The viewer builds on Linux (x86_64) with winit's X11 and Wayland
backends; its formatting, Clippy and tests pass there, with and without
`--features script-event`, and the CI workflow has a job that builds
and tests it on Ubuntu.
The build needs the Wayland client library's development files (on
Debian and Ubuntu `pkg-config` and `libwayland-dev`); the X11 libraries
are opened at run time. The pad (`--play-pad`) is refused there, as on
Windows.

What was measured: on one machine (Ubuntu 24.04, X11 session, a GeForce
GT 755M with the proprietary 470 driver, Vulkan) the window opened on the
synthetic room the tests write (`fo4_render::fixture::actor_room`, no game
files), behind the session's lock screen, for a few seconds; a capture of
the window held the same two colours in the same counts as the headless
render at that pose (the room's dark background and 9,045 red pixels of
its one triangle).
The viewer's GPU tests (`cargo test -- --ignored`, those that need no
game data) pass there. Not yet run on Linux: a person at the window, the
window under Wayland, a game cell, a play session and the headless replay
with game data.

#### Jump to a situation (a test aid)

A situation file starts a run at a place and a state without playing up
to it: a start (space, position, heading), forced quest stages, and items,
actor values, a level, placed actors and the like (spec/play.md, Jumping to
a situation; `examples/synthetic.situation`). **A jump is a test aid,
never game behaviour**: every output of a jumped run starts with `JUMP`
lines saying what was forced, and the window's title starts with `JUMP`.
A level and actor values set the actor-value store (with the run's
`--actor-values`, spec/actor-values.md), and items the inventory model
(with the run's `--inventories`, spec/items.md), and a perk the perk model
(with the run's `--perks`, spec/perks.md). What the engine has no state for
yet (globals, factions, locks, weather, the hour) is reported as
`not applied`, never dropped. Your
situation files name game records: keep them outside the repository.

```sh
# Mac (zsh), headless: the run's switches file as usual (one argument a line, # notes left out),
# the situation as a play option
cargo run --release -p fo4-play --example play_run -- MANIFEST INPUT --play-stand 0.1 \
  --play-situation ~/fo4-situations/room.situation OUT -- ${(f)"$(grep -v '^#' SWITCHES_FILE)"}
# Mac, window: the local and preset files as usual, plus
#   --play-situation ~/fo4-situations/room.situation
```

```powershell
# Windows
.\scripts\windows\play.ps1 -LocalArgs "$env:LOCALAPPDATA\osp-fo4\opening\opening.local.args" -Situation C:\fo4-situations\room.situation
```

With `play_setup`'s files, a situation with a `start` line stands in for
the missing start cell, pose and track (`MISSING.txt` item 2): `play.ps1
-Situation` no longer refuses for that `# missing:` line, but it still
refuses for the other two (the named platforms and the person's doors,
items 10 and 11), which a situation does not give. Its `stage` lines can
stand for the opening's start and character creation's end (items 1 and 3),
as test aids. Headless, `play_run` runs a jump with `play_setup`'s manifest
and switches once the lines that need the three records the game picks
(item 4) are taken out. A situation's `item`, `av` and `level` lines need
the inventory model or the actor-value store, which need the player's base
and the store's roles (items 4 and 12): when the run's switches give them,
the jump turns the model on itself (a `JUMP model:` line); when they do
not, those lines are not applied and their `JUMP` lines say why, so no
file needs a hand edit for the jump to run. The measuring harness
(`osp-f4se-measure`, experiment `JUMP`) turns the same file into console
commands for the real game, so both sides can be compared from the same
situation.

#### The measured preset (`--measured`)

One switch of the run turns on every rule the registry marks `supported`
that has a switch (the actor-value store's E1 and AV1 rules, the inventory
model's IT1 and C1 readings, E2's damage, the measured condition
functions and base readings, AL1's alias fills, quest starts and constant
globals) and nothing pending or observed (a model written after the data,
awaiting a confirmation run; spec/play.md, The measured preset). The models those rules sit in have pending parts (an
inventory starts from the records by a pending rule, the store's natives
are pending): the preset turns them on with those parts held, so an answer
that would rest on one stays undetermined, as with the model off. Switches
of pending rules given beside it are refused. Every output then starts
with `MEASURED` lines, the census lists each rule on and each rule held,
and the window's title and first `play:` line say so. The models need
values naming your game's records (the player's base, the store's six
roles, the damage model's resistance actor value): give them in your own
files; without them those models stay off and the run says which.

```sh
# headless: --measured among the run's switches, with your own file of role lines
play_run MANIFEST INPUT OUT -- ${(f)"$(grep -v '^#' SWITCHES_FILE)"} --measured ${(f)"$(cat ~/fo4-local/measured-local.args)"}
```

Since CF15 (2026-12-13) the preset refuses every switch it does not take, whoever gives it
([spec/play.md](spec/play.md), The measured preset). `play_setup` therefore also writes
`opening.measured.run.args`, the opening's lines the preset takes (each other one named in a note);
`play.ps1 -Measured` reads it in place of `opening.run.args`, and headless runs use it as `SWITCHES_FILE`.

```powershell
# Windows: the window, with apps\fo4-view\presets\measured-w1.situation (it names no game record)
.\scripts\windows\play.ps1 -LocalArgs "$env:LOCALAPPDATA\osp-fo4\opening\opening.local.args" -Measured -MeasuredLocal C:\fo4-local\measured-local.args -Situation apps\fo4-view\presets\measured-w1.situation
```

### Command-line tool

`fo4-unpack` reports on an installation without rendering: `inventory`,
`resolve`, `sweep` (archives, records, models, materials, textures, cells,
bases, collision, havok), `check-cell`, `cell-collision` (the collision of
one cell placed in world space under the registered placement rules,
[collision placement](spec/collision-placement.md)), `land` (the terrain of
one exterior cell, [terrain](spec/land.md)) and `walk` (drops the walking
controller at a point of a cell, walks a path over its collision and
terrain and writes a deterministic trace, [walk](spec/walk.md)). Reports are JSON lines with source
offsets ([scene and report contracts](spec/scene.md)); the collision and Havok
censuses also write a TSV of counts ([collision blocks](spec/collision.md),
[Havok container](spec/havok-container.md), [Havok objects](spec/havok-objects.md),
[Havok bodies](spec/havok-bodies.md)).

## How facts are established

1. **Layouts** come from public format documentation and schemas, cited in
   [spec/](spec/README.md) and [docs/provenance.md](docs/provenance.md).
2. **Behaviour** that documentation does not settle (rotation order, default
   scale, which helper geometry is hidden) is registered as a named rule before
   it is used, then tested by reading transforms from the running game and by
   photographing purpose-built test cells.
3. A rule becomes `supported` only for the scope that was measured. Until then
   anything relying on it is reported as such and excluded by default.

No game executable is disassembled and no third-party implementation is
consulted, with one attributed exception described in
[THIRD_PARTY.md](THIRD_PARTY.md).

## Layout

| Crate | Purpose |
| --- | --- |
| `fo4-core` | Checked I/O, allocation budgets, errors, manifests. |
| `fo4-archive` | BA2 and BSA readers. |
| `fo4-vfs` | Explicit mount order and asset lookup. |
| `fo4-plugin` | Plugin records, load order, strings, typed fields. |
| `fo4-nif`, `fo4-material`, `fo4-texture` | Model, material and texture readers. |
| `fo4-havok` | Container and object spans of the Havok collision payload; bodies (shape link and placement); convex, sphere, capsule, scaled and compound shapes. |
| `fo4-pex` | Compiled script (`.pex`) reader, opcode table and disassembly. |
| `fo4-save` | Read-only save file (`.fos`) reader: container to the last byte, change-form table, form references; census and dump examples. |
| `fo4-audio` | Read-only sound file reader: RIFF `WAVE` and `XWMA` and the voice container to the last byte, PCM decoding, WMA-family packets counted but not decoded; census and dump examples. |
| `fo4-nav` | Navigation meshes (`NAVM` and its `NVNM` geometry, `NAVI`) read to the last byte, consistency census, and this project's own path search over triangles; census and path examples. |
| `fo4-ui` | Read-only interface movie (SWF) reader over the `swf` crate: census, a static reading of a screen's host interface, a headless first frame. |
| `fo4-vm` | Interpreter over `fo4-pex` under pending rules, recording host, VMAD binding, `script_run` and `vm_checks`. |
| `fo4-scene` | Scene assembly, rule levels and the collision of a cell. |
| `fo4-walk` | Walking controller over the collision of a cell. |
| `fo4-play` | A quest run driven by input: the walker's positions and activations feed `quest_run`'s run slice by slice, and behind switches the walking world follows the run's state, load doors are crossed and triggers are read about the walker (`play_run`, `fo4-view --play-run`; [spec/play.md](spec/play.md)). |
| `fo4-render` | CPU renderer and image comparison. |
| `fo4-unpack` | Command-line tool and the `render` example. |

[AGENTS.md](AGENTS.md) has the working rules for contributors and coding agents.

## Tests

The tests build their own synthetic files and need neither the game nor the
network once dependencies are fetched:

```sh
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option, with the
notices in [THIRD_PARTY.md](THIRD_PARTY.md). Fallout 4 is a trademark of its
owner; this project is not affiliated with or endorsed by it.

Most of this code was written with AI coding assistants (GPT and Claude
models) under human direction, and is checked by synthetic corruption tests
and by comparison with measurements of the game.
