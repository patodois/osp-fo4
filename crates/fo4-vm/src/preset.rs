//! The measured preset (`--measured`, `spec/play.md`, The measured preset):
//! one switch of `quest_run new-game` that turns on every rule the registry
//! (`spec/hypotheses.tsv`) marks `supported` and that has a switch, and the
//! switches those rules need. It never turns a `pending` or an `observed`
//! rule on (`observed`: seen in the running game, its model written after
//! the data, awaiting a confirmation run): a switch it turns on because a
//! measured rule needs it (the actor-value store, the inventory model, the
//! damage model, …) runs with its pending and observed parts **held**: an
//! answer, a change or a read-out that would rest on a held rule is left
//! undetermined, as it is with the switch off.
//!
//! The set is derived from the registry when the run starts
//! ([`rules::status`]), not written by hand: [`ENTRIES`] says which rules
//! each switch turns on and which switches it needs; whether each rule is
//! measured is the registry's. A rule that becomes `supported` turns its
//! switch on in the next build without an edit here.
//!
//! Why a switch and not an argument file: an argument file is a hand list
//! that drifts from the registry; the switch reads the registry, refuses
//! the switches of pending rules given beside it, and names itself in every
//! output.
use crate::rules;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

/// The switch.
pub const FLAG: &str = "--measured";

/// Why an answer that rests on a held rule is left undetermined.
pub const HELD: &str =
    "it rests on a pending or observed rule the measured preset holds (--measured)";

/// One switch the preset reads: the rules it turns on, the switches it
/// needs, and what only the caller can give it.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// The switch (a word of `quest_run`'s command line).
    pub flag: &'static str,
    /// The model the switch belongs to (for the census's counts).
    pub model: &'static str,
    /// The rules the switch turns on.
    pub rules: &'static [&'static str],
    /// The switches it needs on (`quest_run` refuses it without them, or it
    /// reads nothing without them).
    pub needs: &'static [&'static str],
    /// What the caller's own switches must give: values that name records
    /// of the person's game (`--player-base EDITOR_ID`, the store's six
    /// `--actor-value-role` lines, `--damage-resist-av PLUGIN:OBJECTID`).
    /// The preset never makes them up: without them the switch stays off.
    pub local: &'static [&'static str],
    /// A reading of the run's state the caller's own switches commonly
    /// carry (the opening's run switches give `--player-base-object` and
    /// `--keywords-records`): given by the caller it is the caller's, not
    /// held, and given beside the preset it is not refused.
    pub base: bool,
    /// The switch takes values (refused by its presence alone).
    pub valued: bool,
}

const fn e(
    flag: &'static str,
    model: &'static str,
    rules: &'static [&'static str],
    needs: &'static [&'static str],
) -> Entry {
    Entry {
        flag,
        model,
        rules,
        needs,
        local: &[],
        base: false,
        valued: false,
    }
}

const AV: &str = "actor values";
const ITEMS: &str = "inventories";
const DAMAGE: &str = "damage";
const STATE: &str = "conditions state step";
const C1: &str = "C1 readings";
const BASES: &str = "base readings";
const SEARCH: &str = "alias search";
const QUESTS: &str = "quest starts and globals";
const EFFECTS: &str = "effects";
const PERKS: &str = "perks";

