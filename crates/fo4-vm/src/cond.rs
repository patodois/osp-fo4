//! Conditions (`spec/conditions.md`, `spec/vm.md`, Conditions): a
//! three-valued evaluator over the CTDA lists read by
//! `fo4_plugin::condition`. A condition is true, false or undetermined;
//! only the functions in [`EVALUATED`] are evaluated, from the records and
//! the quest state a run keeps ([`Facts`]); every other function, and an
//! evaluated one whose inputs nothing settles, is undetermined with its
//! reason. A list is undetermined only when its determined conditions do
//! not already settle it (Kleene's three-valued AND and OR).
//!
//! Every meaning here is a pending rule (`cond_*` in `spec/hypotheses.tsv`):
//! how a list combines, what the operator code compares, the global bit,
//! the flag bits that make parameters name aliases or package data, and
//! each function index's meaning. None is measured in the running game,
//! and no public table of function indexes was read: the meanings of the
//! evaluated indexes were recognised from prior knowledge and kept because
//! the census of their parameters (`cond_census`) could have refuted them
//! and did not.
use crate::{bind, data, program::Library, rules};
use fo4_plugin::{
    actor::Context,
    condition::{self, flag, Comparison, Condition, Ctda},
    typed::Store,
    FormKey,
};
use std::collections::{BTreeMap, BTreeSet};

/// Why one condition is undetermined.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Why {
    /// The function index.
    pub function: u16,
    pub why: &'static str,
}

/// The value of a condition or a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Truth {
    True,
    False,
    /// The undetermined conditions that leave it open.
    Undetermined(Vec<Why>),
}
impl Truth {
    pub fn word(&self) -> &'static str {
        match self {
            Truth::True => "true",
            Truth::False => "false",
            Truth::Undetermined(_) => "undetermined",
        }
    }
    fn of(b: bool) -> Self {
        if b {
            Truth::True
        } else {
            Truth::False
        }
    }
    fn open(function: u16, why: &'static str) -> Self {
        Truth::Undetermined(vec![Why { function, why }])
    }
    /// Both: false when either is false, else undetermined when either
    /// is, with the reasons of both.
    pub fn and(self, other: Truth) -> Truth {
        match (self, other) {
            (Truth::False, _) | (_, Truth::False) => Truth::False,
            (Truth::True, t) | (t, Truth::True) => t,
            (Truth::Undetermined(mut a), Truth::Undetermined(b)) => {
                a.extend(b);
                Truth::Undetermined(a)
            }
        }
    }
}

/// How the conditions of a list combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combine {
    /// The candidate (`cond_list_or_groups_v1`): a condition with the OR
    /// bit is joined to the next by OR, others by AND, and OR binds
    /// tighter: the list is the AND of its OR groups.
    OrGroups,
    /// The alternative counted by the census: the connectors applied from
    /// left to right with no precedence.
    LeftToRight,
}

/// Function indexes the evaluator evaluates, with the rule each rests on.
/// The meanings were recognised from prior knowledge (no public table was
/// read); the census of their parameters supports them (`spec/conditions.md`).
pub const EVALUATED: [(u16, &str); 5] = [
    (56, rules::COND_FN_56),
    (58, rules::COND_FN_58),
    (59, rules::COND_FN_59),
    (74, rules::COND_FN_74),
    (576, rules::COND_FN_576),
];

/// Function indexes evaluated since the second conditions step, each
/// behind its own switch ([`Switches`]) and its own pending rule.
pub const ADDED: [(u16, &str); 5] = [
    (72, rules::COND_FN_72),
    (84, rules::COND_FN_84),
    (248, rules::COND_FN_248),
    (550, rules::COND_FN_550),
    (629, rules::COND_FN_629),
];

/// The function index read from the scene clock under
/// `cond_fn_131_action_percent_v1`, behind its own switch and off by
/// default (not one of [`ADDED`], which are on by default).
pub const ACTION_PERCENT: u16 = 131;

/// The function index read from the world model's positions under
/// `cond_fn_1_track_distance_v1`, behind its own switch and off by default
/// (not one of [`ADDED`]).
pub const DISTANCE: u16 = 1;

/// The function index read on the player from the caller's assumed sex
/// under `cond_fn_70_player_sex_v1`, behind its own switch and off by
/// default (not one of [`ADDED`]).
pub const PLAYER_SEX: u16 = 70;

/// The function index of an actor value on the subject, read from the
/// actor-value store under `cond_fn_14_actor_value_v1`, behind the store's
/// switch and off by default (not one of [`ADDED`]).
pub const ACTOR_VALUE: u16 = 14;

/// The function index of the subject's level, read from the actor-value
/// store under `cond_fn_80_level_v1`, behind the store's switch and off by
/// default (not one of [`ADDED`]).
pub const LEVEL: u16 = 80;

/// The function index of the count of an item the subject holds, read
/// from the inventory model under `cond_fn_47_item_count_v1`, behind the
/// model's switch and off by default (not one of [`ADDED`]).
pub const ITEM_COUNT: u16 = 47;
/// Function 561, a reference's location ref type, read only on an alias
/// search's candidate (`cond_fn_561_ref_type_v1`).
pub const REF_TYPE: u16 = 561;
/// Function 562, a keyword of the location the subject stands in, read only
/// on an alias search's candidate (`cond_fn_562_location_keyword_v1`).
pub const LOCATION_KEYWORD: u16 = 562;

/// Function indexes read from the state the engine holds or the records
/// give in the conditions state step (`spec/conditions.md`, The state
/// step), each behind its own switch (`--cond-fn-N`), off by default, and
/// its own pending rule. Function 74 is evaluated already; its switch
/// reads a global the run set under `--global-values` instead of the
/// stored value. Function 45 is a named placeholder: it is never answered.
pub const STATE: [(u16, &str); 14] = [
    (45, rules::COND_FN_45_DETECTION),
    (46, rules::COND_FN_46_RUN_DEAD),
    (67, rules::COND_FN_67_CELL),
    (70, rules::COND_FN_70_BASE_SEX),
    (71, rules::COND_FN_71_FACTION_BASE),
    (73, rules::COND_FN_73_FACTION_RANK),
    (74, rules::COND_FN_74_RUN_VALUE),
    (359, rules::COND_FN_359_LOCATION),
    (448, rules::COND_FN_448_PERK_BASE),
    (560, rules::COND_FN_560_KEYWORD_RECORDS),
    (214, rules::COND_FN_214_MAGIC_EFFECT),
    (264, rules::COND_FN_264_SPELL),
    (391, rules::COND_FN_391_FIRST_PERSON),
    (277, rules::COND_FN_277_BASE_ACTOR_VALUE),
];

/// The reason function 45 gives under its placeholder reading: detection is
/// not modelled.
pub const DETECTION: &str = "detection is not modelled: a named placeholder, never answered";
/// The reason function 391 gives under its placeholder reading
/// (`cond_fn_391_first_person_placeholder_v1`).
pub const FIRST_PERSON: &str =
    "the player's camera (first or third person) is a person's choice the run does not hold: a named placeholder, never answered";
/// The reason a placed actor's place gives under C1's reading of where it
/// is now (`cond_fn_67_359_current_place_c1_v1`).
pub const AI_PLACED: &str =
    "the run has not placed the actor: where the game's AI has put it is not in the state (C1: an actor's record place is not where it is)";

/// C1's readings of the condition functions (results/c1-windows-2026-12-05.json),
/// each behind its own switch, off by default; with every one off the
/// evaluator and the natives are the state step's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct C1 {
    /// `--faction-rank-not-member` (`faction_rank_not_member_c1_v1`):
    /// function 73 and `GetFactionRank` give -2 for a faction the actor's
    /// base does not list and the run did not change.
    pub rank_not_member: bool,
    /// `--cond-place-current` (`cond_fn_67_359_current_place_c1_v1`):
    /// functions 67 and 359 read where the run knows the subject is; a
    /// placed actor the run has not placed stays open.
    pub place_current: bool,
    /// `--cond-fn-359-parents` (`cond_fn_359_parent_grandparent_c1_v1`):
    /// function 359 is 1 for the parent and the grandparent of the current
    /// location; further up stays open.
    pub location_parents: bool,
    /// `--keywords-base-form` (`keyword_base_form_own_c1_v1`, with
    /// `--keywords-records`): `HasKeyword` on an actor base answers its own
    /// keywords, its race's not counted.
    pub keywords_base_form: bool,
}

