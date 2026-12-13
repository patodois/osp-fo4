//! Names of the pending rules (`spec/hypotheses.tsv`) the interpreter, the
//! recording host and the binding rely on. A run lists the ones it used.

/// Opcodes 1 to 9, 11, 12.
pub const ARITHMETIC: &str = "pex_ops_arithmetic_v1";
/// Opcodes 15 to 19.
pub const COMPARE: &str = "pex_ops_compare_v1";
/// Opcodes 10, 13, 14.
pub const NOT_COPY_CAST: &str = "pex_ops_not_copy_cast_v1";
/// Opcodes 20 to 22.
pub const JUMPS: &str = "pex_conditional_jump_sense_v1";
/// Opcodes 23 to 25.
pub const CALLS: &str = "pex_call_dispatch_v1";
/// Opcode 26.
pub const RETURN: &str = "pex_op_return_v1";
/// Opcode 27.
pub const CONCAT: &str = "pex_op_string_concat_v1";
/// Opcodes 28, 29.
pub const PROPERTIES: &str = "pex_property_get_set_v1";
/// Opcodes 30 to 34, 40, 42, 43, 45, 46.
pub const ARRAYS: &str = "pex_array_ops_v1";
/// Opcodes 36 to 39.
pub const STRUCTS: &str = "pex_struct_ops_v1";
/// Initial values of locals, of variables and members stored as none, and
/// of new array elements.
pub const DEFAULTS: &str = "pex_default_values_v1";
/// Truth of a value tested by a conditional jump, opcode 10 or a cast to
/// Bool.
pub const TRUTH: &str = "pex_truth_of_values_v1";
/// The `::State` identifier and the auto state.
pub const STATE: &str = "pex_state_identifier_v1";
/// Object identity: one handle per record, distinct records distinct.
pub const IDENTITY: &str = "vm_object_identity_v1";
/// The recording host's player handle.
pub const HOST_PLAYER: &str = "vm_host_player_handle_v1";
/// The recording host's timer queue.
pub const TIMERS: &str = "vm_timer_events_v1";
/// Which function an event name runs, with which arguments.
pub const EVENTS: &str = "vm_event_handlers_v1";
/// Scripts of a placed reference: base VMAD, then reference VMAD.
pub const VMAD_SCRIPTS: &str = "vmad_reference_scripts_v1";
/// A VMAD property value sets the property's variable before any event.
pub const VMAD_VALUES: &str = "vmad_property_sets_variable_v1";
/// The viewer hides a reference disabled by a run and shows one enabled.
pub const DISABLE_HIDES: &str = "vm_disable_hides_reference_v1";

/// The data host answers from the data as at the start of a game.
pub const DATA_STATE: &str = "vm_host_data_state_v1";
/// `GetLinkedRef` from XLKR.
pub const LINKED_REF: &str = "vm_host_linked_ref_xlkr_v1";
/// `GetLinkedRefChain`, `CountLinkedRefChain` by following XLKR.
pub const LINKED_REF_CHAIN: &str = "vm_host_linked_ref_chain_v1";
/// `IsDisabled` from the record's initially-disabled flag.
pub const IS_DISABLED: &str = "vm_host_is_disabled_flag_v1";
/// `GetBaseObject` from NAME.
pub const BASE_OBJECT: &str = "vm_host_base_object_name_v1";
/// `GetFormFromFile` through the load order.
pub const FORM_FROM_FILE: &str = "vm_host_form_from_file_v1";
/// `GlobalVariable.GetValue` from FLTV.
pub const GLOBAL_VALUE: &str = "vm_host_global_fltv_v1";
/// `FormList.HasForm`, `GetSize`, `GetAt` from LNAM.
pub const FORM_LIST: &str = "vm_host_formlist_lnam_v1";
/// A record handle is of its record type's engine type.
pub const SIGNATURE_TYPE: &str = "vm_record_signature_type_v1";
/// The scripts of a quest, an alias or a placed reference are attached to
/// its handle when a run first needs them.
pub const ATTACH: &str = "vm_record_scripts_attach_v1";
/// A VMAD object value with an alias index names that alias of the quest.
pub const ALIAS_VALUE: &str = "vmad_alias_value_v1";

/// The QUST record's subrecord order and field layouts (`fo4_plugin::quest`).
pub const QUEST_LAYOUT: &str = "quest_qust_layout_v1";
/// A VMAD stage fragment names a stage of the record and one of its log
/// entries by position.
pub const QUEST_FRAGMENT_ENTRY: &str = "quest_fragment_entry_v1";
/// The fragment script of a quest's VMAD block is one instance on the
/// quest's handle, with the block's property values.
pub const QUEST_FRAGMENT_INSTANCE: &str = "quest_fragment_instance_v1";
/// What setting a stage does: done, current, quest started, fragment.
pub const QUEST_SET_STAGE: &str = "quest_set_stage_v1";
/// Which log entry's fragment runs when a stage is set.
pub const QUEST_LOG_ENTRY: &str = "quest_stage_log_entry_v1";
/// Fragments and quest events run at once, inside the native call that
/// brought them (nested reading).
pub const QUEST_ORDER: &str = "quest_stage_fragment_order_v1";
/// Setting a stage already done.
pub const QUEST_REPEATED_STAGE: &str = "quest_repeated_stage_v1";
/// Starting a quest: running, OnQuestInit, startup stages.
pub const QUEST_START: &str = "quest_start_v1";
/// Stopping a quest: not running, OnQuestShutdown.
pub const QUEST_STOP: &str = "quest_stop_v1";
/// Objectives displayed, completed and failed as set.
pub const QUEST_OBJECTIVES: &str = "quest_objectives_v1";
/// A reference alias holds its forced reference while its quest runs.
pub const QUEST_ALIAS_FORCED: &str = "quest_alias_forced_reference_v1";
/// The quests running at the start of a new game.
pub const QUEST_START_GAME: &str = "quest_start_game_enabled_v1";
/// The stage sweep's state: everything it does not set is undetermined.
pub const QUEST_ISOLATED: &str = "quest_state_isolated_v1";

/// OnStageSet delivered to the quest's scripts after the stage's fragment.
pub const QUEST_ON_STAGE_SET: &str = "quest_on_stage_set_v1";
/// Log entry conditions are evaluated in the state after the stage is set.
pub const QUEST_LOG_ENTRY_STATE: &str = "cond_log_entry_state_v1";

/// The CTDA layout read by `fo4_plugin::condition`.
pub const COND_LAYOUT: &str = "cond_ctda_layout_v1";
/// How a condition list combines: AND of OR groups.
pub const COND_LIST: &str = "cond_list_or_groups_v1";
/// Operator codes 0 to 5 compare the function's value with the comparison
/// value.
pub const COND_OPS: &str = "cond_compare_ops_v1";
/// The global bit: the comparison value is the global's value.
pub const COND_GLOBAL: &str = "cond_use_global_v1";
/// Flag bits 0x02 and 0x08 make parameters name aliases or package data.
pub const COND_FLAGS: &str = "cond_flag_parameters_v1";
/// Function 56: whether the quest of parameter 1 runs.
pub const COND_FN_56: &str = "cond_fn_56_quest_running_v1";
/// Function 58: the current stage of the quest of parameter 1.
pub const COND_FN_58: &str = "cond_fn_58_quest_stage_v1";
/// Function 59: whether stage parameter 2 of the quest of parameter 1 is
/// done.
pub const COND_FN_59: &str = "cond_fn_59_stage_done_v1";
/// Function 74: the value of the global of parameter 1.
pub const COND_FN_74: &str = "cond_fn_74_global_value_v1";

/// Function 576 with selector 0: whether a member of the story event
/// being offered is the record of parameter 2.
pub const COND_FN_576: &str = "cond_fn_576_event_data_v1";

/// The run-on word: 2 the reference word, 5 an alias of the owning quest.
pub const COND_RUN_ON: &str = "cond_run_on_subject_v1";
/// Function 72: whether the base of the subject reference is parameter 1.
pub const COND_FN_72: &str = "cond_fn_72_reference_base_v1";
/// Function 84: how many actors of the base of parameter 1 died.
pub const COND_FN_84: &str = "cond_fn_84_dead_count_v1";
/// Function 248: whether the scene of parameter 1 plays.
pub const COND_FN_248: &str = "cond_fn_248_scene_playing_v1";
/// Function 550: whether action parameter 2 of the scene of parameter 1 is
/// complete.
pub const COND_FN_550: &str = "cond_fn_550_scene_action_complete_v1";
/// Function 629: the value of the quest variable CIS2 names.
pub const COND_FN_629: &str = "cond_fn_629_quest_variable_v1";

/// Remote events: registration and delivery of the events the run raises.
pub const REMOTE_EVENTS: &str = "vm_remote_events_v1";
/// Custom events: registration and delivery.
pub const CUSTOM_EVENTS: &str = "vm_custom_events_v1";
/// When a custom event is delivered relative to the sender (queued).
pub const CUSTOM_EVENT_ORDER: &str = "vm_custom_event_order_v1";

/// The story manager node records' order grammar and fields.
pub const SM_LAYOUT: &str = "sm_node_layout_v1";
/// How an event is offered to its tree of nodes.
pub const SM_TREE_WALK: &str = "sm_tree_walk_v1";
/// What a quest node does when the walk reaches it.
pub const SM_QUEST_START: &str = "sm_quest_node_start_v1";
/// `Keyword.SendStoryEvent` raises the script event.
pub const SM_SCRIPT_EVENT: &str = "sm_script_event_v1";

/// `IsDisabled` of a reference with an enable parent follows its chain.
pub const IS_DISABLED_CHAIN: &str = "vm_host_is_disabled_chain_v1";
/// The enable parent rules the chain answer relies on
/// (`spec/enable-parent.md`).
pub const XESP_FOLLOWS: &str = "xesp_child_follows_parent_v1";
pub const XESP_INITIAL: &str = "xesp_initial_state_chain_v1";
pub const XESP_OPPOSITE: &str = "xesp_flag_bit0_opposite_v1";
pub const XESP_BIT1: &str = "xesp_flag_bit1_not_presence_v1";
pub const XESP_PROPAGATES: &str = "xesp_script_change_propagates_v1";

/// Every rule above.
pub const ALL: [&str; 266] = [
    ARITHMETIC,
    COMPARE,
    NOT_COPY_CAST,
    JUMPS,
    CALLS,
    RETURN,
    CONCAT,
    PROPERTIES,
    ARRAYS,
    STRUCTS,
    DEFAULTS,
    TRUTH,
    STATE,
    IDENTITY,
    HOST_PLAYER,
    TIMERS,
    EVENTS,
    VMAD_SCRIPTS,
    VMAD_VALUES,
    DISABLE_HIDES,
    DATA_STATE,
    LINKED_REF,
    LINKED_REF_CHAIN,
    BASE_OBJECT,
    FORM_FROM_FILE,
    FORM_LIST,
    SIGNATURE_TYPE,
    ATTACH,
    ALIAS_VALUE,
    QUEST_LAYOUT,
    QUEST_FRAGMENT_ENTRY,
    QUEST_FRAGMENT_INSTANCE,
    QUEST_SET_STAGE,
    QUEST_LOG_ENTRY,
    QUEST_ORDER,
    QUEST_REPEATED_STAGE,
    QUEST_START,
    QUEST_STOP,
    QUEST_OBJECTIVES,
    QUEST_ALIAS_FORCED,
    QUEST_START_GAME,
    QUEST_ISOLATED,
    QUEST_ON_STAGE_SET,
    QUEST_LOG_ENTRY_STATE,
    COND_LAYOUT,
    COND_LIST,
    COND_OPS,
    COND_GLOBAL,
    COND_FLAGS,
    COND_FN_56,
    COND_FN_58,
    COND_FN_59,
    COND_FN_74,
    COND_FN_576,
    COND_RUN_ON,
    COND_FN_72,
    COND_FN_84,
    COND_FN_248,
    COND_FN_550,
    COND_FN_629,
    REMOTE_EVENTS,
    CUSTOM_EVENTS,
    CUSTOM_EVENT_ORDER,
    SM_LAYOUT,
    SM_TREE_WALK,
    SM_QUEST_START,
    SM_SCRIPT_EVENT,
    XESP_BIT1,
    FRAGMENT_BLOCKS,
    FRAGMENT_INSTANCE,
    SCEN_LAYOUT,
    SCENE_START,
    SCENE_PHASES,
    SCENE_BEGIN_ON_QUEST_START,
    OWNING_QUEST,
    TIME_SCALE,
    SCENE_CLOCK,
    TIMER_ACTION,
    LINE_AUDIO,
    LINE_CHOICE,
    VOICE_PATH,
    SPEAKER_VOICE_TYPE,
    SHARED_RESPONSE,
    DPDS_SECONDS,
    PLAYER_CHOICE,
    EVENT_ALIASES,
    SETTER_EVENT_ENTRY,
    SETTER_SCAN,
    SETTER_FIELDS,
    SCENE_RECHECK,
    COND_FN_550_CLOCK,
    START_SCENE_ACTION,
    ALIAS_LOCATION_REF,
    EVENT_OPEN,
    NONE_ARRAY_LENGTH,
    NONE_ARRAY_READ,
    NONE_ARRAY_FIND,
    NONE_ARRAY_CHANGE,
    LINE_STAGE_FIELDS,
    WORLD_TRIGGER_BOX,
    WORLD_TRIGGER_SPHERE,
    WORLD_TRIGGER_POINT,
    WORLD_TRIGGER_BODY,
    WORLD_TRIGGER_INSTANT,
    WORLD_TRIGGER_ENABLED,
    WORLD_TRIGGER_ORDER,
    WORLD_DISTANCE_EVENTS,
    WORLD_DISTANCE_ONCE,
    WORLD_LOCATION_NATIVE,
    ALIAS_UNIQUE_ACTOR,
    WORLD_ACTOR_POSITION,
    WORLD_ACTOR_TRIGGER,
    DIALOGUE_PARTIES,
    DIALOGUE_LINE_CHOICE,
    DIALOGUE_LINE_PRIORITY,
    DIALOGUE_GREETING,
    DIALOGUE_HELLO,
    DIALOGUE_LINE_FIELDS,
    PLAYER_NO_RECORD,
    ANIM_EVENTS,
    ANIM_EVENT_CASE,
    ANIM_GRAPH,
    ANIM_GRAPH_KEYS,
    PACKAGE_DESTINATION,
    WORLD_MOVETO_TARGET,
    WORLD_LOAD_ENTERS,
    WORLD_LOAD_ARRIVES,
    WORLD_LOAD_GRID,
    COND_FN_131,
    SCENE_CONDITIONS_END,
    ALIAS_LOCATION_DISTINCT,
    ALIAS_LOCATION_PLACED,
    COND_FN_1_TRACK,
    COND_PLAYER_WORD,
    EVENT_ACTIVATE_ACTOR,
    SIT_EVENTS,
    SIT_ACTIVATE,
    SIT_IN_USE,
    MENU_EVENTS,
    PLAYER_BASE_OBJECT,
    KEYWORD_RECORDS,
    KEYWORD_RUNTIME,
    COLLECTION_LOCATION,
    SCENE_ACTION_SKIPPED_START,
    SCENE_RECHECK_VARIABLE,
    SETTER_OUTER_CALL,
    SIT_ACTIVATE_EVENTS,
    SIT_ACTIVATE_GET_UP,
    FURNITURE_GRAPH_EVENTS,
    SIT_STATE,
    ANIM_GRAPH_START_SETTLED,
    TEXT_EQUAL_IGNORE_CASE,
    ANIM_SEQUENCE_CASE,
    ANIM_GRAPH_CALLER_EVENT,
    WORLD_LOAD_DOOR,
    LINE_FRAGMENTS,
    LINE_START_SCENE,
    COND_FN_70_PLAYER_SEX,
    INFO_GROUPS,
    ALIAS_LOCATION_SHARED,
    HIT_EVENTS,
    HIT_INIT_REGISTRATION,
    COMBAT_STATE_EVENTS,
    DEATH_EVENTS,
    DEAD_STATE,
    COMBAT_STATE_NATIVES,
    AUTO_STATE_INHERITED,
    PROPERTY_IMPLICIT_INSTANCE,
    LOCK_STATE,
    WALK_NAVMESH_SURFACE,
    WALK_DOOR_BOUNDS_BLOCK,
    WALK_DOOR_LOCK_RECORD_CLOSED,
    NPC_RESPONSE_CHOICE,
    NO_LINE_HOLDS_ENDS,
    LOCK_STATE_EVENT,
    GLOBAL_VALUE_UNDETERMINED,
    TERMINAL_FRAGMENT,
    LOCK_STATE_EVENT_SCRIPT,
    ITEM_ADDED_EVENT,
    INVENTORY_FILTER_INIT,
    ITEM_ADDED_COUNT,
    ALIAS_CREATED_REFERENCE,
    ALIAS_EXTERNAL_LIVE,
    ALIAS_MATCH_CONDITIONS,
    ALIAS_MATCH_ORDER,
    ALIAS_ALLOW_DISABLED,
    COND_FN_561,
    COND_FN_562,
    LINE_SCRIPT_EVENTS,
    SIT_ENDED_BY_TRACK,
    QUEST_PARTIAL_PREVIOUS,
    QUEST_STAGE_ABSENT_OPEN,
    CONTAINER_CHANGED_EVENT,
    LOCATION_CHANGE_EVENT,
    LOCATION_IS_CHILD_PARENT,
    TIMER_BUDGET_PER_TIMER,
    ACTION_AFTER_OFFSET,
    ACTOR_MOVE_AFTER,
    DIALOGUE_HELLO_OWED,
    PACKAGE_MOVE_AFTER_STOP,
    SIT_ACTIVATE_EVENTS_DELIVERED,
    SIT_EVENTS_ENDED_BY_TRACK,
    SIT_EVENTS_ENDED_BY_OTHER_ACTIVATION,
    AV_BASE_RECORDS,
    AV_BASE_AVIF_DEFAULT,
    AV_LEVEL_RECORD,
    AV_LEVEL_RELATIVE,
    AV_NPC_ATTRIBUTES_PLUS_FOUR,
    AV_DERIVED_OUTSIDE_E1,
    AV_NATIVES,
    COND_FN_14,
    COND_FN_80,
    AV_SET_BY_CALLER,
    INVENTORY_START,
    INVENTORY_OUTFIT,
    INVENTORY_LEVELED,
    INVENTORY_DRAW_SEEDED,
    INVENTORY_NATIVES,
    INVENTORY_EQUIP,
    INVENTORY_EVENTS,
    INVENTORY_WEIGHT,
    INVENTORY_SET_BY_CALLER,
    INVENTORY_EQUIP_SETTLE,
    INVENTORY_UNOPENED_COUNTS,
    COND_FN_47,
    QUEST_CURRENT_HIGHEST,
    COND_SCENE_SUBJECT_PLAYER,
    CAST_NOT_OF_TYPE_NONE,
    ACTIVATION_BLOCKED_STATE,
    COLLECTION_UNFILLED_EMPTY,
    COND_FN_45_DETECTION,
    COND_FN_67_CELL,
    DAMAGE_HIT_HEALTH,
    DAMAGE_PHYSICAL_OUTSIDE,
    DAMAGE_REDUCTION_BOUNDS,
    DAMAGE_TYPED_FORMULA,
    DAMAGE_ARMOUR_SUM,
    DAMAGE_DEATH_AT_ZERO,
    DAMAGE_ALIVE_AT_START,
    DAMAGE_MODEL_EVENTS,
    DAMAGE_PLAYER_SHOT_FACTOR_TWO,
    DAMAGE_RADIATION_RADS,
    DAMAGE_DEATH_BY_HIT,
    EFFECT_LAYER_DAMAGE,
    EFFECT_LAYER_MODIFIER,
    EFFECT_ORDER_RECORD,
    EFFECT_START_EFFECTS,
    EFFECT_OTHER_ACTORS,
    EFFECT_STACK_OTHER_SOURCE,
    EFFECT_ADDSPELL_ABILITY,
    EFFECT_ADDICTION_ODDS_FIT,
    INVENTORY_WEAPON_AMMO_TWO_DRAWS,
    INVENTORY_WEAPON_AMMO_ACTOR_OWN,
    INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED,
    INVENTORY_MAX_COUNT_FIRST_FORMS,
    COND_FN_391_FIRST_PERSON,
    PERK_FN_ADD,
    PERK_FN_ADD_AV_MULT,
    PERK_FN_SET_AV_MULT,
    PERK_FN_MULTIPLY_ONE_PLUS_AV_MULT,
    PERK_ENTRY_RANK,
    PERK_TAB_OWNER,
    PERK_EFFECT_MAGNITUDE,
    PERK_EFFECT_DURATION,
    PERK_ORDER_OUTSIDE_PK1,
    PERK_DAMAGE_OUTSIDE_PK1,
];

