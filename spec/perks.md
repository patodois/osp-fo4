# Perks (`PERK`; mechanics step 6, first family)

What a perk record stores, the perk model of `fo4-vm` (`fo4_vm::perks`) and
what the real game must be asked to settle it. PK1 (the game's own perks,
measured on Windows; `fbf06f0` of the measuring repository,
`results/pk1-windows-2026-12-06.json`, section "PK1" below) measured part
of it: those rules are supported within PK1's cases, and `--measured`
turns them on. Every other use of the records is a pending rule behind its
own switch, off by default, or a caller assumption, or the number is left
open with its reason. With every switch off every output reproduces byte
for byte.

## Sources

- fopdoc's Fallout New Vegas and Fallout 3 PERK pages
  (https://tes5edit.github.io/fopdoc/FalloutNV/Records/PERK.html,
  https://tes5edit.github.io/fopdoc/Fallout3/Records/PERK.html): the perk
  `DATA` as five uint8 (trait, minimum level, ranks, playable, hidden);
  `PRKE` as three uint8 (type, rank, priority); the entry types 0 quest and
  stage, 1 ability, 2 entry point; the entry `DATA` of each type; `PRKC` an
  int8 run-on followed by `CTDA`; `EPFT` naming what `EPFD` holds (1 a
  float, 4 nothing); `EPF2` a label; `EPF3` script flags; `PRKF` the end of
  an entry. fopdoc has no Fallout 4 PERK page (the address returns 404).
- fopdoc's CTDA page, the earlier games' condition function index: 277 the
  base actor value check.
- Our own reading of the winning records of one installation
  (`perk_census`, [perk-census.txt](perk-census.txt)), for everything
  Fallout 4 adds or changes: the stage entry's `DATA` of 6 bytes (a QUST
  FormID, then a uint16 stage the quest holds in all 96), `EPFT` codes 5
  (4 bytes naming a SPEL in all 29) and 8 (8 bytes: an AVIF in all 70,
  then a float), the uint16 `EPFB` and the 4-byte `EPF2`, the perk's own
  conditions as the `CTDA` run before `DATA`, and `NNAM` naming the next
  perk.
- No editor, definition file, other implementation, game executable or
  game run was opened or searched for. The UESP and the Creation Kit wiki
  refused automated reads.

## The census in short

617 PERK records (counts only in [perk-census.txt](perk-census.txt); names
stay local):

- `DATA` trait 0 in all; ranks 1 (282), 3 (109), 4 (79), 9 (65), 5 (61),
  others few; minimum level 0 in 419, 1 to 50 or more in the rest.
- 320 perks carry their own conditions, every one asking function 277 on
  an attribute (22 also ask function 70).
- `NNAM`: 294 chains of one perk; 3 rings of 5 perks (308 perks are named
  only inside a ring), so the rank before a perk is read from the perk
  whose `NNAM` names it.
- 957 entries: 96 quest stage, 55 ability, 806 entry point. The entry's
  rank byte is 0 in 886; ranks 1 to 9 about 10 each.
- Abilities: 125 spell entries, archetype 34 in 110, 0 in 7, 1 in 7, 35
  in 1; all with duration 0; 94 with conditions.
- Entry points: 105 indexes are used. Function
  codes 3 (466), 1 (109), 2 (104), 14 (42), 10 (29), 9 (26), 5 (16), 13
  (11), 6 (2), 12 (1). Tabs run on 0 (389), 1 (297), 2 (61), 3 (8).
- By model (the indexes the caller names, `--point`; section 5): damage
  264 entries on 2 indexes (dealt and taken), XP 42 on 1, effect magnitude
  and duration 30 on 2, VATS 57 on 8, barter 31 on 2, dialogue 26 on 1,
  locks 22 on 3, hacking 9 on 3, crafting 1 on 1; 29 entries name a spell
  (the data decides: an `EPFT` 5 spell); 295 entries on 78 indexes nobody
  named. No index was found for carry weight or item weight: carry weight
  changes reach the store through abilities only.
