//! The actor-value store (`spec/actor-values.md`): per actor, a base value,
//! the damage taken off it and the level, read from the records and
//! changed by the run, answering condition functions 14 and 80 and the
//! actor-value and level natives in place of the caller's assumptions.
//!
//! Off by default (`quest_run --actor-values`). What is measured and what
//! is not:
//!
//! - **Measured** (`supported`, published by the measuring repository):
//!   E1, the player's maximum health, action points and carry weight
//!   against the level and the Endurance, Agility and Strength attributes,
//!   levels 1 to 50 and attributes 1 to 10 set with no other change
//!   ([`Role`], `av_player_max_*_e1_v1`); AV1, the XP each level needs and
//!   the level rising at those totals of a running XP total
//!   (`av_xp_level_curve_v1`), the XP a script reward gives
//!   (`av_reward_xp_av1_v1`), the value as base plus modifier less damage
//!   with what `SetValue`, `DamageValue`, `RestoreValue` and `ModValue`
//!   change (`av_value_layers_av1_v1`), and a relative level whose lower
//!   bound is 0 staying 0 (`av_level_relative_zero_av1_v1`). Which
//!   actor-value records the roles are is the caller's naming
//!   (`--actor-value-role`): the measurements named them by the console's
//!   words.
//! - **Pending** (`spec/hypotheses.tsv`): the same formulas outside that
//!   range (`av_player_derived_outside_e1_v1`); an actor's other values
//!   from the property lists (PRPS) of its race and its actor base,
//!   summed, else the actor-value record's NAM0 (`av_base_records_v1`,
//!   `av_base_avif_default_v1`); an actor's attributes as that sum plus 4,
//!   seen in AV1 from a source not identified
//!   (`av_npc_attributes_plus_four_v1`, its own switch); levels from the
//!   actor base's ACBS (`av_level_record_v1`, `av_level_relative_v1`) and a
//!   relative level that is not whole rounded down
//!   (`av_level_relative_floor_v1`, its own switch).
//! - **Left out** (the store answers nothing, the reason named): every
//!   other derived value and contribution (perks, effects, equipment,
//!   regeneration, radiation), derived values of actors other than the
//!   player (AV1 read values that are not the sums: they need a rule of
//!   their own), the base value of a derived value, templated actor bases,
//!   a value an undetermined argument changed, and whether `ModValue`'s
//!   modifier is permanent or temporary (AV1 cannot tell them apart; one
//!   modifier layer stands for both).
use crate::{bind, rules};
use fo4_core::Budget;
use fo4_plugin::{
    stats::{self, ActorLevel, ActorValueInfo},
    typed::Store,
    FormKey,
};
use std::collections::{BTreeMap, BTreeSet};

/// The rules relied on, gathered by the caller.
pub type Used = BTreeSet<&'static str>;