/// The rules of E1 and AV1 (`supported`: measured in the running game and
/// published by the measuring repository, results/e1-windows-2026-12-05.json
/// at commit 99a1348 and results/av1-windows-2026-12-05.json at commit
/// a156b5d), of IT1, E2, C1, AL1, DM1, AM1 and EF1 (`MEASURED_IT1`,
/// `MEASURED_E2`, `MEASURED_C1`, `MEASURED_AL1`, `MEASURED_DM1`,
/// `MEASURED_AM1`, `MEASURED_EF1`) and of PK1 (`MEASURED_PK1`), kept apart
/// from [`ALL`], whose rules are pending, and the floor of relative levels
/// CF1 confirmed (`MEASURED_CF1`). Two of them are `observed`, not
/// `supported`: seen in the running game, their model written after the
/// data, awaiting a confirmation run (`crate::preset` holds them); CF1, the
/// first such run, confirmed five of the twelve first marked so, CF2 two
/// more and CF4 two more (DM1's dead-at-start flag, EF1's addiction odds).
/// CF2 refuted IT1's sums of a container never opened
/// (`inventory_unopened_container_sums_it1_v1`), which left this list.
/// CF7 confirmed eight of the interpreter's own pending rules (`MEASURED_CF7`),
/// CF8 one more (`MEASURED_CF8`) and CF9 three (`MEASURED_CF9`).
pub const MEASURED: [&str; 95] = [
    AV_PLAYER_HEALTH_E1,
    AV_PLAYER_ACTION_POINTS_E1,
    AV_PLAYER_CARRY_WEIGHT_E1,
    AV_XP_LEVEL_CURVE,
    AV_REWARD_XP,
    AV_VALUE_LAYERS,
    AV_LEVEL_RELATIVE_ZERO,
    INVENTORY_ENTRY_CHANCE,
    INVENTORY_LIST_GLOBAL,
    INVENTORY_MAX_COUNT_FIRST,
    INVENTORY_FIELDS_NO_EFFECT,
    INVENTORY_TEMPLATE_OWN,
    INVENTORY_OVER_ENCUMBERED,
    DAMAGE_PHYSICAL_E2,
    COND_FN_46_RUN_DEAD,
    COND_FN_70_BASE_SEX,
    COND_FN_71_FACTION_BASE,
    COND_FN_73_FACTION_RANK,
    COND_FN_74_RUN_VALUE,
    COND_FN_448_PERK_BASE,
    COND_FN_560_KEYWORD_RECORDS,
    FACTION_RANK_NATIVE,
    BASE_SEX_NATIVE,
    PERK_ACTOR_BASE_LIST,
    PERK_BASE_LIST,
    FACTION_BASE_LIST,
    PLACE_CURRENT_C1,
    LOCATION_PARENTS_C1,
    FACTION_RANK_NOT_MEMBER_C1,
    KEYWORD_BASE_FORM_C1,
    INVENTORY_TEMPLATE_INVENTORY_OWN_C1,
    ALIAS_LOADED_AREA_AL1,
    ALIAS_CLOSEST_AL1,
    COLLECTION_SEARCH_ORDER_AL1,
    QUEST_START_EVENT_REFUSED_AL1,
    GLOBAL_CONSTANT_REFUSED_AL1,
    DAMAGE_MELEE_WEAPON_DM1,
    DAMAGE_PHYSICAL_FORMULA_DM1,
    DAMAGE_ARMOUR_RATING_DM1,
    DAMAGE_DEATH_AT_ZERO_DM1,
    DAMAGE_KILL_DM1,
    DAMAGE_DEAD_AT_START_FLAG_DM1,
    DAMAGE_DEATH_EVENTS_DM1,
    DAMAGE_TYPED_ENERGY_DM1,
    AV_NPC_ACTION_POINTS_DM1,
    AV_NPC_CARRY_WEIGHT_DM1,
    INVENTORY_WEAPON_AMMO_LIST_AM1,
    INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1,
    INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1,
    INVENTORY_MAX_COUNT_FIRST_GAVE_AM1,
    EFFECT_MODEL,
    EFFECT_DURATION_REAL,
    EFFECT_RECOVER_MODIFIER,
    EFFECT_RATE,
    EFFECT_INSTANT,
    EFFECT_LAYER_DAMAGE_EF1,
    EFFECT_LAYER_RADS_EF1,
    EFFECT_SIGN_HEALTH_EF1,
    EFFECT_SIGN_DETRIMENTAL,
    EFFECT_STACK_ADD,
    EFFECT_CONDITIONS_CONTINUOUS_EF1,
    EFFECT_RADS_CUT,
    EFFECT_NATIVES,
    EFFECT_ADDSPELL_NONE_EF1,
    EFFECT_ADDICTION_ODDS_EF1,
    EFFECT_START_SPELL_LISTS,
    COND_FN_214_MAGIC_EFFECT,
    COND_FN_264_SPELL,
    PERK_MODEL,
    PERK_POINTS_CALLER,
    PERK_FN_SET,
    PERK_FN_MULTIPLY,
    PERK_FN_MULTIPLY_AV_MULT,
    PERK_ABILITIES,
    PERK_ABILITY_ARCHETYPE_34,
    PERK_RUN_ACTORS,
    PERK_REQUIREMENTS,
    PERK_DAMAGE_DEALT,
    COND_FN_277_BASE_ACTOR_VALUE,
    PERK_XP_GAIN_NOT_DIRECT_PK1,
    PERK_ENTRY_ORDER_DESCENDING_PK1,
    PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1,
    AV_LEVEL_RELATIVE_FLOOR,
    IS_DISABLED,
    GLOBAL_VALUE,
    IS_DISABLED_CHAIN,
    XESP_FOLLOWS,
    XESP_INITIAL,
    XESP_OPPOSITE,
    WORLD_PLACED_POSITION,
    WORLD_POSITION_NATIVES,
    WORLD_CELL_NATIVES,
    XESP_CHILD_FLAG_IGNORED,
    XESP_PROPAGATES,
    GLOBAL_RUNTIME_VALUE,
];

/// The rules of [`MEASURED`] that PK1 measured
/// (results/pk1-windows-2026-12-06.json of the measuring repository at
/// commit fbf06f0), each within the cases it covered (`spec/hypotheses.tsv`
/// names them): eleven it confirmed and the three readings that replace
/// the ones it corrected.
pub const MEASURED_PK1: [&str; 14] = [
    PERK_MODEL,
    PERK_POINTS_CALLER,
    PERK_FN_SET,
    PERK_FN_MULTIPLY,
    PERK_FN_MULTIPLY_AV_MULT,
    PERK_ABILITIES,
    PERK_ABILITY_ARCHETYPE_34,
    PERK_RUN_ACTORS,
    PERK_REQUIREMENTS,
    PERK_DAMAGE_DEALT,
    COND_FN_277_BASE_ACTOR_VALUE,
    PERK_XP_GAIN_NOT_DIRECT_PK1,
    PERK_ENTRY_ORDER_DESCENDING_PK1,
    PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1,
];

/// The rules of [`MEASURED`] that EF1 measured
/// (results/ef1-windows-2026-12-06.json of the measuring repository at
/// commit 2d63ed2; the sign on an attribute from its part C at b96c237), each within the cases it covered (`spec/hypotheses.tsv`
/// names them).
pub const MEASURED_EF1: [&str; 18] = [
    EFFECT_MODEL,
    EFFECT_DURATION_REAL,
    EFFECT_RECOVER_MODIFIER,
    EFFECT_RATE,
    EFFECT_INSTANT,
    EFFECT_LAYER_DAMAGE_EF1,
    EFFECT_LAYER_RADS_EF1,
    EFFECT_SIGN_HEALTH_EF1,
    EFFECT_SIGN_DETRIMENTAL,
    EFFECT_STACK_ADD,
    EFFECT_CONDITIONS_CONTINUOUS_EF1,
    EFFECT_RADS_CUT,
    EFFECT_NATIVES,
    EFFECT_ADDSPELL_NONE_EF1,
    EFFECT_ADDICTION_ODDS_EF1,
    EFFECT_START_SPELL_LISTS,
    COND_FN_214_MAGIC_EFFECT,
    COND_FN_264_SPELL,
];

/// The rules of [`MEASURED`] that AM1 measured
/// (results/am1-windows-2026-12-06.json of the measuring repository at
/// commit f7e6b98), each within the cases it covered (`spec/hypotheses.tsv`
/// names them).
pub const MEASURED_AM1: [&str; 4] = [
    INVENTORY_WEAPON_AMMO_LIST_AM1,
    INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1,
    INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1,
    INVENTORY_MAX_COUNT_FIRST_GAVE_AM1,
];

/// The rules of [`MEASURED`] that DM1 measured
/// (results/dm1-windows-2026-12-06.json of the measuring repository at
/// commit 5f2c8f7), each within the cases it covered (`spec/hypotheses.tsv`
/// names them).
pub const MEASURED_DM1: [&str; 10] = [
    DAMAGE_MELEE_WEAPON_DM1,
    DAMAGE_PHYSICAL_FORMULA_DM1,
    DAMAGE_ARMOUR_RATING_DM1,
    DAMAGE_DEATH_AT_ZERO_DM1,
    DAMAGE_KILL_DM1,
    DAMAGE_DEAD_AT_START_FLAG_DM1,
    DAMAGE_DEATH_EVENTS_DM1,
    DAMAGE_TYPED_ENERGY_DM1,
    AV_NPC_ACTION_POINTS_DM1,
    AV_NPC_CARRY_WEIGHT_DM1,
];

/// The rules of [`MEASURED`] that AL1 measured (results/al1-windows-2026-12-05.json
/// of the measuring repository at commit 030c4b7), each within the cases
/// it covered (`spec/hypotheses.tsv` names them).
pub const MEASURED_AL1: [&str; 5] = [
    ALIAS_LOADED_AREA_AL1,
    ALIAS_CLOSEST_AL1,
    COLLECTION_SEARCH_ORDER_AL1,
    QUEST_START_EVENT_REFUSED_AL1,
    GLOBAL_CONSTANT_REFUSED_AL1,
];

/// The rules of [`MEASURED`] that E2 measured (results/e2-windows-2026-12-05.json
/// of the measuring repository at commit 35c6a70).
pub const MEASURED_E2: [&str; 1] = [DAMAGE_PHYSICAL_E2];

