# Conditions (`CTDA`, `CIS1`, `CIS2`)

`fo4_plugin::condition` reads the condition subrecord to its last byte
and the two text subrecords that may follow it; `fo4_vm::cond` evaluates
what the data and the quest state settle ([vm.md](vm.md), Conditions).
The census tool is `cond_census` (in `fo4-vm`), its counts
[conditions-census.txt](conditions-census.txt). What a condition does in
the running game is behaviour: every meaning below is a pending `cond_*`
rule in [hypotheses.tsv](hypotheses.tsv); none is measured.

## Sources

- No public source of the layout or of the function indexes was read.
  The Creation Kit wiki pages on conditions and condition functions were
  requested on 2026-11-22 (the Fallout 4 wiki's `Conditions` and
  `Condition_Functions`); both redirected to a maintenance page, and no
  other copy was looked for. xEdit's definitions, which hold a function
  table, stay closed (AGENTS.md).
- The field layout below was recognised from prior general knowledge and
  is kept only because the census over every winning record could have
  refuted it and did not (`cond_ctda_layout_v1`).
- **Function indexes stay bare numbers.** No index is given a name
  anywhere in this repository: no citable index-to-name table was read.
  The functions the evaluator evaluates (56, 58, 59, 74, 576 and, since
  the second conditions step, 72, 84, 248, 550 and 629) carry a meaning
  recognised from prior knowledge, each a pending rule whose parameter
  census is below; the meanings proposed for 1, 14, 71, 359, 426, 555,
  560 and 561 are pending rules too, recognised the same way, that no
  code relies on (Blockers, below).
- The FormID contract (master index, remapping through the record's
  plugin) is that of [plugin.md](plugin.md).

## Layout

| Bytes | Field | Read as | Census (130,308 CTDA) |
| --- | --- | --- | --- |
| 0 | operator and flags | bits 5-7 operator code, bits 0-4 flag bits | codes 0 to 5 only; flag bits below |
| 1-3 | unused | kept as stored | not zero in 120,549: not padding with a value, no meaning read |
| 4-7 | comparison | f32, or a FormID when flag bit 0x04 is set | bit set: a winning GLOB in 10,005 of 10,005; clear: a finite f32 in 120,303 of 120,303, a GLOB in none |
| 8-9 | function index | u16 | 293 distinct indexes |
| 10-11 | unused | kept as stored | not zero in 96,718 |
| 12-15 | parameter 1 | u32 kept as stored; [`form`] resolves it on request | by function (census) |
| 16-19 | parameter 2 | u32 kept as stored | by function (census) |
| 20-23 | run-on | u32 kept as stored | values 0 to 10 |
| 24-27 | reference | u32 kept as stored | zero for every run-on value but 2 |
| 28-31 | last word | i32 kept as stored | -1 for most run-on values; an alias index of the quest for run-on 5 (287 of 287 in quests), a KYWD for run-on 4 (658) |

`CIS1` and `CIS2`, when present, follow their CTDA in that order, each a
text with one closing NUL (680 and 12,162; `CIS2` after every condition
of functions 629 and 660 and of no other, `CIS1` after every condition of
447, 659, 660 and 675 and of no other).

A **list** is a run of CTDA subrecords (each with its texts) not
interrupted by another tag; `condition::lists` returns every list of a
record with the tags around it. `CITC` occurs 3,190 times in ACTI, FACT,
FURN, MUST, PACK, SCEN, SMBN, SMEN and SMQN; the 1,371 that immediately
precede a list are 4 bytes and equal to the list's length in all, the
others are not followed by a CTDA.

Named errors: `ConditionSize` (a CTDA not of 32 bytes), `ConditionText`
(a text without one closing NUL), `ConditionStringOrder` (a CIS1 or CIS2
not after a CTDA, a CIS1 after a CIS2, or a second one), each with file
and offset. The census met none of them.

Flag bits (byte 0, bits 0-4): 0x01 in 8,393 conditions, 0x02 in 3,955,
0x04 in 10,005, 0x08 in 109, 0x10 in 30. Candidate meanings: 0x01 joins a
condition to the next by OR (`cond_list_or_groups_v1`); 0x04 makes the
comparison a global (`cond_use_global_v1`, the one the census checks
directly); 0x02 makes the parameters aliases (in quests, the first
parameter names an alias of the quest in 3,308 of 3,320), 0x08 package
data, 0x10 swaps subject and target (`cond_flag_parameters_v1`).

