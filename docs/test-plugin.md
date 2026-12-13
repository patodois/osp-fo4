# Test plugins (test aids)

A test plugin is a small data plugin of our own, written by our own writer (`crates/fo4-testplugin`), that
places a test cell of known records so that a measuring session can read the running game in a clean case. It is
a test aid, never game data and never part of a play run.

## Method

- A **case file** (JSON, `fo4_testplugin::case::Case`) names every record by a role of ours (`ours:ROLE`) and a
  master record only by plugin and object id (`Master.esm:HEX`). Case files stay outside the repository, like
  situation files; tests use the synthetic case in `crates/fo4-testplugin/tests/synthetic.rs`.
- The plugin holds records of its own only: no override, nothing of the masters copied beyond FormID words that
  name master records, no game text, no asset path. Texts are written inline (the plugin is not localized).
- A record may carry a fixed `object_id`. A later version of a plugin gives its new records ids above the earlier
  version's, so every id a bench session already knows stays the same. A reference may be written initially
  disabled (`disabled`, record flag 0x800, carried by 1,111 interior references of the base master; a pending
  reading that the cell itself checks).
- `fo4-testplugin build CASE OUT_DIR` writes the plugin, `<plugin>.ids.json` (role, kind, object id, editor id),
  `<plugin>.scripts.json` (each script the plugin names: where it is attached, the fragment functions and the
  properties it must declare) and `<plugin>.sha256` (the plugin's and the case file's hashes). The same case gives
  the same bytes.
- Kinds and layouts follow the base game's masters as our readers count them: form version 131, header version
  0.95 (every add-on master of the base game stores 0.95 and depends on the base master as a test plugin does;
  the base master alone stores 1.0; our reader accepts both), object ids from 0x800 (the lowest an add-on master
  uses), the add-on masters' top group order, interior blocks and sub-blocks from the cell's id (1,224 of 1,224
  interior cells), the persistent flag 0x400 on every reference of a persistent children group and on none of a
  temporary one (30,403 and 534,009 references). Subrecord orders are the most frequent order of each kind
  (`crates/fo4-testplugin/src/views.rs` names each); a record outside it is refused by the view.

## Checks that need no game

`build` refuses to write a plugin that fails any of them; `check PLUGIN [MANIFEST]` runs them again.

- **Structure:** header flags, version and masters; every group and record inside its parent; the record count
  in `HEDR`; no empty group; top groups of kind 0 in order; interior block, sub-block and children groups; the
  persistent flag against the group kind; every FormID of the plugin's own index, in range and unique.
- **Read-back:** every record read by its view to the last subrecord, written again from the view and by the
  record writer byte for byte; every VMAD read and written again equal; every FormID word (condition
  parameters by function, global comparisons, run-on references, forced references, VMAD object properties,
  base objects, enable parents) resolves to a record of the kind its field names; alias properties name an alias
  of their quest; fragments name stages and log entries the quest holds; a cell's references read back as its
  children. With a manifest whose plugins are the plugin's masters, master words resolve against the masters.
- **The game's own records:** `rebuild MANIFEST [CAP]` reads every record of the base master of each kind a test
  plugin writes (GLOB, KYWD, ACTI, CELL, REFR, QUST and the talk-stage kinds below) and writes again those inside the view from the view. On one
  installation of 1.10.163: 1,346 GLOB, 2,590 KYWD, 300 ACTI, 579 CELL, 686,830 REFR (9,985 of them with a
  primitive, below) and 1,336 QUST came back byte for byte, with 2,863 VMAD subrecords, and none differed; the
  rest hold subrecords the views do not write and are counted by reason. The ignored tests in `crates/fo4-testplugin/tests/game_data.rs` run both checks on a
  user's own installation (`FO4_MANIFEST`, `FO4_TESTPLUGIN`).

## Collision under the player: check before the bench

A model's bounds do not show holes in its collision. Before a case goes to a bench, every point where the player
enters or stands is dropped on the cell's placed collision by our own walk model, with the plugin overlaid on the
masters: `fo4-unpack walk PROFILE CELL --drops POINTS --under-hypotheses --overlay-plugin PLUGIN` (and
`cell-collision` for each placed body). The first quest lab floor showed why: a floor piece whose bounds covered
the room had a hole of about 380 units in its collision, under the entry point; the walk model found no ground
there and the bench saw the player sink. The replacement floor is a grid of one tile whose collision our reader
gives as a closed box of 12 triangles, and every drop of a dense grid over it, seams included, rests on its top.