/// The rules of [`MEASURED`] that IT1 measured (results/it1-windows-2026-12-05.json
/// of the measuring repository at commit 073b9cd), less the sums of a
/// container never opened, which CF2 refuted.
pub const MEASURED_IT1: [&str; 6] = [
    INVENTORY_ENTRY_CHANCE,
    INVENTORY_LIST_GLOBAL,
    INVENTORY_MAX_COUNT_FIRST,
    INVENTORY_FIELDS_NO_EFFECT,
    INVENTORY_TEMPLATE_OWN,
    INVENTORY_OVER_ENCUMBERED,
];

/// The rules of [`MEASURED`] that C1 measured (results/c1-windows-2026-12-05.json
/// of the measuring repository at commit 19f361a): the condition functions
/// and natives it confirmed, and the readings it corrected or added, each
/// within the cases it covered (`spec/hypotheses.tsv` names them).
pub const MEASURED_C1: [&str; 17] = [
    COND_FN_46_RUN_DEAD,
    COND_FN_70_BASE_SEX,
    COND_FN_71_FACTION_BASE,
    COND_FN_73_FACTION_RANK,
    COND_FN_74_RUN_VALUE,
    COND_FN_448_PERK_BASE,
    COND_FN_560_KEYWORD_RECORDS,
    FACTION_RANK_NATIVE,
    BASE_SEX_NATIVE,
    PERK_ACTOR_BASE_LIST,
    PERK_BASE_LIST,
    FACTION_BASE_LIST,
    PLACE_CURRENT_C1,
    LOCATION_PARENTS_C1,
    FACTION_RANK_NOT_MEMBER_C1,
    KEYWORD_BASE_FORM_C1,
    INVENTORY_TEMPLATE_INVENTORY_OWN_C1,
];

/// The rules of [`MEASURED`] that CF1 measured first
/// (results/cf1-windows-2026-12-12.json of the measuring repository at
/// commit 263d65e, predictions fixed before the run). CF1 also confirmed
/// rules of C1, AV1 and DM1, which stay in their lists.
pub const MEASURED_CF1: [&str; 1] = [AV_LEVEL_RELATIVE_FLOOR];

/// The rules of [`MEASURED`] that CF7 confirmed
/// (results/cf7-windows-2026-12-13.json of the measuring repository at
/// commit 4b2b854, predictions fixed before the run), each within the cases
/// it read (`spec/hypotheses.tsv` names them): the initial-disabled flag,
/// the enable-parent chain at the start, a global's stored value and a
/// placed reference's stored position. Its own-flag reading read no child
/// that carries the flag; CF9 read it (`MEASURED_CF9`).
pub const MEASURED_CF7: [&str; 8] = [
    IS_DISABLED,
    GLOBAL_VALUE,
    IS_DISABLED_CHAIN,
    XESP_FOLLOWS,
    XESP_INITIAL,
    XESP_OPPOSITE,
    WORLD_PLACED_POSITION,
    WORLD_POSITION_NATIVES,
];

/// The rule of [`MEASURED`] that CF8 confirmed
/// (results/cf8-windows-2026-12-13.json of the measuring repository at
/// commit a8b97aa, predictions fixed before the run): GetParentCell of the
/// player at exterior cell borders, by the 4,096-unit grid square. Its
/// other natives (GetWorldSpace, Cell.IsInterior) were not read.
pub const MEASURED_CF8: [&str; 1] = [WORLD_CELL_NATIVES];

/// The rules of [`MEASURED`] that CF9 confirmed
/// (results/cf9-windows-2026-12-13.json of the measuring repository at
/// commit c3f0f1c, predictions fixed before the run), each within the cases
/// it read (`spec/hypotheses.tsv` names them): a child's own flag against a
/// chain that starts enabled, children after a console toggle of their
/// parent, and a global set through the script interface.
/// `ALIAS_LOCATION_REF` stays pending (one alias of 38 read empty).
pub const MEASURED_CF9: [&str; 3] = [
    XESP_CHILD_FLAG_IGNORED,
    XESP_PROPAGATES,
    GLOBAL_RUNTIME_VALUE,
];

/// The rules of [`MEASURED`] that AV1 measured.
pub const MEASURED_AV1: [&str; 4] = [
    AV_XP_LEVEL_CURVE,
    AV_REWARD_XP,
    AV_VALUE_LAYERS,
    AV_LEVEL_RELATIVE_ZERO,
];

/// The rule an opcode's meaning rests on; `None` for an opcode without a
/// candidate meaning (the run stops on it).
pub fn of_opcode(op: u8) -> Option<&'static str> {
    Some(match op {
        1..=9 | 11 | 12 => ARITHMETIC,
        10 | 13 | 14 => NOT_COPY_CAST,
        15..=19 => COMPARE,
        20..=22 => JUMPS,
        23..=25 => CALLS,
        26 => RETURN,
        27 => CONCAT,
        28 | 29 => PROPERTIES,
        30..=34 | 40 | 42 | 43 | 45 | 46 => ARRAYS,
        36..=39 => STRUCTS,
        _ => return None,
    })
}

/// The VMAD fragment blocks of INFO, PACK, SCEN and PERK and the slot
/// each fragment attaches to.
pub const FRAGMENT_BLOCKS: &str = "vmad_fragment_blocks_v1";
/// A fragment block's script instance on its record's handle, with the
/// block's property values.
pub const FRAGMENT_INSTANCE: &str = "vmad_fragment_instance_v1";
/// The SCEN record layout.
pub const SCEN_LAYOUT: &str = "scen_record_layout_v1";
/// `Scene.Start`, `ForceStart`, `Stop`, `IsPlaying` on the run's state.
pub const SCENE_START: &str = "scene_start_v1";
/// Phases offered in order, entered and completed where the data decides.
pub const SCENE_PHASES: &str = "scene_phase_progression_v1";
/// FNAM bit 0x1: the scene starts when its quest starts.
pub const SCENE_BEGIN_ON_QUEST_START: &str = "scene_begin_on_quest_start_v1";
/// `Scene.GetOwningQuest` from PNAM, `TopicInfo.GetOwningQuest` from the
/// group that holds the INFO.
pub const OWNING_QUEST: &str = "vm_host_owning_quest_v1";
/// A game-time timer due after its hours times 3600 over the time-scale
/// global, against real-time timers.
pub const TIME_SCALE: &str = "vm_timer_time_scale_v1";
/// The scene clock: actions start with their start phase, hold the phases
/// they span until they complete, and complete when the caller advances
/// the real-time clock past their due time.
pub const SCENE_CLOCK: &str = "scene_clock_v1";
/// A timer action (kind 2) lasts the seconds its SNAM after the end phase
/// holds.
pub const TIMER_ACTION: &str = "scen_timer_action_seconds_v1";
/// A dialogue action (kind 0) completes after the duration of its line's
/// audio.
pub const LINE_AUDIO: &str = "scene_dialogue_line_audio_v1";
/// The line a topic plays: the first in stored order whose conditions hold.
pub const LINE_CHOICE: &str = "scene_dialogue_line_choice_v1";
/// The voice file path of a response.
pub const VOICE_PATH: &str = "voice_path_convention_v1";
/// The speaker's voice type from the alias, its forced reference or its
/// unique actor.
pub const SPEAKER_VOICE_TYPE: &str = "voice_speaker_voice_type_v1";
/// A line without responses plays those of the line its DNAM names.
pub const SHARED_RESPONSE: &str = "info_shared_response_v1";
/// The seconds a WMA-family voice file declares: its last `dpds` word over
/// 2 x channels x rate (read by the caller with `fo4_audio`).
pub const DPDS_SECONDS: &str = "audio_xwma_dpds_seconds_v1";
/// Player dialogue under a chosen choice: the player's topic and the
/// answer topic it pairs with, played one after the other.
pub const PLAYER_CHOICE: &str = "scene_player_dialogue_choice_v1";

/// An event of a placed reference also runs on the scripts of every quest
/// alias holding it, after the reference's own scripts.
pub const EVENT_ALIASES: &str = "vm_event_alias_scripts_v1";
/// The stage-setter table: an engine event runs the script function of its
/// name, and calls on `self` and parent calls carry it to the functions
/// they call.
pub const SETTER_EVENT_ENTRY: &str = "setter_event_entry_v1";
/// The stage-setter table: a call's quest and stage resolved through the
/// attachment's VMAD values, struct members, array elements and the calls
/// of functions passing a parameter on.
pub const SETTER_SCAN: &str = "setter_static_scan_v1";
/// The INFO field TIQS and the SCEN and phase field SCQS set a stage of
/// the owning quest.
pub const SETTER_FIELDS: &str = "record_set_stage_fields_v1";

/// A scene stopped on its phase's conditions offers the phase again when
/// the run's quest state changes.
pub const SCENE_RECHECK: &str = "scene_condition_recheck_v1";

/// Function 550 answered from the actions the scene clock completed.
pub const COND_FN_550_CLOCK: &str = "cond_fn_550_clock_actions_v1";

/// A start-scene action (kind 4) starts the scene its LCEP names.
pub const START_SCENE_ACTION: &str = "scene_start_scene_action_v1";

/// A reference alias filled from a forced location's special reference of
/// its location ref type.
pub const ALIAS_LOCATION_REF: &str = "quest_alias_location_ref_v1";

/// A placed reference opening runs OnOpen with the opener on its scripts.
pub const EVENT_OPEN: &str = "vm_event_open_v1";

/// Opcode 31 on a none array stores 0.
pub const NONE_ARRAY_LENGTH: &str = "pex_array_none_length_v1";
/// Opcode 32 on a none array stores the default of the element type and
/// the run goes on.
pub const NONE_ARRAY_READ: &str = "pex_array_none_read_v1";
/// Opcodes 34 and 40 on a none array store -1.
pub const NONE_ARRAY_FIND: &str = "pex_array_none_find_v1";
/// Opcodes 33, 42, 43, 45 and 46 on a none array change nothing and the
/// run goes on.
pub const NONE_ARRAY_CHANGE: &str = "pex_array_none_change_v1";

/// A dialogue action the scene clock times sets the TIQS stages of the
/// line it plays when the records leave one line of its topic.
pub const LINE_STAGE_FIELDS: &str = "scene_line_stage_fields_v1";

/// The registry the rules are checked against.
pub const REGISTRY: &str = include_str!("../../../spec/hypotheses.tsv");

/// Status column of a rule in the registry.
pub fn status(name: &str) -> Option<&'static str> {
    REGISTRY.lines().find_map(|row| {
        let mut c = row.split('\t');
        (c.next() == Some(name)).then(|| c.nth(4)).flatten()
    })
}

/// An activator reference's `XPRM` of kind 1 is a box: half extents the
/// three bound words times the reference's scale, centred on the
/// reference, along its rotated axes (`crate::track`).
pub const WORLD_TRIGGER_BOX: &str = "world_trigger_box_v1";
/// An activator reference's `XPRM` of kind 2 is a sphere of radius the
/// first bound word times the scale, centred on the reference.
pub const WORLD_TRIGGER_SPHERE: &str = "world_trigger_sphere_v1";
/// A trigger holds the player while the player's reference point lies in
/// its closed volume; an instant's touch raises nothing.
pub const WORLD_TRIGGER_POINT: &str = "world_trigger_point_v1";
/// A trigger holds the player while a vertical segment from the
/// player's reference point up a caller-given height meets its closed
/// volume (the alternative to `WORLD_TRIGGER_POINT`).
pub const WORLD_TRIGGER_BODY: &str = "world_trigger_body_v1";
/// Trigger enter and leave are raised at the second the hold changes on
/// the real-time clock, before what is due later.
pub const WORLD_TRIGGER_INSTANT: &str = "world_trigger_instant_v1";
/// A disabled trigger holds no one; enabling or disabling it with the
/// player inside raises enter or leave.
pub const WORLD_TRIGGER_ENABLED: &str = "world_trigger_enabled_v1";
/// Several trigger events at one instant: leaves first, then enters,
/// each in reference key order.
pub const WORLD_TRIGGER_ORDER: &str = "world_trigger_order_v1";
/// Distance registrations raise their event on the registering instance
/// at the first second the condition holds.
pub const WORLD_DISTANCE_EVENTS: &str = "world_distance_events_v1";
/// A distance registration ends when its event is raised.
pub const WORLD_DISTANCE_ONCE: &str = "world_distance_once_v1";
/// A placed reference other than an actor stands at its stored position
/// until a native of the run may have moved it.
pub const WORLD_PLACED_POSITION: &str = "world_placed_position_v1";
/// Position, distance and facing natives answered from the positions.
pub const WORLD_POSITION_NATIVES: &str = "world_position_natives_v1";
/// Parent cell, worldspace and interior natives answered from the
/// position's space and the exterior grid.
pub const WORLD_CELL_NATIVES: &str = "world_cell_natives_v1";
/// The current location is the parent cell's XLCN.
pub const WORLD_LOCATION_NATIVE: &str = "world_location_native_v1";

/// A reference alias filled by a unique actor (ALUA) holds the one placed
/// actor (ACHR) of that base in the loaded plugins; none or several leave
/// it without a reference (`crate::quest::UniqueActors`).
pub const ALIAS_UNIQUE_ACTOR: &str = "quest_alias_unique_actor_ref_v1";
/// A placed actor stands at its stored (`DATA`) position until a native
/// of the run may have moved it or a caller's assumption moves it.
pub const WORLD_ACTOR_POSITION: &str = "world_actor_placed_position_v1";
/// An actor whose position changes (a caller's assumed move) enters and
/// leaves trigger volumes as the player does, the actor the event's
/// action reference.
pub const WORLD_ACTOR_TRIGGER: &str = "world_actor_trigger_v1";
/// A dialogue line's conditions run on the speaker (run-on 0) and the one
/// spoken to (run-on 1); a conversation's lines are tried with either
/// party speaking (`crate::talk`).
pub const DIALOGUE_PARTIES: &str = "dialogue_conversation_parties_v1";
/// A line outside a scene is one line of a topic of the subtype owned by
/// a running quest: known only when exactly one holds and no other is
/// undetermined.
pub const DIALOGUE_LINE_CHOICE: &str = "dialogue_outside_line_choice_v1";
/// The alternative choice: lines ordered by their quest's priority, the
/// topic's priority and stored order; the first that holds plays when
/// every line before it is false.
pub const DIALOGUE_LINE_PRIORITY: &str = "dialogue_line_priority_v1";
/// When the player starts a conversation with an actor, a line of a
/// greeting topic (SNAM `GREE`) plays.
pub const DIALOGUE_GREETING: &str = "dialogue_greeting_on_talk_v1";
/// When the player comes within the hello distance of an enabled placed
/// actor, a line of a hello topic (SNAM `HELO`) plays.
pub const DIALOGUE_HELLO: &str = "dialogue_hello_proximity_v1";
/// A line outside a scene sets its TIQS stages as it begins and ends.
pub const DIALOGUE_LINE_FIELDS: &str = "dialogue_line_stage_fields_v1";
/// The player's handle is not the handle of any record of the loaded
/// plugins (no record is the player's reference).
pub const PLAYER_NO_RECORD: &str = "vm_player_no_record_v1";
/// A placed record below the root of its enable parent chain that
/// carries its own flag 0x800 takes its parent's state as the other links
/// do: the flag carries no state of its own.
pub const XESP_CHILD_FLAG_IGNORED: &str = "xesp_child_own_flag_ignored_v1";