/// The actor values the measured formulas speak of, named by the caller
/// (`--actor-value-role ROLE PLUGIN:OBJECTID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Health,
    ActionPoints,
    CarryWeight,
    Strength,
    Endurance,
    Agility,
    Perception,
    Charisma,
    Intelligence,
    Luck,
    /// The player's XP (AV1).
    Experience,
    /// The rads actor value (`effect_rads_cut_max_health_v1`).
    Rads,
    /// One addiction odds actor value (`effect_addiction_odds_ef1_v1`).
    AddictionOdds,
    /// The addiction count actor value (`effect_addiction_odds_ef1_v1`).
    AddictionCount,
}
impl Role {
    /// The six roles E1 speaks of: `--actor-values` needs each named.
    pub const ALL: [Role; 6] = [
        Role::Health,
        Role::ActionPoints,
        Role::CarryWeight,
        Role::Strength,
        Role::Endurance,
        Role::Agility,
    ];
    /// Roles the caller may name besides [`Role::ALL`]: the other four
    /// attributes (the plus-four reading and the reward's Intelligence) and
    /// the XP actor value (AV1), and the rads, one addiction odds and the
    /// addiction count actor values (the effect model).
    pub const MORE: [Role; 8] = [
        Role::Perception,
        Role::Charisma,
        Role::Intelligence,
        Role::Luck,
        Role::Experience,
        Role::Rads,
        Role::AddictionOdds,
        Role::AddictionCount,
    ];
    /// The seven attributes.
    pub const ATTRIBUTES: [Role; 7] = [
        Role::Strength,
        Role::Perception,
        Role::Endurance,
        Role::Charisma,
        Role::Intelligence,
        Role::Agility,
        Role::Luck,
    ];
    /// The word `--actor-value-role` takes.
    pub fn word(self) -> &'static str {
        match self {
            Role::Health => "health",
            Role::ActionPoints => "action-points",
            Role::CarryWeight => "carry-weight",
            Role::Strength => "strength",
            Role::Endurance => "endurance",
            Role::Agility => "agility",
            Role::Perception => "perception",
            Role::Charisma => "charisma",
            Role::Intelligence => "intelligence",
            Role::Luck => "luck",
            Role::Experience => "experience",
            Role::Rads => "rads",
            Role::AddictionOdds => "addiction-odds",
            Role::AddictionCount => "addiction-count",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL
            .into_iter()
            .chain(Role::MORE)
            .find(|r| r.word() == s)
    }
    /// The attribute a derived role follows, and the rule it rests on.
    fn derived(self) -> Option<(Role, &'static str)> {
        match self {
            Role::Health => Some((Role::Endurance, rules::AV_PLAYER_HEALTH_E1)),
            Role::ActionPoints => Some((Role::Agility, rules::AV_PLAYER_ACTION_POINTS_E1)),
            Role::CarryWeight => Some((Role::Strength, rules::AV_PLAYER_CARRY_WEIGHT_E1)),
            _ => None,
        }
    }
}

/// E1's formulas (`av_player_max_*_e1_v1`): the maximum of a derived role
/// at level `l` with its attribute at `x`. E1 fitted a constant, L-1, X-1
/// and (L-1)(X-1) per outcome over 44 points; the largest residuals were
/// 6e-14 (health), 1e-13 (action points) and 6e-14 (carry weight).
pub fn e1(role: Role, l: f64, x: f64) -> Option<f64> {
    match role {
        Role::Health => Some(80.0 + 5.0 * x + (l - 1.0) * (2.5 + 0.5 * x)),
        Role::ActionPoints => Some(60.0 + 10.0 * x),
        Role::CarryWeight => Some(200.0 + 10.0 * x),
        _ => None,
    }
}

/// DM1's sums for an actor other than the player
/// (`av_npc_action_points_dm1_v1`, `av_npc_carry_weight_dm1_v1`): action
/// points are the listed sum plus 60 plus 10 times the agility, carry
/// weight the listed sum plus 200 plus 10 times the strength; `listed` is
/// the race's and the base's property lists summed (0 when none lists it).
pub fn npc_derived_dm1(role: Role, listed: f32, attribute: f32) -> Option<f32> {
    let add = match role {
        Role::ActionPoints => 60.0,
        Role::CarryWeight => 200.0,
        _ => return None,
    };
    Some(listed + add + 10.0 * attribute)
}

/// The levels and attribute values E1 covered.
pub const E1_LEVELS: std::ops::RangeInclusive<i32> = 1..=50;
pub const E1_ATTRIBUTES: std::ops::RangeInclusive<f64> = 1.0..=10.0;

/// AV1 (`av_xp_level_curve_v1`): the total XP to obtain level `l`,
/// 200(L-1) + 75(L-1)(L-2)/2; exact at every level from 1 to 101 in both
/// of AV1's parts (200 and 75 are the running game's settings, read in the
/// same run).
pub fn xp_total(l: i32) -> f64 {
    let n = f64::from(l - 1);
    200.0 * n + 75.0 * n * (n - 1.0) / 2.0
}

/// The highest level AV1 read the curve at.
pub const XP_LEVELS: std::ops::RangeInclusive<i32> = 1..=101;