- Most damage-dealt entries carry a tab run on 0 and many a tab run on 1
  or 2; most magnitude and duration entries carry a tab run on 1, which
  the model leaves open.

## The model

`quest_run --perks` (with `--actor-values` and `--perks-base`). A holder
holds the perks its untemplated base's `PRKR` lists (with its rank byte)
and the run's `AddPerk` and `RemovePerk`; a second `AddPerk` of a held perk
raises its rank by one. A templated base's perks are open. The rules and
switches, with their status after PK1 (`hypotheses.tsv`):

| Rule | Switch | What it reads |
| --- | --- | --- |
| `perk_model_records_v1` (PK1) | `--perks` | the held perks and their entries from the records |
| `perk_entry_point_roles_caller_v1` (PK1) | `--perk-entry-point ROLE N`, `--perk-entry-points-unnamed-other` | which index is which number: the caller's |
| `perk_fn_1_set_v1` … `perk_fn_14_multiply_one_plus_av_mult_v1` | `--perk-fn-set`, `--perk-fn-add`, `--perk-fn-multiply`, `--perk-fn-add-av-mult`, `--perk-fn-set-av-mult`, `--perk-fn-multiply-av-mult`, `--perk-fn-multiply-one-plus-av-mult` | function codes 1, 2, 3, 5, 12, 13, 14 (1, 3 and 13 PK1; 2 and 14 inconclusive; 5 and 12 not measured) |
| `perk_entry_order_priority_v1` (refuted by PK1, kept for old runs) | `--perk-entry-order-priority` | the order of entries whose functions do not commute, ascending priority |
| `perk_entry_order_descending_pk1_v1` (PK1) | `--perk-entry-order-descending` | the same, descending priority: the lowest applies last |
| `perk_entry_order_descending_outside_pk1_v1` (pending) | (with the one above) | a mix PK1 did not read: a function other than 1 and 3, two sets, a set and a multiply at one priority |
| `perk_entry_rank_v1` (CF6) | `--perk-entry-rank` | an entry's rank byte against the holder's rank: in a ranked perk only the current rank's entry, the first rank's included |
| `perk_tab_run_on_0_owner_v1` (inconclusive) | `--perk-tab-owner` | a tab run on 0 evaluated on the holder |
| `perk_abilities_while_held_v1` (PK1) | `--perk-abilities` (with `--effects`) | an ability's spell on the modifier layer while held |
| `perk_ability_archetype_34_as_0_v1` (PK1) | `--perk-ability-archetype-34` | archetype 34 in an ability read as 0 |
| `perk_run_actors_v1` (PK1) | `--perk-run-actors` | `AddPerk`, `RemovePerk` and `HasPerk` on other actors |
| `perk_requirements_conditions_v1` (PK1) | `--perk-requirements` | level, own conditions and the rank before, reported on `AddPerk`, not enforced |
| `perk_damage_dealt_before_resistance_v1` (PK1) | `--perk-damage-dealt` (with `--damage-model`) | the attacker's entry point on D before the resistance |
| `perk_damage_taken_after_loss_v1` (refuted by PK1, kept for old runs) | `--perk-damage-taken` (with `--damage-model`) | the target's entry point on the loss |
| `perk_damage_taken_before_resistance_pk1_v1` (PK1) | `--perk-damage-taken-pre` (with `--damage-model`) | the target's entry point on D before the resistance |
| `perk_damage_sites_outside_pk1_v1` (pending) | (with the two above) | a hit PK1 did not read with a perk: see "PK1" |
| `perk_xp_gain_after_formula_v1` (refuted by PK1, kept for old runs) | `--perk-xp-gain` | the player's entry point on every reward's gain |
| `perk_xp_gain_not_direct_pk1_v1` (PK1) | `--perk-xp-gain-not-direct` | the same on a reward that is not direct; a direct one takes no perk |
| `perk_effect_magnitude_consumed_v1`, `perk_effect_duration_consumed_v1` (inconclusive) | `--perk-effect-magnitude`, `--perk-effect-duration` (with `--effects`) | the consumer's entry points on a consumed entry |
| `cond_fn_277_base_actor_value_v1` (PK1) | `--cond-fn-277` | condition function 277 from the store's base |