/// Every switch the preset reads. A test keeps it whole against the
/// models' own tables (`invstore`, `damage`, `cond`).
pub const ENTRIES: &[Entry] = &[
    // The actor-value store (`crate::avstore`).
    Entry {
        local: &["--player-base", "--actor-value-role"],
        ..e(
            "--actor-values",
            AV,
            &[
                rules::AV_BASE_RECORDS,
                rules::AV_BASE_AVIF_DEFAULT,
                rules::AV_LEVEL_RECORD,
                rules::AV_LEVEL_RELATIVE,
                rules::AV_LEVEL_RELATIVE_ZERO,
                rules::AV_DERIVED_OUTSIDE_E1,
                rules::AV_PLAYER_HEALTH_E1,
                rules::AV_PLAYER_ACTION_POINTS_E1,
                rules::AV_PLAYER_CARRY_WEIGHT_E1,
                rules::AV_VALUE_LAYERS,
                rules::AV_XP_LEVEL_CURVE,
                rules::AV_REWARD_XP,
                rules::AV_NATIVES,
                rules::COND_FN_14,
                rules::COND_FN_80,
            ],
            &[],
        )
    },
    e(
        "--av-npc-attributes-plus-four",
        AV,
        &[rules::AV_NPC_ATTRIBUTES_PLUS_FOUR],
        &["--actor-values"],
    ),
    e(
        "--av-npc-derived-dm1",
        AV,
        &[
            rules::AV_NPC_ACTION_POINTS_DM1,
            rules::AV_NPC_CARRY_WEIGHT_DM1,
        ],
        &["--actor-values"],
    ),
    e(
        "--av-level-relative-floor",
        AV,
        &[rules::AV_LEVEL_RELATIVE_FLOOR],
        &["--actor-values"],
    ),
    Entry {
        valued: true,
        ..e(
            "--player-level",
            AV,
            &[rules::AV_SET_BY_CALLER],
            &["--actor-values"],
        )
    },
    Entry {
        valued: true,
        ..e(
            "--set-actor-value",
            AV,
            &[rules::AV_SET_BY_CALLER],
            &["--actor-values"],
        )
    },
    // The inventory model (`crate::invstore`).
    Entry {
        local: &["--player-base"],
        ..e(
            "--inventories",
            ITEMS,
            &[
                rules::INVENTORY_START,
                rules::INVENTORY_OUTFIT,
                rules::INVENTORY_LEVELED,
                rules::INVENTORY_NATIVES,
                rules::INVENTORY_EQUIP,
                rules::INVENTORY_WEIGHT,
                rules::INVENTORY_UNOPENED_COUNTS,
                rules::COND_FN_47,
            ],
            &[],
        )
    },
    Entry {
        valued: true,
        ..e(
            "--item-leveled-seed",
            ITEMS,
            &[rules::INVENTORY_DRAW_SEEDED],
            &["--inventories"],
        )
    },
    Entry {
        valued: true,
        ..e(
            "--set-item-count",
            ITEMS,
            &[rules::INVENTORY_SET_BY_CALLER],
            &["--inventories"],
        )
    },
    e(
        "--item-entry-chance",
        ITEMS,
        &[rules::INVENTORY_ENTRY_CHANCE],
        &["--inventories"],
    ),
    e(
        "--item-list-global",
        ITEMS,
        &[rules::INVENTORY_LIST_GLOBAL],
        &["--inventories"],
    ),
    e(
        "--item-list-max-count",
        ITEMS,
        &[rules::INVENTORY_MAX_COUNT_FIRST],
        &["--inventories"],
    ),
    Entry {
        valued: true,
        ..e(
            "--item-list-max-count-open",
            ITEMS,
            &[
                rules::INVENTORY_MAX_COUNT_PICK_FIRST,
                rules::INVENTORY_MAX_COUNT_CAP_AFTER,
                rules::INVENTORY_MAX_COUNT_FIRST_GAVE,
                rules::INVENTORY_MAX_COUNT_FIRST_FORMS,
            ],
            &["--item-list-max-count"],
        )
    },
    e(
        "--item-list-max-count-first-gave",
        ITEMS,
        &[rules::INVENTORY_MAX_COUNT_FIRST_GAVE_AM1],
        &["--item-list-max-count"],
    ),
    e(
        "--item-list-fields-no-effect",
        ITEMS,
        &[rules::INVENTORY_FIELDS_NO_EFFECT],
        &["--inventories"],
    ),
    e(
        "--item-listed-weapon-ammo",
        ITEMS,
        &[rules::INVENTORY_LISTED_WEAPON_AMMO],
        &["--inventories"],
    ),
    e(
        "--item-template-own",
        ITEMS,
        &[rules::INVENTORY_TEMPLATE_OWN],
        &["--inventories"],
    ),
    e(
        "--item-equip-settle",
        ITEMS,
        &[rules::INVENTORY_EQUIP_SETTLE],
        &["--inventories"],
    ),
    e(
        "--item-over-encumbered",
        ITEMS,
        &[rules::INVENTORY_OVER_ENCUMBERED],
        &["--inventories", "--actor-values"],
    ),
    e(
        "--item-weapon-own-ammo",
        ITEMS,
        &[rules::INVENTORY_WEAPON_OWN_AMMO_C1],
        &["--inventories"],
    ),
    e(
        "--item-template-inventory-own",
        ITEMS,
        &[rules::INVENTORY_TEMPLATE_INVENTORY_OWN_C1],
        &["--inventories"],
    ),
    e(
        "--item-weapon-ammo-list",
        ITEMS,
        &[
            rules::INVENTORY_WEAPON_AMMO_LIST_AM1,
            rules::INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1,
            rules::INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1,
            rules::INVENTORY_WEAPON_AMMO_ACTOR_OWN,
            rules::INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED,
        ],
        &["--inventories"],
    ),
    // The damage model (`crate::damage`).
    Entry {
        local: &["--damage-resist-av"],
        ..e(
            "--damage-model",
            DAMAGE,
            &[rules::DAMAGE_PHYSICAL_E2, rules::DAMAGE_HIT_HEALTH],
            &["--actor-values", "--inventories"],
        )
    },
    e(
        "--damage-outside-e2",
        DAMAGE,
        &[
            rules::DAMAGE_PHYSICAL_OUTSIDE,
            rules::DAMAGE_REDUCTION_BOUNDS,
        ],
        &["--damage-model"],
    ),
    e(
        "--damage-melee-weapon",
        DAMAGE,
        &[rules::DAMAGE_MELEE_WEAPON_DM1],
        &["--damage-model"],
    ),
    Entry {
        local: &["--damage-settings"],
        ..e(
            "--damage-formula-dm1",
            DAMAGE,
            &[rules::DAMAGE_PHYSICAL_FORMULA_DM1],
            &["--damage-model"],
        )
    },
    e(
        "--damage-armour-rating",
        DAMAGE,
        &[rules::DAMAGE_ARMOUR_RATING_DM1],
        &["--damage-model"],
    ),
    e(
        "--damage-armour",
        DAMAGE,
        &[rules::DAMAGE_ARMOUR_SUM],
        &["--damage-model"],
    ),
    e(
        "--damage-death-at-zero",
        DAMAGE,
        &[rules::DAMAGE_DEATH_AT_ZERO, rules::DAMAGE_DEATH_AT_ZERO_DM1],
        &["--damage-model"],
    ),
    e(
        "--damage-kill-native",
        DAMAGE,
        &[rules::DAMAGE_KILL_DM1],
        &["--damage-model"],
    ),
    e(
        "--damage-dead-at-start-flag",
        DAMAGE,
        &[rules::DAMAGE_DEAD_AT_START_FLAG_DM1],
        &["--damage-model"],
    ),
    e(
        "--damage-death-by-hit",
        DAMAGE,
        &[rules::DAMAGE_DEATH_BY_HIT],
        &["--damage-death-at-zero"],
    ),
    e(
        "--damage-player-shot-factor-two",
        DAMAGE,
        &[rules::DAMAGE_PLAYER_SHOT_FACTOR_TWO],
        &["--damage-model"],
    ),
    e(
        "--damage-alive-at-start",
        DAMAGE,
        &[rules::DAMAGE_ALIVE_AT_START],
        &["--damage-model"],
    ),
    e(
        "--damage-events",
        DAMAGE,
        &[rules::DAMAGE_MODEL_EVENTS],
        &["--damage-model"],
    ),
    Entry {
        valued: true,
        ..e(
            "--damage-type",
            DAMAGE,
            &[rules::DAMAGE_TYPED_FORMULA],
            &["--damage-model"],
        )
    },
    // The conditions state step (`cond::STATE`), one switch a function.
    e("--cond-fn-45", STATE, &[rules::COND_FN_45_DETECTION], &[]),
    e(
        "--cond-fn-46",
        STATE,
        &[rules::COND_FN_46_RUN_DEAD],
        &["--dead-state"],
    ),
    e("--cond-fn-67", STATE, &[rules::COND_FN_67_CELL], &[]),
    e("--cond-fn-70", STATE, &[rules::COND_FN_70_BASE_SEX], &[]),
    e(
        "--cond-fn-71",
        STATE,
        &[rules::COND_FN_71_FACTION_BASE],
        &["--factions-base"],
    ),
    e(
        "--cond-fn-73",
        STATE,
        &[rules::COND_FN_73_FACTION_RANK],
        &["--factions-base"],
    ),
    e(
        "--cond-fn-74",
        STATE,
        &[rules::COND_FN_74_RUN_VALUE],
        &["--global-values"],
    ),
    e("--cond-fn-359", STATE, &[rules::COND_FN_359_LOCATION], &[]),
    e(
        "--cond-fn-448",
        STATE,
        &[rules::COND_FN_448_PERK_BASE],
        &["--perks-base"],
    ),
    e(
        "--cond-fn-560",
        STATE,
        &[rules::COND_FN_560_KEYWORD_RECORDS],
        &["--keywords-records"],
    ),
    e(
        "--cond-fn-214",
        STATE,
        &[rules::COND_FN_214_MAGIC_EFFECT],
        &["--effects"],
    ),
    e(
        "--cond-fn-264",
        STATE,
        &[rules::COND_FN_264_SPELL],
        &["--effects"],
    ),
    e(
        "--cond-fn-391",
        STATE,
        &[rules::COND_FN_391_FIRST_PERSON],
        &[],
    ),
    e(
        "--cond-fn-277",
        STATE,
        &[rules::COND_FN_277_BASE_ACTOR_VALUE],
        &["--actor-values"],
    ),
    // C1's readings (`cond::C1`).
    e(
        "--faction-rank-not-member",
        C1,
        &[rules::FACTION_RANK_NOT_MEMBER_C1],
        &["--faction-ranks", "--cond-fn-73"],
    ),
    e(
        "--cond-place-current",
        C1,
        &[rules::PLACE_CURRENT_C1],
        &["--cond-fn-67", "--cond-fn-359"],
    ),
    e(
        "--cond-fn-359-parents",
        C1,
        &[rules::LOCATION_PARENTS_C1],
        &["--cond-fn-359"],
    ),
    e(
        "--keywords-base-form",
        C1,
        &[rules::KEYWORD_BASE_FORM_C1],
        &["--keywords-records"],
    ),
    // The base readings of the run state (`crate::runstate`).
    e("--factions-base", BASES, &[rules::FACTION_BASE_LIST], &[]),
    e(
        "--faction-ranks",
        BASES,
        &[rules::FACTION_RANK_NATIVE],
        &["--factions-base"],
    ),
    e("--base-sex", BASES, &[rules::BASE_SEX_NATIVE], &[]),
    e(
        "--perks-base",
        BASES,
        &[rules::PERK_BASE_LIST],
        &["--player-base-object"],
    ),
    e(
        "--perks-actors",
        BASES,
        &[rules::PERK_ACTOR_BASE_LIST],
        &["--perks-base"],
    ),
    Entry {
        local: &["--player-base"],
        base: true,
        ..e(
            "--player-base-object",
            BASES,
            &[rules::PLAYER_BASE_OBJECT],
            &[],
        )
    },
    Entry {
        base: true,
        ..e("--keywords-records", BASES, &[rules::KEYWORD_RECORDS], &[])
    },
    Entry {
        base: true,
        ..e(
            "--global-values",
            BASES,
            &[rules::GLOBAL_RUNTIME_VALUE],
            &[],
        )
    },
    Entry {
        base: true,
        ..e("--dead-state", BASES, &[rules::DEAD_STATE], &[])
    },
    // The alias search (`crate::matchfill`) and AL1's readings of it.
    e(
        "--alias-match-conditions",
        SEARCH,
        &[
            rules::ALIAS_MATCH_CONDITIONS,
            rules::COND_FN_561,
            rules::COND_FN_562,
            rules::COLLECTION_SEARCH_ORDER_AL1,
        ],
        &[],
    ),
    e(
        "--alias-match-order",
        SEARCH,
        &[rules::ALIAS_MATCH_ORDER],
        &["--alias-match-conditions"],
    ),
    e(
        "--alias-match-loaded",
        SEARCH,
        &[rules::ALIAS_LOADED_AREA_AL1, rules::ALIAS_CLOSEST_AL1],
        &["--alias-match-conditions"],
    ),
    e(
        "--alias-match-allow-disabled",
        SEARCH,
        &[rules::ALIAS_ALLOW_DISABLED],
        &["--alias-match-conditions"],
    ),
    // EF1's effect model (`crate::effects`). Its switches not listed here
    // (the caller-named layers, the list's
    // order, the other source's stacking, the ability's AddSpell, the
    // addiction fit and the refuted forms) stay refused beside the preset.
    e(
        "--effects",
        EFFECTS,
        &[rules::EFFECT_MODEL, rules::EFFECT_OTHER_ACTORS],
        &["--actor-values"],
    ),
    e(
        "--effect-duration-real",
        EFFECTS,
        &[rules::EFFECT_DURATION_REAL],
        &["--effects"],
    ),
    e(
        "--effect-recover-modifier",
        EFFECTS,
        &[rules::EFFECT_RECOVER_MODIFIER],
        &["--effects"],
    ),
    e(
        "--effect-rate-per-second",
        EFFECTS,
        &[rules::EFFECT_RATE],
        &["--effects"],
    ),
    e(
        "--effect-instant",
        EFFECTS,
        &[rules::EFFECT_INSTANT],
        &["--effects"],
    ),
    e(
        "--effect-layer-ef1",
        EFFECTS,
        &[
            rules::EFFECT_LAYER_DAMAGE_EF1,
            rules::EFFECT_LAYER_RADS_EF1,
            rules::EFFECT_SIGN_HEALTH_EF1,
        ],
        &["--effects"],
    ),
    e(
        "--effect-sign-detrimental",
        EFFECTS,
        &[rules::EFFECT_SIGN_DETRIMENTAL],
        &["--effects"],
    ),
    e(
        "--effect-stack-add",
        EFFECTS,
        &[rules::EFFECT_STACK_ADD],
        &["--effects"],
    ),
    e(
        "--effect-conditions-continuous",
        EFFECTS,
        &[rules::EFFECT_CONDITIONS_CONTINUOUS_EF1],
        &["--effects"],
    ),
    Entry {
        local: &["--actor-value-role rads"],
        ..e(
            "--effect-rads-cut-health",
            EFFECTS,
            &[rules::EFFECT_RADS_CUT],
            &["--effects"],
        )
    },
    Entry {
        local: &["--actor-value-role addiction-odds"],
        ..e(
            "--effect-addiction-odds",
            EFFECTS,
            &[rules::EFFECT_ADDICTION_ODDS_EF1],
            &["--effects", "--effect-instant"],
        )
    },
    e(
        "--effect-natives",
        EFFECTS,
        &[rules::EFFECT_NATIVES],
        &["--effects"],
    ),
    e(
        "--effect-addspell-types",
        EFFECTS,
        &[rules::EFFECT_ADDSPELL_NONE_EF1],
        &["--effect-natives"],
    ),
    e(
        "--effect-start-spell-lists",
        EFFECTS,
        &[rules::EFFECT_START_SPELL_LISTS, rules::EFFECT_START_EFFECTS],
        &["--effects"],
    ),
    // PK1's perk model (`crate::perks`). Its switches not listed here (rank,
    // tabs run on 0, functions 2, 5, 12 and 14, the consumed magnitude and
    // duration, the refuted readings and `--set-perk`) stay refused beside
    // the preset. The entry point roles are the caller's
    // (`--perk-entry-point ROLE N`, with `--perk-entry-points-unnamed-other`,
    // [`CALLER`]): without them the model stays off.
    Entry {
        local: &["--perk-entry-point"],
        ..e(
            "--perks",
            PERKS,
            &[rules::PERK_MODEL, rules::PERK_POINTS_CALLER],
            &["--actor-values", "--perks-base"],
        )
    },
    e(
        "--perk-requirements",
        PERKS,
        &[rules::PERK_REQUIREMENTS],
        &["--perks"],
    ),
    e(
        "--perk-abilities",
        PERKS,
        &[rules::PERK_ABILITIES],
        &["--perks", "--effects"],
    ),
    e(
        "--perk-ability-archetype-34",
        PERKS,
        &[rules::PERK_ABILITY_ARCHETYPE_34],
        &["--perk-abilities"],
    ),
    e(
        "--perk-run-actors",
        PERKS,
        &[rules::PERK_RUN_ACTORS],
        &["--perks"],
    ),
    e("--perk-fn-set", PERKS, &[rules::PERK_FN_SET], &["--perks"]),
    e(
        "--perk-fn-multiply",
        PERKS,
        &[rules::PERK_FN_MULTIPLY],
        &["--perks"],
    ),
    e(
        "--perk-fn-multiply-av-mult",
        PERKS,
        &[rules::PERK_FN_MULTIPLY_AV_MULT],
        &["--perks"],
    ),
    e(
        "--perk-entry-order-descending",
        PERKS,
        &[
            rules::PERK_ENTRY_ORDER_DESCENDING_PK1,
            rules::PERK_ORDER_OUTSIDE_PK1,
        ],
        &["--perks"],
    ),
    e(
        "--perk-damage-dealt",
        PERKS,
        &[rules::PERK_DAMAGE_DEALT, rules::PERK_DAMAGE_OUTSIDE_PK1],
        &["--perks", "--damage-model"],
    ),
    e(
        "--perk-damage-taken-pre",
        PERKS,
        &[
            rules::PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1,
            rules::PERK_DAMAGE_OUTSIDE_PK1,
        ],
        &["--perks", "--damage-model"],
    ),
    e(
        "--perk-xp-gain-not-direct",
        PERKS,
        &[rules::PERK_XP_GAIN_NOT_DIRECT_PK1],
        &["--perks"],
    ),
    // AL1's quest starts and globals (`crate::quest`, `crate::runstate`).
    e(
        "--quest-start-event-refused",
        QUESTS,
        &[rules::QUEST_START_EVENT_REFUSED_AL1],
        &[],
    ),
    e(
        "--global-constant-refused",
        QUESTS,
        &[rules::GLOBAL_CONSTANT_REFUSED_AL1],
        &[],
    ),
];