/// AV1: the level a running XP total gives, the highest level whose total
/// is at most the XP (199 gave level 1, 200 level 2, 474 level 2, 475
/// level 3). Beyond level 101's total the curve is not measured.
pub fn level_for_xp(xp: f64) -> Result<i32, &'static str> {
    if !xp.is_finite() || xp < 0.0 {
        return Err("an XP total that is not a finite amount of 0 or more");
    }
    let top = *XP_LEVELS.end();
    if xp >= xp_total(top + 1) {
        return Err("an XP total past the level after 101: the curve is measured to level 101");
    }
    let mut l = 1;
    while l < top && xp_total(l + 1) <= xp {
        l += 1;
    }
    Ok(l)
}

/// AV1 (`av_reward_xp_av1_v1`): the XP `Game.RewardPlayerXP(n, direct)`
/// gives: `n` when direct, else n(1 + 0.03 I) with I the Intelligence,
/// kept as a fraction (8 of 8 rewards; no rounding agreed). 1 and 0.03 are
/// the running game's settings read in the same run. Computed in f64: no
/// claim about the game's own float arithmetic.
pub fn reward_xp(n: f64, direct: bool, intelligence: f64) -> f64 {
    if direct {
        n
    } else {
        n * (1.0 + 0.03 * intelligence)
    }
}

/// Who holds actor values: the player, or a placed actor by its record.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holder {
    Player,
    Ref(FormKey),
}
impl Holder {
    /// `player` or the reference's record key (the run's keys).
    pub fn key(&self) -> String {
        match self {
            Holder::Player => "player".into(),
            Holder::Ref(k) => bind::record_key(k),
        }
    }
    /// A key as [`Holder::key`] writes it, or a `PLUGIN:OBJECTID`.
    pub fn of_key(s: &str) -> Option<Holder> {
        if s == "player" {
            return Some(Holder::Player);
        }
        crate::data::key_record(s)
            .or_else(|| crate::player::parse_key(s))
            .map(Holder::Ref)
    }
}

/// What the run changed of one actor value of one holder.
#[derive(Debug, Clone, Default, PartialEq)]
struct Held {
    /// The base a `SetValue` (or the caller's set value) gave.
    base: Option<f32>,
    /// The modifier `ModValue` moves (AV1: the maximum and the value move,
    /// the base does not; permanent or temporary is not told apart).
    modifier: f32,
    /// The damage taken off the base.
    damage: f32,
    /// A change the store does not model left the value undetermined.
    open: bool,
}

/// The values an actor base's records give.
#[derive(Debug, Clone)]
struct BaseRead {
    level: ActorLevel,
    /// The race's and the base's PRPS values summed, by actor value key.
    props: BTreeMap<String, f32>,
}

/// The store (kept in `crate::runstate::RunState`).
#[derive(Debug, Default, Clone)]
pub struct ActorValues {
    /// The pending rules the measured preset holds (`crate::preset`): a
    /// value, a base value or a level that rests on one is not answered.
    pub preset: crate::preset::Held,
    /// `quest_run --actor-values`.
    pub on: bool,
    /// The actor-value record of each role, by record key.
    pub roles: BTreeMap<Role, String>,
    /// The player's base (`--player-base`).
    pub player_base: Option<FormKey>,
    /// The player's level: the run's state, set at the start from the
    /// player's base (or by the caller's `--player-level`).
    pub player_level: Option<i32>,
    /// The player's XP, a running total (AV1): 0 at the start of a new game
    /// whose level the records give, unknown after the caller set the level
    /// (AV1 reported, without judging it, XP at a level's total plus 1
    /// after `setlevel`), raised by script rewards.
    pub xp: Option<f64>,
    /// An actor's listed attribute reads the listed sum plus 4
    /// (`av_npc_attributes_plus_four_v1`; `--av-npc-attributes-plus-four`).
    /// Off by default: such an attribute is not answered.
    pub npc_plus_four: bool,
    /// An actor's action points and carry weight read DM1's sums: the
    /// listed sum plus 60 plus 10 times its agility, and the listed sum
    /// plus 200 plus 10 times its strength (`av_npc_action_points_dm1_v1`,
    /// `av_npc_carry_weight_dm1_v1`; `--av-npc-derived-dm1`). Off by
    /// default: they are not answered. An actor's health stays unanswered.
    pub npc_derived: bool,
    /// A relative level that is not whole is rounded down
    /// (`av_level_relative_floor_v1`; `--av-level-relative-floor`). Off by
    /// default: it is not answered.
    pub relative_floor: bool,
    /// The player's health is its base plus modifier less the rads actor
    /// value less its damage (`effect_rads_cut_max_health_v1`, EF1;
    /// `--effect-rads-cut-health`). Off by default.
    pub rads_cut: bool,
    held: BTreeMap<(String, String), Held>,
    bases: BTreeMap<FormKey, Result<BaseRead, &'static str>>,
    refs: BTreeMap<FormKey, Result<FormKey, &'static str>>,
    defaults: BTreeMap<String, Result<f32, &'static str>>,
}