/// `RegisterForAnimationEvent` keeps (instance, sender, name) until
/// `UnregisterForAnimationEvent`; an animation event of the sender the run
/// raises runs `OnAnimationEvent(sender, name)` on every instance
/// registered for that name, in registration order (`crate::anim`).
pub const ANIM_EVENTS: &str = "vm_anim_event_registration_v1";
/// Animation event names compare ignoring ASCII case, in registrations
/// and in a graph's event table; the handler receives the name as the
/// registration stored it.
pub const ANIM_EVENT_CASE: &str = "anim_event_name_case_v1";
/// A placed reference runs the behaviour graph its base model names
/// (`fo4_scene::anim_graph`), from the root machine's start state;
/// `PlayAnimation(event)` takes the current state's transition of that
/// event, else a wildcard one, entering the target state at once.
pub const ANIM_GRAPH: &str = "anim_graph_model_transition_v1";
/// A state whose generator is a Gamebryo sequence generator plays the
/// model's controller sequence of that name from its start: each text key
/// naming an event of the graph is raised at the entry plus its time over
/// the frequency, as an animation event of the reference and as an event
/// of its graph; leaving the state drops the keys not yet raised.
pub const ANIM_GRAPH_KEYS: &str = "anim_graph_sequence_keys_v1";
/// A scene package action whose package names exactly one placed
/// reference as a Location input puts the action's actor at that
/// reference's stored position a caller's number of seconds after the
/// action starts (no path, no speed).
pub const PACKAGE_DESTINATION: &str = "pack_location_destination_v1";

/// `ObjectReference.MoveTo(target, 0, 0, 0, ...)` puts the reference at
/// the target's position, in the target's space, at once.
pub const WORLD_MOVETO_TARGET: &str = "world_moveto_target_v1";
/// A reference that comes into the interior cell the player is in (moved
/// there by a native, or enabled there) loads its 3D at once: `OnLoad`.
pub const WORLD_LOAD_ENTERS: &str = "world_load_reference_enters_v1";
/// When the player reaches an interior cell (the track's point in a new
/// space), every enabled reference standing in it loads at that second.
pub const WORLD_LOAD_ARRIVES: &str = "world_load_player_arrives_v1";
/// In a worldspace, a reference within N grid squares of the player's
/// square loads when it comes into that range.
pub const WORLD_LOAD_GRID: &str = "world_load_exterior_grid_v1";
/// Condition function 131 is how far, in percent, the scene action its
/// parameters name has run.
pub const COND_FN_131: &str = "cond_fn_131_action_percent_v1";
/// A scene phase with completion conditions ends as soon as they hold,
/// its timed actions still running.
pub const SCENE_CONDITIONS_END: &str = "scene_phase_conditions_end_v1";
/// Rows of a location's special reference list that name the same
/// reference count once: an alias filled from the location by a ref type
/// whose rows all name one reference holds it.
pub const ALIAS_LOCATION_DISTINCT: &str = "quest_alias_location_ref_distinct_v1";
/// An alias filled from a forced location by a ref type the location's
/// list holds no row of holds the one placed reference of the location's
/// cells that carries the type in its `XLRT`.
pub const ALIAS_LOCATION_PLACED: &str = "quest_alias_location_ref_placed_v1";
/// Condition function 1 is the distance between the subject and the
/// parameter as the world model places them (the track, stored and moved
/// positions); a scene waiting on it is offered its conditions again when
/// the distance crosses the value.
pub const COND_FN_1_TRACK: &str = "cond_fn_1_track_distance_v1";
/// A condition's reference word naming the first plugin's object id 0x14,
/// which no plugin defines, stands for the player.
pub const COND_PLAYER_WORD: &str = "cond_player_reference_word_v1";
/// The player's activation of a placed actor, as a caller assumes it,
/// raises `OnActivate` on the actor's scripts, the aliases holding it and
/// the registered instances, the player the activator; no conversation
/// starts by it.
pub const EVENT_ACTIVATE_ACTOR: &str = "vm_event_activate_actor_v1";
/// `OnSit(furniture)` and `OnGetUp(furniture)` go to the sitter's scripts,
/// the aliases holding it (the player's aliases for the player) and its
/// registered instances; `OnExitFurniture(sitter)` to the furniture's.
pub const SIT_EVENTS: &str = "vm_event_sit_v1";
/// A script's `Activate(actor, true)` (default processing only) of a
/// furniture reference makes that actor sit in it at once.
pub const SIT_ACTIVATE: &str = "vm_furniture_activate_sits_v1";
/// `IsFurnitureInUse` is true exactly while the run has someone sitting
/// in the furniture.
pub const SIT_IN_USE: &str = "vm_furniture_in_use_v1";
/// `RegisterForMenuOpenCloseEvent` and `RegisterForLooksMenuEvent` keep
/// their registrations; a menu event the caller assumes is delivered to
/// the registered instances.
pub const MENU_EVENTS: &str = "vm_menu_events_v1";
/// The base-object natives on the player's handle answer the NPC_ the
/// caller names as the player's base.
pub const PLAYER_BASE_OBJECT: &str = "vm_player_base_object_v1";
/// `HasKeyword` on a placed reference answers from the records: its base's
/// `KWDA`, an actor base's with its race's; an absent keyword stays open
/// where the reading does not cover every source (an actor base with a
/// template, a weapon or armour base).
pub const KEYWORD_RECORDS: &str = "vm_keyword_records_v1";
/// `AddKeyword` and `RemoveKeyword` on a reference change its keywords, the
/// last change of a keyword winning over the records; `HasKeyword` answers
/// the change.
pub const KEYWORD_RUNTIME: &str = "vm_keyword_runtime_v1";
/// A collection alias filled from a forced location by a ref type holds,
/// while its quest runs, the distinct references the location's special
/// reference rows of that type name, in row order; `GetCount`, `GetAt` and
/// `Find` answer from it and `AddRef`, `RemoveRef` and `RemoveAll` change
/// it.
pub const COLLECTION_LOCATION: &str = "quest_collection_alias_location_refs_v1";
/// A scene action whose start phase the scene skipped starts with the first
/// later phase it spans that the scene enters.
pub const SCENE_ACTION_SKIPPED_START: &str = "scene_action_skipped_start_v1";
/// A scene stopped on its phase's conditions offers the phase again when a
/// quest script variable one of those conditions reads (function 629) is
/// written.
pub const SCENE_RECHECK_VARIABLE: &str = "scene_condition_recheck_variable_v1";
/// The stage-setter table follows a call from another script's function
/// into a quest script's function that no entry of its own script reaches,
/// one call outward, where the caller's attachment names that quest.
pub const SETTER_OUTER_CALL: &str = "setter_outer_call_entry_v1";
/// A script's `Activate(actor, false)` (default processing and events) of
/// a furniture reference the actor is not in makes that actor sit in it,
/// as the default-processing-only activation does.
pub const SIT_ACTIVATE_EVENTS: &str = "vm_furniture_activate_events_sits_v1";
/// A script's `Activate(actor, ...)` of the furniture reference the run has
/// that actor sitting in makes the actor get up from it.
pub const SIT_ACTIVATE_GET_UP: &str = "vm_furniture_activate_get_up_v1";
/// A sit or get-up a script's activation brings sends the furniture
/// reference's behaviour graph an event, the caller naming which.
pub const FURNITURE_GRAPH_EVENTS: &str = "anim_furniture_sit_graph_events_v1";
/// `GetSitState` on the player or a placed actor answers from the run's
/// sitters: the sitting value while the run has it in a furniture, 0
/// otherwise.
pub const SIT_STATE: &str = "vm_sit_state_v1";
/// A graph read when first needed has played its start state's sequence to
/// its end since its reference loaded: the transitions that sequence's own
/// keys take are followed at once, raising nothing to scripts.
pub const ANIM_GRAPH_START_SETTLED: &str = "anim_graph_start_settled_v1";
/// `==` on two texts that differ only in ASCII case is true.
pub const TEXT_EQUAL_IGNORE_CASE: &str = "pex_text_equal_ignore_case_v1";
/// A graph state's sequence name finds the model's sequence of that name
/// ignoring ASCII case where none has the exact name.
pub const ANIM_SEQUENCE_CASE: &str = "anim_graph_sequence_name_case_v1";
/// The caller's graph event (`--assume-graph-event REF EVENT[@SECONDS]`)
/// reaches the placed reference's behaviour graph at its second as a
/// script's `PlayAnimation(EVENT)` on the reference would
/// (`anim_graph_model_transition_v1`), from outside any script: the
/// graph read when first needed, the transition of its state or a
/// wildcard taken, the entered state's sequence started.
pub const ANIM_GRAPH_CALLER_EVENT: &str = "anim_graph_caller_event_v1";
/// Where the caller's track changes space, the player passes through the
/// load door of the old space whose `XTEL` names a door in the new space
/// (the one nearest the track's last point there) and stands at the
/// position and facing the `XTEL` stores, at that point's second.
pub const WORLD_LOAD_DOOR: &str = "world_load_door_xtel_v1";
/// A line the run plays runs its fragment block's begin fragment as it
/// begins and its end fragment as it ends, on the line's fragment script
/// instance, with the speaker's reference as the argument.
pub const LINE_FRAGMENTS: &str = "dialogue_line_fragments_v1";
/// A line the run plays that stores a `TSCE` starts that scene as it ends,
/// offering first the phase its `INTV` stores.
pub const LINE_START_SCENE: &str = "dialogue_line_start_scene_v1";
/// Condition function 70 run on the reference word that stands for the
/// player compares its first parameter with the caller's assumed sex of the
/// player: 1 when equal, 0 otherwise.
pub const COND_FN_70_PLAYER_SEX: &str = "cond_fn_70_player_sex_v1";
/// A dialogue line outside scenes whose `GNAM` names a group (an INFO of
/// its topic with no responses) holds only when the group's conditions
/// hold too; a line other lines name as their group is not a line that
/// plays.
pub const INFO_GROUPS: &str = "dialogue_info_group_conditions_v1";
/// Several reference aliases of a quest naming the same location and ref
/// type, its rows naming as many distinct references of the type: the
/// aliases hold them one each, by alias id and row order.
pub const ALIAS_LOCATION_SHARED: &str = "quest_alias_location_ref_shared_v1";
/// Hit event registrations are kept; a hit the caller assumes delivers
/// `OnHit` to the instances registered for the target or an alias holding
/// it, once per registration.
pub const HIT_EVENTS: &str = "fight_hit_registrations_v1";
/// A script of the target or of an alias holding it whose init handler
/// (never delivered by the run) registers for hit events on its own
/// object counts as registered before the first hit the run raises there.
pub const HIT_INIT_REGISTRATION: &str = "fight_hit_init_registration_v1";
/// A combat state change the caller assumes delivers
/// `OnCombatStateChanged(target, state)` to the actor's receivers.
pub const COMBAT_STATE_EVENTS: &str = "fight_combat_state_events_v1";
/// A death the caller assumes delivers `OnDying(killer)` then
/// `OnDeath(killer)` to the actor's receivers.
pub const DEATH_EVENTS: &str = "fight_death_events_v1";
/// `IsDead` on an actor whose death the run raised answers true.
pub const DEAD_STATE: &str = "fight_dead_state_v1";
/// `IsInCombat` on the player and on actors, and `GetCombatState` on
/// actors, answered from the run's assumed combat states and deaths.
pub const COMBAT_STATE_NATIVES: &str = "fight_combat_state_natives_v1";
/// An instance of a script that declares no auto state starts in the auto
/// state of its nearest ancestor that declares one.
pub const AUTO_STATE_INHERITED: &str = "pex_auto_state_inherited_v1";
/// A property read or written on an object that carries no instance of the
/// declared script runs the property's functions on an instance made for
/// it, when the declared script's chain declares no variable (as a scripted
/// method call does).
pub const PROPERTY_IMPLICIT_INSTANCE: &str = "pex_property_implicit_instance_v1";
/// `GlobalVariable.SetValue` changes the value `GetValue` answers from then
/// on in the run.
pub const GLOBAL_RUNTIME_VALUE: &str = "vm_global_runtime_value_v1";
/// `ObjectReference.Lock` changes the lock `IsLocked` answers; before any,
/// a placed reference is locked when its record stores a lock record.
pub const LOCK_STATE: &str = "vm_lock_state_v1";
/// The player walks only on a cell's navigation mesh triangles, joined
/// across shared edges and edge links of kind 0 (`walk_order_census`).
pub const WALK_NAVMESH_SURFACE: &str = "walk_navmesh_surface_v1";
/// A closed door blocks the walk where the standing player comes within a
/// radius of its base's object bounds placed by the reference
/// (`walk_order_census`).
pub const WALK_DOOR_BOUNDS_BLOCK: &str = "walk_door_bounds_block_v1";
/// A placed door whose record stores a lock record is closed to the
/// player's walk until a script unlocks it (`walk_order_census`).
pub const WALK_DOOR_LOCK_RECORD_CLOSED: &str = "walk_door_lock_record_closed_v1";
/// A scene's response action (kind 5) plays the topic of its four at the
/// index of the choice the player picks in the scene.
pub const NPC_RESPONSE_CHOICE: &str = "scene_npc_response_choice_v1";
/// A scene's dialogue action whose topic holds lines, none of whose
/// conditions hold, ends as it starts.
pub const NO_LINE_HOLDS_ENDS: &str = "scene_dialogue_no_line_holds_ends_v1";
/// A placed reference's lock changing raises `OnLockStateChanged()` on its
/// own scripts and the aliases holding it.
pub const LOCK_STATE_EVENT: &str = "vm_lock_state_event_v1";
/// A `GlobalVariable.SetValue` with an undetermined value leaves the
/// global undetermined for `GetValue` until a known value is set
/// (`quest_run --global-value-undetermined`, with `--global-values`).
pub const GLOBAL_VALUE_UNDETERMINED: &str = "vm_global_runtime_value_undetermined_v1";
/// The player's pick of a terminal's menu item runs the function the
/// terminal record's fragment block names for the item's id, on the
/// block's script instance, with the placed terminal as its argument.
pub const TERMINAL_FRAGMENT: &str = "terminal_menu_item_fragment_v1";
/// A script's `Lock` that changes the lock the run holds raises
/// `OnLockStateChanged()` on the reference's own scripts and the aliases
/// holding it, after the call that changed it has run.
pub const LOCK_STATE_EVENT_SCRIPT: &str = "vm_lock_state_event_script_v1";
/// The caller's item added to a holder raises `OnItemAdded(item, count,
/// none, source)` on the holder's scripts and the aliases holding it, for
/// each instance whose inventory event filter the run kept names the item
/// (or is none).
pub const ITEM_ADDED_EVENT: &str = "inventory_item_added_event_v1";
/// An init handler (`OnAliasInit`, `OnInit`) the run never delivers that
/// calls `AddInventoryEventFilter` on itself counts as having kept that
/// filter, with the value its argument holds when the event is raised.
pub const INVENTORY_FILTER_INIT: &str = "inventory_filter_init_registration_v1";
/// The caller's item added raises the holder's count of that item, which
/// `GetItemCount` answers, from a known count.
pub const ITEM_ADDED_COUNT: &str = "inventory_item_added_count_v1";
/// `HasPerk` on the player answers whether the player's base record lists
/// the perk (`PRKR`), as the run's `AddPerk` and `RemovePerk` on the
/// player change it.
pub const PERK_BASE_LIST: &str = "actor_perk_base_list_v1";
/// `IsInFaction` on a placed actor or the player answers whether its base
/// record lists the faction with a rank of 0 or more (`SNAM`), as the run's
/// `SetFactionRank`, `RemoveFromFaction` and `RemoveFromAllFactions` on it
/// change that; a base naming a template is not answered.
pub const FACTION_BASE_LIST: &str = "actor_faction_base_list_v1";
/// A reference alias created at run time (`ALCO`) holds, while its quest
/// runs, one reference the run makes for it when first read: no record, no
/// scripts of its own (its base's are not attached), no place or level
/// read (`ALCA`, `ALCL` kept as stored), alive until the run kills it
/// (`IsDead` answers false before a death the run raised, with
/// `--dead-state`).
pub const ALIAS_CREATED_REFERENCE: &str = "quest_alias_created_reference_v1";
/// A reference alias filled from another quest's alias (`ALEQ`, `ALEA`)
/// holds, whenever it is read, what that alias holds at that moment (a
/// live link, not a fill made once when its quest starts).
pub const ALIAS_EXTERNAL_LIVE: &str = "quest_alias_external_live_v1";
/// A reference or collection alias storing conditions and no other fill
/// value is filled by a search over every winning placed reference, each
/// tried as the subject (run-on 0) of its conditions: a reference alias
/// holds the one that matches (nothing when none does), a collection all
/// that match; evaluated when the run first reads the alias while its
/// quest runs. Flag bits, loaded area, nearness, other aliases' holdings
/// and enable parents are not read (`crate::matchfill`).
pub const ALIAS_MATCH_CONDITIONS: &str = "quest_alias_match_conditions_v1";
/// Where several references match a searched reference alias, it holds the
/// first in placement order. (A searched collection's order is no longer
/// read so: AL1 found it not fixed, [`COLLECTION_SEARCH_ORDER_AL1`].)
pub const ALIAS_MATCH_ORDER: &str = "quest_alias_match_placement_order_v1";
/// A search whose alias's `FNAM` lacks 0x80 ("Allow Disabled") leaves out a
/// candidate whose own flag 0x800 is set, that stores no enable parent and
/// that the run did not enable; with 0x80 such a candidate fills as any
/// other. Found after AL1 (the add-on collection's two open candidates are
/// such references): pending.
pub const ALIAS_ALLOW_DISABLED: &str = "quest_alias_allow_disabled_v1";
/// AL1: a searched reference alias whose `FNAM` carries 0x20 ("In Loaded
/// Area") holds only a candidate standing in the loaded area about the
/// player when its quest starts; with none there since the start, an
/// optional one stays empty.
pub const ALIAS_LOADED_AREA_AL1: &str = "quest_alias_loaded_area_al1_v1";
/// AL1: with 0x20 and 0x2000 ("Closest"), the matching candidate in the
/// loaded area closest to the player when the quest starts.
pub const ALIAS_CLOSEST_AL1: &str = "quest_alias_closest_al1_v1";
/// AL1: the order of a searched collection's members is not fixed (four
/// new games, four orders): `GetAt` and a `Find` that finds are
/// undetermined on one with several members; `GetCount` and membership
/// answer.
pub const COLLECTION_SEARCH_ORDER_AL1: &str = "quest_collection_search_order_al1_v1";
/// AL1: a script's `Quest.Start` on a quest whose record stores a story
/// event (`ENAM`) returns false and starts nothing.
pub const QUEST_START_EVENT_REFUSED_AL1: &str = "quest_start_event_refused_al1_v1";
/// AL1: a script's `GlobalVariable.SetValue` on a global whose record flag
/// 0x40 (constant) is set changes nothing (the game logs an error).
pub const GLOBAL_CONSTANT_REFUSED_AL1: &str = "vm_global_constant_set_refused_al1_v1";
/// Condition function 561 on a search's candidate: 1 when its `XLRT` or a
/// location's special reference rows give it the ref type.
pub const COND_FN_561: &str = "cond_fn_561_ref_type_v1";
/// Condition function 562 on a search's candidate: 1 when the location of
/// the cell it stands in holds the keyword, 0 when neither it nor a parent
/// does.
pub const COND_FN_562: &str = "cond_fn_562_location_keyword_v1";
/// A spoken line the run plays delivers `OnBegin(speaker, said)` as it
/// begins and `OnEnd(speaker, said)` as it ends to the scripts its record's
/// VMAD attaches of its own (not the fragment block), on the line's handle,
/// with their property values; `said` is false until the run has delivered
/// the line's end once.
pub const LINE_SCRIPT_EVENTS: &str = "dialogue_line_script_events_v1";
/// The player's sit ends, as a get-up the run raises (`OnGetUp`, then
/// `OnExitFurniture`), once the caller's track takes the player farther
/// than the caller's distance from the furniture's placed position, or
/// into another space.
pub const SIT_ENDED_BY_TRACK: &str = "vm_sit_ended_by_track_v1";
/// A winning quest record whose record flag word has bit 0x4000 and that
/// carries no subrecord but `EDID` and `VMAD` is read from the occurrence
/// before it (stages, log entries, aliases, flag word, objectives,
/// conditions), its own VMAD kept.
pub const QUEST_PARTIAL_PREVIOUS: &str = "quest_record_partial_previous_v1";
/// What the run does when a stage the quest record (as read) does not
/// hold is set: the quest's whole state becomes undetermined
/// (`crate::quest`, `set_stage`). The run's default since the quest
/// step; registered on its own so a measurement can settle it. The run's
/// census counts it under `quest_set_stage_v1`, as before.
pub const QUEST_STAGE_ABSENT_OPEN: &str = "quest_set_stage_absent_open_v1";
/// The caller's container change of a placed reference raises
/// `OnContainerChanged(new, old)` on the reference's own scripts, the
/// aliases holding it and the instances registered for it.
pub const CONTAINER_CHANGED_EVENT: &str = "inventory_container_changed_event_v1";
/// The caller's location change of an actor raises
/// `OnLocationChange(old, new)` on the actor's own scripts, the aliases
/// holding it and the instances registered for it.
pub const LOCATION_CHANGE_EVENT: &str = "world_location_change_event_v1";
/// The caller's timer budget (`--timers N`) counts per timer (the
/// instance, its clock and its id) instead of for the whole run: a timer
/// that has fired N times is dropped from the queue when it comes due
/// again, and the others go on firing.
pub const TIMER_BUDGET_PER_TIMER: &str = "vm_timer_budget_per_timer_v1";
/// `Location.IsChild(other)` answers whether the chain of `other`'s
/// parent locations (`PNAM` of the location records) reaches the
/// receiver; a location with no `PNAM` ends the chain.
pub const LOCATION_IS_CHILD_PARENT: &str = "world_location_is_child_parent_chain_v1";
/// A caller's action held until a stage (`--action-after`) keeps its
/// offset from that stage: when the stage is done, it happens its own
/// second minus the gate's reference second later (never negative); the
/// reference is the written second of the caller's action in whose turn
/// the stage was done (an input action's from `--input-action-at`), else
/// the earliest held action's second on that gate. The gate's actions
/// still waiting for their second move as much, never before it.
pub const ACTION_AFTER_OFFSET: &str = "caller_action_after_keeps_offset_v1";
/// An assumed actor move (`--assume-actor-at`) that an `--action-after`
/// gate names by its actor and second is held until the gate's stage as a
/// timed caller action is, and keeps its offset under
/// `--action-after-offset` (`--action-after-actor-moves`).
pub const ACTOR_MOVE_AFTER: &str = "caller_actor_move_after_v1";
/// An entry into an actor's hello distance that played no line stays
/// owed while the player stays inside, and the hello is offered again at
/// the first settle after the run's quest state changed, until a line
/// plays (`--hello-owed`).
pub const DIALOGUE_HELLO_OWED: &str = "dialogue_hello_owed_v1";
/// The actor move of a scene's package action already scheduled
/// (`pack_location_destination_v1`) stands when its scene stops before
/// it is applied (`--package-moves-outlive-scene`).
pub const PACKAGE_MOVE_AFTER_STOP: &str = "pack_destination_outlives_scene_v1";
/// A script's `Activate(actor, false)` of a furniture reference read as a
/// sit under `SIT_ACTIVATE_EVENTS` also delivers `OnActivate(actor)` to the
/// furniture's own scripts, the aliases holding it and its registered
/// instances, after the calling job and before the sit
/// (`--activate-furniture-events-deliver`).
pub const SIT_ACTIVATE_EVENTS_DELIVERED: &str = "vm_furniture_activate_events_delivered_v1";
/// The player's sit that a script's activation with events brought
/// (`SIT_ACTIVATE_EVENTS`) ends, as a get-up the run raises, once the
/// caller's track takes the player farther than the caller's distance from
/// the furniture's placed position, or into another space; the run looks at
/// each of its steps and before each caller or input action
/// (`--sit-end-walk-events UNITS`). Other sits are left as before.
pub const SIT_EVENTS_ENDED_BY_TRACK: &str = "vm_sit_events_activation_ended_by_track_v1";
/// The player's sit that a script's activation with events brought
/// (`SIT_ACTIVATE_EVENTS`) ends, as a get-up the run raises, before a
/// caller's or input activation of another reference than the furniture
/// (`--sit-end-other-activation`): a player in a furniture activates
/// nothing else. Other sits are left as before.
pub const SIT_EVENTS_ENDED_BY_OTHER_ACTIVATION: &str =
    "vm_sit_events_activation_ended_by_other_activation_v1";