Operator codes: 0 (104,953), 1 (10,186), 2 (2,221), 3 (4,421), 4
(6,794), 5 (1,733); candidate meanings equal, not equal, greater, greater
or equal, less, less or equal (`cond_compare_ops_v1`).

## Census

Over the 2,189,079 winning records of the load order, 55,096 records in
27 record types carry 130,308 conditions in 65,783 lists. By host type,
most first: INFO 88,412, QUST 14,960, PACK 6,126, SCEN 4,688, IDLE 3,376,
COBJ 3,319, TERM 1,778, PERK 1,718 and 19 more types
([conditions-census.txt](conditions-census.txt) has each).

- Lists: 34,417 of one condition, 28,181 joined by AND only, 1,604 by OR
  only, 1,581 mixing both (where the combination rule matters); OR
  groups of 2 (2,169), 3 (370), 4 (503), 5 to 9 (148), 10 to 19 (12);
  3,093 lists end with the OR bit set on their last condition.
- Run-on word: 0 (113,273), 2 (7,953), 5 (3,423), 1 (2,828), 3 (948), 7
  (807), 4 (753), 8 (163), 6 (146), 10 (10), 9 (4). With 2, the reference
  word names a placed REFR, ACHR or PHZD in 227, and 7,725 times an
  object id below 0x800 that no record of the load order defines (the
  reserved range).
- Function indexes: 293 distinct; the most frequent are 59 (18,608), 72
  (17,964), 629 (11,716), 74 (10,818), 71 (8,698), 566 (5,986), 1
  (4,734), 561 (4,535), 426 (4,229), 70 (4,140). The census lists every
  index with its host types, operator codes, flags, run-on words,
  comparison values and texts, and what each parameter names when read as
  a FormID through the record's plugin (a record type, zero, a number
  below 0x800 that names nothing, a FormID naming no winning record, or a
  word whose master index is outside the plugin's masters).
- Quests: 593 log entry lists (617 conditions of function 59, 125 of 629,
  76 of 74, 32 of 84, 30 of 70, 22 of 46, 16 of 58, 7 of 491 and 7 more),
  140 lists before NEXT, 576 after it, 995 on objective targets, 4,838 in
  aliases.

The four evaluated functions:

| Index | Conditions | Parameter 1 | Parameter 2 | Comparison | Run-on |
| --- | ---: | --- | --- | --- | --- |
| 56 | 510 | a winning QUST in all | zero in all | 0 or 1 in all | 0 in all |
| 58 | 3,665 | a winning QUST in 3,655 (10 zero) | zero in all | a stage of that quest in 3,328 of 3,655; all six operators | 0 in 3,660 |
| 59 | 18,608 | a winning QUST in 18,592 (16 zero) | a stage of that quest in 17,902 of 18,592 | 1 (11,208), 0 (7,364), other integers 36 | 0 in 18,596 |
| 74 | 10,818 | a winning GLOB in all | zero in all | a global (3,434), 1, 0, other numbers | 0 in all |

## Evaluation over the data alone

In the new-game state before any script runs (a quest runs exactly when
its DNAM carries the start-game bit, no stage is done, the current stage
is undetermined, globals hold their stored value), the evaluator settles
16,542 lists false and 3,990 true and leaves 45,251 undetermined; for
QUST 800 false, 379 true, 5,963 undetermined. **Regenerated in the second
conditions step**: before the five added evaluators (with
`--no-cond-fn-72 --no-cond-fn-84 --no-cond-fn-248 --no-cond-fn-550
--no-cond-fn-629 --no-cond-run-on`, which reproduces the earlier file
byte for byte) the counts were 13,803 false, 2,998 true, 48,982
undetermined (QUST 700, 292, 6,150). Of the added functions' conditions,
629 settles 11,715 of 11,716 (8,644 true), 84 all 600 (456 true), 550
416 of 417 (415 false), 248 180 of 212 (the 32 with a zero parameter stay
open); 72 settles none in this state (its run-on 2 and 5 conditions name
aliases without a forced reference or of quests that do not run), so
its line counts it under its own reasons, which raises its per-function
count from 13,088 to 13,102 by the per-reason counting described next. The function indexes that
leave the most lists undetermined there: over all records 72 (13,088
lists), 71 (7,053), 566 (4,108), 70 (3,934), 1 (3,766), 561 (3,483), 629
(3,389), 426 (3,213), 650 (3,167), 14 (2,998), 58 (2,429); over quests
561 (3,460), 650 (3,165), 72 (569), 426 (375), 560 (308), 71 (307); most
of these read the subject or an alias, which only a running game fills.

