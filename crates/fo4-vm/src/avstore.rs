//! The actor-value store (`spec/actor-values.md`): per actor, a base value,
//! the damage taken off it and the level, read from the records and
//! changed by the run, answering condition functions 14 and 80 and the
//! actor-value and level natives in place of the caller's assumptions.
//!
//! Off by default (`quest_run --actor-values`). What is measured and what
//! is not:
//!
//! - **Measured** (`supported`, the published E1 of the measuring
//!   repository): the player's maximum health, action points and carry
//!   weight against the level and the Endurance, Agility and Strength
//!   attributes, levels 1 to 50 and attributes 1 to 10 set with no other
//!   change ([`Role`], `av_player_max_*_e1_v1`). Which actor-value records
//!   are those six is the caller's naming (`--actor-value-role`): the
//!   measurement named them by the console's words.
//! - **Pending** (`spec/hypotheses.tsv`): the same formulas outside that
//!   range (`av_player_derived_outside_e1_v1`); an actor's other values
//!   from the property lists (PRPS) of its race and its actor base,
//!   summed, else the actor-value record's NAM0 (`av_base_records_v1`,
//!   `av_base_avif_default_v1`); the value as the base less the damage,
//!   `SetValue` setting the base, `DamageValue` and `RestoreValue` moving
//!   the damage (`av_value_base_minus_damage_v1`); levels from the actor
//!   base's ACBS (`av_level_record_v1`, `av_level_relative_v1`).
//! - **Left out** (the store answers nothing, the reason named): every
//!   other derived value and contribution (perks, effects, equipment,
//!   regeneration, radiation), derived values of actors other than the
//!   player, the base value of a derived value, templated actor bases, a
//!   value `ModValue` or an undetermined argument changed, the XP needed
//!   per level (`av_xp_level_curve_v1`, registered and not used).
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
}
impl Role {
    pub const ALL: [Role; 6] = [
        Role::Health,
        Role::ActionPoints,
        Role::CarryWeight,
        Role::Strength,
        Role::Endurance,
        Role::Agility,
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
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.word() == s)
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

/// The levels and attribute values E1 covered.
pub const E1_LEVELS: std::ops::RangeInclusive<i32> = 1..=50;
pub const E1_ATTRIBUTES: std::ops::RangeInclusive<f64> = 1.0..=10.0;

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
    /// `quest_run --actor-values`.
    pub on: bool,
    /// The actor-value record of each role, by record key.
    pub roles: BTreeMap<Role, String>,
    /// The player's base (`--player-base`).
    pub player_base: Option<FormKey>,
    /// The player's level: the run's state, set at the start from the
    /// player's base (or by the caller's `--player-level`).
    pub player_level: Option<i32>,
    held: BTreeMap<(String, String), Held>,
    bases: BTreeMap<FormKey, Result<BaseRead, &'static str>>,
    refs: BTreeMap<FormKey, Result<FormKey, &'static str>>,
    defaults: BTreeMap<String, Result<f32, &'static str>>,
}

/// The reason a derived role of an actor other than the player gives.
pub const NOT_PLAYER: &str = "derived values of actors other than the player are not measured";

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

    /// `SetValue` (and the caller's set value): the base is `x` from now on.
    pub fn set_base(&mut self, who: &Holder, av: &str, x: f32) {
        let h = self.held_mut(who, av);
        h.base = Some(x);
        h.open = false;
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

    /// An actor's level: the player's state, else its base's ACBS.
    pub fn level(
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
            return Err(
                "a level relative to the player that is not whole: the rounding is not established",
            );
        }
        let mut v = thousandths / 1000;
        v = v.max(i64::from(l.calc_min));
        if l.calc_max != 0 {
            v = v.min(i64::from(l.calc_max));
        }
        used.insert(rules::AV_LEVEL_RELATIVE);
        i32::try_from(v).map_err(|_| "a level out of range")
    }

    /// The value of an actor value: its base less its damage
    /// (`av_value_base_minus_damage_v1`).
    pub fn value(
        &mut self,
        store: &Store,
        max: u64,
        who: &Holder,
        av: &str,
        used: &mut Used,
    ) -> Result<f32, &'static str> {
        let h = self.held(who, av);
        if h.open {
            return Err("a change the store does not model (ModValue, or an undetermined argument) left the value open");
        }
        let base = match h.base {
            Some(b) => b,
            None => self.record_value(store, max, who, av, used)?,
        };
        used.insert(rules::AV_VALUE);
        Ok(base - h.damage)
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
        let h = self.held(who, av);
        if h.open {
            return Err("a change the store does not model (ModValue, or an undetermined argument) left the value open");
        }
        if let Some(b) = h.base {
            used.insert(rules::AV_VALUE);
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
                return Err(NOT_PLAYER);
            }
            let role = self.role_of(av).ok_or(NOT_PLAYER)?;
            let akey = self
                .roles
                .get(&attribute)
                .cloned()
                .ok_or("the attribute's actor value is not named (--actor-value-role)")?;
            let ah = self.held(who, &akey);
            if ah.open || ah.damage != 0.0 {
                return Err("an attribute with damage or an unmodelled change: not measured");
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
        if let Some(v) = r.props.get(av) {
            used.insert(rules::AV_BASE_RECORDS);
            return Ok(*v);
        }
        let d = self.default(store, max, av)?;
        used.insert(rules::AV_BASE_RECORDS);
        used.insert(rules::AV_BASE_AVIF_DEFAULT);
        Ok(d)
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