/// The actor-value store (`crate::avstore`, `--actor-values`): an actor's
/// value of an actor value starts at the sum of what its race's PRPS and its
/// untemplated actor base's PRPS list for it.
pub const AV_BASE_RECORDS: &str = "av_base_records_v1";
/// An actor value neither PRPS lists starts at its AVIF's NAM0.
pub const AV_BASE_AVIF_DEFAULT: &str = "av_base_avif_default_v1";
/// AV1 (measured): the value is the base plus the modifier less the damage;
/// `SetValue` sets the base (modifier and damage kept), `DamageValue` adds
/// damage, `RestoreValue` takes it off never below none, `ModValue` moves the
/// modifier (whether permanent or temporary is not told apart). It replaces
/// the refuted `av_value_base_minus_damage_v1`.
pub const AV_VALUE_LAYERS: &str = "av_value_layers_av1_v1";
/// An untemplated NPC_ with ACBS flag bit 7 clear is at the level of its
/// ACBS u16 at 6; the player starts at its base's.
pub const AV_LEVEL_RECORD: &str = "av_level_record_v1";
/// An untemplated NPC_ with ACBS flag bit 7 set is at the player's level
/// times its u16 at 6 in thousandths, at least its u16 at 8 as written (0
/// stays 0) and, when its u16 at 10 is not zero, at most that; a level that
/// is not whole is left undetermined.
pub const AV_LEVEL_RELATIVE: &str = "av_level_relative_v1";
/// AV1 (measured): a relative level whose lower bound is 0 is not raised to
/// 1 (a word of 750 at player level 1 read level 0).
pub const AV_LEVEL_RELATIVE_ZERO: &str = "av_level_relative_zero_av1_v1";
/// A relative level that is not whole is rounded down (seen in AV1 after
/// its run, at 170 points of 10 actors; not judged).
pub const AV_LEVEL_RELATIVE_FLOOR: &str = "av_level_relative_floor_v1";
/// An actor's listed attribute reads the race's and base's listed sum plus
/// 4 (seen in AV1 for every listed attribute of five actors; the source of
/// the 4 is not identified).
pub const AV_NPC_ATTRIBUTES_PLUS_FOUR: &str = "av_npc_attributes_plus_four_v1";
/// E1 (measured): the player's maximum health is 80 + 5E + (L-1)(2.5 +
/// 0.5E), levels 1 to 50, Endurance 1 to 10.
pub const AV_PLAYER_HEALTH_E1: &str = "av_player_max_health_e1_v1";
/// E1 (measured): the player's maximum action points are 60 + 10A.
pub const AV_PLAYER_ACTION_POINTS_E1: &str = "av_player_max_action_points_e1_v1";
/// E1 (measured): the player's maximum carry weight is 200 + 10S.
pub const AV_PLAYER_CARRY_WEIGHT_E1: &str = "av_player_max_carry_weight_e1_v1";
/// E1's formulas outside the levels and attributes E1 covered.
pub const AV_DERIVED_OUTSIDE_E1: &str = "av_player_derived_outside_e1_v1";
/// `GetValue`, `GetBaseValue`, `SetValue`, `DamageValue`, `RestoreValue`,
/// `ModValue` on a reference, `Actor.GetLevel` and `Game.RewardPlayerXP`
/// answered from the store; a change with an undetermined argument leaves
/// the value open.
pub const AV_NATIVES: &str = "av_natives_store_v1";
/// AV1 (measured): the total XP to obtain level L is 200(L-1) +
/// 75(L-1)(L-2)/2 (levels 1 to 101); the player's XP is a running total and
/// the level is the highest whose total it reaches.
pub const AV_XP_LEVEL_CURVE: &str = "av_xp_level_curve_v1";
/// AV1 (measured): `Game.RewardPlayerXP(N, direct)` gives N when direct,
/// else N(1 + 0.03 Intelligence), unrounded.
pub const AV_REWARD_XP: &str = "av_reward_xp_av1_v1";
/// Condition function 14 (`cond.fn.14`): the value of the actor value its
/// first parameter names on the subject, from the store.
pub const COND_FN_14: &str = "cond_fn_14_actor_value_v1";
/// Condition function 80: the subject's level, from the store.
pub const COND_FN_80: &str = "cond_fn_80_level_v1";
/// The caller's `--player-level` and `--set-actor-value` (a situation's
/// `level` and `av`) set the store as `setlevel` and `setav` would.
pub const AV_SET_BY_CALLER: &str = "av_set_by_caller_v1";

