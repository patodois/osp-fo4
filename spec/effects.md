# Effects: chems, food, radiation and addiction

The effect model of the run (`fo4_vm::effects`), off by default, and the
record fields it reads (`fo4_plugin::effects`). It works on the actor-value
store (`spec/actor-values.md`), which must be on. Nothing about effects is
measured. Every behaviour below is a pending rule in
[hypotheses.tsv](hypotheses.tsv), behind its own switch, or is left open with
its reason. With every switch off, every output is unchanged.

## Switches

| Switch | What it does |
| --- | --- |
| `--effects` | Turns the model on (needs `--actor-values`). `Actor.EquipItem` of an ingestible (ALCH) consumes it, and `Spell.Cast` and `RemoteCast` cast a spell at their target: each applies the record's effect list (`effect_model_apply_records_v1`). An archetype 0 entry changes its actor value under the rules below; any other archetype changes nothing the model knows and leaves the actor value it names open. Without the other switches every change is left open with the switch it waits for. |
| `--effect-duration-real` | An entry's `EFIT` duration is seconds of the run's real clock (`effect_duration_real_seconds_v1`). Without it an entry with a duration is open. |
| `--effect-recover-modifier` | An archetype 0 entry whose magic effect has flag 0x2 moves the modifier layer by its magnitude at its start and back at its end (`effect_recover_modifier_layer_v1`). |
| `--effect-rate-per-second` | An archetype 0 entry without flag 0x2 and with a duration changes its actor value by its magnitude every second (`effect_rate_per_second_v1`). |
| `--effect-instant` | The same entry with duration 0 changes it once (`effect_instant_once_v1`). |
| `--effect-change-layer damage\|modifier` | The layer of a rate or an instant change (`effect_change_damage_layer_v1`, `effect_change_modifier_layer_v1`). A rise on the damage layer restores damage, never below none; a fall adds damage. |
| `--effect-change-layer-for AVIF damage\|modifier` | Repeated: the layer for one actor value, over the general one. |
| `--effect-sign-detrimental` | Flag 0x4 negates the change (`effect_detrimental_negative_v1`). Without it an entry with the flag is open. |
| `--effect-stack add\|refresh` | The same magic effect applied again to a target while active: a second instance, or the first ended (`effect_stack_add_v1`, `effect_stack_refresh_v1`). Without it the actor value is open. |
| `--effect-order-record` | Two entries of one list on one actor value apply in stored order (`effect_list_record_order_v1`). Without it the actor value is open. |
| `--effect-conditions-at-start` | An entry's conditions and its magic effect's own are evaluated once as it applies, run-on 0 the target, with the functions the engine answers (`effect_conditions_at_start_v1`). False skips the entry; undetermined leaves it and its actor value open, with the function and its reason. Without the switch an entry with conditions is open. |
| `--effect-rads-cut-health` | The player's health is at most its base plus modifier less the rads actor value (`effect_rads_cut_max_health_v1`). Needs `--actor-value-role rads AVIF`. |
| `--effect-addiction-seed SEED` | The addiction (`effect_addiction_chance_v1`): drawn with the declared source of the leveled lists (FNV-1a over the seed, the consumer, the ingestible, the draw's number and `addiction`, mixed by SplitMix64's finaliser, modulo 10^6) against the record's chance. Without a seed the addiction spell is open for the consumer. |
| `--effect-natives` | `Actor.AddSpell`, `RemoveSpell` and `DispelSpell` change the model; `HasMagicEffect` and `HasSpell` are answered from it (`effect_natives_v1`). An answer the model leaves open falls to the other hosts, as before. |
| `--effect-addspell-constant` | A spell `AddSpell` (or an addiction) gives stays until `RemoveSpell`, its flag 0x2 entries on the modifier layer for as long (`effect_addspell_constant_v1`). Needs `--effect-natives`. Without it an added spell's actor values are open. |
| `--effect-start-spell-lists` | At the start an actor has exactly the spells of its base's and its race's `SPLO` and no other active effect (`effect_start_spell_lists_v1`). A templated base leaves it open. `cond_blockers` takes it too. |
| `--cond-fn-214`, `--cond-fn-264` | Condition functions 214 (has a magic effect) and 264 (has a spell) from the model (`cond_fn_214_magic_effect_v1`, `cond_fn_264_spell_v1`); `cond_blockers` answers them from the start state. |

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
at 11 s; health 75, 80, 85, 90, then the rads cut takes it to 85 at 4 s and 75
at 5 s; carry weight is open while Strength carries a modifier (E1 is measured
without one). Without the stacking rule Strength is open from 5 s.

