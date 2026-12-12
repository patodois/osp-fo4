# Effects: chems, food, radiation and addiction

The effect model of the run (`fo4_vm::effects`), off by default, and the
record fields it reads (`fo4_plugin::effects`). It works on the actor-value
store (`spec/actor-values.md`), which must be on. EF1 measured part of it in
the game ([EF1](#ef1) below): those rules are `supported` in
[hypotheses.tsv](hypotheses.tsv) and the measured preset (`--measured`)
turns their switches on. Everything else is a pending rule behind its own
switch, held by the preset, or left open with its reason. With every switch
off, every output is unchanged.

## Switches

| Switch | What it does | Status |
| --- | --- | --- |
| `--effects` | Turns the model on (needs `--actor-values`). `Actor.EquipItem` of an ingestible (ALCH) consumes it, and `Spell.Cast` and `RemoteCast` cast a spell at their target: each applies the record's effect list (`effect_model_apply_records_v1`). An archetype 0 entry changes its actor value under the rules below; any other archetype changes nothing the model knows and leaves the actor value it names open. Without the other switches every change is left open with the switch it waits for. On an actor other than the player it rests on `effect_other_actors_v1`, which the preset holds: the application leaves its actor values open. | EF1; other actors pending |
| `--effect-duration-real` | An entry's `EFIT` duration is seconds of the run's real clock (`effect_duration_real_seconds_v1`). Without it an entry with a duration is open. | EF1 |
| `--effect-recover-modifier` | An archetype 0 entry whose magic effect has flag 0x2 moves the modifier layer by its magnitude at its start and back at its end (`effect_recover_modifier_layer_v1`). | EF1 |
| `--effect-rate-per-second` | An archetype 0 entry without flag 0x2 and with a duration changes its actor value by its magnitude every second (`effect_rate_per_second_v1`). | EF1 |
| `--effect-instant` | The same entry with duration 0 changes it once (`effect_instant_once_v1`). | EF1 |
| `--effect-layer-ef1` | The layer and sign EF1 measured, by the role the caller names: health and action points on the damage layer for a magnitude of zero or more (`effect_layer_damage_health_action_points_ef1_v1`); an instant rads entry with flag 0x4 raises rads on the modifier layer (`effect_layer_modifier_rads_ef1_v1`); an instant health entry with flag 0x4 lowers health (`effect_detrimental_health_negative_ef1_v1`). Anything else on these three is open, as is every other actor value's rate or instant change. | EF1 |
| `--effect-change-layer damage\|modifier` | The layer of a rate or an instant change of any actor value (`effect_change_damage_layer_v1`, `effect_change_modifier_layer_v1`). A rise on the damage layer restores damage, never below none; a fall adds damage. | pending |
| `--effect-change-layer-for AVIF damage\|modifier` | Repeated: the layer for one actor value, over the general one. | pending |
| `--effect-sign-detrimental` | Flag 0x4 negates the change of an attribute named by its role (`effect_detrimental_negative_v1`; part C: 5 to 4 for +1). A fall below 1 is left open, not clamped (part A saw an attribute at 1 not fall; a floor, found after the data, not judged). Flag 0x4 on another actor value is open outside EF1's health, rads and odds rules. Without the switch an entry with the flag is open. | EF1 (part C) |
| `--effect-stack-add` | The same magic effect from the same source applied again while active: a second instance, both run (`effect_stack_add_v1`). Without it the actor value is open. | EF1 |
| `--effect-stack-other-source` | With `--effect-stack-add`: from another source too (`effect_stack_other_source_add_v1`). | pending (found after EF1's data) |
| `--effect-stack add\|refresh` | Kept for old runs: add from any source (the other source's under its pending rule), or the first ended (`effect_stack_refresh_v1`, refuted by EF1: not the game's). | add EF1 and pending; refresh refuted |
| `--effect-order-record` | Two entries of one list on one actor value apply in stored order (`effect_list_record_order_v1`). Without it the actor value is open. | pending (needs a test record) |
| `--effect-conditions-continuous` | An entry's conditions and its magic effect's own are evaluated as it applies, run-on 0 the target, with the functions the engine answers: an instant applies when they hold and is skipped when false; a rate stays for its duration and runs only while its own conditions hold, read again at each native call the model sees and at each application (`effect_conditions_continuous_ef1_v1`). Undetermined leaves the actor value open with the function and its reason. A rate whose magic effect has conditions of its own and a modifier entry with conditions are open. | EF1, observed (model written after the data; off under `--measured`) |
| `--effect-conditions-at-start` | Kept for old runs: conditions read once as the entry applies (`effect_conditions_at_start_v1`). | refuted by EF1 |
| `--effect-rads-cut-health` | The rads lower the player's maximum health and the damage comes off it: health is base plus modifier less rads less damage (`effect_rads_cut_max_health_v1`), at a maximum of 1000 only; at any other maximum the health is open (PK1 reported a share of the maximum at 10,000, found after its data and not judged). Needs `--actor-value-role rads AVIF`; the preset leaves it off without that role. | EF1 (narrowed after PK1) |
| `--effect-addiction-odds` | The odds actor value named by `--actor-value-role addiction-odds AVIF` rises by a dose's instant flag 0x4 entry and goes back to its base with an instant entry without the flag whose magnitude is at least the rise (the cure); `HasSpell` of the addiction spell is 0; whether a dose addicts is open: the addiction spell's effects open from the dose, the count actor value (`--actor-value-role addiction-count`) open from the end of the item's effects (`effect_addiction_odds_ef1_v1`). The preset leaves it off without the odds role. | EF1, observed (model written after the data; off under `--measured`) |
| `--effect-addiction-odds-fit SEED` | With `--effect-addiction-odds`: a dose addicts with chance odds before the dose / 65, clamped to 0 to 1, drawn by the declared source of the leveled lists (FNV-1a over the seed, the consumer, the ingestible, the draw's number and `addiction-odds`, mixed by SplitMix64's finaliser, modulo 10^6); addicted, the spell's effects are active and the count rises by 1 at the end of the item's effects (`effect_addiction_odds_fit_v1`). The cure's end of the addiction is not modelled. | pending (fitted after EF1's data) |
| `--effect-addiction-seed SEED` | Kept for old runs: the record's chance (`effect_addiction_chance_v1`). | refuted by EF1 |
| `--effect-natives` | `Actor.AddSpell`, `RemoveSpell` and `DispelSpell` change the model; `HasMagicEffect` and `HasSpell` are answered from it (`effect_natives_v1`). An answer the model leaves open falls to the other hosts, as before. | EF1 |
| `--effect-addspell-types` | With `--effect-natives`: `AddSpell` of a spell whose `SPIT` word at byte 8 (our reading of its type) is 0 (plain) or 10 (an addiction) applies none of its entries, the spell held (`effect_addspell_plain_addiction_none_ef1_v1`); another type leaves its entries' actor values open. | EF1 |
| `--effect-addspell-ability` | With `--effect-addspell-types`: a type 4 spell (an ability) applies until `RemoveSpell`, its flag 0x2 entries on the modifier layer (`effect_addspell_ability_applies_v1`). | pending (found after EF1's data) |
| `--effect-addspell-constant` | Kept for old runs: every added spell stays until `RemoveSpell` (`effect_addspell_constant_v1`). Needs `--effect-natives`; excludes `--effect-addspell-types`. | refuted by EF1 |
| `--effect-start-spell-lists` | The player and a placed actor whose base has no template have the spells of their base's and their race's `SPLO` (`effect_start_spell_lists_v1`): `HasSpell` and function 264 answer from them. Which magic effects are active then (the lists' unconditioned entries, no other) is `effect_start_effects_v1`, which the preset holds: `HasMagicEffect` and function 214 of an effect the run did not apply are left open under it. `cond_blockers` takes the switch too. | EF1; the effects pending |
| `--cond-fn-214`, `--cond-fn-264` | Condition functions 214 (has a magic effect) and 264 (has a spell) from the model (`cond_fn_214_magic_effect_v1`, `cond_fn_264_spell_v1`); `cond_blockers` answers them from the start state. | EF1 |

The changing natives return nothing to the run: the call is recorded as
before, and the model changes beside it. Consuming does not change the
item's count in the inventory model; its `EquipItem` runs as before.

Not modelled at all: magic effect scripts (VMAD), the area, resistance to an
effect, enchantments of worn items, perks' effects, magnitude by level or by
perk, `HasMagicEffectWithKeyword`, `DispelAllSpells`, and the abilities' own
changes at the start (AV1 and E1 measured the values at the start with
whatever the abilities do already in them; under the start rule an ability's
magic effects are present but change nothing).

## What the records store

Sources:
- fopdoc's Fallout New Vegas pages give the order of the fields:
  MGEF (https://tes5edit.github.io/fopdoc/FalloutNV/Records/MGEF.html:
  `DATA` starts with the flags, a uint32; the resistance type is the fifth
  field; the archetype and the actor value follow the fields whose sizes
  place them at bytes 64 and 68; flags 0x1 Hostile, 0x2 Recover, 0x4
  Detrimental, 0x80 No Duration, 0x100 No Magnitude; archetype 0 Value
  Modifier), the effect collection
  (https://tes5edit.github.io/fopdoc/FalloutNV/Records/Subrecords/Effect.html:
  `EFID` a MGEF, `EFIT` magnitude, area, duration, conditions after), SPEL
  (https://tes5edit.github.io/fopdoc/FalloutNV/Records/SPEL.html: `SPIT`
  type), ALCH
  (https://tes5edit.github.io/fopdoc/FalloutNV/Records/ALCH.html: `ENIT`
  value, flags, a withdrawal SPEL, the addiction chance float32, a consume
  sound) and NPC_ (https://tes5edit.github.io/fopdoc/FalloutNV/Records/NPC_.html:
  `SPLO` a SPEL).
- fopdoc has no Fallout 4 page for MGEF, SPEL, ENCH or ALCH; the UESP pages
  refused automated reads.
- Our own reading of the winning records of one installation: the census is
  `magic_effect_census` (an example of `fo4-vm`), committed as
  [magic-effect-census.txt](magic-effect-census.txt) with counts, codes and bands only.

That the Fallout New Vegas order holds in Fallout 4 is our reading, kept only
as far as the census supports it; every other byte is kept as stored.

| Record | Field | Reading | Census support |
| --- | --- | --- | --- |
| MGEF | `DATA` | 152 bytes | every magic effect (831) |
| MGEF | `DATA` word 0 | the flags | of the 201 archetype 0 effects, 70 carry 0x2 and 108 carry 0x4 |
| MGEF | `DATA` byte 64 | the archetype | 0 (201), 1 (298), 34 (181), 35 (43), 36 (22), others below 15 each |
| MGEF | `DATA` byte 68 | the actor value | an AVIF in 187 of 201 archetype 0 effects and 146 of 181 archetype 34; zero for archetype 1 |
| MGEF | `DATA` byte 16 | the resistance actor value | an AVIF or zero |
| MGEF | `CTDA` after `DNAM` | the magic effect's own conditions | 284 magic effects |
| SPEL, ENCH, ALCH | `EFID`, `EFIT` | a MGEF; 12 bytes: f32 magnitude, u32 area, u32 duration | every entry |
| SPEL, ENCH, ALCH | `CTDA` after `EFIT` | the entry's conditions | 373 ALCH, 211 ENCH and 362 SPEL entries |
| ALCH | `ENIT` | 20 bytes: value, flags, the addiction SPEL, the chance f32, a sound | 352 ingestibles; 50 name a SPEL, 48 of them with a chance between 0 and 1 |
| NPC_, RACE | `SPLO` | 4 bytes, a spell | every one |
| SPEL | `SPIT` byte 8 | the type: the measuring repository's own reading for EF1 (0 a plain spell, 4 an ability, 10 an addiction); no published Fallout 4 page names it | not counted by the census; EF1's spells only |

Numbers in this table are from [magic-effect-census.txt](magic-effect-census.txt).

Radiation, addiction and hunger in the data:
- The rads are an actor value: the one the caller names as the rads
  (`--actor-value-role rads`) is named by 31 magic effects, second after
  health (73). Ingestibles change it once (122 archetype 0 entries of
  duration 0) or over a duration (15).
- Health in ingestibles: 322 archetype 0 entries without flag 0x2 and with a
  duration (the shape `effect_rate_per_second_v1` reads), 6 of duration 0.
- Addiction: the ALCH `ENIT` spell and chance above; the census also counts
  game settings whose editor IDs hold `rad` (46), `addict` (4) and
  `withdraw` (1); the model reads none of them.
- Hunger and thirst: no game setting's editor ID holds the words; the model
  has nothing of them.

## Which natives and functions

The censuses rank, among the effect natives and condition functions:
- condition function 214 (its first parameter a MGEF: 92 conditions; on PERK,
  INFO, MGEF, SPEL, TERM, ENCH and QUST) and 264 (a SPEL: 9; INFO and PACK);
- in the scripts (`stops_census` section 9,
  [quest-run-onward-census.txt](quest-run-onward-census.txt)): call sites of
  `EquipItem` 105, `Cast` 100, `AddSpell` 79, `RemoveSpell` 56,
  `HasMagicEffect` 36, `Dispel` 30, `DispelSpell` 6,
  `RegisterForMagicEffectApplyEvent` 6, `HasSpell` 5, `RemoteCast` 2 and
  `HasMagicEffectWithKeyword` 2; handlers with code: `OnEffectStart` 161 and
  `OnEffectFinish` 70 (on active magic effects, whose scripts the model does
  not run), `OnMagicEffectApply` 7;
- in the stage sweep: `AddSpell` (55), `RemoveSpell` (38) and `Cast` (21) are
  recorded effects, never blockers; `HasMagicEffect` is a blocker only in the
  script census ([vm-blockers.txt](vm-blockers.txt)).

## The headless timeline

`tests::effects::headless_timeline_two_chems_and_a_radiation_source` (synthetic
records): the player, health 105 by E1 with 30 damage, takes chem A (Strength
+2 for 10 s with flag 0x2; health 5 a second for 4 s) at 0, a radiation
source (rads 10 a second for 3 s) at 2, chem B (Strength +3 for 6 s, addiction
chance 0.5) at 5, every switch on. Strength reads 7, 10 from 5 s, 8 at 10 s, 5
at 11 s; health 75, 80, 85, then rads at a maximum of 105: open from 3 s,
since EF1 read the cut at a maximum of 1000 only (after PK1; see the rads
row below); carry
weight is open while Strength carries a modifier (E1 is measured without
one). Without the stacking rule Strength is open from 5 s. The test turns
the pending caller-named layers and stacking on to show them; the EF1 tests
(`tests::ef1`) take EF1's own numbers.

## Counts with the model on

Every model of the steps before on (the damage model included), then the
effect model, counted again after EF1 on the commit before EF1's and on EF1's
(the first with every effect switch of before, the second with EF1's set:
`--effects`, the duration, recover, rate, instant, `--effect-layer-ef1`,
`--effect-stack-add`, `--effect-conditions-continuous`, the rads cut,
`--effect-addiction-odds`, the natives, `--effect-addspell-types`, the start
lists and functions 214 and 264):
- Stage sweep: no stage outcome changes between the two, and no line outside
  the effect entries, the rules relied on and the switches. The model applies
  17 casts (4 more name no target), 24 `AddSpell` and 3 `RemoveSpell` calls;
  none of the `AddSpell` calls names a plain or an addiction spell. Of the
  entries: 8 with no actor value changed, 8 of archetype 34 open, 34
  undetermined by their conditions (all on function 391, which the engine
  does not evaluate), 6 magic effects' scripts not run. The 9 rates per second
  of before are rads entries without flag 0x4: EF1 did not cover them, so
  they are open with EF1's set. 4 items rely on `effect_other_actors_v1`,
  which the sweep runs as a pending rule (the measured preset holds it). No
  `HasMagicEffect` or `HasSpell` call is reached, and no ingestible is
  consumed.
- `cond_blockers` (with `--cond-fn-214`, `--cond-fn-264` and
  `--effect-start-spell-lists`): no list changes, before or after EF1; neither
  function occurs in the scene, stage, alias or story lists it evaluates.
- The 537-second replay and the second walk's record, off and with
  `--measured`: the off runs are the same as before EF1's apart from the
  timing lines; with `--measured` only the preset and switch lines change.
  The model applies nothing in either record: no ingestible is consumed and
  no spell cast reaches it.
- The preset on the 537-second record: 48 rules on, 27 held before EF1; 63
  on, 29 held after without the rads and odds roles in the run's arguments
  (their two entries then stay off and say so), 65 on with them. On the
  second walk's record, whose arguments name no damage resistance, one fewer
  each (47, then 62 and 64).
- After part C (`effect_detrimental_negative_v1` measured on attributes,
  `--effect-sign-detrimental` on in the preset): 64 on, 29 held on the
  537-second record (65 on with the rads and odds roles, one more each); 63
  and 65 on the second walk's record. Both replays off are the same as
  before apart from the timing lines; with `--measured` only the preset and
  switch lines change (the model applies nothing). The stage sweep with
  EF1's set gains only the switch's line: no entry with flag 0x4 on an
  attribute is applied in it.

## EF1

EF1 (`patodois/osp-f4se-measure` at commit 2d63ed2,
`results/ef1-windows-2026-12-06.json`, sha256
`e06415e4fb3facb5acb2f7fb80608b68e88a6b1a6b0ad61147792b3e7543e419`;
`docs/ef1.md`) measured the model on Windows 10 (game 1.10.163.0, F4SE
0.6.23), parts A and B of 2026-12-06, with the game's own items and spells on
a test save's player and, for the start spells, on placed actors. Each
`supported` row of [hypotheses.tsv](hypotheses.tsv) cites its numbers.

| Rule | EF1 | In the model |
| --- | --- | --- |
| `effect_model_apply_records_v1` | confirmed: the records' magnitudes (40, 9, +1, +250) | measured on the player; other actors held (`effect_other_actors_v1`) |
| `effect_rate_per_second_v1` | confirmed: slopes 3.9984 and 4.5031 a second, linear | measured |
| `effect_duration_real_seconds_v1` | confirmed: a 10 s entry ends at 10.373 s and 10.3595 s at timescales 20 and 40 | measured |
| `effect_change_damage_layer_v1` | confirmed for health and action points | `effect_layer_damage_health_action_points_ef1_v1`; the caller-named form stays pending |
| `effect_recover_modifier_layer_v1` | confirmed: +1 from 0.4 s, back after; +250 | measured |
| `effect_instant_once_v1` | confirmed: +9 within 0.34 s | measured |
| `effect_change_modifier_layer_v1` | confirmed for rads (+12, +7, +4, the base fixed) | `effect_layer_modifier_rads_ef1_v1`; the caller-named form stays pending |
| `effect_detrimental_negative_v1` | confirmed (part C, b96c237): perception 5 to 4 for +1 from 0.34 s to 12.05 s, health -30 for +30 again | measured on attributes (one attribute, from 5, magnitude 1); health in `effect_detrimental_health_negative_ef1_v1`; a fall below 1 open |
| `effect_stack_add_v1` | confirmed: the same item twice 80 (refresh 48.89), the same spell twice +2 | measured for the same source; another source pending |
| `effect_stack_refresh_v1` | corrected: no refresh | refuted |
| `effect_conditions_at_start_v1` | corrected: read during the effect (27.006 against 20; 22.992 against 30) | refuted; `effect_conditions_continuous_ef1_v1` |
| `effect_rads_cut_max_health_v1` | confirmed: 900 at 100 rads, 850 with 50 damage; 500, 450; 1000 at 0 | measured at a maximum of 1000; the engine's smaller-of-two reading (900 with the damage) is corrected to the cut EF1 fitted. Narrowed after PK1 (`fbf06f0`): at 1000 "less the rads" and "a share" agree, and PK1 reported 5000 at 10,000 with 500 rads, so other maximums are open |
| `effect_natives_v1` | confirmed | measured |
| `effect_addspell_constant_v1` | corrected: a plain spell and an addiction spell apply nothing; part C again with the attributes at 5 (type 10's -1 entries left them at 5, count 0) | refuted; `effect_addspell_plain_addiction_none_ef1_v1`; abilities pending |
| `effect_start_spell_lists_v1` | confirmed for placed actors and the player | `HasSpell` measured; the effects active at the start pending (`effect_start_effects_v1`) |
| `cond_fn_214_magic_effect_v1`, `cond_fn_264_spell_v1` | confirmed (0, 1; 0, 1, 0) | measured |
| `effect_addiction_chance_v1` | corrected: 0 of 300 at the record's 0.1; the odds actor value governs it (-70 at rest, +25 a dose, reset by the cure) | refuted; `effect_addiction_odds_ef1_v1`; the fit p = odds / 65 pending |
| `effect_list_record_order_v1` | held: no game record shows it | pending |

Not covered by EF1, and so open or held: actors other than the player
(except the start lists); a negative magnitude on health or action points;
flag 0x4 on action points and other actor values, and on attributes beyond part C's case (other attributes than the one measured, magnitudes above 1, starting values other than 5, a fall below 1); rads entries
without flag 0x4 or with a duration; a modifier entry with conditions and a
rate whose magic effect has conditions of its own; abilities given by
`AddSpell`; whether a dose addicts; a new game's actors and templated bases
for the start lists; which effects are active at the start.

Found after EF1's data and not judged, each pending behind its switch: the
attribute floor at 1 (not in the model at all: no clamp; a fall below 1 is
left open), abilities applying through `AddSpell` (part C reported charisma
5 to 6 again), stacking from another source, and the addiction fit. Also
reported by part C and not in the model: a fall of a temporary modifier
read inside the percentage's denominator, a rise outside it.

Not judged in the rads rule: in EF1's own console batches a restoreav took
rads that entries had raised (7, 4) back to 0, which a modifier would not
do. The preset holds the script `RestoreValue` (`av_natives_store_v1`), so no
run answers from it; the next measurement checks it.

## Next measurement

- Part C ran (b96c237): the sign on attributes is measured; the floor and
  abilities through `AddSpell` stay reported. A run naming them beforehand
  judges them: an attribute at 1, 2 and 3 under -1 and -2 entries, and an
  ability added at 5 then removed.
- Part D (the addiction fit named beforehand): `effect_addiction_odds_fit_v1`.
- The rads layer: a console modav and a restoreav on rads after a rads entry.
- `effect_list_record_order_v1` needs a test record, which only a plugin of
  ours can carry; none may load in the measuring game.
