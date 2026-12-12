# Damage, health loss and death

The damage model of the run (`fo4_vm::damage`), off by default, and the
record fields it reads (`fo4_plugin::damage`). It works on the actor-value
store (`spec/actor-values.md`) and the inventory model (`spec/items.md`), and
both must be on. E2 and DM1 measured cases in the running game (below,
[E2](#e2-what-the-game-measured) and [DM1](#dm1-hits-counted-deaths-and-npc-values)).
Their rules are `supported` within the cases they covered, each behind its own
switch, off by default. Every other behaviour is either a pending rule in
[hypotheses.tsv](hypotheses.tsv), behind its own switch, or is left open with
its reason. A model found after the data (the player's factor 2) is a pending,
labelled switch, never on by default and never turned on by `--measured`.

## Switches

| Switch | What it does |
| --- | --- |
| `--damage-model` | Turns the model on. It needs `--actor-values`, `--inventories` and `--damage-resist-av PLUGIN:OBJECTID`, the damage resistance actor value the caller names. A hit's loss is computed and taken off the target's health as damage (`damage_hit_health_damage_v1`, pending). `IsDead`, condition 46, `Kill` and `Resurrect` go to the model first. |
| `--assume-attack ATTACKER TARGET KIND AMOUNT[@S]` | A caller's hit (new-game only). KIND and AMOUNT are one of: `physical` with D; a damage type (`PLUGIN:OBJECTID` of a DMGT) with D; `weapon` with the weapon's `PLUGIN:OBJECTID` (a ranged hit); `melee` or `melee-power` with the melee weapon's `PLUGIN:OBJECTID`. D is the loss at resistance 0, as E2 defines it. |
| `--assume-hit REF` | Unchanged. With the model on, the hit gives no damage: the loss is undetermined and the target's health is left open. |
| `--damage-melee-weapon` | DM1, measured. An actor's melee hit on the player has D = 0.825 x its weapon record's base damage, a power attack 1.5 x that (`damage_melee_weapon_dm1_v1`). |
| `--damage-formula-dm1` | DM1, measured. An actor's physical hit on the player at DM1's D and R follows the formula with the multiplier bounded, its four settings read from the data (`damage_physical_formula_dm1_v1`). It needs `--damage-settings`. |
| `--damage-settings F E MIN MAX` | The editor IDs of the four game settings the physical formula reads: factor, exponent, lower and upper bound of the multiplier. They name records of the person's game, so they stay in the caller's own argument file. A setting not found leaves the loss open; settings that are not DM1's (0.15, 0.365, 0.05, 0.99) do not take the measured rule. |
| `--damage-outside-e2` | Physical damage outside what E2 and DM1 measured follows the formula with E2's settings (`damage_physical_outside_dm1_v1`, pending). The player's hit at a resistance above 0 stays open. The bounds are `damage_reduction_bounds_v1`. |
| `--damage-type DMGT AVIF F E MIN MAX` | Repeated. A damage type the caller names follows the formula with these settings and this resistance actor value (`damage_typed_formula_v2`, pending). The player's typed hit at a resistance above 0 stays open. |
| `--damage-armour-rating` | DM1, measured. The player's damage resistance for a physical hit adds the FNAM ratings of the untemplated armours it wears (`damage_armour_rating_dm1_v1`). |
| `--damage-armour` | Worn armour adds to the resistance of other targets and for typed damage (`damage_resistance_armour_sum_v1`, pending). |
| `--damage-death-at-zero` | An actor whose health a script's value change takes to 0 or less dies: an actor other than the player that no alias holds by DM1 (`damage_death_at_zero_dm1_v1`), the player pending (`damage_death_at_zero_health_v1`). |
| `--damage-death-by-hit` | Pending, not measured. A hit that takes an actor's health to 0 or less kills it (`damage_death_by_hit_v1`). Without it the living state after such a hit is left open. It needs `--damage-death-at-zero`; `--measured` refuses it. |
| `--damage-kill-native` | DM1, measured. `Actor.Kill` kills an actor no alias holds after the running job, the killer as given (`damage_kill_native_dm1_v1`). |
| `--damage-dead-at-start-flag` | DM1, observed (model written after the data; off under `--measured`). A placed actor whose record carries header flag 0x200 is dead at the start (`damage_dead_at_start_flag_dm1_v1`). `cond_blockers` takes it too, for function 46. |
| `--damage-alive-at-start` | The living state at the start of the others (`damage_alive_at_start_v1`, pending). `cond_blockers` takes it too, for function 46. |
| `--damage-player-shot-factor-two` | Pending, fitted after DM1's data, labelled. The player's shot loses 2 x B x the multiplier at B (`damage_player_shot_factor_two_v1`). Never on by default; `--measured` refuses it. |
| `--damage-events` | The model's hits raise `OnHit` (`damage_model_events_v1`, pending) and its deaths raise one `OnDying`, then one `OnDeath` (`damage_death_events_dm1_v1`, DM1). It needs `--hit-events` and `--death-events`, so the measured preset does not turn it on. |
| `--damage-limb-condition AVIF` | Repeated. Each hit leaves these limb condition actor values open. |

The stage sweep takes every switch above except `--assume-attack` and
`--damage-events`.

## What the records store

Sources:
- fopdoc's Fallout 4 pages for DMGT
  (https://tes5edit.github.io/fopdoc/Fallout4/Records/DMGT.html: `DNAM`,
  `uint8[8]`, meaning unknown) and GMST
  (https://tes5edit.github.io/fopdoc/Fallout4/Records/GMST.html: an editor ID
  starting with `f` holds an f32 in `DATA`).
- Our own reading of the winning records of one installation, for everything
  else. The census is `damage_census` (an example of `fo4-vm`), committed as
  [damage-census.txt](damage-census.txt) with counts and value bands only.

No public page we may use describes Fallout 4's WEAP, ARMO or AMMO fields.
Each field below is therefore read only as far as the census bands support it,
and the bytes around it are kept as stored.

| Record | Field | Reading | Census support |
| --- | --- | --- | --- |
| WEAP | `DNAM` | 132 bytes in all 480 weapons | every weapon |
| WEAP | `DNAM` bytes 0 to 3 | the ammunition's FormID | 288 resolve to an AMMO; the other 192 are zero |
| WEAP | `DNAM` u16 at 67 | the base damage | See the bands below this table. |
| WEAP | `DAMA` | pairs of (DMGT FormID, u32 amount) | 128 weapons; every entry resolves to a DMGT |
| WEAP | `CRDT` | 12 bytes: two f32 and a FormID (a SPEL or zero), kept as read | 480 weapons; 101 name a SPEL |
| WEAP, ARMO | `OBTE`, `OBTS` | an object template, whose modifications change the instance | 161 weapons; 400 armours |
| ARMO | `FNAM` u16 at 0 | the armour rating; bytes 2 to 7 kept | bytes 2 and 3 are non-zero in 5 armours; bytes 4 to 7 are always zero |
| ARMO | `DAMA` | pairs of (DMGT FormID, u32 amount), the resistances per type | 384 armours; every entry resolves to a DMGT |
| DMGT | `DNAM` | two u32 words; the second is a SPEL or zero | 8 types; 1 names a SPEL |
| AMMO | `DNAM` | 16 bytes; bytes 0 to 3 are a projectile (PROJ) | 105 of 106 |
| GMST | `DATA` | f32 | 16 settings equal 0.15, 8 equal 0.365, 16 equal 0.05 and 6 equal 0.99 (E2's four numbers) |
| ACHR | record header flag 0x200 | kept as stored; its meaning is not read | 1542 of 10391 placed actors |

How the census places the base damage at u16 67:
- 143 weapons hold 0 there, and 112 of them carry only typed damage (`DAMA`).
- The other values fall in the bands 1–9 and 10–99.
- Byte 68 is non-zero in 19 weapons.
- 18 records read 1000 plus a value in the usual band.

So the field is two bytes wide.

The first word of DMGT `DNAM`:
- In 1 of the 8 types it is the FormID of an AVIF.
- In the other 7 it is a number below 0x30 that names no actor value of the
  load order.

The model therefore does not read a type's resistance from the record: the
caller names it (`--damage-resist-av`, `--damage-type`).

No resistance actor value is listed for the player:
- Neither the player's base nor its race lists one.
- Each resistance AVIF's `NAM0` is 0.

The store therefore reads the player's resistances as 0 (`av_base_avif_default_v1`,
pending) until a `SetValue` or the caller's `--set-actor-value` changes them.

## E2: what the game measured

- Source: `patodois/osp-f4se-measure` at `35c6a70`, file
  `results/e2-windows-2026-12-05.json` (sha256
  `501daac6c4bdb4ab87577ea53b8f989e18a0f8973cd9f26f514de7ac09031c52`, harness
  commit `88dd78a`).
- Setup: Windows 10, game 1.10.163.
- Method:
  - one actor attacker with a fixed weapon (record base damage 8);
  - the player at damage resistance 0, 10, 50 and 100;
  - 20 windows of 0.5 s at each resistance;
  - health and the six body conditions restored before every window;
  - 68 of 80 windows accepted.

The game's settings, read in the same run:
- physical damage factor 0.15;
- reduction exponent 0.365;
- bounds 0.05 and 0.99.

The losses fit `loss = D·clamp((0.15·D/R)^0.365, 0.05, 0.99)` with D = 6.6
(the loss at R = 0):

| R | smallest repeated loss | predicted | residual |
| --- | --- | --- | --- |
| 10 | 2.8376007 | 2.8375965 | 4.2e-6 |
| 50 | 1.5769806 | 1.5769814 | -8.5e-7 |
| 100 | 1.2244797 | 1.2244770 | 2.7e-6 |

The power fit over the three resistances gives an exponent of -0.365.

The result was conditional (DM1 has since counted the hits one by one and
confirmed the one-hit reading, below):
- No hit was observed. The smallest repeated loss is taken as one hit, and the
  file says `accepted_measurement: false`.
- The bounds were never reached.
- D (6.6) against the record's 8 was unexplained (DM1: a melee hit is
  0.825 x the record's base damage).
- At R = 0 the losses cluster at multiples of 3.3 (6.6, 9.9, 13.2, 16.5)
  (DM1: 9.9 is a power hit, 13.2 two hits).

The unit tests reproduce the three predictions within 1e-12 and the residuals
within 1e-12 (`fo4-vm` `tests::damage`).

`damage_physical_e2_v1` holds only within E2's conditions:
- an actor other than the player hits the player;
- the damage is physical;
- D is E2's (within 1e-3 of 6.6);
- R is 0, or between 10 and 100.

Elsewhere DM1's `damage_physical_formula_dm1_v1` covers DM1's D and R under
`--damage-formula-dm1`; anywhere else the loss stays open, unless
`--damage-outside-e2` is on.

## DM1: hits counted, deaths and NPC values

- Source: `patodois/osp-f4se-measure` at `5f2c8f7`, file
  `results/dm1-windows-2026-12-06.json` (sha256
  `10288e97f80ea91d086c855a870f62b86535888eccb09ed6803b060c1ec67d7b`; runs and
  analysis `2aeb544`), with its rows in `results/README.md` and its method in
  `docs/dm1.md`.
- Setup: Windows 10, game 1.10.163.0, F4SE 0.6.23, 2026-12-06. Every hit was
  counted by hit events (part A: actors on the player; part B: the player's
  shots, deaths, the start state and NPC values).

| Item | DM1's numbers | Engine |
| --- | --- | --- |
| E2's one-hit reading | One hit at R 0, 10, 50, 100: 6.6, 2.8376, 1.5770, 1.2245 (35, 24, 48, 47 single hits); E2's 9.9 and 13.2 clusters were a power hit and two hits | `damage_physical_e2_v1` is no longer conditional |
| Melee D from the weapon | Bases 8, 14, 23 at R 0: 6.6, 11.55, 18.975; power 9.9, 17.325, 28.4625 (0.825 and 1.2375 x base) | `damage_melee_weapon_dm1_v1`, supported |
| Formula and bounds | D 6.6 (power 9.9) at R 1, 10, 50, 100, 200, 10000: 6.534, 2.8376, 1.577, 1.2245, 0.9508, 0.33 (9.801, 4.9354, 2.7428, 2.1297, 1.6536, 0.495); the multiplier is bounded, not the reduction | `damage_physical_formula_dm1_v1`, supported, settings read from the data |
| Armour | Naked 0; worn ratings 10 and 12 raised the resistance to 10 and 12; 2.8376 and 2.6549 (power 4.9353, 4.6176) | `damage_armour_rating_dm1_v1`, supported for the player |
| The player's shots | Base 13 at R 0, 10, 200: 26, 14.3165, 4.7969 (8 hits each); the formula from 26 predicts 18.438 at R 10 | `damage_physical_outside_e2_v1` refuted; `damage_player_shot_factor_two_v1` pending, fitted after the data |
| Energy | Typed 24, the player's shots at energy resistance 0, 10, 50, 100: 48, 33.0591, 18.3725, 14.2657; at physical 50 and energy 0: 48 | `damage_typed_energy_dm1_v1`, observed (model written after the data) for the shape and the separation; `damage_typed_formula_v1` refuted |
| Radiation | 64.4391 rads a hit at radiation resistance 50 (typed 10); none at 0 (the attacker punched) | `damage_radiation_rads_v1`, pending, no switch |
| Death at 0 | DamageValue past 0: a placed actor dead within 3 s, killer none; a plain aliased actor the same; an essential aliased actor bled out at 0 and 1 s, not dead, no event | `damage_death_at_zero_dm1_v1`, supported for actors no alias holds and a script's change; death by a hit is `damage_death_by_hit_v1`, pending |
| `Kill` | With the player and with none: dead, the killer as asked on both events; an essential aliased actor bled out at 0, 1 and 3 s, not dead, no event | `damage_kill_native_dm1_v1`, supported; `damage_kill_native_v1` refuted |
| Death events | Each of the 5 deaths: one OnDying, then one OnDeath 3.18 to 3.23 s later (the pilot fight: 9.5 s) | `damage_death_events_dm1_v1`, supported for the order; the delay is **not modelled**: the model raises both in one step |
| Dead at start | Flag 0x200: 7 of 7 dead; without it 5 of 6 alive, 1 dead | `damage_dead_at_start_flag_dm1_v1`, observed (model written after the data); the unflagged case stays `damage_alive_at_start_v1` (pending) |
| NPC values | Six placed actors, levels 2 to 14, a creature too: AP = listed + 60 + 10A, CW = listed + 200 + 10S; health: the player's formula fails for all, the listed sum holds for 4, two read listed + 10(L-1) | `av_npc_action_points_dm1_v1` and `av_npc_carry_weight_dm1_v1` supported (`spec/actor-values.md`); NPC health stays open |
| Restores | 5 of 55 restores reached the maximum: 49 were capped by the rads, 1 met a hit | `damage_hit_health_damage_v1` stays pending |

The player's factor 2 is unexplained. With it, 2 x B x clamp((0.15·B/R)^0.365)
gives all seven of the player's losses within 1e-4 (26, 14.3165 and 4.7969
for B 13; 48, 33.0591, 18.3725 and 14.2657 for T 24). It was found after the
data, so it is not a measured rule.

The unit tests reproduce every number above from synthetic records
(`fo4-vm` `tests::damage`, the `dm1_` tests).

## The model

- **Loss.** A hit's loss is computed and taken off the target's health actor
  value as damage. If the loss is undetermined, the health is left open, and so
  is the actor's death.
- **Resistance.** The resistance actor value's value from the store is the
  resistance. When the target wears an armour (the inventory model's worn
  state), the resistance stays open unless a switch covers it: for the player
  and a physical hit `--damage-armour-rating` (DM1) adds the ratings; for
  another target or a typed hit `--damage-armour` (pending) adds the ratings
  or the `DAMA` amounts of the type. A worn armour with an object template
  leaves the resistance open. So does a worn state the model leaves open.
- **Weapon records.** A melee hit's D is DM1's 0.825 x the record's base
  damage (1.5 x that for a power attack), for an actor's hit on the player with
  an untemplated weapon that names no ammunition and holds no `DAMA`. A ranged
  hit given as `weapon` is open, except the player's shot under the pending
  `--damage-player-shot-factor-two`.
- **The player as attacker.** The player's hit at a resistance above 0 is open:
  DM1 showed it does not follow the formula from its loss at 0.
- **Health.** An actor's health is the store's:
  - The player's comes from E1.
  - Another actor's is open (derived values of actors other than the player are
    not measured) until the caller sets it.
- **Death.**
  - Under `--damage-death-at-zero`, a script's value change that takes the
    health to 0 or less kills the actor (settled after the job): DM1's rule for
    an actor other than the player, a pending rule for the player.
  - A hit that takes the health to 0 or less kills only under the pending
    `--damage-death-by-hit`: DM1 measured deaths after `DamageValue` and `Kill`
    only. Without it the living state after such a hit is left open.
  - An actor that a running quest's alias holds at that moment is left open:
    DM1's plain aliased actor died and its essential one bled out; the
    essential and protected flags are not read.
- **IsDead and condition 46.** With the model on, these answer:
  - true for an actor the model killed, or the caller's death (`--assume-death`);
  - true, under `--damage-dead-at-start-flag`, for a placed actor whose record
    carries flag 0x200 (DM1: 7 of 7);
  - false, under `--damage-alive-at-start` (pending), for the player and for
    placed actors without flag 0x200 (DM1: 5 of 6);
  - otherwise they are left open.
- **Kill and Resurrect.** `Kill` kills under its switch, settled after the
  running job (an actor an alias holds is left open, as is the player).
  `Resurrect` is not modelled and leaves the living state open.
- **Death events.** One `OnDying`, then one `OnDeath`, with the killer. The gap
  is not modelled: the game raised `OnDeath` 3.18 to 3.23 s after `OnDying` in
  DM1's five deaths and 9.5 s after it in the pilot's fight, so the delay is not
  one constant and its source is not known. The model raises both in the same
  step; a script that waits on `OnDeath` runs about 3.2 s early.
- **Limb conditions.** Each limb condition actor value the caller names is left
  open by every hit. Where a hit lands is not read, and no crippling rule is
  assumed.
- **Not assumed.** Critical hits, sneak multipliers, perks, difficulty, power
  armour and radiation (rads, not health; DM1's one point is recorded pending)
  are never assumed. A damage type the
  caller does not name leaves its hit's loss open.

## Measurement request

The real game's reads are needed per item: the probe's hit events (to count
hits) or snapshots of health, the resistances and the limb conditions before
and after. DM1 answered E2's one-hit reading, D from the melee weapon record,
the formula at other R and its bounds, armour on the player, `Kill`, death at
0, the death events, the dead flag at the start and NPC action points and
carry weight. What is still open:

| Pending rule or open item | What the game must show | Situation |
| --- | --- | --- |
| `damage_player_shot_factor_two_v1` (part C) | Where the player's factor 2 comes from | The player's shots with two more weapons of other base damage at R 0, 10 and 200; one melee hit of the player; the difficulty setting and the weapon instance's damage read in the same run |
| `damage_radiation_rads_v1` (part C) | Rads a radiation hit adds against radiation resistance | The radiation attacker at range on the player at radiation resistance 0, 10, 100 and 200; rads before and after each counted hit |
| Other damage types (part C) | Fire, frost, electric and poison against their resistances, and an actor's typed hit on the player | One weapon per type, an actor attacker, the type's resistance 0, 10, 50 and 100 |
| `damage_physical_outside_dm1_v1` | An actor's hit on another actor | A fight between two placed actors with set health and resistance, hits counted |
| Limbs (part C) | Which limb condition a hit lowers and by how much | Hits on the player with snapshots of the six body conditions; hit events with their location if the probe can read it |
| Criticals (part C) | The loss of a critical hit against an ordinary one | VATS critical hits by the player on an actor whose health is set |
| `damage_hit_health_damage_v1` (part C) | Whether a hit's loss is damage (restorable), with the rads cap out of the way | Rads 0; snapshot of base, modifier and current health after a physical hit; RestoreValue of the loss |
| `damage_resistance_armour_sum_v1` | Armour on an actor other than the player, and an armour's energy amount | An actor wearing one untemplated armour hit by another; the player in an armour with energy resistance hit by an energy weapon |
| `damage_death_at_zero_health_v1` | The player's death at 0 | The player's health taken to 0 by hits and by DamageValue |
| Essential and protected | Which record or alias flag keeps an actor from dying | The essential aliased case with its flags read; a protected actor killed by the player and by another actor |
| The death events' delay (part C) | Where the 3.2 s between OnDying and OnDeath comes from, and why the pilot's fight gave 9.5 s | Deaths by DamageValue and Kill at two time scales and in two cells; a death by counted hits; OnDying and OnDeath logged with the real and game clocks |
| `damage_death_by_hit_v1` (part C) | Whether a hit that takes the health to 0 kills as DamageValue does | An actor killed by counted hits from another actor, and the player killed by hits; IsDead and the events |
| `damage_alive_at_start_v1` | Why one unflagged placed actor read dead | That actor's record and its cell's state read with the same probe; more unflagged actors |
| `damage_model_events_v1` | OnHit in a script of the target | A script with OnHit on an actor hit by another actor |
| NPC health | An actor's maximum health from its records | DM1's two actors that read listed + 10(L-1) beside more actors of levels 2 to 6 and Endurance 4 |
