# Items, inventories, containers and equipment

The inventory model of the run (`fo4_vm::invstore`, `fo4_vm::invstore_run`),
off by default, and the record fields it reads (`fo4_plugin::items`).
Contents, weights and values come from the records; anything the data does
not decide is a pending rule in [hypotheses.tsv](hypotheses.tsv) or is left
open with its reason. IT1 measured some of it in the running game (below,
[IT1](#it1-what-the-game-measured)); those rules are `supported` and each sits
behind its own switch, off by default.

## Switches

| Switch | What it does |
| --- | --- |
| `--inventories` | Turns the model on (needs `--player-base`). Function 47 and the item natives answer from it. |
| `--item-leveled-seed SEED` | A declared random source for the choices leveled lists leave (`inventory_leveled_draw_seeded_v1`). Without it those items stay open. |
| `--set-item-count HOLDER ITEM N` | The caller's count (`inventory_set_by_caller_v1`); a situation's `item` line expands to it. |
| `--assume-item-count HOLDER ITEM N` | Unchanged: an explicit, labelled caller answer, read before the model by `GetItemCount` and function 47. |
| `--assume-item-added`, `--assume-container-change` | Unchanged caller actions; with the model on, the item added also changes the model. |
| `--item-entry-chance` | IT1: an LVLO entry's byte 10 as its chance of nothing (`inventory_leveled_entry_chance_it1_v1`). |
| `--item-list-global` | IT1: LVLG's live value replaces LVLD (`inventory_leveled_global_it1_v1`). |
| `--item-list-max-count` | IT1: LVLM on a use-all list of items gives the first M (`inventory_leveled_max_count_first_it1_v1`). |
| `--item-list-max-count-open pick-first\|cap-after\|first-gave\|first-forms` | With the switch above: LVLM where entries may give nothing, outside AM1's measured first-gave. `pick-first`, `cap-after` and `first-gave` are refuted by AM1 and kept for old runs (`inventory_leveled_max_count_pick_first_v1`, `inventory_leveled_max_count_cap_after_v1`, `inventory_leveled_max_count_first_gave_v1`); `first-forms` is pending, fitted after AM1's data (`inventory_leveled_max_count_first_forms_v1`). Without it such a list is open. |
| `--item-list-max-count-first-gave` | AM1, with `--item-list-max-count`: on a use-all LVLM list whose entries each give at most one form, the first M entries that gave something (`inventory_leveled_max_count_first_gave_am1_v1`). |
| `--item-list-fields-no-effect` | IT1: LLKC and ONAM change no draw (`inventory_leveled_keyword_chance_name_it1_v1`). |
| `--item-listed-weapon-ammo` | Refuted by AM1, kept for old runs: a listed weapon brings ammo of unknown kind and count; the holder's ammo counts are open (`inventory_listed_weapon_ammo_it1_v1`). |
| `--item-template-own` | IT1: a templated actor base without template flag 0x100 holds its own entries (`inventory_template_no_inventory_bit_own_it1_v1`). |
| `--item-equip-settle` | Pending: `EquipItem`'s worn state is open for 1 s of the run's clock (`inventory_equip_settles_within_second_v1`). |
| `--item-over-encumbered` | IT1: carried weight above carry weight is over-encumbered, and the play walker moves at 92.5 units a second (`inventory_over_encumbered_it1_v1`). |
| `--item-weapon-own-ammo` | Refuted by AM1, kept for old runs: a weapon given (by `AddItem` or a list) opens the count of the ammo its DNAM names; melee brings none; in place of `--item-listed-weapon-ammo` (`inventory_weapon_own_ammo_c1_v1`). |
| `--item-template-inventory-own` | C1: a templated actor base whose template flags hold 0x100 starts with its own entries and outfit; forms its record does not name are open (`inventory_template_inventory_bit_own_c1_v1`). |
| `--item-weapon-ammo-list` | AM1: a weapon given brings draws of its ammunition list (WEAP `LNAM`) in the list's kind: one draw a unit given directly, two a weapon a list gives; no LNAM, no ammo. In place of the two switches above (`inventory_weapon_ammo_list_am1_v1`, `inventory_weapon_ammo_direct_one_draw_am1_v1`, `inventory_weapon_ammo_listed_two_draws_am1_v1`; the pending cases open, below). |

The levels the model needs (leveled lists) come from the actor-value store
(`--actor-values`, [actor-values.md](actor-values.md)). Without it every
leveled list is open. `quest_run stages` and `cond_blockers` take the same
switches (`cond_blockers --inventories PLAYER_BASE [--item-leveled-seed SEED]`
and the IT1 readings that bear on a start; `--item-equip-settle` and
`--item-over-encumbered` matter only in a run).

## Format sources

| Field | Source | Scope |
| --- | --- | --- |
| LVLI `LVLD`, `LVLM`, `LVLF`, `LVLG`, `LLCT`, `LVLO`, `LLKC`, `LVSG`, `ONAM` | fopdoc, Fallout 4 LVLI, https://tes5edit.github.io/fopdoc/Fallout4/Records/LVLI.html | LVLD a uint8 chance of nothing; LVLF flags 0x01 (all levels at or below the player's), 0x02 (each item in the count), 0x04 (use all); LVLG a global's FormID; LLCT the entry count; LVLO a level int16, 2 bytes, a FormID, a count int16, 2 bytes; LVLM, LLKC, LVSG and ONAM unknown. The page says it is copied from an earlier game's format. |
| CNTO | fopdoc, Fallout New Vegas, https://tes5edit.github.io/fopdoc/FalloutNV/Subrecords/Item.html | an item FormID and an int32 count |
| MISC and KEYM `DATA` | fopdoc, Fallout New Vegas, https://tes5edit.github.io/fopdoc/FalloutNV/Records/MISC.html and KEYM.html | value int32, weight float32 |
| ALCH `DATA`, `ENIT` | fopdoc, Fallout New Vegas, https://tes5edit.github.io/fopdoc/FalloutNV/Records/ALCH.html | DATA the weight (float32); ENIT starts with the value (int32) |

Fallout 4's own layouts were not found in a public source for BOOK, NOTE,
AMMO, ARMO and WEAP. The model reads them only as far as our census
supports, and says so.

## Readings (our census, [items-census.txt](items-census.txt))

- CNTO: 8 bytes in all 4,564 CONT entries and 11,452 NPC_ entries.
- LVLO: 12 bytes in all 12,331 entries. The u16 at 0 is the level and the
  FormID is at 4. The count is the **u16 at 8** (1 in 11,301 entries; the
  fopdoc int16 at the same place). Bytes 2, 3 and 11 vary and are not read.
  Byte 10 is not zero in 491 entries; it may be a per-entry chance, which no
  source states. An eligible entry with byte 10 not zero leaves the list
  open.
- MISC, KEYM, BOOK, NOTE, AMMO `DATA`: 8 bytes, int32 value at 0 and float32
  weight at 4. The bands fit that reading in every record (for example MISC:
  3,047 of 3,258 first words are integers that are not plausible floats).
- ARMO `DATA`: 12 bytes. Value and weight as above. Bytes 8 to 11 are an
  integer in 92 records and are not read (perhaps the armour's health).
- ALCH: DATA 4 bytes (the weight); ENIT's first word is an integer in 341 of
  352 records (the value).
- WEAP: DNAM is 132 bytes and no public source places value and weight in
  it. **Weapons have no weight in the model**, so a holder carrying one has
  an open carried weight.
- BOD2's first word is the slot bits ([actor.md](actor.md)). ETYP is an EQUP
  on 478 of 480 weapons and 3 armours. NPC_ DOFT names an OTFT (2,897
  NPC_), and OTFT INAM lists ARMO (607) and LVLI (295).
- The player's base: no CNTO, not templated, DOFT with 2 outfit items.
- WEAP `LNAM` (section 6, AM1's ammunition list): 242 of 480 weapons name an
  LVLI there (97 with an object template, 145 without); 238 have none. Under
  `--item-weapon-ammo-list` 95 are drawn (templated, list without the use-all
  flag: AM1's measured case), 147 stay open (untemplated, or a list with the
  use-all flag; pending), and 238 bring no ammo. List flags: 3 in 227, 1 in
  7, 4 in 8. Entries: 468 AMMO and 60 nested lists; byte 10 is 0 or above 100
  (35), never 1 to 100. No such list carries LVLG, LVLM, LVLD, LLKC, LVSG or
  ONAM. In 21 the list gives one kind other than the weapon's own DNAM.

## The model

- **Start** (`inventory_start_records_v1`): a holder starts the first time
  the run asks about it. A placed container holds its CONT's CNTO entries;
  a placed actor holds its untemplated NPC_'s entries; the player holds the
  entries of the base the caller names. Templated and leveled actor bases,
  and other holders, stay open.
- **Outfit** (`inventory_outfit_worn_v1`): an actor also holds and wears
  one of each item of its DOFT's outfit.
- **Leveled lists** (`inventory_leveled_list_v1`): see the rule's text.
  The holder's level is an actor's level from the store, or the player's
  level for a container. A list with LVLM not 0, LVLG, LLKC, LVSG or ONAM,
  or with unknown LVLF bits, leaves what it could give open, unless IT1's
  readings (below) are on for its fields; LVSG stays open.
- **Draws** (`inventory_leveled_draw_seeded_v1`): a declared source, FNV-1a
  over the seed, the holder, the list, the draw number and `pick` or
  `none`, mixed by SplitMix64's 64-bit finaliser (`fo4_core::mix64`). FNV-1a
  alone was used until `seeded-draws`: its lowest bit is the parity of the
  input bytes, so a pick between two entries alternated with the draw
  number; `tests::draws` checks picks `% 2, 3, 4, 7, 10` by chi-square and
  runs tests. The run's census names the seed and counts the draws. The names
  file lists every draw with the words "declared random source, not the
  game's draw". It is never the game's draw.
- **Natives** (`inventory_item_natives_v1`, `inventory_equip_natives_v1`):
  `GetItemCount`, `AddItem`, `RemoveItem`, `RemoveAllItems`,
  `GetContainer`, `IsEquipped`, `EquipItem`, `UnequipItem`. Mutating
  natives change the model and are still left to the other hosts, so the
  effect log is unchanged. A change whose holder, item or count is
  undetermined opens what it could reach.
- **Events** (`inventory_model_events_v1`): the model's changes raise
  `OnItemAdded`, `OnItemRemoved` and `OnContainerChanged` after the job
  that made them, only with the existing event switches on.
- **Function 47** (`cond_fn_47_item_count_v1`): the subject's count of the
  item, the caller's `--assume-item-count` first.
- **Weight** (`inventory_carried_weight_v1`): the player's carried weight
  is reported beside the store's carry weight (E1). With
  `--item-over-encumbered` (IT1) a carried weight above the carry weight is
  over-encumbered and the play walker slows to 92.5 units a second.

Respawn, container resets, vendors, crafting, object modifications, and
inventories inherited through templates are not modelled.

## IT1: what the game measured

IT1 is published in the measuring repository at commit 073b9cd:
`results/it1-windows-2026-12-05.json` (sha256 0f97beca…), `docs/it1.md`, rows in
`results/README.md` (https://github.com/patodois/osp-f4se-measure/blob/073b9cd/results/it1-windows-2026-12-05.json).
Windows 10, game 1.10.163, a level-1 save, three runs. Draws: 200 a case, each
an `AddItem` of the list to one empty placed container, read and emptied.

| Rule (switch) | Status | What IT1 found |
| --- | --- | --- |
| `inventory_leveled_entry_chance_it1_v1` (`--item-entry-chance`) | supported | Byte 10, b, at most 100 is the entry's chance of nothing b/100: b 66 gave nothing 139 of 200 (132 expected); 60, 90, 95 fit under use-all (p 0.29). Above 100 it is ignored: b 155 with LVLD 50 gave 104/96 (p 0.57). Boundaries in the code: 100 never gives, 101 always does. |
| `inventory_leveled_global_it1_v1` (`--item-list-global`) | supported | The global's runtime value replaces LVLD: 100 over LVLD 0 gave nothing 200 of 200. The live value is the run's (`--global-values`) else the record's; IT1's 6 globals equalled their records. A value that is not whole is rounded (the analysis's reading, not measured). |
| `inventory_leveled_max_count_first_it1_v1` (`--item-list-max-count`) | supported | LVLM 3 on a use-all list of six items gave the first three in record order, 200 of 200 at levels 1, 10, 20 and 30. Scoped to use-all lists whose eligible entries each give an item for certain (see the next row). LVLM without use-all stays open. |
| `inventory_leveled_max_count_pick_first_v1`, `inventory_leveled_max_count_cap_after_v1` (`--item-list-max-count-open`) | pending | Global 95 over LVLD 80 with LVLM 3 on nested lists: 190 of 200 nothing (193 from a placed container). Both variants fit with the global replacing LVLD; IT1's counts cannot tell them apart. First-M in record order was refuted there (9 draws impossible under it), which is why the measured rule is scoped. Without the switch such a list is open, naming both. |
| `inventory_leveled_keyword_chance_name_it1_v1` (`--item-list-fields-no-effect`) | supported | **LLKC and ONAM have no effect on the draw**: LLKC's list gave its expected set 200 of 200; ONAM with LVLD 75 gave 148/52 (p 0.74). The result's field table marks LLKC as changing the draw only because the LVLM case also carries LLKC; LVLM explains it. Base forms and counts only: an effect on an item's instance would not show. |
| LVSG (the epic-chance global) | undetermined | Unexplained by IT1: the one case gave its weapon with 60 to 140 rounds of ammo every time, which no model gives; the ammo, not LVSG, may be the difference. A list with LVSG stays open whatever the switches ("IT1 left its effect unexplained"). |
| `inventory_listed_weapon_ammo_it1_v1` (`--item-listed-weapon-ammo`) | supported | A weapon from a list comes with ammo (60 to 140 rounds in steps of 10 in every draw of that case; a container with lists held 434 rounds of 24 kinds no entry names). How much, and which kind, is not known: the model invents no amount. The holder's every ammo count is open with the reason, its carried weight with it, until the caller sets a count. `AddItem` of a weapon by script gave no ammo, so a weapon given directly brings none. |
| `inventory_template_no_inventory_bit_own_it1_v1` (`--item-template-own`) | supported | Two actors from templated bases with template flags 129 (no bit 0x100) held their own record's item, worn; the template's candidate disagreed. A base with 0x100 was not tested, and a templated base with no flag set is not covered: both stay open. |
| `inventory_unopened_container_sums_it1_v1` | observed (model written after the data) | Two containers never opened, whose records hold only fixed entries: weight 0 and 3850, value 1500 and 52000, the records' sums exactly (`Inventories::carried_weight`, `held_value`). The script extender listed no item for them. |
| `inventory_unopened_container_counts_v1` | pending | The decision for a container never opened: the model answers `GetItemCount` with its record's fixed entries (the start rule) and draws its lists when first asked, as for any container. Why: the weight and value sums say the fixed entries are there though unlisted; IT1's never-opened containers had no lists, so when their lists are drawn is not measured, and the listing native is not modelled. |
| `inventory_over_encumbered_it1_v1` (`--item-over-encumbered`) | supported | Carried weight 209 and 210 against carry weight 210: not over (373.7 and 370.9 units a second); 211: `IsOverEncumbered` 1 at once and 1 s later, 92.5 units a second (M1's walk speed is 92.6). No snapshot actor value changed. The run reads the player's state whenever it waits for input (`Inventories::burden`); the play walker then moves at 92.5 on the ground, the run key ignored, and `play.txt` counts its ticks. Open (and the walker unchanged) when either weight is open or the store is off. |
| `inventory_equip_settles_within_second_v1` (`--item-equip-settle`) | pending | `EquipItem` of a second armour of the same slot showed in `IsEquipped` 1 s later, not right after. With the switch the worn state of the item and of what it took off is open for 1 s of the run's clock. Off by default: when within that second it changes is not measured. |

Confirmed and unchanged by IT1: the choice, the count and LVLF 0x02, LVLD,
LVLF 0x01 and 0x04, the level rules; the start of the player and of an
untemplated actor; `AddItem`, `RemoveItem`, `RemoveAllItems`, `GetContainer`,
`EquipItem`, `UnequipItem` (the item step's rules stay `pending`: their
statuses move only with a decision of their own).

Not verified by IT1: LVSG (AL1 below saw no effect within its cases); the ammo's amount and rule; an actor whose template
flags include the inventory bit; the item-by-item contents of containers never
opened; the weapon chest's value of 134,235,231; the level held to an
encounter zone; speeds are one run each.

## C1: what the game measured

C1 is published in the measuring repository at commit 19f361a:
`results/c1-windows-2026-12-05.json` (sha256 6121d3c5…), `docs/c1.md`, rows in
`results/README.md`. Parts B and C: 200 draws a list and level, 20 a direct gift.

| Rule (switch) | Status | What C1 found |
| --- | --- | --- |
| `inventory_weapon_own_ammo_c1_v1` (`--item-weapon-own-ammo`) | supported | A weapon a list gave came with its own ammo in every draw (60 to 140 by 10, and 2 to 10; levels 1 and 20 alike, p 0.41 and 0.65); a melee weapon none; `AddItem` of the weapon alone also gave its own ammo, 30 to 70 by 10 and 1 to 5 (every draw of 20). The amount is not settled, so the model opens that ammo's count and leaves the others known. A weapon with an object template (OBTE, OBTS) or an unread DNAM opens every ammo count: whether its template changes the ammo is not measured. A weapon a holder starts with opens its own ammo with a reason naming it untested. |
| `inventory_weapon_ammo_two_draws_v1` | pending, found after the data | The list's amount as the sum of two uniform draws over the direct range (p 0.32, 0.74, 0.31, 0.17), fitted after the runs; no switch. |
| `inventory_template_inventory_bit_own_c1_v1` (`--item-template-inventory-own`) | supported (2 actors) | Two actors whose bases' template flags hold 0x100 held items only from their own record (1 and 2 own-only forms, 0 of 27 template-only), plus 2 and 4 forms neither record names. The model starts them from their own CNTO and outfit and leaves every other form's count open (the template's included). |
| `inventory_leveled_max_count_first_gave_v1` (`--item-list-max-count-open first-gave`) | pending, found after the data | Each entry's chance rolled, then the first M that gave something kept, in record order: fits both lists of part C (p 0.48, 0.41) and IT1's first M; one list was explained by no variant written before the run. The other two variants stay. |

Not verified by C1: the ammo amount rule (two weapons; 20 direct draws); a
templated weapon's ammo; a holder's starting weapons; the per-flag template
records (TPTA) and the forms neither record names; pick first against cap after
with a list global (C1's global was a constant).

## AM1: what the game measured

AM1 is published in the measuring repository at commit f7e6b98:
`results/am1-windows-2026-12-06.json` (sha256 3ca895fd…), `docs/am1.md`, rows
in `results/README.md`. Windows 10, game 1.10.163.0, a level-1 save, parts A
and B (the pilot reported only). Its models were fixed before the runs; two
models written after the data are reported, never judged. Every ammunition
list AM1 drew had entries at level 1 only.

| Rule (switch) | Status | What AM1 found |
| --- | --- | --- |
| `inventory_weapon_ammo_list_am1_v1` (`--item-weapon-ammo-list`) | supported | The ammo comes from the weapon's LNAM list, in the list's kind: two weapons whose list gives another kind than their DNAM got the list's kind (4 to 8 and 5 to 9 rounds, p 0.71 and 0.46; every own-kind model impossible). No LNAM, no ammo (3 of 3). An LNAM entry with byte 10 155 gave every draw (p 0.67). Measured on weapons with an object template whose list lacks the use-all flag (every list drawn had flags 3). |
| `inventory_weapon_ammo_direct_one_draw_am1_v1` (same switch) | observed (model written after the data; held by `--measured`) | One draw a unit given directly: to an empty container, 6 of 7 weapons, 200 gifts each (p 0.25 to 0.71); a gift of 2, two draws (p 0.76); to the player (40 gifts of each of two weapons, p 0.18 and 0.71) and to a placed actor (40, p 0.41); 100 containers whose record holds the weapon (p 0.08). |
| `inventory_weapon_ammo_listed_two_draws_am1_v1` (same switch) | supported | Two independent draws a weapon a list gives: four single-weapon lists, 200 draws each (p 0.50, 0.58, 0.78, 0.93); 40 actors of each of two bases holding the weapon by a list (p 0.39, 0.50); 100 containers holding it by a list (p 0.56). An entry of more than one weapon is open (not measured). |
| `inventory_weapon_ammo_use_all_untemplated_v1` | pending | The seventh direct weapon, without an object template and with a list whose flags are the use-all bit alone, gave no ammo in 200 of 200 although its list cannot give fewer than 40 rounds. One case cannot tell the two causes apart, so under the switch either one opens the list's forms. |
| `inventory_weapon_ammo_actor_own_v1` | pending | Actors whose own record holds the weapon directly (40 of each of two bases) lean high: one draw p 0.0027 and 0.02; "the larger of two draws", fitted after the data, p 0.98 and 0.35. Under the switch the list's forms are open. A container's own weapon fits one draw. |
| `inventory_leveled_max_count_first_gave_am1_v1` (`--item-list-max-count-first-gave`) | observed (model written after the data; off under `--measured`) | C1's first-gave, fixed before the run, held where every entry gives at most one form: the list of single items with M 1 (p 0.66; pick-first and cap-after p 0), C1's list with M 2 (p 0.99 alone), IT1's constant-global list at console values 0 and 50 (p 0.41 and 0.41). Scoped to lists whose eligible entries each give at most one form and, with M above 1, share no form but with the last entry. |
| `inventory_leveled_max_count_first_forms_v1` (`--item-list-max-count-open first-forms`) | pending, fitted after the data | M caps the distinct forms of a round: entries in record order until M forms are held; a nested entry of count N is N rounds of its list, each form joining if held or if a place is free. Fits all eight LVLM cases (p 0.85, 0.021, 0.66, 0.99) and the six global cases. Labelled; off unless named. |
| `inventory_leveled_global_it1_v1` (`--item-list-global`) | supported (stands) | A global whose record is not constant, set by the probe to 0 and 50 and read back: its list gave 200 of 200 at 0 and 103 of 200 at 50 (p 0.67); the record's value and LVLD rejected. IT1's constant global set by the console's `set` to 0 and 50, read back, fit only the run-time value. IT1's rule stands; AM1 adds run-time values that are not the record's. (The pre-set LVLG claim reads "unexplained" only because the design tied it to some LVLM rule fitting every list.) |
| `inventory_listed_weapon_ammo_it1_v1`, `inventory_weapon_own_ammo_c1_v1` | refuted | A direct gift brings ammo (against IT1's "none"); the kind is the list's, not DNAM's (against C1). Kept, off, for old runs. |
| `inventory_leveled_max_count_pick_first_v1`, `_cap_after_v1`, `_first_gave_v1` | refuted | Pick-first and cap-after: p 0 in the single-form lists. First-gave as written: rejected in the two lists whose last entry is a nested pick-one list of count 3 and 2 (every pre-set rule failed there); it lives on, scoped, in the measured rule above. |

Not verified by AM1: levels above 1; a weapon without an object template
whose list lacks the use-all flag, or a templated one whose list has it;
ammunition lists with flags other than 3; a weapon an outfit gives (open under
the switch); list entries of more than one weapon; gifts above 2; LVLM lists
whose earlier entries share a form; a global value that is not whole.

## AL1: the epic-chance global (LVSG)

AL1 is published in the measuring repository at commit 030c4b7:
`results/al1-windows-2026-12-05.json` (sha256 4647ec6c…), `docs/al1.md`, rows
in `results/README.md`. Part B: 200 or 400 draws a case, ammunition apart.

**No change to the model.** Six twin lists, with LVSG and without, at the
globals' record values (100, 100, 100, 50, 10, 10): no difference in any
(smallest p per pair 0.36, 0.35, 0.47, 0.11, 1.0, 0.37). The same lists with
the global at its second value (100 to 0 three times, 50 to 0, 10 to 100
twice): no difference in 5 of 6; the armour pair at 50 to 0 differed on weight
only (p 0.00018; items 0.023, value 0.061), while that side against its twin
without LVSG showed nothing (p at least 0.01): one measure of 60, not
replicated. Ammunition came with every weapon, counts unaffected (p at least
0.2). So within AL1's cases LVSG changes neither the items drawn, nor their
value or weight, nor the ammunition: 11 of 12 comparisons saw no effect.

The caveat that keeps it open: no drawn item set ever took two values in a
pair (1 in every pair), so the value measure is not shown to see an
instance's modifications; a legendary or mod effect could be invisible to it.
A list with LVSG therefore stays open as before (the LVSG row of IT1's table);
no rule is registered. The three globals are constant (record flag 0x40): a
script's `SetValue` is refused, the console's `set` changes them
(`vm_global_constant_set_refused_al1_v1`, spec/vm.md).

## Real data (the ignored test `crates/fo4-play/tests/items_real.rs`)

Counts only, from the load order on the Mac, at a new game with the store
on:

- The player holds 2 items, both worn; carried weight 1 against carry
  weight 210.
- 17,489 placed containers. Without a seed 971 are fully determined; with
  seed 1, 1,311. In 15,382 of them some item is open because a list carries
  LVLM, LVLG, LLKC, LVSG or ONAM. In 1,606 the cause is an LVLO byte 10 that
  is not zero.
- 10,391 placed actors. 9,715 have a templated base and stay open (which
  template gives the inventory is not established). 349 are determined
  without a seed, 393 with seed 1.
- With IT1's readings on (`--item-entry-chance --item-list-global
  --item-list-max-count --item-list-fields-no-effect
  --item-listed-weapon-ammo --item-template-own`): containers determined
  991 without a seed and 3,715 with seed 1; with either LVLM variant
  (`--item-list-max-count-open`), 5,759 with seed 1. The largest open cause
  left is LVSG (11,730 containers with seed 1). Placed actors: 7,933 stay
  open (7,901 whose base's template flags hold the inventory bit 0x100, 32
  with no template flag set); 675 are determined without a seed, 756 with
  seed 1. 34 containers and 19 actors hold a listed weapon whose ammo count
  is open.
- With C1's readings on as well (`--item-weapon-own-ammo
  --item-template-inventory-own`): containers determined 986 without a seed
  and 3,706 with seed 1 (5 and 9 fewer than IT1's: a weapon's own ammo
  open); with `--item-list-max-count-open first-gave` too, 5,750 with seed
  1. Actors determined 646 without a seed and 727 with seed 1 (29 fewer:
  916 actors start with a weapon whose own ammo is now open). Of the 7,901
  actors whose base holds the inventory bit, none is wholly determined
  (forms the record does not name stay open); 1,824 have every item of
  their own record determined (2,719 with the template reading alone,
  without the ammo one). Every ammo count is open in 26 containers and 58
  actors with seed 1, from a weapon with an object template or a DNAM not
  read.
- With AM1's readings in place of C1's ammo reading (`--item-entry-chance
  --item-list-global --item-list-max-count --item-list-fields-no-effect
  --item-template-own --item-template-inventory-own --item-weapon-ammo-list
  --item-list-max-count-first-gave`, the measured preset's at the time): containers
  determined 987 without a seed and 3,751 with seed 1 (986 and 3,706
  before); the first-gave reading (now observed) settles 36 of the 2,044 containers left
  open by LVLM (2,008 stay open: their lists have a nested entry of several
  forms or earlier entries that share a form); the pending `first-forms`
  reading would settle all of them (5,759). Actors determined 662 without a
  seed and 750 with seed 1 (646 and 727 before). Ammo, seed 1: actors
  holding ammo with every ammo count determined 644 (42 before), with an
  ammo form open 3,751 (4,303 before); containers 321 (306) and 4,575
  (4,567); no holder has every ammo count open (26 containers and 58 actors
  before). 339 actors hold a weapon directly in their own record (ammo
  open, pending; 916 actors' own-ammo opens before). 19 containers and 12
  actors were given draws of an ammunition list (104 and 24 draws).
- "Determined" counts a holder with no item open and not every ammo count
  open. Until `seeded-draws` the census counted a holder whose every ammo
  count was open as determined, and the seeded counts came from FNV-1a
  alone (`fo4_core::mix64` since). The counts above with the earlier census
  and source, in the same order: 1,308; 393; 3,713, 5,753, 11,736, 767, 35
  and 23; 991, 3,713, 5,753, 657, 749, 1,825, 25 and 64; 987, 3,746, 33 of
  2,040, 2,007, 5,753, 662, 754, 651, 3,751, 284, 4,575, 18 actors given
  draws (106 and 36 draws). The source moved each seeded count of holders
  by at most 37 (containers holding ammo with every count determined, 284
  to 321), the items held by at most 125 (of 8,104) and the draws by at
  most 280 (of 33,344): other draws, not another rule.
- 959 containers hold only fixed entries; for 953 of them the model sums
  both weight and value from the records (for the other 6 the model answers
  an error: an item's weight or value is not read for its type, a weapon
  among them, or an entry's count is open; not broken down).

## Measurement wanted

IT1 answered the item step's four requests (above). Still wanted, through the
Papyrus probe's read-outs:

1. **LVLM where an entry gives several forms** (AM1 settled single-form
   lists). The pending `first-forms` reading, fixed before the run: lists
   whose last entry is a nested pick-one list of count 2 to 4 with one, two
   and three places left, and a nested entry before the last that shares
   forms with an earlier one.
2. **A weapon's ammo** (AM1 settled the main rule). Left: a templated weapon
   whose list has the use-all flag and an untemplated one whose list lacks
   it, given directly; actors whose own record holds the weapon, against one
   draw, the larger of two draws and two draws; a weapon an outfit gives.
3. **LVSG.** A list with LVSG and no weapon, so ammo cannot mask it.
4. **`EquipItem`'s timing.** `IsEquipped` at 0, 0.1, 0.25, 0.5 and 1 s after
   equipping a second armour of the same slot.
5. **Templates.** An actor whose base's template flags hold 0x100.
6. **Containers never opened.** `GetItemCount` of each fixed entry, and the
   weight of one with leveled lists against its fixed entries' sum.

Each answer moves its rule only through a recorded measurement.
