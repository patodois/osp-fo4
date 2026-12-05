# Items, inventories, containers and equipment

The inventory model of the run (`fo4_vm::invstore`, `fo4_vm::invstore_run`),
off by default, and the record fields it reads (`fo4_plugin::items`).
Contents, weights and values come from the records; anything the data does
not decide is a pending rule in [hypotheses.tsv](hypotheses.tsv) or is left
open with its reason. Nothing here is measured on the running game.

## Switches

| Switch | What it does |
| --- | --- |
| `--inventories` | Turns the model on (needs `--player-base`). Function 47 and the item natives answer from it. |
| `--item-leveled-seed SEED` | A declared random source for the choices leveled lists leave (`inventory_leveled_draw_seeded_v1`). Without it those items stay open. |
| `--set-item-count HOLDER ITEM N` | The caller's count (`inventory_set_by_caller_v1`); a situation's `item` line expands to it. |
| `--assume-item-count HOLDER ITEM N` | Unchanged: an explicit, labelled caller answer, read before the model by `GetItemCount` and function 47. |
| `--assume-item-added`, `--assume-container-change` | Unchanged caller actions; with the model on, the item added also changes the model. |

The levels the model needs (leveled lists) come from the actor-value store
(`--actor-values`, [actor-values.md](actor-values.md)). Without it every
leveled list is open. `quest_run stages` and `cond_blockers` take the same
switches (`cond_blockers --inventories PLAYER_BASE [--item-leveled-seed SEED]`).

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
  or with unknown LVLF bits, leaves what it could give open.
- **Draws** (`inventory_leveled_draw_seeded_v1`): a declared source, FNV-1a
  over the seed, the holder, the list, the draw number and `pick` or
  `none`. The run's census names the seed and counts the draws. The names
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
  is reported beside the store's carry weight (E1). What the game does when
  the carried weight exceeds the carry weight (encumbrance) is not modelled.

Respawn, container resets, vendors, crafting, object modifications, and
inventories inherited through templates are not modelled.

## Real data (the ignored test `crates/fo4-play/tests/items_real.rs`)

Counts only, from the load order on the Mac, at a new game with the store
on:

- The player holds 2 items, both worn; carried weight 1 against carry
  weight 210.
- 17,489 placed containers. Without a seed 971 are fully determined; with
  seed 1, 1,308. In 15,382 of them some item is open because a list carries
  LVLM, LVLG, LLKC, LVSG or ONAM. In 1,606 the cause is an LVLO byte 10 that
  is not zero.
- 10,391 placed actors. 9,715 have a templated base and stay open (which
  template gives the inventory is not established). 349 are determined
  without a seed, 393 with seed 1.

## Measurement wanted

Through the Papyrus probe's read-outs (item count, equipped, weight):

1. **Leveled-list draws.** On containers with one leveled list of each
   kind (one entry, a choice, LVLD 1 to 99, LVLF 1, 2 and 4, an entry with
   byte 10 not zero, LLKC, LVSG), reset the container many times (at least
   200) and record `GetItemCount` of every possible item after each reset.
   This gives the distribution the declared source stands in for, and
   whether LVLD, byte 10, LLKC and LVSG change it.
2. **Start inventory.** After a new game, record the player's item counts
   and `IsEquipped`, and do the same for three placed actors (one
   untemplated, two templated) and three containers never opened.
3. **Encumbrance.** Read the player's carried-weight read-out after adding
   known items, at the carry weight and one unit above it, and record what
   changes (movement speed, the over-encumbered state).
4. **Natives.** Read `GetItemCount` before and after `AddItem`, `RemoveItem`
   (with and without a destination) and `RemoveAllItems`, and read
   `GetContainer` after an `AddItem` of a placed reference. Read
   `IsEquipped` after equipping two armours that share a slot bit.

Each answer moves its rule from `pending` only through a recorded
measurement.