Since the events step function 576 is evaluated too, but only while the
story manager offers an event (`cond_fn_576_event_data_v1`,
[story-manager.md](story-manager.md)); before any script runs there is
none, so it stays undetermined here. The per-function lines of the census
count each distinct reason an undetermined function gives in a list, so a
list whose 576 conditions now give two reasons (no story event, a selector
without a candidate) counts twice: 576 went from 64 to 66 (QUST) and 207 to
213 (all records) with nothing else changed.

Under the left-to-right reading instead of OR groups, 184 lists evaluate
differently in that state (9 false here and true there, 170 false here
and undetermined there, 5 undetermined here and true there; 195 before
the second conditions step: 8, 182, 5): these lists are where a
measurement can separate the two readings.

## Blockers

`cond_blockers MANIFEST OUT.txt [NAMES.txt]` ([conditions-blockers.txt](conditions-blockers.txt),
with every evaluator on; [conditions-blockers-before.txt](conditions-blockers-before.txt),
with the five added ones and the run-on reading off, as the ranking that
chose them) evaluates in the new-game state the lists a run evaluates:
scene phase start (1,867 lists) and completion (1,030) conditions, quest
stage log entry conditions (593), alias fill conditions (4,838, one list
per alias), a quest's story-event conditions after NEXT (576) and story
manager node conditions (366). A list is **blocked only by** an index
when every condition that leaves it open is of that index and the index
is not evaluated (`fo4_vm::blockers`): evaluating that one index decides
it, whatever it answers. Lists also left open by an evaluated function
whose input the state does not settle (58's current stage, 576 outside a
story event, 72 on a subject the interpreter does not know) are counted
apart, with the reason.

Ranking before the second conditions step (lists blocked only by the
index, over the six contexts): 629 (468: phase start 369, completion 59,
log entry 35, story event 5), 72 (464: alias fill 401, story event 50,
phase start 7), 1 (414: phase start 258, completion 154, log entry 1,
alias 1), 561 (276, all alias fill), 426 (223), 550 (210, all phase
completion), 71 (200), 14 (103: phase start 87, node 11, log entry 3,
completion 1, alias 1), 560 (93), 359 (85), 799 (76), 84 (52); 555 has 28
(all phase completion; it is among the blockers of 49).

| Context | Undetermined before | Undetermined after | False after | True after |
| --- | ---: | ---: | ---: | ---: |
| Scene phase start | 1,222 | 818 | 662 | 387 |
| Scene phase completion | 848 | 536 | 475 | 19 |
| Quest stage log entry | 132 | 70 | 356 | 167 |
| Quest alias fill | 4,812 | 4,809 | 25 | 4 |
| Quest story event (after NEXT) | 355 | 325 | 181 | 70 |
| Story manager node | 286 | 286 | 68 | 12 |

After it the ranking is 1 (457), 561 (276), 426 (223), 71 (203), 14
(111), 560 (94), 359 (89), 799 (76), 67 (51), 131 (50), 46 (49), 231 (48);
555 has 29. Function 72 leaves the ranking because it is now evaluated:
its alias fill and story-event conditions run on the fill candidate (run-on
0) or on event data (run-on 7), which the interpreter does not know (483
and 68 lists open for that reason).

### What the parameters of the top indexes and of 555, 1, 629, 14 reference

Measured over the six contexts (`conditions-blockers*.txt`, details
section) and over every record (`conditions-census.txt`). The meaning in
the last column is **prior knowledge**, kept as a pending rule; the
experiment that could refute each is in [hypotheses.tsv](hypotheses.tsv).