What the data decides without a rule: a holder with no entry on the
number's entry point leaves the number unchanged; entries that all add (2,
5) or all multiply (3, 13, 14) need no order; an `EPFT` 8 entry's actor
value is the AVIF its data names.

What stays open, with its reason: an entry point index the caller did not
name; a site, function, order, rank or tab without its switch; a tab run
on 1, 2 or 3 (which party it names is not established); a tab whose
conditions are undetermined (the first reason is kept); a held perk whose
record cannot be read; a templated base; an actor the run changed without
`--perk-run-actors`. Without `--perk-abilities`, an ability's actor values
are opened when it is given. Every computation is in f64; no claim about
the game's float arithmetic.

`--set-perk HOLDER|player PERK` gives a perk at the start (a situation's
`perk` line, [play.md](play.md)). At the start, the abilities of the
perks the player's base lists are applied under the same switches.

Not modelled: quest stage entries (counted), the entry points of barter,
locks, hacking, VATS, crafting, dialogue and the 78 unnamed indexes
(counted and named by role in the census, never applied), functions 6, 9
and 10 (activation choices, `EPFT` 4 and 5), abilities' conditions
evaluated again after they apply, the abilities of placed actors' listed
perks, perk fragments (`VMAD`), and carry weight or item weight entry
points (none found).

## PK1

Measured in the real game on Windows, parts A, B and C
(`fbf06f0` of the measuring repository, `results/pk1-windows-2026-12-06.json`,
sha256 `6a17fd8b…c328e`; `docs/pk1.md` there). The numbers each rule
rests on, and where PK1 did not reach:

- **Confirmed.** Requirements: AddPerk gave HasPerk 1 for perks whose
  level (49, 21, 18) or own condition failed, so the model reports them
  and never enforces them. Abilities of archetypes 0 and 34: the value
  moved (−0.1 and +1; agility and endurance +2, health +20) with the base
  fixed, and RemovePerk took it back (6 cases). Function 277: 5, the base,
  where the value was 7. Function 3: 3.3 (×0.5 taken), 32.5 (×1.25 dealt),
  65 (×1.25 and ×2, the product, not 58.5). Function 1: 12. Function 13:
  3.3 at an actor value of 0.5 (one case). Damage dealt before the
  resistance: 6.5049 (×1.25 at R 200), 16.7549 (×1.25 ×2 at R 200), 2.1385
  (a placed attacker's ×1.25 at R 50). A placed actor's own perk applies to
  its hits (8.25 at R 0, 2.1385 at R 50) and its AddPerk and RemovePerk
  change HasPerk (1, then 0). Records and roles: 3.3 and 32.5.
- **Corrected.** XP: a reward that is not direct is N(1 + 0.03·I) times
  every entry's value (23 with none, 25.3 with ×1.1, 26.565 with ×1.05
  too, at I 5); a direct reward takes no perk (20, where the refuted
  reading gave 22). Order: descending priority, the lowest last (set 12 at
  1 with ×0.5 at 0 gave 6; with ×1.2 at 100, 12; ascending gave 12 and
  14.4). Damage taken: before the resistance (at R 50, ×0.5 gave 0.6122 and
  set 12 gave 3.5664; after the loss gave 0.7885 and 12).
