# Actor values, derived values and the level

The first step of the mechanics: an actor-value store kept by the run
(`crates/fo4-vm/src/avstore.rs`), read from the records
(`crates/fo4-plugin/src/stats.rs`) and changed by the run's scripts. It
answers condition functions 14 (an actor value) and 80 (the level) and the
actor-value and level natives in place of the caller's assumptions. It is
off by default: `quest_run new-game` and `stages` take `--actor-values`
with the player's base (`--player-base EDITOR_ID`) and the six actor-value
records the measured formulas speak of, named by the caller
(`--actor-value-role ROLE PLUGIN:OBJECTID`, ROLE one of `health`,
`action-points`, `carry-weight`, `strength`, `endurance`, `agility`, all
six required, and optionally `perception`, `charisma`, `intelligence`,
`luck`, `experience`): the
measurement named them by the console's words, and which record is which
is the caller's local knowledge, kept outside the repository like every
record name. The caller may set the player's level (`--player-level N`) and
a base (`--set-actor-value HOLDER|player AV N`); both are assumptions of the
caller (`av_set_by_caller_v1`), as the situation file's `level` and `av`
directives give them.

Every layout below is our own reading of the winning records of one
installation (base game and six expansions), with the census method of
[actor.md](actor.md): sizes, value distributions and the share of four-byte
words that resolve to a winning record of the expected type
(`av_census`, counts in [actor-values-census.txt](actor-values-census.txt)).
No format documentation, editor or third-party reader was consulted. What
the game does with the fields is behaviour; each use is a rule of
[hypotheses.tsv](hypotheses.tsv).

## Record layouts

| Record | Field | Layout | Measurement |
| --- | --- | --- | --- |
| AVIF | NAM0 | four bytes, an f32 | all 433 winning records; 389 are 0, 9 are 100, 14 are -70, the rest small (-1 to 30) |
| AVIF | AVFL | four bytes, a word of bits | all 433 |
| AVIF | NAM1 | four bytes, a word | 8 in 351, 9 in 38, absent in 44 |
| RACE, NPC_ | PRPS | pairs of a four-byte FormID and an f32, 8 bytes each | in all 110 RACE and all 4,363 NPC_. NPC_: 45,566 pairs, 45,490 naming a winning AVIF, 76 an id below 0x800 that names no record; 419 values negative, 3 not whole. RACE: 1,446 pairs, 1,109 naming a winning AVIF, 337 an id below 0x800 that names no record |
| NPC_ | ACBS | 20 bytes; the flag word at 0, a u16 at 6, 8, 10, the template flags at 14 ([actor.md](actor.md)) | flag bit 7 clear in 4,119: the u16 at 6 is 1 to 95 (1 in 1,418); set in 242: the u16 at 6 is 750 to 8000 (1000 in 205, 750 in 20, 1500 in 7), the u16 at 8 0 to 91 and the u16 at 10 0 (153) or 20 to 100, never below the u16 at 8. 2 NPC_ do not read (a FormID of a plugin the load order lacks) |
| NPC_ | RNAM, TPLT | four-byte FormIDs: the race and the template | [actor.md](actor.md) |

Our reading of ACBS (`stats::ActorLevel`): with bit 7 clear the u16 at 6 is
the level; with bit 7 set it is a multiple of the player's level in
thousandths, bounded below by the u16 at 8 and above by the u16 at 10 when
that is not 0. The bands support the reading; the game's arithmetic is not
measured (`av_level_relative_v1`, pending).

## Rules

Measured (`supported`), from the published E1 of the measuring repository
(`patodois/osp-f4se-measure`, `results/e1-windows-2026-12-05.json`, commit
99a1348): the player's maximum health, action points and carry weight
against the level L and one attribute, 44 points, levels 1 to 50 and
attributes 1 to 10 set with no other change, fitted on a constant, L-1, X-1
and (L-1)(X-1) with the four other attributes at 10 as negative controls.

| Rule | Formula | Largest residual of the fit |
| --- | --- | --- |
| `av_player_max_health_e1_v1` | 80 + 5E + (L-1)(2.5 + 0.5E), E the Endurance | 5.7e-14 |
| `av_player_max_action_points_e1_v1` | 60 + 10A, A the Agility | 9.9e-14 |
| `av_player_max_carry_weight_e1_v1` | 200 + 10S, S the Strength | 5.7e-14 |