/// Switch families refused beside the preset unless [`ENTRIES`] lists the
/// switch or [`CALLER`] names it: the effect model's (`crate::effects`; EF1
/// measured some, listed above) and the perk model's (`crate::perks`; PK1
/// measured some, listed above). A test checks that every switch of the
/// families without an entry turns on pending or refuted rules only.
pub const PENDING_FAMILIES: [&str; 4] = ["--effect", "--perk-", "--perks", "--set-perk"];

/// The caller's words inside a refused family that the preset takes as the
/// caller's own: the perk model's entry point roles
/// (`perk_entry_point_roles_caller_v1`, measured by PK1 as the caller's).
pub const CALLER: [&str; 2] = ["--perk-entry-point", "--perk-entry-points-unnamed-other"];

/// The registry's `supported` rules no switch turns on: the drawing side's
/// rules (always on in the window), DM1's energy reading (confirmed by CF1;
/// the engine does not know which damage type is energy: the caller's
/// `--damage-type` names it, and its loss at 0 rests on the pending
/// `damage_player_shot_factor_two_v1`) and DM1's death events
/// (`--damage-events` needs the fight step's `--hit-events` and
/// `--death-events`, whose rules are pending, and carries the pending
/// `OnHit`). IT1's sums of a container never opened had no switch either;
/// CF2 refuted them. M1's walk and run speeds, eye height and camera
/// frustum, confirmed by CF3, have no switch of the run: the walker is the
/// play mode's, which takes the first three under the preset
/// (`fo4_play::options::Play::walker_params`), and the frustum's numbers
/// are the reference frame's already. CF3's diagonal and sneaking speeds
/// (with the sneaking eye), confirmed by CF5, have no switch of the run
/// either: they are the walker's. CF4's two container readings, confirmed
/// by CF5, have none: the inventory model does not answer by them
/// (`inventory_unopened_container_counts_v1` and the start rule it rests on
/// stay pending). CF7's eight: the initial-disabled flag, the enable-parent
/// chain and a global's stored value answer in every run already (the
/// chain unless `--no-enable-chain`); the placed positions and position
/// natives have switches of the run (`--placed-positions`,
/// `--position-natives`, both with the caller's `--track`) that read more
/// than CF7 read (the facing, GetDistance, GetAngleZ, the player), so the
/// preset leaves them to the caller. CF8's two: the cell natives' switch
/// (`--cell-natives`, with the caller's `--track`) also answers
/// GetWorldSpace and Cell.IsInterior, not read, so it stays the caller's;
/// a plain base's copies at the record's sums is not a reading of the
/// inventory model. CF9's own-flag reading: its switch
/// (`--enable-child-flag-ignored`) also answers the dialogue model's enable
/// checks on actors, not read, so it stays the caller's; its toggle
/// propagation answers with the enable chain in every run.
/// A test fails when the registry gains a `supported` rule that is neither
/// here nor in [`ENTRIES`].
pub const NO_SWITCH: [&str; 33] = [
    "modt_not_in_frame_v1",
    "editor_marker_hidden_v1",
    "refr_absent_xscl_identity_v1",
    "asset_path_data_prefix_strip_v1",
    "asset_path_missing_root_v1",
    "nif_editor_marker_export_suffix_v1",
    "refr_rotation_zyx_v2",
    "asset_path_data_relative_strip_v1",
    "nif_editor_marker_named_hidden_v1",
    "nif_visibility_editor_marker_hidden_v1",
    rules::DAMAGE_TYPED_ENERGY_DM1,
    rules::DAMAGE_DEATH_EVENTS_DM1,
    "walk_speed_walk_movt_m1_v1",
    "walk_speed_run_movt_m1_v1",
    "walk_eye_height_m1_v1",
    "camera_frustum_near_far_m1_v1",
    "walk_diagonal_one_key_speed_cf3_v1",
    "walk_sneak_speed_cf3_v1",
    "inventory_unopened_container_units_off_cf4_v1",
    "inventory_loaded_container_listing_sums_cf4_v1",
    rules::IS_DISABLED,
    rules::GLOBAL_VALUE,
    rules::IS_DISABLED_CHAIN,
    rules::XESP_FOLLOWS,
    rules::XESP_INITIAL,
    rules::XESP_OPPOSITE,
    rules::WORLD_PLACED_POSITION,
    rules::WORLD_POSITION_NATIVES,
    rules::WORLD_CELL_NATIVES,
    "inventory_container_fixed_only_copies_cf6_v1",
    // CF8's land row accumulation: the drawing side's height decode, no
    // switch of the run.
    "land_vhgt_row_accumulation_v1",
    rules::XESP_CHILD_FLAG_IGNORED,
    rules::XESP_PROPAGATES,
];