/// C1's switches, each with its census words.
pub(crate) const C1_SWITCHES: [(&str, &str); 4] = [
    ("--faction-rank-not-member", "function 73 and GetFactionRank give -2 for a faction the actor's base does not list and the run did not change (C1, measured)"),
    ("--cond-place-current", "functions 67 and 359 read where the run knows the subject is now; a placed actor the run has not placed is open, its record place not read (C1, measured)"),
    ("--cond-fn-359-parents", "function 359 is 1 for the parent and the grandparent of the current location; further up is open (C1, measured)"),
    ("--keywords-base-form", "HasKeyword on an actor base answers its own keywords; its race's do not count (C1, measured)"),
];

impl C1 {
    /// Takes the switches out of `a`.
    pub fn take(a: &mut Vec<String>) -> Self {
        let mut flag = |name: &str| {
            let on = a.iter().any(|x| x == name);
            a.retain(|x| x != name);
            on
        };
        C1 {
            rank_not_member: flag(C1_SWITCHES[0].0),
            place_current: flag(C1_SWITCHES[1].0),
            location_parents: flag(C1_SWITCHES[2].0),
            keywords_base_form: flag(C1_SWITCHES[3].0),
        }
    }
    fn on(&self) -> [bool; 4] {
        [
            self.rank_not_member,
            self.place_current,
            self.location_parents,
            self.keywords_base_form,
        ]
    }
    /// The census lines of the switches on.
    pub fn census_lines(&self) -> Vec<String> {
        C1_SWITCHES
            .iter()
            .zip(self.on())
            .filter(|(_, o)| *o)
            .map(|((s, what), _)| format!("{what} ({s})"))
            .collect()
    }
}

/// The function index of a quest script variable (CIS2 names it;
/// `cond_fn_629_quest_variable_v1`), which waiting scenes are offered
/// again on under `scene_condition_recheck_variable_v1`.
pub const QUEST_VARIABLE: u16 = 629;

/// The object id the player reference word reads as under
/// `cond_player_reference_word_v1`: a word of the first plugin of the load
/// order naming that id, which no plugin defines.
pub const PLAYER_REFERENCE_ID: u32 = 0x14;

/// One side of a distance: the player or a placed reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Party {
    Player,
    Record(FormKey),
}

/// Record types of placed references, for the reference word of run-on 2.
pub const PLACED: [&[u8; 4]; 10] = [
    b"REFR", b"ACHR", b"PGRE", b"PMIS", b"PHZD", b"PARW", b"PBAR", b"PBEA", b"PCON", b"PFLA",
];

/// The reason a condition of a function index the evaluator does not
/// evaluate gives (or of one whose switch is off).
pub const NOT_EVALUATED: &str = "the function is not evaluated";

/// Which of the evaluators added after the first five are on. Each new
/// function index has its own switch, on by default; with every switch off
/// the evaluator is the one before they were added, and every census it
/// wrote reproduces byte for byte.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Switches {
    off: BTreeSet<u16>,
    /// The function indexes of the state step ([`STATE`]) whose reading is
    /// on (`--cond-fn-N`); off by default.
    state: BTreeSet<u16>,
    /// The run-on reading (`cond_run_on_subject_v1`): when off, every new
    /// evaluator that reads the subject leaves it undetermined.
    pub run_on_off: bool,
    /// C1's readings ([`C1`]), off by default.
    pub c1: C1,
}
impl Switches {
    /// Every evaluator on.
    pub const fn all() -> Self {
        Switches {
            off: BTreeSet::new(),
            state: BTreeSet::new(),
            run_on_off: false,
            c1: C1 {
                rank_not_member: false,
                place_current: false,
                location_parents: false,
                keywords_base_form: false,
            },
        }
    }
    /// Every evaluator added after the first five off.
    pub fn none() -> Self {
        let mut s = Self::all();
        for (f, _) in ADDED {
            s.off(f);
        }
        s.run_on_off = true;
        s
    }
    pub fn off(&mut self, function: u16) {
        self.off.insert(function);
    }
    /// Whether the evaluator of an added function index is on.
    pub fn on(&self, function: u16) -> bool {
        !self.off.contains(&function)
    }
    /// Turns on the state step's reading of a function index of [`STATE`];
    /// `false` (and nothing changed) for any other index.
    pub fn state_on(&mut self, function: u16) -> bool {
        if !STATE.iter().any(|(f, _)| *f == function) {
            return false;
        }
        self.state.insert(function);
        true
    }
    /// Whether the state step's reading of a function index is on.
    pub fn state(&self, function: u16) -> bool {
        self.state.contains(&function)
    }
    /// The state step's readings that are on, then C1's, as text (one
    /// line each).
    pub fn describe_state(&self) -> Vec<String> {
        let mut out: Vec<String> = STATE
            .iter()
            .filter(|(f, _)| self.state.contains(f))
            .map(|(f, r)| {
                format!("function {f} read from the run's state under {r} (--cond-fn-{f})")
            })
            .collect();
        out.extend(self.c1.census_lines());
        out
    }
    pub fn is_all(&self) -> bool {
        self.off.is_empty() && !self.run_on_off
    }
    /// The switches that are off, as text.
    pub fn describe(&self) -> String {
        let mut v: Vec<String> = self
            .off
            .iter()
            .map(|f| format!("function {f} off"))
            .collect();
        if self.run_on_off {
            v.push("run-on reading off".into());
        }
        v.join(", ")
    }
}

/// Every evaluator on: what [`Facts::switches`] answers by default.
pub static ALL_ON: Switches = Switches::all();

/// The rule of an evaluated function index.
pub fn rule_of(function: u16) -> Option<&'static str> {
    EVALUATED
        .iter()
        .chain(ADDED.iter())
        .find(|(f, _)| *f == function)
        .map(|(_, r)| *r)
}

/// Whether the index is one of the [`ADDED`] evaluators.
pub fn is_added(function: u16) -> bool {
    ADDED.iter().any(|(f, _)| *f == function)
}