/// The inventory model (`crate::invstore`, `--inventories`): the player, a
/// placed actor of an untemplated NPC_ and a placed container (REFR of a
/// CONT) start holding their base's CNTO entries with their counts, and
/// nothing else (no reset, no respawn, nothing a script of an earlier
/// game moment gave).
pub const INVENTORY_START: &str = "inventory_start_records_v1";
/// An actor (the player too) also holds one of each item of its base's
/// default outfit (DOFT, OTFT INAM) and wears them.
pub const INVENTORY_OUTFIT: &str = "inventory_outfit_worn_v1";
/// A leveled item list gives, at the holder's level (an actor's from the
/// actor-value store, a container's the player's): the entries at or
/// below the level (only those of the highest such level when LVLF bit 0
/// is clear), one picked (every one when LVLF bit 2 is set), nothing with
/// a percent chance of LVLD, each of a count drawn on its own when LVLF
/// bit 1 is set, the entry's count (LVLO u16 at 8).
pub const INVENTORY_LEVELED: &str = "inventory_leveled_list_v1";
/// The declared random source (`--item-leveled-seed`), a caller
/// assumption for the game's draw: FNV-1a 64 of the seed, the holder, the
/// list and the draw's number, mixed by SplitMix64's finaliser
/// (`fo4_core::mix64`), picks the entry and rolls the chance of nothing.
pub const INVENTORY_DRAW_SEEDED: &str = "inventory_leveled_draw_seeded_v1";
/// `GetItemCount`, `AddItem`, `RemoveItem`, `RemoveAllItems` and
/// `GetContainer` answered and changed by the model.
pub const INVENTORY_NATIVES: &str = "inventory_item_natives_v1";
/// `IsEquipped`, `EquipItem` and `UnequipItem` answered and changed by
/// the model: an item put on is held (one added when none was), takes off
/// worn armours sharing a BOD2 bit or the worn weapon; an item not held is
/// not worn.
pub const INVENTORY_EQUIP: &str = "inventory_equip_natives_v1";
/// The model's `AddItem` and `RemoveItem` raise `OnItemAdded` and
/// `OnItemRemoved` on the holder's receivers through the kept inventory
/// event filters (with `--item-added-events`), and a placed reference
/// moved into a holder raises `OnContainerChanged` (with
/// `--container-change-events`), after the call's job.
pub const INVENTORY_EVENTS: &str = "inventory_model_events_v1";
/// The weight a holder carries is the sum of count times the record's
/// weight over what it holds, worn items included (reported only; no code
/// acts on it).
pub const INVENTORY_WEIGHT: &str = "inventory_carried_weight_v1";
/// The caller's `--set-item-count HOLDER ITEM N` (a situation's `item`)
/// leaves the holder with N of the item, as `additem` or `removeitem` to N
/// in the real game's console would.
pub const INVENTORY_SET_BY_CALLER: &str = "inventory_set_by_caller_v1";
/// IT1 (`--item-entry-chance`): an LVLO entry's byte 10, b, is a chance of
/// nothing of b/100 for that entry each time it is given when b is at most
/// 100; above 100 it is ignored.
pub const INVENTORY_ENTRY_CHANCE: &str = "inventory_leveled_entry_chance_it1_v1";
/// IT1 (`--item-list-global`): a list's LVLG global's live value replaces
/// its LVLD as the chance of nothing.
pub const INVENTORY_LIST_GLOBAL: &str = "inventory_leveled_global_it1_v1";
/// IT1 (`--item-list-max-count`): LVLM M on a use-all list whose eligible
/// entries each give an item for certain gives the first M of them in
/// record order.
pub const INVENTORY_MAX_COUNT_FIRST: &str = "inventory_leveled_max_count_first_it1_v1";
/// IT1 (`--item-list-fields-no-effect`): LLKC and ONAM change no draw.
pub const INVENTORY_FIELDS_NO_EFFECT: &str = "inventory_leveled_keyword_chance_name_it1_v1";
/// Refuted by AM1 (`--item-listed-weapon-ammo`, kept for old runs): a
/// weapon a leveled list gives comes with ammo, of a kind and count not
/// established (the holder's ammo counts are open), and a weapon given
/// directly brings none; AM1's direct gifts brought one draw of the
/// weapon's ammunition list. Replaced by `INVENTORY_WEAPON_AMMO_LIST_AM1`.
pub const INVENTORY_LISTED_WEAPON_AMMO: &str = "inventory_listed_weapon_ammo_it1_v1";
/// IT1 (`--item-template-own`): an actor base with a template whose ACBS
/// template flags are not zero and lack bit 8 (0x100) holds its own
/// entries and outfit.
pub const INVENTORY_TEMPLATE_OWN: &str = "inventory_template_no_inventory_bit_own_it1_v1";
/// IT1: a container never opened weighs, and is worth, the sums of count
/// times the record's weight and value over its record's fixed entries.
/// Refuted as written by CF2 (5 of 19 such containers differed); no
/// replacement, and no code answers by it.
pub const INVENTORY_UNOPENED_SUMS: &str = "inventory_unopened_container_sums_it1_v1";
/// IT1 (`--item-over-encumbered`): the player is over-encumbered when the
/// carried weight is greater than the carry weight (equal is not), and the
/// ground speed is then 92.5 units a second.
pub const INVENTORY_OVER_ENCUMBERED: &str = "inventory_over_encumbered_it1_v1";
/// Refuted by AM1 (`--item-list-max-count-open pick-first`, kept for old
/// runs): LVLM M on a use-all list whose entries may give nothing gives M
/// of its eligible entries picked uniformly.
pub const INVENTORY_MAX_COUNT_PICK_FIRST: &str = "inventory_leveled_max_count_pick_first_v1";
/// Refuted by AM1 (`--item-list-max-count-open cap-after`, kept for old
/// runs): every eligible entry is given and, when more than M gave
/// something, M of those picked uniformly are kept.
pub const INVENTORY_MAX_COUNT_CAP_AFTER: &str = "inventory_leveled_max_count_cap_after_v1";
/// Pending (`--item-equip-settle`): an EquipItem's worn state (the item
/// put on and what it takes off) is undetermined until 1 s of the run's
/// clock has passed.
pub const INVENTORY_EQUIP_SETTLE: &str = "inventory_equip_settles_within_second_v1";
/// Pending: a container never opened holds its record's fixed entries,
/// though the script extender's listing shows none (IT1); its counts are
/// those of `inventory_start_records_v1`.
pub const INVENTORY_UNOPENED_COUNTS: &str = "inventory_unopened_container_counts_v1";
/// Condition function 47: the count of the item its first parameter names
/// held by the subject, from the inventory model.
pub const COND_FN_47: &str = "cond_fn_47_item_count_v1";
/// A stage set below the quest's current stage is done and runs its
/// fragment, but the current stage (GetCurrentStageID, condition function
/// 58) stays the higher one (`--stage-current-highest`; off by default).
pub const QUEST_CURRENT_HIGHEST: &str = "quest_current_stage_highest_v1";
/// A condition of a scene's phase lists that runs on the subject (run-on
/// word 0) runs on the player, for the functions that read a party
/// (function 1 and the actor functions 14, 80 and 47)
/// (`--scene-subject-player`; off by default).
pub const COND_SCENE_SUBJECT_PLAYER: &str = "cond_scene_subject_player_v1";
/// Opcode 14's cast of a record's object to a script type gives none when
/// every script the record attaches is known and none of them, nor the
/// record's own type, is that type or has it as a parent
/// (`--cast-none-not-of-type`; off by default).
pub const CAST_NOT_OF_TYPE_NONE: &str = "pex_cast_not_of_type_none_v1";
/// `ObjectReference.IsActivationBlocked` answers the first argument of
/// the run's last `BlockActivation` on the reference, false before any
/// (`--activation-state`; off by default).
pub const ACTIVATION_BLOCKED_STATE: &str = "vm_activation_blocked_state_v1";
/// With `--collection-location-refs`, a collection alias that stores no
/// fill data (no forced, unique, location, event, created, external or
/// linked fill and no condition) holds nothing while its quest runs, until
/// the run adds to it (`--collection-unfilled-empty`; off by default).
pub const COLLECTION_UNFILLED_EMPTY: &str = "quest_collection_alias_unfilled_empty_v1";

/// The conditions state step (`spec/conditions.md`, The state step): each
/// function's reading behind its own switch (`--cond-fn-N`), off by
/// default. Function 45 is a named placeholder: its conditions stay
/// undetermined with the reason that detection is not modelled.
pub const COND_FN_45_DETECTION: &str = "cond_fn_45_detection_placeholder_v1";
/// Function 46 is 1 on an actor the run killed (`--dead-state`); an actor
/// the run did not kill stays undetermined.
pub const COND_FN_46_RUN_DEAD: &str = "cond_fn_46_run_dead_v1";
/// Function 67 is 1 when the cell the subject stands in (the world model's
/// place, a placed reference's stored place) is the cell parameter 1 names.
pub const COND_FN_67_CELL: &str = "cond_fn_67_cell_v1";
/// Function 70 on an actor that is not the player compares parameter 1 with
/// its untemplated base's ACBS bit 0.
pub const COND_FN_70_BASE_SEX: &str = "cond_fn_70_base_sex_v1";
/// Function 71 is 1 when the subject's untemplated base lists the faction
/// with a rank of 0 or more (or the run's faction changes say it is a
/// member), 0 otherwise.
pub const COND_FN_71_FACTION_BASE: &str = "cond_fn_71_faction_base_v1";
/// Function 73 is the subject's rank in the faction as its base lists it
/// or the run's `SetFactionRank` gave it; no listing stays undetermined.
pub const COND_FN_73_FACTION_RANK: &str = "cond_fn_73_faction_rank_base_v1";
/// Function 74 of a global the run set reads the run's value
/// (`--global-values`) instead of the stored one.
pub const COND_FN_74_RUN_VALUE: &str = "cond_fn_74_run_value_v1";
/// Function 359 is 1 when the location of the subject's cell (`XLCN`) is
/// the location parameter 1 names, 0 when it is neither it nor below it.
pub const COND_FN_359_LOCATION: &str = "cond_fn_359_location_v1";
/// Function 448 is 1 when the subject's untemplated base lists the perk
/// (`PRKR`; the player's also the run's `AddPerk` and `RemovePerk`).
pub const COND_FN_448_PERK_BASE: &str = "cond_fn_448_perk_base_v1";
/// Function 560 is 1 when the subject's base or its race lists the keyword
/// (`KWDA`), as `vm_keyword_records_v1` reads it for `HasKeyword`.
pub const COND_FN_560_KEYWORD_RECORDS: &str = "cond_fn_560_keyword_records_v1";
/// `Actor.GetFactionRank` answers the rank the actor's untemplated base
/// lists (`SNAM`, signed) or the run's `SetFactionRank` gave
/// (`--faction-ranks`, with `--factions-base`; off by default).
pub const FACTION_RANK_NATIVE: &str = "actor_faction_rank_base_v1";
/// `ActorBase.GetSex` on an untemplated actor base answers its ACBS bit 0
/// (`--base-sex`; off by default).
pub const BASE_SEX_NATIVE: &str = "actor_base_sex_acbs_v1";
/// `Actor.HasPerk` on a placed actor answers from its untemplated base's
/// perk list unless the run's `AddPerk` or `RemovePerk` on it came first
/// (`--perks-actors`, with `--perks-base`; off by default).
pub const PERK_ACTOR_BASE_LIST: &str = "actor_perk_actor_base_list_v1";

