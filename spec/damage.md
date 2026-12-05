# Damage, health loss and death

The damage model of the run (`fo4_vm::damage`), off by default, and the
record fields it reads (`fo4_plugin::damage`). It works on the actor-value
store (`spec/actor-values.md`) and the inventory model (`spec/items.md`), and
both must be on. E2 measured one case in the running game (below,
[E2](#e2-what-the-game-measured)). The rule for that case is `supported`.
Every other behaviour is either a pending rule in
[hypotheses.tsv](hypotheses.tsv), behind its own switch, or is left open with
its reason.

## Switches

| Switch | What it does |
| --- | --- |
| `--damage-model` | Turns the model on. It needs `--actor-values`, `--inventories` and `--damage-resist-av PLUGIN:OBJECTID`, the damage resistance actor value the caller names. A hit's loss is computed and taken off the target's health as damage (`damage_hit_health_damage_v1`, pending). `IsDead`, condition 46, `Kill` and `Resurrect` go to the model first. |
| `--assume-attack ATTACKER TARGET KIND AMOUNT[@S]` | A caller's hit (new-game only). KIND and AMOUNT are one of: `physical` with D; a damage type (`PLUGIN:OBJECTID` of a DMGT) with D; `weapon` with the weapon's `PLUGIN:OBJECTID`. D is the loss at resistance 0, as E2 defines it. |
| `--assume-hit REF` | Unchanged. With the model on, the hit gives no damage: the loss is undetermined and the target's health is left open. |
| `--damage-outside-e2` | Physical damage outside E2's conditions follows E2's formula (`damage_physical_outside_e2_v1`). The bounds are `damage_reduction_bounds_v1`. |
| `--damage-type DMGT AVIF F E MIN MAX` | Repeated. A damage type the caller names follows the formula with these settings and this resistance actor value (`damage_typed_formula_v1`). |
| `--damage-armour` | Worn armour adds to the resistance (`damage_resistance_armour_sum_v1`). |
| `--damage-death-at-zero` | An actor whose health reaches 0 or less dies (`damage_death_at_zero_health_v1`). |
| `--damage-kill-native` | `Actor.Kill` kills (`damage_kill_native_v1`). |
| `--damage-alive-at-start` | The living state at the start (`damage_alive_at_start_v1`). `cond_blockers` takes it too, for function 46. |
| `--damage-events` | The model's hits raise `OnHit` and its deaths raise `OnDying` and `OnDeath` (`damage_model_events_v1`). It needs `--hit-events` and `--death-events`. |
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

The result is conditional:
- No hit was observed. The smallest repeated loss is taken as one hit, and the
  file says `accepted_measurement: false`.
- The bounds were never reached.
- D (6.6) against the record's 8 is unexplained.
- At R = 0 the losses cluster at multiples of 3.3 (6.6, 9.9, 13.2, 16.5).

The unit tests reproduce the three predictions within 1e-12 and the residuals
within 1e-12 (`fo4-vm` `tests::damage`).

`damage_physical_e2_v1` holds only within E2's conditions:
- an actor other than the player hits the player;
- the damage is physical;
- D is E2's (within 1e-3 of 6.6);
- R is 0, or between 10 and 100.

Anywhere else the loss stays open, unless `--damage-outside-e2` is on.

## The model

- **Loss.** A hit's loss is computed and taken off the target's health actor
  value as damage. If the loss is undetermined, the health is left open, and so
  is the actor's death.
- **Resistance.** The resistance actor value's value from the store is the
  resistance. When the target wears an armour (the inventory model's worn
  state), the resistance stays open without `--damage-armour`, and with it the
  armours' ratings (or their `DAMA` amounts of the type) are added. A worn
  armour with an object template leaves the resistance open. So does a worn
  state the model leaves open.
- **Weapon records.** The damage a weapon record gives a hit is not
  established, so a hit given as `weapon` has an undetermined loss.
- **Health.** An actor's health is the store's:
  - The player's comes from E1.
  - Another actor's is open (derived values of actors other than the player are
    not measured) until the caller sets it.
- **Death.**
  - Under `--damage-death-at-zero`, health at 0 or less after a hit kills the
    actor, and so does a script's value change (settled after the job).
  - An actor that a running quest's alias holds at that moment is left open:
    essential and protected actors are not read.
- **IsDead and condition 46.** With the model on, these answer:
  - true for an actor the model killed, or the caller's death (`--assume-death`);
  - false, under `--damage-alive-at-start`, for the player and for placed actors
    without flag 0x200;
  - otherwise they are left open.
- **Kill and Resurrect.** `Kill` kills under its switch. `Resurrect` is not
  modelled and leaves the living state open.
- **Limb conditions.** Each limb condition actor value the caller names is left
  open by every hit. Where a hit lands is not read, and no crippling rule is
  assumed.
- **Not assumed.** Critical hits, sneak multipliers, perks, difficulty, power
  armour and radiation (rads, not health) are never assumed. A damage type the
  caller does not name leaves its hit's loss open.

## Measurement request

The real game's reads are needed per item: the probe's hit events (to count
hits) or snapshots of health, the resistances and the limb conditions before
and after.

| Pending rule or open item | What the game must show | Situation |
| --- | --- | --- |
| E2's one-hit reading | The number of hits in each window, through hit events | E2's attacker and weapon at R 0 and 50; every hit logged with its time and the health after it |
| D from the weapon record | The loss at R 0 for two or three weapons whose records store different base damage, with no perks and the difficulty fixed | One attacker per weapon on the player at R 0, with hit events |
| `damage_physical_outside_e2_v1` | The loss at other D and R; the player as attacker | The player hits an actor whose health and resistance are set by console, at R 0, 10 and 200; one actor attacker at R 200 |
| `damage_reduction_bounds_v1` | The loss where 0.15·D/R lies far above or below the bounds | E2's weapon at R 1 and at R 10000 |
| `damage_typed_formula_v1` | Per damage type (energy, fire, frost, electric, poison): the loss against the type's resistance, and the type's settings read in the run | A weapon with only that type's damage, on the player at the type's resistance 0, 10, 50 and 100 |
| Radiation | What a radiation hit changes (rads, not health) | A radiation weapon on the player at radiation resistance 0 and 50, with snapshots of rads and health |
| Melee | Whether a melee hit follows the same formula and settings | A melee weapon on the player at R 0, 10 and 50, with hit events |
| Limbs | Which limb condition a hit lowers and by how much; when a limb is crippled | Hits on the player with snapshots of the six body conditions; hit events with their location if the probe can read it |
| Criticals | The loss of a critical hit against an ordinary one | VATS critical hits by the player on an actor whose health is set; snapshots |
| `damage_resistance_armour_sum_v1` | Whether worn armour adds its rating to the resistance actor value | E2's protocol with the actor value at 0 and one untemplated armour of known rating worn, then two |
| `damage_death_at_zero_health_v1` | Death at 0 health, and the exception for essential and protected actors | DamageValue of an unaliased actor's health to 0; the same on an actor that a running quest's alias holds |
| `damage_kill_native_v1` | `Kill`'s effect and its events' killer | Kill an unaliased actor and an aliased one; log IsDead, OnDying and OnDeath |
| `damage_alive_at_start_v1` | IsDead on placed actors with and without record flag 0x200 after a new game | A sample of each, their cells loaded |
| `damage_model_events_v1` | The events a killing hit raises, and their order | A script with OnHit, OnDying and OnDeath on an actor killed by hits and by DamageValue |
| `damage_hit_health_damage_v1` | Whether a hit's loss is damage (restorable) or a change of the base | Snapshot of base, modifier and current health after a hit; RestoreValue of the loss |
| NPC health | An actor's maximum health from its records | Health read from a sample of placed actors of known level and base |