/// What an evaluation reads: the store, and the state of quests and
/// globals. An `Err` is the reason the state does not settle it.
pub trait Facts {
    fn store(&self) -> &Store;
    /// The rules the measured preset holds (`crate::preset`), when it is on.
    fn preset(&self) -> Option<&crate::preset::Held> {
        None
    }
    /// Which added evaluators are on.
    fn switches(&self) -> &Switches {
        &ALL_ON
    }
    /// Whether the quest is running.
    fn quest_running(&mut self, quest: &FormKey) -> Result<bool, &'static str>;
    /// The quest's current stage.
    fn quest_stage(&mut self, quest: &FormKey) -> Result<i32, &'static str>;
    /// Whether the stage of the quest is done.
    fn stage_done(&mut self, quest: &FormKey, stage: i32) -> Result<bool, &'static str>;
    /// The value of a global.
    fn global(&mut self, global: &FormKey) -> Result<f32, &'static str>;
    /// The record a member of the story event being offered names (`K1`
    /// its keyword, `L1` its location; `None` for none), for function 576
    /// (`cond_fn_576_event_data_v1`). Outside a story event there is none.
    fn event_member(&mut self, code: [u8; 2]) -> Result<Option<FormKey>, &'static str> {
        let _ = code;
        Err("no story event is being offered")
    }
    /// The quest whose aliases run-on 5 names: the quest of the record the
    /// list belongs to (`cond_run_on_subject_v1`).
    fn owner(&self) -> Option<&FormKey> {
        None
    }
    /// The reference an alias of a quest holds (`None`: empty).
    fn alias_reference(
        &mut self,
        quest: &FormKey,
        alias: i32,
    ) -> Result<Option<FormKey>, &'static str> {
        let _ = (quest, alias);
        Err("alias state is not read here")
    }
    /// The value of a variable (lower case) of the scripts attached to a
    /// quest, as a number (function 629).
    fn quest_variable(&mut self, quest: &FormKey, name: &str) -> Result<f32, &'static str> {
        let _ = (quest, name);
        Err("script variables are not read here")
    }
    /// Whether a scene plays (function 248).
    fn scene_playing(&mut self, scene: &FormKey) -> Result<bool, &'static str> {
        let _ = scene;
        Err("scene state is not read here")
    }
    /// Whether the action of that index of a scene is complete (550).
    fn scene_action_complete(
        &mut self,
        scene: &FormKey,
        action: u32,
    ) -> Result<bool, &'static str> {
        let _ = (scene, action);
        Err("scene state is not read here")
    }
    /// The rule the answer of function 550 rests on besides its own, when
    /// it reads the scene clock's actions (`cond_fn_550_clock_actions_v1`).
    fn action_rule(&self) -> Option<&'static str> {
        None
    }
    /// Whether function 131 is read from the scene clock
    /// (`cond_fn_131_action_percent_v1`); off, it is not evaluated, as
    /// before.
    fn action_percent_on(&self) -> bool {
        false
    }
    /// How far, in percent, the action of that index of a scene has run
    /// on the scene clock (function 131).
    fn action_percent(&mut self, scene: &FormKey, action: u32) -> Result<f32, &'static str> {
        let _ = (scene, action);
        Err("scene state is not read here")
    }
    /// How many actors of a base have died (function 84).
    fn dead_count(&mut self, base: &FormKey) -> Result<f32, &'static str> {
        let _ = base;
        Err("deaths are not kept by a run")
    }
    /// Bound of one record read.
    fn max_memory(&self) -> u64 {
        1 << 24
    }
    /// The base object a placed reference names (NAME).
    fn reference_base(&mut self, reference: &FormKey) -> Result<FormKey, &'static str> {
        let b = fo4_core::Budget::new(self.max_memory());
        crate::bind::base_of(self.store(), reference, &b)
            .map_err(|_| "the reference could not be read")?
            .ok_or("the reference has no base")
    }
    /// The base of a party of the conversation a dialogue line is tried
    /// in (`dialogue_conversation_parties_v1`): run-on 0 the speaker,
    /// run-on 1 the one spoken to. `None` outside a conversation (and for
    /// any other run-on word), where the run-on reading answers as before.
    fn party_base(&mut self, run_on: u32) -> Option<Result<FormKey, &'static str>> {
        let _ = run_on;
        None
    }
    /// Whether function 1 is read from the world model's positions
    /// (`cond_fn_1_track_distance_v1`); off, it is not evaluated, as before.
    fn distance_on(&self) -> bool {
        false
    }
    /// Whether a reference word naming the first plugin's id 0x14, which no
    /// plugin defines, stands for the player
    /// (`cond_player_reference_word_v1`); off, it names no record, as
    /// before.
    fn player_word_on(&self) -> bool {
        false
    }
    /// The caller's assumed sex of the player (0 or 1), read by function 70
    /// on the player (`cond_fn_70_player_sex_v1`); `None`: not evaluated,
    /// as before.
    fn player_sex(&self) -> Option<u32> {
        None
    }
    /// The reference or the player an alias of a quest holds, for function
    /// 1 (`None`: empty).
    fn alias_party(&mut self, quest: &FormKey, alias: i32) -> Result<Option<Party>, &'static str> {
        self.alias_reference(quest, alias)
            .map(|r| r.map(Party::Record))
    }
    /// The distance between two parties at the run's present second, in
    /// world units (function 1).
    fn distance(&mut self, a: &Party, b: &Party) -> Result<f32, &'static str> {
        let _ = (a, b);
        Err("positions are not read here")
    }
    /// Whether functions 14 and 80 are read from the actor-value store
    /// (`quest_run --actor-values`); off, they are not evaluated, as before.
    fn actor_values_on(&self) -> bool {
        false
    }
    /// The value of an actor value (its record key) of a party: the
    /// caller's assumption (`--assume-actor-value`, an explicit override),
    /// else the store (function 14).
    fn actor_value(
        &mut self,
        who: &Party,
        av: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let _ = (who, av, used);
        Err("actor values are not kept here")
    }
    /// The base value of an actor value (its record key) of a party, from
    /// the store (function 277 under `cond_fn_277_base_actor_value_v1`).
    fn base_actor_value(
        &mut self,
        who: &Party,
        av: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let _ = (who, av, used);
        Err("actor values are not kept here")
    }
    /// A party's level, from the store (function 80).
    fn level(
        &mut self,
        who: &Party,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let _ = (who, used);
        Err("levels are not kept here")
    }
    /// Whether function 47 is read from the inventory model (`quest_run
    /// --inventories`); off, it is not evaluated, as before.
    fn items_on(&self) -> bool {
        false
    }
    /// The count of an item (its record key) a party holds: the caller's
    /// assumption (`--assume-item-count`, an explicit override), else the
    /// model (function 47).
    fn item_count(
        &mut self,
        who: &Party,
        item: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let _ = (who, item, used);
        Err("inventories are not kept here")
    }
    /// The party a conversation's run-on word names (0 the speaker, 1 the
    /// one spoken to; `dialogue_conversation_parties_v1`); `None` outside a
    /// conversation and for other words.
    fn conversation_party(&mut self, run_on: u32) -> Option<Result<Party, &'static str>> {
        let _ = run_on;
        None
    }
    /// The party the subject (run-on word 0) names outside a conversation:
    /// the player in a scene's phase lists under
    /// `cond_scene_subject_player_v1` (`--scene-subject-player`); `None`
    /// elsewhere.
    fn subject_party(&mut self) -> Option<Party> {
        None
    }
    /// The base of a party for the state step's functions (a placed
    /// reference's `NAME`; the player's base where the caller names it).
    fn state_base(&mut self, who: &Party) -> Result<FormKey, &'static str> {
        let max = self.max_memory();
        crate::condstate::base_of_party(self.store(), max, who, None)
    }
    /// A party's rank in a faction (record key): `Some` when a member or
    /// listed, `None` when not (functions 71 and 73; the base's `SNAM`).
    fn faction_rank(&mut self, who: &Party, faction: &str) -> Result<Option<i32>, &'static str> {
        let base = self.state_base(who)?;
        let max = self.max_memory();
        Ok(crate::condstate::faction_ranks(self.store(), max, &base)?
            .get(faction)
            .copied())
    }
    /// Whether a party has a perk (record key; function 448, the base's
    /// `PRKR`).
    fn has_perk(&mut self, who: &Party, perk: &str) -> Result<bool, &'static str> {
        let base = self.state_base(who)?;
        let max = self.max_memory();
        Ok(crate::condstate::perks(self.store(), max, &base)?.contains(perk))
    }
    /// Whether a party has a keyword (function 560; the base's and its
    /// race's `KWDA`).
    fn has_keyword(&mut self, who: &Party, keyword: &FormKey) -> Result<bool, &'static str> {
        let base = self.state_base(who)?;
        let max = self.max_memory();
        crate::condstate::base_has_keyword(self.store(), max, &base, keyword)
    }
    /// A party's ACBS bit 0 (function 70 on an actor that is not the
    /// player).
    fn base_sex(&mut self, who: &Party) -> Result<u32, &'static str> {
        if *who == Party::Player {
            return Err("the player's sex is the caller's (--cond-70-player-sex)");
        }
        let base = self.state_base(who)?;
        let max = self.max_memory();
        crate::condstate::sex(self.store(), max, &base)
    }
    /// Whether a party is dead (function 46).
    fn state_dead(&mut self, who: &Party) -> Result<bool, &'static str> {
        let _ = who;
        Err("deaths are not kept here")
    }
    /// Whether a party has a magic effect active (record key; function
    /// 214, `crate::effects`).
    fn has_magic_effect(&mut self, who: &Party, effect: &str) -> Result<bool, &'static str> {
        let _ = (who, effect);
        Err("effects are not kept here")
    }
    /// Whether a party has a spell (record key; function 264,
    /// `crate::effects`).
    fn has_spell(&mut self, who: &Party, spell: &str) -> Result<bool, &'static str> {
        let _ = (who, spell);
        Err("spells are not kept here")
    }
    /// The target of the effect whose conditions are evaluated: the
    /// subject of run-on 0 (`effect_conditions_at_start_v1`).
    fn effect_target(&self) -> Option<Party> {
        None
    }
    /// The cell a party stands in (functions 67 and 359).
    fn state_cell(
        &mut self,
        who: &Party,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<FormKey, &'static str> {
        let _ = (who, used);
        Err("positions are not read here")
    }
    /// Whether the run placed a placed actor itself (a native's move or the
    /// caller's assumed move), so that where it is now is the run's
    /// (`cond_fn_67_359_current_place_c1_v1`); no run places one here.
    fn run_placed(&mut self, who: &Party) -> bool {
        let _ = who;
        false
    }
    /// Whether the run left a party's membership of a faction as its
    /// records give it (no `SetFactionRank`, `RemoveFromFaction` or
    /// `RemoveFromAllFactions` on it); no run changes one here.
    fn faction_unchanged(&mut self, who: &Party, faction: &str) -> bool {
        let _ = (who, faction);
        true
    }
    /// A global's value for function 74; the state step's reading of a
    /// global the run set overrides [`Facts::global`] where a run keeps it.
    fn global_with(
        &mut self,
        global: &FormKey,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let _ = used;
        self.global(global)
    }
    /// A value the caller assumes for every condition of a function index
    /// (a caller assumption, not a rule: `quest_run --assume-cond`).
    fn assumed(&self, function: u16) -> Option<f32> {
        let _ = function;
        None
    }
    /// Sets the reference an alias search tries as the subject (run-on word
    /// 0) of the next lists, `None` to end the search
    /// (`quest_alias_match_conditions_v1`); `false` when these facts cannot
    /// try one.
    fn set_fill_candidate(&mut self, candidate: Option<FormKey>) -> bool {
        let _ = candidate;
        false
    }
    /// The reference an alias search tries now.
    fn fill_candidate(&self) -> Option<&FormKey> {
        None
    }
    /// The cell a search's candidate stands in (function 562): where the
    /// run's world model places it, else where its record places it.
    fn candidate_cell(
        &mut self,
        candidate: &FormKey,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<FormKey, &'static str> {
        self.state_cell(&Party::Record(candidate.clone()), used)
    }
    /// [`crate::matchfill::keyword_in_no_source`] for a search's candidate,
    /// with the object modifications' keywords where these facts read them.
    fn keyword_in_no_source(
        &mut self,
        base: &FormKey,
        keyword: &FormKey,
    ) -> Result<bool, &'static str> {
        let max = self.max_memory();
        crate::matchfill::keyword_in_no_source(self.store(), max, base, keyword, None)
    }
    /// Whether a reference carries a location ref type (function 561 on a
    /// search's candidate).
    fn ref_has_type(
        &mut self,
        reference: &FormKey,
        ref_type: &FormKey,
    ) -> Result<bool, &'static str> {
        let _ = (reference, ref_type);
        Err("location ref types are not read here")
    }
}

