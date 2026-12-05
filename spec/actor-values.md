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
`action-points`, `carry-weight`, `strength`, `endurance`, `agility`): the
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

Pending (`spec/hypotheses.tsv`, with what would settle each):

| Rule | What it assumes |
| --- | --- |
| `av_player_derived_outside_e1_v1` | the three formulas outside E1's range (a level above 50, an attribute outside 1 to 10) |
| `av_base_records_v1` | an actor's base value is the sum of its race's and its untemplated base's PRPS values for that actor value |
| `av_base_avif_default_v1` | with no PRPS entry, the AVIF's NAM0 |
| `av_value_base_minus_damage_v1` | the value is the base less the damage; `SetValue` sets the base, `DamageValue` and `RestoreValue` move the damage, never below none |
| `av_level_record_v1` | an actor's level is its base's ACBS u16 at 6 (bit 7 clear); the player's start level is its base's |
| `av_level_relative_v1` | bit 7 set: the player's level times the word in thousandths, bounded by the u16 at 8 and at 10; a result that is not whole is left undetermined |
| `av_natives_store_v1` | `GetValue`, `GetBaseValue`, `SetValue`, `DamageValue`, `RestoreValue` and `GetLevel` read and change the store |
| `cond_fn_14_actor_value_v1`, `cond_fn_80_level_v1` | functions 14 and 80 compare the store's value and level of the run-on subject |
| `av_xp_level_curve_v1` | the XP each level needs: registered, not used; nothing in the engine gains XP yet |
| `av_set_by_caller_v1` | the caller's `--player-level` and `--set-actor-value` (the situation's `level` and `av`) |

Left out, each with its reason in the answer: every other derived value or
contribution (perks, effects, equipment, regeneration, radiation, damage
resistance), derived values of actors other than the player (no
measurement), the base value of a derived value, templated actor bases
(which template gives which value is not established), a value `ModValue`
changed (which modifier it changes is not measured) or a change with an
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

The XP curve and the pending rules above need the real game: `setlevel` L
for L = 1 to 12 with a read-out of the level, the XP actor value and the
XP to the next level at each; XP given in known amounts (`modav` of the XP
actor value, a quest reward) until the level read-out changes; `GetValue`
and `GetBaseValue` of actor values a race's and a base's PRPS name, on the
player and on placed actors; the level of actors whose base sets bit 7,
after `setlevel` 7 and 20; `ModValue`, `DamageValue` and `RestoreValue`
then `GetValue` and `GetBaseValue`.