/// Measured rules the preset still holds until the owner decides: their
/// switches stay as the other rules make them, and an answer that rests on
/// one is left undetermined as if it were pending. None today: CF9's global
/// set through the script interface (confirmed 2026-12-13 UTC) left the
/// list when the owner let the preset answer with it.
pub const WAITING: [&str; 0] = [];

/// Whether the registry marks a rule measured (`supported`; an `observed`
/// rule is not, until a confirmation run).
pub fn supported(rule: &str) -> bool {
    rules::status(rule) == Some("supported")
}

fn entry(flag: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.flag == flag)
}

/// The switches the registry selects: every entry with a measured rule,
/// and the switches those need, closed (in [`ENTRIES`] order).
pub fn selected() -> Vec<&'static Entry> {
    let mut on: BTreeSet<&str> = ENTRIES
        .iter()
        .filter(|e| e.rules.iter().any(|r| supported(r)))
        .map(|e| e.flag)
        .collect();
    loop {
        let more: Vec<&str> = on
            .iter()
            .filter_map(|f| entry(f))
            .flat_map(|e| e.needs.iter().copied())
            .filter(|n| !on.contains(n))
            .collect();
        if more.is_empty() {
            break;
        }
        on.extend(more);
    }
    ENTRIES.iter().filter(|e| on.contains(e.flag)).collect()
}

/// The rules held: the pending and observed rules of every selected switch,
/// and the measured ones still [`WAITING`].
pub fn held_of(entries: &[&Entry]) -> BTreeSet<&'static str> {
    entries
        .iter()
        .flat_map(|e| e.rules.iter().copied())
        .filter(|r| !supported(r) || WAITING.contains(r))
        .collect()
}

/// The rules held while the run goes: a run without the preset holds none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    pub rules: BTreeSet<&'static str>,
}

impl Held {
    /// Whether `rule` is held.
    pub fn holds(&self, rule: &str) -> bool {
        self.rules.contains(rule)
    }
    /// The first held rule among `used`.
    pub fn among<'a>(
        &self,
        used: impl IntoIterator<Item = &'a &'static str>,
    ) -> Option<&'static str> {
        used.into_iter().copied().find(|r| self.rules.contains(r))
    }
}

/// A switch the preset left off, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Off {
    pub flag: &'static str,
    pub why: String,
}

/// What the preset did to one command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Measured {
    /// The switches on under the preset (added or the caller's), in
    /// [`ENTRIES`] order.
    pub on: Vec<&'static str>,
    /// The switches the preset added to the command line.
    pub added: Vec<&'static str>,
    /// Selected switches left off: what the caller's switches lack.
    pub off: Vec<Off>,
    /// The measured rules on, each with its model, in [`ENTRIES`] order.
    pub rules_on: Vec<(&'static str, &'static str)>,
    /// The pending and observed rules held.
    pub held: Held,
}

fn roles_given(a: &[String]) -> bool {
    let roles: Vec<&str> = a
        .windows(2)
        .filter(|w| w[0] == "--actor-value-role")
        .map(|w| w[1].as_str())
        .collect();
    crate::avstore::Role::ALL
        .iter()
        .all(|r| roles.contains(&r.word()))
}

fn local_given(a: &[String], what: &str) -> bool {
    if what == "--actor-value-role" {
        roles_given(a)
    } else if let Some(role) = what.strip_prefix("--actor-value-role ") {
        a.windows(2)
            .any(|w| w[0] == "--actor-value-role" && w[1] == role)
    } else {
        a.iter().any(|x| x == what)
    }
}