/// The winning record of type `sig` a word names, read as a FormID
/// through the record's plugin.
fn record(
    facts: &dyn Facts,
    ctx: Context<'_>,
    raw: u32,
    file: &str,
    sig: &[u8; 4],
) -> Result<FormKey, &'static str> {
    let k = condition::form(ctx, raw, file, 0)
        .map_err(|_| "a parameter is not a FormID")?
        .ok_or("a parameter is zero")?;
    if facts.store().signature(&k) != Some(*sig) {
        return Err(match sig {
            b"QUST" => "a parameter names no winning QUST",
            b"SCEN" => "a parameter names no winning SCEN",
            b"NPC_" => "a parameter names no winning NPC_",
            b"FACT" => "a parameter names no winning FACT",
            b"PERK" => "a parameter names no winning PERK",
            b"KYWD" => "a parameter names no winning KYWD",
            b"CELL" => "a parameter names no winning CELL",
            b"LCTN" => "a parameter names no winning LCTN",
            b"LCRT" => "a parameter names no winning LCRT",
            b"MGEF" => "a parameter names no winning MGEF",
            b"SPEL" => "a parameter names no winning SPEL",
            _ => "a parameter names no winning GLOB",
        });
    }
    Ok(k)
}

/// The placed reference a condition runs on (`cond_run_on_subject_v1`):
/// run-on 2, the reference word; run-on 5, the reference the alias of
/// the last word of the owning quest holds. Any other run-on word names a
/// subject the interpreter does not know.
pub fn subject(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
) -> Result<FormKey, &'static str> {
    if facts.switches().run_on_off {
        return Err("the run-on reading is off");
    }
    if c.flags() & flag::SWAP != 0 {
        return Err("subject and target are swapped");
    }
    match c.run_on {
        2 => {
            let k = condition::form(ctx, c.reference, file, 0)
                .map_err(|_| "the reference word is not a FormID")?
                .ok_or("the reference word is zero")?;
            match facts.store().signature(&k) {
                Some(s) if PLACED.contains(&&s) => Ok(k),
                Some(_) => Err("the reference word names no placed reference"),
                None => Err("the reference word names no record the data defines"),
            }
        }
        5 => {
            let q = facts
                .owner()
                .cloned()
                .ok_or("the list has no owning quest")?;
            facts
                .alias_reference(&q, c.param3)?
                .ok_or("the alias holds no reference")
        }
        0 if facts.fill_candidate().is_some() => {
            Ok(facts.fill_candidate().cloned().expect("checked"))
        }
        _ => Err("the condition runs on a subject the interpreter does not know"),
    }
}

/// A reference word as a party of function 1: a placed reference, or,
/// with `cond_player_reference_word_v1`, the player for the first plugin's
/// id 0x14 that no plugin defines.
fn party_word(
    raw: u32,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<Party, &'static str> {
    let k = condition::form(ctx, raw, file, 0)
        .map_err(|_| "the reference word is not a FormID")?
        .ok_or("the reference word is zero")?;
    match facts.store().signature(&k) {
        Some(s) if PLACED.contains(&&s) => Ok(Party::Record(k)),
        Some(_) => Err("the reference word names no placed reference"),
        None => {
            let first = ctx.order.headers().first().map(|h| h.name.as_str());
            if facts.player_word_on()
                && k.object_id == PLAYER_REFERENCE_ID
                && first.is_some_and(|n| n.eq_ignore_ascii_case(&k.plugin))
            {
                used.insert(rules::COND_PLAYER_WORD);
                Ok(Party::Player)
            } else {
                Err("the reference word names no record the data defines")
            }
        }
    }
}

/// The actor a condition of function 14 or 80 runs on: the conversation's
/// party for run-on 0 and 1 in a conversation, the reference word for
/// run-on 2 (the player's word under `cond_player_reference_word_v1`), the
/// owning quest's alias for run-on 5 (`cond_run_on_subject_v1`).
fn actor_subject(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<Party, &'static str> {
    if facts.switches().run_on_off {
        return Err("the run-on reading is off");
    }
    if c.flags() & flag::SWAP != 0 {
        return Err("subject and target are swapped");
    }
    if c.run_on == 0 {
        if let Some(p) = facts.effect_target() {
            return Ok(p);
        }
        if let Some(k) = facts.fill_candidate() {
            return Ok(Party::Record(k.clone()));
        }
    }
    if let Some(p) = facts.conversation_party(c.run_on) {
        return p;
    }
    match c.run_on {
        0 => scene_subject(facts, used),
        2 => party_word(c.reference, ctx, file, facts, used),
        5 => {
            let q = facts
                .owner()
                .cloned()
                .ok_or("the list has no owning quest")?;
            facts
                .alias_party(&q, c.param3)?
                .ok_or("the alias holds no reference")
        }
        _ => Err("the condition runs on a subject the interpreter does not know"),
    }
}

/// The subject (run-on word 0) outside a conversation: the player in a
/// scene's phase lists under `cond_scene_subject_player_v1`, else a
/// subject the interpreter does not know.
fn scene_subject(
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<Party, &'static str> {
    match facts.subject_party() {
        Some(p) => {
            used.insert(rules::COND_SCENE_SUBJECT_PLAYER);
            Ok(p)
        }
        None => Err("the condition runs on a subject the interpreter does not know"),
    }
}

/// Function 1 from the world model's positions
/// (`cond_fn_1_track_distance_v1`): the subject by the run-on word (2 the
/// reference word, 5 an alias of the owning quest), the other party by
/// parameter 1 (a placed reference, or with the aliases flag an alias of
/// the owning quest).
fn distance_value(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<f32, &'static str> {
    let (a, b) = distance_parties(c, ctx, file, facts, used)?;
    facts.distance(&a, &b)
}

/// The two parties of a function 1 condition (see [`distance_value`]).
pub fn distance_parties(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<(Party, Party), &'static str> {
    if facts.switches().run_on_off {
        return Err("the run-on reading is off");
    }
    if c.flags() & (flag::SWAP | flag::PACK_DATA) != 0 {
        return Err("subject and target are swapped, or the parameters name package data");
    }
    let alias = |facts: &mut dyn Facts, id: i32| -> Result<Party, &'static str> {
        let q = facts
            .owner()
            .cloned()
            .ok_or("the list has no owning quest")?;
        facts
            .alias_party(&q, id)?
            .ok_or("the alias holds no reference")
    };
    let a = match c.run_on {
        0 if facts.fill_candidate().is_some() => {
            Party::Record(facts.fill_candidate().cloned().expect("checked"))
        }
        0 => scene_subject(facts, used)?,
        2 => party_word(c.reference, ctx, file, facts, used)?,
        5 => alias(facts, c.param3)?,
        _ => return Err("the condition runs on a subject the interpreter does not know"),
    };
    let b = if c.flags() & flag::ALIASES != 0 {
        let id = i32::try_from(c.param1).map_err(|_| "an alias index out of range")?;
        alias(facts, id)?
    } else {
        party_word(c.param1, ctx, file, facts, used)?
    };
    Ok((a, b))
}