The drop check is necessary, not sufficient. Observed in the test profile (sessions of 2026-12-13, entry at
x 0, y -256, floor top at z 0; holds = the player reads z 0.000008 and stays there):

| room | player at the entry |
| --- | --- |
| floor tiles only (3x3 or 9x9 tiles of 256, entry marker before or after them) | does not hold: steady at z -63 to -70 |
| floor plus flat tiles of the same static base, tops 8 to 64 | does not hold: -8.28 |
| floor plus one door (its own base, top 172) | does not hold: -62.90 |
| floor plus one tile written initially disabled (top 256) | does not hold: -63.09 |
| floor plus flat tiles, tops 142 to 172 | holds |
| floor plus turned tiles, tops 128 to 256 | holds |
| 3x3 floor plus one flat tile of the same base at z 300 (top 300), over a corner | holds |

Where a room fails, the player stops about 63 to 72 below the top of the enabled static tiles. The threshold lies
between a top of 64 (fails) and 172 (holds); the mechanism is not measured and our walk model does not have it
(it predicted every one of these rooms to hold). Recipe for test rooms: floor tiles plus one enabled flat tile of
the same static base with its top at least 172 above the floor, anywhere in the room (the rooms use z 300).

## Talk stage: dialogue, scenes and a placed actor

A case may also write voice types, actor bases, placed actors (`actors` of a cell), and for each quest its
dialogue branches, topics with their lines and scenes. The layouts follow the base master as our readers count
it (one installation of 1.10.163):