/// E2 (`quest_run --damage-model`): an actor's ordinary hit of physical
/// damage on the player loses D(0.15 D / R)^0.365 of the player's health,
/// D the loss at resistance 0 (6.6 in E2) and R the player's damage
/// resistance, at R 0 and 10 to 100. E2's one-hit reading (the smallest
/// repeated loss taken as one hit) was confirmed by DM1, which counted the
/// hits by hit events.
pub const DAMAGE_PHYSICAL_E2: &str = "damage_physical_e2_v1";
/// Pending (`--damage-model`): a hit's loss the model computes is damage
/// on the target's health actor value (the `DamageValue` layer).
pub const DAMAGE_HIT_HEALTH: &str = "damage_hit_health_damage_v1";
/// Pending (`--damage-outside-e2`): the formula holds for physical damage
/// outside what E2 and DM1 measured, by an attacker other than the player
/// (another D at a resistance above 0, a target other than the player), and
/// for the player's hits at resistance 0. Replaces the refuted
/// `damage_physical_outside_e2_v1` (DM1: the player's shots do not follow
/// the formula from their loss at 0).
pub const DAMAGE_PHYSICAL_OUTSIDE: &str = "damage_physical_outside_dm1_v1";
/// Pending (with `--damage-outside-e2`): the multiplier is held to 0.05 and
/// 0.99 for a D DM1 did not take to the bounds.
pub const DAMAGE_REDUCTION_BOUNDS: &str = "damage_reduction_bounds_v1";
/// Pending (`--damage-type`): a hit of another damage type by an attacker
/// other than the player follows the formula with the caller's settings and
/// the resistance actor value the caller names for the type; the player's
/// typed hits only at the type's resistance 0. Replaces the refuted
/// `damage_typed_formula_v1` (DM1: the player's energy shots do not follow
/// it from their loss at 0).
pub const DAMAGE_TYPED_FORMULA: &str = "damage_typed_formula_v2";
/// Pending (`--damage-armour`): the resistance is the resistance actor
/// value plus the worn armours' ratings (ARMO `FNAM`) for physical damage
/// of a target other than the player, their `DAMA` amounts of the type for
/// another type (the player's physical case is DM1's,
/// [`DAMAGE_ARMOUR_RATING_DM1`]).
pub const DAMAGE_ARMOUR_SUM: &str = "damage_resistance_armour_sum_v1";
/// Pending (`--damage-death-at-zero`): the player dies at 0 health or less
/// (DM1 measured actors other than the player, [`DAMAGE_DEATH_AT_ZERO_DM1`]).
pub const DAMAGE_DEATH_AT_ZERO: &str = "damage_death_at_zero_health_v1";
/// Pending (`--damage-alive-at-start`): at the start of a new game the
/// player and every placed actor whose record lacks header flag 0x200 is
/// alive (`IsDead` false, condition 46 0). DM1: 5 of 6 such actors read
/// alive, the sixth dead for a reason not known.
pub const DAMAGE_ALIVE_AT_START: &str = "damage_alive_at_start_v1";
/// Pending (`--damage-events`): a hit the model computes raises `OnHit` as
/// the caller's hits do.
pub const DAMAGE_MODEL_EVENTS: &str = "damage_model_events_v1";
/// DM1 (`--damage-melee-weapon`): an actor's melee hit on the player with a
/// weapon record naming no ammunition, no typed damage and no object
/// template has D = 0.825 x the record's base damage (DNAM u16 at 67), a
/// power attack 1.5 x that. Bases 8, 14 and 23.
pub const DAMAGE_MELEE_WEAPON_DM1: &str = "damage_melee_weapon_dm1_v1";
/// DM1 (`--damage-formula-dm1` with `--damage-settings`): an actor's
/// physical hit on the player loses D x clamp((f D / R)^e, min, max), the
/// multiplier held to the settings' bounds, f, e, min and max read from the
/// game settings the caller names, for DM1's D and R.
pub const DAMAGE_PHYSICAL_FORMULA_DM1: &str = "damage_physical_formula_dm1_v1";
/// DM1 (`--damage-armour-rating`): the player's damage resistance for a
/// physical hit is its resistance actor value plus the FNAM ratings of the
/// untemplated armours it wears (0, 10, 12).
pub const DAMAGE_ARMOUR_RATING_DM1: &str = "damage_armour_rating_dm1_v1";
/// DM1 (`--damage-death-at-zero`): an actor other than the player that no
/// alias holds dies when a script's value change takes its health to 0 or
/// less (DM1's `DamageValue`; a hit is [`DAMAGE_DEATH_BY_HIT`]'s).
pub const DAMAGE_DEATH_AT_ZERO_DM1: &str = "damage_death_at_zero_dm1_v1";
/// DM1 (`--damage-kill-native`): `Actor.Kill` on an actor that no alias
/// holds makes it dead, the argument the killer; one an alias holds is open
/// (DM1's essential aliased actor bled out and did not die). Replaces the
/// refuted `damage_kill_native_v1`.
pub const DAMAGE_KILL_DM1: &str = "damage_kill_native_dm1_v1";
/// DM1 (`--damage-dead-at-start-flag`): a placed actor whose record carries
/// header flag 0x200 is dead at the start of a new game (7 of 7).
pub const DAMAGE_DEAD_AT_START_FLAG_DM1: &str = "damage_dead_at_start_flag_dm1_v1";
/// DM1 (with `--damage-events`, which the preset does not turn on: it needs
/// the pending fight switches): a death raises one
/// `OnDying`, then one `OnDeath`, the killer as asked; the game raised
/// `OnDeath` about 3.2 s later, which the model does not keep.
pub const DAMAGE_DEATH_EVENTS_DM1: &str = "damage_death_events_dm1_v1";
/// DM1 (no switch): typed energy damage is reduced by the energy resistance
/// alone, and falls as R^-e between energy resistance 10 and 100; its level
/// at 0 carries an unexplained factor 2.
pub const DAMAGE_TYPED_ENERGY_DM1: &str = "damage_typed_energy_dm1_v1";
/// Pending, fitted after DM1's data (`--damage-player-shot-factor-two`):
/// the player's shot with a weapon of base damage B (or typed damage T)
/// loses 2 x B x clamp((f B / R)^e, min, max).
pub const DAMAGE_PLAYER_SHOT_FACTOR_TWO: &str = "damage_player_shot_factor_two_v1";
/// Pending, no switch (recorded from DM1, one point): a radiation hit adds
/// X x clamp((f X / R)^e, min, max) rads, X its rads at resistance 0.
pub const DAMAGE_RADIATION_RADS: &str = "damage_radiation_rads_v1";
/// Pending, not measured (`--damage-death-by-hit`, refused by `--measured`):
/// a hit that takes an actor's health to 0 or less kills it as a script's
/// value change does. DM1 measured deaths after `DamageValue` and `Kill`
/// only; its fight between two actors gave no death in its window.
pub const DAMAGE_DEATH_BY_HIT: &str = "damage_death_by_hit_v1";
/// DM1 (`--av-npc-derived-dm1`): an actor's (not the player's) action
/// points are its listed sum plus 60 plus 10 x its Agility.
pub const AV_NPC_ACTION_POINTS_DM1: &str = "av_npc_action_points_dm1_v1";
/// DM1 (`--av-npc-derived-dm1`): an actor's (not the player's) carry weight
/// is its listed sum plus 200 plus 10 x its Strength.
pub const AV_NPC_CARRY_WEIGHT_DM1: &str = "av_npc_carry_weight_dm1_v1";
/// EF1 (`--effects`): consuming an ingestible (`Actor.EquipItem` of an
/// ALCH) or casting a spell at a target (`Spell.Cast`, `RemoteCast`)
/// applies its effect list (`EFID`, `EFIT`) to the target in the model,
/// each entry with the record's magnitude and duration; a magic effect of
/// archetype 0 (fopdoc's FNV "Value Modifier") changes its `DATA` actor
/// value, any other archetype changes nothing the model knows and leaves
/// the actor value it names open. EF1 measured it on the player, by the
/// console's equipitem and cast (totals 40, 9, +1 and +250 as the records
/// give); applications to other actors rest on `EFFECT_OTHER_ACTORS`.
pub const EFFECT_MODEL: &str = "effect_model_apply_records_v1";
/// EF1 (`--effect-duration-real`): an entry's `EFIT` duration is seconds
/// of the run's real clock from the moment it applies (ends at 10.37 s and
/// 10.36 s for a 10 s entry at timescales 20 and 40, ratio 1.0013; the
/// spell's 7 s entry ended at 7.31 s). EF1 reported, without judging it,
/// that time with the game paused does not count; the run's real clock has
/// no pause.
pub const EFFECT_DURATION_REAL: &str = "effect_duration_real_seconds_v1";
/// EF1 (`--effect-recover-modifier`): an archetype 0 entry whose magic
/// effect carries flag 0x2 (fopdoc's FNV "Recover") with a duration moves
/// the modifier layer by its signed magnitude at its start and back at its
/// end (+1 from 0.4 s, held, back to 0 after; +250). Measured on a speed
/// and a resistance entry; flag 0x2 with flag 0x4 is not covered.
pub const EFFECT_RECOVER_MODIFIER: &str = "effect_recover_modifier_layer_v1";
/// EF1 (`--effect-rate-per-second`): an archetype 0 entry without flag 0x2
/// and with a duration changes its actor value by its signed magnitude
/// every second of its duration (slopes 3.9984 and 4.5031 a second for 4
/// and 4.5, linear, no jump), on the layer of `EFFECT_LAYER_DAMAGE_EF1`.
pub const EFFECT_RATE: &str = "effect_rate_per_second_v1";
/// EF1 (`--effect-instant`): an archetype 0 entry without flag 0x2 and
/// with duration 0 changes its actor value once by its signed magnitude
/// (+9 within one read, 0.34 s), on the layer of the EF1 layer rules.
pub const EFFECT_INSTANT: &str = "effect_instant_once_v1";
/// Pending (`--effect-change-layer damage`, or per actor value with
/// `--effect-change-layer-for`): a rate or instant change of any actor
/// value the caller names is the damage layer's (a rise restores damage,
/// never below none; a fall is damage). EF1 measured health and action
/// points only: `EFFECT_LAYER_DAMAGE_EF1`.
pub const EFFECT_LAYER_DAMAGE: &str = "effect_change_damage_layer_v1";
/// Pending (`--effect-change-layer modifier`, or per actor value): a rate
/// or instant change of any actor value the caller names moves the
/// modifier layer. EF1 measured rads only: `EFFECT_LAYER_RADS_EF1`.
pub const EFFECT_LAYER_MODIFIER: &str = "effect_change_modifier_layer_v1";
/// EF1 (`--effect-layer-ef1`): a rate or instant change of a health or
/// action-points entry (the roles the caller names), with a magnitude of
/// zero or more, restores damage, never above the maximum (heal and
/// action-point entries at full changed nothing; totals 40 and 45 from
/// damage). A negative magnitude, and an action-points entry with flag
/// 0x4, are not covered (left open).
pub const EFFECT_LAYER_DAMAGE_EF1: &str = "effect_layer_damage_health_action_points_ef1_v1";
/// EF1 (`--effect-layer-ef1`): an instant rads entry (the role the caller
/// names) with flag 0x4 and a positive magnitude raises the rads value by
/// it on the modifier layer, the base fixed (+12, +7, +4). A rads entry
/// without flag 0x4 (a lowering item) and one with a duration are not
/// covered (left open). Not judged: a console RestoreValue took such rads
/// back to 0 in EF1's own batches, which a modifier would not do; the
/// preset holds the script RestoreValue (`av_natives_store_v1`).
pub const EFFECT_LAYER_RADS_EF1: &str = "effect_layer_modifier_rads_ef1_v1";
/// EF1 (`--effect-layer-ef1`): an instant health entry whose magic effect
/// carries flag 0x4 lowers health by its stored positive magnitude (+30
/// stored, 30 taken). Health only: the sign on other actor values is
/// `EFFECT_SIGN_DETRIMENTAL`'s (attributes, EF1 part C; others open).
pub const EFFECT_SIGN_HEALTH_EF1: &str = "effect_detrimental_health_negative_ef1_v1";
/// EF1 part C (`--effect-sign-detrimental`): an archetype 0 entry on an
/// attribute (an actor value the caller names with an attribute role)
/// whose magic effect carries flag 0x4 (fopdoc's FNV "Detrimental")
/// changes it by its magnitude negated: perception 5 to 4 for a stored +1
/// (flag 0x2, 120 s), from 0.34 s to 12.05 s at every read, as health took
/// 30 for +30 (`EFFECT_SIGN_HEALTH_EF1`). Measured on one attribute, from
/// 5, magnitude 1: other attributes, larger magnitudes and other starting
/// values are not tested. A fall below 1 is left open (EF1's part A saw an
/// attribute at 1 not fall; a floor, found after the data, not judged).
/// Other actor values with the flag are open (rads and the odds rose).
pub const EFFECT_SIGN_DETRIMENTAL: &str = "effect_detrimental_negative_v1";
/// EF1 (`--effect-stack-add`, or `--effect-stack add`): the same magic
/// effect from the same source (the same ingestible or spell) applied again
/// while active adds a second instance; both run (the same item twice:
/// total 80, slope 8.0008, end 12.23 s for the second at 2.22 s, where
/// refresh gives 48.89; the same spell twice: +2). Another source with the
/// same magic effect: `EFFECT_STACK_OTHER_SOURCE`.
pub const EFFECT_STACK_ADD: &str = "effect_stack_add_v1";
/// Pending (`--effect-stack-other-source`, and `--effect-stack add`): the
/// same magic effect from another source applied while active adds too.
/// EF1 reported it (two items with one magic effect: 150, both), outside
/// its decision rules.
pub const EFFECT_STACK_OTHER_SOURCE: &str = "effect_stack_other_source_add_v1";
/// Refuted by EF1 (`--effect-stack refresh`, kept for old runs): the same
/// magic effect applied again while active ends the first instance and
/// starts the new one. EF1: the same item twice gave 80 and the same spell
/// twice +2, where refresh gives 48.89 and +1.
pub const EFFECT_STACK_REFRESH: &str = "effect_stack_refresh_v1";
/// Pending (`--effect-order-record`): the entries of one list apply in
/// stored order (it decides the result only where two change one actor
/// value). EF1 could not measure it: no list of the game's records has two
/// entries whose order changes a result.
pub const EFFECT_ORDER_RECORD: &str = "effect_list_record_order_v1";
/// Refuted by EF1 (`--effect-conditions-at-start`, kept for old runs): an
/// entry's conditions and its magic effect's own are evaluated once, as it
/// applies. EF1: an entry's conditions are read during the effect (27.006
/// against 20 once, 22.992 against 30).
pub const EFFECT_CONDITIONS_AT_START: &str = "effect_conditions_at_start_v1";
/// EF1 (`--effect-conditions-continuous`): an entry's own conditions
/// (after its `EFIT`), with run-on 0 the target, are read throughout a
/// rate entry: the rate runs while they hold (slopes 2.001 then 3.003 when
/// the second entry's condition came true at 3.08 s, total 27.006 against
/// 26.925 continuous; 3.010 then 2.002 and 22.992 the other way). The model
/// re-reads them at each native call it sees and at each application;
/// an instant entry is read as it applies. Not covered (left open): a rate
/// whose magic effect has conditions of its own, and a modifier entry with
/// conditions.
pub const EFFECT_CONDITIONS_CONTINUOUS_EF1: &str = "effect_conditions_continuous_ef1_v1";
/// EF1 (`--effect-rads-cut-health`): the rads actor value the caller
/// names lowers the player's maximum health (base plus modifier) and the
/// damage is taken from there: health is base plus modifier less rads less
/// damage (900 at 100 rads and 850 with 50 damage on top; 500 and 450 at
/// 500; 1000 at 0). The pending form before EF1 took the smaller of the
/// two, which gives 900 with the damage. Narrowed after PK1: EF1 read the
/// cut at a maximum of 1000 only, where "the maximum less the rads" and "a
/// share of the maximum" (rads/1000 of it) agree. PK1 (`fbf06f0`,
/// `results/pk1-windows-2026-12-06.json`) reported a share at a base of
/// 10,000 (500 rads left 5000, 2500 killed), found after its data and not
/// judged. So at any other maximum the health is left open
/// (`crate::avstore::RADS_OUTSIDE_EF1`), and no share model is measured.
pub const EFFECT_RADS_CUT: &str = "effect_rads_cut_max_health_v1";
/// Refuted by EF1 (`--effect-addiction-seed`, kept for old runs): consuming
/// an ingestible whose `ENIT` names an addiction spell addicts the consumer
/// with the f32 chance at byte 12. EF1: 0 of 300 fresh doses at the
/// record's 0.1 (interval 0 to 0.025); the odds actor value governs it
/// (`EFFECT_ADDICTION_ODDS_EF1`).
pub const EFFECT_ADDICTION_CHANCE: &str = "effect_addiction_chance_v1";
/// EF1 (`--effect-addiction-odds`, with the odds actor value the caller
/// names): the addictive item's instant odds entry (flag 0x4) raises the
/// odds by its magnitude (+25 a dose), the cure's instant odds entry
/// without flag 0x4 and a magnitude above the rise brings it back to its
/// base (-70 after each of 325 cures); `HasSpell` of the addiction spell
/// is 0 (addicted or not); whether a dose addicts is left open (the
/// addiction spell's effects open, the count actor value the caller names
/// open from the end of the item's effects, where EF1 saw it rise).
pub const EFFECT_ADDICTION_ODDS_EF1: &str = "effect_addiction_odds_ef1_v1";
/// Pending (`--effect-addiction-odds-fit SEED`), fitted after EF1's data,
/// not judged: a dose addicts with chance odds-before-the-dose / 65,
/// clamped to 0 to 1, drawn by the declared source with the caller's seed;
/// addicted, the addiction spell's effects are active from the dose (its
/// archetype 0 entries' actor values open) and the count actor value rises
/// by 1 at the end of the item's effects. A part D with the fit named
/// beforehand judges it. The cure's ending of the addiction is not
/// modelled.
pub const EFFECT_ADDICTION_ODDS_FIT: &str = "effect_addiction_odds_fit_v1";
/// EF1 (`--effect-natives`): `Actor.AddSpell`, `RemoveSpell` and
/// `DispelSpell` change the model; `HasMagicEffect` and `HasSpell` are
/// answered from it (HasMagicEffect 0, 1, 0 around a cast; HasSpell 0
/// under a cast; AddSpell then HasSpell 1, RemoveSpell then 0).
pub const EFFECT_NATIVES: &str = "effect_natives_v1";
/// Refuted by EF1 (`--effect-addspell-constant`, kept for old runs): a
/// spell `AddSpell` adds stays on until `RemoveSpell`, its archetype 0
/// entries with flag 0x2 moving the modifier layer for as long. EF1: a
/// plain spell (30 s) and an addiction-type spell (count 0) applied
/// nothing.
pub const EFFECT_ADDSPELL_CONSTANT: &str = "effect_addspell_constant_v1";
/// EF1 (`--effect-addspell-types`, with `--effect-natives`): `AddSpell` of
/// a spell whose `SPIT` type word (`fo4_plugin::effects::SPELL_TYPE_AT`)
/// is 0 (a plain spell) or 10 (an addiction) applies none of its entries;
/// the spell is held (HasSpell 1). Other types are left open.
pub const EFFECT_ADDSPELL_NONE_EF1: &str = "effect_addspell_plain_addiction_none_ef1_v1";
/// Pending (`--effect-addspell-ability`, with `--effect-addspell-types`),
/// found after EF1's data: `AddSpell` of a type 4 spell (an ability)
/// applies its entries until `RemoveSpell`, its flag 0x2 entries on the
/// modifier layer. EF1 reported charisma +1 from one ability, outside its
/// decision rules.
pub const EFFECT_ADDSPELL_ABILITY: &str = "effect_addspell_ability_applies_v1";
/// EF1 (`--effect-start-spell-lists`): the player and a placed actor whose
/// base has no template have the spells of their base's and their race's
/// `SPLO` lists (`HasSpell` 1 for each listed spell: the player 1, four
/// actors 2, 2, 4, 3; 0 for each control: 2, 2, 1, 0, 1). Read on a test
/// save's player and on placed actors, not on a new game's.
pub const EFFECT_START_SPELL_LISTS: &str = "effect_start_spell_lists_v1";
/// Pending (with `--effect-start-spell-lists`): an actor's active magic
/// effects at the start are those of its start spells' entries without
/// conditions, and no other. EF1 measured `HasSpell` of the lists, not
/// which effects are active.
pub const EFFECT_START_EFFECTS: &str = "effect_start_effects_v1";
/// Pending (with `--effects`): effects apply to an actor other than the
/// player as they do to the player. EF1 applied them to the player only.
pub const EFFECT_OTHER_ACTORS: &str = "effect_other_actors_v1";
/// EF1 (`--cond-fn-214`): function 214 (its first parameter a MGEF in
/// every condition of the census) is 1 while the subject has that magic
/// effect active in the model (0 before a cast, 1 during).
pub const COND_FN_214_MAGIC_EFFECT: &str = "cond_fn_214_magic_effect_v1";
/// EF1 (`--cond-fn-264`): function 264 (its first parameter a SPEL in
/// every condition of the census) is 1 while the subject has that spell in
/// the model (0, 1, 0 around AddSpell and RemoveSpell).
pub const COND_FN_264_SPELL: &str = "cond_fn_264_spell_v1";