| Index | Parameter 1 | Parameter 2 | Run-on | Comparison values | Rule | Evaluated? |
| --- | --- | --- | --- | --- | --- | --- |
| 629 | QUST in 11,716 of 11,716 | an opaque word (not a FormID in 11,715); CIS2 names the variable (10,809 `::Name_var`, 907 plain names) | 0 in 11,713 | 0 to 60, globals (890) | `cond_fn_629_quest_variable_v1` | yes: a script variable of the quest (records, compiled scripts, or the run's instances) |
| 72 | a base record (NPC_ 17,736, FURN, STAT, ACTI, MISC and 9 more) | zero | 0 (16,180), 1, 5 (585), 3, 7, 2 | 1, 0 | `cond_fn_72_reference_base_v1`, `cond_run_on_subject_v1` | for run-on 2 and 5 only: the base of the reference or alias the run-on word names |
| 1 | the reserved id 0x14 or another id below 0x800 (3,943), zero (267), REFR, STAT, ACHR and more | zero | 0, 5, 2 | globals (3,682), 0 to 40,000 | `cond_fn_1_distance_v1` | no: positions of the player and moving actors are not in the state |
| 561 | LCRT (all 4,509 in quests) | zero | 0 | 1, 0 | `cond_fn_561_ref_type_v1` | no: all in alias fills, on the fill candidate |
| 426 | VTYP (402), FLST (105) in the six contexts | zero | 0, 7, 5 | 1, 0 | `cond_fn_426_voice_type_v1` | no: fill candidates and event data |
| 550 | SCEN in 417 | the INAM of an action of that scene in 412 of 416 (405 the list's own scene; 396 of those an action whose phases include the condition's phase); no action in 4 | 0 (411) | 1 | `cond_fn_550_scene_action_complete_v1` | yes: 0 wherever the run settles the scene's state (no action completes in a run) |
| 71 | FACT in 406 of 406 | zero | 0, 7, 5, 2 | 1, 0 | `cond_fn_71_in_faction_v1` | with `--cond-fn-71` only (The state step): the run's faction changes, then the base's `SNAM`; candidates and event data stay open |
| 14 | AVIF (3,705), an id below 0x800 naming no record (371) | zero | 0, 4, 5, 2, 7 | globals, 0 to 7 | `cond_fn_14_actor_value_v1` | with `--actor-values` only: the actor-value store's value of the subject the run-on word names (spec/actor-values.md); else not evaluated |
| 47 | MISC (452), ALCH (103), KEYM, NOTE, ARMO, BOOK, AMMO, WEAP, FLST (4), LVLI (1) | zero | 2 (599), 0 (99), 5, 1, 9 | 1 (362), 0 (149), globals (130) | `cond_fn_47_item_count_v1` | with `--inventories` only: the inventory model's count of the item the subject holds (spec/items.md), the caller's `--assume-item-count` first; else not evaluated |
| 560 | KYWD in 632 of 632 | zero | 7, 0 | 0, 1 | `cond_fn_560_keyword_v1` | with `--cond-fn-560` only (The state step): the run's keyword changes, then base and race `KWDA`; candidates and event data stay open |
| 359 | LCTN in 168 of 168 | zero | 0, 2 (reference word 0x14 in all 40), 5, 7 | 1, 0 | `cond_fn_359_in_location_v1` | with `--cond-fn-359` only (The state step): the location of the cell the subject stands in; the player at a new game stays open |
| 799 | zero | zero | 5 in all 144 | paired bands from 0 to 65,000 (>= one bound, < the next) on four scenes of one family | none: not recognised | no: nothing in the data says what it reads |
| 84 | NPC_ in 600 of 600 | zero | 0 | 0 (461), 1 (138) | `cond_fn_84_dead_count_v1` | yes in the new-game state (0); undetermined in a run (deaths are not kept) |
| 555 | zero in 157 | zero | 5 (117), 2 (28; the reserved id 0x14 in 18), 0 (12) | 1 (148), 0 (9) | `cond_fn_555_3d_loaded_v1` | no: the interpreter keeps no 3D state |
| 248 | SCEN (180), zero (32) | zero | 0 | 0, 1 | `cond_fn_248_scene_playing_v1` | yes: the run's scene state, none playing at a new game |

Every added evaluator has its own switch (`--no-cond-fn-N` on
`cond_census`, `cond_blockers`, `quest_run` and `script_run`, and
`--no-cond-run-on` for the run-on reading; `fo4_vm::cond::Switches`); with
all of them off every census written before this step reproduces byte
for byte. In `quest_run` a quest variable the run did not attach is read
from the records and compiled scripts; in `script_run` (whose library is
the interpreter's) it is undetermined until the run attaches the quest.

`quest_run --assume-cond N=VALUE` gives every condition of index N that
value: a caller assumption, not a rule, counted in the census as such
(used only to explore past a condition the state cannot decide).

## The state step

Ten function indexes read from the state the engine holds or the records
give, each behind its own switch (`--cond-fn-N` on `cond_blockers` and
`quest_run`; `fo4_vm::cond::STATE`, `Switches::state_on`), off by
default, each under its own rule (`cond_fn_N_*` in
[hypotheses.tsv](hypotheses.tsv); pending, or supported where C1 measured
it, below). With every switch off every census
reproduces byte for byte. The subject is read as for function 14
(run-on 0 in a conversation or, with `--scene-subject-player`, in a
scene's phase lists; 2 the reference word, the player's under
`--cond-player-word`; 5 an alias of the owning quest); anything else is
undetermined with its reason. The record readings are ours
(`fo4_vm::condstate`):

- an actor base's `SNAM` (a faction FormID, then a rank byte read as
  signed; 5 bytes) and `PRKR` (a perk FormID, then a rank byte; 5 bytes),
  as [actor.md](actor.md) and the census of `stops_census` count them;
- ACBS bit 0 ([actor.md](actor.md), ACBS bit 0);
- the base's and, for an actor base, its race's `KWDA`
  (`keyword::of_base`);
- a cell's `XLCN` and a location's `PNAM` chain (`chain::is_child`);
- where a placed reference stands as stored: its interior cell, or the
  exterior cell of its worldspace at its stored position's grid square.

A base naming a template (`TPLT`) is left open for every trait: which
template gives which trait is not established.

| Index | Read | Open |
| --- | --- | --- |
| 45 | never: a named placeholder (detection is not modelled) | always |
| 46 | 1 on an actor the run killed (`--dead-state`) | any other actor: whether it lives is not in the state |
| 67 | the subject's cell: in a run where the world model places it, at a new game where its record places it | the player at a new game |
| 70 | ACBS bit 0 of an actor other than the player, against parameter 1 | the player (its sex is the caller's, `cond_fn_70_player_sex_v1`); templates |
| 71 | 1 when a member at rank 0 or more: the run's faction changes (`--factions-base`), then `SNAM` | templates; the run's undetermined ranks |
| 73 | the rank, as 71 reads it | not a member (the value for no membership is not established) |
| 74 | the value the run set (`--global-values`), else the stored one | a value the run left undetermined |
| 359 | 1 at the location named, 0 neither at it nor below it | below it (whether a parent counts is not established); a cell naming no location |
| 448 | the run's `AddPerk` and `RemovePerk` on the player (`--perks-base`), then `PRKR` | an actor whose perks the run changed; templates |
| 560 | the run's keyword changes (with a keyword reading on), then `KWDA` of base and race | a keyword absent from records that do not cover every source |
| 214 | 1 while the subject has the magic effect of parameter 1 active in the effect model (`--effects`; [effects.md](effects.md)), then at the start its base's and race's `SPLO` spells (`--effect-start-spell-lists`) | an application whose conditions or end are open; the start state without its switch; templates |
| 264 | 1 while the subject has the spell of parameter 1 in the effect model (`AddSpell`, `RemoveSpell`, an addiction), then at the start the `SPLO` lists | an addiction drawn without a seed; the start state without its switch; templates |
| 391 | never: a named placeholder (the player's first-person check; the camera is a person's choice the run does not hold) | always (`--assume-cond 391=VALUE` still answers) |
| 277 | the subject's base value of the actor value parameter 1 names (an AVIF), from the actor-value store (`--actor-values`): what a `SetValue` gave, else the records | a derived role, the XP actor value, a value the run left open; without the store |

Function 277 was added by the perk step (`cond_fn_277_base_actor_value_v1`, [perks.md](perks.md)): the
earlier games' public condition function index names it the base actor value check, and every perk's own
conditions in our census ask it with an AVIF ([perk-census.txt](perk-census.txt), section 1).

Functions 214 and 264 were added by the effect step (`cond_fn_214_magic_effect_v1`, `cond_fn_264_spell_v1`):
their first parameter names a MGEF, respectively a SPEL, in every condition of the effect census
([magic-effect-census.txt](magic-effect-census.txt), section 5); `cond_blockers` answers them from the start state only.

Three natives follow the same readings, each behind its own switch:
`GetFactionRank` (`--faction-ranks`, with `--factions-base`;
`actor_faction_rank_base_v1`), `ActorBase.GetSex` on a base other than
the player's (`--base-sex`; `actor_base_sex_acbs_v1`) and `HasPerk` on an
actor other than the player (`--perks-actors`, with `--perks-base`;
`actor_perk_actor_base_list_v1`). The stage sweep (`quest_run stages`)
now takes the run-state readings the steps before added, each fresh
interpreter starting with them.

Effect at a new game (`cond_blockers` with every reading the steps
before added, then with the ten switches on): undetermined lists 6,803
to 6,792 (11 decided; 28 against the census without
`--scene-subject-player`). The indexes leave the ranking of lists
blocked by one index not evaluated (71: 203, 560: 94, 359: 89, 67: 51,
46: 49, 70: 33, 45: 5, 448: 4); most of their conditions stay open for a
reason the state names: the fill candidate of an alias fill or the
event's subject of a node (run-on 0 or 7 outside a scene: 71 in 295
lists, 560 in 308, 359 in 65), an alias with no reference at a new game,
and where the player stands. In the stage sweep the natives these
readings answer stop no fragment that the readings before did not stop:
their receivers are alias references the run does not know.

### C1: what the game measured

C1 is published in the measuring repository at commit 19f361a:
`results/c1-windows-2026-12-05.json` (sha256 6121d3c5…), `docs/c1.md`, rows in
`results/README.md`. Windows 10, game 1.10.163, five runs; each function read
by the console's own evaluation and by the Papyrus native of the same meaning.
All nine rows of part A agree (99 judged cases; the two routes equal in all 103
cases where both answered). The rows of 46, 70, 71, 73, 74, 448 and 560 and the
natives `GetFactionRank`, `ActorBase.GetSex`, `HasPerk` (actor and player) and
`IsInFaction` are `supported` within the cases each row of
[hypotheses.tsv](hypotheses.tsv) names; templated bases were not tested and stay
open. The rows of 67 and 359 stay `pending` as the switch-off readings: C1
found that the record place is not where an actor is.

C1's corrections and additions, each behind its own switch, off by default
(`fo4_vm::cond::C1`; every mode, `cond_blockers` too but the keyword one). All
four are `observed`: their models were written after the data, so the measured
preset leaves their switches off until a confirmation run:

| Switch | Rule | What C1 found | Not measured |
| --- | --- | --- | --- |
| `--faction-rank-not-member` (with `--cond-fn-73` or `--faction-ranks`) | `faction_rank_not_member_c1_v1` | a faction the actor does not list: -2 on both routes, 6 subjects; -1 only for a listed -1 | a faction the run removed the actor from (stays open); templates |
| `--cond-place-current` (with `--cond-fn-67` or `--cond-fn-359`) | `cond_fn_67_359_current_place_c1_v1` | the game's AI moves record actors: of two, one stood 280 units from its record position, the other in an unloaded exterior (0 for its record's place) | where the AI puts an actor: one the run has not placed (a native's move, or the caller's assumed move under `--actor-positions`) stays open |
| `--cond-fn-359-parents` (with `--cond-fn-359`) | `cond_fn_359_parent_grandparent_c1_v1` | the parent and the grandparent of the current location give 1 (13 cases) | the great-grandparent and further up (open) |
| `--keywords-base-form` (with `--keywords-records`; `quest_run` only) | `keyword_base_form_own_c1_v1` | `HasKeyword` on the base form of 6 subjects for a race-only keyword: 0 (on the reference: 1) | a keyword the base's own KWDA lists (answered true from the record); templates |