/// The reason a derived role of an actor other than the player gives.
pub const NOT_PLAYER: &str = "derived values of actors other than the player are not measured";
/// The reason an actor's attribute gives without the plus-four reading.
pub const NPC_ATTRIBUTE: &str = "an actor's attribute: AV1 read the listed sum plus 4, from a source not identified (--av-npc-attributes-plus-four)";

/// The player's maximum health (base plus modifier) at which EF1 read the
/// rads cut (`effect_rads_cut_max_health_v1`).
pub const EF1_MAXIMUM_HEALTH: f32 = 1000.0;

/// Why the health is open under rads at another maximum.
pub const RADS_OUTSIDE_EF1: &str = "rads at a maximum health other than 1000: EF1 read the cut at 1000 only, where the maximum less the rads and a share of the maximum (rads/1000 of it) give the same numbers; PK1 reported a share at 10,000 (500 rads left 5000), found after its data and not judged (effect_rads_cut_max_health_v1)";

impl ActorValues {
    /// The role of an actor value key, when the caller named it.
    pub fn role_of(&self, av: &str) -> Option<Role> {
        self.roles
            .iter()
            .find(|(_, k)| k.as_str() == av)
            .map(|(r, _)| *r)
    }

    fn held(&self, who: &Holder, av: &str) -> Held {
        self.held
            .get(&(who.key(), av.to_string()))
            .cloned()
            .unwrap_or_default()
    }
    fn held_mut(&mut self, who: &Holder, av: &str) -> &mut Held {
        self.held.entry((who.key(), av.to_string())).or_default()
    }

