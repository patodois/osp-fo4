# Published measurements replayed against the engine

The measuring repository (`patodois/osp-f4se-measure`) publishes its results as `results/*.json`: numbers,
formulas, method and hashes. `crates/fo4-play/tests/published_results.rs` feeds the measured inputs of each result
to the engine function that implements the rule the result backs and compares the answer with the measured output,
exactly or within the tolerance the result or its published decision rules state. A `supported` rule that stops
reproducing its measurement fails `cargo test`; a row of `spec/hypotheses.tsv` a replay backs that changes status
fails it too, so that the replay is read again.

`crates/fo4-play/tests/published/` keeps, from the repository at 5033d95, a byte copy of each result that holds only
numbers, formulas, method and hashes (checked against its SHA-256), and for the results that also hold names (script
functions, events, the measuring tools' own labels for game objects) only the numbers replayed, in `extracts.tsv`
with their JSON pointers. `SOURCES.tsv` lists every results file with its SHA-256; a test checks this page against it,
every copy against its hash, and every hash the registry cites against the published one (or an earlier publication
listed there). The ignored test `extracts_match_their_published_sources` checks the copies and every extracted number
against a checkout (`OSP_F4SE_MEASURE_RESULTS=<checkout>/results cargo test -p fo4-play --test published_results --
--ignored`).

Kept: `copy`, `extract` or `none`. Replay: `full`, `partial` or `none`.

| File | Kept | Replay | Rows replayed | What is replayed | Not replayed, and why |
| --- | --- | --- | --- | --- | --- |
| `e1-windows-2026-12-05.json` | copy | full | `av_player_max_health_e1_v1`, `av_player_max_action_points_e1_v1`, `av_player_max_carry_weight_e1_v1` | `avstore::e1` against the published fit at levels 1 to 50 and attributes 1 to 10, within the fit's largest residual | Nothing |
| `e2-windows-2026-12-05.json` | copy | full | `damage_physical_e2_v1` | The four settings and D equal to the engine's; `Formula::E2` at R 0, 10, 50 and 100 against the smallest repeated loss, within 5e-6 (the residuals the result states) | Nothing |
| `av1-windows-2026-12-05.json` | copy | partial | `av_xp_level_curve_v1`, `av_reward_xp_av1_v1`, `av_value_layers_av1_v1`, E1's three; `av_player_derived_outside_e1_v1` (pending) at levels 75 and 100 | `avstore::xp_total` at levels 1 to 101 in both parts (exact); `level_for_xp` at the 10 console steps (exact); `reward_xp` at the 8 rewards (0.001, AV1's agreement); `e1` at the 17 `setlevel` points on both read-outs (0.01, rule 2); the 32 set, damage, restore and modify steps on `ActorValues` (0.001) | Base values against the records' property lists and the relative levels: they rest on record data the file does not hold, and their rows are `observed` or pending; XP after `setlevel` and level 0: reported, not judged |
| `dm1-windows-2026-12-06.json` | extract | partial | `damage_physical_e2_v1`, `damage_melee_weapon_dm1_v1`, `damage_physical_formula_dm1_v1`, `damage_armour_rating_dm1_v1`, `av_npc_action_points_dm1_v1`, `av_npc_carry_weight_dm1_v1` | `damage::melee_d` and `Formula::E2`: rule 1 plain and power hits at four R (0.005), rule 2 three weapons (1 %), rule 3 six R from 1 to 10000 (0.5 %), rule 6 the loss at the resistance read without armour plus the ratings worn (0.5 %); `avstore::npc_derived_dm1` for six actors (0.01, rule 7) | The ratings themselves (armour records); death at 0, `Kill`, the death events and the dead flag (natives over records and aliases, no number to feed a function; the flag row is `observed`); the player's shots and energy damage (fitted after the data: pending or `observed`); radiation (reported); actors' health (corrected, unexplained). Not copied: it names events and script functions |
| `ef1-windows-2026-12-06.json` | extract | partial | `effect_rads_cut_max_health_v1` | The player's health under rads at a maximum of 1000, `ActorValues` with the cut, five cases (2, EF1's tolerance on health) | Rates, durations, layers, signs, stacking, natives and start lists: the magnitudes and durations are the records' and the file does not hold them; addiction odds and continuous conditions are `observed`. Not copied: it names script functions |
| `it1-windows-2026-12-05.json` | extract | partial | `inventory_over_encumbered_it1_v1` | `invstore::over_encumbered` at the three states on both reads (exact); `walker::over_encumbered_input` times the walk speed against 92.51425 (within 0.05, the published 92.5) | Leveled list draws (distributions over list records), start inventories and the item natives (records and the run's state). Not copied: it names script functions |
| `pk1-windows-2026-12-06.json` | extract | partial | `perk_damage_taken_before_resistance_pk1_v1`, `perk_damage_dealt_before_resistance_v1` | `Formula::E2` at R 50 (rule 6) from the same case's loss at R 0, three cases (0.5 %, at least 0.011) | The entry functions, their order, abilities, requirements and the XP entry: the entries' values are in the perk records, not in the file; the player's shots rest on the pending factor two. Not copied: it names script functions and events |
| `c1-windows-2026-12-05.json` | none | none | - | - | Condition functions and natives on actors, factions, keywords and locations: every answer comes from records and the run's state, no number to feed a function; the ammunition draws are distributions over list records. It names script functions |
| `al1-windows-2026-12-05.json` | none | none | - | - | Aliases, collections and globals filled from records, positions and quest state; the collection order is a finding across games, not a number. It names script functions |
| `am1-windows-2026-12-06.json` | none | none | - | - | Ammunition draws with weapons: distributions over list records. It names script functions |
| `m1-windows-2026-12-05-v1.json` | none | none | - | - | Backs no `supported` row: the walk rows it speaks to are pending placeholders (below) |
| `m1-windows-2026-12-05-v2.json` | none | none | - | - | As v1 |

## Where the engine and the published numbers part

No `supported` row disagrees with its replay. Outside them:

- M1 reads numbers the registry does not hold yet. Its rows stay `pending` with their placeholders, so nothing is
  replayed: `walk_speed_walk_v1` 100 (M1 v2: 92.555), `walk_speed_run_v1` 350 (373.740), `walk_eye_height_v1`
  120 (120.486, "confirms" in both runs), `walk_gravity_v1` 686.6 (1122.6 in v1, not settled), and the play preset's
  `--view-near 5` (`window_near_clip_assumed_v1`) against the frustum's 15 (`fo4_scene::camera::REFERENCE_NEAR` is
  15, a viewer choice).
- DM1's power hit at R 10: the engine gives 4.93532, DM1 published 4.9354; within rule 1's 0.005, not within the
  published four decimals (the plain hits at every R, and the power hits at 0, 50 and 100, are).
- AV1 level 0: the file reads 0 XP, `xp_total(0)` gives -125; the curve is measured from level 1 and AV1 does not
  judge level 0.