Function 391 (`--cond-fn-391`, `cond_fn_391_first_person_placeholder_v1`,
pending): the public condition index list of the earlier game names it the
player's first-person check, and our own read of the data agrees (243
conditions, all on sound descriptors, idles and two spells, none with
parameters; records named for first person compare it with 1, those for third
person with 0). The run holds no camera, so it stays open with that reason,
like 45.

Effect with every model on (the before step's switches plus C1's and
`--cond-fn-391`): `cond_blockers` changes only in its header; the stage sweep
changes no stage outcome (the 42 effect entries open on 391 now name the
placeholder's reason); the 537 s replay's timeline is unchanged, and its hello
line's undetermined functions lose 73 and gain 67 (the companion before the run
places it); the quest-start test stays at 10 and 10 differences.

## What is not known

- The meaning of bytes 1-3 and 10-11 (not zero in most CTDA; kept as
  stored), of the run-on values other than 0, 2 and 5, of the last word
  outside run-on 5, of the parameters of every function but the evaluated
  ones and those the Blockers table describes, and of every function
  index but those (whose meanings are themselves pending).
- What function 799 reads (no parameter, always on an alias of the
  scene's quest, compared against paired numeric bands); and the second
  parameter of 629, an opaque word that is not a FormID.
- Whether a list is evaluated with OR groups or left to right, and how
  the game treats the OR bit on the last condition.
- What the subject of a condition is in each host record type (a quest
  log entry, a dialogue line, a package, an alias fill): run-on 0 is left
  undetermined by every evaluated function that reads a subject (72 and
  the state step's) outside a scene's phase lists read under
  `--scene-subject-player`; the others do not read it.