Measured (`supported`), from the published AV1 (same repository,
`results/av1-windows-2026-12-05.json`, commit a156b5d; Windows 10, game
1.10.163.0, F4SE 0.6.23; [docs/av1.md](https://github.com/patodois/osp-f4se-measure/blob/a156b5d/docs/av1.md)
fixed the decision rules before the runs):

| Rule | What AV1 measured | Numbers |
| --- | --- | --- |
| `av_xp_level_curve_v1` | the total XP to obtain level L is 200(L-1) + 75(L-1)(L-2)/2; the XP actor value is a running total of the XP given; the level is the highest L whose total it reaches | exact at all 101 levels 1 to 101 in both parts; 10 of 10 console steps: 199 gives 1, 200 gives 2, 474 gives 2, 475 gives 3, 5,476 gives 11 |
| `av_reward_xp_av1_v1` | `Game.RewardPlayerXP(N, direct)`: N when direct, else N(1 + 0.03I), I the Intelligence, a float never rounded | 8 of 8 rewards; 17 at I 1 gave 17.51, 2 at I 10 gave 2.60, 3 at I 1 gave 3.09 |
| `av_value_layers_av1_v1` | value = base + modifier - damage; `SetValue` sets the base (maximum moves, damage kept), `DamageValue` lowers the value, `RestoreValue` raises it at most to no damage, `ModValue` moves the maximum and the value, not the base | 2 actors x 2 values x 8 steps, every step agreeing; whether `ModValue`'s modifier is the permanent or the temporary one cannot be told by these reads, and the store keeps one modifier |
| `av_level_relative_zero_av1_v1` | a relative level is not raised to 1 (`observed`: the model was written after the data; the measured preset holds it) | a word of 750 at player level 1 reads 0 |

Measured (`supported`), from the published DM1 (same repository,
`results/dm1-windows-2026-12-06.json`, commit 5f2c8f7, sha256
`10288e97f80ea91d086c855a870f62b86535888eccb09ed6803b060c1ec67d7b`; Windows
10, game 1.10.163.0, F4SE 0.6.23): six placed actors of levels 2 to 14, a
creature among them, against their records. Off by default
(`--av-npc-derived-dm1`, which `--measured` turns on):

| Rule | What DM1 measured | Not tested |
| --- | --- | --- |
| `av_npc_action_points_dm1_v1` | an actor's action points are its listed sum (race and base PRPS, 0 when none lists it) plus 60 + 10A, A its Agility as read in the run | levels outside 2 to 14; an Agility changed in the run |
| `av_npc_carry_weight_dm1_v1` | an actor's carry weight is its listed sum plus 200 + 10S, S its Strength | as above |

The store takes A and S from its own value of the actor's attribute: the
caller's value, or the listed sum plus 4 under the pending
`--av-npc-attributes-plus-four`; otherwise the derived value stays open, and
the measured preset holds it. NPC health stays without a rule: E1's player
formula fails for all six; the listed sum holds for four (levels 5 to 14); two
(levels 2 and 6, Endurance 4) read listed + 10(L-1), a model found after the
data, not a rule.

`av_value_base_minus_damage_v1` is `refuted` by the last but one row
(`ModValue` does not leave the value undetermined).

The store: a new game starts at 0 XP (`--player-level` leaves the XP open:
AV1 read the level's total plus 1 after `setlevel`, reported, not judged);
`RewardPlayerXP` adds to it and sets the level from the curve (one that is
not direct needs the `intelligence` role; without it the XP and the level
go open); a change of the XP actor value through `SetValue`, `ModValue`,
`DamageValue` or `RestoreValue` leaves both open (the XP actor value's
layers were not measured); `GetValue` of the `experience` role reads the
total.

Pending (`spec/hypotheses.tsv`, with what would settle each):

| Rule | What it assumes |
| --- | --- |
| `av_player_derived_outside_e1_v1` | the three formulas outside E1's range (a level above 50, an attribute outside 1 to 10) |
| `av_base_records_v1` | an actor's base value is the sum of its race's and its untemplated base's PRPS values for that actor value. AV1 agreed on 37 of 75 listed rows; the NPC attributes (below), one creature's heal-rate multiplier (200 for 100 listed) and one player value (1 for 0.5) did not |
| `av_npc_attributes_plus_four_v1` | an NPC's listed attribute reads the listed sum plus 4 (AV1, 35 rows of 5 actors, observed after the run; the source of the 4 is not identified). Off by default (`--av-npc-attributes-plus-four`): without it an NPC's seven attributes are open. NPC action points and carry weight are DM1's (above); NPC health has no rule and stays open |
| `av_base_avif_default_v1` | with no PRPS entry, the AVIF's NAM0. AV1: 43 of 45 unlisted rows, every NPC row among them; two player resistances read 5 and 10 where the default is 0 |
| `av_level_record_v1` | an actor's level is its base's ACBS u16 at 6 (bit 7 clear); the player's start level is its base's |
| `av_level_relative_v1` | bit 7 set: the player's level times the word in thousandths, bounded by the u16 at 8 as written and at 10 when not 0; a result that is not whole is left undetermined |
| `av_level_relative_floor_v1` | a relative level that is not whole is rounded down (`--av-level-relative-floor`). AV1 saw floor with the bounds as written at 170 of 170 points of 10 actors after the run; not judged |
| `av_natives_store_v1` | `GetValue`, `GetBaseValue`, `SetValue`, `DamageValue`, `RestoreValue`, `ModValue`, `GetLevel` and `RewardPlayerXP` read and change the store |
| `cond_fn_14_actor_value_v1`, `cond_fn_80_level_v1` | functions 14 and 80 compare the store's value and level of the run-on subject |
| `av_set_by_caller_v1` | the caller's `--player-level` and `--set-actor-value` (the situation's `level` and `av`) |

Left out, each with its reason in the answer: every other derived value or
contribution (perks, effects, equipment, regeneration, radiation, damage
resistance), derived values of actors other than the player (no
measurement), the base value of a derived value, templated actor bases
(which template gives which value is not established), a change with an
undetermined amount (open until the next `SetValue`), placed objects that
are not actors.

`--assume-actor-value HOLDER AV N` stays: the caller's answer, read before
the store by `GetValue` and function 14, counted apart ("answered from the
caller's assumption").

## Observations (not rules)

- The player's base in the data: ACBS bit 7 clear, level word 1; its PRPS
  gives health 40, action points 0 and each of the seven attributes 1; its
  race's PRPS gives health 40. 40 + 40 = 80 is E1's health constant, and
  attributes of 1 at level 1 give E1's fitted intercepts (85, 70, 210). The
  store answers the player's derived values from E1, not from these sums.
- Game settings (GMST) hold 200 and 10, 60 and 10, and 5 and 2.5, the
  constants of the carry weight, action points and health formulas; no
  setting of 0.5 was found among those named for health. Two health level
  bonus settings hold 5 (one named for NPCs) and 0 (one named for the
  player). Settings named for XP: two integers of 200 and 75 and two floats
  of 1 and 0.03. Four leveled-actor multipliers named by difficulty hold
  0.4, 0.7, 1 and 1.25. None of this says the game computes anything this
  way.

## What the store removes

From the existing censuses (store on, against store off, same data and
switches otherwise):

- Conditions (`cond_blockers`, [conditions.md](conditions.md)): function
  14 leaves the "not evaluated" ranking, where it alone blocked 111 lists.
  With only `--actor-values`, 0 lists change outcome: their subject is not
  known at the start (an alias with no forced reference, run-on 0 or 7, the
  player's reference word off). With `--cond-player-word` as well, 17 lists
  become determined, all false: 1 alias fill, 14 story-event lists and 2
  node lists.
- Script stops (`quest_run stages`, [quest-run-stages.txt](quest-run-stages.txt)):
  `GetLevel` no longer stops 8 stage fragments and 1 cascade; 4 more stage
  fragments complete (5,555 to 5,559) and the 4 others go on to stop on
  another native. `GetValue` still stops 53 stage fragments and 21
  cascades: the store answers 15 calls, and leaves 472 whose receiver is
  undetermined, 62 on a placed object, 11 whose actor value is undetermined
  and 1 on a templated base.

## Measurement wanted

AV1 answered the curve, the rewards and the value changes. Still open: the
source of the NPC attributes' 4; a rule for NPC health (DM1: the listed sum
for four actors, listed + 10(L-1) for two); the two player resistances; the rounding and bounds of
relative levels judged by a run that fixes them first; whether `ModValue`'s
modifier is permanent or temporary (a save and reload, or a function that
reads one modifier); the XP after `setlevel`.