impl Measured {
    /// Takes `--measured` out of `a` and, when it was there, puts in the
    /// switches it turns on (after refusing the switches of pending rules
    /// given beside it). `None` without the switch: `a` is unchanged.
    pub fn expand(a: &mut Vec<String>) -> Result<Option<Measured>, String> {
        if !a.iter().any(|x| x == FLAG) {
            return Ok(None);
        }
        a.retain(|x| x != FLAG);
        let selected = selected();
        let chosen: BTreeSet<&str> = selected.iter().map(|e| e.flag).collect();
        for x in a.iter() {
            if !x.starts_with("--") {
                continue;
            }
            let refused = match entry(x) {
                Some(e) => !e.base && !chosen.contains(e.flag),
                None => {
                    !CALLER.contains(&x.as_str())
                        && PENDING_FAMILIES
                            .iter()
                            .any(|p| x.starts_with(p) && !x.starts_with("--perks-"))
                        || x.starts_with("--cond-fn-")
                            && x["--cond-fn-".len()..].parse::<u16>().is_ok()
                }
            };
            if refused {
                return Err(format!(
                    "{x}: --measured turns on measured rules only, and {x} turns on pending ones (take it out, or run without --measured)"
                ));
            }
        }
        let mut m = Measured::default();
        let mut on: BTreeSet<&str> = BTreeSet::new();
        // In ENTRIES order a switch's needs may come later: settle the
        // locals first, then drop what needs a switch left off.
        let mut off: BTreeSet<&str> = BTreeSet::new();
        for e in &selected {
            if let Some(l) = e.local.iter().find(|l| !local_given(a, l)) {
                off.insert(e.flag);
                let what = if CALLER.contains(l) {
                    "the caller's entry point roles, perk_entry_point_roles_caller_v1"
                } else {
                    "a value naming the person's own records"
                };
                m.off.push(Off {
                    flag: e.flag,
                    why: format!(
                        "the caller's switches lack {l} ({what}; the preset never makes it up)"
                    ),
                });
            }
        }
        loop {
            let more: Vec<&Entry> = selected
                .iter()
                .filter(|e| !off.contains(e.flag))
                .filter(|e| e.needs.iter().any(|n| off.contains(n)))
                .copied()
                .collect();
            if more.is_empty() {
                break;
            }
            for e in more {
                let n = e
                    .needs
                    .iter()
                    .find(|n| off.contains(*n))
                    .copied()
                    .unwrap_or("");
                off.insert(e.flag);
                m.off.push(Off {
                    flag: e.flag,
                    why: format!("it needs {n}, which is off"),
                });
            }
        }
        let mut held = BTreeSet::new();
        for e in &selected {
            if off.contains(e.flag) {
                continue;
            }
            on.insert(e.flag);
            m.on.push(e.flag);
            let given = a.iter().any(|x| x == e.flag);
            if !given {
                a.push(e.flag.to_string());
                m.added.push(e.flag);
            }
            for r in e.rules {
                if supported(r) && !WAITING.contains(r) {
                    m.rules_on.push((e.model, r));
                } else if !(e.base && given) {
                    held.insert(*r);
                }
            }
        }
        m.held = Held { rules: held };
        Ok(Some(m))
    }

    /// What the preset does when it reads `switches` (a copy: the run's
    /// own reading is [`Measured::expand`]); `None` without `--measured`.
    pub fn of(switches: &[String]) -> Option<Measured> {
        let mut a = switches.to_vec();
        Measured::expand(&mut a).ok().flatten()
    }

    /// The measured rules on, counted by model, in [`ENTRIES`] order.
    pub fn by_model(&self) -> Vec<(&'static str, usize)> {
        let mut out: Vec<(&str, usize)> = Vec::new();
        for (m, _) in &self.rules_on {
            match out.iter_mut().find(|(x, _)| x == m) {
                Some((_, n)) => *n += 1,
                None => out.push((m, 1)),
            }
        }
        out
    }

    /// One plain line for a person (the window's title and hello line).
    pub fn plain(&self) -> String {
        format!(
            "measured preset: {} measured rules on, {} pending or observed rules held (left undetermined)",
            self.rules_on.len(),
            self.held.rules.len()
        )
    }

    /// The `MEASURED` lines every output of the run starts with: the
    /// preset, its rules on by model, each rule on, the switches left off.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "MEASURED preset (--measured): every rule the registry marks supported that has a switch, nothing pending or observed; {} rules on, {} pending or observed rules held, {} switches on",
            self.rules_on.len(),
            self.held.rules.len(),
            self.on.len()
        )];
        let models: Vec<String> = self
            .by_model()
            .iter()
            .map(|(m, n)| format!("{m} {n}"))
            .collect();
        out.push(format!("MEASURED rules on by model: {}", models.join(", ")));
        out.push(format!(
            "MEASURED rules on: {}",
            self.rules_on
                .iter()
                .map(|(_, r)| *r)
                .collect::<Vec<_>>()
                .join(" ")
        ));
        for o in &self.off {
            out.push(format!("MEASURED switch off: {} ({})", o.flag, o.why));
        }
        out
    }

    /// The census lines: the preset, each switch on, each measured rule on,
    /// each held rule, each switch left off.
    pub fn census_lines(&self) -> Vec<String> {
        let mut out = vec![format!("preset\t{}", self.plain())];
        for (m, n) in self.by_model() {
            out.push(format!("preset\tmeasured rules on: {m}: {n}"));
        }
        for f in &self.on {
            let whole =
                entry(f).is_some_and(|e| e.base && e.rules.iter().all(|r| self.held.holds(r)));
            let how = if whole {
                "needed, every rule of it pending and held: the run reads as with it off"
            } else if self.added.contains(f) {
                "added by the preset"
            } else {
                "the caller's, kept"
            };
            out.push(format!("preset\tswitch on: {f} ({how})"));
        }
        for (m, r) in &self.rules_on {
            out.push(format!("preset\trule on: {r} ({m})"));
        }
        for r in &self.held.rules {
            out.push(format!(
                "preset\trule held (pending or observed; what rests on it is left undetermined): {r}"
            ));
        }
        for o in &self.off {
            out.push(format!("preset\tswitch off: {} ({})", o.flag, o.why));
        }
        out
    }
}

/// The outputs of a run the `MEASURED` lines head, when they exist.
pub const STAMPED: [&str; 6] = [
    "play.txt",
    "play-track.txt",
    "quest-run-census.txt",
    "quest-run-names.txt",
    "quest-run-next-blockers.txt",
    "quest-run-next-blockers-names.txt",
];