- **Groups.** Branches, topics and scenes have no top group: they sit in a quest children group (kind 10,
  labelled with the quest's FormID) right after their quest (1,000 of 1,001), branches first, then topics, then
  scenes, each kind by FormID (in every group). Each topic is followed by a topic children group (kind 7,
  labelled with the topic's FormID) holding its lines only (33,352 of 33,352). Voice types get a top group after
  the quests and actor bases one after activators, at their places in the base master's top order.
- **Orders.** Voice type `EDID DNAM` (531 of 531); branch `EDID QNAM TNAM DNAM SNAM` (132 of 132); topic
  `EDID? FULL? PNAM BNAM? QNAM KNAM? DATA SNAM TIFC` (35,443 of 35,443), `TIFC` the count of lines in its group;
  line `EDID? VMAD? ENAM DNAM? GNAM? (TRDA NAM1 NAM2 NAM3 NAM4 NAM9?)* (CTDA CIS1? CIS2?)* RNAM? TSCE? TIQS? NAM0
  INAM` (69,086 of 78,089), one response number per response; scene: the inverse of the engine's scene reader
  (3,568 of 3,568), timers, lines, player dialogue (four choice and four answer topics) and actor responses;
  placed actor `EDID? VMAD? NAME XLCM? XESP? XSCL? DATA` (361 of 7,615), persistent or not by the group as for
  references; actor base, templated only: `EDID OBND ACBS VTCK? TPLT TPTA? RNAM PRPS (COCT CNTO+)? AIDT CNAM
  FULL? DATA DNAM NAM5 NAM6 NAM4 MWGT NAM8 DOFT? QNAM` (23 of 3,015), written compressed as every actor base of
  the base master is; a template slot is set exactly where its template flag bit is set (2,289 of 2,289
  templated bases). An actor base with a voice type of its own and no inventory has no exact twin in the base
  master: the case says so where it uses one.
- **Checks.** The structure check holds the two group kinds to the rules above; read-back adds the topics' and
  branches' quest (the quest whose group holds them), the lines' stage fields and the scenes' stage fields and
  actor aliases against the quest, scene action topics, scene conditions (scene action done by scene and index,
  distance to a placed reference), phase fragments against the phases, and template slots against the flags.
  `rebuild` covers VTYP, DLBR, DIAL, INFO, SCEN, NPC_ and ACHR as well: 531 VTYP, 132 DLBR, 35,443 DIAL, 69,086
  INFO, 3,568 SCEN, 23 NPC_ and 361 ACHR came back byte for byte with 4,141 more VMAD subrecords, none differed.

## Collision markers and triggers: the primitive

A reference may store a primitive (`primitive` of a reference in the case: the `XPRM` subrecord's eight words
as stored) and the word `XTRI` (`layer`). Census of the base master (one installation of 1.10.163, counts only):

- **Who stores one.** 21,174 references (REFR only), every `XPRM` 32 bytes: bound words 0 to 2, colour words 3 to
  5, word 6 (every value in 0 to 1, meaning not read), kind word 7 (18,839 of kind 1, 152 of 2, 1,917 of 3, 248
  of 4, 18 of 5). Kind 2 always stores three equal bounds. By base: activators 5,335 (5,190 of kind 1, 145 of
  2), statics without a model 7,860, texture sets 6,062, acoustic spaces 1,018, sounds 248 (all of kind 4),
  statics with a model 637, a few containers, furniture and doors.
- **Collision markers.** Ten statics have no model (`EDID OBND DNAM`, all ten); one of them carries record flag
  0x02000000 (the play mode's obstacle flag) and is the base of 1,807 kind-1 boxes, 122 of kind 3 and 2 of kind 2.
  Vanilla places its collision markers on that one shared base, so a test plugin names it by FormID and
  writes no static of its own. Its boxes store colour (1, 1, 0) with word 6 0.3 most often (1,671 of 1,931),
  `XTRI` on 1,070 (49 on 680, 31 on 183), no `XTRI` on 861.
- **Triggers.** 292 activators are the bases of kind-1 primitives and 14 of kind 2. Of the 292, 285 have zero
  bounds, 224 store marker colour `cc4c3300`, 290 flags 0, 215 their script on the base; `EDID VMAD? OBND PNAM FNAM` is
  the most frequent order (163 with VMAD, 46 without), inside the activator view. 2,634 of the 5,335 trigger
  references store the base's marker colour divided by 255 in the colour words; 4,455 of the kind-1 ones store
  word 6 0.3.
- **Orders.** Pairs of the reference view's subrecords stand in one order most of the time: `XPRM` before `XESP`
  1,187 to 29, `XTRI` before `XESP` 494 to 60, `XPRM` before `XTRI` 1,181 to 1, `XPRM` and `XTRI` before `XSCL`
  every time. The reference view is `EDID? VMAD? NAME XPRM? XTRI? XESP? XSCL? DATA`; the most frequent order of a
  primitive's reference is `NAME XPRM DATA` (8,832). Of the references whose subrecords all lie in the view,
  9,985 store a primitive (859 collision-marker boxes, 2,132 kind-1 and 16 kind-2 trigger references) and 16
  stand in another order and are outside; the editor's layer word (`XLYR`, on 7,542 references with a primitive) is outside the view.
- **Checks.** The builder refuses a kind word outside 1 to 5, a bound that is not finite and positive, a kind 2
  with unequal bounds, colour words or word 6 outside 0 to 1, and a primitive or layer on a placed actor;
  read-back holds the same and names the base kinds a primitive's reference may have (activator, static, texture
  set, acoustic space, sound, container, furniture, door). A script of the case may list the `events` its
  compiled form must handle; `.scripts.json` carries them for the bench (nothing of them is written).
- **What the walk model does with them.** `fo4-unpack cell-collision` and `walk` leave a collision marker's
  reference out as an editor marker and a modelless activator's as not ready: neither places a box. The boxes
  are read by `fo4_walk::platform` (`walk_collision_marker_box_v1`) and the triggers by the quest run's track
  (`world_trigger_*`), each behind its own switch; a test cell's bench reading checks them, and its predictions
  come from those readings, not from the drops.

## What a test-cell result can and cannot establish

- Every result read with a test plugin loaded is labelled `profile: test` and names the plugin's sha256. It is
  at best `observed`: it shows what the game did with records we wrote, never that a rule holds for the game's
  own data. A rule moves to `supported` only through a run on the vanilla profile, or a confirmation run whose
  predictions are hashed beforehand and whose cases include the game's own records.
- A test cell can refute a rule outright: one clean counterexample is enough.
- It cannot speak for fields the plugin does not write (a view refuses them), for localized texts, for records
  that override a master, or for anything the writer's own choices could cause (a layout the game rebuilds on
  load, a missing model). Where the result could come from our writing rather than from the rule, the result
  says so and the rule stays pending.
- The checks above prove that our readers read back what our writer wrote and that the writer reproduces the
  game's own records within the views. They do not prove that the game accepts the plugin: the bench session's
  cell check (plugin index, every record found, every quest started where it should be) comes first, and a cell
  that fails it yields no result.