/// The cell a party stands in for functions 67 and 359: where the facts
/// place it, and under C1's reading (`--cond-place-current`) a placed
/// actor only where the run placed it.
fn subject_cell(
    facts: &mut dyn Facts,
    who: &Party,
    c1: C1,
    used: &mut BTreeSet<&'static str>,
) -> Result<FormKey, &'static str> {
    if !c1.place_current {
        return facts.state_cell(who, used);
    }
    if let Party::Record(k) = who {
        if facts.store().signature(k) == Some(*b"ACHR") && !facts.run_placed(who) {
            return Err(AI_PLACED);
        }
    }
    let cell = facts.state_cell(who, used)?;
    used.insert(rules::PLACE_CURRENT_C1);
    Ok(cell)
}

/// The value of a condition of a function of [`STATE`] (but 74) whose
/// switch is on, from the subject the run-on word names.
fn state_value(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<f32, &'static str> {
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    let f = c.function;
    if f == 45 {
        return Err(DETECTION);
    }
    if f == 391 {
        return Err(FIRST_PERSON);
    }
    let who = actor_subject(c, ctx, file, facts, used)?;
    let c1 = facts.switches().c1;
    let rule = STATE
        .iter()
        .find(|(x, _)| *x == f)
        .map(|(_, r)| *r)
        .ok_or(NOT_EVALUATED)?;
    let v = match f {
        46 => facts.state_dead(&who).map(b),
        67 => {
            let want = record(facts, ctx, c.param1, file, b"CELL")?;
            subject_cell(facts, &who, c1, used).map(|at| b(at == want))
        }
        70 => facts.base_sex(&who).map(|s| b(s == c.param1)),
        71 => {
            let k = record(facts, ctx, c.param1, file, b"FACT")?;
            facts
                .faction_rank(&who, &bind::record_key(&k))
                .map(|r| b(r.is_some_and(|r| r >= 0)))
        }
        73 => {
            let k = record(facts, ctx, c.param1, file, b"FACT")?;
            let fk = bind::record_key(&k);
            match facts.faction_rank(&who, &fk)? {
                Some(r) => Ok(r as f32),
                None if c1.rank_not_member && facts.faction_unchanged(&who, &fk) => {
                    used.insert(rules::FACTION_RANK_NOT_MEMBER_C1);
                    Ok(-2.0)
                }
                None => Err("not in the faction: the value for no membership is not established"),
            }
        }
        359 => {
            let want = record(facts, ctx, c.param1, file, b"LCTN")?;
            let cell = subject_cell(facts, &who, c1, used)?;
            let max = facts.max_memory();
            let at = crate::condstate::cell_location(facts.store(), max, &cell)?;
            if c1.location_parents {
                match crate::condstate::location_steps(facts.store(), max, &at, &want)? {
                    Some(1 | 2) => {
                        used.insert(rules::LOCATION_PARENTS_C1);
                        Ok(1.0)
                    }
                    Some(0) => Ok(1.0),
                    Some(_) => Err(crate::condstate::ABOVE_GRANDPARENT),
                    None => Ok(0.0),
                }
            } else {
                crate::condstate::location_is(facts.store(), max, &at, &want).map(b)
            }
        }
        277 => {
            let k = record(facts, ctx, c.param1, file, b"AVIF")?;
            facts.base_actor_value(&who, &bind::record_key(&k), used)
        }
        448 => {
            let k = record(facts, ctx, c.param1, file, b"PERK")?;
            facts.has_perk(&who, &bind::record_key(&k)).map(b)
        }
        214 => {
            let k = record(facts, ctx, c.param1, file, b"MGEF")?;
            facts.has_magic_effect(&who, &bind::record_key(&k)).map(b)
        }
        264 => {
            let k = record(facts, ctx, c.param1, file, b"SPEL")?;
            facts.has_spell(&who, &bind::record_key(&k)).map(b)
        }
        560 => {
            let k = record(facts, ctx, c.param1, file, b"KYWD")?;
            match facts.has_keyword(&who, &k) {
                // A search's candidate whose base the records leave open:
                // absent from every source its template can give
                // (`quest_alias_match_conditions_v1`).
                Err(why)
                    if facts.fill_candidate().is_some()
                        && (why == crate::condstate::TEMPLATED
                            || why == crate::condstate::NOT_WHOLE) =>
                {
                    let base = facts.state_base(&who)?;
                    facts
                        .keyword_in_no_source(&base, &k)
                        .map_err(|_| why)
                        .map(b)
                }
                r => r.map(b),
            }
        }
        _ => Err(NOT_EVALUATED),
    }?;
    used.insert(rule);
    Ok(v)
}

/// The function's value of one condition, as a number.
fn function_value(
    c: &Ctda,
    cis2: Option<&[u8]>,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Result<f32, &'static str> {
    let b = |v: bool| if v { 1.0 } else { 0.0 };
    match c.function {
        56 => {
            let q = record(facts, ctx, c.param1, file, b"QUST")?;
            facts.quest_running(&q).map(b)
        }
        58 => {
            let q = record(facts, ctx, c.param1, file, b"QUST")?;
            facts.quest_stage(&q).map(|n| n as f32)
        }
        59 => {
            let q = record(facts, ctx, c.param1, file, b"QUST")?;
            let n = i32::try_from(c.param2).map_err(|_| "the stage parameter is out of range")?;
            facts.stage_done(&q, n).map(b)
        }
        74 => {
            let g = record(facts, ctx, c.param1, file, b"GLOB")?;
            if facts.switches().state(74) {
                facts.global_with(&g, used)
            } else {
                facts.global(&g)
            }
        }
        576 => {
            // Parameter 1: a u16 selector, then a two-character member code
            // (spec/story-manager.md); only selector 0 has a candidate.
            let p = c.param1.to_le_bytes();
            if u16::from_le_bytes([p[0], p[1]]) != 0 {
                return Err("a selector of function 576 without a candidate meaning");
            }
            let code = [p[2], p[3]];
            if !matches!(&code, b"K1" | b"L1") {
                return Err("an event member function 576 is not evaluated for");
            }
            let member = facts.event_member(code)?;
            let want = condition::form(ctx, c.param2, file, 0)
                .map_err(|_| "a parameter is not a FormID")?;
            Ok(b(member == want))
        }
        72 => {
            let want = condition::form(ctx, c.param1, file, 0)
                .map_err(|_| "a parameter is not a FormID")?
                .ok_or("a parameter is zero")?;
            let base = match facts.party_base(c.run_on) {
                Some(party) => {
                    if facts.switches().run_on_off {
                        return Err("the run-on reading is off");
                    }
                    if c.flags() & flag::SWAP != 0 {
                        return Err("subject and target are swapped");
                    }
                    party?
                }
                None => {
                    let r = subject(c, ctx, file, facts)?;
                    facts.reference_base(&r)?
                }
            };
            Ok(b(base == want))
        }
        84 => {
            let n = record(facts, ctx, c.param1, file, b"NPC_")?;
            facts.dead_count(&n)
        }
        248 => {
            let s = record(facts, ctx, c.param1, file, b"SCEN")?;
            facts.scene_playing(&s).map(b)
        }
        550 => {
            let s = record(facts, ctx, c.param1, file, b"SCEN")?;
            facts.scene_action_complete(&s, c.param2).map(b)
        }
        629 => {
            let q = record(facts, ctx, c.param1, file, b"QUST")?;
            let name = cis2.ok_or("the condition has no CIS2")?;
            facts.quest_variable(&q, &fo4_pex::index::lower(name))
        }
        _ => Err(NOT_EVALUATED),
    }
}

/// Evaluates one condition; adds the rules it relied on to `used`. The
/// condition's texts are not read: [`eval_condition`] reads them.
pub fn eval_term(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    eval_with_text(c, None, ctx, file, facts, used)
}

/// Evaluates one condition with its texts (function 629 reads CIS2).
pub fn eval_condition(
    c: &Condition,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    eval_with_text(&c.ctda, c.cis2.as_deref(), ctx, file, facts, used)
}