/// C1 (`--cond-place-current`, with `--cond-fn-67` or `--cond-fn-359`):
/// functions 67 and 359 read where the subject is now as the run knows it
/// (the player's track; a placed actor the run moved, or the caller's
/// assumed move); a placed actor's record place is not read, because the
/// game's AI places it; a placed reference that is not an actor keeps its
/// record place (`COND_FN_67_CELL`).
pub const PLACE_CURRENT_C1: &str = "cond_fn_67_359_current_place_c1_v1";
/// C1 (`--cond-fn-359-parents`, with `--cond-fn-359`): function 359 is 1
/// when the location it names is the parent or the grandparent of the
/// subject's current location; further up stays undetermined (not
/// measured).
pub const LOCATION_PARENTS_C1: &str = "cond_fn_359_parent_grandparent_c1_v1";
/// C1 (`--faction-rank-not-member`): function 73 and `GetFactionRank` give
/// -2 for a faction the actor's untemplated base does not list and the run
/// did not change (a listed -1 stays -1).
pub const FACTION_RANK_NOT_MEMBER_C1: &str = "faction_rank_not_member_c1_v1";
/// C1 (`--keywords-base-form`, with `--keywords-records`): `HasKeyword` on
/// an actor base (NPC_) answers from that base's own `KWDA`; its race's
/// keywords do not count there (they do on a reference).
pub const KEYWORD_BASE_FORM_C1: &str = "keyword_base_form_own_c1_v1";
/// Refuted by AM1 (`--item-weapon-own-ammo`, kept for old runs): a weapon
/// added to an inventory comes with some of its own ammunition (WEAP
/// `DNAM`); AM1's weapons whose ammunition list gives another kind brought
/// the list's kind. Replaced by `INVENTORY_WEAPON_AMMO_LIST_AM1`.
pub const INVENTORY_WEAPON_OWN_AMMO_C1: &str = "inventory_weapon_own_ammo_c1_v1";
/// Pending, found after C1's data (no switch: the direct range of a weapon
/// is not read): the ammunition a listed weapon brings is the sum of two
/// draws, each uniform over the range a direct gift of the same weapon
/// gives.
pub const INVENTORY_WEAPON_AMMO_TWO_DRAWS: &str = "inventory_weapon_ammo_two_draws_v1";
/// C1 (`--item-template-inventory-own`): an actor base with a template
/// whose template flags hold the inventory bit (0x100) starts with its own
/// record's entries and outfit, none of the template's; items neither
/// record names are undetermined (C1 found such forms).
pub const INVENTORY_TEMPLATE_INVENTORY_OWN_C1: &str = "inventory_template_inventory_bit_own_c1_v1";
/// Refuted by AM1 as written (`--item-list-max-count-open first-gave`,
/// kept for old runs): LVLM M on a use-all list whose entries may give
/// nothing rolls each eligible entry's chance and keeps the first M that
/// gave something, in record order. AM1 rejected it where an entry is a
/// nested list of count 2 or 3; it holds within
/// `INVENTORY_MAX_COUNT_FIRST_GAVE_AM1`'s scope.
pub const INVENTORY_MAX_COUNT_FIRST_GAVE: &str = "inventory_leveled_max_count_first_gave_v1";
/// AM1 (`--item-list-max-count-first-gave`, with `--item-list-max-count`):
/// LVLM M on a use-all list whose eligible entries each give at most one
/// form (an item other than a weapon, or a list of count 1 without the
/// use-all flag whose entries all do), and, with M above 1, share no form
/// but with the last entry, rolls each entry's chance of nothing and keeps
/// the first M entries that gave something, in record order.
pub const INVENTORY_MAX_COUNT_FIRST_GAVE_AM1: &str =
    "inventory_leveled_max_count_first_gave_am1_v1";
/// Pending, fitted after AM1's data (`--item-list-max-count-open
/// first-forms`): LVLM M caps the distinct forms of a round, not its
/// entries: entries in record order until M forms are held; a nested list's
/// entry of count N is N rounds of it; a form joins when it is held or a
/// place is free, else it is dropped.
pub const INVENTORY_MAX_COUNT_FIRST_FORMS: &str = "inventory_leveled_max_count_first_forms_v1";
/// AM1 (`--item-weapon-ammo-list`): a weapon given to a holder brings
/// draws of its ammunition list (WEAP `LNAM`, a leveled item list), in the
/// kind and count the list gives, not its own ammunition (`DNAM`); a weapon
/// without `LNAM` brings none. Measured on weapons with an object template
/// whose list lacks the use-all flag.
pub const INVENTORY_WEAPON_AMMO_LIST_AM1: &str = "inventory_weapon_ammo_list_am1_v1";
/// AM1 (`--item-weapon-ammo-list`): a weapon given directly (AddItem to a
/// container, the player or an actor; held directly in a container's
/// record) brings one draw of its ammunition list per unit.
pub const INVENTORY_WEAPON_AMMO_DIRECT_ONE_DRAW_AM1: &str =
    "inventory_weapon_ammo_direct_one_draw_am1_v1";
/// AM1 (`--item-weapon-ammo-list`): a weapon a leveled list gives (by
/// AddItem of the list, or in an actor's or a container's start) brings two
/// independent draws of its ammunition list.
pub const INVENTORY_WEAPON_AMMO_LISTED_TWO_DRAWS_AM1: &str =
    "inventory_weapon_ammo_listed_two_draws_am1_v1";
/// Pending (`--item-weapon-ammo-list` opens it): the ammo of a weapon an
/// actor's own record holds directly; one draw fits AM1 poorly, the larger
/// of two draws was fitted after the data.
pub const INVENTORY_WEAPON_AMMO_ACTOR_OWN: &str = "inventory_weapon_ammo_actor_own_v1";
/// Pending (`--item-weapon-ammo-list` opens it): the ammo of a weapon
/// without an object template or whose ammunition list has the use-all
/// flag; AM1's one such weapon (both at once) gave none.
pub const INVENTORY_WEAPON_AMMO_USE_ALL_UNTEMPLATED: &str =
    "inventory_weapon_ammo_use_all_untemplated_v1";
/// Pending (`--cond-fn-391`): function 391 is the player's first-person
/// camera (1 in first person); the run holds no camera, so its conditions
/// stay undetermined with that reason (a named placeholder).
pub const COND_FN_391_FIRST_PERSON: &str = "cond_fn_391_first_person_placeholder_v1";

/// PK1 (`--perks`): the perks a holder holds are its untemplated base's
/// PRKR plus the run's AddPerk and RemovePerk, and each held perk's entries
/// are read from its PERK record (PRKE type, rank byte and priority; DATA;
/// EPFT, EPFD and the condition tabs); a templated base's perks, and an
/// actor's the run changed without --perk-run-actors, are open. PK1's
/// predictions from the records fitted 3.3 (taken) and 32.5 (dealt).
pub const PERK_MODEL: &str = "perk_model_records_v1";

/// PK1 (`--perk-entry-point ROLE N`, `--perk-entry-points-unnamed-other`):
/// which entry point index is on which number is the caller's; PK1's
/// caller named the damage-dealt and damage-taken indexes and its cases fit
/// (3.3 taken, 32.5 dealt); without a name a holder with an entry on an
/// unnamed index leaves the number open.
pub const PERK_POINTS_CALLER: &str = "perk_entry_point_roles_caller_v1";

/// PK1 (`--perk-fn-set`): an entry point entry with function code 1 and
/// one float (EPFT 1) sets the number to the float (12 for 6.6 taken).
pub const PERK_FN_SET: &str = "perk_fn_1_set_v1";

/// Pending (PK1 inconclusive: its item cases never moved): With
/// --perk-fn-add, an entry point entry with function code 2 and one float
/// adds the float to the number.
pub const PERK_FN_ADD: &str = "perk_fn_2_add_v1";

/// PK1 (`--perk-fn-multiply`): an entry point entry with function code 3
/// and one float multiplies the number by the float; two entries give the
/// product (65 = 26 x 1.25 x 2, not 58.5).
pub const PERK_FN_MULTIPLY: &str = "perk_fn_3_multiply_v1";

/// Pending (PK1 could not reach it: a creature weapon's keyword): With
/// --perk-fn-add-av-mult, an entry with function code 5 and EPFT 8 (an AVIF
/// and a float) adds the holder's value of the actor value times the float.
pub const PERK_FN_ADD_AV_MULT: &str = "perk_fn_5_add_av_mult_v1";

/// Pending (PK1 could not reach it: a creature weapon's keyword): With
/// --perk-fn-set-av-mult, an entry with function code 12 and EPFT 8 sets
/// the number to the holder's value of the actor value times the float.
pub const PERK_FN_SET_AV_MULT: &str = "perk_fn_12_set_av_mult_v1";

/// PK1 (`--perk-fn-multiply-av-mult`): an entry with function code 13 and
/// EPFT 8 multiplies the number by the holder's value of the actor value
/// times the float (3.3 = 6.6 x 0.5 x 1 at the value 0.5).
pub const PERK_FN_MULTIPLY_AV_MULT: &str = "perk_fn_13_multiply_av_mult_v1";

/// Pending (PK1 inconclusive: its item cases never moved): With
/// --perk-fn-multiply-one-plus-av-mult, an entry with function code 14 and
/// EPFT 8 multiplies the number by 1 plus the holder's value of the actor
/// value times the float.
pub const PERK_FN_MULTIPLY_ONE_PLUS_AV_MULT: &str = "perk_fn_14_multiply_one_plus_av_mult_v1";

/// Refuted by PK1 (`--perk-entry-order-priority`, kept for old runs): held
/// entries on one entry point whose functions do not commute apply in
/// ascending PRKE priority, then by perk and entry. PK1 read 6 and 12
/// where this gives 12 and 14.4.
pub const PERK_ENTRY_ORDER_PRIORITY: &str = "perk_entry_order_priority_v1";

/// PK1 (`--perk-entry-order-descending`): entries on one entry point whose
/// functions do not commute apply in descending PRKE priority, so the
/// lowest priority applies last: a set of 12 at priority 1 with x0.5 at 0
/// gives 6, with x1.2 at 100 gives 12. Measured for one set with multiplies
/// at other priorities; any other mix is
/// [`PERK_ORDER_OUTSIDE_PK1`].
pub const PERK_ENTRY_ORDER_DESCENDING_PK1: &str = "perk_entry_order_descending_pk1_v1";

/// Pending (`--perk-entry-order-descending` outside PK1's cases; held by
/// the measured preset): the descending order applied to a mix PK1 did not
/// read (an add, functions 5, 12, 13 or 14, two sets, or entries that do
/// not commute at one priority, those taken by perk and entry).
pub const PERK_ORDER_OUTSIDE_PK1: &str = "perk_entry_order_descending_outside_pk1_v1";

/// Pending (PK1 not judged: one shot of three missed at every rank point;
/// the hits read the current rank's entry only): With --perk-entry-rank, an
/// entry whose PRKE rank byte is not 0 applies only while the holder's rank
/// in the perk, counted from 0 (PRKR's rank byte, plus one a further
/// AddPerk), equals the byte; without the switch such an entry leaves the
/// number open.
pub const PERK_ENTRY_RANK: &str = "perk_entry_rank_v1";

/// Pending (PK1 inconclusive: its item case never moved): With
/// --perk-tab-owner, an entry point entry's condition tab whose run-on byte
/// is 0 is evaluated with the perk's holder as the subject (the run's
/// facts); a false tab skips the entry, an undetermined one leaves the
/// number open with its reason; tabs with another run-on byte stay open.
pub const PERK_TAB_OWNER: &str = "perk_tab_run_on_0_owner_v1";

/// PK1 (`--perk-abilities`, with `--effects`): a perk's ability entry (PRKE
/// type 1) applies its spell's entries while the perk is held: an archetype
/// 0 entry moves the modifier of its actor value by its magnitude (sign as
/// the effect model reads it), the base fixed (-0.1 and +1), from the
/// AddPerk until a RemovePerk (gone after it); without the switch the actor
/// values its spell names are open.
pub const PERK_ABILITIES: &str = "perk_abilities_while_held_v1";

/// PK1 (`--perk-ability-archetype-34`): an ability's entry whose magic
/// effect has archetype 34 and names an actor value is read as archetype 0
/// under perk_abilities_while_held_v1 (attributes +2 and health +20, the
/// base fixed).
pub const PERK_ABILITY_ARCHETYPE_34: &str = "perk_ability_archetype_34_as_0_v1";

/// PK1 (`--perk-run-actors`): AddPerk and RemovePerk on an actor other than
/// the player change the perk model's state, and HasPerk and condition
/// function 448 on that actor answer from it for the perks the run changed
/// (HasPerk 1, then 0; its hits x1.25: 8.25 and 2.1385).
pub const PERK_RUN_ACTORS: &str = "perk_run_actors_v1";

/// PK1 (`--perk-requirements`): a perk's requirements for a holder are its
/// DATA level at most the holder's level, its own conditions (the CTDA
/// before DATA, run-on 0 the holder) true, and holding the perk whose NNAM
/// names it; reported on each AddPerk, never enforced (HasPerk 1 after
/// AddPerk in 4 of 4 cases that fail them).
pub const PERK_REQUIREMENTS: &str = "perk_requirements_conditions_v1";

/// PK1 (`--perk-damage-dealt`): the attacker's damage-dealt entry point
/// changes a hit's D before the resistance and the loss formula (6.5049
/// and 16.7549 for the player's shots at R 200; 2.1385 for an actor's hits
/// at R 50). Outside PK1's hits: [`PERK_DAMAGE_OUTSIDE_PK1`].
pub const PERK_DAMAGE_DEALT: &str = "perk_damage_dealt_before_resistance_v1";

/// Refuted by PK1 (`--perk-damage-taken`, kept for old runs): the target's
/// damage-taken entry point changes a hit's loss after the resistance and
/// the loss formula. PK1 read 0.6122 and 3.5664 at R 50 where this gives
/// 0.7885 and 12.
pub const PERK_DAMAGE_TAKEN: &str = "perk_damage_taken_after_loss_v1";

/// PK1 (`--perk-damage-taken-pre`): the target's damage-taken entry point
/// changes a hit's D before the resistance and the loss formula: at R 50,
/// x0.5 gives 0.6122 and a set of 12 gives 3.5664 (D' x (0.15 D'/50)^0.365
/// with D' 3.3 and 12). Measured for the player as the target of an
/// actor's physical hits; elsewhere [`PERK_DAMAGE_OUTSIDE_PK1`].
pub const PERK_DAMAGE_TAKEN_BEFORE_RESISTANCE_PK1: &str =
    "perk_damage_taken_before_resistance_pk1_v1";

/// Pending (the damage sites outside PK1's hits; held by the measured
/// preset): the damage-dealt and damage-taken entry points read as PK1
/// measured them on a hit PK1 did not read: a typed hit, a hit by an actor
/// other than the player on an actor other than the player, damage taken
/// by an actor other than the player, or the attacker's and the target's
/// entries on one hit when they do not all multiply (the attacker's
/// first), or a hit whose own D and resistance are not a pair PK1 read
/// with a perk (`crate::damage::PK1_ACTOR_R`, `PK1_PLAYER_R`).
pub const PERK_DAMAGE_OUTSIDE_PK1: &str = "perk_damage_sites_outside_pk1_v1";

/// Refuted by PK1 (`--perk-xp-gain`, kept for old runs): the player's XP
/// entry point changes a script reward's gain after av_reward_xp_av1_v1's
/// formula, direct or not. PK1 read 20 for a direct reward of 20 where
/// this gives 22.
pub const PERK_XP_GAIN: &str = "perk_xp_gain_after_formula_v1";

/// PK1 (`--perk-xp-gain-not-direct`): a reward that is not direct is
/// N (1 + 0.03 I) times every entry's value on the XP entry point (23, 25.3,
/// 26.565 at I 5 with x1.1, then x1.05 too); a direct reward takes no perk
/// (20).
pub const PERK_XP_GAIN_NOT_DIRECT_PK1: &str = "perk_xp_gain_not_direct_pk1_v1";

/// Pending (PK1 inconclusive: its item cases never moved): With
/// --perk-effect-magnitude (and --effects), the consumer's effect-magnitude
/// entry point changes each entry's magnitude of an ingestible it consumes
/// before the effect model plans it.
pub const PERK_EFFECT_MAGNITUDE: &str = "perk_effect_magnitude_consumed_v1";

/// Pending (PK1 inconclusive: its item cases never moved): With
/// --perk-effect-duration (and --effects), the consumer's effect-duration
/// entry point changes each entry's duration of an ingestible it consumes
/// before the effect model plans it; a result that is not whole seconds is
/// open.
pub const PERK_EFFECT_DURATION: &str = "perk_effect_duration_consumed_v1";

/// PK1 (`--cond-fn-277`, with `--actor-values`): condition function 277 is
/// the subject's base value of the actor value its first parameter names,
/// from the actor-value store's base (5 while the value was 7).
pub const COND_FN_277_BASE_ACTOR_VALUE: &str = "cond_fn_277_base_actor_value_v1";