- **Where PK1 did not reach (pending, held by `--measured`).** Order: only
  sets and multiplies, one set at most, at different priorities
  (`perk_entry_order_descending_outside_pk1_v1`). Damage: the hits PK1
  read with a perk were an actor's hit of D 6.6 (E2's) on the player at
  R 0 and 50, and the player's shot of D 26 (a base of 13) at an actor at
  R 0 and 200, each with entries on one side or with multiplies on both;
  another D or resistance, a typed hit, a hit between two actors other
  than the player and an actor as the target of a taken entry are outside
  (`perk_damage_sites_outside_pk1_v1`). The formula takes D after the
  entries; the domain of E2 and DM1 is the hit's own D. Ties at priority
  0 were not separated.
- **Rank, confirmed by CF6** (results/cf6-windows-2026-12-13.json): PK1
  read 27.3, 28.6, 29.9, not judged (one miss in three shots a point); CF6,
  with its reading fixed before the run and 5 shots a point, read 27.30 to
  32.50 at ranks 1 to 5 and 27.30, 28.60 by the console: only the current
  rank's entry, the first rank's entry gone from rank 1 on
  (`perk_entry_rank_v1`, on under `--measured`). One RemovePerk at rank 5
  or 2 took the whole perk (`perk_remove_one_takes_all_cf6_v1`, observed).
- **Inconclusive or not measured (pending, refused beside `--measured`).**
  Functions 2 and 14, magnitude, duration and tabs run on 0 (the
  item cases, where the rads never moved); functions 5 and 12 (a creature
  weapon is needed).
- **Rads, reported only.** At a health base of 10,000, 500 rads left 5000
  and 2500 killed: a share of the maximum. EF1 read the cut at 1000, where
  a share and "the maximum less the rads" agree, so
  `effect_rads_cut_max_health_v1` is narrowed to a maximum of 1000 and
  open elsewhere. No share model is measured.

The entry point indexes stay the caller's: `--measured` turns `--perks`
and its switches on only when the caller's switches give
`--perk-entry-point`.

## Measurement request

Per entry point kind, the read that settles its maths. Each uses only the
game's own perks and the console (`player.addperk`, `player.removeperk`),
read before and after through snapshots or the probe; no plugin of ours.
The perks to use are picked from the local names file of the census
(perks whose entry on the index has no tab, or only a tab run on 0, and
no own conditions).

1. **Ability** (`perk_abilities_while_held_v1`, archetype 34): a new
   game, the player standing. Read an attribute's value, base and
   modifier; `addperk` a perk whose ability names that attribute with
   archetype 0, then one with archetype 34; read again; `removeperk`;
   read again.
2. **Damage dealt** (function 3, the site, tab run on 0): E2's setup (an
   actor of known resistance, a fixed hit). The loss of the same hit
   before and after `addperk` of a damage-dealt perk with function 3 and
   no tab, at resistance 0 and at one above: before the resistance the two
   losses scale differently than after it.
3. **Damage taken** (function 3 and function 1): E2's setup with the
   player as target, before and after a damage-taken perk with function 3,
   then one with function 1, at two resistances.
4. **XP** (function 3, the site): AV1's reward read before and after
   `addperk` of an XP perk with function 3 and no tab.
5. **Effect magnitude and duration**: the effect step's consumption read
   (a chem of known magnitude and duration) before and after a magnitude
   perk (function 2 or 3) and a duration perk; time the end.
6. **Order** (`perk_entry_order_priority_v1`): two perks on one index,
   one adding and one multiplying with different priorities: the number
   with each alone and with both.
7. **Rank** (`perk_entry_rank_v1`): a perk with entries for two ranks,
   given once and twice.
8. **Functions with an actor value** (5, 12, 13, 14): one damage perk
   with function 14, read at two values of the actor value it names.
9. **Requirements**: `addperk` a perk whose level is above the player's,
   then `HasPerk` through the probe: whether `AddPerk` enforces anything.
10. **Other actors** (`perk_run_actors_v1`): `addperk` on a placed actor
    (`prid` first), then its `HasPerk` through the probe.