/// One condition; under the measured preset (`crate::preset`) a value that
/// rests on a held rule leaves the condition undetermined.
fn eval_with_text(
    c: &Ctda,
    cis2: Option<&[u8]>,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    let Some(held) = facts.preset().cloned() else {
        return eval_with_text_open(c, cis2, ctx, file, facts, used);
    };
    let mut mine = BTreeSet::new();
    let t = eval_with_text_open(c, cis2, ctx, file, facts, &mut mine);
    if held.among(&mine).is_some() {
        return Truth::open(c.function, crate::preset::HELD);
    }
    used.extend(mine);
    t
}

fn eval_with_text_open(
    c: &Ctda,
    cis2: Option<&[u8]>,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    used.insert(rules::COND_LAYOUT);
    let f = c.function;
    if let Some(v) = facts.assumed(f) {
        // A caller assumption: the function's value is given, the
        // comparison is read as for an evaluated function.
        return compare(c, v, ctx, file, facts, used);
    }
    if f == ACTION_PERCENT && facts.action_percent_on() {
        // Function 131 read from the scene clock, off by default
        // (`cond_fn_131_action_percent_v1`).
        used.insert(rules::COND_FLAGS);
        if c.flags() & (flag::ALIASES | flag::PACK_DATA) != 0 {
            return Truth::open(f, "the parameters name aliases or package data");
        }
        used.insert(rules::COND_FN_131);
        let v = record(facts, ctx, c.param1, file, b"SCEN")
            .and_then(|s| facts.action_percent(&s, c.param2));
        return match v {
            Ok(v) => compare(c, v, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    if f == PLAYER_SEX {
        if let Some(sex) = facts.player_sex() {
            // Function 70 on the player from the caller's assumed sex, off
            // by default (`cond_fn_70_player_sex_v1`): only a condition run
            // on the reference word that stands for the player.
            let on_player = c.run_on == 2
                && c.flags() & (flag::SWAP | flag::ALIASES | flag::PACK_DATA) == 0
                && !facts.switches().run_on_off
                && matches!(
                    party_word(c.reference, ctx, file, facts, used),
                    Ok(Party::Player)
                );
            if on_player {
                used.insert(rules::COND_FLAGS);
                used.insert(rules::COND_RUN_ON);
                used.insert(rules::COND_FN_70_PLAYER_SEX);
                let v = if c.param1 == sex { 1.0 } else { 0.0 };
                return compare(c, v, ctx, file, facts, used);
            }
        }
    }
    if f == DISTANCE && facts.distance_on() {
        // Function 1 read from the world model, off by default
        // (`cond_fn_1_track_distance_v1`).
        used.insert(rules::COND_FLAGS);
        used.insert(rules::COND_RUN_ON);
        used.insert(rules::COND_FN_1_TRACK);
        return match distance_value(c, ctx, file, facts, used) {
            Ok(v) => compare(c, v, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    if f == ITEM_COUNT && facts.items_on() {
        // Function 47 read from the inventory model, off by default
        // (`cond_fn_47_item_count_v1`).
        used.insert(rules::COND_FLAGS);
        used.insert(rules::COND_RUN_ON);
        if c.flags() & (flag::ALIASES | flag::PACK_DATA) != 0 {
            return Truth::open(f, "the parameters name aliases or package data");
        }
        let v = actor_subject(c, ctx, file, facts, used).and_then(|who| {
            let k = condition::form(ctx, c.param1, file, 0)
                .map_err(|_| "a parameter is not a FormID")?
                .ok_or("a parameter is zero")?;
            used.insert(rules::COND_FN_47);
            facts.item_count(&who, &bind::record_key(&k), used)
        });
        return match v {
            Ok(v) => compare(c, v, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    if (f == ACTOR_VALUE || f == LEVEL) && facts.actor_values_on() {
        // Functions 14 and 80 read from the actor-value store, off by
        // default (`cond_fn_14_actor_value_v1`, `cond_fn_80_level_v1`).
        used.insert(rules::COND_FLAGS);
        used.insert(rules::COND_RUN_ON);
        if c.flags() & (flag::ALIASES | flag::PACK_DATA) != 0 {
            return Truth::open(f, "the parameters name aliases or package data");
        }
        let v = actor_subject(c, ctx, file, facts, used).and_then(|who| {
            if f == ACTOR_VALUE {
                let k = condition::form(ctx, c.param1, file, 0)
                    .map_err(|_| "a parameter is not a FormID")?
                    .ok_or("a parameter is zero")?;
                used.insert(rules::COND_FN_14);
                facts.actor_value(&who, &bind::record_key(&k), used)
            } else {
                used.insert(rules::COND_FN_80);
                facts.level(&who, used)
            }
        });
        return match v {
            Ok(v) => compare(c, v, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    if (f == REF_TYPE || f == LOCATION_KEYWORD) && facts.fill_candidate().is_some() {
        // Functions 561 and 562 on an alias search's candidate, read only
        // inside the search (`quest_alias_match_conditions_v1`).
        used.insert(rules::COND_FLAGS);
        used.insert(rules::COND_RUN_ON);
        if c.flags() & (flag::ALIASES | flag::PACK_DATA | flag::SWAP) != 0 || c.run_on != 0 {
            return Truth::open(f, "the condition does not run on the search's candidate");
        }
        let k = facts.fill_candidate().cloned().expect("checked");
        let v = if f == REF_TYPE {
            used.insert(rules::COND_FN_561);
            record(facts, ctx, c.param1, file, b"LCRT").and_then(|t| facts.ref_has_type(&k, &t))
        } else {
            used.insert(rules::COND_FN_562);
            record(facts, ctx, c.param1, file, b"KYWD").and_then(|kw| {
                let cell = facts.candidate_cell(&k, used)?;
                let max = facts.max_memory();
                match crate::matchfill::candidate_location(facts.store(), max, &cell)? {
                    Some(at) => {
                        crate::matchfill::location_has_keyword(facts.store(), max, &at, &kw)
                    }
                    // A cell (and, outside, its worldspace) naming no
                    // location: the subject stands in none.
                    None => Ok(false),
                }
            })
        };
        return match v {
            Ok(v) => compare(c, if v { 1.0 } else { 0.0 }, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    if f != 74 && facts.switches().state(f) {
        // The state step's reading of the function, off by default
        // (`spec/conditions.md`, The state step).
        used.insert(rules::COND_FLAGS);
        used.insert(rules::COND_RUN_ON);
        if c.flags() & (flag::ALIASES | flag::PACK_DATA) != 0 {
            return Truth::open(f, "the parameters name aliases or package data");
        }
        return match state_value(c, ctx, file, facts, used) {
            Ok(v) => compare(c, v, ctx, file, facts, used),
            Err(why) => Truth::open(f, why),
        };
    }
    let Some(rule) = rule_of(f).filter(|_| !is_added(f) || facts.switches().on(f)) else {
        return Truth::open(f, NOT_EVALUATED);
    };
    used.insert(rules::COND_FLAGS);
    if c.flags() & (flag::ALIASES | flag::PACK_DATA) != 0 {
        return Truth::open(f, "the parameters name aliases or package data");
    }
    used.insert(rule);
    if f == 72 {
        used.insert(rules::COND_RUN_ON);
    }
    if f == 550 {
        if let Some(r) = facts.action_rule() {
            used.insert(r);
        }
    }
    let v = match function_value(c, cis2, ctx, file, facts, used) {
        Ok(v) => v,
        Err(why) => return Truth::open(f, why),
    };
    compare(c, v, ctx, file, facts, used)
}

/// Compares a function's value `v` with the condition's comparison value
/// under its operator code.
fn compare(
    c: &Ctda,
    v: f32,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    let f = c.function;
    let against = match c.comparison() {
        Comparison::Float(x) => x,
        Comparison::Global(raw) => {
            used.insert(rules::COND_GLOBAL);
            match record(facts, ctx, raw, file, b"GLOB").and_then(|g| facts.global(&g)) {
                Ok(x) => x,
                Err(why) => return Truth::open(f, why),
            }
        }
    };
    if !v.is_finite() || !against.is_finite() {
        return Truth::open(f, "a value is not finite");
    }
    used.insert(rules::COND_OPS);
    match c.operator() {
        0 => Truth::of(v == against),
        1 => Truth::of(v != against),
        2 => Truth::of(v > against),
        3 => Truth::of(v >= against),
        4 => Truth::of(v < against),
        5 => Truth::of(v <= against),
        _ => Truth::open(f, "an operator code without a candidate meaning"),
    }
}

/// [`eval_term`] with the rules it relied on.
pub fn eval_one(
    c: &Ctda,
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
) -> (Truth, BTreeSet<&'static str>) {
    let mut used = BTreeSet::new();
    let t = eval_term(c, ctx, file, facts, &mut used);
    (t, used)
}

fn and3(a: Truth, b: Truth) -> Truth {
    match (a, b) {
        (Truth::False, _) | (_, Truth::False) => Truth::False,
        (Truth::True, x) | (x, Truth::True) => x,
        (Truth::Undetermined(mut x), Truth::Undetermined(y)) => {
            x.extend(y);
            Truth::Undetermined(x)
        }
    }
}
fn or3(a: Truth, b: Truth) -> Truth {
    match (a, b) {
        (Truth::True, _) | (_, Truth::True) => Truth::True,
        (Truth::False, x) | (x, Truth::False) => x,
        (Truth::Undetermined(mut x), Truth::Undetermined(y)) => {
            x.extend(y);
            Truth::Undetermined(x)
        }
    }
}
fn tidy(t: Truth) -> Truth {
    match t {
        Truth::Undetermined(mut w) => {
            w.sort();
            w.dedup();
            Truth::Undetermined(w)
        }
        t => t,
    }
}

/// Evaluates a list (`cond_list_or_groups_v1` under [`Combine::OrGroups`]);
/// an empty list holds. Adds the rules relied on to `used`.
pub fn eval_list_with(
    list: &[Condition],
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    combine: Combine,
    used: &mut BTreeSet<&'static str>,
) -> Truth {
    if list.is_empty() {
        return Truth::True;
    }
    used.insert(rules::COND_LIST);
    let terms: Vec<Truth> = list
        .iter()
        .map(|c| eval_condition(c, ctx, file, facts, used))
        .collect();
    let t = match combine {
        Combine::OrGroups => {
            let mut all = Truth::True;
            let mut group = Truth::False;
            let n = terms.len();
            for (i, (t, c)) in terms.into_iter().zip(list).enumerate() {
                group = or3(group, t);
                if !c.ctda.or() || i + 1 == n {
                    all = and3(all, std::mem::replace(&mut group, Truth::False));
                }
            }
            all
        }
        Combine::LeftToRight => {
            let mut it = terms.into_iter().zip(list);
            let Some((mut acc, mut prev)) = it.next() else {
                return Truth::True;
            };
            for (t, c) in it {
                acc = if prev.ctda.or() {
                    or3(acc, t)
                } else {
                    and3(acc, t)
                };
                prev = c;
            }
            acc
        }
    };
    tidy(t)
}

/// [`eval_list_with`] without the rules.
pub fn eval_list(
    list: &[Condition],
    ctx: Context<'_>,
    file: &str,
    facts: &mut dyn Facts,
    combine: Combine,
) -> Truth {
    eval_list_with(list, ctx, file, facts, combine, &mut BTreeSet::new())
}

/// Facts of the new-game scenario before any script ran
/// (`quest_start_game_enabled_v1`): a quest runs exactly when its DNAM
/// carries the start-game bit, no stage is done, the current stage is
/// undetermined, a global holds its stored value
/// (`vm_host_global_fltv_v1`, `vm_host_data_state_v1`).
pub struct StaticFacts<'s> {
    pub store: &'s Store,
    pub max_memory: u64,
    running: BTreeMap<FormKey, Result<bool, &'static str>>,
    switches: Switches,
    /// The compiled scripts, for the initial values of quest variables
    /// (function 629); `None` leaves them undetermined.
    scripts: Option<Box<dyn Library + 's>>,
    owner: Option<FormKey>,
    /// The actor-value store at the start of a new game, when a caller
    /// turns it on (functions 14 and 80).
    avs: Option<crate::avstore::ActorValues>,
    /// `cond_player_reference_word_v1`, when a caller turns it on.
    player_word: bool,
    /// The inventory model at the start of a new game, when a caller
    /// turns it on (function 47).
    items: Option<crate::invstore::Inventories>,
    /// The player's base for the state step's functions, when the caller
    /// names it.
    player_base: Option<FormKey>,
    /// The exterior cells by grid square, read when first asked.
    grid: crate::condstate::Grid,
    /// `cond_scene_subject_player_v1`, when a caller turns it on, and
    /// whether the next lists are a scene's phase lists.
    scene_subject: (bool, bool),
    /// The placed references an alias search tries, and the one it tries
    /// now (`quest_alias_match_conditions_v1`).
    matcher: Option<std::rc::Rc<crate::matchfill::MatchIndex>>,
    candidate: Option<FormKey>,
    /// `damage_alive_at_start_v1` (function 46), when a caller turns it on.
    alive_at_start: bool,
    /// `damage_dead_at_start_flag_dm1_v1` (function 46), when a caller turns
    /// it on.
    dead_at_start_flag: bool,
    /// `effect_start_spell_lists_v1` (functions 214 and 264), when a caller
    /// turns it on, with the start states read so far by holder key.
    effect_start: Option<BTreeMap<String, Result<crate::effects::StartState, &'static str>>>,
}
impl<'s> StaticFacts<'s> {
    pub fn new_game(store: &'s Store, max_memory: u64) -> Self {
        StaticFacts {
            store,
            max_memory,
            running: BTreeMap::new(),
            switches: Switches::all(),
            scripts: None,
            owner: None,
            avs: None,
            player_word: false,
            items: None,
            player_base: None,
            grid: crate::condstate::Grid::default(),
            scene_subject: (false, false),
            matcher: None,
            candidate: None,
            alive_at_start: false,
            dead_at_start_flag: false,
            effect_start: None,
        }
    }
    /// The same facts answering function 46 from the living state at the
    /// start of a new game (`damage_alive_at_start_v1`): 0 for the player
    /// and a placed actor without record flag 0x200, open with it.
    pub fn with_alive_at_start(mut self) -> Self {
        self.alive_at_start = true;
        self
    }
    /// The same facts answering function 46 with 1 for a placed actor whose
    /// record carries header flag 0x200 (`damage_dead_at_start_flag_dm1_v1`:
    /// DM1 read 7 of 7 such actors dead).
    pub fn with_dead_at_start_flag(mut self) -> Self {
        self.dead_at_start_flag = true;
        self
    }
    /// The same facts answering functions 214 and 264 from the spells at
    /// the start of a new game (`effect_start_spell_lists_v1`): the base's
    /// and the race's `SPLO` lists, no other effect active.
    pub fn with_effect_start(mut self) -> Self {
        self.effect_start = Some(BTreeMap::new());
        self
    }
    fn start_effects(&mut self, who: &Party) -> Result<&crate::effects::StartState, &'static str> {
        let h = holder(who);
        let (store, max, pb) = (self.store, self.max_memory, self.player_base.clone());
        let m = self
            .effect_start
            .as_mut()
            .ok_or("effects are not kept here (--effect-start-spell-lists)")?;
        m.entry(h.key())
            .or_insert_with(|| crate::effects::start_state(store, max, pb.as_ref(), &h))
            .as_ref()
            .map_err(|e| *e)
    }
    /// The same facts able to try an alias search's candidates over these
    /// references (`quest_alias_match_conditions_v1`).
    pub fn with_matcher(mut self, ix: std::rc::Rc<crate::matchfill::MatchIndex>) -> Self {
        self.matcher = Some(ix);
        self
    }
    /// The same facts reading a scene phase list's subject (run-on 0) as the
    /// player (`cond_scene_subject_player_v1`).
    pub fn with_scene_subject_player(mut self) -> Self {
        self.scene_subject.0 = true;
        self
    }
    /// Whether the next lists are a scene's phase lists.
    pub fn set_scene(&mut self, scene: bool) {
        self.scene_subject.1 = scene;
    }
    /// The same facts with the player's base named, for the state step's
    /// functions on the player.
    pub fn with_player_base(mut self, base: FormKey) -> Self {
        self.player_base = Some(base);
        self
    }
    /// The same facts reading the first plugin's id 0x14 as the player
    /// (`cond_player_reference_word_v1`).
    pub fn with_player_word(mut self) -> Self {
        self.player_word = true;
        self
    }
    /// The same facts reading functions 14 and 80 from this store.
    pub fn with_actor_values(mut self, avs: crate::avstore::ActorValues) -> Self {
        self.avs = Some(avs);
        self
    }
    /// The same facts reading function 47 from this inventory model (the
    /// levels of its leveled lists from the actor-value store, when one
    /// is given).
    pub fn with_items(mut self, items: crate::invstore::Inventories) -> Self {
        self.items = Some(items);
        self
    }
    /// The same facts with these evaluator switches.
    pub fn with_switches(mut self, s: Switches) -> Self {
        self.switches = s;
        self
    }
    /// The same facts reading quest variables' initial values from these
    /// compiled scripts.
    pub fn with_scripts(mut self, lib: Box<dyn Library + 's>) -> Self {
        self.scripts = Some(lib);
        self
    }
    /// The quest whose aliases run-on 5 names in the next lists.
    pub fn set_owner(&mut self, quest: Option<FormKey>) {
        self.owner = quest;
    }
}
impl Facts for StaticFacts<'_> {
    fn store(&self) -> &Store {
        self.store
    }
    fn switches(&self) -> &Switches {
        &self.switches
    }
    fn max_memory(&self) -> u64 {
        self.max_memory
    }
    fn quest_running(&mut self, quest: &FormKey) -> Result<bool, &'static str> {
        if let Some(r) = self.running.get(quest) {
            return *r;
        }
        let b = fo4_core::Budget::new(self.max_memory);
        let r = match crate::quest::QuestInfo::load(self.store, quest, &b) {
            Ok(Some(i)) => Ok(i.start_game_enabled()),
            _ => Err("the quest record could not be read"),
        };
        self.running.insert(quest.clone(), r);
        r
    }
    fn quest_stage(&mut self, _: &FormKey) -> Result<i32, &'static str> {
        Err("the current stage is undetermined until a stage is set")
    }
    fn stage_done(&mut self, _: &FormKey, _: i32) -> Result<bool, &'static str> {
        Ok(false)
    }
    fn global(&mut self, global: &FormKey) -> Result<f32, &'static str> {
        data::global_fltv(self.store, global, self.max_memory)
    }
    fn owner(&self) -> Option<&FormKey> {
        self.owner.as_ref()
    }
    /// A quest that runs at the start of a new game holds the forced
    /// reference of an alias that has one (`quest_alias_forced_reference_v1`);
    /// a quest that does not run holds none.
    fn alias_reference(
        &mut self,
        quest: &FormKey,
        alias: i32,
    ) -> Result<Option<FormKey>, &'static str> {
        if !self.quest_running(quest)? {
            return Ok(None);
        }
        let b = fo4_core::Budget::new(self.max_memory);
        let i = crate::quest::QuestInfo::load(self.store, quest, &b)
            .ok()
            .flatten()
            .ok_or("the quest record could not be read")?;
        let forced = u32::try_from(alias)
            .ok()
            .and_then(|a| i.reference_aliases.get(&a))
            .ok_or("no reference alias of that index")?;
        forced
            .clone()
            .map(Some)
            .ok_or("the alias has no forced reference")
    }
    fn quest_variable(&mut self, quest: &FormKey, name: &str) -> Result<f32, &'static str> {
        let lib = self
            .scripts
            .as_deref_mut()
            .ok_or("compiled scripts are not read here")?;
        let b = fo4_core::Budget::new(self.max_memory);
        crate::vars::quest_variable_initial(self.store, lib, quest, name, &b)
    }
    /// No scene plays at the start of a new game (`scene_start_v1`).
    fn scene_playing(&mut self, _: &FormKey) -> Result<bool, &'static str> {
        Ok(false)
    }
    /// No scene has played, so no action is complete
    /// (`cond_fn_550_scene_action_complete_v1`).
    fn scene_action_complete(&mut self, _: &FormKey, _: u32) -> Result<bool, &'static str> {
        Ok(false)
    }
    fn actor_values_on(&self) -> bool {
        self.avs.as_ref().is_some_and(|a| a.on)
    }
    fn items_on(&self) -> bool {
        self.items.as_ref().is_some_and(|i| i.on)
    }
    fn item_count(
        &mut self,
        who: &Party,
        item: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let (store, max) = (self.store, self.max_memory);
        let inv = self.items.as_mut().ok_or("inventories are not kept here")?;
        let avs = self.avs.as_mut().filter(|a| a.on);
        inv.count(store, max, &holder(who), item, avs, used)
            .map(|n| n as f32)
    }
    fn player_word_on(&self) -> bool {
        self.player_word
    }
    fn actor_value(
        &mut self,
        who: &Party,
        av: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let (store, max) = (self.store, self.max_memory);
        let a = self.avs.as_mut().ok_or("actor values are not kept here")?;
        a.value(store, max, &holder(who), av, used)
    }
    fn base_actor_value(
        &mut self,
        who: &Party,
        av: &str,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let (store, max) = (self.store, self.max_memory);
        let a = self.avs.as_mut().ok_or("actor values are not kept here")?;
        a.base_value(store, max, &holder(who), av, used)
    }
    fn level(
        &mut self,
        who: &Party,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<f32, &'static str> {
        let (store, max) = (self.store, self.max_memory);
        let a = self.avs.as_mut().ok_or("levels are not kept here")?;
        a.level(store, max, &holder(who), used).map(|n| n as f32)
    }
    /// No actor has died (`cond_fn_84_dead_count_v1`).
    fn dead_count(&mut self, _: &FormKey) -> Result<f32, &'static str> {
        Ok(0.0)
    }
    fn state_base(&mut self, who: &Party) -> Result<FormKey, &'static str> {
        crate::condstate::base_of_party(self.store, self.max_memory, who, self.player_base.as_ref())
    }
    fn subject_party(&mut self) -> Option<Party> {
        (self.scene_subject.0 && self.scene_subject.1).then_some(Party::Player)
    }
    /// No run has raised a death: whether an actor is alive is not in the
    /// state (`cond_fn_46_run_dead_v1` answers only the run's deaths).
    fn state_dead(&mut self, who: &Party) -> Result<bool, &'static str> {
        if let (true, Party::Record(k)) = (self.dead_at_start_flag, who) {
            if crate::damage::start_flag(self.store, self.max_memory, k) == Ok(true) {
                return Ok(true);
            }
        }
        if !self.alive_at_start {
            return Err(
                "the run raised no death of the actor: whether it lives is not in the state",
            );
        }
        match who {
            Party::Player => Ok(false),
            Party::Record(k) => {
                crate::damage::alive_at_start(self.store, self.max_memory, k).map(|alive| !alive)
            }
        }
    }
    fn has_magic_effect(&mut self, who: &Party, effect: &str) -> Result<bool, &'static str> {
        self.start_effects(who)?.has_effect(effect, |_| false)
    }
    fn has_spell(&mut self, who: &Party, spell: &str) -> Result<bool, &'static str> {
        Ok(self.start_effects(who)?.spells.contains_key(spell))
    }
    fn set_fill_candidate(&mut self, candidate: Option<FormKey>) -> bool {
        self.candidate = candidate;
        self.matcher.is_some()
    }
    fn fill_candidate(&self) -> Option<&FormKey> {
        self.candidate.as_ref()
    }
    fn ref_has_type(&mut self, r: &FormKey, t: &FormKey) -> Result<bool, &'static str> {
        let ix = self.matcher.as_ref().ok_or("references are not indexed")?;
        Ok(ix.has_ref_type(r, t))
    }
    fn keyword_in_no_source(
        &mut self,
        base: &FormKey,
        keyword: &FormKey,
    ) -> Result<bool, &'static str> {
        let ix = self.matcher.as_ref().ok_or("references are not indexed")?;
        ix.no_source(self.store, self.max_memory, base, keyword)
    }
    /// A placed reference where its record places it
    /// (`world_placed_position_v1`); the player stands nowhere the new-game
    /// state knows.
    fn state_cell(
        &mut self,
        who: &Party,
        used: &mut BTreeSet<&'static str>,
    ) -> Result<FormKey, &'static str> {
        match who {
            Party::Player => Err("where the player stands is not in the new-game state"),
            Party::Record(k) => {
                let c =
                    crate::condstate::stored_cell(self.store, self.max_memory, k, &mut self.grid)?;
                used.insert(rules::WORLD_PLACED_POSITION);
                Ok(c)
            }
        }
    }
}

/// The store's holder of a condition's party.
pub fn holder(p: &Party) -> crate::avstore::Holder {
    match p {
        Party::Player => crate::avstore::Holder::Player,
        Party::Record(k) => crate::avstore::Holder::Ref(k.clone()),
    }
}