    /// `SetValue` (and the caller's set value): the base is `x` from now on;
    /// the modifier and the damage are kept (AV1).
    pub fn set_base(&mut self, who: &Holder, av: &str, x: f32) {
        let h = self.held_mut(who, av);
        h.base = Some(x);
        h.open = false;
    }
    /// `ModValue`: the modifier moves by `x` (AV1).
    pub fn modify(&mut self, who: &Holder, av: &str, x: f32) {
        self.held_mut(who, av).modifier += x;
    }
    /// Whether `av` is the player's XP actor value as the caller names it.
    pub fn is_xp(&self, who: &Holder, av: &str) -> bool {
        *who == Holder::Player && self.roles.get(&Role::Experience).is_some_and(|k| k == av)
    }
    /// A change of the player's XP actor value other than a reward (a
    /// script's `SetValue`, `ModValue`, `DamageValue` or `RestoreValue`):
    /// AV1 measured the console's `modav` only, so the XP and the level it
    /// gives are left open.
    pub fn open_xp(&mut self) {
        self.xp = None;
        self.player_level = None;
    }
    /// `Game.RewardPlayerXP(n, direct)` (`av_reward_xp_av1_v1`): the XP
    /// grows by [`reward_xp`] and the level follows the curve
    /// (`av_xp_level_curve_v1`). With the XP unknown, or the Intelligence of
    /// a reward that is not direct unknown, the XP and the level are left
    /// open. Returns the amount given.
    pub fn reward(
        &mut self,
        store: &Store,
        max: u64,
        n: f64,
        direct: bool,
        used: &mut Used,
    ) -> Result<f64, &'static str> {
        // The rules are kept only when the reward is taken (as before the
        // split).
        let mut mine = Used::new();
        let got = self
            .reward_gain(store, max, n, direct, &mut mine)
            .and_then(|gain| self.add_xp(gain, &mut mine).map(|()| gain));
        match got {
            Ok(_) => used.extend(mine),
            Err(_) => {
                mine.remove(rules::AV_REWARD_XP);
                used.extend(mine);
                self.open_xp()
            }
        }
        got
    }
    /// The XP a reward gives ([`reward_xp`]), the store unchanged.
    pub fn reward_gain(
        &mut self,
        store: &Store,
        max: u64,
        n: f64,
        direct: bool,
        used: &mut Used,
    ) -> Result<f64, &'static str> {
        self.xp.ok_or("the player's XP is not known")?;
        let int = if direct {
            0.0
        } else {
            let k = self
                .roles
                .get(&Role::Intelligence)
                .cloned()
                .ok_or("Intelligence is not named (--actor-value-role intelligence)")?;
            f64::from(self.value(store, max, &Holder::Player, &k, used)?)
        };
        used.insert(rules::AV_REWARD_XP);
        Ok(reward_xp(n, direct, int))
    }
    /// `gain` more XP and the level the curve gives
    /// (`av_xp_level_curve_v1`); on an error the XP and the level are open.
    pub fn add_xp(&mut self, gain: f64, used: &mut Used) -> Result<(), &'static str> {
        let got = (|| {
            let total = self.xp.ok_or("the player's XP is not known")? + gain;
            Ok((total, level_for_xp(total)?))
        })();
        match got {
            Ok((total, level)) => {
                self.xp = Some(total);
                self.player_level = Some(level);
                used.insert(rules::AV_XP_LEVEL_CURVE);
                Ok(())
            }
            Err(why) => {
                self.open_xp();
                Err(why)
            }
        }
    }
    /// `DamageValue`: `x` more damage.
    pub fn damage(&mut self, who: &Holder, av: &str, x: f32) {
        self.held_mut(who, av).damage += x.max(0.0);
    }
    /// `RestoreValue`: `x` less damage, never below none.
    pub fn restore(&mut self, who: &Holder, av: &str, x: f32) {
        let h = self.held_mut(who, av);
        h.damage = (h.damage - x.max(0.0)).max(0.0);
    }
    /// The modifier layer of `av` on `who` (0 before any change).
    pub fn modifier_of(&self, who: &Holder, av: &str) -> f32 {
        self.held(who, av).modifier
    }
    /// The modifier back to 0: the value back to its base less its damage.
    pub fn clear_modifier(&mut self, who: &Holder, av: &str) {
        self.held_mut(who, av).modifier = 0.0;
    }
    /// A change the store does not model: the value is undetermined until a
    /// `SetValue`.
    pub fn open(&mut self, who: &Holder, av: &str) {
        self.held_mut(who, av).open = true;
    }

    /// The player's level at the start of a run: its base's ACBS
    /// (`av_level_record_v1`).
    pub fn start_level(
        &mut self,
        store: &Store,
        max: u64,
        used: &mut Used,
    ) -> Result<i32, &'static str> {
        let base = self
            .player_base
            .clone()
            .ok_or("the player's base is not named (--player-base)")?;
        let r = self.base_read(store, max, &base)?;
        if r.level.relative() {
            return Err("the player's base reads its level relative to the player");
        }
        used.insert(rules::AV_LEVEL_RECORD);
        Ok(i32::from(r.level.level))
    }

    /// An actor's level: the player's state, else its base's ACBS; not
    /// answered when it rests on a rule the measured preset holds.
    pub fn level(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        used: &mut Used,
    ) -> Result<i32, &'static str> {
        let mut mine = Used::new();
        let got = self.level_open(store, max, who, &mut mine);
        self.checked(got, mine, used)
    }

    /// The rules `mine` relied on join `used` unless the measured preset
    /// holds one: then the answer is not given.
    fn checked<T>(
        &self,
        got: Result<T, &'static str>,
        mine: Used,
        used: &mut Used,
    ) -> Result<T, &'static str> {
        if self.preset.among(&mine).is_some() {
            return Err(crate::preset::HELD);
        }
        used.extend(mine);
        got
    }

    fn level_open(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        used: &mut Used,
    ) -> Result<i32, &'static str> {
        let base = match who {
            Holder::Player => return self.player_level.ok_or("the player's level is not known"),
            Holder::Ref(k) => self.ref_base(store, max, k)?,
        };
        let r = self.base_read(store, max, &base)?;
        let l = &r.level;
        if !l.relative() {
            used.insert(rules::AV_LEVEL_RECORD);
            return Ok(i32::from(l.level));
        }
        let p = self.player_level.ok_or("the player's level is not known")?;
        let thousandths = i64::from(p) * i64::from(l.level);
        if thousandths % 1000 != 0 {
            if !self.relative_floor {
                return Err(
                    "a level relative to the player that is not whole: the rounding is not established (--av-level-relative-floor)",
                );
            }
            used.insert(rules::AV_LEVEL_RELATIVE_FLOOR);
        }
        // Rounded down (whole products are exact), then held to the
        // record's bounds as written: a lower bound of 0 is not raised to 1
        // (AV1).
        let mut v = thousandths.div_euclid(1000);
        v = v.max(i64::from(l.calc_min));
        if l.calc_max != 0 {
            v = v.min(i64::from(l.calc_max));
        }
        used.insert(rules::AV_LEVEL_RELATIVE);
        if v < 1 {
            used.insert(rules::AV_LEVEL_RELATIVE_ZERO);
        }
        i32::try_from(v).map_err(|_| "a level out of range")
    }

    /// The value of an actor value: its base plus its modifier less its
    /// damage (`av_value_layers_av1_v1`); the player's XP actor value is the
    /// running total. Not answered when it rests on a rule the measured
    /// preset holds.
    pub fn value(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        let mut mine = Used::new();
        let got = self.value_open(store, max, who, av, &mut mine);
        self.checked(got, mine, used)
    }

    fn value_open(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        if self.is_xp(who, av) {
            let xp = self.xp.ok_or("the player's XP is not known")?;
            used.insert(rules::AV_XP_LEVEL_CURVE);
            return Ok(xp as f32);
        }
        let h = self.held(who, av);
        if h.open {
            return Err("a change with an undetermined argument left the value open");
        }
        let base = match h.base {
            Some(b) => b,
            None => self.record_value(store, max, who, av, used)?,
        };
        used.insert(rules::AV_VALUE_LAYERS);
        let v = base + h.modifier - h.damage;
        if self.rads_cut && *who == Holder::Player && self.role_of(av) == Some(Role::Health) {
            let rk = self
                .roles
                .get(&Role::Rads)
                .cloned()
                .ok_or("the rads actor value is not named (--actor-value-role rads)")?;
            let rads = self
                .value(store, max, who, &rk, used)
                .map_err(|_| "the rads actor value is open: the health's cut is not known")?;
            // EF1: rads lower the maximum and the damage is taken from
            // there (900 at 100 rads, 850 with 50 damage on top), read at
            // a maximum of 1000 only, where "less the rads" and "a share
            // of the maximum" give the same numbers.
            if rads > 0.0 && base + h.modifier != EF1_MAXIMUM_HEALTH {
                return Err(RADS_OUTSIDE_EF1);
            }
            used.insert(rules::EFFECT_RADS_CUT);
            return Ok(v - rads.max(0.0));
        }
        Ok(v)
    }

    /// The base value: what a `SetValue` gave, else what the records give.
    /// A derived role has no measured base.
    pub fn base_value(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        let mut mine = Used::new();
        let got = self.base_value_open(store, max, who, av, &mut mine);
        self.checked(got, mine, used)
    }

    fn base_value_open(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        if self.is_xp(who, av) {
            return Err("the base of the XP actor value is not measured");
        }
        let h = self.held(who, av);
        if h.open {
            return Err("a change with an undetermined argument left the value open");
        }
        if let Some(b) = h.base {
            used.insert(rules::AV_VALUE_LAYERS);
            return Ok(b);
        }
        if self.role_of(av).and_then(Role::derived).is_some() {
            return Err("the base value of a derived actor value is not measured");
        }
        self.record_value(store, max, who, av, used)
    }

    /// What the records (and, for the player's derived roles, E1) give.
    fn record_value(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        if let Some((attribute, rule)) = self.role_of(av).and_then(Role::derived) {
            if *who != Holder::Player {
                return self.npc_derived(store, max, who, av, attribute, used);
            }
            let role = self.role_of(av).ok_or(NOT_PLAYER)?;
            let akey = self
                .roles
                .get(&attribute)
                .cloned()
                .ok_or("the attribute's actor value is not named (--actor-value-role)")?;
            let ah = self.held(who, &akey);
            if ah.open || ah.damage != 0.0 || ah.modifier != 0.0 {
                return Err(
                    "an attribute with damage, a modifier or an undetermined change: not measured",
                );
            }
            let x = match ah.base {
                Some(b) => b,
                None => self.record_value(store, max, who, &akey, used)?,
            };
            let l = self.player_level.ok_or("the player's level is not known")?;
            let v = e1(role, f64::from(l), f64::from(x)).ok_or(NOT_PLAYER)?;
            used.insert(rule);
            if !E1_LEVELS.contains(&l) || !E1_ATTRIBUTES.contains(&f64::from(x)) {
                used.insert(rules::AV_DERIVED_OUTSIDE_E1);
            }
            return Ok(v as f32);
        }
        let base = match who {
            Holder::Player => self
                .player_base
                .clone()
                .ok_or("the player's base is not named (--player-base)")?,
            Holder::Ref(k) => self.ref_base(store, max, k)?,
        };
        let r = self.base_read(store, max, &base)?;
        let attribute = self
            .role_of(av)
            .is_some_and(|x| Role::ATTRIBUTES.contains(&x));
        if attribute && *who != Holder::Player {
            // AV1: every listed attribute of five actors read the listed
            // sum plus 4; an unlisted one was not read.
            let v = r.props.get(av).ok_or(NPC_ATTRIBUTE)?;
            if !self.npc_plus_four {
                return Err(NPC_ATTRIBUTE);
            }
            used.insert(rules::AV_BASE_RECORDS);
            used.insert(rules::AV_NPC_ATTRIBUTES_PLUS_FOUR);
            return Ok(*v + 4.0);
        }
        if let Some(v) = r.props.get(av) {
            used.insert(rules::AV_BASE_RECORDS);
            return Ok(*v);
        }
        let d = self.default(store, max, av)?;
        used.insert(rules::AV_BASE_RECORDS);
        used.insert(rules::AV_BASE_AVIF_DEFAULT);
        Ok(d)
    }

    /// DM1's action points and carry weight of an actor other than the
    /// player: the listed sum (0 when no list names it) plus 60 + 10A or
    /// 200 + 10S, A and S the actor's own values as the store gives them.
    fn npc_derived(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        attribute: Role,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        let (role, rule) = match self.role_of(av) {
            Some(Role::ActionPoints) => (Role::ActionPoints, rules::AV_NPC_ACTION_POINTS_DM1),
            Some(Role::CarryWeight) => (Role::CarryWeight, rules::AV_NPC_CARRY_WEIGHT_DM1),
            _ => return Err(NOT_PLAYER),
        };
        if !self.npc_derived {
            return Err(NOT_PLAYER);
        }
        let akey = self
            .roles
            .get(&attribute)
            .cloned()
            .ok_or("the attribute's actor value is not named (--actor-value-role)")?;
        let ah = self.held(who, &akey);
        if ah.open || ah.damage != 0.0 || ah.modifier != 0.0 {
            return Err(
                "an attribute with damage, a modifier or an undetermined change: not measured",
            );
        }
        let x = match ah.base {
            Some(b) => b,
            None => self.record_value(store, max, who, &akey, used)?,
        };
        let base = match who {
            Holder::Player => return Err(NOT_PLAYER),
            Holder::Ref(k) => self.ref_base(store, max, k)?,
        };
        let r = self.base_read(store, max, &base)?;
        let listed = r.props.get(av).copied().unwrap_or(0.0);
        used.insert(rules::AV_BASE_RECORDS);
        used.insert(rule);
        npc_derived_dm1(role, listed, x).ok_or(NOT_PLAYER)
    }

    fn ref_base(&mut self, store: &Store, max: u64, k: &FormKey) -> Result<FormKey, &'static str> {
        if let Some(r) = self.refs.get(k) {
            return r.clone();
        }
        let got = match store.signature(k) {
            Some(s) if s == *b"ACHR" => bind::base_of(store, k, &Budget::new(max))
                .map_err(|_| "the reference could not be read")
                .and_then(|b| b.ok_or("the reference has no base")),
            Some(s) if s == *b"REFR" => Err("the holder is a placed object, not an actor"),
            Some(_) => Err("the holder is not a placed actor"),
            None => Err("the holder names no record"),
        };
        self.refs.insert(k.clone(), got.clone());
        got
    }

    fn base_read(
        &mut self,
        store: &Store,
        max: u64,
        base: &FormKey,
    ) -> Result<BaseRead, &'static str> {
        if let Some(r) = self.bases.get(base) {
            return r.clone();
        }
        let got = read_base(store, max, base);
        self.bases.insert(base.clone(), got.clone());
        got
    }

    fn default(&mut self, store: &Store, max: u64, av: &str) -> Result<f32, &'static str> {
        if let Some(r) = self.defaults.get(av) {
            return *r;
        }
        let got = (|| {
            let k = crate::data::key_record(av).ok_or("the actor value is not a record key")?;
            if store.signature(&k) != Some(*b"AVIF") {
                return Err("the actor value names no AVIF and no property list holds it");
            }
            let r = store
                .raw(&k, &Budget::new(max))
                .ok()
                .flatten()
                .ok_or("the actor value record could not be read")?;
            ActorValueInfo::decode(&r)
                .map_err(|_| "the actor value record could not be read")?
                .default
                .ok_or("the actor value record has no NAM0")
        })();
        self.defaults.insert(av.to_string(), got);
        got
    }
}