## Counts with the model on

Every model of the steps before on (the damage model included), then the
effect model with every switch above:
- Stage sweep: no stage outcome changes (the same complete, blocked and
  cascade lines). The model applied 17 casts (4 more name no target) and 52 of
  55 `AddSpell` calls, ended 10 of 38 `RemoveSpell` calls (the others name a
  spell the run does not resolve). Of the entries: 9 rates per second, 30 with
  no actor value changed, 9 of archetype 34 left open, 42 left undetermined by
  their conditions (all on function 391, which the engine does not evaluate),
  1 added-spell entry without flag 0x2 open; 28 magic effects' scripts not run.
  No `HasMagicEffect` or `HasSpell` call is reached, and no ingestible is
  consumed.
- `cond_blockers` (with `--cond-fn-214`, `--cond-fn-264` and
  `--effect-start-spell-lists`): no list changes; neither function occurs in
  the scene, stage, alias or story lists it evaluates.
- The 537-second replay: the timeline is the same; the census gains the
  switch lines and its talk line loses function 214 from the undetermined
  functions of the hello lines (3,521 undetermined lines, 3,505 with the
  model; 306 hold in both).
- The quest-start test: 10 differences, before and after.

## Measurement request

Every row needs the AV1 snapshot harness (base, modifier and current value of
each named actor value, read together) and a test plugin of our own whose
ingestibles and spells carry one entry each with known magnitude and duration;
the player in a quiet interior, no other effect active, health damaged by
script where the row says so. Snapshots are timed on the real clock.

| Rule | The read that settles it | The situation it needs |
| --- | --- | --- |
| `effect_model_apply_records_v1` | Base, modifier and current value of the named actor value before and after consuming one archetype 0 ingestible, and one archetype 34 | the test plugin's ingestibles on the player |
| `effect_duration_real_seconds_v1` | Snapshots every 0.5 s across a 10 s entry's end, at timescale 20 and at another timescale | the timescale global set by console between two runs |
| `effect_recover_modifier_layer_v1` | An attribute's base, modifier and current value during and after a flag 0x2 entry | an attribute entry of +2 for 10 s |
| `effect_rate_per_second_v1` | Health every 0.25 s during a healing entry of M for T s | health damaged by 50 first |
| `effect_instant_once_v1` | Health just before and 0.1 s after a duration 0 healing entry | health damaged first |
| `effect_change_damage_layer_v1`, `effect_change_modifier_layer_v1` | Which layer moved after a healing entry (damage falls, base and modifier stay?) and after a rads entry (modifier or base?); a healing entry at full health | as above, and a rads entry of known magnitude |
| `effect_detrimental_negative_v1` | The value before and after a flag 0x4 entry of positive magnitude | a test magic effect with the flag |
| `effect_stack_add_v1`, `effect_stack_refresh_v1` | The attribute every second after the same chem twice, 2 s apart | the attribute entry above |
| `effect_list_record_order_v1` | Health after one ingestible with a damaging and a restoring entry, in both orders, from full health | two test ingestibles |
| `effect_conditions_at_start_v1` | Whether an entry conditioned on health below a half starts when health falls below it during the duration | health damaged by script mid-duration |
| `effect_rads_cut_max_health_v1` | Health's base, modifier and current value and the rads at rads 0, 100 and 500 (set by script), at full health and after damage | rads set by script |
| `effect_addiction_chance_v1` | Addicted or not over 200 consumptions of a known-chance ingestible from a cured state, then whether repeated use raises it | a cure between draws |
| `effect_natives_v1` | `HasMagicEffect` before, during and after a cast; `HasSpell` after `AddSpell` and `RemoveSpell` | a test script on the player |
| `effect_addspell_constant_v1` | The attribute at 1, 6 and 30 s after `AddSpell` of a spell with a 5 s entry, then after `RemoveSpell` | the test script |
| `effect_start_spell_lists_v1` | `HasSpell` on a sample of placed actors for each spell their base and race list and one they do not, after a new game | a new game, cells loaded |
| `cond_fn_214_magic_effect_v1`, `cond_fn_264_spell_v1` | A stage log entry conditioned on each function, set before and during the effect (after `AddSpell`) | a test quest |