/// Puts `lines` at the head of the outputs in `out_dir` [`STAMPED`] names
/// (a track file with `# ` before each, as its comments) and of the
/// timeline right after its first line, as its comments. An output already
/// stamped is left as it is.
pub fn stamp(out_dir: &Path, timeline: Option<&Path>, lines: &[String]) -> Result<(), String> {
    let plain: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let hashed: String = lines.iter().map(|l| format!("# {l}\n")).collect();
    let marked = |body: &str| {
        body.lines()
            .take(64)
            .any(|l| l.trim_start_matches("# ").starts_with("MEASURED "))
    };
    for name in STAMPED {
        let p = out_dir.join(name);
        if !p.is_file() {
            continue;
        }
        let body = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        if marked(&body) {
            continue;
        }
        let head = if name == "play-track.txt" {
            &hashed
        } else {
            &plain
        };
        std::fs::write(&p, format!("{head}{body}")).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let Some(t) = timeline.filter(|t| t.is_file()) {
        let body = std::fs::read_to_string(t).map_err(|e| format!("{}: {e}", t.display()))?;
        if !marked(&body) {
            let (first, rest) = match body.split_once('\n') {
                Some((f, r)) => (f, r),
                None => (body.as_str(), ""),
            };
            let mut s = String::new();
            let _ = write!(s, "{first}\n{hashed}{rest}");
            std::fs::write(t, s).map_err(|e| format!("{}: {e}", t.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Vec<(&'static str, &'static str)> {
        rules::REGISTRY
            .lines()
            .skip(1)
            .filter_map(|row| {
                let c: Vec<&str> = row.split('\t').collect();
                (c.len() >= 6).then(|| (c[0], c[5]))
            })
            .collect()
    }

    /// The caller's locals: the player's base, the six roles, the
    /// resistance actor value and the formula's four game settings
    /// (synthetic records).
    fn locals() -> Vec<String> {
        let mut a: Vec<String> = vec!["--player-base".into(), "PlayerBase".into()];
        for r in crate::avstore::Role::ALL.into_iter().chain([
            crate::avstore::Role::Rads,
            crate::avstore::Role::AddictionOdds,
        ]) {
            a.push("--actor-value-role".into());
            a.push(r.word().into());
            a.push("test.esm:00000A01".into());
        }
        a.push("--damage-resist-av".into());
        a.push("test.esm:00000A02".into());
        a.push("--damage-settings".into());
        for w in ["SettingF", "SettingE", "SettingMin", "SettingMax"] {
            a.push(w.into());
        }
        // The caller's entry point roles (made-up indexes).
        for (r, n) in [
            ("damage-dealt", "201"),
            ("damage-taken", "202"),
            ("xp", "203"),
        ] {
            a.extend(["--perk-entry-point".to_string(), r.into(), n.into()]);
        }
        a
    }

    #[test]
    fn the_preset_turns_on_no_pending_rule() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        assert!(m.off.is_empty(), "{:?}", m.off);
        for (_, r) in &m.rules_on {
            assert_eq!(
                rules::status(r),
                Some("supported"),
                "{r} is on and not measured"
            );
        }
        // Every pending rule of a switch on is held.
        for f in &m.on {
            for r in entry(f).unwrap().rules {
                assert!(
                    supported(r) || m.held.holds(r),
                    "{r} of {f} is neither measured nor held"
                );
            }
        }
    }

    #[test]
    fn the_preset_misses_no_measured_rule_with_a_switch() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        let on: BTreeSet<&str> = m.rules_on.iter().map(|(_, r)| *r).collect();
        for e in ENTRIES {
            for r in e
                .rules
                .iter()
                .filter(|r| supported(r) && !WAITING.contains(r))
            {
                assert!(on.contains(r), "{r} ({}) is measured and not on", e.flag);
                assert!(
                    a.iter().any(|x| x == e.flag),
                    "{} not on the command line",
                    e.flag
                );
            }
        }
        // Every measured rule of the registry has a switch here or is
        // named as having none.
        for (r, s) in registry() {
            if s == "supported" {
                assert!(
                    on.contains(r) || NO_SWITCH.contains(&r) || WAITING.contains(&r),
                    "{r} is measured: give it its switch in ENTRIES, or name it in NO_SWITCH"
                );
            }
        }
        for r in NO_SWITCH {
            assert_eq!(rules::status(r), Some("supported"), "{r}");
        }
    }

    /// The rules whose model was written after the data (`observed`), each
    /// with the switch that turns it on (`None`: no switch).
    const OBSERVED: [(&str, Option<&str>); 10] = [
        (
            rules::EFFECT_CONDITIONS_CONTINUOUS_EF1,
            Some("--effect-conditions-continuous"),
        ),
        (rules::PLACE_CURRENT_C1, Some("--cond-place-current")),
        // CF3's measured part: the walker's, no switch of the run.
        ("walk_gravity_drop_cf3_v1", None),
        ("walk_jump_standing_cf3_v1", None),
        ("walk_start_of_hold_cf3_v1", None),
        // CF5's reading of the current location, written after its data: no
        // switch, the models answer as before.
        ("world_current_location_parent_radius_no_lcsr_cf5_v1", None),
        // CF6's first judged readings: one RemovePerk takes every rank (the
        // perk model's RemovePerk already does), and a never-opened
        // container's totals stay the same within a run.
        ("perk_remove_one_takes_all_cf6_v1", None),
        ("inventory_container_draw_kept_in_run_cf6_v1", None),
        // CF8's container readings written after its data: CF7's per-copy
        // draw narrowed to templates with a combination without a keyword
        // that includes a modification, and copies at the record's sums
        // when that combination includes none (CF7's plain-base reading,
        // confirmed by CF8, is in NO_SWITCH).
        (
            "inventory_container_template_unkeyed_modification_drawn_cf8_v1",
            None,
        ),
        (
            "inventory_container_template_unkeyed_unmodified_sums_cf8_v1",
            None,
        ),
    ];

    /// CF1 (2026-12-12), a confirmation run with its predictions fixed
    /// before it, brought four observed rules back to supported and the
    /// floor of relative levels to supported: the preset turns them on.
    /// Function 359's own reading (`cond_fn_359_location_v1`, the cell's
    /// location as the current one) is refuted and held, so the parent
    /// reading never answers alone under the preset. DM1's energy reading,
    /// confirmed too, has no switch.
    #[test]
    fn the_preset_turns_on_the_rules_cf1_confirmed() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for (r, flag) in [
            (rules::LOCATION_PARENTS_C1, "--cond-fn-359-parents"),
            (
                rules::FACTION_RANK_NOT_MEMBER_C1,
                "--faction-rank-not-member",
            ),
            (rules::KEYWORD_BASE_FORM_C1, "--keywords-base-form"),
            (rules::AV_LEVEL_RELATIVE_ZERO, "--actor-values"),
            (rules::AV_LEVEL_RELATIVE_FLOOR, "--av-level-relative-floor"),
        ] {
            assert!(supported(r), "{r}");
            assert!(m.rules_on.iter().any(|(_, x)| *x == r), "{r} is off");
            assert!(m.on.contains(&flag), "{flag} is off");
            assert!(!m.held.holds(r), "{r} is held");
        }
        assert!(m.on.contains(&"--cond-fn-359"));
        assert!(m.held.holds(rules::COND_FN_359_LOCATION));
        assert_eq!(rules::status(rules::COND_FN_359_LOCATION), Some("refuted"));
        assert!(supported(rules::DAMAGE_TYPED_ENERGY_DM1));
        assert!(NO_SWITCH.contains(&rules::DAMAGE_TYPED_ENERGY_DM1));
        assert!(!supported(rules::PLACE_CURRENT_C1));
    }

    /// CF2 (2026-12-12), the second confirmation run, brought AM1's one
    /// draw of ammunition a unit given directly and its first-gave reading
    /// of a maximum count back to supported: the preset turns them on, and
    /// with them the ammunition switch's rule it held before. IT1's sums of
    /// a container never opened are refuted and stay off.
    #[test]
    fn the_preset_turns_on_the_rules_cf2_confirmed() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for (r, flag) in [
            (
                rules::INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1,
                "--item-weapon-ammo-list",
            ),
            (
                rules::INVENTORY_MAX_COUNT_FIRST_GAVE_AM1,
                "--item-list-max-count-first-gave",
            ),
        ] {
            assert!(supported(r), "{r}");
            assert!(m.rules_on.iter().any(|(_, x)| *x == r), "{r} is off");
            assert!(m.on.contains(&flag), "{flag} is off");
            assert!(!m.held.holds(r), "{r} is held");
        }
        assert_eq!(
            rules::status(rules::INVENTORY_UNOPENED_SUMS),
            Some("refuted")
        );
        assert!(!rules::MEASURED.contains(&rules::INVENTORY_UNOPENED_SUMS));
        assert!(!rules::ALL.contains(&rules::INVENTORY_UNOPENED_SUMS));
        assert!(!m
            .rules_on
            .iter()
            .any(|(_, x)| *x == rules::INVENTORY_UNOPENED_SUMS));
    }

    /// CF4 (2026-12-13 UTC), the fourth confirmation run, brought DM1's
    /// dead-at-start flag and EF1's addiction odds back to supported: the
    /// preset turns them on with the odds role given. Its first
    /// measurements (the current location, containers with leveled lists)
    /// are observed rows without a switch; the rules they stand against stay
    /// pending.
    #[test]
    fn the_preset_turns_on_the_rules_cf4_confirmed() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for (r, flag) in [
            (
                rules::DAMAGE_DEAD_AT_START_FLAG_DM1,
                "--damage-dead-at-start-flag",
            ),
            (rules::EFFECT_ADDICTION_ODDS_EF1, "--effect-addiction-odds"),
        ] {
            assert!(supported(r), "{r}");
            assert!(m.rules_on.iter().any(|(_, x)| *x == r), "{r} is off");
            assert!(m.on.contains(&flag), "{flag} is off");
            assert!(!m.held.holds(r), "{r} is held");
        }
        for r in [
            "world_location_native_v1",
            "inventory_unopened_container_counts_v1",
            rules::DAMAGE_ALIVE_AT_START,
        ] {
            assert_eq!(rules::status(r), Some("pending"), "{r}");
            assert!(!m.rules_on.iter().any(|(_, x)| *x == r), "{r} is on");
        }
    }

    /// CF5 (2026-12-13 UTC), the fifth confirmation run, brought CF3's
    /// diagonal and sneaking speeds and CF4's two container readings to
    /// supported, none with a switch of the run, and refuted CF4's
    /// radius_parent reading of the current location, which no switch ever
    /// carried. The rules those stood against stay pending.
    #[test]
    fn the_preset_takes_cf5s_results_without_a_switch() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for r in [
            "walk_diagonal_one_key_speed_cf3_v1",
            "walk_sneak_speed_cf3_v1",
            "inventory_unopened_container_units_off_cf4_v1",
            "inventory_loaded_container_listing_sums_cf4_v1",
        ] {
            assert!(supported(r), "{r}");
            assert!(NO_SWITCH.contains(&r), "{r}");
            assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
        }
        let r = "world_current_location_radius_parent_cf4_v1";
        assert_eq!(rules::status(r), Some("refuted"));
        assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
        for r in [
            "world_location_native_v1",
            "inventory_unopened_container_counts_v1",
        ] {
            assert_eq!(rules::status(r), Some("pending"), "{r}");
            assert!(!m.rules_on.iter().any(|(_, x)| *x == r), "{r} is on");
        }
    }

    /// CF7 (2026-12-13 UTC) confirmed eight of the interpreter's pending
    /// rules: none gets a switch of the preset (the first six answer in
    /// every run; the positions' switches read more than CF7 read). Its
    /// own-flag reading read no child that carries the flag (CF9 did).
    #[test]
    fn the_preset_takes_cf7s_rules_without_a_switch() {
        for r in rules::MEASURED_CF7 {
            assert!(supported(r), "{r}");
            assert!(NO_SWITCH.contains(&r), "{r}");
            assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
        }
    }

    /// CF9 (2026-12-13 UTC) confirmed three: the own-flag reading and the
    /// toggle propagation get no switch of the preset (the first's switch
    /// also answers actors' enable checks, not read; the second answers with
    /// the chain in every run); a global set through the script interface
    /// has its switch, already on through `--cond-fn-74`'s need, and the
    /// preset now answers with it. The alias reading stays pending and off.
    #[test]
    fn the_preset_takes_cf9s_rules() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for r in [rules::XESP_CHILD_FLAG_IGNORED, rules::XESP_PROPAGATES] {
            assert!(supported(r), "{r}");
            assert!(NO_SWITCH.contains(&r), "{r}");
            assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
        }
        assert!(supported(rules::GLOBAL_RUNTIME_VALUE));
        assert!(!WAITING.contains(&rules::GLOBAL_RUNTIME_VALUE));
        assert!(m
            .rules_on
            .iter()
            .any(|(_, x)| *x == rules::GLOBAL_RUNTIME_VALUE));
        assert!(!m.held.holds(rules::GLOBAL_RUNTIME_VALUE));
        for r in WAITING {
            assert!(supported(r), "{r}");
        }
        assert_eq!(rules::status(rules::ALIAS_LOCATION_REF), Some("pending"));
        assert!(!m
            .rules_on
            .iter()
            .any(|(_, x)| *x == rules::ALIAS_LOCATION_REF));
    }

    /// CF8 (2026-12-13 UTC) confirmed the cell natives at exterior borders,
    /// a plain base's copies at the record's sums and the land heights' row
    /// accumulation: none gets a switch of the preset.
    #[test]
    fn the_preset_takes_cf8s_rules_without_a_switch() {
        for r in rules::MEASURED_CF8.into_iter().chain([
            "inventory_container_fixed_only_copies_cf6_v1",
            "land_vhgt_row_accumulation_v1",
        ]) {
            assert!(supported(r), "{r}");
            assert!(NO_SWITCH.contains(&r), "{r}");
            assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
        }
    }

    #[test]
    fn the_preset_turns_on_no_observed_rule() {
        let observed: Vec<&str> = registry()
            .into_iter()
            .filter(|(_, s)| *s == "observed")
            .map(|(r, _)| r)
            .collect();
        assert_eq!(observed.len(), OBSERVED.len());
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for (r, flag) in OBSERVED {
            assert_eq!(rules::status(r), Some("observed"), "{r}");
            assert!(!supported(r), "{r}");
            assert!(!m.rules_on.iter().any(|(_, x)| *x == r), "{r} is on");
            assert!(!NO_SWITCH.contains(&r), "{r}");
            let Some(flag) = flag else {
                assert!(!ENTRIES.iter().any(|e| e.rules.contains(&r)), "{r}");
                continue;
            };
            assert!(entry(flag).unwrap().rules.contains(&r), "{r} {flag}");
            if m.on.contains(&flag) {
                // On for its measured rules: the observed one is held.
                assert!(m.held.holds(r), "{r} of {flag} is not held");
            } else {
                // Its only rule is observed: off, and refused beside the
                // preset as a pending switch is.
                assert!(!a.iter().any(|x| x == flag), "{flag} was added");
                let mut b = locals();
                b.extend([FLAG.to_string(), flag.to_string()]);
                let refused = Measured::expand(&mut b).unwrap_err();
                assert!(refused.contains("turns on pending ones"), "{refused}");
            }
        }
    }

    #[test]
    fn the_entries_follow_the_models_tables() {
        for (f, r) in crate::cond::STATE {
            let flag = format!("--cond-fn-{f}");
            let e = entry(&flag).unwrap_or_else(|| panic!("{flag} has no entry"));
            assert_eq!(e.rules, &[r], "{flag}");
        }
        for f in crate::invstore::READING_SWITCHES.iter().map(|(f, _)| f) {
            assert!(entry(f).is_some(), "{f} has no entry");
        }
        for f in crate::damage::FLAGS.iter().map(|(f, _)| f) {
            assert!(entry(f).is_some(), "{f} has no entry");
        }
        for f in crate::cond::C1_SWITCHES.iter().map(|(f, _)| f) {
            assert!(entry(f).is_some(), "{f} has no entry");
        }
        for e in ENTRIES {
            for r in e.rules {
                assert!(
                    rules::status(r).is_some(),
                    "{r} of {} is not in the registry",
                    e.flag
                );
            }
            for n in e.needs {
                assert!(
                    entry(n).is_some(),
                    "{n}, needed by {}, has no entry",
                    e.flag
                );
            }
        }
        // The perk family: every measured perk rule has its entry (PK1),
        // and every switch of the family without one turns on only pending
        // or refuted rules; the effect family's measured rules all have
        // their entry (the test above), and every switch of the family
        // without one turns on only pending or refuted rules.
        let entered: BTreeSet<&str> = ENTRIES
            .iter()
            .flat_map(|e| e.rules.iter().copied())
            .collect();
        for (r, s) in registry() {
            if r.starts_with("perk_") && s == "supported" {
                assert!(
                    entered.contains(r),
                    "{r} is measured: give its switch an entry"
                );
            }
        }
        for (_, flag, rule, _) in crate::perks::FUNCTIONS {
            if entry(flag).is_none() {
                assert!(
                    !supported(rule),
                    "{flag} ({rule}) is measured and has no entry"
                );
            }
        }
        for (flag, rule) in [
            (
                "--perk-entry-order-priority",
                rules::PERK_ENTRY_ORDER_PRIORITY,
            ),
            ("--perk-damage-taken", rules::PERK_DAMAGE_TAKEN),
            ("--perk-xp-gain", rules::PERK_XP_GAIN),
            ("--perk-entry-rank", rules::PERK_ENTRY_RANK),
            ("--perk-tab-owner", rules::PERK_TAB_OWNER),
            ("--perk-effect-magnitude", rules::PERK_EFFECT_MAGNITUDE),
            ("--perk-effect-duration", rules::PERK_EFFECT_DURATION),
        ] {
            assert!(entry(flag).is_none(), "{flag}");
            assert!(!supported(rule), "{rule}");
        }
        for f in crate::effects::SWITCHES {
            if entry(f).is_none() {
                assert!(
                    f.starts_with("--effect"),
                    "{f} is outside the refused family"
                );
            }
        }
    }

    #[test]
    fn without_the_switch_nothing_changes() {
        let mut a = locals();
        let before = a.clone();
        assert_eq!(Measured::expand(&mut a).unwrap(), None);
        assert_eq!(a, before);
    }

    #[test]
    fn pending_switches_beside_the_preset_are_refused() {
        for x in [
            "--item-equip-settle",
            "--damage-armour",
            "--cond-fn-45",
            "--effect-order-record",
            "--effect-stack-other-source",
            "--effect-addspell-ability",
            "--effect-conditions-at-start",
            "--effect-addiction-odds-fit",
            "--perk-xp-gain",
            "--perk-entry-order-priority",
            "--perk-damage-taken",
            "--perk-entry-rank",
            "--perk-tab-owner",
            "--perk-fn-add",
            "--perk-fn-multiply-one-plus-av-mult",
            "--perk-effect-magnitude",
            "--set-perk",
            "--av-npc-attributes-plus-four",
            "--set-item-count",
            "--player-level",
        ] {
            let mut a = locals();
            a.push(FLAG.into());
            a.push(x.into());
            assert!(Measured::expand(&mut a).is_err(), "{x} was not refused");
        }
        // The caller's base readings stay the caller's, unheld.
        let mut a = locals();
        a.extend([FLAG.to_string(), "--keywords-records".into()]);
        let m = Measured::expand(&mut a).unwrap().unwrap();
        assert!(!m.held.holds(rules::KEYWORD_RECORDS));
        assert!(m.held.holds(rules::PLAYER_BASE_OBJECT));
        assert!(!m.added.contains(&"--keywords-records"));
        // `--perks-base` and `--perks-actors` are base readings, not the
        // perk model.
        let mut a = locals();
        a.extend([FLAG.to_string(), "--perks-base".into()]);
        assert!(Measured::expand(&mut a).is_ok());
    }

    #[test]
    fn a_switch_whose_locals_are_missing_stays_off_with_its_dependants() {
        let mut a = vec![FLAG.to_string()];
        let m = Measured::expand(&mut a).unwrap().unwrap();
        let off: Vec<&str> = m.off.iter().map(|o| o.flag).collect();
        for f in [
            "--actor-values",
            "--inventories",
            "--damage-model",
            "--item-entry-chance",
            "--player-base-object",
            "--perks-base",
            "--perks-actors",
            "--cond-fn-448",
        ] {
            assert!(off.contains(&f), "{f} should be off: {off:?}");
            assert!(!a.iter().any(|x| x == f), "{f} was added");
        }
        assert!(a.iter().any(|x| x == "--factions-base"));
        for (_, r) in &m.rules_on {
            assert!(supported(r));
        }
        assert!(m.lines()[0].starts_with("MEASURED preset"));
    }

    #[test]
    fn ef1s_effect_switches_are_on_and_their_untested_parts_held() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for f in [
            "--effects",
            "--effect-duration-real",
            "--effect-recover-modifier",
            "--effect-rate-per-second",
            "--effect-instant",
            "--effect-layer-ef1",
            "--effect-sign-detrimental",
            "--effect-stack-add",
            "--effect-rads-cut-health",
            "--effect-natives",
            "--effect-addspell-types",
            "--effect-start-spell-lists",
            "--cond-fn-214",
            "--cond-fn-264",
        ] {
            assert!(a.iter().any(|x| x == f), "{f} not on");
        }
        for r in rules::MEASURED_EF1 {
            let on = m.rules_on.iter().any(|(_, x)| *x == r);
            assert_eq!(on, supported(r), "{r}");
        }
        // EF1's observed reading stays off, its switch with it; the odds
        // reading, confirmed by CF4, is on with the odds role given.
        assert!(!a.iter().any(|x| x == "--effect-conditions-continuous"));
        assert!(a.iter().any(|x| x == "--effect-addiction-odds"));
        assert!(m.held.holds(rules::EFFECT_OTHER_ACTORS));
        assert!(m.held.holds(rules::EFFECT_START_EFFECTS));
        // The effect switches parse as the run reads them.
        let mut b = a.clone();
        let sw = crate::effects::Switches::take(&mut b).unwrap();
        assert!(sw.layer_ef1 && sw.stack_add);
        assert!(!sw.conditions_continuous && sw.addiction_odds);
        assert!(!sw.addspell_ability && sw.addiction_fit.is_none() && !sw.stack_other_source);
        // Without the rads and odds roles their switches stay off.
        let mut a = vec!["--player-base".to_string(), "PlayerBase".into()];
        for r in crate::avstore::Role::ALL {
            a.extend([
                "--actor-value-role".to_string(),
                r.word().into(),
                "test.esm:00000A01".into(),
            ]);
        }
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        let off: Vec<&str> = m.off.iter().map(|o| o.flag).collect();
        assert!(off.contains(&"--effect-rads-cut-health"), "{off:?}");
        assert!(off.contains(&"--effect-addiction-odds"), "{off:?}");
        assert!(!a.iter().any(|x| x == "--effect-addiction-odds"));
        assert!(a.iter().any(|x| x == "--effect-layer-ef1"));
    }

    #[test]
    fn pk1s_perk_switches_are_on_with_the_callers_roles_and_their_untested_parts_held() {
        let mut a = locals();
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        for f in [
            "--perks",
            "--perk-requirements",
            "--perk-abilities",
            "--perk-ability-archetype-34",
            "--perk-run-actors",
            "--perk-fn-set",
            "--perk-fn-multiply",
            "--perk-fn-multiply-av-mult",
            "--perk-entry-order-descending",
            "--perk-damage-dealt",
            "--perk-damage-taken-pre",
            "--perk-xp-gain-not-direct",
            "--cond-fn-277",
        ] {
            assert!(a.iter().any(|x| x == f), "{f} not on");
        }
        for r in rules::MEASURED_PK1 {
            assert!(m.rules_on.iter().any(|(_, x)| *x == r), "{r} not on");
        }
        assert!(m.held.holds(rules::PERK_ORDER_OUTSIDE_PK1));
        assert!(m.held.holds(rules::PERK_DAMAGE_OUTSIDE_PK1));
        // The perk switches parse as the run reads them: the pending and
        // refuted readings stay off.
        let mut b = a.clone();
        let sw = crate::perks::Switches::take(&mut b).unwrap();
        assert!(sw.on && sw.order_descending && sw.damage_taken_pre && sw.xp_not_direct);
        assert!(!sw.order_priority && !sw.damage_taken && !sw.xp_gain);
        assert!(!sw.entry_rank && !sw.tab_owner && !sw.effect_magnitude && !sw.effect_duration);
        assert_eq!(
            sw.functions.iter().copied().collect::<Vec<u8>>(),
            vec![1, 3, 13]
        );
        assert_eq!(sw.points.len(), 3);
        // Without the caller's roles the model stays off, with its
        // dependants, and the reason names the roles.
        let mut a: Vec<String> = locals().chunks(1).map(|x| x[0].clone()).collect();
        while let Some(i) = a.iter().position(|x| x == "--perk-entry-point") {
            a.drain(i..i + 3);
        }
        a.push(FLAG.into());
        let m = Measured::expand(&mut a).unwrap().unwrap();
        let off: Vec<&Off> = m.off.iter().collect();
        assert!(off
            .iter()
            .any(|o| o.flag == "--perks" && o.why.contains("perk_entry_point_roles_caller_v1")));
        assert!(off.iter().any(|o| o.flag == "--perk-damage-taken-pre"));
        assert!(!a.iter().any(|x| x == "--perks"));
        // Function 277 needs no role.
        assert!(a.iter().any(|x| x == "--cond-fn-277"));
        // The caller's own `--perks` and roles beside the preset are kept.
        let mut a = locals();
        a.extend([
            FLAG.to_string(),
            "--perks".into(),
            "--perk-entry-points-unnamed-other".into(),
        ]);
        let m = Measured::expand(&mut a).unwrap().unwrap();
        assert!(!m.added.contains(&"--perks"));
    }
}