/// An untemplated NPC_'s level words and the PRPS values of it and its
/// race, summed by actor value.
fn read_base(store: &Store, max: u64, base: &FormKey) -> Result<BaseRead, &'static str> {
    let (r, plugin) = store
        .raw_with_plugin(base, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the actor base could not be read")?;
    if r.signature != *b"NPC_" {
        return Err("the base is not an NPC_");
    }
    let level = ActorLevel::decode(&r, store.order(), plugin)
        .map_err(|_| "the actor base's ACBS could not be read")?
        .ok_or("the actor base has no ACBS")?;
    if level.template.is_some() {
        return Err("a templated actor base: which template gives its values is not established");
    }
    let mut props: BTreeMap<String, f32> = BTreeMap::new();
    let mut add = |list: Option<Vec<stats::Property>>| {
        for p in list.unwrap_or_default() {
            if let Some(k) = p.actor_value {
                *props.entry(bind::record_key(&k)).or_default() += p.value;
            }
        }
    };
    add(
        stats::properties(&r, store.order(), plugin, &Budget::new(max))
            .map_err(|_| "the actor base's PRPS could not be read")?,
    );
    let race = level.race.clone().ok_or("the actor base names no race")?;
    let (rr, rp) = store
        .raw_with_plugin(&race, &Budget::new(max))
        .ok()
        .flatten()
        .ok_or("the race could not be read")?;
    if rr.signature != *b"RACE" {
        return Err("the actor base's RNAM is not a RACE");
    }
    add(stats::properties(&rr, store.order(), rp, &Budget::new(max))
        .map_err(|_| "the race's PRPS could not be read")?);
    Ok(BaseRead { level, props })
}

/// One line for a person (a debug line, a test aid): the player's level
/// and derived values as the store answers them, each `?` where it does
/// not.
pub fn player_line(av: &mut ActorValues, store: &Store, max: u64) -> String {
    let mut used = Used::new();
    let level = av.player_level.map_or("?".to_string(), |l| l.to_string());
    let mut parts = vec![format!("level {level}")];
    for role in [Role::Health, Role::ActionPoints, Role::CarryWeight] {
        let v = match av.roles.get(&role).cloned() {
            Some(k) => av
                .value(store, max, &Holder::Player, &k, &mut used)
                .map_or("?".to_string(), |v| format!("{v}")),
            None => "?".to_string(),
        };
        parts.push(format!("{} {v}", role.word()));
    }
    format!(
        "actor values (debug, the store's answer, not the game's HUD): {}",
        parts.join(", ")
    )
}
